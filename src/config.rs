use crate::schools;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// Windows 下创建子进程时不分配控制台窗口，避免 GUI 程序调用命令行工具时闪烁黑框
#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Serialize, Deserialize)]
pub struct Config {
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
    /// 自助服务密码；留空则不自动查询设备列表（避免误用门户密码触发账号锁定）
    #[serde(default)]
    pub self_service_password: String,
    /// 从已登录浏览器导入的自助服务会话 Cookie（如 JSESSIONID=...），优先于密码登录
    #[serde(default)]
    pub self_service_cookie: String,
    #[serde(default = "default_device_refresh_sec")]
    pub device_refresh_sec: u64,
    pub log_limit: usize,
    pub appearance: u8,
    pub reduce_motion: bool,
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
            keepalive: true,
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
            self_service_cookie: String::new(),
            device_refresh_sec: 120,
            log_limit: 120,
            appearance: 0,
            reduce_motion: true,
        }
    }
}

/// 统一的数据目录：学校专属 exe 放在 <data>/schools/<id>/，配置文件仍集中在 <data>
pub fn data_dir() -> PathBuf {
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

pub fn config_path() -> PathBuf {
    data_dir().join("config.json")
}

impl Config {
    pub fn load() -> Self {
        let path = config_path();
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(mut cfg) = serde_json::from_str::<Self>(&text) {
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
                return cfg;
            }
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

    pub fn save(&self) -> std::io::Result<()> {
        std::fs::write(config_path(), serde_json::to_string_pretty(self).unwrap())
    }

    /// 切换学校时套用该校默认门户、探针与判据，保留账号与调优参数
    pub fn apply_school(&mut self, id: &str, all: &[schools::SchoolProfile]) -> bool {
        let Some(s) = schools::find(all, id) else { return false };
        self.school_id = s.id.clone();
        // 切换学校后需重新确认门户与账号登录，避免沿用上一所学校的会话配置
        self.school_onboarded = false;
        self.portal_base = s.portal_base.clone();
        self.portal_url = s.portal_url.clone();
        self.check_targets = s.check_targets.clone();
        self.online_marker = s.online_marker.clone();
        true
    }
}

pub fn startup_vbs() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(
        PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup")
            .join("CampusGuard.vbs"),
    )
}

const AUTOSTART_TASK: &str = "CampusGuard Autostart";

fn ps_exec(script: &str) -> std::io::Result<()> {
    let mut cmd = std::process::Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-WindowStyle",
        "Hidden",
        "-Command",
        script,
    ])
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output()?;
    if out.status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other("PowerShell 自启配置命令执行失败"))
    }
}

pub fn autostart_enabled() -> bool {
    // 计划任务优先；旧版 Startup 文件夹脚本仍兼容识别
    let task = ps_exec(&format!(
        "$t = Get-ScheduledTask -TaskName '{}' -ErrorAction Stop; if ($t.State -eq 'Disabled') {{ exit 1 }}",
        AUTOSTART_TASK
    ))
    .is_ok();
    task || startup_vbs().map(|p| p.exists()).unwrap_or(false)
}

pub fn set_autostart(enable: bool) -> std::io::Result<()> {
    let legacy = startup_vbs();
    if enable {
        let exe = std::env::current_exe()?;
        let exe = exe.to_string_lossy().replace('\'', "''");
        // 使用用户级登录计划任务：不依赖 WScript/Startup 文件夹脚本宿主，登录时直接启动 exe 并显示主窗口
        let script = format!(
            "$a = New-ScheduledTaskAction -Execute '{exe}'; \
             $t = New-ScheduledTaskTrigger -AtLogOn -User \"$env:USERDOMAIN\\$env:USERNAME\"; \
             $s = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable; \
             Register-ScheduledTask -TaskName '{AUTOSTART_TASK}' -Action $a -Trigger $t -Settings $s -Force | Out-Null"
        );
        ps_exec(&script)?;
        // 清理旧版 Startup 脚本，避免重复拉起
        if let Some(p) = legacy {
            if p.exists() {
                let _ = std::fs::remove_file(p);
            }
        }
    } else {
        let _ = ps_exec(&format!(
            "Unregister-ScheduledTask -TaskName '{AUTOSTART_TASK}' -Confirm:$false -ErrorAction SilentlyContinue"
        ));
        if let Some(p) = legacy {
            if p.exists() {
                std::fs::remove_file(p)?;
            }
        }
    }
    Ok(())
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
    cfg.log_limit = cfg.log_limit.clamp(20, 500);
    if !cfg.portal_base.ends_with('/') {
        cfg.portal_base.push('/');
    }
    cfg
}
