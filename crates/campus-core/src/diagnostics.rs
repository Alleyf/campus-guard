//! 一键脱敏诊断包：把运行状态、断线归因与日志整理为可安全分享的文本。
//! 严格不含账号、密码、Cookie、门户 queryString、IP、MAC、邮箱或学号等个人/网络凭据。

use crate::config::Config;
use crate::history::{fmt_epoch, now_epoch, DisconnectEvent};
use crate::mobile::redact_log;
use crate::report::{self, Range};
use crate::schools;
use crate::state::PersistedState;

fn redact_emails(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'@' {
            let mut start = i;
            while start > 0
                && (b[start - 1].is_ascii_alphanumeric() || b"._%+-".contains(&b[start - 1]))
            {
                start -= 1;
            }
            let mut end = i + 1;
            while end < b.len() && (b[end].is_ascii_alphanumeric() || b[end] == b'.' || b[end] == b'-')
            {
                end += 1;
            }
            if start < i && end > i + 1 {
                out.push_str("EMAIL***");
                i = end;
                continue;
            }
        }
        let c = s[i..].chars().next().unwrap_or('?');
        out.push(c);
        i += c.len_utf8();
    }
    out
}

/// 判断一条运行日志是否包含普通用户难以理解的底层技术细节（HTTP 状态、queryString、ifindex 等）。
/// 默认界面不展示这些行，开启调试模式后再完整呈现。
pub fn is_technical_log(line: &str) -> bool {
    let l = line.to_lowercase();
    const MARKERS: &[&str] = &[
        "诊断",
        "querystring",
        "userindex",
        "ifindex",
        "http ",
        "→http",
        "location=",
        "参数=[",
        "本机ip=",
        "cookie",
        "jsessionid",
        "cas ",
        "cas ",
        " cas",
        "selfurl",
        "socket",
        "dns",
        "302",
        "401",
        "404",
        "500",
        "json",
        "解析失败",
        "响应头",
        "空响应",
        "读取超时",
        "候选[",
        "mab",
        "无感认证绑定",
        "bound",
        "wlan",
        "ip:",
    ];
    MARKERS.iter().any(|m| l.contains(m))
}

/// 面向普通用户过滤日志；调试模式返回完整原始日志。
pub fn public_logs(logs: &[String], debug: bool) -> Vec<String> {
    if debug {
        return logs.to_vec();
    }
    logs.iter()
        .filter(|line| !is_technical_log(line))
        .cloned()
        .collect()
}

/// 把底层探测详情转换为普通用户能理解的说明；调试模式保留原文。
pub fn public_detail(detail: &str, debug: bool) -> String {
    if debug {
        return detail.to_string();
    }
    let d = detail.trim();
    if d.is_empty() {
        return String::new();
    }
    let lower = d.to_lowercase();
    if lower.contains("http")
        || lower.contains("dns")
        || lower.contains("链路")
        || lower.contains("不可达")
        || lower.contains("超时")
        || lower.contains("失败")
        || lower.contains("空响应")
        || lower.contains("参数")
    {
        return "网络暂时不可用，正在持续监测".into();
    }
    detail.to_string()
}

/// 将核心返回的技术性失败说明转成简洁的用户提示；调试模式保留原文。
pub fn public_message(msg: &str, debug: bool) -> String {
    if debug {
        return msg.to_string();
    }
    let m = msg.trim();
    if m.is_empty() {
        return String::new();
    }
    let lower = m.to_lowercase();
    let technical = lower.contains("querystring")
        || lower.contains("userindex")
        || lower.contains("http")
        || lower.contains("ifindex")
        || lower.contains("cookie")
        || lower.contains("jsessionid")
        || lower.contains("诊断")
        || lower.contains("本机ip")
        || lower.contains("候选")
        || lower.contains("接口")
        || lower.contains("socket")
        || lower.contains("json");
    if !technical {
        return m.to_string();
    }
    if lower.contains("querystring") || lower.contains("认证参数") {
        "暂时未能刷新门户会话，请稍后重试".into()
    } else if lower.contains("下发") || lower.contains("门户") {
        "校园网门户暂时没有返回会话信息，请稍后重试".into()
    } else {
        "操作未完成，请稍后重试；如持续失败可前往「关于」开启调试模式查看详情".into()
    }
}

pub fn redact_text(text: &str) -> String {
    let base = redact_emails(&redact_log(text));
    let bytes = base.as_bytes();
    let mut out = String::with_capacity(base.len());
    let mut i = 0;
    while i < bytes.len() {
        // IPv4
        if let Some(end) = scan_ipv4(&base, i) {
            out.push_str("IP***");
            i = end;
            continue;
        }
        // MAC
        if let Some(end) = scan_mac(&base, i) {
            out.push_str("MAC***");
            i = end;
            continue;
        }
        // 连续 8 位以上数字（学号 / 手机号 / 长会话 ID）
        if bytes[i].is_ascii_digit() {
            let mut end = i;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            if end - i >= 8 {
                out.push_str("ID***");
                i = end;
                continue;
            }
        }
        let c = base[i..].chars().next().unwrap_or('?');
        out.push(c);
        i += c.len_utf8();
    }
    out
}

fn scan_ipv4(s: &str, start: usize) -> Option<usize> {
    let rest = s.get(start..)?;
    let mut parts = 0;
    let mut i = 0;
    let bytes = rest.as_bytes();
    while i < bytes.len() {
        let digit_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == digit_start || i - digit_start > 3 {
            return None;
        }
        parts += 1;
        if parts == 4 {
            let next_ok = i >= bytes.len()
                || !bytes[i].is_ascii_digit()
                    && bytes[i] != b'.';
            return if next_ok { Some(start + i) } else { None };
        }
        if i >= bytes.len() || bytes[i] != b'.' {
            return None;
        }
        i += 1;
    }
    None
}

fn scan_mac(s: &str, start: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    if bytes.len() < start + 17 {
        return None;
    }
    let slice = &bytes[start..start + 17];
    for (idx, &c) in slice.iter().enumerate() {
        if idx % 3 == 2 {
            if c != b':' {
                return None;
            }
        } else if !c.is_ascii_hexdigit() {
            return None;
        }
    }
    Some(start + 17)
}

pub fn bundle_filename(epoch: u64) -> String {
    format!("CampusGuard-diagnostics-{}.txt", &fmt_epoch(epoch)[..10].replace('-', ""))
}

/// 生成脱敏诊断包；max_logs 限制日志条数，避免文本过大
pub fn build_bundle(
    cfg: &Config,
    state: &PersistedState,
    events: &[DisconnectEvent],
    app_version: &str,
    max_logs: usize,
) -> String {
    let now = now_epoch();
    let all = schools::load_all();
    let school = schools::find(&all, &cfg.school_id)
        .map(|s| s.name.as_str())
        .unwrap_or("未知学校");
    let weekly = report::build_report(Range::Week, now, cfg, state, events);
    let mut out = String::new();
    out.push_str("CampusGuard 脱敏诊断包\n");
    out.push_str(&format!("生成时间：{}\n", fmt_epoch(now)));
    out.push_str(&format!("版本：v{app_version} · 学校：{school}（{auth_mode}）\n", auth_mode = schools::find(&all, &cfg.school_id).map(|s| s.auth_mode.as_str()).unwrap_or("-")));
    out.push_str(&format!(
        "守护开关：{} · 保活：{} · Wi-Fi 重连：{} · 勿扰：{}（{}）\n",
        if cfg.enabled { "开" } else { "关" },
        if cfg.keepalive { "开" } else { "关" },
        if cfg.wifi_reconnect { "开" } else { "关" },
        if cfg.quiet_enabled { "开" } else { "关" },
        cfg.quiet_label(),
    ));
    out.push_str(&format!(
        "最近状态：{} · 累计探测 {} 次 · 自愈 {} 次 · 连续失败 {}\n",
        state.last_status, state.checks, state.heals, state.failures
    ));
    out.push_str("\n[近 7 天摘要]\n");
    out.push_str(&format!(
        "健康度 {} 分（{}）· 在线率 {}% · 断线 {} 次 · 自动自愈 {} 次\n",
        weekly.score, weekly.grade, weekly.online_rate, weekly.disconnects, weekly.heals
    ));
    out.push_str("\n[最近断线事件（已脱敏）]\n");
    let recent = events.iter().take(15);
    let mut any_event = false;
    for ev in recent {
        any_event = true;
        out.push_str(&format!(
            "- {} | {} | {} | 恢复 {} | {}\n",
            ev.started_at,
            ev.cause.label(),
            if let Some(sec) = ev.offline_sec {
                format!("{sec} 秒")
            } else {
                "进行中".into()
            },
            ev.heal,
            ev.id,
        ));
    }
    if !any_event {
        out.push_str("- 无断线记录\n");
    }
    out.push_str("\n[最近运行日志（已脱敏）]\n");
    let logs: Vec<&String> = state.logs.iter().rev().take(max_logs.min(80)).collect();
    for line in logs.iter().rev() {
        out.push_str(&redact_text(line));
        out.push('\n');
    }
    out.push_str("\n[隐私声明]\n");
    out.push_str("本诊断包已移除账号、密码、Cookie、门户 queryString、IP、MAC、邮箱与长数字标识；仅含统计与脱敏日志，可安全分享给协助排查的人。\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_network_and_identity_markers() {
        let s = "user wlanuserip=10.1.2.3 JSESSIONID=ABCDEF 02:11:22:33:44:55 13800138000 alice@example.com";
        let out = redact_text(s);
        assert!(!out.contains("10.1.2.3"));
        assert!(!out.contains("ABCDEF"));
        assert!(!out.contains("02:11:22:33:44:55"));
        assert!(!out.contains("13800138000"));
        assert!(!out.contains("alice@example.com"));
    }

    #[test]
    fn secret_newtype_never_prints_plaintext() {
        let s = crate::secrets::Secret::new("p@ssw0rd-SECRET");
        assert_eq!(format!("{s}"), "***");
        assert_eq!(format!("{s:?}"), "Secret(***)");
        assert_eq!(serde_json::to_string(&s).unwrap(), "\"***\"");
        assert_eq!(s.expose(), "p@ssw0rd-SECRET");
    }

    #[test]
    fn redacts_password_cookie_and_token_regression() {
        let raw = "login password=Sup3rSecret Cookie: JSESSIONID=COOKIE123 token=TOK456";
        let out = redact_text(raw);
        assert!(!out.contains("Sup3rSecret"), "{out}");
        assert!(!out.contains("COOKIE123"), "{out}");
        assert!(!out.contains("TOK456"), "{out}");
    }

    #[test]
    fn bundle_excludes_raw_evidence_and_keeps_summary() {
        let cfg = Config::default();
        let mut state = PersistedState::default();
        state.logs.push("[10:00:00] 认证成功 queryString=wlanuserip=10.2.3.4&wlanacip=10.0.0.1".into());
        let events = vec![DisconnectEvent {
            id: 7,
            started_epoch: now_epoch() - 10,
            started_at: fmt_epoch(now_epoch() - 10),
            cause: crate::history::Cause::Evicted,
            label: "被其他设备挤掉".into(),
            detail: "机密证据".into(),
            evidence: "wlanuserip=10.2.3.4".into(),
            recovered_at: Some(fmt_epoch(now_epoch() - 4)),
            offline_sec: Some(6),
            heal: "自动自愈".into(),
        }];
        let txt = build_bundle(&cfg, &state, &events, "1.4.0", 40);
        assert!(txt.contains("CampusGuard 脱敏诊断包"));
        assert!(txt.contains("被其他设备挤掉"));
        assert!(!txt.contains("机密证据"));
        assert!(!txt.contains("10.2.3.4"));
    }

    #[test]
    fn public_logs_hide_technical_lines_unless_debug() {
        let logs = vec![
            "[10:00:00] 手动重连成功：认证成功".to_string(),
            "[10:00:01] 门户会话诊断：HTTP 302 Location=http://x".to_string(),
            "[10:00:02] 自动探测失败：DNS 解析失败".to_string(),
            "[10:00:03] 自助服务设备同步失败：queryString 为空".to_string(),
        ];
        let pub_logs = public_logs(&logs, false);
        assert_eq!(pub_logs.len(), 1);
        assert!(pub_logs[0].contains("手动重连成功"));
        assert_eq!(public_logs(&logs, true).len(), 4);
    }

    #[test]
    fn public_message_hides_technical_words_unless_debug() {
        let raw = "未获取到认证参数 queryString";
        let shown = public_message(raw, false);
        assert!(!shown.contains("queryString"));
        assert!(shown.contains("刷新门户会话"));
        assert_eq!(public_message(raw, true), raw);
        assert_eq!(
            public_detail("探测失败：HTTP 500", false),
            "网络暂时不可用，正在持续监测"
        );
    }
}
