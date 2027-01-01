use crate::schools;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::OnceLock;

static DATA_DIR_OVERRIDE: OnceLock<PathBuf> = OnceLock::new();

/// 移动端（Android / iOS）把数据目录指向应用私有沙盒，桌面端沿用 exe 所在目录
pub fn set_data_dir_override(dir: impl Into<PathBuf>) {
    let _ = DATA_DIR_OVERRIDE.set(dir.into());
}

/// 当前配置 schema 版本；每次结构变更递增并在 `Config::migrate` 中补齐迁移逻辑。
pub const CONFIG_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Serialize, Deserialize)]
pub struct Config {
    /// 配置结构版本：旧版配置缺失该字段时为 0，加载后自动迁移到当前版本。
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default = "default_school_id")]
    pub school_id: String,
    #[serde(default)]
    pub school_onboarded: bool,
    pub enabled: bool,
    pub username: String,
    pub password: String,
    pub portal_base: String,
    pub portal_url: String,
    pub check_targets: Vec<String>,
    pub online_marker: String,
    pub idle_interval_sec: u64,
    pub offline_interval_sec: u64,
    pub max_backoff_sec: u64,
    pub timeout_sec: u64,
    pub keepalive: bool,
    pub keepalive_interval_sec: u64,
    pub max_failures: u32,
    #[serde(default = "default_auth_cooldown_sec")]
    pub auth_cooldown_sec: u64,
    #[serde(default = "default_auth_window_max")]
    pub auth_window_max: u32,
    #[serde(default = "default_true")]
    pub jitter: bool,
    #[serde(default = "default_true")]
    pub notify: bool,
    #[serde(default = "default_true")]
    pub wifi_reconnect: bool,
    #[serde(default)]
    pub wifi_ssid: String,
    #[serde(default = "default_wifi_cooldown_sec")]
    pub wifi_reconnect_cooldown_sec: u64,
    /// 自助服务系统地址（服务渲染在线设备列表，独立于 ePortal）
    #[serde(default = "default_self_service_url")]
    pub self_service_url: String,
    #[serde(default)]
    pub self_service_username: String,
    /// 自助服务密码（显式配置，可自动登录）；留空则不自动查询设备列表（避免误用门户密码触发账号锁定）
    #[serde(default)]
    pub self_service_password: String,
    /// 最近一次图形验证码登录成功的统一身份认证密码（本机保存，下次验证码登录 / 设备查询自动沿用）。
    /// 与 `self_service_password`（用户显式配置、参与后台自动试探）分离，避免自动试探触发 CAS/SAM 锁定。
    #[serde(default)]
    pub self_service_saved_password: String,
    /// 从已登录浏览器导入的自助服务会话 Cookie（如 JSESSIONID=...），优先于密码登录
    #[serde(default)]
    pub self_service_cookie: String,
    /// 最近一次自助服务会话验证成功的 UTC 秒级时间戳；跨进程重启后用于判断是否可能过期
    #[serde(default)]
    pub self_service_session_at: u64,
    /// 上次校验发现已保存的浏览器会话已过期/失效，界面需提示重新导入而非显示「已导入」
    #[serde(default)]
    pub self_service_session_expired: bool,
    #[serde(default = "default_device_refresh_sec")]
    pub device_refresh_sec: u64,
    pub log_limit: usize,
    pub appearance: u8,
    /// 调试模式：默认关闭，隐藏技术日志与诊断细节；在关于 / 设置版本号深层入口连点开启
    #[serde(default)]
    pub debug_mode: bool,
    pub reduce_motion: bool,
    /// 勿扰时段：暂停自动探测/自愈与通知，手动操作不受影响
    #[serde(default)]
    pub quiet_enabled: bool,
    #[serde(default = "default_quiet_start")]
    pub quiet_start_hour: u8,
    #[serde(default = "default_quiet_end")]
    pub quiet_end_hour: u8,
}

fn default_quiet_start() -> u8 {
    23
}

fn default_quiet_end() -> u8 {
    7
}

fn default_school_id() -> String {
    schools::hust().id
}

fn default_auth_cooldown_sec() -> u64 {
    30
}

fn default_auth_window_max() -> u32 {
    6
}

fn default_true() -> bool {
    true
}

fn default_wifi_cooldown_sec() -> u64 {
    60
}

fn default_self_service_url() -> String {
    "http://myself.hust.edu.cn:8080/selfservice/".into()
}

fn default_device_refresh_sec() -> u64 {
    120
}

impl Default for Config {
    fn default() -> Self {
        let s = schools::hust();
        Self {
            schema_version: CONFIG_SCHEMA_VERSION,
            school_id: s.id.into(),
            school_onboarded: false,
            enabled: true,
            username: String::new(),
            password: String::new(),
            portal_base: s.portal_base.into(),
            portal_url: s.portal_url.into(),
            check_targets: s.check_targets.iter().map(|x| x.to_string()).collect(),
            online_marker: s.online_marker.into(),
            idle_interval_sec: 15,
            offline_interval_sec: 5,
            max_backoff_sec: 60,
            timeout_sec: 3,
            keepalive: false,
            keepalive_interval_sec: 600,
            max_failures: 5,
            auth_cooldown_sec: 30,
            auth_window_max: 6,
            jitter: true,
            notify: true,
            wifi_reconnect: true,
            wifi_ssid: String::new(),
            wifi_reconnect_cooldown_sec: 60,
            self_service_url: default_self_service_url(),
            self_service_username: String::new(),
            self_service_password: String::new(),
            self_service_saved_password: String::new(),
            self_service_cookie: String::new(),
            self_service_session_at: 0,
            self_service_session_expired: false,
            device_refresh_sec: 120,
            log_limit: 400,
            appearance: 0,
            debug_mode: false,
            reduce_motion: true,
            quiet_enabled: false,
            quiet_start_hour: default_quiet_start(),
            quiet_end_hour: default_quiet_end(),
        }
    }
}

impl Config {
    /// UTC+8 当前是否处于勿扰时段；起止相同视为全天勿扰
    pub fn quiet_active(&self) -> bool {
        if !self.quiet_enabled {
            return false;
        }
        let (s, e) = (self.quiet_start_hour % 24, self.quiet_end_hour % 24);
        if s == e {
            return true;
        }
        let hour = ((crate::history::now_epoch() + 8 * 3600) / 3600 % 24) as u8;
        if s < e {
            hour >= s && hour < e
        } else {
            hour >= s || hour < e
        }
    }

    pub fn quiet_label(&self) -> String {
        format!("{:02}:00 – {:02}:00", self.quiet_start_hour, self.quiet_end_hour)
    }
}

/// 统一的数据目录：Windows 下学校专属 exe 放在 <data>/schools/<id>/，配置仍集中在 <data>；
/// macOS 的 .app 包内不可写，配置落到 ~/Library/Application Support/CampusGuard。
pub fn data_dir() -> PathBuf {
    if let Some(dir) = DATA_DIR_OVERRIDE.get() {
        return dir.clone();
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("CampusGuard");
        }
    }
    let dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    if dir.parent().and_then(|p| p.file_name()).and_then(|n| n.to_str()) == Some("schools") {
        if let Some(root) = dir.parent().and_then(|p| p.parent()) {
            return root.to_path_buf();
        }
    }
    dir
}

/// 确保数据目录存在（macOS 首次运行时 Application Support 下尚无应用目录）
pub fn ensure_data_dir() -> std::io::Result<PathBuf> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn config_path() -> PathBuf {
    data_dir().join("config.json")
}

impl Config {
    pub fn load() -> Self {
        let path = config_path();
        if let Some(mut cfg) = crate::store::read_json_with_backup::<Self>(&path) {
                let migrated = cfg.migrate();
                // 旧版 config.json 可能仍含明文凭据：优先迁移进系统保险箱并重写脱敏配置。
                // 若保险箱不可用则保留原文件，避免用户凭据丢失。
                if !crate::secrets::stores_in_config() {
                    let provider = crate::secrets::provider();
                    if cfg.has_plaintext_secrets() {
                        if crate::secrets::store_config_secrets(&cfg, provider).is_ok() {
                            let redacted = cfg.redacted_for_disk();
                            let _ = crate::store::atomic_write_json(&path, &redacted);
                        }
                    }
                    // 旧配置迁移后仍可能有空字段需要从保险箱补全
                    crate::secrets::load_config_secrets(&mut cfg, provider);
                }
                if migrated {
                    let _ = cfg.save();
                }
                // 「切换学校」会临时置 school_onboarded=false 进入登录页；
                // 若中途退出且仍保留同一学校的完整凭据，重启后自动恢复，避免开机自启与状态展示失效
                if !cfg.school_onboarded
                    && !cfg.username.trim().is_empty()
                    && !cfg.password.is_empty()
                    && !cfg.portal_base.trim().is_empty()
                {
                    let matches_school = crate::schools::find(
                        &crate::schools::load_all(),
                        &cfg.school_id,
                    )
                    .map(|s| {
                        s.portal_base.trim_end_matches('/').eq_ignore_ascii_case(
                            cfg.portal_base.trim_end_matches('/'),
                        )
                    })
                    .unwrap_or(false);
                    if matches_school {
                        cfg.school_onboarded = true;
                        let _ = cfg.save();
                    }
                }
                // 保留本机运行时探测到的 queryString：设备已在线时网关不再强制门户重定向，
                // 若启动时清空会导致手动认证、保活与 getOnlineUserInfo 回退全部拿不到参数。
                // 切换学校/门户地址时由 apply_school / apply_portal_base 清理；探测拿到新参数时覆写。
                if !cfg.portal_url.trim().is_empty()
                    && !cfg
                        .portal_url
                        .to_ascii_lowercase()
                        .starts_with(&cfg.portal_base.to_ascii_lowercase())
                {
                    cfg.clear_portal_query();
                    let _ = cfg.save();
                }
                return cfg;
        }
        // 首次运行：从旧版 Python 配置迁移账号密码与门户地址
        let mut dir = Some(data_dir());
        let mut legacy = None;
        for _ in 0..5 {
            let Some(d) = dir else { break };
            let candidate = d.join("campus-autologin").join("campus_config.json");
            if candidate.exists() {
                legacy = Some(candidate);
                break;
            }
            dir = d.parent().map(|p| p.to_path_buf());
        }
        let mut cfg = Self::default();
        if let Some(legacy) = legacy {
            if let Ok(text) = std::fs::read_to_string(&legacy) {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                    if let Some(s) = v.get("username").and_then(|x| x.as_str()) {
                        cfg.username = s.to_string();
                    }
                    if let Some(s) = v.get("password").and_then(|x| x.as_str()) {
                        cfg.password = s.to_string();
                    }
                    if let Some(s) = v.get("portal_base").and_then(|x| x.as_str()) {
                        cfg.portal_base = s.to_string();
                    }
                    if let Some(s) = v.get("portal_url").and_then(|x| x.as_str()) {
                        cfg.portal_url = s.to_string();
                    }
                }
            }
        }
        let _ = cfg.save();
        cfg
    }

    /// 落盘用副本：清空所有敏感字段；真正保存到系统保险箱后仅写此副本。
    pub fn redacted_for_disk(&self) -> Self {
        let mut cfg = self.clone();
        cfg.password.clear();
        cfg.self_service_password.clear();
        cfg.self_service_saved_password.clear();
        cfg.self_service_cookie.clear();
        cfg
    }

    pub fn has_plaintext_secrets(&self) -> bool {
        !self.password.is_empty()
            || !self.self_service_password.is_empty()
            || !self.self_service_saved_password.is_empty()
            || !self.self_service_cookie.is_empty()
    }

    /// 幂等迁移：把旧 schema 配置升级到当前版本；返回是否发生迁移。
    pub fn migrate(&mut self) -> bool {
        if self.schema_version >= CONFIG_SCHEMA_VERSION {
            return false;
        }
        // v0 -> v1：凭据改由系统保险箱保存（桌面已实现），并为新字段补齐默认值。
        // 反序列化时 serde(default) 已补全新字段；凭据迁移在 Config::load 中完成。
        self.schema_version = CONFIG_SCHEMA_VERSION;
        true
    }

    pub fn save(&self) -> std::io::Result<()> {
        ensure_data_dir()?;
        let path = config_path();
        let provider = crate::secrets::provider();
        if provider.stores_in_config() {
            // 移动端原生保险箱桥接前保持旧行为（凭据仍随 config.json 保存）
            return crate::store::atomic_write_json(&path, self);
        }
        crate::secrets::store_config_secrets(self, provider)?;
        let persisted = self.redacted_for_disk();
        crate::store::atomic_write_json(&path, &persisted)
    }

    /// 切换学校时套用该校默认门户、探针与判据，保留账号与调优参数
    pub fn apply_school(&mut self, id: &str, all: &[schools::SchoolProfile]) -> bool {
        let Some(s) = schools::find(all, id) else { return false };
        self.school_id = s.id.clone();
        // 切换学校后需重新确认门户与账号登录，避免沿用上一所学校的会话配置
        self.school_onboarded = false;
        // 运行时学校参数统一经由声明式 SchoolAdapter 编译，避免 UI/核心各自维护一份学校逻辑。
        // 内置适配器优先，自定义档案再走 from_profile；这样 HUST 的历史端口等细节不会丢失。
        let adapter = crate::adapter::SchoolAdapter::builtin(s.id.trim())
            .unwrap_or_else(|| crate::adapter::SchoolAdapter::from_profile(s));
        self.portal_base = adapter.portal.base;
        self.portal_url = adapter.portal.index_url;
        self.check_targets = adapter.probes;
        self.online_marker = adapter.online_marker;
        self.self_service_url = adapter
            .self_service
            .as_ref()
            .map(|ss| ss.normalized_base())
            .unwrap_or_default();
        // 自助服务会话与已保存的统一身份认证密码绑定原学校，切换学校后必须清空，避免误用旧校凭据
        self.self_service_cookie.clear();
        self.self_service_saved_password.clear();
        self.self_service_session_at = 0;
        self.self_service_session_expired = false;
        true
    }

    /// 记录本次探测/重定向拿到的最新门户 queryString（wlanuserip/mac 等与当前设备绑定）
    pub fn remember_portal_query(&mut self, qs: &str) -> bool {
        let qs = qs.trim();
        if qs.is_empty() {
            return false;
        }
        let base = self.portal_base.trim_end_matches('/');
        let url = format!("{base}/index.jsp?{qs}");
        if self.portal_url == url {
            false
        } else {
            self.portal_url = url;
            true
        }
    }

    /// 显式修改门户基础地址；基础地址变化时丢弃旧门户的 queryString，等待新门户重新下发
    pub fn apply_portal_base(&mut self, base: &str) {
        let base = base.trim();
        if base.is_empty() {
            return;
        }
        let base = if base.ends_with('/') {
            base.to_string()
        } else {
            format!("{base}/")
        };
        if !self.portal_base.eq_ignore_ascii_case(&base) {
            self.portal_base = base;
            self.clear_portal_query();
        }
    }

    /// 清空 queryString，仅保留门户入口，避免用其他设备/旧会话的参数认证
    pub fn clear_portal_query(&mut self) {
        let base = self.portal_base.trim_end_matches('/').to_string();
        self.portal_url = format!("{base}/index.jsp");
    }
}

pub fn clamp(mut cfg: Config) -> Config {
    let all = schools::load_all();
    if schools::find(&all, &cfg.school_id).is_none() {
        cfg.school_id = schools::hust().id;
    }
    cfg.idle_interval_sec = cfg.idle_interval_sec.clamp(5, 3600);
    cfg.offline_interval_sec = cfg.offline_interval_sec.clamp(2, 300);
    cfg.max_backoff_sec = cfg.max_backoff_sec.clamp(cfg.offline_interval_sec, 900);
    cfg.timeout_sec = cfg.timeout_sec.clamp(1, 20);
    // 防封策略：门户自动保活与周期性账号刷新已永久停用。
    // 守护只做外网连通性探测；仅在掉线需要认证，或用户手动刷新账号/设备时访问学校接口。
    // 字段保留用于兼容旧版 config.json，但运行时一律关闭。
    cfg.keepalive = false;
    cfg.keepalive_interval_sec = cfg.keepalive_interval_sec.clamp(60, 7200);
    cfg.max_failures = cfg.max_failures.clamp(1, 50);
    cfg.auth_cooldown_sec = cfg.auth_cooldown_sec.clamp(5, 600);
    cfg.auth_window_max = cfg.auth_window_max.clamp(2, 30);
    cfg.wifi_reconnect_cooldown_sec = cfg.wifi_reconnect_cooldown_sec.clamp(10, 600);
    cfg.wifi_ssid = cfg.wifi_ssid.trim().to_string();
    cfg.device_refresh_sec = cfg.device_refresh_sec.clamp(30, 1800);
    cfg.self_service_url = cfg.self_service_url.trim().to_string();
    cfg.self_service_username = cfg.self_service_username.trim().to_string();
    cfg.self_service_password = cfg.self_service_password.trim().to_string();
    cfg.log_limit = cfg.log_limit.clamp(20, 1000);
    cfg.quiet_start_hour %= 24;
    cfg.quiet_end_hour %= 24;
    if !cfg.portal_base.ends_with('/') {
        cfg.portal_base.push('/');
    }
    cfg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remember_portal_query_replaces_stale_sample() {
        let mut cfg = Config::default();
        let qs = "wlanuserip=device-a&mac=device-a";
        assert!(cfg.remember_portal_query(qs));
        assert!(cfg.portal_url.ends_with(&format!("/index.jsp?{qs}")));
        assert!(!cfg.remember_portal_query(qs));
    }

    #[test]
    fn changing_portal_base_clears_old_query() {
        let mut cfg = Config::default();
        cfg.remember_portal_query("wlanuserip=old&mac=old");
        cfg.apply_portal_base("http://10.0.0.1:8080/eportal");
        assert_eq!(cfg.portal_base, "http://10.0.0.1:8080/eportal/");
        assert_eq!(cfg.portal_url, "http://10.0.0.1:8080/eportal/index.jsp");
    }

    #[test]
    fn clamp_always_disables_auto_portal_keepalive() {
        let mut cfg = Config::default();
        cfg.keepalive = true;
        cfg.keepalive_interval_sec = 600;
        let clamped = clamp(cfg);
        assert!(!clamped.keepalive);
        assert_eq!(clamped.keepalive_interval_sec, 600);
    }

    #[test]
    fn apply_school_syncs_adapter_self_service_url() {
        let all = crate::schools::load_all();
        let mut cfg = Config::default();
        assert!(cfg.apply_school("hust", &all));
        assert_eq!(cfg.self_service_url, "http://myself.hust.edu.cn:8080/selfservice/");
        assert!(cfg.self_service_url.contains(":8080"), "HUST 自助服务保留历史端口");

        let mut custom = crate::schools::hust();
        custom.id = "demo-univ".into();
        custom.name = "示例大学".into();
        custom.short = "示例".into();
        custom.self_service = "http://self.demo.edu.cn:8080/selfservice".into();
        if let Some(p) = all.iter().find(|p| p.id == "hust") {
            custom.portal_base = p.portal_base.clone();
            custom.portal_url = p.portal_url.clone();
        }
        let custom_all = vec![custom];
        assert!(cfg.apply_school("demo-univ", &custom_all));
        assert_eq!(cfg.self_service_url, "http://self.demo.edu.cn:8080/selfservice/");
        assert!(cfg.self_service_cookie.is_empty());

        // 切回 HUST 能恢复内置适配器地址
        assert!(cfg.apply_school("hust", &all));
        assert_eq!(cfg.self_service_url, "http://myself.hust.edu.cn:8080/selfservice/");
    }
}
