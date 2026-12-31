use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const MAX_RECORDS: usize = 200;

/// 断线原因分类：把「被其他设备挤掉」与「会话自然失活 / 链路中断」明确区分
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    /// 同账号其他设备登录导致本机被抢占下线
    Evicted,
    /// 门户拦截但无抢占证据：网关定时下线、计费到期或会话超时
    SessionExpired,
    /// 本地链路 / DNS 不可达
    LinkDown,
}

impl Cause {
    pub fn label(self) -> &'static str {
        match self {
            Cause::Evicted => "被其他设备挤掉",
            Cause::SessionExpired => "会话自动失活",
            Cause::LinkDown => "链路中断",
        }
    }

}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DisconnectEvent {
    pub id: u64,
    pub started_epoch: u64,
    pub started_at: String,
    pub cause: Cause,
    pub label: String,
    pub detail: String,
    /// 门户下发的抢占 / 下线原文证据（无则为空）
    pub evidence: String,
    pub recovered_at: Option<String>,
    pub offline_sec: Option<u64>,
    /// 恢复方式：自动自愈 / 冷却后自愈 / 手动重连 / 进行中
    pub heal: String,
}

impl DisconnectEvent {
    pub fn is_open(&self) -> bool {
        self.recovered_at.is_none()
    }
}

pub fn history_path() -> PathBuf {
    crate::config::data_dir().join("disconnect_history.json")
}

/// UTC+8 时间戳格式化为 YYYY-MM-DD HH:MM:SS（纯整数运算，无外部依赖）
pub fn fmt_epoch(epoch: u64) -> String {
    let z = epoch as i64 + 8 * 3600;
    let days = z.div_euclid(86400);
    let secs = z.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + i64::from(m <= 2), m as u32, d as u32)
}

pub fn now_epoch() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 断线记录簿：常驻 worker 单线程独占，每次开/闭事件即刻落盘
#[derive(Clone, Debug, Default)]
pub struct History {
    pub events: Vec<DisconnectEvent>,
    next_id: u64,
}

impl History {
    pub fn load() -> Self {
        let mut h = Self {
            events: Vec::new(),
            next_id: 1,
        };
        if let Ok(text) = std::fs::read_to_string(history_path()) {
            if let Ok(mut events) = serde_json::from_str::<Vec<DisconnectEvent>>(&text) {
                events.sort_by(|a, b| b.id.cmp(&a.id));
                events.truncate(MAX_RECORDS);
                h.next_id = events.iter().map(|e| e.id + 1).max().unwrap_or(1);
                h.events = events;
            }
        }
        h
    }

    pub fn save(&self) {
        let text = serde_json::to_string_pretty(&self.events).unwrap_or_else(|_| "[]".into());
        let path = history_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, text);
    }

    pub fn open(&mut self, cause: Cause, detail: String, evidence: String) -> &DisconnectEvent {
        let epoch = now_epoch();
        let ev = DisconnectEvent {
            id: self.next_id,
            started_epoch: epoch,
            started_at: fmt_epoch(epoch),
            cause,
            label: cause.label().into(),
            detail,
            evidence,
            recovered_at: None,
            offline_sec: None,
            heal: "进行中".into(),
        };
        self.next_id += 1;
        self.events.insert(0, ev);
        self.trim();
        self.save();
        &self.events[0]
    }

    pub fn close(&mut self, id: u64, heal: &str) -> Option<&DisconnectEvent> {
        let now = now_epoch();
        if let Some(ev) = self.events.iter_mut().find(|e| e.id == id && e.is_open()) {
            ev.recovered_at = Some(fmt_epoch(now));
            ev.offline_sec = Some(now.saturating_sub(ev.started_epoch));
            ev.heal = heal.into();
        }
        self.save();
        self.events.iter().find(|e| e.id == id)
    }

    /// 断线持续期间若拿到更强证据（如认证拒绝信息），可升级原因并补充证据
    pub fn enrich(&mut self, id: u64, cause: Cause, detail: String, evidence: String) -> bool {
        let mut changed = false;
        if let Some(ev) = self.events.iter_mut().find(|e| e.id == id && e.is_open()) {
            // 被挤掉优先级最高；已判定被挤掉后不被普通门户拦截覆盖
            if ev.cause == Cause::Evicted && cause != Cause::Evicted {
                return false;
            }
            if ev.cause != cause {
                ev.cause = cause;
                ev.label = cause.label().into();
                changed = true;
            }
            if ev.detail != detail {
                ev.detail = detail;
                changed = true;
            }
            if !evidence.is_empty() && ev.evidence != evidence {
                ev.evidence = evidence;
                changed = true;
            }
        }
        if changed {
            self.save();
        }
        changed
    }

    pub fn clear(&mut self) {
        self.events.clear();
        self.next_id = 1;
        self.save();
    }

    fn trim(&mut self) {
        while self.events.len() > MAX_RECORDS {
            self.events.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fmt_epoch_utc8() {
        assert_eq!(fmt_epoch(0), "1970-01-01 08:00:00");
        assert_eq!(fmt_epoch(1_767_000_000), "2025-12-29 17:20:00");
    }

    #[test]
    fn classify_labels() {
        assert_eq!(Cause::Evicted.label(), "被其他设备挤掉");
        assert_eq!(Cause::SessionExpired.label(), "会话自动失活");
        assert_eq!(Cause::LinkDown.label(), "链路中断");
    }
}
