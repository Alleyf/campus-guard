//! 凭据保险箱抽象。
//!
//! 桌面端默认使用系统能力：Windows DPAPI（`secrets.dat` 仅当前用户可解密）、
//! macOS Keychain（`security` 通用密码项）。移动端在原生 Keystore/Keychain 桥接完成前
//! 暂以 legacy 模式回退（仍随 config.json 保存），宿主可在初始化时通过
//! [`install_provider`] 注入自己的 `SecretProvider`。
//!
//! `Config` 的敏感字段只存在于内存和保险箱；写入 `config.json` 前会清空并单独加密保存。

use crate::config::Config;
#[cfg(windows)]
use crate::store;
#[cfg(any(windows, target_os = "macos", test))]
use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::sync::OnceLock;

pub const PORTAL_PASSWORD: &str = "portal_password";
pub const SELF_SERVICE_PASSWORD: &str = "selfservice_password";
pub const SELF_SERVICE_SAVED_PASSWORD: &str = "selfservice_saved_password";
pub const SELF_SERVICE_COOKIE: &str = "selfservice_cookie";
pub const CONFIG_SECRET_KEYS: [&str; 4] = [
    PORTAL_PASSWORD,
    SELF_SERVICE_PASSWORD,
    SELF_SERVICE_SAVED_PASSWORD,
    SELF_SERVICE_COOKIE,
];

/// 敏感值包装类型：禁止通过 `Debug` / `Display` / `Serialize` 意外泄露明文。
/// 只能显式调用 [`Secret::expose`] 取出原始字符串。
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn into_inner(self) -> String {
        self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Secret(***)")
    }
}

impl fmt::Display for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "***")
    }
}

impl serde::Serialize for Secret {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str("***")
    }
}

impl<'de> serde::Deserialize<'de> for Secret {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Self)
    }
}

#[derive(Debug, Clone)]
pub struct SecretError(pub String);

impl fmt::Display for SecretError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for SecretError {}

impl From<SecretError> for io::Error {
    fn from(value: SecretError) -> Self {
        io::Error::other(value.0)
    }
}

pub trait SecretProvider: Send + Sync {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError>;
    fn set(&self, key: &str, value: &str) -> Result<(), SecretError>;
    fn delete(&self, key: &str) -> Result<(), SecretError>;
    /// 为 true 表示后端尚未接入安全存储，凭据仍随配置保存（移动端过渡模式）。
    fn stores_in_config(&self) -> bool {
        false
    }
}

static PROVIDER: OnceLock<Box<dyn SecretProvider>> = OnceLock::new();

/// 宿主（例如移动端原生壳）在核心初始化前注入安全存储实现。
/// 只有首次注入生效，返回是否成功设置。
pub fn install_provider(provider: Box<dyn SecretProvider>) -> bool {
    PROVIDER.set(provider).is_ok()
}

pub fn provider() -> &'static dyn SecretProvider {
    PROVIDER.get_or_init(default_provider).as_ref()
}

pub fn stores_in_config() -> bool {
    provider().stores_in_config()
}

#[cfg(test)]
fn default_provider() -> Box<dyn SecretProvider> {
    // 单元测试默认走回退模式，避免污染真实系统钥匙串/凭据文件；
    // 保险箱逻辑由下方独立测试使用内存实现验证。
    Box::new(LegacyProvider)
}

#[cfg(all(not(test), windows))]
fn default_provider() -> Box<dyn SecretProvider> {
    Box::new(windows_vault::DpapiVault::system())
}

#[cfg(all(not(test), target_os = "macos"))]
fn default_provider() -> Box<dyn SecretProvider> {
    Box::new(mac_vault::KeychainVault)
}

#[cfg(all(not(test), not(windows), not(target_os = "macos")))]
fn default_provider() -> Box<dyn SecretProvider> {
    // Android / iOS 待原生桥接：保留旧持久化行为，避免升级后凭据丢失。
    Box::new(LegacyProvider)
}

#[allow(dead_code)]
pub(crate) struct LegacyProvider;

impl SecretProvider for LegacyProvider {
    fn get(&self, _key: &str) -> Result<Option<String>, SecretError> {
        Ok(None)
    }

    fn set(&self, _key: &str, _value: &str) -> Result<(), SecretError> {
        Ok(())
    }

    fn delete(&self, _key: &str) -> Result<(), SecretError> {
        Ok(())
    }

    fn stores_in_config(&self) -> bool {
        true
    }
}

/// 把 Config 中的敏感字段写入保险箱；空值表示删除对应项。
pub fn store_config_secrets(
    cfg: &Config,
    provider: &dyn SecretProvider,
) -> Result<(), SecretError> {
    let entries = [
        (PORTAL_PASSWORD, cfg.password.as_str()),
        (SELF_SERVICE_PASSWORD, cfg.self_service_password.as_str()),
        (
            SELF_SERVICE_SAVED_PASSWORD,
            cfg.self_service_saved_password.as_str(),
        ),
        (SELF_SERVICE_COOKIE, cfg.self_service_cookie.as_str()),
    ];
    for (key, value) in entries {
        if value.is_empty() {
            provider.delete(key)?;
        } else {
            provider.set(key, value)?;
        }
    }
    Ok(())
}

/// 从保险箱补全 Config 中为空的安全字段。
pub fn load_config_secrets(cfg: &mut Config, provider: &dyn SecretProvider) {
    let fill = |key: &str, target: &mut String| {
        if target.is_empty() {
            if let Ok(Some(value)) = provider.get(key) {
                if !value.is_empty() {
                    *target = value;
                }
            }
        }
    };
    fill(PORTAL_PASSWORD, &mut cfg.password);
    fill(SELF_SERVICE_PASSWORD, &mut cfg.self_service_password);
    fill(SELF_SERVICE_SAVED_PASSWORD, &mut cfg.self_service_saved_password);
    fill(SELF_SERVICE_COOKIE, &mut cfg.self_service_cookie);
}

// ---------------------------------------------------------------------------
// Windows DPAPI 保险箱
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod windows_vault {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN,
    };

    const ENTROPY: &[u8] = b"CampusGuard.Secrets.v1";

    fn protect(data: &[u8]) -> Result<Vec<u8>, SecretError> {
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut u8,
        };
        let mut entropy = ENTROPY.to_vec();
        let entropy_blob = CRYPT_INTEGER_BLOB {
            cbData: entropy.len() as u32,
            pbData: entropy.as_mut_ptr(),
        };
        let mut out = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptProtectData(
                &in_blob,
                PCWSTR::null(),
                Some(&entropy_blob),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        }
        .map_err(|e| SecretError(format!("DPAPI 加密失败：{e}")))?;
        let result = if out.pbData.is_null() {
            Vec::new()
        } else {
            unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec() }
        };
        unsafe {
            let _ = LocalFree(Some(HLOCAL(out.pbData as _)));
        }
        Ok(result)
    }

    fn unprotect(data: &[u8]) -> Result<Vec<u8>, SecretError> {
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut u8,
        };
        let mut entropy = ENTROPY.to_vec();
        let entropy_blob = CRYPT_INTEGER_BLOB {
            cbData: entropy.len() as u32,
            pbData: entropy.as_mut_ptr(),
        };
        let mut out = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptUnprotectData(
                &in_blob,
                None,
                Some(&entropy_blob),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        }
        .map_err(|e| SecretError(format!("DPAPI 解密失败：{e}")))?;
        let result = if out.pbData.is_null() {
            Vec::new()
        } else {
            unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec() }
        };
        unsafe {
            let _ = LocalFree(Some(HLOCAL(out.pbData as _)));
        }
        Ok(result)
    }

    pub struct DpapiVault {
        path: PathBuf,
    }

    impl DpapiVault {
        pub fn system() -> Self {
            Self {
                path: crate::config::data_dir().join("secrets.dat"),
            }
        }

        #[cfg(test)]
        pub fn at(path: PathBuf) -> Self {
            Self { path }
        }

        fn load_map(&self) -> Result<BTreeMap<String, String>, SecretError> {
            let primary = match fs::read(&self.path) {
                Ok(bytes) => Some(bytes),
                Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                Err(e) => return Err(SecretError(format!("读取凭据文件失败：{e}"))),
            };
            if let Some(bytes) = primary {
                match unprotect(&bytes).and_then(|plain| {
                    serde_json::from_slice::<BTreeMap<String, String>>(&plain)
                        .map_err(|e| SecretError(format!("凭据数据格式错误：{e}")))
                }) {
                    Ok(map) => return Ok(map),
                    Err(primary_err) => {
                        let bak = store::backup_path(&self.path);
                        if let Ok(bytes) = fs::read(bak) {
                            if let Ok(plain) = unprotect(&bytes) {
                                if let Ok(map) =
                                    serde_json::from_slice::<BTreeMap<String, String>>(&plain)
                                {
                                    return Ok(map);
                                }
                            }
                        }
                        return Err(primary_err);
                    }
                }
            }
            Ok(BTreeMap::new())
        }

        fn save_map(&self, map: &BTreeMap<String, String>) -> Result<(), SecretError> {
            let plain = serde_json::to_vec(map)
                .map_err(|e| SecretError(format!("凭据序列化失败：{e}")))?;
            let encrypted = protect(&plain)?;
            store::atomic_write(&self.path, &encrypted)
                .map_err(|e| SecretError(format!("写入凭据文件失败：{e}")))
        }
    }

    impl SecretProvider for DpapiVault {
        fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
            Ok(self.load_map()?.get(key).cloned())
        }

        fn set(&self, key: &str, value: &str) -> Result<(), SecretError> {
            let mut map = self.load_map().unwrap_or_default();
            map.insert(key.to_string(), value.to_string());
            self.save_map(&map)
        }

        fn delete(&self, key: &str) -> Result<(), SecretError> {
            let mut map = self.load_map().unwrap_or_default();
            if map.remove(key).is_some() {
                self.save_map(&map)?;
            }
            Ok(())
        }

        fn stores_in_config(&self) -> bool {
            false
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn temp_path() -> PathBuf {
            let dir = std::env::temp_dir().join(format!(
                "campusguard_dpapi_{}_{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            dir.join("secrets.dat")
        }

        #[test]
        fn dpapi_roundtrip_and_vault_operations() {
            let plain = b"{\"password\":\"p@ss\"}";
            let encrypted = protect(plain).unwrap();
            assert_ne!(encrypted, plain);
            assert_eq!(unprotect(&encrypted).unwrap(), plain);

            let path = temp_path();
            let vault = DpapiVault::at(path.clone());
            assert!(vault.get(PORTAL_PASSWORD).unwrap().is_none());
            vault.set(PORTAL_PASSWORD, "secret-1").unwrap();
            vault
                .set(SELF_SERVICE_COOKIE, "JSESSIONID=abc; path=/")
                .unwrap();
            assert_eq!(
                vault.get(PORTAL_PASSWORD).unwrap().as_deref(),
                Some("secret-1")
            );
            assert_eq!(
                vault.get(SELF_SERVICE_COOKIE).unwrap().as_deref(),
                Some("JSESSIONID=abc; path=/")
            );
            // 落盘内容不是明文
            let raw = std::fs::read(&path).unwrap();
            assert!(!raw.windows(8).any(|w| w == b"secret-1"));
            vault.delete(PORTAL_PASSWORD).unwrap();
            assert!(vault.get(PORTAL_PASSWORD).unwrap().is_none());
            assert_eq!(
                vault.get(SELF_SERVICE_COOKIE).unwrap().as_deref(),
                Some("JSESSIONID=abc; path=/")
            );
            let _ = std::fs::remove_dir_all(path.parent().unwrap());
        }

        #[test]
        fn dpapi_vault_recovers_from_backup() {
            let path = temp_path();
            let vault = DpapiVault::at(path.clone());
            vault.set(PORTAL_PASSWORD, "first").unwrap();
            vault.set(PORTAL_PASSWORD, "second").unwrap();
            std::fs::write(&path, b"corrupted").unwrap();
            assert_eq!(
                vault.get(PORTAL_PASSWORD).unwrap().as_deref(),
                Some("first")
            );
            let _ = std::fs::remove_dir_all(path.parent().unwrap());
        }
    }
}

// ---------------------------------------------------------------------------
// macOS Keychain 保险箱
// ---------------------------------------------------------------------------

#[cfg(target_os = "macos")]
mod mac_vault {
    use super::*;
    use std::process::Command;

    const KEYCHAIN_SERVICE: &str = "com.campusguard.secrets";
    const KEYCHAIN_ACCOUNT_PREFIX: &str = "vault-";

    fn data_dir_fingerprint() -> String {
        // 以数据目录指纹区分正式配置与测试/便携目录，避免不同目录共享同一 Keychain 条目
        let dir = crate::config::data_dir();
        let mut hash: u64 = 0xcbf29ce484222325;
        for b in dir.to_string_lossy().as_bytes() {
            hash ^= *b as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        format!("{:016x}", hash)
    }

    fn keychain_account() -> String {
        format!("{KEYCHAIN_ACCOUNT_PREFIX}{}", data_dir_fingerprint())
    }

    pub struct KeychainVault;

    impl KeychainVault {
        fn load_map(&self) -> Result<BTreeMap<String, String>, SecretError> {
            let account = keychain_account();
            let output = Command::new("/usr/bin/security")
                .args([
                    "find-generic-password",
                    "-s",
                    KEYCHAIN_SERVICE,
                    "-a",
                    &account,
                    "-w",
                ])
                .output()
                .map_err(|e| SecretError(format!("调用 macOS Keychain 失败：{e}")))?;
            if !output.status.success() {
                // security 在条目不存在时返回 44
                if output.status.code() == Some(44) {
                    return Ok(BTreeMap::new());
                }
                return Err(SecretError(format!(
                    "读取 macOS Keychain 失败：{}",
                    String::from_utf8_lossy(&output.stderr).trim()
                )));
            }
            let text = String::from_utf8(output.stdout)
                .map_err(|e| SecretError(format!("Keychain 数据编码错误：{e}")))?;
            let text = text.trim_end_matches(['\r', '\n']);
            serde_json::from_str::<BTreeMap<String, String>>(text)
                .map_err(|e| SecretError(format!("Keychain 凭据格式错误：{e}")))
        }

        fn save_map(&self, map: &BTreeMap<String, String>) -> Result<(), SecretError> {
            let account = keychain_account();
            let json = serde_json::to_string(map)
                .map_err(|e| SecretError(format!("凭据序列化失败：{e}")))?;
            let output = Command::new("/usr/bin/security")
                .args([
                    "add-generic-password",
                    "-U",
                    "-s",
                    KEYCHAIN_SERVICE,
                    "-a",
                    &account,
                    "-w",
                    &json,
                ])
                .output()
                .map_err(|e| SecretError(format!("调用 macOS Keychain 失败：{e}")))?;
            if !output.status.success() {
                return Err(SecretError(format!(
                    "写入 macOS Keychain 失败：{}",
                    String::from_utf8_lossy(&output.stderr).trim()
                )));
            }
            Ok(())
        }

        fn delete_item(&self) -> Result<(), SecretError> {
            let account = keychain_account();
            let output = Command::new("/usr/bin/security")
                .args([
                    "delete-generic-password",
                    "-s",
                    KEYCHAIN_SERVICE,
                    "-a",
                    &account,
                ])
                .output()
                .map_err(|e| SecretError(format!("调用 macOS Keychain 失败：{e}")))?;
            if !output.status.success() && output.status.code() != Some(44) {
                return Err(SecretError(format!(
                    "删除 macOS Keychain 条目失败：{}",
                    String::from_utf8_lossy(&output.stderr).trim()
                )));
            }
            Ok(())
        }
    }

    impl SecretProvider for KeychainVault {
        fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
            Ok(self.load_map()?.get(key).cloned())
        }

        fn set(&self, key: &str, value: &str) -> Result<(), SecretError> {
            let mut map = self.load_map().unwrap_or_default();
            map.insert(key.to_string(), value.to_string());
            self.save_map(&map)
        }

        fn delete(&self, key: &str) -> Result<(), SecretError> {
            let mut map = self.load_map().unwrap_or_default();
            if map.remove(key).is_some() {
                if map.is_empty() {
                    self.delete_item()?;
                } else {
                    self.save_map(&map)?;
                }
            }
            Ok(())
        }

        fn stores_in_config(&self) -> bool {
            false
        }
    }
}

// ---------------------------------------------------------------------------
// 测试与公共辅助
// ---------------------------------------------------------------------------

#[cfg(test)]
struct MemoryVault {
    map: std::sync::Mutex<BTreeMap<String, String>>,
}

#[cfg(test)]
impl MemoryVault {
    fn new() -> Self {
        Self {
            map: std::sync::Mutex::new(BTreeMap::new()),
        }
    }
}

#[cfg(test)]
impl SecretProvider for MemoryVault {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
        Ok(self.map.lock().unwrap().get(key).cloned())
    }

    fn set(&self, key: &str, value: &str) -> Result<(), SecretError> {
        self.map
            .lock()
            .unwrap()
            .insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<(), SecretError> {
        self.map.lock().unwrap().remove(key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_secrets_roundtrip_and_redaction() {
        let provider = MemoryVault::new();
        let mut cfg = Config::default();
        cfg.username = "student".into();
        cfg.password = "portal-secret".into();
        cfg.self_service_password = "self-secret".into();
        cfg.self_service_saved_password = "saved-secret".into();
        cfg.self_service_cookie = "SESSION=cookie".into();

        store_config_secrets(&cfg, &provider).unwrap();
        let persisted = cfg.redacted_for_disk();
        assert!(persisted.password.is_empty());
        assert!(persisted.self_service_password.is_empty());
        assert!(persisted.self_service_saved_password.is_empty());
        assert!(persisted.self_service_cookie.is_empty());
        let json = serde_json::to_string(&persisted).unwrap();
        assert!(!json.contains("portal-secret"));
        assert!(!json.contains("self-secret"));
        assert!(!json.contains("saved-secret"));
        assert!(!json.contains("SESSION=cookie"));

        let mut loaded = persisted;
        load_config_secrets(&mut loaded, &provider);
        assert_eq!(loaded.password, "portal-secret");
        assert_eq!(loaded.self_service_password, "self-secret");
        assert_eq!(loaded.self_service_saved_password, "saved-secret");
        assert_eq!(loaded.self_service_cookie, "SESSION=cookie");

        // 清空字段后同步删除保险箱条目
        loaded.password.clear();
        store_config_secrets(&loaded, &provider).unwrap();
        assert!(provider.get(PORTAL_PASSWORD).unwrap().is_none());
        assert_eq!(
            provider.get(SELF_SERVICE_PASSWORD).unwrap().as_deref(),
            Some("self-secret")
        );
    }

    #[test]
    fn load_does_not_override_in_memory_values() {
        let provider = MemoryVault::new();
        provider.set(PORTAL_PASSWORD, "stored").unwrap();
        let mut cfg = Config::default();
        cfg.password = "edited".into();
        load_config_secrets(&mut cfg, &provider);
        assert_eq!(cfg.password, "edited");
    }
}
