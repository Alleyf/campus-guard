//! 移动端共享业务层：Android JNI 与 iOS Swift 通过 C ABI 调用同一套 JSON 接口。
//! 所有门户探测、认证、保活、自助服务与状态持久化逻辑复用桌面端核心，不重复实现。

use crate::config::{self, clamp, Config};
use crate::diagnostics;
use crate::history::{now_epoch, History};
use crate::net::{self, NetStatus};
use crate::report::{self, Range};
use crate::schools;
use crate::selfservice::{self, DeviceAction, OnlineDevice};
use crate::state::{now_hms, PersistedState};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub(crate) fn base64_encode(data: &[u8]) -> String {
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

fn base64_decode_mobile(input: &str) -> Option<Vec<u8>> {
    let cleaned: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace() && *b != b'=')
        .collect();
    if cleaned.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(cleaned.len() / 4 * 3);
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;
    for b in cleaned {
        let v = match b {
            b'A'..=b'Z' => (b - b'A') as u32,
            b'a'..=b'z' => (b - b'a' + 26) as u32,
            b'0'..=b'9' => (b - b'0' + 52) as u32,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Some(out)
}

const AUTH_WINDOW_SECS: u64 = 300;

/// 在线账号信息是否属于当前认证账号（门户有时只回 user_name 或只回 user_id）
fn account_matches_user(acc: &net::AccountInfo, user: &str) -> bool {
    acc.user_id.eq_ignore_ascii_case(user)
        || acc.user_name.eq_ignore_ascii_case(user)
        || (acc.user_id.is_empty() && acc.user_name.is_empty())
}

fn wifi_block_reason(wifi: Option<bool>, current_ssid: &str, expected_ssid: &str) -> Option<String> {
    net::campus_network_block_reason(wifi, current_ssid, false, expected_ssid, "")
}

pub struct MobileCore {
    cfg: Config,
    state: PersistedState,
    cas: Option<selfservice::CasChallenge>,
    last_keepalive: Option<Instant>,
    last_keepalive_retry_at: Option<Instant>,
    keepalive_failures: u32,
    last_account: Option<Instant>,
    last_account_retry_at: Option<Instant>,
    last_auto_relogin: Option<Instant>,
    last_net: (String, String),
    last_gate_reason: String,
    last_portal_diag: String,
    /// 已在线（外网可达）但门户没有本机网页会话：常见于经路由器/热点共享出口或 802.1X 无感认证。
    /// 此时不再反复保活/重新认证，避免每轮探测刷错误日志；持续探测，网络切回门户认证后自动恢复。
    portal_detached: bool,
    network_wifi: Option<bool>,
    network_ssid: String,
    /// 原生层上报的物理 Wi‑Fi IPv4，用于标记当前设备并从自助服务补全在线会话
    local_ip: String,
    last_vpn_bypass: bool,
    started_at: Instant,
    /// 上次状态落盘时间：周期探测时若状态无变化，最多每 60 秒落盘一次，减少移动端闪存写入。
    last_save: Instant,
    /// 用户主动暂停自动守护的截止 UTC 秒（连接医生的「暂停 1 小时 / 到明天」）。
    paused_until: Option<u64>,
    /// 同账号多设备租约账本（Epic C）
    lease: crate::lease::LeaseBook,
    /// 设备列表缓存：(设备清单, 最近一次手动同步的 HH:MM:SS)。
    /// 进入设备页只展示缓存，不访问门户/自助服务；只有 manual=true 才真正请求。
    devices_cache: Option<(Vec<OnlineDevice>, String)>,
}

/// 日志滚动清理：始终只保留最新 limit 条，并限制单条长度，防止状态文件无限增长。
/// 启动加载、每次写入与每次落盘都会执行，等价于持续性的定期清理。
pub(crate) fn trim_logs(logs: &mut Vec<String>, limit: usize) {
    let keep = limit.clamp(20, 1000);
    if logs.len() > keep {
        let drop = logs.len() - keep;
        logs.drain(0..drop);
    }
    const MAX_LINE_CHARS: usize = 2000;
    for line in logs.iter_mut() {
        // 字符数不会超过 UTF-8 字节数；短行直接跳过，避免每次写日志都对全部历史做字符扫描。
        if line.len() <= MAX_LINE_CHARS {
            continue;
        }
        if line.chars().count() > MAX_LINE_CHARS {
            let cut: String = line.chars().take(MAX_LINE_CHARS).collect();
            *line = format!("{cut}…");
        }
    }
}

/// 日志脱敏：避免把个人门户参数、RSA 密文与会话 Cookie 原文写入可导出的历史记录
pub(crate) fn redact_log(text: &str) -> String {
    const KEYS: &[&str] = &[
        "wlanuserip=",
        "wlanacip=",
        "queryString=",
        "password=",
        "token=",
        "JSESSIONID=",
        "BIGipServerpool=",
    ];
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        let mut matched = 0;
        for k in KEYS {
            if i + k.len() <= bytes.len() && bytes[i..i + k.len()].eq_ignore_ascii_case(k.as_bytes()) {
                matched = k.len();
                break;
            }
        }
        if matched > 0 {
            out.push_str(&text[i..i + matched]);
            out.push_str("***");
            i += matched;
            while i < bytes.len()
                && !matches!(
                    bytes[i],
                    b'&' | b';' | b'"' | b'\'' | b'<' | b'>' | b' ' | b'\n' | b'\r'
                )
            {
                i += 1;
            }
        } else {
            let c = text[i..].chars().next().unwrap_or('?');
            out.push(c);
            i += c.len_utf8();
        }
    }
    out
}

impl MobileCore {
    pub fn new(data_dir: &str) -> Self {
        if !data_dir.is_empty() {
            config::set_data_dir_override(data_dir);
        }
        net::load_user_index_cache();
        let cfg = clamp(Config::load());
        let mut state = PersistedState::load();
        // 旧版本曾把自助服务兜底账号写入持久化状态；该数据不是门户会话，不能继续显示为「会话有效」。
        if state
            .account
            .as_ref()
            .map(|a| a.welcome_tip == "来自自助服务会话")
            .unwrap_or(false)
        {
            state.account = None;
            state.account_at.clear();
        }
        // 旧版本可能遗留大量历史日志，启动时立刻按上限裁剪，避免状态文件继续膨胀。
        trim_logs(&mut state.logs, cfg.log_limit);
        let last_net = if state.last_status.is_empty() {
            ("待探测".into(), "启动后自动检测网络".into())
        } else {
            (state.last_status.clone(), state.last_detail.clone())
        };
        let paused_until = state
            .paused_until
            .filter(|until| *until > crate::history::now_epoch());
        Self {
            cfg,
            state,
            cas: None,
            last_keepalive: None,
            last_keepalive_retry_at: None,
            keepalive_failures: 0,
            last_account: None,
            last_account_retry_at: None,
            last_auto_relogin: None,
            last_net,
            last_gate_reason: String::new(),
            last_portal_diag: String::new(),
            portal_detached: false,
            network_wifi: None,
            network_ssid: String::new(),
            local_ip: String::new(),
            last_vpn_bypass: false,
            started_at: Instant::now(),
            last_save: Instant::now(),
            paused_until,
            lease: crate::lease::LeaseBook::load_or_init(&config::data_dir()),
            devices_cache: None,
        }
    }

    /// 统一连接诊断（Epic B2）：把移动端采集到的客观证据交给 `connection::classify`，
    /// 四端共享同一套状态/层级/下一步结论。
    pub fn diagnosis(&self) -> crate::connection::Diagnosis {
        use crate::connection::{classify, AuthFailure, Evidence, LinkKind, OnlineProbe};
        let now = crate::history::now_epoch();
        let status = self.last_net.0.as_str();
        let link_up = self.network_wifi != Some(false) && !(status == "linkdown" && self.network_wifi.is_none());
        let has_ip = !self.local_ip.trim().is_empty() || self.network_wifi == Some(true);
        let online_probe = match status {
            "online" => OnlineProbe::ConfirmedOnline,
            "portal" => OnlineProbe::ConfirmedOffline,
            _ => OnlineProbe::Unknown,
        };
        let portal_reachable = match status {
            "online" | "portal" => Some(true),
            "linkdown" if link_up => Some(false),
            _ => None,
        };
        let connectivity_ok = match status {
            "online" => Some(true),
            "portal" | "linkdown" => Some(false),
            _ => None,
        };
        let auth_failure = if status == "portal" && self.state.failures >= self.cfg.max_failures {
            AuthFailure::RateLimited
        } else {
            AuthFailure::None
        };
        let ev = Evidence {
            link_up,
            link_kind: if self.network_wifi == Some(false) {
                LinkKind::None
            } else {
                LinkKind::Wifi
            },
            has_ip,
            portal_reachable,
            portal_http_status: None,
            online_probe,
            connectivity_ok,
            auth_failure,
            cooldown_until: self.paused_until.filter(|until| *until > now),
            now,
            suspended_by_peer: self.lease.is_yielding(&self.cfg.username, now),
        };
        classify(&ev)
    }

    fn pause_state(&self) -> Option<u64> {
        let now = crate::history::now_epoch();
        self.paused_until.filter(|until| *until > now)
    }

    fn do_pause_auto(&mut self, payload: &Value) -> Value {
        let now = crate::history::now_epoch();
        let mode = payload.get("mode").and_then(|v| v.as_str()).unwrap_or("hour");
        match mode {
            "resume" => self.paused_until = None,
            "tomorrow" => {
                // 次日 07:00（UTC+8）
                let local = now + 8 * 3600;
                let day_start = local - local % 86400;
                self.paused_until = Some(day_start + 86400 + 7 * 3600 - 8 * 3600);
            }
            _ => self.paused_until = Some(now + 3600),
        }
        self.log(match mode {
            "resume" => "已恢复自动守护".to_string(),
            "tomorrow" => "已暂停自动守护至明天 07:00".to_string(),
            _ => "已暂停自动守护 1 小时".to_string(),
        });
        self.save();
        self.snapshot_json()
    }

    fn log(&mut self, text: impl std::fmt::Display) {
        let line = format!("[{}] {}", now_hms(), redact_log(&text.to_string()));
        self.state.logs.push(line);
        trim_logs(&mut self.state.logs, self.cfg.log_limit);
    }

    fn save(&mut self) {
        let now = now_epoch();
        self.last_save = Instant::now();
        self.state.saved_epoch = now;
        self.state.last_status = self.last_net.0.clone();
        self.state.last_detail = self.last_net.1.clone();
        let mut st = self.state.clone();
        st.paused_until = self.paused_until.filter(|until| *until > now);
        trim_logs(&mut st.logs, self.cfg.log_limit);
        st.uptime_sec = self.state.uptime_sec.saturating_add(self.started_at.elapsed().as_secs());
        st.trim_daily();
        st.save();
    }

    fn remember_qs(&mut self, qs: &str) {
        if self.cfg.remember_portal_query(qs) {
            let _ = self.cfg.save();
        }
    }

    fn set_net(&mut self, status: &NetStatus, detail: &str) {
        if *status == NetStatus::Portal {
            self.state.account = None;
        }
        self.last_net = (status.key().into(), detail.to_string());
    }

    /// 移动端由原生层上报 Wi‑Fi/SSID/IP；仅明确处于校园网（校园 SSID 或 10.x 校园地址）才放行门户访问。
    /// SSID 未知时若本机 IP 不在校园网段，同样按“非校园网”阻断，避免蜂窝/家庭网络探测学校门户。
    fn wifi_block_reason(&self) -> Option<String> {
        net::campus_network_block_reason(
            self.network_wifi,
            &self.network_ssid,
            false,
            self.cfg.wifi_ssid.trim(),
            &self.local_ip,
        )
    }

    fn auth_gate(&mut self) -> Result<(), String> {
        let now = now_epoch();
        self.state
            .auth_times
            .retain(|&t| now.saturating_sub(t) < AUTH_WINDOW_SECS);
        if let Some(last) = self.state.last_auth_epoch {
            let until = last.saturating_add(self.cfg.auth_cooldown_sec);
            if now < until {
                return Err(format!(
                    "最小认证间隔 {} 秒防封限制，剩余 {} 秒",
                    self.cfg.auth_cooldown_sec,
                    until - now
                ));
            }
        }
        if self.state.auth_times.len() as u32 >= self.cfg.auth_window_max {
            let oldest = *self.state.auth_times.iter().min().unwrap_or(&now);
            let until = oldest.saturating_add(AUTH_WINDOW_SECS);
            return Err(format!(
                "{} 秒内认证已达 {} 次上限，防封冷却剩余 {} 秒",
                AUTH_WINDOW_SECS,
                self.cfg.auth_window_max,
                until.saturating_sub(now).max(1)
            ));
        }
        Ok(())
    }

    fn auth_record(&mut self) {
        let now = now_epoch();
        self.state.auth_times.push(now);
        self.state.last_auth_epoch = Some(now);
        self.last_gate_reason.clear();
    }

    fn gate_blocked(&mut self, reason: String) -> String {
        if self.last_gate_reason != reason {
            self.log(format!("防封策略拦截认证：{reason}"));
            self.last_gate_reason = reason.clone();
        }
        reason
    }

    fn log_portal_diag(&mut self) {
        let d = net::last_online_info_diag();
        if !d.is_empty() && d != self.last_portal_diag {
            self.last_portal_diag = d.clone();
            self.log(format!("门户会话诊断：{d}"));
        }
    }

    /// 刷新在线账号：直接走门户 getOnlineUserInfo（成功后页面 userIndex / 缓存 userIndex / 旧通道兜底）
    fn refresh_online_account(&mut self, attempts: u32) -> Result<String, String> {
        if let Some(reason) = self.wifi_block_reason() {
            return Err(format!("{reason}，已阻止访问校园门户"));
        }
        match net::get_online_info_with_retry(&self.cfg, attempts) {
            Ok((_, account)) => {
                self.state.account = Some(account);
                self.state.account_at = now_hms();
                self.last_account = Some(Instant::now());
                self.last_account_retry_at = None;
                self.portal_detached = false;
                Ok("已刷新账号信息".into())
            }
            Err(e) => {
                self.log_portal_diag();
                Err(e)
            }
        }
    }

    /// 已在线（外网可达）但门户查不到当前会话时，带着本机历史 queryString 重新向门户发起认证：
    /// 门户在已在线状态下对同账号/同设备重复认证会返回成功并下发新的 userIndex，
    /// 借此刷新门户会话、取回在线账号信息，而不是用自助服务数据替代门户会话。
    fn portal_relogin_while_online(&mut self, portal_err: &str) -> Result<String, String> {
        if let Some(block) = self.wifi_block_reason() {
            return Err(block);
        }
        let mut qs = {
            let saved_raw = net::query_from_url(&self.cfg.portal_url);
            let here = net::local_ip();
            if !saved_raw.is_empty() && net::query_is_for_here(&saved_raw, &here) {
                saved_raw
            } else {
                let fetched = net::fetch_portal_query(&self.cfg);
                if !fetched.is_empty() {
                    self.remember_qs(&fetched);
                }
                fetched
            }
        };
        let mut mab_note = String::new();
        if qs.is_empty() {
            // 门户无网页会话、且网关没有下发 queryString：常见于本机通过 HUST 无感认证（MAB）在线，
            // 认证由 AC 按 MAC 完成、门户侧天然没有 web 会话，重连也不会被网关拦截。
            // 先取消该账号在本机 MAC 上的无感认证绑定，再让网关重新拦截、走 web-portal 认证取回真实会话。
            let mac = net::local_mac();
            if mac.len() == 12 && mac != "020000000000" {
                match net::cancel_mab_binding(&self.cfg, &mac) {
                    Ok(msg) => {
                        self.log(format!("尝试取消本机无感认证绑定：{msg}"));
                        mab_note = format!("取消无感认证：{msg}");
                        if !msg.contains("失败") {
                            for wait_ms in [800u64, 1400u64, 3000u64] {
                                std::thread::sleep(std::time::Duration::from_millis(wait_ms));
                                let fetched = net::fetch_portal_query(&self.cfg);
                                if !fetched.is_empty() {
                                    self.remember_qs(&fetched);
                                    qs = fetched;
                                    break;
                                }
                            }
                        }
                    }
                    Err(e) => {
                        mab_note = format!("取消无感认证失败：{e}");
                        self.log(format!("尝试取消本机无感认证绑定失败：{e}"));
                    }
                }
            }
        }
        if qs.is_empty() {
            let diag = net::last_portal_fetch_diag();
            let mut detail = String::new();
            if !diag.is_empty() {
                detail.push_str(&format!("；探测：{diag}"));
            }
            if !mab_note.is_empty() {
                detail.push_str(&format!("；{mab_note}"));
            }
            if mab_note.contains("取消无感认证：") && !mab_note.contains("失败") {
                detail.push_str("；已取消本机无感认证，请重新连接 Wi‑Fi 后再试");
            }
            return Err(format!(
                "未获取到认证参数 queryString，无法向门户重新认证{detail}"
            ));
        }
        if let Err(gate) = self.auth_gate() {
            let reason = self.gate_blocked(gate);
            return Err(format!("自动重新认证被防封策略拦截：{reason}"));
        }
        self.log(format!(
            "门户未返回当前会话（{portal_err}），改向门户重新发起认证以刷新会话"
        ));
        self.auth_record();
        match net::login(&self.cfg, &qs) {
            Ok(msg) => Ok(self.refresh_after_login(&msg)),
            Err(e) => {
                self.state.failures = self.state.failures.saturating_add(1);
                self.state.record_failure();
                Err(e)
            }
        }
    }

    fn portal_detached_reason(&self) -> String {
        let ip = if self.local_ip.trim().is_empty() {
            net::local_ip()
        } else {
            self.local_ip.trim().to_string()
        };
        let who = if ip.is_empty() {
            "门户在线记录里没有本机".to_string()
        } else {
            format!("门户在线记录里没有本机（IP {ip}）")
        };
        let hint = if ip.starts_with("10.") {
            "，IP 在校园网 10.x 段但门户没有本机网页会话：通常是本机仍处于无感认证（MAC 免认证，HUST_WIRELESS / HUST_WIRELESS_2.4G 都可能出现），网关直接放行流量，ePortal 不会建立网页会话。请到「更多 → 自助服务」用统一身份认证密码登录（不是门户密码）→ 设备页找到本机并「取消无感认证」，或在 Safari 打开 myself.hust.edu.cn 关闭该设备的无感认证；随后关闭再重开 Wi‑Fi，打开门户完成一次网页登录再回 App"
        } else if !ip.is_empty() {
            "，且本机 IP 不在校园网 10.x 段，流量很可能经过路由器/热点/中继等 NAT 出口共享认证；该出口没有 ePortal 网页会话，App 无法向门户取得 userIndex/会话信息。请让手机直接连接学校 AP（HUST_WIRELESS / HUST_WIRELESS_2.4G，非 AUTO 无感网络），断开重连后再登录"
        } else {
            "；当前出口没有 ePortal 网页会话，App 无法向门户取得 userIndex/会话信息。请连接学校 AP（HUST_WIRELESS / HUST_WIRELESS_2.4G）后在门户完成登录"
        };
        format!("{who}{hint}")
    }

    /// 自动守护/保活发现“外网正常但门户查不到会话”时，有节流地尝试一次真实重新认证；
    /// 返回 None 表示不属于会话缺失、或仍在节流窗口内、或已确认当前出口无门户会话。
    fn maybe_online_relogin(&mut self, err: &str) -> Option<String> {
        if self.portal_detached {
            return None;
        }
        let missing = err.contains("未获取到在线会话")
            || err.contains("用户可能已经下线")
            || err.contains("获取用户信息失败")
            || err.contains("属于同账号其它设备");
        if !missing {
            return None;
        }
        let now = Instant::now();
        if self
            .last_auto_relogin
            .map(|t| now.duration_since(t) < Duration::from_secs(120))
            .unwrap_or(false)
        {
            return None;
        }
        self.last_auto_relogin = Some(now);
        self.log_portal_diag();
        match self.portal_relogin_while_online(err) {
            Ok(action) => Some(action),
            Err(re) => Some(format!("自动重新认证未成功：{re}")),
        }
    }

    fn refresh_after_login(&mut self, msg: &str) -> String {
        self.lease.record_online(&self.cfg.username, crate::history::now_epoch());
        let _ = self.lease.save(&config::data_dir());
        self.state.heals += 1;
        self.state.record_heal();
        self.state.last_auth = now_hms();
        self.state.failures = 0;
        self.last_gate_reason.clear();
        self.keepalive_failures = 0;
        self.last_keepalive_retry_at = None;
        self.state.account = None;
        self.log(format!("认证成功：{msg}"));
        let (s2, qs2, d2) = net::probe(&self.cfg);
        self.state.checks += 1;
        self.state.record_check(s2 == NetStatus::Online);
        self.remember_qs(&qs2);
        self.set_net(&s2, &d2);
        if s2 != NetStatus::Online {
            self.log(format!("认证后复核状态：{d2}"));
            return format!("认证返回成功：{msg}，但复核状态：{d2}");
        }
        match self.refresh_online_account(3) {
            Ok(note) => {
                self.log(note);
                format!("认证成功：{msg}")
            }
            Err(e) => {
                self.log(format!("认证成功但获取用户信息失败：{e}"));
                format!("认证成功：{msg}（获取用户信息失败：{e}）")
            }
        }
    }

    fn no_change_snapshot(&self, action: String, auth_ok: bool) -> Value {
        let mut out = self.snapshot_json();
        out["action"] = Value::String(action);
        out["auth_ok"] = Value::Bool(auth_ok);
        out
    }

    pub fn snapshot_json(&self) -> Value {
        let (status, label) = match self.last_net.0.as_str() {
            "online" => ("online", "在线"),
            "portal" => ("portal", "需要认证"),
            "linkdown" => ("linkdown", "链路断开"),
            _ => ("unknown", "待探测"),
        };
        let on_campus_wifi = self.wifi_block_reason().is_none();
        let has_account = self.state.account.is_some() && on_campus_wifi;
        let detached = status == "online"
            && on_campus_wifi
            && self.portal_detached
            && self.state.account.is_none();
        let (session_status, session_label) = if detached {
            ("detached", "无门户网页会话（出口已认证）")
        } else {
            net::session_view(status, has_account)
        };
        let diagnosis = self.diagnosis();
        let next_probe = match status {
            "online" => self.cfg.idle_interval_sec,
            "portal" => {
                let exp = self.state.failures.min(5);
                self.cfg
                    .offline_interval_sec
                    .saturating_mul(1u64 << exp)
                    .min(self.cfg.max_backoff_sec.max(self.cfg.idle_interval_sec))
                    .min(300)
            }
            "linkdown" => self.cfg.offline_interval_sec.max(10).min(300),
            _ => self.cfg.idle_interval_sec,
        };
        let session_label = if status == "online" && self.state.account.is_some() && !on_campus_wifi {
            "未确认（当前不在校园 Wi‑Fi）".to_string()
        } else {
            session_label.to_string()
        };
        let uptime_sec = self
            .state
            .uptime_sec
            .saturating_add(self.started_at.elapsed().as_secs());
        let auto_paused = self.cfg.enabled && self.state.failures >= self.cfg.max_failures;
        let account_ref = self.state.account.as_ref();
        let account_unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let shown_detail = if self.cfg.debug_mode {
            self.last_net.1.clone()
        } else {
            match status {
                "online" => String::new(),
                "portal" => "检测到校园网认证页面，正在等待完成认证".into(),
                "linkdown" => diagnostics::public_detail(&self.last_net.1, false),
                _ => "正在确认网络状态".into(),
            }
        };
        json!({
            "status": status,
            "status_label": label,
            "detail": shown_detail,
            "session_status": session_status,
            "session_label": session_label,
            "portal_session_detached": detached,
            "paused": auto_paused,
            "quiet_active": self.cfg.quiet_active(),
            "quiet_label": self.cfg.quiet_label(),
            "wifi_connected": self.network_wifi,
            "wifi_ssid": self.network_ssid,
            "local_ip": self.local_ip,
            "config": self.cfg,
            "state": {
                "checks": self.state.checks,
                "heals": self.state.heals,
                "failures": self.state.failures,
                "keepalives": self.state.keepalives,
                "account": self.state.account,
                "account_at": self.state.account_at,
                "last_check": self.state.last_check,
                "last_auth": self.state.last_auth,
                "uptime_sec": uptime_sec,
                "paused": auto_paused,
                "logs": diagnostics::public_logs(&self.state.logs, self.cfg.debug_mode),
                "debug_logs": self.state.logs,
            },
            "debug_logs": self.state.logs,
            "debug_mode": self.cfg.debug_mode,
            "schools": schools::load_all(),
            "cooldown_remaining_sec": selfservice::cooldown_remaining(),
            "selfservice_session": selfservice::session_state(&self.cfg),
            "probe_interval_sec": next_probe,
            "diagnosis": diagnosis,
            "paused_until": self.pause_state(),
            "guard_id": crate::lease::mask_guard_id(&self.lease.guard_id),
            "yield_remaining_sec": self.lease.yield_remaining(&self.cfg.username, crate::history::now_epoch()),
            "account_at_unix": account_unix,
            "max_leaving_secs": account_ref.map(|a| a.max_leaving_secs).unwrap_or(0),
            "portal_device_count": account_ref.map(|a| a.portal_devices.len()).unwrap_or(0),
            "portal_devices": account_ref.map(|a| a.portal_devices.clone()).unwrap_or_default(),
        })
    }

    /// 手动「立即重连」：与桌面端 Cmd::Reconnect 对齐。
    /// 移动端只有 Wi-Fi，因此先确认物理 Wi-Fi 在线；随后无论当前探测结果是
    /// Portal 还是 Online，都主动向门户发起一次登录，刷新/重建网页会话。
    /// 不套用自动守护的失败次数上限与勿扰暂停，但保留防封认证频控。
    fn do_reconnect(&mut self) -> Value {
        self.log("手动触发立即重连");
        self.lease.claim(&self.cfg.username, crate::history::now_epoch());
        let _ = self.lease.save(&config::data_dir());
        // 先做本地校园网门控（纯本机信息，不产生网络请求），非校园网/断网时不触碰门户
        let wifi_block = self.wifi_block_reason();
        let (net_status, mut qs, detail) = net::probe(&self.cfg);
        self.state.checks += 1;
        self.state.record_check(net_status == NetStatus::Online);
        self.state.last_check = now_hms();
        if wifi_block.is_none() {
            self.remember_qs(&qs);
        } else {
            qs.clear();
        }
        let mut auth_ok = false;
        let action;
        match net_status {
            NetStatus::LinkDown => {
                self.set_net(&NetStatus::LinkDown, &detail);
                action = if self.network_wifi == Some(false) {
                    "当前未连接 Wi‑Fi（移动端仅支持 Wi‑Fi），请先连接校园网".to_string()
                } else {
                    "当前网络不可用，请确认已连接校园网后重试".to_string()
                };
                self.log(format!("{action}（{detail}）"));
            }
            NetStatus::Portal | NetStatus::Online => {
                self.set_net(&net_status, &detail);
                if let Some(reason) = wifi_block.as_deref() {
                    action = format!("{reason}，已阻止访问校园门户");
                    self.log(format!("{action}（{detail}）"));
                } else if self.cfg.username.trim().is_empty() || self.cfg.password.is_empty() {
                    action = "未配置账号，请先填写校园网账号与密码".into();
                    self.log(action.clone());
                } else {
                    match self.auth_gate() {
                        Err(reason) => {
                            action = self.gate_blocked(reason);
                        }
                        Ok(()) => {
                            if qs.is_empty() {
                                let fetched = net::fetch_portal_query(&self.cfg);
                                if !fetched.is_empty() {
                                    self.remember_qs(&fetched);
                                }
                                qs = fetched;
                            }
                            // 已在线但网关不再下发 queryString（网关被 VPN/DNS 干扰误判为 Portal、
                            // 或已认证时走门户 IP 才可达）：先通过成功页 / 已保存 userIndex 刷新会话。
                            // Android 绑定整进程到 Wi‑Fi 通常能直接命中 Online，iOS 受 VPN DNS 影响更易走到这里。
                            if qs.is_empty() {
                                match self.refresh_online_account(2) {
                                    Ok(note) => {
                                        self.portal_detached = false;
                                        auth_ok = true;
                                        self.state.failures = 0;
                                        self.log(format!("手动重连成功：{note}"));
                                        action = "手动重连成功：已刷新会话".into();
                                    }
                                    Err(e) => {
                                        self.log(format!("手动重连未能刷新会话：{e}"));
                                        // iOS 已连接但门户无网页会话（无感认证/已认证无 userIndex）时，
                                        // 不依赖系统“忘记 Wi-Fi”：自动尝试重新触发门户认证并取回会话。
                                        match self.portal_relogin_while_online(&e) {
                                            Ok(note) => {
                                                self.portal_detached = false;
                                                auth_ok = true;
                                                self.log(format!(
                                                    "手动重连成功：已重新触发门户认证（{note}）"
                                                ));
                                                action = "手动重连成功：已重新认证并刷新会话".into();
                                            }
                                            Err(relogin_err) => {
                                                self.log(format!(
                                                    "手动重连重新触发认证失败：{relogin_err}"
                                                ));
                                                action = format!(
                                                    "手动重连失败：{}",
                                                    diagnostics::public_message(
                                                        &relogin_err,
                                                        self.cfg.debug_mode,
                                                    )
                                                );
                                            }
                                        }
                                    }
                                }
                            } else {
                                self.auth_record();
                                match net::login(&self.cfg, &qs) {
                                    Ok(msg) => {
                                        self.portal_detached = false;
                                        auth_ok = true;
                                        self.refresh_after_login(&msg);
                                        self.log("手动重连成功：认证成功");
                                        action = "手动重连成功：认证成功".into();
                                    }
                                    Err(e) => {
                                        self.state.failures =
                                            self.state.failures.saturating_add(1);
                                        self.state.record_failure();
                                        let text = net::auth_failure_text(&e);
                                        if e.contains("其他设备") || e.contains("被挤") {
                                            self.lease.note_kicked(&self.cfg.username, crate::history::now_epoch());
                                            let _ = self.lease.save(&config::data_dir());
                                        }
                                        self.log(format!("手动重连失败：{text}"));
                                        action = format!(
                                            "手动重连失败：{}",
                                            diagnostics::public_message(&text, self.cfg.debug_mode)
                                        );
                                        if self.state.failures >= self.cfg.max_failures {
                                            self.log("连续认证失败已达上限，自动重试已暂停");
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        self.save();
        let mut out = self.snapshot_json();
        out["action"] = Value::String(action);
        out["auth_ok"] = Value::Bool(auth_ok);
        out
    }

    fn do_probe(&mut self, manual: bool, after_wake: bool) -> Value {
        // 自动探测与自愈开关关闭时，周期任务不再发起任何网络探测，
        // 统计数字与进度条保持静止；手动「立即探测」仍可查看当前状态，但不会自动登录。
        if !manual && !self.cfg.enabled {
            let mut out = self.snapshot_json();
            out["action"] = Value::String("自动探测与自愈已关闭".into());
            out["guard_paused"] = Value::Bool(true);
            return out;
        }
        if !manual && self.cfg.quiet_active() {
            let mut out = self.snapshot_json();
            out["action"] = Value::String("勿扰时段已暂停自动探测".into());
            out["guard_paused"] = Value::Bool(true);
            return out;
        }
        if !manual && self.pause_state().is_some() {
            let mut out = self.snapshot_json();
            out["action"] = Value::String("已手动暂停自动守护".into());
            out["guard_paused"] = Value::Bool(true);
            return out;
        }
        if after_wake {
            self.log("休眠唤醒即时补探");
        }
        let wifi_block = self.wifi_block_reason();
        let (net_status, qs, detail) = net::probe(&self.cfg);
        self.state.checks += 1;
        self.state.record_check(net_status == NetStatus::Online);
        self.state.last_check = now_hms();
        if wifi_block.is_none() {
            self.remember_qs(&qs);
        }
        let mut action = "无变化".to_string();

        match net_status {
            NetStatus::Portal => {
                self.portal_detached = false;
                self.set_net(&NetStatus::Portal, &detail);
                if !self.cfg.enabled {
                    action = "守护已暂停".into();
                    self.log(format!("探测：{detail}，守护已暂停"));
                } else if !manual && self.lease.is_yielding(&self.cfg.username, crate::history::now_epoch()) {
                    let remain = self
                        .lease
                        .yield_remaining(&self.cfg.username, crate::history::now_epoch())
                        .unwrap_or(0);
                    action = format!(
                        "同一账号的其他设备已上线，本机让出自动重连（约 {} 分钟后恢复）",
                        (remain / 60).max(1)
                    );
                } else if self.cfg.username.trim().is_empty() || self.cfg.password.is_empty() {
                    action = "未配置账号，请先保存并登录".into();
                    self.log(format!("探测：{detail}，尚未配置校园网账号"));
                } else if let Some(reason) = wifi_block.as_deref() {
                    action = format!("{reason}，已跳过自动认证");
                    self.log(format!("探测：{detail}，{reason}"));
                } else if !manual && self.state.failures >= self.cfg.max_failures {
                    action = format!(
                        "连续认证失败 {} 次，已暂停自动重试（可手动登录）",
                        self.state.failures
                    );
                } else {
                    match self.auth_gate() {
                        Err(reason) => {
                            action = self.gate_blocked(reason);
                        }
                        Ok(()) => {
                            let qs = if qs.is_empty() {
                                let fetched = net::fetch_portal_query(&self.cfg);
                                if !fetched.is_empty() {
                                    self.remember_qs(&fetched);
                                }
                                fetched
                            } else {
                                qs
                            };
                            if qs.is_empty() {
                                // iOS 在 VPN 接管 DNS 时，外网域名探针可能失败而只测到门户 IP，
                                // 已认证场景会被误判成 Portal 且拿不到 queryString；先刷新现有会话。
                                match self.refresh_online_account(2) {
                                    Ok(note) => {
                                        self.portal_detached = false;
                                        self.set_net(&NetStatus::Online, "门户会话已刷新");
                                        self.state.failures = 0;
                                        action = format!("已在线：{note}");
                                        self.log("门户已认证在线，已刷新会话");
                                    }
                                    Err(e) => {
                                        action = format!(
                                            "认证未完成：{}",
                                            diagnostics::public_message(
                                                &format!("暂时未能获取门户会话参数（{e}）"),
                                                self.cfg.debug_mode,
                                            )
                                        );
                                        self.log(format!("门户已拦截但未取得认证参数：{e}"));
                                    }
                                }
                            } else {
                                self.auth_record();
                                match net::login(&self.cfg, &qs) {
                                    Ok(msg) => {
                                        action = self.refresh_after_login(&msg);
                                    }
                                    Err(e) => {
                                        self.state.failures =
                                            self.state.failures.saturating_add(1);
                                        self.state.record_failure();
                                        let text = net::auth_failure_text(&e);
                                        if e.contains("其他设备") || e.contains("被挤") {
                                            self.lease.note_kicked(&self.cfg.username, crate::history::now_epoch());
                                            let _ = self.lease.save(&config::data_dir());
                                        }
                                        action = text.clone();
                                        self.log(format!("{text}"));
                                        if self.state.failures >= self.cfg.max_failures {
                                            self.log("连续认证失败已达上限，自动重试已暂停");
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            NetStatus::Online => {
                self.set_net(&NetStatus::Online, &detail);
                if !self.cfg.keepalive {
                    // 自动门户保活与定时账号刷新已停用：在线期间只做外网连通性探测，不访问学校接口。
                } else if let Some(reason) = wifi_block.as_deref() {
                    action = format!("{reason}，已跳过保活");
                } else if self.portal_detached && self.state.account.is_none() {
                    action = "已在线（无门户网页会话，出口已认证）".into();
                } else {
                let now = Instant::now();
                let retry_ok = self
                    .last_keepalive_retry_at
                    .map(|t| now >= t)
                    .unwrap_or(true);
                let interval_ok = self
                    .last_keepalive
                    .map(|t| t.elapsed() >= Duration::from_secs(self.cfg.keepalive_interval_sec))
                    .unwrap_or(true);
                if self.cfg.keepalive && retry_ok && interval_ok {
                    match net::keepalive(&self.cfg) {
                        Ok((msg, account)) => {
                            self.state.keepalives += 1;
                            self.state.record_keepalive();
                            self.state.account = Some(account);
                            self.state.account_at = now_hms();
                            self.state.last_keepalive_epoch = Some(now_epoch());
                            self.last_keepalive = Some(now);
                            self.last_keepalive_retry_at = None;
                            self.keepalive_failures = 0;
                            self.last_account = Some(now);
                            self.portal_detached = false;
                            action = "保活成功".into();
                            self.log(format!("保活成功，已刷新在线账号信息（{msg}）"));
                        }
                        Err(e) => {
                            self.keepalive_failures =
                                self.keepalive_failures.saturating_add(1);
                            let exp = (self.keepalive_failures - 1).min(4);
                            let sec = 60u64
                                .saturating_mul(1u64 << exp)
                                .min(600)
                                .min(self.cfg.keepalive_interval_sec.max(60));
                            self.last_keepalive_retry_at =
                                Some(now + Duration::from_secs(sec));
                            // 门户暂时查不到会话时保留上次信息，只有明确下线信号才清空
                            if e.contains("已下线") || e.contains("强制下线") {
                                self.state.account = None;
                            }
                            let missing_session = e.contains("未获取到在线会话")
                                || e.contains("用户可能已经下线")
                                || e.contains("获取用户信息失败")
                                || e.contains("属于同账号其它设备");
                            if missing_session && self.state.account.is_none() {
                                // 设备外网正常但门户无本机会话：出口由 NAT/802.1X 等方式认证，
                                // 门户无法为该设备建立网页会话；进入无门户会话状态，停止反复保活/重认证。
                                self.portal_detached = true;
                                self.keepalive_failures = 0;
                                self.last_keepalive_retry_at = None;
                                let reason = self.portal_detached_reason();
                                self.log(format!("{reason}；已确认设备可正常上网，不再重复尝试门户保活和重新认证"));
                                action = "已在线（无门户网页会话，出口已认证）".into();
                            } else {
                            let stale = if self.state.account.is_some() {
                                "（仍显示上次获取的信息）"
                            } else {
                                ""
                            };
                            let relogin = self.maybe_online_relogin(&e);
                            match relogin {
                                Some(outcome) if !outcome.starts_with("自动重新认证未成功") => {
                                    action = outcome;
                                    self.log("门户会话缺失，已自动重新向门户认证并刷新会话");
                                }
                                Some(outcome) => {
                                    action = format!("保活失败{stale}：{e}");
                                    self.log(format!("保活失败：{e}；{outcome}"));
                                }
                                None => {
                                    action = format!("保活失败{stale}：{e}");
                                    self.log(format!("保活失败：{e}（{sec} 秒后重试）"));
                                }
                            }
                            }
                        }
                    }
                } else if self
                    .last_account_retry_at
                    .map(|t| now >= t)
                    .unwrap_or(true)
                    && self
                        .last_account
                        .map(|t| t.elapsed() >= Duration::from_secs(60))
                        .unwrap_or(true)
                {
                    match self.refresh_online_account(3) {
                        Ok(note) => {
                            action = note.clone();
                            self.log(note);
                        }
                        Err(e) => {
                            // 刷新失败时退避 30 秒，避免每轮探测都打门户导致日志刷屏/会话抖动
                            self.last_account_retry_at = Some(now + Duration::from_secs(30));
                            if e.contains("已下线") || e.contains("强制下线") {
                                self.state.account = None;
                            }
                            let stale = if self.state.account.is_some() {
                                "（仍显示上次获取的信息）"
                            } else {
                                ""
                            };
                            let relogin = self.maybe_online_relogin(&e);
                            match relogin {
                                Some(outcome) if !outcome.starts_with("自动重新认证未成功") => {
                                    action = outcome;
                                    self.log("门户会话缺失，已自动重新向门户认证并刷新会话");
                                }
                                Some(outcome) => {
                                    action = format!("刷新账号信息失败{stale}：{e}");
                                    self.log(format!("刷新账号信息失败：{e}；{outcome}"));
                                }
                                None => {
                                    action = format!("刷新账号信息失败{stale}：{e}");
                                    self.log(format!("刷新账号信息失败：{e}"));
                                }
                            }
                        }
                    }
                }
                }
            }
            NetStatus::LinkDown => {
                let was_linkdown = self.last_net.0 == "linkdown";
                self.set_net(&NetStatus::LinkDown, &detail);
                action = "链路/DNS 暂不可达，等待下一次探测".into();
                if !was_linkdown {
                    self.log(detail);
                }
            }
        }
        // 无变化的周期探测不每次都写盘：状态有变化立即落盘，否则最多每 60 秒持久化一次计数/心跳，
        // 降低移动端每 15 秒一次的闪存写入。
        if action != "无变化" || self.last_save.elapsed() >= Duration::from_secs(60) {
            self.save();
        }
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
        let all = schools::load_all();
        if let Some(sid) = payload.get("school_id").and_then(|v| v.as_str()) {
            if !sid.trim().is_empty() {
                cfg.apply_school(sid.trim(), &all);
            }
        }
        if !portal.is_empty() {
            let base = if portal.ends_with('/') { portal.to_string() } else { format!("{portal}/") };
            if let Some(s) = all
                .iter()
                .find(|s| s.portal_base.trim_end_matches('/').eq_ignore_ascii_case(base.trim_end_matches('/')))
            {
                cfg.apply_school(&s.id, &all);
            }
            cfg.apply_portal_base(&base);
        }
        cfg.username = user.to_string();
        cfg.password = pwd.to_string();
        cfg.school_onboarded = true;
        // 保留同一门户下已学到的 queryString：本次探测若暂时拿不到参数，login 可回退使用
        // （门户 base 变化或切换学校时已由 apply_portal_base/apply_school 清空）
        self.cfg = clamp(cfg);
        let _ = self.cfg.save();
        self.last_account = None;
        self.log("已保存账号配置，开始认证");

        let wifi_block = self.wifi_block_reason();
        let (net_status, qs, detail) = net::probe(&self.cfg);
        self.state.checks += 1;
        self.state.record_check(net_status == NetStatus::Online);
        self.state.last_check = now_hms();
        if wifi_block.is_none() {
            self.remember_qs(&qs);
        }
        self.set_net(&net_status, &detail);
        if let Some(reason) = wifi_block.as_deref() {
            let action = format!("{reason}，已阻止访问校园门户");
            self.log(format!("{action}（{detail}）"));
            self.save();
            return Ok(self.no_change_snapshot(action, false));
        }
        if net_status == NetStatus::LinkDown {
            let action = format!("网络不可达，无法认证：{detail}");
            self.log(action.clone());
            self.save();
            return Ok(self.no_change_snapshot(action, false));
        }
        // 已在线且当前会话就是本账号：直接刷新账号信息，无需重复认证
        if net_status == NetStatus::Online {
            let portal_err: String;
            match net::get_online_info_with_retry(&self.cfg, 3) {
                Ok((_, acc)) => {
                    if account_matches_user(&acc, user) {
                        self.state.account = Some(acc);
                        self.state.account_at = now_hms();
                        self.last_account = Some(Instant::now());
                        self.state.failures = 0;
                        self.log("当前已在线，已刷新账号信息");
                        self.save();
                        return Ok(self.no_change_snapshot("当前已在线，已刷新账号信息".into(), true));
                    }
                    let got = if acc.user_id.is_empty() { &acc.user_name } else { &acc.user_id };
                    portal_err = format!("门户返回的在线账号（{got}）与当前账号 {user} 不一致");
                    self.log_portal_diag();
                }
                Err(e) => {
                    portal_err = e;
                    self.log_portal_diag();
                }
            }
            // 已在线（外网可达）但门户查不到本机会话 / 会话不属于本账号：
            // 不再停在报错，直接带本机历史 queryString 重新向门户认证，
            // 由门户下发新的 userIndex 并刷新在线账号信息。
            match self.portal_relogin_while_online(&portal_err) {
                Ok(action) => {
                    self.save();
                    let ok = self.last_net.0 == "online";
                    return Ok(self.no_change_snapshot(action, ok));
                }
                Err(e) => {
                    let no_session = portal_err.contains("未获取到在线会话")
                        || portal_err.contains("获取用户信息失败")
                        || portal_err.contains("用户可能已经下线")
                        || e.contains("未获取到认证参数 queryString");
                    if no_session {
                        self.portal_detached = true;
                        let reason = self.portal_detached_reason();
                        self.log(reason.clone());
                        self.save();
                        return Ok(self.no_change_snapshot(reason, false));
                    }
                    let action = format!(
                        "当前已连接校园网且外网正常，但门户未返回当前账号的在线会话（{portal_err}）；重新向门户认证未成功：{e}"
                    );
                    self.log(action.clone());
                    self.save();
                    return Ok(self.no_change_snapshot(action, false));
                }
            }
        }
        let qs = if qs.is_empty() {
            let fetched = net::fetch_portal_query(&self.cfg);
            if !fetched.is_empty() {
                self.remember_qs(&fetched);
            }
            fetched
        } else {
            qs
        };
        // 已在线时网关不会重定向并下发新的 queryString；若也没有历史参数，不应报「获取认证参数失败」
        if net_status == NetStatus::Online && qs.is_empty() {
            let extra = net::last_online_info_diag();
            let msg = if extra.is_empty() {
                "当前已连接校园网且外网正常，但门户未返回在线会话信息；请稍后重试或断开重连校园网 Wi‑Fi 后再认证".to_string()
            } else {
                format!("当前已连接校园网且外网正常，但门户未返回在线会话信息（{extra}）；请稍后重试或断开重连校园网 Wi‑Fi 后再认证")
            };
            self.log(msg.clone());
            self.save();
            return Ok(self.no_change_snapshot(msg, false));
        }
        if let Err(reason) = self.auth_gate() {
            let reason = self.gate_blocked(reason);
            self.save();
            return Ok(self.no_change_snapshot(reason, false));
        }
        self.auth_record();
        match net::login(&self.cfg, &qs) {
            Ok(msg) => {
                let action = self.refresh_after_login(&msg);
                self.save();
                let ok = self.last_net.0 == "online";
                Ok(self.no_change_snapshot(action, ok))
            }
            Err(e) => {
                self.state.failures = self.state.failures.saturating_add(1);
                let action = net::auth_failure_text(&e);
                self.log(action.clone());
                self.save();
                Ok(self.no_change_snapshot(action, false))
            }
        }
    }

    fn do_set_network(&mut self, payload: &Value) -> Result<Value, String> {
        let prev = (
            self.network_wifi,
            self.network_ssid.clone(),
            self.local_ip.clone(),
        );
        self.network_wifi = payload.get("wifi").and_then(|v| v.as_bool());
        self.network_ssid = payload
            .get("ssid")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        self.local_ip = payload
            .get("local_ip")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let vpn_bypass = payload.get("vpn_bypass").and_then(|v| v.as_bool()).unwrap_or(false);
        // 记录本机在校园网内的 IPv4，用于校验门户返回的在线会话确实属于本机
        net::set_local_ip(&self.local_ip);
        // iOS 上报物理 Wi‑Fi 的 MAC（取消本机无感认证绑定用）
        let local_mac = payload
            .get("local_mac")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        net::set_local_mac(&local_mac);
        // iOS 上报物理 Wi-Fi 的 BSD 接口索引，Shared core 通过 IP_BOUND_IF 直连校园网
        let ifindex = payload.get("ifindex").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        #[cfg(target_os = "ios")]
        net::set_wifi_ifindex(ifindex);
        #[cfg(not(target_os = "ios"))]
        let _ = ifindex;
        if vpn_bypass != self.last_vpn_bypass {
            self.last_vpn_bypass = vpn_bypass;
            if vpn_bypass {
                self.log("检测到全局 VPN：认证流量已绑定物理 Wi‑Fi 直连校园门户");
            } else {
                self.log("全局 VPN 直连绕过已结束");
            }
            self.save();
        } else if prev != (
            self.network_wifi,
            self.network_ssid.clone(),
            self.local_ip.clone(),
        ) {
            self.save();
        }
        Ok(self.snapshot_json())
    }

    fn do_save_config(&mut self, payload: &Value) -> Result<Value, String> {
        let mut cfg: Config = serde_json::from_value(payload.clone())
            .map_err(|e| format!("配置格式错误：{e}"))?;
        let base_changed = !self
            .cfg
            .portal_base
            .trim_end_matches('/')
            .eq_ignore_ascii_case(cfg.portal_base.trim_end_matches('/'));
        let identity_changed = base_changed
            || self.cfg.username.trim() != cfg.username.trim()
            || self.cfg.school_id != cfg.school_id;
        cfg = clamp(cfg);
        if base_changed {
            cfg.clear_portal_query();
        }
        if identity_changed {
            self.devices_cache = None;
        }
        cfg.save().map_err(|e| format!("保存配置失败：{e}"))?;
        self.cfg = cfg;
        Ok(self.snapshot_json())
    }

    /// 给设备列表附加 `is_current` 标记，并找出本机 IP 对应的设备
    fn annotate_devices(&self, list: Vec<OnlineDevice>) -> (Vec<Value>, String) {
        let mut out = Vec::with_capacity(list.len());
        let mut current = String::new();
        for dev in list {
            let is_current = selfservice::device_matches_ip(&dev, &self.local_ip);
            if is_current && current.is_empty() {
                current = if !dev.user_ip.trim().is_empty() {
                    dev.user_ip.clone()
                } else {
                    dev.identifier.clone()
                };
            }
            let mut val = serde_json::to_value(&dev).unwrap_or(Value::Null);
            if let Some(obj) = val.as_object_mut() {
                obj.insert("is_current".into(), is_current.into());
            }
            out.push(val);
        }
        (out, current)
    }

    fn do_devices(&mut self, payload: &Value) -> Result<Value, String> {
        let manual = payload.get("manual").and_then(|v| v.as_bool()).unwrap_or(false);
        // 非手动进入设备页：只返回内存缓存，不访问门户/自助服务（降低请求频率，避免账号风控）。
        if !manual {
            if let Some((list, fetched_at)) = self.devices_cache.clone() {
                let (devices, current_device) = self.annotate_devices(list);
                return Ok(json!({
                    "devices": devices,
                    "source": "cache",
                    "hint": format!("缓存于 {fetched_at} · 仅手动刷新时访问学校接口"),
                    "local_ip": self.local_ip,
                    "current_device": current_device,
                    "cached": true,
                    "fetched_at": fetched_at,
                }));
            }
            return Ok(json!({
                "devices": [],
                "source": "cache",
                "hint": "尚未同步设备列表 · 点击刷新或下拉刷新时才访问学校接口",
                "local_ip": self.local_ip,
                "current_device": "",
                "cached": true,
                "fetched_at": "",
            }));
        }
        // 手动刷新同样要求当前明确处于校园网：不在校园网时只回缓存，不访问门户/自助服务
        if let Some(reason) = self.wifi_block_reason() {
            if let Some((list, fetched_at)) = self.devices_cache.clone() {
                let (devices, current_device) = self.annotate_devices(list);
                return Ok(json!({
                    "devices": devices,
                    "source": "cache",
                    "hint": format!("{reason}，已跳过访问学校接口 · 缓存于 {fetched_at}"),
                    "local_ip": self.local_ip,
                    "current_device": current_device,
                    "cached": true,
                    "fetched_at": fetched_at,
                }));
            }
            return Ok(json!({
                "devices": [],
                "source": "cache",
                "hint": format!("{reason}，已阻止访问学校接口"),
                "local_ip": self.local_ip,
                "current_device": "",
                "cached": true,
                "fetched_at": "",
            }));
        }
        // 门户 getOnlineUserInfo 会随着会话直接下发当前设备 + mabInfo 无感认证设备清单，
        // 因此即使未登录自助服务也能立即展示真实设备，绝不伪造数据。
        // 已确认处于无门户网页会话状态时不再反复请求门户（省电、减少无效网络请求），
        // 只查自助服务设备列表；下次网络探测恢复门户会话后自动解除该状态。
        let portal: Vec<OnlineDevice> = if self.portal_detached {
            Vec::new()
        } else {
            net::get_online_info_with_retry(&self.cfg, 2)
                .map(|(_, acc)| acc.portal_devices)
                .unwrap_or_default()
        };
        let norm = |s: &str| -> String {
            s.chars().filter(|c| !matches!(c, ':' | '-')).collect::<String>().to_uppercase()
        };
        match selfservice::fetch_devices_auto(&self.cfg, manual) {
            Ok(list) => {
                let mut merged = list;
                let existing: std::collections::HashSet<String> =
                    merged.iter().map(|d| norm(&d.identifier)).collect();
                for d in portal {
                    if !existing.contains(&norm(&d.identifier)) {
                        merged.push(d);
                    }
                }
                let fetched_at = now_hms();
                self.devices_cache = Some((merged.clone(), fetched_at.clone()));
                let (devices, current_device) = self.annotate_devices(merged);
                Ok(json!({
                    "devices": devices,
                    "source": "selfservice+portal",
                    "hint": "",
                    "local_ip": self.local_ip,
                    "current_device": current_device,
                    "cached": false,
                    "fetched_at": fetched_at,
                }))
            }
            Err(e) => {
                if portal.is_empty() {
                    if e.suppressed || e.message.is_empty() {
                        return Ok(json!({
                            "devices": [],
                            "source": "portal",
                            "hint": "自助服务暂未连接；需要时可手动刷新设备列表",
                            "local_ip": self.local_ip,
                            "current_device": "",
                            "cached": false,
                            "fetched_at": "",
                        }));
                    }
                    let msg = diagnostics::public_message(&e.message, self.cfg.debug_mode);
                    return Err(msg);
                }
                let count = portal.len();
                let fetched_at = now_hms();
                self.devices_cache = Some((portal.clone(), fetched_at.clone()));
                let (devices, current_device) = self.annotate_devices(portal);
                let hint = if self.cfg.debug_mode && !e.message.is_empty() {
                    format!("免登录读取门户已登记 {count} 台设备；{}", e.message)
                } else {
                    format!("已读取门户登记的 {count} 台设备；登录自助服务后可管理设备")
                };
                Ok(json!({
                    "devices": devices,
                    "source": "portal",
                    "hint": hint,
                    "local_ip": self.local_ip,
                    "current_device": current_device,
                    "cached": false,
                    "fetched_at": fetched_at,
                }))
            }
        }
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

    /// 通过自助服务主动把本机设备下线，方便验证守护进程的自动重连/自愈
    fn do_kick_current(&mut self) -> Result<Value, String> {
        let list = selfservice::fetch_devices(&self.cfg)?;
        let dev = list
            .iter()
            .find(|d| selfservice::device_matches_ip(d, &self.local_ip))
            .ok_or_else(|| {
                if self.local_ip.trim().is_empty() {
                    "尚未获取本机 Wi‑Fi IP，无法定位当前设备，请确认已连接校园 Wi‑Fi".to_string()
                } else {
                    format!("自助服务设备列表中未找到本机（{}）", self.local_ip)
                }
            })?;
        let msg = selfservice::device_action(&self.cfg, &DeviceAction::Kick(dev.clone()))?;
        self.log(format!("已主动下线当前设备：{msg}"));
        Ok(json!({ "message": msg, "device": dev.identifier }))
    }

    fn do_captcha_challenge(&mut self) -> Result<Value, String> {
        let ch = selfservice::cas_challenge(&self.cfg).map_err(|e| {
            self.log(format!("获取自助服务验证码失败：{e}"));
            e
        })?;
        // 动画 GIF 单帧只有 3 位：核心逐帧合成完整 4 位并输出 PNG，避免各端只渲染首帧
        let rendered = selfservice::captcha_png(&ch.captcha).map_err(|e| {
            self.log(format!("验证码合成失败：{e}"));
            e
        })?;
        let image = base64_encode(&rendered);
        let degraded = ch.degraded;
        self.cas = Some(ch);
        Ok(json!({
            "image_base64": image,
            "degraded": degraded,
            "merged_frames": true,
            "hint": "已合成验证码全部帧，请输入完整 4 位字符；密码留空沿用已保存的统一身份认证密码（未保存时沿用校园网密码）"
        }))
    }

    fn do_captcha_login(&mut self, code: &str, password: Option<&str>) -> Result<Value, String> {
        let ch = self.cas.clone().ok_or_else(|| "请先获取验证码".to_string())?;
        // 即使失败，CAS 也会消费本次 lt / 验证码，必须丢弃挑战以免下次用旧令牌重试
        self.cas = None;
        let count = match selfservice::login_cas_with_code_and_pwd(&mut self.cfg, &ch, code, password) {
            Ok(c) => c,
            Err(e) => {
                let text = if e.contains("重新获取验证码") {
                    e
                } else {
                    format!("{e}；请重新获取验证码后重试")
                };
                self.log(format!("自助服务登录失败：{text}"));
                return Err(text);
            }
        };
        let _ = self.cfg.save();
        selfservice::reset_auto_fetch();
        self.log(format_args!("统一身份认证登录成功，写入 {} 条会话", count));
        Ok(json!({ "imported": count, "config": self.cfg }))
    }

    /// 统一入口：所有方法返回 `{"ok":true,"data":...}` 或 `{"ok":false,"error":"..."}`
    pub fn call(&mut self, method: &str, payload: &str) -> String {
        selfservice::sync_session_meta(&mut self.cfg);
        let log_before = self.state.logs.last().cloned();
        let len_before = self.state.logs.len();
        let value: Value = if payload.trim().is_empty() { Value::Object(Default::default()) } else {
            match serde_json::from_str(payload) {
                Ok(v) => v,
                Err(e) => return json!({"ok": false, "error": format!("参数 JSON 解析失败：{e}")}).to_string(),
            }
        };
        let result: Result<Value, String> = match method {
            "snapshot" => Ok(self.snapshot_json()),
            "school_logo" => {
                let id = value
                    .get("school_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim();
                let all = schools::load_all();
                let profile = schools::find(&all, id)
                    .or_else(|| schools::find(&all, &self.cfg.school_id))
                    .unwrap_or_else(|| &all[0]);
                let logo = profile.logo_png_bytes().map(|b| {
                    format!("data:image/png;base64,{}", base64_encode(&b))
                });
                Ok(json!({
                    "school_id": profile.id,
                    "name": profile.name,
                    "short": profile.short,
                    "logo": logo,
                }))
            }
            "report" | "report_card" => {
                let range = Range::parse(
                    value.get("range").and_then(|v| v.as_str()).unwrap_or("day"),
                );
                let with_card = method == "report_card";
                let rep = report::current_report(range, &self.cfg);
                let logo = if with_card {
                    let all = schools::load_all();
                    schools::find(&all, &self.cfg.school_id)
                        .and_then(|s| s.logo_png_bytes())
                        .map(|bytes| format!("data:image/png;base64,{}", base64_encode(&bytes)))
                } else {
                    None
                };
                Ok(report::report_json(&rep, with_card, logo.as_deref()))
            }
            "probe" => {
                let manual = value.get("manual").and_then(|v| v.as_bool()).unwrap_or(true);
                let after_wake = value.get("after_wake").and_then(|v| v.as_bool()).unwrap_or(false);
                Ok(self.do_probe(manual, after_wake))
            }
            "reconnect" => Ok(self.do_reconnect()),
            "pause_auto" => Ok(self.do_pause_auto(&value)),
            "auto_probe" => {
                let after_wake = value.get("after_wake").and_then(|v| v.as_bool()).unwrap_or(false);
                Ok(self.do_probe(false, after_wake))
            }
            "export_archive" => (|| -> Result<Value, String> {
                let passphrase = value
                    .get("passphrase")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let bytes = crate::archive::export_bytes(&self.cfg, passphrase)?;
                let qr_payload = crate::archive::export_qr_payload(&self.cfg, passphrase)?;
                self.log("已导出加密配置档案（ChaCha20-Poly1305）");
                Ok(json!({
                    "qr_payload": qr_payload,
                    "bytes_b64": base64_encode(&bytes),
                    "bytes": bytes.len(),
                }))
            })(),
            "import_archive" => (|| -> Result<Value, String> {
                let passphrase = value
                    .get("passphrase")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let input = value
                    .get("text")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .or_else(|| {
                        value
                            .get("bytes_b64")
                            .and_then(|v| v.as_str())
                            .and_then(|s| base64_decode_mobile(s))
                            .and_then(|b| String::from_utf8(b).ok())
                    })
                    .unwrap_or_default();
                if input.trim().is_empty() {
                    return Err("请粘贴档案二维码文本或选择档案文件".into());
                }
                let imported = crate::archive::import_any(input.as_bytes(), passphrase)?;
                self.cfg = clamp(imported);
                self.cfg.save().map_err(|e| format!("保存配置失败：{e}"))?;
                self.paused_until = None;
                self.state.paused_until = None;
                self.last_account = None;
                self.last_net = ("unknown".into(), "已导入配置档案，等待探测".into());
                self.log(format!(
                    "已导入加密配置档案：学校={} 账号={}",
                    self.cfg.school_id,
                    if self.cfg.username.trim().is_empty() { "未设置" } else { "已设置" }
                ));
                let mut out = self.snapshot_json();
                out["imported"] = json!({
                    "school_id": self.cfg.school_id,
                    "username_set": !self.cfg.username.trim().is_empty(),
                });
                Ok(out)
            })(),
            "diagnostics" => {
                let events = History::load().events;
                let text = diagnostics::build_bundle(
                    &self.cfg,
                    &self.state,
                    &events,
                    env!("CARGO_PKG_VERSION"),
                    60,
                );
                Ok(json!({
                    "text": text,
                    "filename": diagnostics::bundle_filename(now_epoch()),
                }))
            }
            "set_network" => self.do_set_network(&value),
            "login" => self.do_login(&value),
            "save_config" => self.do_save_config(&value),
            "select_school" => {
                let id = value.get("id").and_then(|v| v.as_str()).unwrap_or("");
                if self.cfg.apply_school(id, &schools::load_all()) {
                    self.cfg.clear_portal_query();
                    let _ = self.cfg.save();
                    self.last_account = None;
                    Ok(self.snapshot_json())
                } else {
                    Err("未知的学校标识".into())
                }
            }
            "devices" => self.do_devices(&value),
            "device_action" => self.do_device_action(&value),
            "kick_current" => self.do_kick_current(),
            "import_cookie" => {
                let cookie = value.get("cookie").and_then(|v| v.as_str()).unwrap_or("");
                match selfservice::import_cookie(&mut self.cfg, cookie) {
                    Ok(count) => {
                        let _ = self.cfg.save();
                        selfservice::reset_auto_fetch();
                        self.log(format_args!("浏览器 Cookie 导入：{count}"));
                        Ok(json!({ "imported": count, "config": self.cfg }))
                    }
                    Err(e) => Err(e),
                }
            }
            "captcha_challenge" => self.do_captcha_challenge(),
            "captcha_login" => {
                let code = value.get("code").and_then(|v| v.as_str()).unwrap_or("");
                let password = value
                    .get("password")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                self.do_captcha_login(code, password)
            }
            "clear_logs" => {
                self.state.logs.clear();
                self.save();
                Ok(self.snapshot_json())
            }
            _ => Err(format!("未知方法：{method}")),
        };
        selfservice::sync_session_meta(&mut self.cfg);
        match result {
            Ok(mut data) => {
                // 任何写入日志的操作都立即落盘，避免进程退出后历史记录丢失
                if self.state.logs.len() != len_before
                    || self.state.logs.last() != log_before.as_ref()
                {
                    self.save();
                }
                if !self.cfg.debug_mode {
                    if let Some(obj) = data.as_object_mut() {
                        if let Some(action) = obj
                            .get("action")
                            .and_then(|v| v.as_str())
                            .map(str::to_string)
                        {
                            obj.insert(
                                "action".into(),
                                Value::String(diagnostics::public_message(&action, false)),
                            );
                        }
                        if let Some(hint) = obj
                            .get("hint")
                            .and_then(|v| v.as_str())
                            .map(str::to_string)
                        {
                            let clean = diagnostics::public_message(&hint, false);
                            if clean != hint {
                                obj.insert("hint".into(), Value::String(clean));
                            }
                        }
                        if let Some(detail) = obj
                            .get("detail")
                            .and_then(|v| v.as_str())
                            .map(str::to_string)
                        {
                            obj.insert(
                                "detail".into(),
                                Value::String(diagnostics::public_detail(&detail, false)),
                            );
                        }
                    }
                }
                json!({ "ok": true, "data": data }).to_string()
            }
            Err(error) => {
                let tail = self.state.logs.last().map(|s| s.as_str()).unwrap_or("");
                if !tail.contains(&error) {
                    self.log(format!("操作失败（{method}）：{error}"));
                }
                self.save();
                let shown = diagnostics::public_message(&error, self.cfg.debug_mode);
                json!({ "ok": false, "error": shown }).to_string()
            }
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
    fn wifi_gate_blocks_cellular_and_foreign_wifi() {
        assert!(wifi_block_reason(Some(false), "HUST-WLAN", "").is_some());
        assert!(wifi_block_reason(Some(true), "HUST-WLAN", "").is_none());
        assert!(wifi_block_reason(Some(true), "HomeWiFi", "").is_some());
        assert!(wifi_block_reason(Some(true), "Campus-5G", "HUST-WLAN").is_some());
        assert!(wifi_block_reason(Some(true), "HUST-WLAN", "hust-wlan").is_none());
        // SSID 未知且无校园网 IP 证据时也必须阻断，不能放行探测门户
        assert!(wifi_block_reason(None, "", "").is_some());
        assert!(wifi_block_reason(Some(true), "", "").is_some());
        assert!(wifi_block_reason(Some(true), "<unknown ssid>", "").is_some());
        // SSID 被系统隐藏但本机 IP 在校园网 10.x 段时允许
        assert!(net::campus_network_block_reason(Some(true), "", false, "", "10.12.34.56").is_none());
        assert!(net::campus_network_block_reason(Some(true), "", false, "", "192.168.1.8").is_some());
        // 未连 Wi‑Fi（蜂窝/断网）即使残留 10.x 也不放行
        assert!(net::campus_network_block_reason(Some(false), "", false, "", "10.12.34.56").is_some());
        // 明确的非校园 SSID 优先于 10.x 地址（家庭路由同样常见 10.x 网段）
        assert!(net::campus_network_block_reason(Some(true), "HomeWiFi", false, "", "10.12.34.56").is_some());
    }

    #[test]
    fn account_matches_by_uid_name_or_empty() {
        let mk = |uid: &str, name: &str| net::AccountInfo {
            user_id: uid.into(),
            user_name: name.into(),
            ..Default::default()
        };
        assert!(account_matches_user(&mk("m202473257", ""), "M202473257"));
        assert!(account_matches_user(&mk("", "M202473257"), "M202473257"));
        assert!(account_matches_user(&mk("", ""), "M202473257"));
        assert!(!account_matches_user(&mk("M000000001", "别人"), "M202473257"));
    }

    #[test]
    fn base64_works() {
        assert_eq!(base64_encode(b"hello"), "aGVsbG8=");
        assert_eq!(base64_encode(b"a"), "YQ==");
    }

    #[test]
    fn log_redacts_personal_params() {
        let s = redact_log("HTTP 200 queryString=wlanuserip=10.1.2.3&wlanacip=10.0.0.1 Cookie JSESSIONID=ABC123; ok");
        assert!(!s.contains("10.1.2.3"));
        assert!(!s.contains("10.0.0.1"));
        assert!(!s.contains("ABC123"));
        assert!(s.contains("queryString=***"));
        assert!(s.contains("JSESSIONID=***"));
    }

    #[test]
    fn trim_logs_bounds_count_and_line_length() {
        let mut logs: Vec<String> = (0..1500).map(|i| format!("[{i}] line")).collect();
        trim_logs(&mut logs, 400);
        assert_eq!(logs.len(), 400);
        assert!(logs.first().unwrap().starts_with("[1100]"));
        assert!(logs.last().unwrap().starts_with("[1499]"));
        let mut huge = vec!["x".repeat(5000)];
        trim_logs(&mut huge, 400);
        assert!(huge[0].chars().count() <= 2001);
    }

    #[test]
    fn auto_probe_respects_enabled_switch() {
        let dir = std::env::temp_dir().join(format!("campusguard-toggle-test-{}", now_epoch()));
        let _ = std::fs::create_dir_all(&dir);
        let mut core = MobileCore::new(dir.to_str().unwrap());
        core.cfg.enabled = false;
        let resp: Value = serde_json::from_str(&core.call("auto_probe", "{}")).unwrap();
        let data = resp["data"].as_object().unwrap();
        assert_eq!(data["guard_paused"], true);
        assert_eq!(data["state"]["checks"], 0);
        assert!(data["action"].as_str().unwrap().contains("已关闭"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn devices_without_manual_returns_cached_empty_without_network() {
        let dir = std::env::temp_dir().join(format!(
            "campusguard-devices-cache-test-{}-{}",
            now_epoch(),
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let mut core = MobileCore::new(dir.to_str().unwrap());
        assert!(!core.cfg.keepalive);
        let resp: Value =
            serde_json::from_str(&core.call("devices", r#"{"manual":false}"#)).unwrap();
        assert_eq!(resp["ok"], true);
        let data = resp["data"].as_object().unwrap();
        assert_eq!(data["cached"], true);
        assert!(data["devices"].as_array().unwrap().is_empty());
        assert!(core.devices_cache.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn school_logo_returns_png_data_uri() {
        let dir = std::env::temp_dir().join(format!("campusguard-logo-test-{}", now_epoch()));
        let _ = std::fs::create_dir_all(&dir);
        let mut core = MobileCore::new(dir.to_str().unwrap());
        let resp: Value = serde_json::from_str(&core.call("school_logo", r#"{"school_id":"hust"}"#)).unwrap();
        let data = resp["data"].as_object().unwrap();
        assert!(data["logo"].as_str().unwrap().starts_with("data:image/png;base64,"));
        assert_eq!(data["school_id"], "hust");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn detached_hint_explains_nosense_cancel_path() {
        let dir = std::env::temp_dir().join(format!("campusguard-detached-test-{}", now_epoch()));
        let _ = std::fs::create_dir_all(&dir);
        let mut core = MobileCore::new(dir.to_str().unwrap());
        core.local_ip = "10.12.56.93".into();
        let msg = core.portal_detached_reason();
        assert!(msg.contains("10.12.56.93"));
        assert!(msg.contains("HUST_WIRELESS_2.4G"));
        assert!(msg.contains("取消无感认证"));
        assert!(msg.contains("myself.hust.edu.cn"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn failed_call_is_logged() {
        let dir = std::env::temp_dir().join(format!("campusguard-log-test-{}", now_epoch()));
        let _ = std::fs::create_dir_all(&dir);
        let mut core = MobileCore::new(dir.to_str().unwrap());
        let resp = core.call("captcha_login", r#"{"code":"1234"}"#);
        assert!(resp.contains("\"ok\":false"));
        assert!(core.state.logs.iter().any(|l| l.contains("操作失败（captcha_login）")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mobile_base64_decoder_roundtrips_archive_bytes() {
        let raw = b"CGAR1-test-archive-bytes";
        let encoded = base64_encode(raw);
        assert_eq!(base64_decode_mobile(&encoded).as_deref(), Some(&raw[..]));
        assert!(base64_decode_mobile("!!!not-base64!!!").is_none());
    }

    #[test]
    fn pause_auto_hour_resume_and_default_modes() {
        let dir = std::env::temp_dir().join(format!("campusguard-pause-test-{}", now_epoch()));
        let _ = std::fs::create_dir_all(&dir);
        let mut core = MobileCore::new(dir.to_str().unwrap());
        core.network_wifi = Some(true);
        core.local_ip = "10.0.0.5".into();
        let before = now_epoch();
        let resp: Value = serde_json::from_str(&core.call("pause_auto", r#"{"mode":"hour"}"#)).unwrap();
        let data = resp["data"].as_object().unwrap();
        let until = data["paused_until"].as_u64().unwrap();
        assert!(until >= before + 3599 && until <= before + 3602, "应为 1 小时暂停：{until}");
        assert_eq!(data["diagnosis"]["state"], "auth_cooling_down");
        assert_eq!(data["diagnosis"]["next_action"], "wait_cooldown");
        assert!(core.paused_until.is_some());
        assert!(core.state.logs.iter().any(|l| l.contains("已暂停自动守护 1 小时")));

        // 未知 mode 走默认 1 小时
        let resp: Value = serde_json::from_str(&core.call("pause_auto", r#"{"mode":"unknown"}"#)).unwrap();
        let data = resp["data"].as_object().unwrap();
        let until2 = data["paused_until"].as_u64().unwrap();
        assert!(until2 >= before + 3599);

        // resume 清除暂停，诊断回到探测前的“待确认”而不是冷却
        let resp: Value = serde_json::from_str(&core.call("pause_auto", r#"{"mode":"resume"}"#)).unwrap();
        let data = resp["data"].as_object().unwrap();
        assert!(data["paused_until"].is_null());
        assert!(core.paused_until.is_none());
        assert_eq!(data["diagnosis"]["state"], "no_sense_online");
        assert!(core.state.logs.iter().any(|l| l.contains("已恢复自动守护")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pause_auto_tomorrow_targets_local_seven_am() {
        let dir = std::env::temp_dir().join(format!("campusguard-pause-tomorrow-{}", now_epoch()));
        let _ = std::fs::create_dir_all(&dir);
        let mut core = MobileCore::new(dir.to_str().unwrap());
        let now = now_epoch();
        let local = now + 8 * 3600;
        let day_start = local - local % 86400;
        let expected = day_start + 86400 + 7 * 3600 - 8 * 3600;
        let resp: Value = serde_json::from_str(&core.call("pause_auto", r#"{"mode":"tomorrow"}"#)).unwrap();
        assert_eq!(resp["data"]["paused_until"].as_u64(), Some(expected));
        assert!(expected > now);
        assert!(core.state.logs.iter().any(|l| l.contains("已暂停自动守护至明天 07:00")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pause_auto_survives_restart_and_expired_pause_is_ignored() {
        let dir = std::env::temp_dir().join(format!("campusguard-pause-persist-{}", now_epoch()));
        let _ = std::fs::create_dir_all(&dir);
        let mut core = MobileCore::new(dir.to_str().unwrap());
        let resp: Value = serde_json::from_str(&core.call("pause_auto", r#"{"mode":"hour"}"#)).unwrap();
        let until = resp["data"]["paused_until"].as_u64().unwrap();
        let reloaded = MobileCore::new(dir.to_str().unwrap());
        assert_eq!(reloaded.paused_until, Some(until), "手动暂停应跨重启保留");

        // 已过期的暂停在启动时忽略，且快照不再展示
        let mut state = PersistedState::load();
        state.paused_until = Some(now_epoch().saturating_sub(1));
        state.save();
        let expired = MobileCore::new(dir.to_str().unwrap());
        assert_eq!(expired.paused_until, None);
        assert!(expired.snapshot_json()["paused_until"].is_null());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn diagnosis_reflects_peer_lease_and_wifi_layer() {
        let dir = std::env::temp_dir().join(format!("campusguard-diag-test-{}", now_epoch()));
        let _ = std::fs::create_dir_all(&dir);
        let mut core = MobileCore::new(dir.to_str().unwrap());
        core.cfg.username = "student1".into();
        core.network_wifi = Some(false);
        core.network_ssid.clear();
        core.local_ip.clear();
        core.last_net = ("linkdown".into(), "Wi-Fi 已关闭".into());
        let d = core.diagnosis();
        assert_eq!(d.state.code(), "link_down");
        assert_eq!(d.layer, crate::connection::Layer::Link);

        core.network_wifi = Some(true);
        core.local_ip = "10.0.0.5".into();
        core.last_net = ("portal".into(), "检测到认证页面".into());
        core.lease.note_kicked("student1", now_epoch());
        let d = core.diagnosis();
        assert_eq!(d.state.code(), "suspended_by_peer");
        assert!(d.requires_user);
        let snap = core.snapshot_json();
        assert!(snap["yield_remaining_sec"].as_u64().unwrap() > 0);

        // 手动立即重连会收回租约（不依赖真实网络：先断言 claim 后的租约状态）
        core.lease.claim("student1", now_epoch());
        assert!(!core.lease.is_yielding("student1", now_epoch()));
        let _ = std::fs::remove_dir_all(&dir);
    }

}
