//! 移动端共享业务层：Android JNI 与 iOS Swift 通过 C ABI 调用同一套 JSON 接口。
//! 所有门户探测、认证、保活、自助服务与状态持久化逻辑复用桌面端核心，不重复实现。

use crate::config::{self, clamp, Config};
use crate::history::now_epoch;
use crate::net::{self, NetStatus};
use crate::schools;
use crate::selfservice::{self, DeviceAction, OnlineDevice};
use crate::state::{now_hms, PersistedState};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64[((n >> 18) & 63) as usize] as char);
        out.push(B64[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { B64[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { B64[(n & 63) as usize] as char } else { '=' });
    }
    out
}

pub struct MobileCore {
    cfg: Config,
    state: PersistedState,
    cas: Option<selfservice::CasChallenge>,
    last_keepalive: Option<Instant>,
    last_account: Option<Instant>,
    last_net: (String, String),
}

impl MobileCore {
    pub fn new(data_dir: &str) -> Self {
        if !data_dir.is_empty() {
            config::set_data_dir_override(data_dir);
        }
        let cfg = clamp(Config::load());
        let state = PersistedState::load();
        Self {
            cfg,
            state,
            cas: None,
            last_keepalive: None,
            last_account: None,
            last_net: ("待探测".into(), "启动后自动检测网络".into()),
        }
    }

    fn log(&mut self, text: impl std::fmt::Display) {
        let line = format!("[{}] {text}", now_hms());
        self.state.logs.push(line);
        let limit = self.cfg.log_limit.clamp(20, 500);
        while self.state.logs.len() > limit {
            self.state.logs.remove(0);
        }
    }

    fn save(&mut self) {
        self.state.saved_epoch = now_epoch();
        self.state.save();
    }

    pub fn snapshot_json(&self) -> Value {
        let (status, label) = match self.last_net.0.as_str() {
            "online" => ("online", "在线"),
            "portal" => ("portal", "需要认证"),
            "linkdown" => ("linkdown", "链路断开"),
            _ => ("unknown", "待探测"),
        };
        json!({
            "status": status,
            "status_label": label,
            "detail": self.last_net.1,
            "config": self.cfg,
            "state": {
                "checks": self.state.checks,
                "heals": self.state.heals,
                "failures": self.state.failures,
                "keepalives": self.state.keepalives,
                "account": self.state.account,
                "last_check": self.state.last_check,
                "last_auth": self.state.last_auth,
                "uptime_sec": self.state.uptime_sec,
                "logs": self.state.logs,
            },
            "schools": schools::load_all(),
            "cooldown_remaining_sec": selfservice::cooldown_remaining(),
        })
    }

    fn do_probe(&mut self) -> Value {
        let (net_status, qs, detail) = net::probe(&self.cfg);
        self.state.checks += 1;
        self.state.last_check = now_hms();
        let mut action = "无变化".to_string();

        match net_status {
            NetStatus::Portal => {
                self.last_net = ("portal".into(), detail.clone());
                if !self.cfg.enabled {
                    action = "守护已暂停".into();
                    self.log(format_args!("探测：{detail}，守护已暂停"));
                } else if self.cfg.username.trim().is_empty() || self.cfg.password.is_empty() {
                    action = "未配置账号，请先在设置中登录".into();
                    self.log(format_args!("探测：{detail}，尚未配置校园网账号"));
                } else {
                    match net::login(&self.cfg, &qs) {
                        Ok(msg) => {
                            self.state.heals += 1;
                            self.state.last_auth = now_hms();
                            self.state.failures = 0;
                            action = format!("认证成功：{msg}");
                            self.log(format_args!("自愈成功：{msg}"));
                        }
                        Err(e) => {
                            self.state.failures = self.state.failures.saturating_add(1);
                            action = format!("认证失败：{e}");
                            self.log(format_args!("认证失败：{e}"));
                        }
                    }
                }
            }
            NetStatus::Online => {
                self.last_net = ("online".into(), detail.clone());
                let keepalive_due = self.last_keepalive.map(|t| t.elapsed() >= Duration::from_secs(self.cfg.keepalive_interval_sec)).unwrap_or(true);
                if self.cfg.keepalive && keepalive_due {
                    match net::keepalive(&self.cfg) {
                        Ok((_, account)) => {
                            self.state.keepalives += 1;
                            self.state.account = Some(account);
                            self.state.account_at = now_hms();
                            self.last_keepalive = Some(Instant::now());
                            self.last_account = Some(Instant::now());
                            action = "保活成功".into();
                            self.log("保活成功，已刷新在线账号信息");
                        }
                        Err(e) => {
                            action = format!("保活失败：{e}");
                            self.log(format_args!("保活失败：{e}"));
                        }
                    }
                } else if self.last_account.map(|t| t.elapsed() >= Duration::from_secs(60)).unwrap_or(true) {
                    if let Ok((_, account)) = net::get_online_info(&self.cfg) {
                        self.state.account = Some(account);
                        self.state.account_at = now_hms();
                        self.last_account = Some(Instant::now());
                        action = "已刷新账号信息".into();
                    }
                }
            }
            NetStatus::LinkDown => {
                self.last_net = ("linkdown".into(), detail.clone());
                action = "链路/DNS 暂不可达，等待下一次探测".into();
                self.log(detail);
            }
        }
        self.save();
        let mut out = self.snapshot_json();
        out["action"] = Value::String(action);
        out
    }

    fn do_login(&mut self, payload: &Value) -> Result<Value, String> {
        let portal = payload.get("portal_base").and_then(|v| v.as_str()).unwrap_or("").trim();
        let user = payload.get("username").and_then(|v| v.as_str()).unwrap_or("").trim();
        let pwd = payload.get("password").and_then(|v| v.as_str()).unwrap_or("");
        if user.is_empty() || pwd.is_empty() {
            return Err("请输入校园网账号和密码".into());
        }
        let mut cfg = self.cfg.clone();
        if let Some(sid) = payload.get("school_id").and_then(|v| v.as_str()) {
            cfg.apply_school(sid, &schools::load_all());
        }
        if !portal.is_empty() {
            let base = if portal.ends_with('/') { portal.to_string() } else { format!("{portal}/") };
            for s in schools::load_all() {
                if s.portal_base.trim_end_matches('/').eq_ignore_ascii_case(base.trim_end_matches('/')) {
                    cfg.apply_school(&s.id, &schools::load_all());
                    cfg.portal_base = base.clone();
                    cfg.portal_url = s.portal_url.clone();
                    break;
                }
            }
        }
        cfg.username = user.to_string();
        cfg.password = pwd.to_string();
        cfg.school_onboarded = true;
        self.cfg = clamp(cfg);
        let _ = self.cfg.save();
        self.last_account = None;
        self.log("已保存账号配置，开始认证");
        Ok(self.do_probe())
    }

    fn do_save_config(&mut self, payload: &Value) -> Result<Value, String> {
        let mut cfg: Config = serde_json::from_value(payload.clone())
            .map_err(|e| format!("配置格式错误：{e}"))?;
        cfg = clamp(cfg);
        cfg.save().map_err(|e| format!("保存配置失败：{e}"))?;
        self.cfg = cfg;
        Ok(self.snapshot_json())
    }

    fn do_devices(&mut self) -> Result<Value, String> {
        let list = selfservice::fetch_devices(&self.cfg)?;
        Ok(json!({ "devices": list }))
    }

    fn do_device_action(&mut self, payload: &Value) -> Result<Value, String> {
        let action = payload.get("action").and_then(|v| v.as_str()).unwrap_or("");
        let identifier = payload.get("identifier").and_then(|v| v.as_str()).unwrap_or("");
        let new_name = payload.get("new_name").and_then(|v| v.as_str()).unwrap_or("");
        let devices = selfservice::fetch_devices(&self.cfg)?;
        let dev: OnlineDevice = devices
            .into_iter()
            .find(|d| d.identifier == identifier)
            .ok_or_else(|| "未找到目标设备，请先刷新列表".to_string())?;
        let act = match action {
            "kick" => DeviceAction::Kick(dev),
            "cancel_nosense" => DeviceAction::CancelNoSense(dev),
            "rename" => DeviceAction::Rename { device: dev, new_name: new_name.to_string() },
            _ => return Err("未知的设备操作".into()),
        };
        let msg = selfservice::device_action(&self.cfg, &act)?;
        self.log(format_args!("设备操作成功：{msg}"));
        Ok(json!({ "message": msg }))
    }

    fn do_captcha_challenge(&mut self) -> Result<Value, String> {
        let ch = selfservice::cas_challenge(&self.cfg)?;
        let image = base64_encode(&ch.captcha);
        let degraded = ch.degraded;
        self.cas = Some(ch);
        Ok(json!({ "image_base64": image, "degraded": degraded }))
    }

    fn do_captcha_login(&mut self, code: &str) -> Result<Value, String> {
        let ch = self.cas.clone().ok_or_else(|| "请先获取验证码".to_string())?;
        let count = selfservice::login_cas_with_code(&mut self.cfg, &ch, code)?;
        let _ = self.cfg.save();
        self.cas = None;
        self.log(format_args!("统一身份认证登录成功，写入 {} 条会话", count));
        Ok(json!({ "imported": count, "config": self.cfg }))
    }

    /// 统一入口：所有方法返回 `{"ok":true,"data":...}` 或 `{"ok":false,"error":"..."}`
    pub fn call(&mut self, method: &str, payload: &str) -> String {
        let value: Value = if payload.trim().is_empty() { Value::Object(Default::default()) } else {
            match serde_json::from_str(payload) {
                Ok(v) => v,
                Err(e) => return json!({"ok": false, "error": format!("参数 JSON 解析失败：{e}")}).to_string(),
            }
        };
        let result: Result<Value, String> = match method {
            "snapshot" => Ok(self.snapshot_json()),
            "probe" => Ok(self.do_probe()),
            "login" => self.do_login(&value),
            "save_config" => self.do_save_config(&value),
            "select_school" => {
                let id = value.get("id").and_then(|v| v.as_str()).unwrap_or("");
                if self.cfg.apply_school(id, &schools::load_all()) {
                    let _ = self.cfg.save();
                    self.last_account = None;
                    Ok(self.snapshot_json())
                } else {
                    Err("未知的学校标识".into())
                }
            }
            "devices" => self.do_devices(),
            "device_action" => self.do_device_action(&value),
            "import_cookie" => {
                let cookie = value.get("cookie").and_then(|v| v.as_str()).unwrap_or("");
                match selfservice::import_cookie(&mut self.cfg, cookie) {
                    Ok(count) => {
                        let _ = self.cfg.save();
                        self.log(format_args!("浏览器 Cookie 导入：{count}"));
                        Ok(json!({ "imported": count, "config": self.cfg }))
                    }
                    Err(e) => Err(e),
                }
            }
            "captcha_challenge" => self.do_captcha_challenge(),
            "captcha_login" => {
                let code = value.get("code").and_then(|v| v.as_str()).unwrap_or("");
                self.do_captcha_login(code)
            }
            "clear_logs" => {
                self.state.logs.clear();
                self.save();
                Ok(self.snapshot_json())
            }
            _ => Err(format!("未知方法：{method}")),
        };
        match result {
            Ok(data) => json!({ "ok": true, "data": data }).to_string(),
            Err(error) => json!({ "ok": false, "error": error }).to_string(),
        }
    }

    pub fn call_str(&mut self, method: &str, payload: &str) -> String {
        self.call(method, payload)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_works() {
        assert_eq!(base64_encode(b"hello"), "aGVsbG8=");
        assert_eq!(base64_encode(b"a"), "YQ==");
    }
}
