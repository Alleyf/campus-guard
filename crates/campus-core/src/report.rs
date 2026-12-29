//! 可观测性报告：按 UTC+8 自然日聚合守护采样与断线事件，生成日报 / 周报卡片与分享文案。
//! 所有输出只含统计量与公开学校标识，不含账号、密码、Cookie、IP、门户参数或设备凭据。

use crate::config;
use crate::history::{self, Cause, DisconnectEvent, History};
use crate::schools;
use crate::state::{self, PersistedState};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const CARD_WIDTH: u32 = 720;
pub const CARD_HEIGHT: u32 = 1040;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Range {
    Day,
    Week,
}

impl Range {
    pub fn label(self) -> &'static str {
        match self {
            Range::Day => "守护日报",
            Range::Week => "守护周报",
        }
    }

    pub fn parse(raw: &str) -> Self {
        if raw.eq_ignore_ascii_case("week") || raw.eq_ignore_ascii_case("weekly") {
            Range::Week
        } else {
            Range::Day
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DayPoint {
    pub day: String,
    pub checks: u64,
    pub heals: u64,
    pub disconnects: u64,
    pub online_rate: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub range: Range,
    pub label: String,
    pub from: String,
    pub to: String,
    pub school_name: String,
    pub score: u8,
    pub grade: String,
    pub verdict: String,
    pub checks: u64,
    pub online_checks: u64,
    pub online_rate: u8,
    pub heals: u64,
    pub failures: u64,
    pub disconnects: u64,
    pub offline_sec: u64,
    pub avg_recover_sec: u64,
    pub uptime_sec: u64,
    pub causes: Vec<(String, u64)>,
    pub days: Vec<DayPoint>,
}

/// UTC+8 当天 00:00 的 UTC epoch
fn day_start(epoch: u64) -> u64 {
    let shifted = epoch as i64 + 8 * 3600;
    (shifted.div_euclid(86400) * 86400 - 8 * 3600) as u64
}

fn day_shift(epoch: u64, days: i64) -> u64 {
    (day_start(epoch) as i64 + days * 86400).max(0) as u64
}

fn range_days(range: Range, anchor: u64) -> (String, String, u64, u64) {
    let from_epoch = match range {
        Range::Day => day_start(anchor),
        Range::Week => day_shift(anchor, -6),
    };
    let to_epoch = day_start(anchor);
    let end_exclusive = to_epoch.saturating_add(86400);
    (
        history::fmt_epoch(from_epoch)[..10].to_string(),
        history::fmt_epoch(to_epoch)[..10].to_string(),
        from_epoch,
        end_exclusive,
    )
}

pub fn grade_of(score: u8) -> &'static str {
    match score {
        90..=100 => "稳如呼吸",
        75..=89 => "运行平稳",
        60..=74 => "偶有波动",
        _ => "需要关注",
    }
}

pub fn fmt_duration(secs: u64) -> String {
    if secs == 0 {
        return "0 分钟".into();
    }
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h} 小时 {m} 分")
    } else if m > 0 {
        format!("{m} 分 {s} 秒")
    } else {
        format!("{s} 秒")
    }
}

/// 从采样与断线记录聚合报告；纯函数，便于单测与多端复用
pub fn build_report(
    range: Range,
    anchor_epoch: u64,
    cfg: &config::Config,
    state: &PersistedState,
    events: &[DisconnectEvent],
) -> Report {
    let (from, to, from_epoch, end_exclusive) = range_days(range, anchor_epoch);
    let mut checks = 0u64;
    let mut online_checks = 0u64;
    let mut heals = 0u64;
    let mut failures = 0u64;
    let mut keepalives = 0u64;
    let mut days = Vec::new();

    let mut d_epoch = from_epoch;
    while d_epoch < end_exclusive {
        let key = state::day_key(d_epoch);
        let metric = state.daily.get(&key);
        let c = metric.map(|m| m.checks).unwrap_or(0);
        let oc = metric.map(|m| m.online_checks).unwrap_or(0);
        let h = metric.map(|m| m.heals).unwrap_or(0);
        let dc = metric.map(|m| m.disconnects).unwrap_or(0);
        checks = checks.saturating_add(c);
        online_checks = online_checks.saturating_add(oc);
        heals = heals.saturating_add(h);
        failures = failures.saturating_add(metric.map(|m| m.failures).unwrap_or(0));
        keepalives = keepalives.saturating_add(metric.map(|m| m.keepalives).unwrap_or(0));
        days.push(DayPoint {
            day: key,
            checks: c,
            heals: h,
            disconnects: dc,
            online_rate: if c > 0 {
                ((oc.min(c) * 100) / c) as u8
            } else {
                0
            },
        });
        d_epoch = d_epoch.saturating_add(86400);
    }

    let mut disconnects = 0u64;
    let mut offline_sec = 0u64;
    let mut recovered_count = 0u64;
    let mut recovered_sec = 0u64;
    let mut evicted = 0u64;
    let mut expired = 0u64;
    let mut linkdown = 0u64;
    let now = history::now_epoch();

    for ev in events.iter().filter(|e| {
        e.started_epoch >= from_epoch && e.started_epoch < end_exclusive
    }) {
        disconnects += 1;
        match ev.cause {
            Cause::Evicted => evicted += 1,
            Cause::SessionExpired => expired += 1,
            Cause::LinkDown => linkdown += 1,
        }
        let sec = ev
            .offline_sec
            .unwrap_or_else(|| now.saturating_sub(ev.started_epoch));
        offline_sec = offline_sec.saturating_add(sec);
        if ev.recovered_at.is_some() {
            recovered_count += 1;
            recovered_sec = recovered_sec.saturating_add(sec);
        }
    }

    // 采样缺失时回退到断线事件口径，避免新装用户看到 0% 在线率
    let online_rate = if checks > 0 {
        ((online_checks.min(checks) * 100) / checks) as u8
    } else if disconnects == 0 {
        100
    } else {
        0
    };

    let online_score = ((online_rate as u32) * 60 / 100) as u8;
    let heal_score = if heals + failures == 0 {
        20
    } else {
        ((heals * 20) / (heals + failures)) as u8
    };
    let offline_penalty = ((offline_sec / 60).min(10) as u8) * 2;
    let score = online_score
        .saturating_add(heal_score)
        .saturating_add(20)
        .saturating_sub(offline_penalty)
        .min(100);

    let avg_recover_sec = if recovered_count > 0 {
        recovered_sec / recovered_count
    } else {
        0
    };
    let uptime_sec = state.uptime_sec;
    let grade = grade_of(score).to_string();
    let verdict = if disconnects == 0 && score >= 90 {
        "连接安静如常，没有需要打扰你的时刻。".to_string()
    } else if score >= 75 {
        format!("自动自愈 {} 次，平均 {} 恢复。", heals, fmt_duration(avg_recover_sec))
    } else {
        format!("出现 {disconnects} 次断线，仍守住了每一次重连。")
    };
    let _ = keepalives;

    let all = schools::load_all();
    let school_name = schools::find(&all, &cfg.school_id)
        .map(|s| s.name.clone())
        .unwrap_or_else(|| "校园网".into());

    Report {
        range,
        label: range.label().into(),
        from,
        to,
        school_name,
        score,
        grade,
        verdict,
        checks,
        online_checks,
        online_rate,
        heals,
        failures,
        disconnects,
        offline_sec,
        avg_recover_sec,
        uptime_sec,
        causes: vec![
            ("被挤掉".into(), evicted),
            ("会话失活".into(), expired),
            ("链路中断".into(), linkdown),
        ],
        days,
    }
}

pub fn current_report(range: Range, cfg: &config::Config) -> Report {
    let state = PersistedState::load();
    let events = History::load().events;
    build_report(range, history::now_epoch(), cfg, &state, &events)
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// 生成适合手机分享的竖版卡片 SVG（720×1040）
pub fn render_card_svg(report: &Report, school_logo_uri: Option<&str>) -> String {
    let date_text = if report.from == report.to {
        report.from.clone()
    } else {
        format!("{} — {}", report.from, report.to)
    };
    let rate_bar = (report.online_rate as f64 * 2.4).round() as u32;
    let cause_total = report.causes.iter().map(|(_, n)| *n).sum::<u64>().max(1);
    let mut cause_rows = String::new();
    let cause_colors = ["#4FE0BD", "#6EC9F2", "#F2B86E"];
    for (i, (name, count)) in report.causes.iter().enumerate() {
        let y = 812 + i * 52;
        let w = ((*count as f64 / cause_total as f64) * 320.0).round() as u32;
        let w = if *count > 0 { w.max(6) } else { 0 };
        cause_rows.push_str(&format!(
            "<text x=\"56\" y=\"{y}\" font-size=\"18\" fill=\"#BFE3DF\">{name}</text>\
             <rect x=\"176\" y=\"{y2}\" width=\"320\" height=\"10\" rx=\"5\" fill=\"#134B47\"/>\
             <rect x=\"176\" y=\"{y2}\" width=\"{w}\" height=\"10\" rx=\"5\" fill=\"{color}\"/>\
             <text x=\"516\" y=\"{y}\" font-size=\"18\" fill=\"#EAFBF8\">{count} 次</text>",
            y2 = y - 13,
            color = cause_colors[i],
            name = esc(name),
        ));
    }
    let logo = school_logo_uri
        .filter(|s| s.starts_with("data:image/png;base64,") || s.starts_with("data:image/jpeg;base64,"))
        .map(|uri| {
            format!(
                "<clipPath id=\"logoClip\"><circle cx=\"640\" cy=\"76\" r=\"30\"/></clipPath>\
                 <circle cx=\"640\" cy=\"76\" r=\"32\" fill=\"#FFFFFF\" opacity=\"0.92\"/>\
                 <image href=\"{uri}\" x=\"610\" y=\"46\" width=\"60\" height=\"60\" \
                        preserveAspectRatio=\"xMidYMid meet\" clip-path=\"url(#logoClip)\"/>"
            )
        })
        .unwrap_or_default();

    let summary = if report.range == Range::Day {
        "今日守护摘要"
    } else {
        "近 7 天守护摘要"
    };
    let recover_text = if report.disconnects > 0 {
        fmt_duration(report.avg_recover_sec)
    } else {
        "--".into()
    };

    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{W}" height="{H}" viewBox="0 0 {W} {H}">
<defs>
  <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">
    <stop offset="0" stop-color="#082B29"/><stop offset="0.55" stop-color="#0C3E3B"/><stop offset="1" stop-color="#0A2328"/>
  </linearGradient>
  <linearGradient id="mint" x1="0" y1="0" x2="1" y2="0">
    <stop offset="0" stop-color="#4FE0BD"/><stop offset="1" stop-color="#7CE8D4"/>
  </linearGradient>
</defs>
<rect width="{W}" height="{H}" fill="url(#bg)"/>
<circle cx="670" cy="120" r="180" fill="#4FE0BD" opacity="0.05"/>
<circle cx="40" cy="940" r="210" fill="#4FE0BD" opacity="0.04"/>
<g font-family="Microsoft YaHei, PingFang SC, Noto Sans CJK SC, sans-serif">
  <path d="M56 54 L74 46 L92 54 L92 72 C92 86 74 96 74 96 C74 96 56 86 56 72 Z" fill="url(#mint)"/>
  <path d="M65 70 L72 77 L84 63" fill="none" stroke="#082B29" stroke-width="4" stroke-linecap="round" stroke-linejoin="round"/>
  <text x="108" y="74" font-size="30" font-weight="700" fill="#F2FFFC">CampusGuard</text>
  <text x="56" y="128" font-size="20" fill="#9FD4CD">{school} · {date}</text>
  <rect x="480" y="46" width="116" height="34" rx="17" fill="#4FE0BD" opacity="0.18"/>
  <text x="538" y="69" font-size="18" font-weight="600" fill="#7CE8D4" text-anchor="middle">{label}</text>
  {logo}

  <rect x="40" y="164" width="640" height="228" rx="28" fill="#FFFFFF" opacity="0.06"/>
  <text x="68" y="212" font-size="20" fill="#9FD4CD">连接健康度</text>
  <text x="68" y="320" font-size="108" font-weight="700" fill="#F2FFFC">{score}</text>
  <text x="284" y="318" font-size="28" fill="#7CE8D4">/ 100</text>
  <rect x="392" y="234" width="148" height="40" rx="20" fill="#4FE0BD" opacity="0.18"/>
  <text x="466" y="261" font-size="20" font-weight="600" fill="#7CE8D4" text-anchor="middle">{grade}</text>
  <text x="392" y="310" font-size="18" fill="#BFE3DF">在线率 {rate}%</text>
  <rect x="392" y="328" width="240" height="10" rx="5" fill="#134B47"/>
  <rect x="392" y="328" width="{rate_bar}" height="10" rx="5" fill="url(#mint)"/>
  <text x="68" y="364" font-size="18" fill="#BFE3DF">{verdict}</text>

  <text x="56" y="440" font-size="22" font-weight="600" fill="#F2FFFC">{summary}</text>
  <rect x="40" y="462" width="640" height="256" rx="28" fill="#FFFFFF" opacity="0.06"/>
  <text x="72" y="512" font-size="16" fill="#9FD4CD">在线率</text>
  <text x="72" y="552" font-size="32" font-weight="700" fill="#F2FFFC">{rate}%</text>
  <text x="288" y="512" font-size="16" fill="#9FD4CD">自动自愈</text>
  <text x="288" y="552" font-size="32" font-weight="700" fill="#F2FFFC">{heals} 次</text>
  <text x="504" y="512" font-size="16" fill="#9FD4CD">断线次数</text>
  <text x="504" y="552" font-size="32" font-weight="700" fill="#F2FFFC">{disconnects} 次</text>
  <line x1="72" y1="580" x2="648" y2="580" stroke="#FFFFFF" stroke-opacity="0.1"/>
  <text x="72" y="622" font-size="16" fill="#9FD4CD">平均恢复</text>
  <text x="72" y="662" font-size="28" font-weight="600" fill="#F2FFFC">{recover}</text>
  <text x="288" y="622" font-size="16" fill="#9FD4CD">探测次数</text>
  <text x="288" y="662" font-size="28" font-weight="600" fill="#F2FFFC">{checks} 次</text>
  <text x="504" y="622" font-size="16" fill="#9FD4CD">守护时长</text>
  <text x="504" y="662" font-size="28" font-weight="600" fill="#F2FFFC">{uptime}</text>

  <text x="56" y="778" font-size="22" font-weight="600" fill="#F2FFFC">断线原因分布</text>
  {cause_rows}

  <line x1="56" y1="964" x2="664" y2="964" stroke="#FFFFFF" stroke-opacity="0.12"/>
  <text x="56" y="1002" font-size="18" fill="#9FD4CD">安静守护每一次连接</text>
  <text x="664" y="1002" font-size="16" fill="#7CE8D4" text-anchor="end">CampusGuard · {date}</text>
</g>
</svg>"##,
        W = CARD_WIDTH,
        H = CARD_HEIGHT,
        school = esc(&report.school_name),
        date = esc(&date_text),
        label = esc(&report.label),
        grade = esc(&report.grade),
        rate = report.online_rate,
        rate_bar = rate_bar.min(240),
        score = report.score,
        verdict = esc(&report.verdict),
        summary = esc(summary),
        heals = report.heals,
        disconnects = report.disconnects,
        recover = esc(&recover_text),
        checks = report.checks,
        uptime = esc(&fmt_duration(report.uptime_sec)),
        cause_rows = cause_rows,
        logo = logo,
    )
}

pub fn render_card_png(report: &Report, school_logo_uri: Option<&str>) -> Option<Vec<u8>> {
    let svg = render_card_svg(report, school_logo_uri);
    let opts = resvg::usvg::Options::default();
    // usvg::Resolvers::default() 不含任何字体；必须显式挂载系统字体库，否则卡片文字会被跳过
    let font = resvg::usvg::FontdbResolver::system();
    let mut resolvers = resvg::usvg::Resolvers::default();
    resolvers.font = &font;
    let tree = resvg::usvg::Tree::from_data(svg.as_bytes(), &opts, &resolvers).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(CARD_WIDTH, CARD_HEIGHT)?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::identity(),
        &mut pixmap.as_mut(),
    );
    pixmap.encode_png().ok()
}

/// 生成可复制 / 系统分享的纯文本摘要（无账号与网络凭据）
pub fn share_text(report: &Report) -> String {
    let date_text = if report.from == report.to {
        report.from.clone()
    } else {
        format!("{} — {}", report.from, report.to)
    };
    let recover = if report.disconnects > 0 {
        fmt_duration(report.avg_recover_sec)
    } else {
        "--".into()
    };
    format!(
        "CampusGuard {} · {}\n\
         {} | 健康度 {} 分（{}）\n\
         在线率 {}% · 自动自愈 {} 次 · 断线 {} 次\n\
         平均恢复 {} · 探测 {} 次 · 累计守护 {}\n\
         {}\n\
         — 安静守护每一次连接",
        report.label,
        date_text,
        report.school_name,
        report.score,
        report.grade,
        report.online_rate,
        report.heals,
        report.disconnects,
        recover,
        report.checks,
        fmt_duration(report.uptime_sec),
        report.verdict,
    )
}

pub fn report_json(report: &Report, with_card: bool, school_logo_uri: Option<&str>) -> Value {
    let mut out = json!({
        "range": report.range,
        "label": report.label,
        "from": report.from,
        "to": report.to,
        "school_name": report.school_name,
        "score": report.score,
        "grade": report.grade,
        "verdict": report.verdict,
        "online_rate": report.online_rate,
        "checks": report.checks,
        "heals": report.heals,
        "failures": report.failures,
        "disconnects": report.disconnects,
        "offline_sec": report.offline_sec,
        "avg_recover_sec": report.avg_recover_sec,
        "uptime_sec": report.uptime_sec,
        "causes": report.causes,
        "days": report.days,
        "text": share_text(report),
    });
    if with_card {
        let png = render_card_png(report, school_logo_uri);
        out["card"] = match png {
            Some(bytes) => Value::String(format!(
                "data:image/png;base64,{}",
                crate::mobile::base64_encode(&bytes)
            )),
            None => Value::Null,
        };
        out["svg"] = Value::String(render_card_svg(report, school_logo_uri));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schools;
    use crate::state::DailyMetric;

    #[test]
    fn day_and_week_ranges_are_utc8() {
        let anchor = 1_767_000_000; // 2025-12-29 17:20 UTC+8
        assert_eq!(range_days(Range::Day, anchor).0, "2025-12-29");
        assert_eq!(range_days(Range::Day, anchor).1, "2025-12-29");
        assert_eq!(range_days(Range::Week, anchor).0, "2025-12-23");
        assert_eq!(range_days(Range::Week, anchor).1, "2025-12-29");
    }

    #[test]
    fn report_aggregates_metrics_and_events() {
        let mut cfg = config::Config::default();
        cfg.school_id = schools::hust().id;
        let anchor = 1_767_000_000;
        let mut state = PersistedState::default();
        state.uptime_sec = 7200;
        let mut m = DailyMetric::default();
        m.checks = 100;
        m.online_checks = 98;
        m.heals = 3;
        m.failures = 1;
        state.daily.insert("2025-12-29".into(), m);
        let events = vec![DisconnectEvent {
            id: 1,
            started_epoch: anchor - 30,
            started_at: history::fmt_epoch(anchor - 30),
            cause: Cause::Evicted,
            label: Cause::Evicted.label().into(),
            detail: String::new(),
            evidence: String::new(),
            recovered_at: Some(history::fmt_epoch(anchor - 20)),
            offline_sec: Some(10),
            heal: "自动自愈".into(),
        }];
        let day = build_report(Range::Day, anchor, &cfg, &state, &events);
        assert_eq!(day.online_rate, 98);
        assert_eq!(day.heals, 3);
        assert_eq!(day.disconnects, 1);
        assert_eq!(day.avg_recover_sec, 10);
        assert_eq!(day.causes[0].1, 1);
        assert!(day.score >= 90);
        assert!(share_text(&day).contains("CampusGuard"));
        let svg = render_card_svg(&day, None);
        assert!(svg.contains("CampusGuard") && svg.contains("98%"));
        assert!(render_card_png(&day, None).is_some());
        let week = build_report(Range::Week, anchor, &cfg, &state, &events);
        assert_eq!(week.days.len(), 7);
        assert_eq!(week.heals, 3);
    }
}
