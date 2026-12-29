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
}
