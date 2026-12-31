use crate::history::{fmt_epoch, now_epoch, Cause};
use crate::net::AccountInfo;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

const STATE_VERSION: u32 = 1;
const MAX_DAILY_DAYS: usize = 90;

/// 按 UTC+8 自然日聚合的可观测性采样，用于生成日报 / 周报卡片
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DailyMetric {
    #[serde(default)]
    pub checks: u64,
    #[serde(default)]
    pub online_checks: u64,
    #[serde(default)]
    pub heals: u64,
    #[serde(default)]
    pub failures: u64,
    #[serde(default)]
    pub keepalives: u64,
    #[serde(default)]
    pub disconnects: u64,
    #[serde(default)]
    pub offline_sec: u64,
}

impl DailyMetric {
    pub fn record_check(&mut self, online: bool) {
        self.checks = self.checks.saturating_add(1);
        if online {
            self.online_checks = self.online_checks.saturating_add(1);
        }
    }

    pub fn record_heal(&mut self) {
        self.heals = self.heals.saturating_add(1);
    }

    pub fn record_failure(&mut self) {
        self.failures = self.failures.saturating_add(1);
    }

    pub fn record_keepalive(&mut self) {
        self.keepalives = self.keepalives.saturating_add(1);
    }

    pub fn record_disconnect(&mut self, offline_sec: u64) {
        self.disconnects = self.disconnects.saturating_add(1);
        self.offline_sec = self.offline_sec.saturating_add(offline_sec);
    }
}

/// worker 运行态快照：重启后恢复计数、日志、账号信息、防封冷却与保活节拍
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PersistedState {
    pub version: u32,
    pub saved_epoch: u64,
    pub checks: u64,
    pub heals: u64,
    pub failures: u32,
    pub keepalives: u64,
    pub last_check: String,
    pub last_auth: String,
    pub account: Option<AccountInfo>,
    pub account_at: String,
    pub logs: Vec<String>,
    pub linkdown_streak: u32,
    /// 近 5 分钟内的认证时刻（UTC 秒），用于跨重启保留防封频次窗口
    pub auth_times: Vec<u64>,
    pub last_auth_epoch: Option<u64>,
    pub last_keepalive_epoch: Option<u64>,
    /// 累计守护时长（跨重启求和）
    pub uptime_sec: u64,
    /// 最近一次网络探测状态（online / portal / linkdown），供移动端冷启动展示
    #[serde(default)]
    pub last_status: String,
    #[serde(default)]
    pub last_detail: String,
    /// 最近 90 个自然日的守护采样（日报 / 周报数据源）
    #[serde(default)]
    pub daily: BTreeMap<String, DailyMetric>,
}

impl Default for PersistedState {
    fn default() -> Self {
        Self {
            version: STATE_VERSION,
            saved_epoch: 0,
            checks: 0,
            heals: 0,
            failures: 0,
            keepalives: 0,
            last_check: String::new(),
            last_auth: String::new(),
            account: None,
            account_at: String::new(),
            logs: Vec::new(),
            linkdown_streak: 0,
            auth_times: Vec::new(),
            last_auth_epoch: None,
            last_keepalive_epoch: None,
            uptime_sec: 0,
            last_status: String::new(),
            last_detail: String::new(),
            daily: BTreeMap::new(),
        }
    }
}

/// UTC+8 自然日键 YYYY-MM-DD
pub fn day_key(epoch: u64) -> String {
    let text = fmt_epoch(epoch);
    text[..10].to_string()
}

pub fn today_key() -> String {
    day_key(now_epoch())
}

/// UI 偏好单独存盘，避免与 worker 状态并发写冲突
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct UiState {
    pub tab: String,
    pub history_filter: Option<Cause>,
}

pub fn state_path() -> PathBuf {
    crate::config::data_dir().join("guard_state.json")
}

pub fn ui_state_path() -> PathBuf {
    crate::config::data_dir().join("ui_state.json")
}

/// 原子写入：先写临时文件再替换，降低意外退出损坏 JSON 的概率
pub fn write_json<T: Serialize>(path: &PathBuf, value: &T) {
    let text = serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".into());
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, &text).is_ok() {
        if std::fs::rename(&tmp, path).is_err() {
            // Windows 上目标存在时 rename 偶尔失败，删除后重试一次
            let _ = std::fs::remove_file(path);
            if std::fs::rename(&tmp, path).is_err() {
                let _ = std::fs::write(path, &text);
            }
        }
    } else {
        let _ = std::fs::write(path, &text);
    }
}

impl PersistedState {
    pub fn load() -> Self {
        std::fs::read_to_string(state_path())
            .ok()
            .and_then(|s| serde_json::from_str::<Self>(&s).ok())
            .filter(|s| s.version == STATE_VERSION)
            .unwrap_or_default()
    }

    pub fn save(&self) {
        write_json(&state_path(), self);
    }

    pub fn today_mut(&mut self) -> &mut DailyMetric {
        self.daily.entry(today_key()).or_default()
    }

    pub fn record_check(&mut self, online: bool) {
        self.today_mut().record_check(online);
    }

    pub fn record_heal(&mut self) {
        self.today_mut().record_heal();
    }

    pub fn record_failure(&mut self) {
        self.today_mut().record_failure();
    }

    pub fn record_keepalive(&mut self) {
        self.today_mut().record_keepalive();
    }

    pub fn record_disconnect(&mut self, offline_sec: u64) {
        self.today_mut().record_disconnect(offline_sec);
    }

    pub fn trim_daily(&mut self) {
        while self.daily.len() > MAX_DAILY_DAYS {
            if let Some(oldest) = self.daily.keys().next().cloned() {
                self.daily.remove(&oldest);
            } else {
                break;
            }
        }
    }
}

impl UiState {
    pub fn load() -> Self {
        std::fs::read_to_string(ui_state_path())
            .ok()
            .and_then(|s| serde_json::from_str::<Self>(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        write_json(&ui_state_path(), self);
    }
}

pub fn now_hms() -> String {
    let total = now_epoch() + 8 * 3600; // UTC+8
    let h = (total / 3600) % 24;
    let m = (total / 60) % 60;
    let s = total % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_roundtrip() {
        let mut st = PersistedState::default();
        st.checks = 123;
        st.heals = 4;
        st.logs.push("[10:00:00] 会话保活完成".into());
        st.auth_times = vec![now_epoch() - 5, now_epoch() - 20];
        let text = serde_json::to_string(&st).unwrap();
        let back: PersistedState = serde_json::from_str(&text).unwrap();
        assert_eq!(back.checks, 123);
        assert_eq!(back.heals, 4);
        assert_eq!(back.auth_times.len(), 2);
    }
}
