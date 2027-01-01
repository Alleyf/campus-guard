//! 统一的原子文件存储与最小文件锁。
//!
//! 所有需要跨进程/异常退出保持一致的 JSON 状态都通过这里落盘：
//! 先写同目录临时文件并 fsync，再替换目标文件，替换前保留 `.bak`；
//! 读取时若主文件损坏则回退到 `.bak`。写操作期间持有短时 `.lock` 文件避免并发写撕裂。

use serde::de::DeserializeOwned;
use serde::Serialize;
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, SystemTime};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);
const LOCK_WAIT: Duration = Duration::from_secs(15);
const STALE_LOCK_AFTER: Duration = Duration::from_secs(10);

fn append_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name: OsString = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

pub fn backup_path(path: &Path) -> PathBuf {
    append_suffix(path, ".bak")
}

pub fn lock_path(path: &Path) -> PathBuf {
    append_suffix(path, ".lock")
}

struct FileLock {
    path: PathBuf,
}

impl FileLock {
    fn acquire(target: &Path) -> io::Result<Self> {
        let path = lock_path(target);
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let start = std::time::Instant::now();
        loop {
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut f) => {
                    let _ = write!(f, "pid={}\n", std::process::id());
                    return Ok(Self { path });
                }
                // Windows 上锁文件正被另一个线程删除时会短暂返回 AccessDenied，
                // 同样视为竞争并退避重试，而不是让本次写入直接失败。
                Err(e)
                    if e.kind() == io::ErrorKind::AlreadyExists
                        || e.kind() == io::ErrorKind::PermissionDenied =>
                {
                    if let Ok(meta) = fs::metadata(&path) {
                        let stale = meta
                            .modified()
                            .ok()
                            .and_then(|m| SystemTime::now().duration_since(m).ok())
                            .map(|age| age > STALE_LOCK_AFTER)
                            .unwrap_or(false);
                        if stale {
                            let _ = fs::remove_file(&path);
                            continue;
                        }
                    }
                    if start.elapsed() > LOCK_WAIT {
                        // 锁不可用不应该阻断主流程：退化为无锁原子替换，至少不会写坏文件。
                        return Ok(Self { path: PathBuf::new() });
                    }
                    thread::sleep(Duration::from_millis(30));
                }
                Err(e) => return Err(e),
            }
        }
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        if !self.path.as_os_str().is_empty() {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn sync_parent(path: &Path) {
    #[cfg(unix)]
    {
        if let Some(parent) = path.parent() {
            if let Ok(dir) = fs::File::open(parent) {
                let _ = dir.sync_all();
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

/// 原子写入任意字节：临时文件 + fsync + 备份 + 替换。
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let _lock = FileLock::acquire(path)?;

    let file_name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "data".to_string());
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_file_name(format!(
        ".{file_name}.{}.{}.tmp",
        std::process::id(),
        seq
    ));
    {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }

    let bak = backup_path(path);
    if path.exists() {
        let _ = fs::copy(path, &bak);
    }

    let last_err = match fs::rename(&tmp, path) {
        Ok(()) => {
            sync_parent(path);
            return Ok(());
        }
        Err(err) => err,
    };
    // Windows 上杀毒/索引器或瞬时占用会让替换短暂返回 PermissionDenied；
    // 退避重试几次，避免把可恢复的瞬时占用变成写入失败。
    for attempt in 1..=6u32 {
        thread::sleep(Duration::from_millis(20 * u64::from(attempt)));
        if fs::rename(&tmp, path).is_ok() {
            sync_parent(path);
            return Ok(());
        }
        if path.exists() {
            let _ = fs::remove_file(path);
            if fs::rename(&tmp, path).is_ok() {
                sync_parent(path);
                return Ok(());
            }
        }
        if bak.exists() {
            let _ = fs::copy(&bak, path);
        }
    }
    let _ = fs::remove_file(&tmp);
    Err(last_err)
}

/// 原子写入 JSON。
pub fn atomic_write_json<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    atomic_write(path, text.as_bytes())
}

/// 读取 JSON：优先解析主文件；仅当主文件存在但损坏时才回退 `.bak`。
/// 主文件不存在时返回 `None`，避免用户主动删除配置后被旧备份「复活」。
pub fn read_json_with_backup<T: DeserializeOwned>(path: &Path) -> Option<T> {
    match fs::read(path) {
        Ok(bytes) => {
            if let Ok(value) = serde_json::from_slice::<T>(&bytes) {
                return Some(value);
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
        Err(_) => {}
    }
    let bak = backup_path(path);
    if let Ok(bytes) = fs::read(&bak) {
        if let Ok(value) = serde_json::from_slice::<T>(&bytes) {
            return Some(value);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "campusguard_store_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn atomic_write_keeps_backup_and_recovers() {
        let path = temp_path("state.json");
        let mut map = BTreeMap::new();
        map.insert("a", 1);
        atomic_write_json(&path, &map).unwrap();
        map.insert("a", 2);
        atomic_write_json(&path, &map).unwrap();

        assert_eq!(
            read_json_with_backup::<BTreeMap<String, i32>>(&path)
                .unwrap()
                .get("a"),
            Some(&2)
        );
        assert_eq!(
            read_json_with_backup::<BTreeMap<String, i32>>(&backup_path(&path))
                .unwrap()
                .get("a"),
            Some(&1)
        );

        fs::write(&path, b"{broken").unwrap();
        let recovered = read_json_with_backup::<BTreeMap<String, i32>>(&path).unwrap();
        assert_eq!(recovered.get("a"), Some(&1));

        // 主文件被主动删除时，不应用旧备份复活数据
        fs::remove_file(&path).unwrap();
        assert!(read_json_with_backup::<BTreeMap<String, i32>>(&path).is_none());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn concurrent_writers_do_not_corrupt_file() {
        let path = temp_path("concurrent.json");
        let mut handles = Vec::new();
        for i in 0..8 {
            let p = path.clone();
            handles.push(std::thread::spawn(move || {
                for _ in 0..10 {
                    let mut map = BTreeMap::new();
                    map.insert("worker", i);
                    atomic_write_json(&p, &map).unwrap();
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        let value = read_json_with_backup::<BTreeMap<String, i32>>(&path).unwrap();
        assert!(value.get("worker").is_some());
        assert!(!lock_path(&path).exists());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
