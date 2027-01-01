//! 同账号多设备租约仲裁（Epic C）。
//!
//! 门户通常只允许同一账号单点在线。多台设备同时运行守护时会互相挤掉，
//! 形成「你踢我、我踢你」的认证风暴。本模块提供：
//! - 本机稳定匿名 Guard ID（首次生成随机 128-bit，十六进制保存）；
//! - 共享租约账本（按账号记录当前让出截止时间与最近互踢事件）；
//! - 简单确定性规则：检测到被其他设备挤掉后主动让出 `YIELD_SEC`，期间自动守护
//!   不再抢占认证；用户手动重连视为显式收回租约，立即清零让出状态。
//!
//! 由于不依赖云端，这是「单边退避」式仲裁：两台设备都守规矩时 30 分钟内
//! 互踢最多发生 2 次（各让出一次），不会出现持续互踢。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// 被挤掉后自动让出的默认时长（秒）。
pub const YIELD_SEC: u64 = 30 * 60;
/// 30 分钟窗口内同一账号的互踢事件保留数量上限。
pub const MAX_KICKS: usize = 16;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccountLease {
    /// 让出截止 UTC 秒；0 表示未让出。
    #[serde(default)]
    pub yield_until: u64,
    /// 当前租约持有者 Guard ID（手动重连成功 / 被挤后记录）。(空 = 未知)
    #[serde(default)]
    pub holder: String,
    /// 最近互踢时间戳（最多保留 MAX_KICKS 条）。
    #[serde(default)]
    pub kicks: Vec<u64>,
    /// 最近一次更新时间。
    #[serde(default)]
    pub updated_at: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LeaseBook {
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub guard_id: String,
    #[serde(default)]
    pub accounts: BTreeMap<String, AccountLease>,
}

impl LeaseBook {
    /// 规范化账号标识：去掉首尾空白并转小写，避免大小写/空格产生多份租约。
    pub fn account_key(username: &str) -> String {
        username.trim().to_ascii_lowercase()
    }

    /// 从数据目录加载租约账本；Guard ID 不存在时生成并落盘。
    pub fn load_or_init(data_dir: &Path) -> Self {
        let guard_id = load_or_create_guard_id(&data_dir.join("guard_id"));
        let path = data_dir.join("leases.json");
        let mut book: Self = crate::store::read_json_with_backup(&path).unwrap_or_default();
        book.schema_version = 1;
        if book.guard_id.is_empty() {
            book.guard_id = guard_id;
        }
        book.prune_kicks(crate::history::now_epoch());
        book
    }

    /// 清理过期互踢记录（保留最近 24 小时）并截断到 `MAX_KICKS` 条。
    pub fn prune_kicks(&mut self, now: u64) {
        for lease in self.accounts.values_mut() {
            lease.kicks.retain(|t| now.saturating_sub(*t) <= 86400);
            if lease.kicks.len() > MAX_KICKS {
                let drop = lease.kicks.len() - MAX_KICKS;
                lease.kicks.drain(0..drop);
            }
        }
    }

    pub fn save(&self, data_dir: &Path) -> std::io::Result<()> {
        crate::store::atomic_write_json(&data_dir.join("leases.json"), self)
    }

    pub fn current_holder(&self, _account: &str) -> String {
        if self.guard_id.is_empty() {
            "local".into()
        } else {
            self.guard_id.clone()
        }
    }

    /// 本机是否处于让出期。
    pub fn is_yielding(&self, account: &str, now: u64) -> bool {
        self.accounts
            .get(&Self::account_key(account))
            .map(|l| l.yield_until > now)
            .unwrap_or(false)
    }

    pub fn yield_remaining(&self, account: &str, now: u64) -> Option<u64> {
        let lease = self.accounts.get(&Self::account_key(account))?;
        let remain = lease.yield_until.checked_sub(now)?;
        (remain > 0).then_some(remain)
    }

    /// 检测到被其他设备挤掉：记录互踢并进入让出期。返回让出截止时间。
    pub fn note_kicked(&mut self, account: &str, now: u64) -> u64 {
        let key = Self::account_key(account);
        let lease = self.accounts.entry(key).or_default();
        if lease.yield_until > now {
            // 已在让出期：不延长，避免互踢循环把让出期无限拉长。
            return lease.yield_until;
        }
        lease.kicks.push(now);
        if lease.kicks.len() > MAX_KICKS {
            let drop = lease.kicks.len() - MAX_KICKS;
            lease.kicks.drain(0..drop);
        }
        lease.yield_until = now + YIELD_SEC;
        lease.updated_at = now;
        lease.yield_until
    }

    /// 手动重连或用户确认收回租约：清除让出状态并登记本机为持有者。
    pub fn claim(&mut self, account: &str, now: u64) {
        let holder = self.current_holder(account);
        let lease = self.accounts.entry(Self::account_key(account)).or_default();
        lease.yield_until = 0;
        lease.holder = holder;
        lease.updated_at = now;
    }

    /// 认证成功：记录本机为当前持有者（但不清除让出状态，由调用方决定）。
    pub fn record_online(&mut self, account: &str, now: u64) {
        let holder = self.current_holder(account);
        let lease = self.accounts.entry(Self::account_key(account)).or_default();
        lease.holder = holder;
        lease.updated_at = now;
    }
}

/// 生成或读取稳定 Guard ID（32 位十六进制）。文件损坏时重新生成。
pub fn load_or_create_guard_id(path: &Path) -> String {
    if let Ok(raw) = std::fs::read_to_string(path) {
        let id = raw.trim().to_ascii_lowercase();
        if id.len() == 32 && id.chars().all(|c| c.is_ascii_hexdigit()) {
            return id;
        }
    }
    let id = generate_guard_id();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = crate::store::atomic_write(path, format!("{id}\n").as_bytes());
    id
}

pub fn generate_guard_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let pid = std::process::id() as u64;
    let stack = &pid as *const u64 as u64;
    let seq = COUNTER.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed);
    let mut x = now ^ stack.rotate_left(13) ^ seq.rotate_left(29) ^ (pid << 32);
    let mut y = now.rotate_left(17) ^ seq ^ (pid as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    y ^= y << 13;
    y ^= y >> 7;
    y ^= y << 17;
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&x.to_le_bytes());
    bytes[8..].copy_from_slice(&y.to_le_bytes());
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Guard ID 展示脱敏：只保留首尾各 4 位，例如 `a1b2…9f0e`。
pub fn mask_guard_id(id: &str) -> String {
    if id.len() <= 8 {
        return "****".into();
    }
    format!("{}…{}", &id[..4], &id[id.len() - 4..])
}

/// 数据目录 -> leases.json 路径辅助（移动端与桌面端共用数据目录约定）。
pub fn lease_path(data_dir: &Path) -> PathBuf {
    data_dir.join("leases.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_id_is_stable_and_well_formed() {
        let dir = std::env::temp_dir().join(format!("cg_lease_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let a = load_or_create_guard_id(&dir.join("guard_id"));
        assert_eq!(a.len(), 32);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        let b = load_or_create_guard_id(&dir.join("guard_id"));
        assert_eq!(a, b);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn kicked_device_yields_and_manual_claim_takes_back() {
        let mut book = LeaseBook {
            schema_version: 1,
            guard_id: "aa".repeat(16),
            accounts: BTreeMap::new(),
        };
        let now = 10_000;
        assert!(!book.is_yielding("2021001", now));
        let until = book.note_kicked("2021001", now);
        assert_eq!(until, now + YIELD_SEC);
        assert!(book.is_yielding(" 2021001 ", now + 10));
        assert_eq!(book.yield_remaining("2021001", now + 10), Some(YIELD_SEC - 10));
        // 让出期内再次被挤不延长让出期（防互踢循环）
        assert_eq!(book.note_kicked("2021001", now + 100), until);
        // 手动重连立即收回租约
        book.claim("2021001", now + 200);
        assert!(!book.is_yielding("2021001", now + 201));
        let lease = book.accounts.get("2021001").unwrap();
        assert_eq!(lease.holder, "aa".repeat(16));
        assert_eq!(lease.kicks.len(), 1);
    }

    #[test]
    fn yield_expires_and_round_trips_on_disk() {
        let dir = std::env::temp_dir().join(format!("cg_lease_book_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut book = LeaseBook::load_or_init(&dir);
        let now = crate::history::now_epoch();
        book.note_kicked("user", now);
        book.save(&dir).unwrap();
        let loaded = LeaseBook::load_or_init(&dir);
        assert!(loaded.is_yielding("USER", now + 1));
        assert!(!loaded.is_yielding("user", now + YIELD_SEC + 1));
        assert_eq!(loaded.guard_id, book.guard_id);
        assert_eq!(mask_guard_id(&loaded.guard_id).chars().count(), 9);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn sample_book() -> LeaseBook {
        LeaseBook {
            schema_version: 1,
            guard_id: "ab".repeat(16),
            accounts: BTreeMap::new(),
        }
    }

    #[test]
    fn note_kicked_truncates_history_to_max_kicks() {
        let mut book = sample_book();
        let mut last_time = 0;
        let mut all_times = Vec::new();
        for i in 0..(MAX_KICKS as u64 + 9) {
            last_time = 10_000 + i * (YIELD_SEC + 1);
            all_times.push(last_time);
            assert_eq!(book.note_kicked("user", last_time), last_time + YIELD_SEC);
        }
        let lease = book.accounts.get("user").unwrap();
        assert_eq!(lease.kicks.len(), MAX_KICKS);
        let expected: Vec<u64> = all_times[all_times.len() - MAX_KICKS..].to_vec();
        assert_eq!(lease.kicks, expected, "应保留最近的 MAX_KICKS 条互踢记录");
        assert_eq!(lease.updated_at, last_time);
        assert_eq!(lease.yield_until, last_time + YIELD_SEC);
    }

    #[test]
    fn prune_kicks_keeps_24h_boundary_and_truncates_overflow() {
        let mut book = sample_book();
        let now = 2_000_000u64;
        let mut lease = AccountLease::default();
        lease.kicks = vec![
            now - 86401, // 过期：丢弃
            now - 86400, // 恰好 24 小时：保留
            now - 10,
            now,
        ];
        book.accounts.insert("user".into(), lease);
        book.prune_kicks(now);
        assert_eq!(
            book.accounts.get("user").unwrap().kicks,
            vec![now - 86400, now - 10, now]
        );

        let mut lease = AccountLease::default();
        lease.kicks = (0..(MAX_KICKS + 5) as u64).map(|i| now - 100 + i).collect();
        book.accounts.insert("user".into(), lease);
        book.prune_kicks(now);
        let kicks = &book.accounts.get("user").unwrap().kicks;
        assert_eq!(kicks.len(), MAX_KICKS);
        assert_eq!(kicks.first().copied(), Some(now - 100 + 5));
        assert_eq!(kicks.last().copied(), Some(now - 100 + MAX_KICKS as u64 + 4));
    }

    #[test]
    fn record_online_updates_holder_without_clearing_yield() {
        let mut book = sample_book();
        let now = 50_000;
        let until = book.note_kicked("User", now);
        book.record_online(" USER ", now + 5);
        let lease = book.accounts.get("user").unwrap();
        assert_eq!(lease.yield_until, until, "认证成功不应擅自清除让出状态");
        assert!(book.is_yielding("user", now + 6));
        assert_eq!(lease.holder, book.guard_id);
        assert_eq!(lease.updated_at, now + 5);
    }

    #[test]
    fn claim_resets_yield_but_preserves_kick_history() {
        let mut book = sample_book();
        let now = 80_000;
        book.note_kicked("alice", now);
        book.note_kicked("bob", now);
        let kicks_before = book.accounts.get("alice").unwrap().kicks.clone();
        book.claim("  ALICE ", now + 123);
        let lease = book.accounts.get("alice").unwrap();
        assert_eq!(lease.yield_until, 0);
        assert!(!book.is_yielding("alice", now + 124));
        assert_eq!(book.yield_remaining("alice", now + 124), None);
        assert_eq!(lease.kicks, kicks_before);
        assert_eq!(lease.holder, book.guard_id);
        assert_eq!(lease.updated_at, now + 123);
        // 其他账号不受影响
        assert!(book.is_yielding("bob", now + 124));
        assert_eq!(book.accounts.len(), 2);
    }

    #[test]
    fn account_keys_are_trimmed_and_lowercased() {
        assert_eq!(LeaseBook::account_key("  Alice\t"), "alice");
        assert_eq!(LeaseBook::account_key("STUDENT_01"), "student_01");
        let mut book = sample_book();
        book.note_kicked(" Alice ", 100);
        assert!(book.is_yielding("alice", 101));
        assert!(book.is_yielding("ALICE", 101));
        assert!(book.is_yielding("  alice  ", 101));
        assert_eq!(book.yield_remaining("aLiCe", 101), Some(YIELD_SEC - 1));
        assert_eq!(book.accounts.keys().next().map(String::as_str), Some("alice"));
    }

    #[test]
    fn yield_expiry_and_remaining_boundaries() {
        let mut book = sample_book();
        let now = 100_000;
        let until = book.note_kicked("user", now);
        assert_eq!(book.yield_remaining("user", until - 1), Some(1));
        assert_eq!(book.yield_remaining("user", until), None);
        assert!(!book.is_yielding("user", until), "截止时刻等于 now 视为已到期");
        assert_eq!(book.yield_remaining("user", until + 1), None);
        assert!(!book.is_yielding("user", until + 1));
        assert_eq!(book.note_kicked("user", until), until + YIELD_SEC, "到期后可开启新一轮让出");
        assert_eq!(book.yield_remaining("unknown", now), None);
        assert!(!book.is_yielding("unknown", now));
    }

    #[test]
    fn load_or_init_prunes_stale_kicks_and_recovers_from_bak() {
        let dir = std::env::temp_dir().join(format!("cg_lease_bak_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut book = LeaseBook::load_or_init(&dir);
        let now = crate::history::now_epoch();
        book.note_kicked("alice", now);
        book.save(&dir).unwrap();
        let guard_id = book.guard_id.clone();
        // 第二次保存会把上一版写入 leases.json.bak
        book.note_kicked("bob", now);
        book.save(&dir).unwrap();
        std::fs::write(dir.join("leases.json"), b"{broken json").unwrap();
        let recovered = LeaseBook::load_or_init(&dir);
        assert_eq!(recovered.guard_id, guard_id);
        assert!(recovered.accounts.contains_key("alice"), "应从 .bak 恢复上一版账本");
        assert!(!recovered.accounts.contains_key("bob"));

        let mut with_stale = recovered;
        let now2 = crate::history::now_epoch();
        let lease = with_stale.accounts.entry("carol".into()).or_default();
        lease.kicks = vec![now2.saturating_sub(86401), now2.saturating_sub(10)];
        with_stale.save(&dir).unwrap();
        let loaded = LeaseBook::load_or_init(&dir);
        assert_eq!(loaded.accounts.get("carol").unwrap().kicks, vec![now2.saturating_sub(10)]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
