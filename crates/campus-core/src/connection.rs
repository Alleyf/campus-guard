//! 统一连接状态机与可解释诊断（Epic B 核心）。
//!
//! 四端平台壳只负责采集客观证据 [`Evidence`]（链路、IP、门户可达性、会话探测结果、
//! 冷却/仲裁状态），由本模块统一给出 [`ConnectionState`] 与 [`Diagnosis`]，
//! 避免 Windows/macOS/Android/iOS 各自维护一套判定逻辑。

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    #[default]
    None,
    Wifi,
    Ethernet,
    Unknown,
}

/// 门户在线探测结果。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnlineProbe {
    #[default]
    Unknown,
    ConfirmedOnline,
    ConfirmedOffline,
}

/// 认证失败类别（用于区分凭据问题、互踢与限流）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthFailure {
    #[default]
    None,
    CredentialsRejected,
    KickedByPeer,
    RateLimited,
}

/// 各端采集的客观证据。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    pub link_up: bool,
    pub link_kind: LinkKind,
    pub has_ip: bool,
    /// 门户是否可达：`None` 表示尚未探测。
    pub portal_reachable: Option<bool>,
    pub portal_http_status: Option<u16>,
    pub online_probe: OnlineProbe,
    /// 外网/探测目标是否可达（用于识别无感知在线/共享出口）。
    pub connectivity_ok: Option<bool>,
    pub auth_failure: AuthFailure,
    /// 认证冷却截止时间（UTC 秒）。
    pub cooldown_until: Option<u64>,
    /// 当前时间（UTC 秒）。
    pub now: u64,
    /// 同一账号其他设备在线且本机选择让出（租约仲裁）。
    pub suspended_by_peer: bool,
}

impl Evidence {
    pub fn cooldown_remaining(&self) -> Option<u64> {
        self.cooldown_until
            .and_then(|until| until.checked_sub(self.now))
            .filter(|remaining| *remaining > 0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionState {
    LinkDown,
    IpUnavailable,
    PortalUnreachable,
    SessionExpired,
    SessionKicked,
    /// 外网可达/无感知在线，但门户没有本机会话（路由器共享、802.1X 等）。
    NoSenseOnline,
    AuthCoolingDown,
    SuspendedByPeer,
    Online,
}

impl ConnectionState {
    pub fn is_online(self) -> bool {
        matches!(self, Self::Online | Self::NoSenseOnline)
    }

    pub fn is_problem(self) -> bool {
        !self.is_online()
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::LinkDown => "link_down",
            Self::IpUnavailable => "ip_unavailable",
            Self::PortalUnreachable => "portal_unreachable",
            Self::SessionExpired => "session_expired",
            Self::SessionKicked => "session_kicked",
            Self::NoSenseOnline => "no_sense_online",
            Self::AuthCoolingDown => "auth_cooling_down",
            Self::SuspendedByPeer => "suspended_by_peer",
            Self::Online => "online",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    Link,
    Network,
    Portal,
    Auth,
    Arbitration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NextAction {
    None,
    ConnectNetwork,
    RenewIp,
    RefreshSession,
    Reauth,
    WaitCooldown,
    WaitPeer,
    FixCredentials,
    RetryProbe,
}

impl NextAction {
    /// 是否适合由守护流程自动执行（不需要用户先处理）。
    pub fn is_automatic(self) -> bool {
        !matches!(
            self,
            Self::None | Self::FixCredentials | Self::WaitPeer | Self::ConnectNetwork
        )
    }
}

/// 面向用户的诊断结果；文案避免技术术语，细节留给调试模式日志。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnosis {
    pub state: ConnectionState,
    pub layer: Layer,
    pub summary: String,
    pub next_action: NextAction,
    pub retry_after_sec: Option<u64>,
    pub requires_user: bool,
}

fn diagnosis(
    state: ConnectionState,
    layer: Layer,
    summary: impl Into<String>,
    next_action: NextAction,
    retry_after_sec: Option<u64>,
) -> Diagnosis {
    Diagnosis {
        state,
        layer,
        summary: summary.into(),
        next_action,
        retry_after_sec,
        requires_user: matches!(
            next_action,
            NextAction::FixCredentials | NextAction::ConnectNetwork | NextAction::WaitPeer
        ),
    }
}

/// 根据证据做统一状态分类与下一步建议。
///
/// 判定优先级：已确认在线 > 同账号让出 > 链路/网络层 > 被挤提示 > 冷却/认证失败
/// > 门户可达性 > 会话过期 > 无感知在线。
pub fn classify(ev: &Evidence) -> Diagnosis {
    if ev.online_probe == OnlineProbe::ConfirmedOnline {
        return diagnosis(
            ConnectionState::Online,
            Layer::Auth,
            "校园网连接正常",
            NextAction::None,
            None,
        );
    }

    if ev.suspended_by_peer {
        let remain = ev.cooldown_remaining();
        return diagnosis(
            ConnectionState::SuspendedByPeer,
            Layer::Arbitration,
            "同一账号的其他设备已上线，本机已暂停自动重连",
            NextAction::WaitPeer,
            remain,
        );
    }

    if !ev.link_up {
        let summary = match ev.link_kind {
            LinkKind::Wifi => "Wi-Fi 未连接，请先连接校园网",
            LinkKind::Ethernet => "网线未连接，请检查有线网络",
            LinkKind::None | LinkKind::Unknown => "当前没有可用网络连接",
        };
        return diagnosis(
            ConnectionState::LinkDown,
            Layer::Link,
            summary,
            NextAction::ConnectNetwork,
            None,
        );
    }

    if !ev.has_ip {
        return diagnosis(
            ConnectionState::IpUnavailable,
            Layer::Network,
            "已连接网络但未获取到地址，正在等待网络就绪",
            NextAction::RenewIp,
            None,
        );
    }

    let cooldown = ev.cooldown_remaining();

    if ev.auth_failure == AuthFailure::KickedByPeer {
        let next = if cooldown.is_some() {
            NextAction::WaitCooldown
        } else {
            NextAction::Reauth
        };
        return diagnosis(
            ConnectionState::SessionKicked,
            Layer::Auth,
            "账号已在其他设备登录，本机可稍后重新连接",
            next,
            cooldown,
        );
    }

    if let Some(remain) = cooldown {
        return diagnosis(
            ConnectionState::AuthCoolingDown,
            Layer::Auth,
            "刚刚认证未成功，正在冷却等待后自动重试",
            NextAction::WaitCooldown,
            Some(remain),
        );
    }

    if ev.portal_reachable == Some(false) {
        return diagnosis(
            ConnectionState::PortalUnreachable,
            Layer::Portal,
            "无法访问校园网认证页面，请检查网络或稍后重试",
            NextAction::RetryProbe,
            None,
        );
    }

    if ev.online_probe == OnlineProbe::ConfirmedOffline {
        if ev.auth_failure == AuthFailure::CredentialsRejected {
            return diagnosis(
                ConnectionState::SessionExpired,
                Layer::Auth,
                "校园网登录未成功，请检查账号和密码",
                NextAction::FixCredentials,
                None,
            );
        }
        let next = if ev.auth_failure == AuthFailure::RateLimited {
            NextAction::WaitCooldown
        } else {
            NextAction::Reauth
        };
        let summary = if ev.auth_failure == AuthFailure::RateLimited {
            "认证请求过于频繁，正在等待后重试"
        } else {
            "校园网会话已失效，正在重新连接"
        };
        return diagnosis(
            ConnectionState::SessionExpired,
            Layer::Auth,
            summary,
            next,
            None,
        );
    }

    if ev.connectivity_ok == Some(true) {
        return diagnosis(
            ConnectionState::NoSenseOnline,
            Layer::Portal,
            "网络已可访问，但尚未获取到校园网会话",
            NextAction::RefreshSession,
            None,
        );
    }

    // 证据不足（尚未探测完成）：按无感在线待刷新处理，交由平台壳补充探测。
    diagnosis(
        ConnectionState::NoSenseOnline,
        Layer::Portal,
        "正在确认校园网连接状态",
        NextAction::RetryProbe,
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_online_evidence() -> Evidence {
        Evidence {
            link_up: true,
            link_kind: LinkKind::Wifi,
            has_ip: true,
            portal_reachable: Some(true),
            online_probe: OnlineProbe::Unknown,
            now: 1_000,
            ..Default::default()
        }
    }

    #[test]
    fn link_and_ip_layers_are_classified_first() {
        let ev = Evidence {
            link_up: false,
            link_kind: LinkKind::Wifi,
            ..Default::default()
        };
        let d = classify(&ev);
        assert_eq!(d.state, ConnectionState::LinkDown);
        assert_eq!(d.layer, Layer::Link);
        assert_eq!(d.next_action, NextAction::ConnectNetwork);
        assert!(d.requires_user);

        let ev = Evidence {
            link_up: true,
            link_kind: LinkKind::Ethernet,
            has_ip: false,
            ..Default::default()
        };
        let d = classify(&ev);
        assert_eq!(d.state, ConnectionState::IpUnavailable);
        assert_eq!(d.layer, Layer::Network);
        assert_eq!(d.next_action, NextAction::RenewIp);
        assert!(!d.requires_user);
    }

    #[test]
    fn confirmed_online_wins_over_cooldown() {
        let mut ev = base_online_evidence();
        ev.online_probe = OnlineProbe::ConfirmedOnline;
        ev.cooldown_until = Some(2_000);
        let d = classify(&ev);
        assert_eq!(d.state, ConnectionState::Online);
        assert_eq!(d.next_action, NextAction::None);
        assert!(!d.requires_user);
    }

    #[test]
    fn peer_suspension_yields_with_remaining_time() {
        let mut ev = base_online_evidence();
        ev.suspended_by_peer = true;
        ev.cooldown_until = Some(1_030);
        let d = classify(&ev);
        assert_eq!(d.state, ConnectionState::SuspendedByPeer);
        assert_eq!(d.layer, Layer::Arbitration);
        assert_eq!(d.next_action, NextAction::WaitPeer);
        assert_eq!(d.retry_after_sec, Some(30));
        assert!(d.requires_user);
    }

    #[test]
    fn kicked_session_reports_kick_before_cooldown() {
        let mut ev = base_online_evidence();
        ev.auth_failure = AuthFailure::KickedByPeer;
        ev.cooldown_until = Some(1_060);
        let d = classify(&ev);
        assert_eq!(d.state, ConnectionState::SessionKicked);
        assert_eq!(d.next_action, NextAction::WaitCooldown);
        assert_eq!(d.retry_after_sec, Some(60));

        ev.cooldown_until = None;
        let d = classify(&ev);
        assert_eq!(d.next_action, NextAction::Reauth);
    }

    #[test]
    fn cooldown_blocks_automatic_retry() {
        let mut ev = base_online_evidence();
        ev.cooldown_until = Some(1_015);
        ev.portal_reachable = Some(false);
        let d = classify(&ev);
        assert_eq!(d.state, ConnectionState::AuthCoolingDown);
        assert_eq!(d.next_action, NextAction::WaitCooldown);
        assert_eq!(d.retry_after_sec, Some(15));
    }

    #[test]
    fn portal_and_session_failures_have_distinct_actions() {
        let mut ev = base_online_evidence();
        ev.portal_reachable = Some(false);
        let d = classify(&ev);
        assert_eq!(d.state, ConnectionState::PortalUnreachable);
        assert_eq!(d.next_action, NextAction::RetryProbe);

        let mut ev = base_online_evidence();
        ev.online_probe = OnlineProbe::ConfirmedOffline;
        let d = classify(&ev);
        assert_eq!(d.state, ConnectionState::SessionExpired);
        assert_eq!(d.next_action, NextAction::Reauth);

        ev.auth_failure = AuthFailure::CredentialsRejected;
        let d = classify(&ev);
        assert_eq!(d.next_action, NextAction::FixCredentials);
        assert!(d.requires_user);

        ev.auth_failure = AuthFailure::RateLimited;
        let d = classify(&ev);
        assert_eq!(d.next_action, NextAction::WaitCooldown);
    }

    #[test]
    fn no_sense_online_detected_by_connectivity() {
        let mut ev = base_online_evidence();
        ev.connectivity_ok = Some(true);
        let d = classify(&ev);
        assert_eq!(d.state, ConnectionState::NoSenseOnline);
        assert!(d.state.is_online());
        assert_eq!(d.next_action, NextAction::RefreshSession);

        let ev = Evidence {
            link_up: true,
            has_ip: true,
            ..Default::default()
        };
        let d = classify(&ev);
        assert_eq!(d.state, ConnectionState::NoSenseOnline);
        assert_eq!(d.next_action, NextAction::RetryProbe);
    }

    #[test]
    fn all_connection_states_expose_stable_codes_and_semantics() {
        let expected = [
            (ConnectionState::LinkDown, "link_down", false, true),
            (ConnectionState::IpUnavailable, "ip_unavailable", false, true),
            (ConnectionState::PortalUnreachable, "portal_unreachable", false, true),
            (ConnectionState::SessionExpired, "session_expired", false, true),
            (ConnectionState::SessionKicked, "session_kicked", false, true),
            (ConnectionState::NoSenseOnline, "no_sense_online", true, false),
            (ConnectionState::AuthCoolingDown, "auth_cooling_down", false, true),
            (ConnectionState::SuspendedByPeer, "suspended_by_peer", false, true),
            (ConnectionState::Online, "online", true, false),
        ];
        assert_eq!(expected.len(), 9);
        let mut codes = std::collections::BTreeSet::new();
        for (state, code, online, problem) in expected {
            assert_eq!(state.code(), code);
            assert_eq!(state.is_online(), online, "{state:?}");
            assert_eq!(state.is_problem(), problem, "{state:?}");
            assert!(codes.insert(code), "重复 code: {code}");
            let json = serde_json::to_string(&state).unwrap();
            assert_eq!(json, format!("\"{code}\""));
            let parsed: ConnectionState = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed, state);
        }
    }

    #[test]
    fn full_state_priority_matrix_is_reachable_and_deterministic() {
        let mut cases: Vec<(Evidence, ConnectionState, Layer, NextAction, bool)> = Vec::new();

        // 1. LinkDown（Wi-Fi / 以太网 / 未知）
        cases.push((
            Evidence { link_up: false, link_kind: LinkKind::Ethernet, now: 100, ..Default::default() },
            ConnectionState::LinkDown, Layer::Link, NextAction::ConnectNetwork, true,
        ));
        cases.push((
            Evidence { link_up: false, link_kind: LinkKind::None, now: 100, ..Default::default() },
            ConnectionState::LinkDown, Layer::Link, NextAction::ConnectNetwork, true,
        ));
        // 2. IpUnavailable
        cases.push((
            Evidence { link_up: true, link_kind: LinkKind::Wifi, has_ip: false, now: 100, ..Default::default() },
            ConnectionState::IpUnavailable, Layer::Network, NextAction::RenewIp, false,
        ));
        // 3. PortalUnreachable
        cases.push((
            Evidence { link_up: true, has_ip: true, portal_reachable: Some(false), now: 100, ..Default::default() },
            ConnectionState::PortalUnreachable, Layer::Portal, NextAction::RetryProbe, false,
        ));
        // 4. SessionExpired（普通过期 / 凭据错误 / 限流）
        cases.push((
            Evidence { link_up: true, has_ip: true, portal_reachable: Some(true), online_probe: OnlineProbe::ConfirmedOffline, now: 100, ..Default::default() },
            ConnectionState::SessionExpired, Layer::Auth, NextAction::Reauth, false,
        ));
        cases.push((
            Evidence { link_up: true, has_ip: true, portal_reachable: Some(true), online_probe: OnlineProbe::ConfirmedOffline, auth_failure: AuthFailure::CredentialsRejected, now: 100, ..Default::default() },
            ConnectionState::SessionExpired, Layer::Auth, NextAction::FixCredentials, true,
        ));
        cases.push((
            Evidence { link_up: true, has_ip: true, portal_reachable: Some(true), online_probe: OnlineProbe::ConfirmedOffline, auth_failure: AuthFailure::RateLimited, now: 100, ..Default::default() },
            ConnectionState::SessionExpired, Layer::Auth, NextAction::WaitCooldown, false,
        ));
        // 5. SessionKicked（无冷却 / 有冷却）
        cases.push((
            Evidence { link_up: true, has_ip: true, portal_reachable: Some(true), auth_failure: AuthFailure::KickedByPeer, now: 100, ..Default::default() },
            ConnectionState::SessionKicked, Layer::Auth, NextAction::Reauth, false,
        ));
        cases.push((
            Evidence { link_up: true, has_ip: true, portal_reachable: Some(true), auth_failure: AuthFailure::KickedByPeer, cooldown_until: Some(130), now: 100, ..Default::default() },
            ConnectionState::SessionKicked, Layer::Auth, NextAction::WaitCooldown, false,
        ));
        // 6. NoSenseOnline（外网可达 / 尚未探测）
        cases.push((
            Evidence { link_up: true, has_ip: true, portal_reachable: Some(true), connectivity_ok: Some(true), now: 100, ..Default::default() },
            ConnectionState::NoSenseOnline, Layer::Portal, NextAction::RefreshSession, false,
        ));
        cases.push((
            Evidence { link_up: true, has_ip: true, now: 100, ..Default::default() },
            ConnectionState::NoSenseOnline, Layer::Portal, NextAction::RetryProbe, false,
        ));
        // 7. AuthCoolingDown
        cases.push((
            Evidence { link_up: true, has_ip: true, portal_reachable: Some(true), cooldown_until: Some(145), now: 100, ..Default::default() },
            ConnectionState::AuthCoolingDown, Layer::Auth, NextAction::WaitCooldown, false,
        ));
        // 8. SuspendedByPeer
        cases.push((
            Evidence { link_up: true, has_ip: true, portal_reachable: Some(true), suspended_by_peer: true, cooldown_until: Some(460), now: 100, ..Default::default() },
            ConnectionState::SuspendedByPeer, Layer::Arbitration, NextAction::WaitPeer, true,
        ));
        // 9. Online（已确认在线优先级最高，即使同时存在冷却/让出/掉链路证据）
        cases.push((
            Evidence { link_up: false, link_kind: LinkKind::Wifi, has_ip: false, online_probe: OnlineProbe::ConfirmedOnline, auth_failure: AuthFailure::KickedByPeer, suspended_by_peer: true, cooldown_until: Some(999), now: 100, ..Default::default() },
            ConnectionState::Online, Layer::Auth, NextAction::None, false,
        ));

        let mut seen = std::collections::BTreeSet::new();
        for (ev, state, layer, action, requires_user) in cases {
            let d = classify(&ev);
            assert_eq!(d.state, state, "evidence={ev:?} -> {d:?}");
            assert_eq!(d.layer, layer, "state={state:?}");
            assert_eq!(d.next_action, action, "state={state:?}");
            assert_eq!(d.requires_user, requires_user, "state={state:?}");
            assert!(!d.summary.trim().is_empty(), "state={state:?} 缺少用户文案");
            seen.insert(state.code());
        }
        assert_eq!(seen.len(), 9, "矩阵应覆盖全部 9 种连接状态");
    }

    #[test]
    fn cooldown_boundary_and_diagnosis_helpers() {
        let ev = Evidence {
            cooldown_until: Some(100),
            now: 100,
            ..Default::default()
        };
        assert_eq!(ev.cooldown_remaining(), None, "截止时刻等于当前时间视为已到期");
        let ev = Evidence {
            cooldown_until: Some(99),
            now: 100,
            ..Default::default()
        };
        assert_eq!(ev.cooldown_remaining(), None);
        let ev = Evidence {
            cooldown_until: Some(101),
            now: 100,
            ..Default::default()
        };
        assert_eq!(ev.cooldown_remaining(), Some(1));

        // 冷却已过期时不再阻断，直接进入会话/无感分支
        let mut ev = base_online_evidence();
        ev.cooldown_until = Some(1_000);
        ev.online_probe = OnlineProbe::ConfirmedOffline;
        let d = classify(&ev);
        assert_eq!(d.state, ConnectionState::SessionExpired);
        assert_eq!(d.next_action, NextAction::Reauth);
        assert_eq!(d.retry_after_sec, None);
    }

    #[test]
    fn suspended_by_peer_takes_priority_over_link_down_and_kick() {
        let mut ev = base_online_evidence();
        ev.suspended_by_peer = true;
        ev.link_up = false;
        ev.auth_failure = AuthFailure::KickedByPeer;
        let d = classify(&ev);
        assert_eq!(d.state, ConnectionState::SuspendedByPeer);
        assert_eq!(d.next_action, NextAction::WaitPeer);
        assert_eq!(d.layer, Layer::Arbitration);
    }

    #[test]
    fn next_action_automatic_and_user_action_matrix() {
        for action in [
            NextAction::None,
            NextAction::FixCredentials,
            NextAction::WaitPeer,
            NextAction::ConnectNetwork,
        ] {
            assert!(!action.is_automatic(), "{action:?} 不应由守护自动执行");
        }
        for action in [
            NextAction::RenewIp,
            NextAction::RefreshSession,
            NextAction::Reauth,
            NextAction::WaitCooldown,
            NextAction::RetryProbe,
        ] {
            assert!(action.is_automatic(), "{action:?} 应可由守护自动重试");
        }
        for action in [NextAction::None, NextAction::RenewIp, NextAction::RefreshSession, NextAction::Reauth, NextAction::WaitCooldown, NextAction::FixCredentials, NextAction::RetryProbe] {
            let json = serde_json::to_string(&action).unwrap();
            let back: NextAction = serde_json::from_str(&json).unwrap();
            assert_eq!(back, action);
        }
    }
}
