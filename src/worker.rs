use campus_core::connection::{self, AuthFailure, ConnectionState, Diagnosis, Evidence, LinkKind, OnlineProbe};
use campus_core::lease::LeaseBook;
use campus_core::diagnostics;
use crate::config::Config;
use crate::history::{now_epoch, Cause, DisconnectEvent, History};
use crate::net::{self, AccountInfo, EvictionSignal, NetStatus};
use crate::notify;
use crate::selfservice;
use crate::state::{self, now_hms, DailyMetric, PersistedState};
use crate::wifi;
use cpui::Waker;
use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const AUTH_WINDOW: Duration = Duration::from_secs(300);
const MIN_MANUAL_INTERVAL: Duration = Duration::from_secs(3);
static JITTER_SEED: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);

pub enum Cmd {
    Check,
    Reconnect,
    RefreshAccount,
    UpdateConfig(Config),
    ClearHistory,
    WifiReconnect,
    RefreshDevices,
    /// 复刻自助服务设备页写操作：改名 / 强制下线 / 关闭无感认证
    DeviceAction(selfservice::DeviceAction),
    /// 导入浏览器已登录会话 Cookie
    ImportSelfCookie(String),
    /// 连接医生：暂停自动守护指定秒数（0 表示恢复）
    PauseAuto(u64),
    /// 连接医生一键修复：按诊断层级执行（Wi-Fi 重连/立即探测与认证）
    DoctorFix,
    /// 操作系统网络接口变化事件（Windows NotifyIpInterfaceChange）
    NetworkChanged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeMode {
    Immediate,
    Idle,
    Offline,
    Backoff,
    Cooldown,
    Paused,
    Disabled,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub status: NetStatus,
    pub label: String,
    pub detail: String,
    pub last_check: String,
    pub last_auth: String,
    pub account: Option<AccountInfo>,
    pub account_at: String,
    pub checks: u64,
    pub heals: u64,
    pub failures: u32,
    pub keepalives: u64,
    pub paused: bool,
    pub logs: Vec<String>,
    // 实时调度计时器：截止时刻由 worker 维护，UI 逐秒计算剩余时间
    pub started_at: Instant,
    pub next_probe_at: Option<Instant>,
    pub probe_total_sec: u64,
    pub probe_mode: ProbeMode,
    pub next_keepalive_at: Option<Instant>,
    pub keepalive_total_sec: u64,
    pub last_probe_ms: u64,
    // 防封策略可观测状态
    pub linkdown_streak: u32,
    pub auth_window_count: u32,
    pub auth_cooldown_at: Option<Instant>,
    pub auth_cooldown_total_sec: u64,
    pub auth_blocked_reason: String,
    /// 持久化的断线记录（含原因分类与恢复耗时），最新在前
    pub history: Vec<DisconnectEvent>,
    /// 历史累计守护时长（不含本次进程运行时间）
    pub uptime_sec: u64,
    // v1.2 Wi-Fi 链路自愈可观测状态
    pub wifi_connected_ssid: Option<String>,
    pub wifi_radio_on: bool,
    pub wifi_profiles: Vec<String>,
    pub wifi_last_action: String,
    /// 桌面端有线以太网状态（移动端无此能力，仅 Wi-Fi）
    pub ethernet_connected: bool,
    pub ethernet_name: Option<String>,
    /// 自助服务系统在线设备清单（含无感认证设备）
    pub devices: selfservice::DeviceCache,
    /// Epic B：统一连接诊断（层级 / 下一步建议 / 是否需用户处理）
    pub diagnosis: Diagnosis,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            status: NetStatus::LinkDown,
            label: "启动中".into(),
            detail: "等待首次探测".into(),
            last_check: String::new(),
            last_auth: String::new(),
            account: None,
            account_at: String::new(),
            checks: 0,
            heals: 0,
            failures: 0,
            keepalives: 0,
            paused: false,
            logs: VecDeque::new().into(),
            started_at: Instant::now(),
            next_probe_at: None,
            probe_total_sec: 0,
            probe_mode: ProbeMode::Immediate,
            next_keepalive_at: None,
            keepalive_total_sec: 0,
            last_probe_ms: 0,
            linkdown_streak: 0,
            auth_window_count: 0,
            auth_cooldown_at: None,
            auth_cooldown_total_sec: 0,
            auth_blocked_reason: String::new(),
            history: Vec::new(),
            uptime_sec: 0,
            wifi_connected_ssid: None,
            wifi_radio_on: true,
            wifi_profiles: Vec::new(),
            wifi_last_action: String::new(),
            ethernet_connected: false,
            ethernet_name: None,
            devices: selfservice::DeviceCache::default(),
            diagnosis: connection::classify(&Evidence::default()),
        }
    }
}

pub struct Worker {
    pub cmd: Sender<Cmd>,
    pub snap: Arc<RwLock<Snapshot>>,
    pub cfg: Arc<RwLock<Config>>,
}

fn epoch_to_instant(epoch: u64) -> Option<Instant> {
    let age = now_epoch().saturating_sub(epoch);
    Instant::now().checked_sub(Duration::from_secs(age))
}

impl Worker {
    pub fn start(cfg: Config, waker: Arc<Mutex<Option<Waker>>>) -> Self {
        let (cmd, rx) = mpsc::channel();
        let st = PersistedState::load();
        let mut snap = Snapshot::default();
        snap.checks = st.checks;
        snap.heals = st.heals;
        snap.failures = st.failures;
        snap.keepalives = st.keepalives;
        snap.last_check = st.last_check.clone();
        snap.last_auth = st.last_auth.clone();
        snap.account = st.account.clone();
        snap.account_at = st.account_at.clone();
        snap.logs = st.logs.iter().take(cfg.log_limit).cloned().collect();
        snap.linkdown_streak = st.linkdown_streak;
        snap.uptime_sec = st.uptime_sec;
        snap.auth_window_count = st.auth_times.len() as u32;
        snap.auth_cooldown_at = st
            .last_auth_epoch
            .and_then(epoch_to_instant)
            .map(|t| t + Duration::from_secs(cfg.auth_cooldown_sec));
        snap.auth_cooldown_total_sec = cfg.auth_cooldown_sec;
        if let Some(cache) = campus_core::store::read_json_with_backup::<selfservice::DeviceCache>(
            &crate::config::data_dir().join("devices.json"),
        ) {
            snap.devices = cache;
        }
        let snap = Arc::new(RwLock::new(snap));
        let shared_cfg = Arc::new(RwLock::new(cfg.clone()));
        let auth_times = st
            .auth_times
            .iter()
            .filter(|&&e| now_epoch().saturating_sub(e) <= AUTH_WINDOW.as_secs())
            .filter_map(|&e| epoch_to_instant(e))
            .collect();
        let mut guard = Guard {
            cfg,
            snap: snap.clone(),
            shared_cfg: shared_cfg.clone(),
            waker,
            last_keepalive: st.last_keepalive_epoch.and_then(epoch_to_instant),
            keepalive_retry_at: None,
            keepalive_failures: 0,
            auth_times,
            last_auth_attempt: st.last_auth_epoch.and_then(epoch_to_instant),
            cooldown_until: None,
            probe_hold_until: None,
            last_manual_cmd: None,
            history: History::load(),
            open_disconnect_id: None,
            was_online: false,
            pending_evidence: String::new(),
            last_notice_log: String::new(),
            manual_heal: false,
            wifi_reconnect_at: None,
            last_device_refresh: None,
            daily: st.daily,
            last_probe_epoch: st.saved_epoch,
            last_auth_failure: AuthFailure::None,
            paused_until: None,
            lease: LeaseBook::load_or_init(&crate::config::data_dir()),
        };
        let watch_tx = cmd.clone();
        crate::netwatch::start(move || {
            let _ = watch_tx.send(Cmd::NetworkChanged);
        });
        std::thread::Builder::new()
            .name("campus-guard".into())
            .stack_size(256 * 1024)
            .spawn(move || guard.run(rx))
            .expect("worker thread");
        Self { cmd, snap, cfg: shared_cfg }
    }

    pub fn send(&self, c: Cmd) {
        let _ = self.cmd.send(c);
    }

    pub fn snapshot(&self) -> Snapshot {
        self.snap.read().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn current_config(&self) -> Config {
        self.cfg.read().map(|c| c.clone()).unwrap_or_default()
    }
}

/// 抖动只延后调度（0% ~ +10%），绝不提前，避免固定节拍被风控识别
fn jitter_delay(delay: Duration, enabled: bool) -> Duration {
    if !enabled || delay.is_zero() {
        return delay;
    }
    let seed = JITTER_SEED.load(Ordering::Relaxed)
        ^ SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .subsec_nanos() as u64;
    let mut x = if seed == 0 { 1 } else { seed };
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    JITTER_SEED.store(x, Ordering::Relaxed);
    let max_extra = (delay.as_millis() as u64) / 10;
    delay + Duration::from_millis(x % (max_extra.max(1) + 1))
}

struct Guard {
    cfg: Config,
    snap: Arc<RwLock<Snapshot>>,
    shared_cfg: Arc<RwLock<Config>>,
    waker: Arc<Mutex<Option<Waker>>>,
    last_keepalive: Option<Instant>,
    keepalive_retry_at: Option<Instant>,
    keepalive_failures: u32,
    auth_times: VecDeque<Instant>,
    last_auth_attempt: Option<Instant>,
    cooldown_until: Option<Instant>,
    probe_hold_until: Option<Instant>,
    last_manual_cmd: Option<Instant>,
    history: History,
    open_disconnect_id: Option<u64>,
    was_online: bool,
    pending_evidence: String,
    last_notice_log: String,
    manual_heal: bool,
    wifi_reconnect_at: Option<Instant>,
    last_device_refresh: Option<Instant>,
    /// 近 90 天采样（桌面端日报 / 周报数据源）
    daily: BTreeMap<String, DailyMetric>,
    /// 上次探测的 UTC 秒，用于休眠唤醒即时补探
    last_probe_epoch: u64,
    /// 最近一次认证失败的归类，供连接医生解释原因
    last_auth_failure: AuthFailure,
    /// 用户主动暂停自动守护的截止 UTC 秒
    paused_until: Option<u64>,
    /// 同账号多设备租约账本（Guard ID + 让出期）
    lease: LeaseBook,
}

impl Guard {
    fn auth_failure_from_text(text: &str) -> AuthFailure {
        if text.contains("其他设备") || text.contains("被挤") || (text.contains("下线") && text.contains("被")) {
            AuthFailure::KickedByPeer
        } else if text.contains("频繁") || text.contains("上限") || text.contains("冷却") || text.contains("锁定") {
            AuthFailure::RateLimited
        } else if text.contains("密码") || text.contains("账号") || text.contains("认证失败") || text.contains("用户名") {
            AuthFailure::CredentialsRejected
        } else {
            AuthFailure::None
        }
    }

    /// 根据当前桌面端证据刷新统一诊断，写入 `Snapshot.diagnosis`。
    fn refresh_diagnosis(&mut self, status: &NetStatus, detail: &str) {
        let now = now_epoch();
        let (eth, wifi_ssid, cooldown_at) = self
            .snap
            .read()
            .map(|s| (s.ethernet_connected, s.wifi_connected_ssid.clone(), s.auth_cooldown_at))
            .unwrap_or((false, None, None));
        let suspended = self.lease.is_yielding(&self.cfg.username, now);
        let link_kind = if eth {
            LinkKind::Ethernet
        } else if wifi_ssid.is_some() {
            LinkKind::Wifi
        } else {
            LinkKind::Unknown
        };
        let link_up = eth || wifi_ssid.is_some() || *status != NetStatus::LinkDown;
        let has_ip = *status != NetStatus::LinkDown || eth || !crate::net::local_ip().trim().is_empty();
        let online_probe = match status {
            NetStatus::Online => OnlineProbe::ConfirmedOnline,
            NetStatus::Portal => OnlineProbe::ConfirmedOffline,
            NetStatus::LinkDown => OnlineProbe::Unknown,
        };
        let portal_reachable = match status {
            NetStatus::Online | NetStatus::Portal => Some(true),
            NetStatus::LinkDown if link_up => Some(false),
            _ => None,
        };
        let connectivity_ok = match status {
            NetStatus::Online => Some(true),
            NetStatus::Portal | NetStatus::LinkDown => Some(false),
            _ => None,
        };
        let cooldown_until = cooldown_at.and_then(|t| {
            let remain = t.checked_duration_since(Instant::now())?.as_secs();
            (remain > 0).then_some(now + remain)
        });
        let auth_failure = if *status == NetStatus::Portal {
            let failure = Self::auth_failure_from_text(detail);
            if failure != AuthFailure::None {
                self.last_auth_failure = failure;
            }
            self.last_auth_failure
        } else {
            if *status == NetStatus::Online {
                self.last_auth_failure = AuthFailure::None;
            }
            AuthFailure::None
        };
        let ev = Evidence {
            link_up,
            link_kind,
            has_ip,
            portal_reachable,
            portal_http_status: None,
            online_probe,
            connectivity_ok,
            auth_failure,
            cooldown_until,
            now,
            suspended_by_peer: suspended,
        };
        let diag = connection::classify(&ev);
        if let Ok(mut s) = self.snap.write() {
            s.diagnosis = diag;
        }
    }

    fn today(&mut self) -> &mut DailyMetric {
        self.daily.entry(state::today_key()).or_default()
    }
}

impl Guard {
    fn wake(&self) {
        if let Ok(guard) = self.waker.lock() {
            if let Some(w) = guard.as_ref() {
                w.wake();
            }
        }
    }

    fn remember_qs(&mut self, qs: &str) {
        if self.cfg.remember_portal_query(qs) {
            let _ = self.cfg.save();
            if let Ok(mut c) = self.shared_cfg.write() {
                *c = self.cfg.clone();
            }
        }
    }

    fn log(&self, line: String) {
        if let Ok(mut s) = self.snap.write() {
            s.logs.push(format!("[{}] {}", now_hms(), line));
            while s.logs.len() > self.cfg.log_limit {
                s.logs.remove(0);
            }
        }
        self.persist();
    }

    /// 运行态单文件落盘：计数、日志、账号元信息、防封窗口与保活节拍
    fn persist(&self) {
        let now = now_epoch();
        let Ok(s) = self.snap.read() else { return };
        let to_epoch = |t: Instant| -> u64 {
            let age = t.elapsed().as_secs();
            now.saturating_sub(age)
        };
        let st = PersistedState {
            version: 1,
            saved_epoch: now,
            checks: s.checks,
            heals: s.heals,
            failures: s.failures,
            keepalives: s.keepalives,
            last_check: s.last_check.clone(),
            last_auth: s.last_auth.clone(),
            account: s.account.clone(),
            account_at: s.account_at.clone(),
            logs: s.logs.iter().cloned().collect(),
            linkdown_streak: s.linkdown_streak,
            auth_times: self.auth_times.iter().map(|&t| to_epoch(t)).collect(),
            last_auth_epoch: self.last_auth_attempt.map(to_epoch),
            last_keepalive_epoch: self.last_keepalive.map(to_epoch),
            uptime_sec: s.uptime_sec.saturating_add(s.started_at.elapsed().as_secs()),
            last_status: s.status.key().into(),
            last_detail: s.detail.clone(),
            paused_until: None,
            daily: {
                let mut daily = self.daily.clone();
                while daily.len() > 90 {
                    if let Some(oldest) = daily.keys().next().cloned() {
                        daily.remove(&oldest);
                    } else {
                        break;
                    }
                }
                daily
            },
        };
        st.save();
    }

    fn sync_history(&self) {
        if let Ok(mut s) = self.snap.write() {
            s.history = self.history.events.clone();
        }
        self.wake();
    }

    /// 从自助服务系统同步同账号在线设备清单（仅手动刷新时请求，且必须处于校园网）
    fn maybe_refresh_devices(&mut self, manual: bool) {
        if !manual {
            return;
        }
        let _ = self.refresh_wifi_status();
        if let Some(reason) = wifi::campus_block_reason(&self.cfg) {
            let msg = format!("{reason}，已阻止访问学校自助服务");
            self.log(msg.clone());
            if let Ok(mut s) = self.snap.write() {
                s.devices.error = msg;
            }
            self.wake();
            return;
        }
        if self
            .snap
            .read()
            .map(|s| s.status != NetStatus::Online)
            .unwrap_or(true)
        {
            if manual {
                self.log("当前不在在线状态，暂无法同步自助服务设备列表".into());
                self.wake();
            }
            return;
        }
        self.last_device_refresh = Some(Instant::now());
        let fetched = selfservice::fetch_devices_auto(&self.cfg, manual);
        selfservice::sync_session_meta(&mut self.cfg);
        match fetched {
            Ok(devs) => {
                let cache = selfservice::DeviceCache {
                    devices: devs.clone(),
                    fetched_at: now_hms(),
                    source: "校园网自助服务系统".into(),
                    error: String::new(),
                    session: selfservice::session_status(),
                };
                let _ = campus_core::store::atomic_write_json(
                    &crate::config::data_dir().join("devices.json"),
                    &cache,
                );
                if let Ok(mut s) = self.snap.write() {
                    s.devices = cache;
                }
                if manual {
                    self.log(format!("已从自助服务同步 {} 台在线设备", devs.len()));
                }
                self.wake();
            }
            Err(err) => {
                let friendly = diagnostics::public_message(&err.message, self.cfg.debug_mode);
                if let Ok(mut s) = self.snap.write() {
                    if !err.suppressed && !friendly.is_empty() {
                        s.devices.error = friendly.clone();
                    }
                }
                if !err.suppressed && !friendly.is_empty() {
                    self.log(friendly);
                }
                self.wake();
            }
        }
    }

    /// 记录门户下发的同账号活动：分清「本机挤掉别人」与「本机被挤掉」
    fn note_notice(&mut self, text: &str) {
        let trimmed = text.trim();
        if trimmed.is_empty() || trimmed == self.last_notice_log {
            return;
        }
        match net::classify_notice(trimmed) {
            EvictionSignal::SelfEvicted(ev) => {
                self.pending_evidence = ev.clone();
                self.last_notice_log = trimmed.to_string();
                self.log(format!("同账号活动 · 本机被挤掉预警：{ev}"));
                if let Some(id) = self.open_disconnect_id {
                    if self.history.enrich(
                        id,
                        Cause::Evicted,
                        "同账号其他设备登录导致本机会话被抢占".into(),
                        ev,
                    ) {
                        self.sync_history();
                    }
                }
            }
            EvictionSignal::OtherDeviceEvicted(ev) => {
                self.last_notice_log = trimmed.to_string();
                self.log(format!("同账号活动 · 本机认证挤下线其他设备：{ev}"));
            }
            EvictionSignal::None => {}
        }
    }

    /// 断线事件状态机：仅在确认过在线之后记录，恢复后自动回填离线时长与自愈方式
    fn track_disconnect(&mut self, status: &NetStatus, qs: &str, detail: &str, prev_label: &str, allow_portal_evidence: bool) {
        if *status == NetStatus::Online {
            self.was_online = true;
            // 进程重启后若存在上一轮未闭合的记录，首次确认在线时核销，避免永久「进行中」
            let stale: Vec<u64> = self
                .history
                .events
                .iter()
                .filter(|e| e.id != self.open_disconnect_id.unwrap_or(0) && e.is_open())
                .map(|e| e.id)
                .collect();
            for id in stale {
                let info = self
                    .history
                    .close(id, "重启后确认在线")
                    .map(|ev| (ev.cause.label(), ev.offline_sec.unwrap_or(0)));
                if let Some((label, dur)) = info {
                    self.log(format!(
                        "断线记录 #{} 已核销 · {} · 离线 {} · 重启后确认在线",
                        id,
                        label,
                        crate::fmt_duration(dur)
                    ));
                }
                self.sync_history();
            }
            if let Some(id) = self.open_disconnect_id.take() {
                let heal = if self.manual_heal {
                    "手动重连"
                } else if prev_label == "防封冷却" {
                    "冷却结束后自动自愈"
                } else {
                    "自动自愈"
                };
                self.manual_heal = false;
                let recovered = self
                    .history
                    .close(id, heal)
                    .map(|ev| (ev.cause.label(), ev.offline_sec.unwrap_or(0)));
                if let Some((label, dur)) = recovered {
                    self.today().record_disconnect(dur);
                    let offline = crate::fmt_duration(dur);
                    self.log(format!(
                        "断线记录 #{} 已恢复 · {} · 离线 {} · {}",
                        id,
                        label,
                        offline,
                        heal
                    ));
                    if self.cfg.notify && !self.cfg.quiet_active() {
                        notify::notify_recovered(heal, &offline);
                    }
                }
                self.sync_history();
            }
            return;
        }
        if !self.was_online {
            return;
        }
        if self.open_disconnect_id.is_some() {
            return;
        }
        let mut evidence = std::mem::take(&mut self.pending_evidence);
        if evidence.is_empty() && *status == NetStatus::Portal && allow_portal_evidence {
            let (signal, raw) = net::disconnect_evidence(&self.cfg, qs);
            match signal {
                EvictionSignal::SelfEvicted(ev) => evidence = ev,
                EvictionSignal::OtherDeviceEvicted(_) => self.note_notice(&raw),
                EvictionSignal::None => {}
            }
        }
        let (cause, desc) = if net::classify_notice(&evidence) == EvictionSignal::None {
            match status {
                NetStatus::LinkDown => (Cause::LinkDown, format!("本地链路/DNS 不可达：{detail}")),
                _ => (
                    Cause::SessionExpired,
                    format!("门户拦截，未发现同账号抢占证据（{detail}）"),
                ),
            }
        } else {
            (
                Cause::Evicted,
                "同账号其他设备登录，本机会话被抢占下线".into(),
            )
        };
        let id = self.history.open(cause, desc.clone(), evidence.clone()).id;
        self.open_disconnect_id = Some(id);
        self.log(format!(
            "断线记录 #{id} · {} · {}{}",
            cause.label(),
            desc,
            if evidence.is_empty() {
                String::new()
            } else {
                format!(" · 门户证据：{evidence}")
            }
        ));
        if self.cfg.notify && !self.cfg.quiet_active() {
            notify::notify_disconnect(cause.label(), &desc);
        }
        self.sync_history();
    }

    fn keepalive_deadline(&self) -> Option<Instant> {
        if !self.cfg.enabled || !self.cfg.keepalive {
            return None;
        }
        if let Some(retry) = self.keepalive_retry_at {
            return Some(retry);
        }
        self.last_keepalive
            .map(|t| t + Duration::from_secs(self.cfg.keepalive_interval_sec))
    }

    /// 认证防封闸门：最小认证间隔 + 5 分钟频次窗口 + 超限长冷却
    fn auth_gate(&mut self) -> Result<(), String> {
        let now = Instant::now();
        while self
            .auth_times
            .front()
            .map(|t| now.duration_since(*t) >= AUTH_WINDOW)
            .unwrap_or(false)
        {
            self.auth_times.pop_front();
        }
        let min_gap = Duration::from_secs(self.cfg.auth_cooldown_sec);
        let remain = |until: Instant| until.saturating_duration_since(now).as_secs().saturating_add(1);

        let reason = if let Some(until) = self.cooldown_until {
            if now < until {
                Some(format!(
                    "触发 {} 秒内 {} 次认证上限，防封冷却剩余 {}s",
                    AUTH_WINDOW.as_secs(),
                    self.cfg.auth_window_max,
                    remain(until)
                ))
            } else {
                self.cooldown_until = None;
                None
            }
        } else {
            None
        };
        let reason = reason.or_else(|| {
            self.last_auth_attempt
                .map(|t| t + min_gap)
                .filter(|&until| now < until)
                .map(|until| {
                    format!(
                        "最小认证间隔 {}s 防封限制，剩余 {}s",
                        self.cfg.auth_cooldown_sec,
                        remain(until)
                    )
                })
        });
        let reason = reason.or_else(|| {
            if self.auth_times.len() as u32 >= self.cfg.auth_window_max {
                let until = now + AUTH_WINDOW;
                self.cooldown_until = Some(until);
                self.probe_hold_until = Some(until);
                Some(format!(
                    "{} 秒内认证已达 {} 次上限，进入 {}s 防封冷却",
                    AUTH_WINDOW.as_secs(),
                    self.cfg.auth_window_max,
                    AUTH_WINDOW.as_secs()
                ))
            } else {
                None
            }
        });

        if let Some(reason) = reason {
            let until = self.cooldown_until.or_else(|| self.last_auth_attempt.map(|t| t + min_gap));
            if let Some(until) = until {
                if self.probe_hold_until.map(|h| h < until).unwrap_or(true) {
                    self.probe_hold_until = Some(until);
                }
            }
            if let Ok(mut s) = self.snap.write() {
                s.auth_cooldown_at = until;
                s.auth_cooldown_total_sec = until.map(|t| t.saturating_duration_since(now).as_secs()).unwrap_or(0);
                s.auth_blocked_reason = reason.clone();
            }
            self.wake();
            Err(reason)
        } else {
            Ok(())
        }
    }

    fn auth_record(&mut self) {
        let now = Instant::now();
        self.auth_times.push_back(now);
        self.last_auth_attempt = Some(now);
        self.cooldown_until = None;
        let cooldown = Duration::from_secs(self.cfg.auth_cooldown_sec);
        if let Ok(mut s) = self.snap.write() {
            s.auth_window_count = self.auth_times.len() as u32;
            s.auth_cooldown_at = Some(now + cooldown);
            s.auth_cooldown_total_sec = cooldown.as_secs();
            s.auth_blocked_reason.clear();
        }
    }

    fn compute_delay(&self) -> (Duration, ProbeMode) {
        let s = self.snap.read().unwrap_or_else(|e| e.into_inner());
        if !self.cfg.enabled {
            return (Duration::from_secs(60), ProbeMode::Disabled);
        }
        if self.cfg.quiet_active() {
            return (Duration::from_secs(60), ProbeMode::Paused);
        }
        if s.paused {
            return (Duration::from_secs(60), ProbeMode::Paused);
        }
        if self.paused_until.map(|t| t > now_epoch()).unwrap_or(false) {
            return (Duration::from_secs(60), ProbeMode::Paused);
        }
        match s.status {
            NetStatus::Online => (Duration::from_secs(self.cfg.idle_interval_sec), ProbeMode::Idle),
            NetStatus::LinkDown => {
                // 链路长时间不通时逐级降频，减少无效请求
                let step = (s.linkdown_streak / 6).min(3);
                let sec = self
                    .cfg
                    .offline_interval_sec
                    .saturating_mul(1 + step as u64)
                    .min(self.cfg.max_backoff_sec);
                (Duration::from_secs(sec), ProbeMode::Offline)
            }
            NetStatus::Portal => {
                let exp = s.failures.saturating_sub(1).min(6);
                let sec = self
                    .cfg
                    .offline_interval_sec
                    .saturating_mul(1u64 << exp)
                    .min(self.cfg.max_backoff_sec);
                (Duration::from_secs(sec), ProbeMode::Backoff)
            }
        }
    }

    fn schedule_next(&mut self, override_delay: Option<Duration>) -> Duration {
        let (mut delay, mut mode) = self.compute_delay();
        if let Some(d) = override_delay {
            delay = d;
            mode = ProbeMode::Immediate;
        }
        let now = Instant::now();
        if let Some(hold) = self.probe_hold_until {
            if hold > now {
                delay = delay.max(hold.saturating_duration_since(now));
                mode = ProbeMode::Cooldown;
            } else {
                self.probe_hold_until = None;
            }
        }
        delay = jitter_delay(delay, self.cfg.jitter);
        let active = !matches!(mode, ProbeMode::Paused | ProbeMode::Disabled);
        if let Ok(mut s) = self.snap.write() {
            s.next_probe_at = active.then_some(now + delay);
            s.probe_total_sec = if active { delay.as_secs().max(1) } else { 0 };
            s.probe_mode = mode;
            s.next_keepalive_at = if active { self.keepalive_deadline() } else { None };
            s.keepalive_total_sec = self.cfg.keepalive_interval_sec;
        }
        self.wake();
        delay
    }

    fn do_keepalive(&mut self) {
        if !self.cfg.keepalive {
            return;
        }
        if wifi::campus_block_reason(&self.cfg).is_some() {
            return;
        }
        match net::keepalive(&self.cfg) {
            Ok((msg, acc)) => {
                self.last_keepalive = Some(Instant::now());
                self.keepalive_retry_at = None;
                self.keepalive_failures = 0;
                for ev in &acc.events {
                    self.note_notice(ev);
                }
                if let Ok(mut s) = self.snap.write() {
                    s.keepalives += 1;
                    s.account = Some(acc);
                    s.account_at = now_hms();
                    s.next_keepalive_at = self.keepalive_deadline();
                    s.keepalive_total_sec = self.cfg.keepalive_interval_sec;
                }
                self.today().record_keepalive();
                self.log(format!("会话保活完成 · {msg}"));
                self.wake();
            }
            Err(err) => {
                self.keepalive_failures = self.keepalive_failures.saturating_add(1);
                let exp = (self.keepalive_failures - 1).min(4);
                let sec = 60u64
                    .saturating_mul(1u64 << exp)
                    .min(600)
                    .min(self.cfg.keepalive_interval_sec.max(60));
                self.keepalive_retry_at = Some(Instant::now() + Duration::from_secs(sec));
                if let Ok(mut s) = self.snap.write() {
                    s.next_keepalive_at = self.keepalive_retry_at;
                }
                self.log(format!("保活失败：{err}，退避 {sec}s 后重试"));
                self.wake();
            }
        }
    }

    /// 同步无线状态与系统已保存配置，供总览与 Wi-Fi 下拉实时展示
    fn refresh_wifi_status(&self) -> wifi::WifiStatus {
        let st = wifi::status();
        let eth = wifi::ethernet_status();
        if let Ok(mut s) = self.snap.write() {
            s.wifi_connected_ssid = st.connected_ssid.clone();
            s.wifi_radio_on = st.radio_on;
            s.wifi_profiles = st.profiles.clone();
            s.ethernet_connected = eth.connected;
            s.ethernet_name = eth.name.clone();
        }
        st
    }

    /// Wi-Fi 链路自愈：仅在链路断开时按独立冷却策略尝试重连已保存的校园网络。
    /// 桌面端若已接入有线以太网，则自动自愈不再强行切换 Wi-Fi；用户仍可手动点击“立即重连 Wi-Fi”。
    fn maybe_wifi_reconnect(&mut self, manual: bool) {
        let st = self.refresh_wifi_status();
        let eth_connected = self.snap.read().map(|s| s.ethernet_connected).unwrap_or(false);
        if !manual {
            if eth_connected {
                return;
            }
            if !self.cfg.wifi_reconnect {
                return;
            }
            if let Some(until) = self.wifi_reconnect_at {
                if Instant::now() < until {
                    return;
                }
            }
            if st.connected_ssid.is_some() || !st.radio_on {
                return;
            }
        }
        let Some(ssid) = wifi::auto_select_ssid(&st, &self.cfg.wifi_ssid) else {
            let msg = if !st.available || !st.radio_on {
                format!("无法重连 Wi-Fi：{}", st.summary())
            } else {
                "未识别到可自动重连的校园 Wi-Fi（可在设置中指定 SSID）".to_string()
            };
            if manual {
                self.log(msg.clone());
                if let Ok(mut s) = self.snap.write() {
                    s.wifi_last_action = msg;
                }
            }
            return;
        };
        self.wifi_reconnect_at = Some(Instant::now() + Duration::from_secs(self.cfg.wifi_reconnect_cooldown_sec));
        self.log(format!("Wi-Fi 链路自愈：尝试重连「{ssid}」"));
        match wifi::connect(&ssid) {
            Ok(msg) => {
                self.log(format!("Wi-Fi 链路自愈成功：{msg}"));
                if let Ok(mut s) = self.snap.write() {
                    s.wifi_connected_ssid = Some(ssid.clone());
                    s.wifi_last_action = format!("{msg} · {}", now_hms());
                }
                if self.cfg.notify && !self.cfg.quiet_active() {
                    notify::notify_wifi("Wi-Fi 已重连", &msg);
                }
                self.wake();
            }
            Err(err) => {
                self.log(format!("Wi-Fi 链路自愈失败：{err}"));
                if let Ok(mut s) = self.snap.write() {
                    s.wifi_last_action = format!("重连「{ssid}」失败：{err} · {}", now_hms());
                }
                if self.cfg.notify && manual {
                    notify::notify_wifi("Wi-Fi 重连失败", &err);
                }
                self.wake();
            }
        }
    }

    fn cycle(&mut self, manual: bool) {
        if !self.cfg.enabled && !manual {
            if let Ok(mut s) = self.snap.write() {
                if s.label != "自愈已关闭" {
                    s.label = "自愈已关闭".into();
                    s.paused = true;
                    self.wake();
                }
            }
            return;
        }
        if !manual && self.cfg.quiet_active() {
            if let Ok(mut s) = self.snap.write() {
                if s.label != "勿扰时段" {
                    s.label = "勿扰时段".into();
                    s.paused = true;
                    self.wake();
                }
            }
            return;
        }
        if !manual && self.paused_until.map(|t| t > now_epoch()).unwrap_or(false) {
            if let Ok(mut s) = self.snap.write() {
                if s.label != "已手动暂停" {
                    s.label = "已手动暂停".into();
                    s.paused = true;
                    self.wake();
                }
            }
            return;
        }
        if let Some(until) = self.paused_until {
            if until <= now_epoch() {
                self.paused_until = None;
            }
        }
        if !manual {
            self.manual_heal = false;
        }
        // 每次探测同步无线信息：在线时下拉框也能列出系统已保存的 Wi-Fi 配置
        self.refresh_wifi_status();
        // 本地校园网门控（纯本机信息，不产生网络请求）；非校园网/断网时禁止访问学校门户
        let campus_block = wifi::campus_block_reason(&self.cfg);
        let t0 = Instant::now();
        let (status, qs, detail) = net::probe(&self.cfg);
        self.last_probe_epoch = now_epoch();
        self.today().record_check(status == NetStatus::Online);
        let probe_ms = t0.elapsed().as_millis().min(99999) as u64;
        let prev = self
            .snap
            .read()
            .map(|s| (s.label.clone(), s.failures))
            .unwrap_or_default();
        {
            if let Ok(mut s) = self.snap.write() {
                s.status = status.clone();
                s.detail = detail.clone();
                s.last_check = now_hms();
                s.last_probe_ms = probe_ms;
                s.checks += 1;
                if status == NetStatus::Online {
                    s.label = "在线".into();
                    s.failures = 0;
                    s.paused = false;
                    s.linkdown_streak = 0;
                } else {
                    if status == NetStatus::LinkDown {
                        s.linkdown_streak = s.linkdown_streak.saturating_add(1);
                    } else {
                        s.linkdown_streak = 0;
                    }
                    s.label = match status {
                        NetStatus::Portal => "门户拦截".into(),
                        _ => "链路中断".into(),
                    };
                }
            }
        }
        if campus_block.is_none() {
            self.remember_qs(&qs);
        }
        let mut changed = prev.0 != self.snap.read().map(|s| s.label.clone()).unwrap_or_default();
        self.track_disconnect(&status, &qs, &detail, &prev.0, campus_block.is_none());

        match status {
            NetStatus::Online => {
                let due = self
                    .keepalive_retry_at
                    .map(|t| Instant::now() >= t)
                    .unwrap_or(true)
                    && self
                        .last_keepalive
                        .map(|t| t.elapsed() >= Duration::from_secs(self.cfg.keepalive_interval_sec))
                        .unwrap_or(true);
                if self.cfg.keepalive && due {
                    self.do_keepalive();
                }
            }
            NetStatus::Portal => {
                if let Some(reason) = campus_block.as_deref() {
                    if let Ok(mut s) = self.snap.write() {
                        s.label = "非校园网环境".into();
                        s.detail = format!("{reason} · 已阻止访问学校门户");
                    }
                    if prev.0 != "非校园网环境" || manual {
                        self.log(format!("{reason}，已阻止访问校园门户"));
                    }
                    changed = true;
                } else {
                let paused = !manual && prev.1 >= self.cfg.max_failures;
                if paused {
                    if let Ok(mut s) = self.snap.write() {
                        s.paused = true;
                        s.label = "已暂停重试".into();
                    }
                    self.log(format!(
                        "连续失败 {} 次，已暂停自动重试（可手动重连）",
                        prev.1
                    ));
                    changed = true;
                } else if !manual
                    && !self.cfg.username.trim().is_empty()
                    && self.lease.is_yielding(&self.cfg.username, now_epoch())
                {
                    let remain = self
                        .lease
                        .yield_remaining(&self.cfg.username, now_epoch())
                        .unwrap_or(0);
                    if let Ok(mut s) = self.snap.write() {
                        s.label = "让出给其他设备".into();
                        s.detail = format!("同一账号的其他设备已上线，本机让出自动重连（约 {} 分钟后恢复）", (remain / 60).max(1));
                    }
                    changed = true;
                } else if let Err(reason) = self.auth_gate() {
                    self.note_notice(&reason);
                    if let Ok(mut s) = self.snap.write() {
                        s.label = "防封冷却".into();
                        s.detail = reason.clone();
                    }
                    self.log(format!("防封策略拦截认证：{reason}"));
                    changed = true;
                } else {
                    self.auth_record();
                    {
                        if let Ok(mut s) = self.snap.write() {
                            s.label = "自愈中".into();
                            s.paused = false;
                        }
                    }
                    changed = true;
                    match net::login(&self.cfg, &qs) {
                        Ok(msg) => {
                            let (s2, qs2, d2) = net::probe(&self.cfg);
                            self.remember_qs(&qs2);
                            if let Ok(mut s) = self.snap.write() {
                                s.last_auth = now_hms();
                                s.heals += 1;
                                s.failures = 0;
                                s.paused = false;
                                s.status = s2.clone();
                                s.label = if s2 == NetStatus::Online {
                                    "在线".into()
                                } else {
                                    "复核中".into()
                                };
                                s.detail = format!("自愈成功 · {d2}");
                            }
                            self.today().record_heal();
                            self.last_auth_failure = AuthFailure::None;
                            let now = now_epoch();
                            self.lease.record_online(&self.cfg.username, now);
                            if manual {
                                self.lease.claim(&self.cfg.username, now);
                            }
                            let _ = self.lease.save(&crate::config::data_dir());
                            self.log(format!("自动重连成功：{msg}"));
                            self.track_disconnect(&s2, "", &d2, &prev.0, true);
                            self.last_keepalive = None;
                            self.do_keepalive();
                        }
                        Err(err) => {
                            let text = net::auth_failure_text(&err);
                            let failure = Self::auth_failure_from_text(&format!("{text} {err}"));
                            self.last_auth_failure = failure;
                            if failure == AuthFailure::KickedByPeer {
                                let now = now_epoch();
                                let until = self.lease.note_kicked(&self.cfg.username, now);
                                let _ = self.lease.save(&crate::config::data_dir());
                                self.log(format!(
                                    "检测到同账号其他设备上线，本机主动让出自动重连至 {}",
                                    crate::history::fmt_epoch(until)
                                ));
                            }
                            self.note_notice(&text);
                            let failures = prev.1 + 1;
                            if let Ok(mut s) = self.snap.write() {
                                s.last_auth = now_hms();
                                s.failures = failures;
                                s.detail = text.clone();
                                s.paused = !manual && failures >= self.cfg.max_failures;
                                if s.paused {
                                    s.label = "已暂停重试".into();
                                }
                            }
                            self.today().record_failure();
                            self.log(format!("{text}（第 {failures} 次）"));
                        }
                    }
                }
                }
            }
            NetStatus::LinkDown => {
                let streak = self.snap.read().map(|s| s.linkdown_streak).unwrap_or(0);
                if streak <= 1 || streak % 6 == 0 {
                    self.log("链路不可达，等待网络恢复（已自动降频探测）".into());
                    self.maybe_wifi_reconnect(false);
                }
            }
        }
        let (final_status, final_detail) = self
            .snap
            .read()
            .map(|s| (s.status.clone(), s.detail.clone()))
            .unwrap_or((NetStatus::LinkDown, String::new()));
        self.refresh_diagnosis(&final_status, &final_detail);
        if changed {
            self.wake();
        }
        self.persist();
    }

    fn manual_throttled(&mut self) -> bool {
        let now = Instant::now();
        if let Some(last) = self.last_manual_cmd {
            if now.duration_since(last) < MIN_MANUAL_INTERVAL {
                return true;
            }
        }
        self.last_manual_cmd = Some(now);
        false
    }

    fn run(&mut self, rx: Receiver<Cmd>) {
        let mut next_delay = self.schedule_next(Some(Duration::from_secs(1)));
        loop {
            match rx.recv_timeout(next_delay) {
                Ok(Cmd::UpdateConfig(new_cfg)) => {
                    self.cfg = new_cfg;
                    *self.shared_cfg.write().unwrap_or_else(|e| e.into_inner()) = self.cfg.clone();
                    if let Ok(mut s) = self.snap.write() {
                        s.paused = !self.cfg.enabled;
                        s.auth_cooldown_total_sec = self.cfg.auth_cooldown_sec;
                    }
                    self.log("配置已保存并生效".into());
                    next_delay = self.schedule_next(Some(Duration::from_secs(1)));
                    continue;
                }
                Ok(Cmd::Reconnect) => {
                    // 手动重连视为显式收回租约，清除让出状态
                    self.lease.claim(&self.cfg.username, now_epoch());
                    let _ = self.lease.save(&crate::config::data_dir());
                    if self.manual_throttled() {
                        continue;
                    }
                    self.manual_heal = true;
                    self.log("手动触发立即重连".into());
                    let _ = self.refresh_wifi_status();
                    let campus_block = wifi::campus_block_reason(&self.cfg);
                    let t0 = Instant::now();
                    let (status, qs, _) = net::probe(&self.cfg);
                    if campus_block.is_none() {
                        self.remember_qs(&qs);
                    }
                    if let Ok(mut s) = self.snap.write() {
                        s.last_probe_ms = t0.elapsed().as_millis().min(99999) as u64;
                    }
                    if let Some(reason) = campus_block {
                        let msg = format!("{reason}，已阻止访问校园门户");
                        self.log(format!("手动重连被本地校园网门控拦截：{msg}"));
                        if let Ok(mut s) = self.snap.write() {
                            s.label = "非校园网环境".into();
                            s.detail = msg;
                        }
                        self.wake();
                        next_delay = self.schedule_next(None);
                        continue;
                    }
                    if status == NetStatus::Online {
                        match self.auth_gate() {
                            Err(reason) => {
                                self.manual_heal = false;
                                self.note_notice(&reason);
                                self.log(format!("防封策略拦截手动重连：{reason}"));
                            }
                            Ok(()) => {
                                self.auth_record();
                                match net::login(&self.cfg, &qs) {
                                    Ok(msg) => {
                                        if let Ok(mut s) = self.snap.write() {
                                            s.last_auth = now_hms();
                                            s.heals += 1;
                                            s.failures = 0;
                                            s.paused = false;
                                        }
                                        self.today().record_heal();
                                        self.lease.claim(&self.cfg.username, now_epoch());
                                        let _ = self.lease.save(&crate::config::data_dir());
                                        self.log(format!("手动重连成功：{msg}"));
                                        self.track_disconnect(
                                            &NetStatus::Online,
                                            "",
                                            "手动重连成功",
                                            "手动重连",
                                            true,
                                        );
                                        self.last_keepalive = None;
                                        self.do_keepalive();
                                    }
                                    Err(err) => {
                                        self.today().record_failure();
                                        self.log(format!("手动重连失败：{err}"));
                                    }
                                }
                            }
                        }
                        self.wake();
                    } else {
                        self.cycle(true);
                    }
                    next_delay = self.schedule_next(None);
                    continue;
                }
                Ok(Cmd::Check) => {
                    if self.manual_throttled() {
                        continue;
                    }
                    self.cycle(false);
                    next_delay = self.schedule_next(None);
                    continue;
                }
                Ok(Cmd::RefreshAccount) => {
                    let _ = self.refresh_wifi_status();
                    if let Some(reason) = wifi::campus_block_reason(&self.cfg) {
                        let msg = format!("{reason}，已阻止访问校园门户");
                        self.log(msg.clone());
                        if let Ok(mut s) = self.snap.write() {
                            s.label = "非校园网环境".into();
                            s.detail = msg;
                        }
                        self.wake();
                        next_delay = self.schedule_next(None);
                        continue;
                    }
                    // 先做只读出口探测：会话已掉线时不要盲目打 getOnlineUserInfo
                    let (status, qs, detail) = net::probe(&self.cfg);
                    self.remember_qs(&qs);
                    if status != NetStatus::Online {
                        self.log(format!(
                            "当前不在在线状态（{detail}），无法获取账号信息；等待自动自愈或手动重连"
                        ));
                        if status == NetStatus::Portal {
                            self.cycle(false);
                        }
                    } else {
                        match net::get_online_info(&self.cfg) {
                            Ok((_, acc)) => {
                                for ev in &acc.events {
                                    self.note_notice(ev);
                                }
                                if let Ok(mut s) = self.snap.write() {
                                    s.account = Some(acc);
                                    s.account_at = now_hms();
                                }
                                self.log("账号与设备信息已刷新".into());
                            }
                            Err(err) => {
                                let cached = self.snap.read().map(|s| s.account.is_some()).unwrap_or(false);
                                self.log(format!(
                                    "刷新账号信息暂不可用：{err}{}",
                                    if cached { "（保留上次同步的信息）" } else { "" }
                                ));
                            }
                        }
                    }
                    self.wake();
                    next_delay = self.schedule_next(None);
                    self.persist();
                    continue;
                }
                Ok(Cmd::ClearHistory) => {
                    self.history.clear();
                    self.open_disconnect_id = None;
                    self.last_notice_log.clear();
                    self.log("断线记录已清空".into());
                    self.sync_history();
                    continue;
                }
                Ok(Cmd::WifiReconnect) => {
                    if self.manual_throttled() {
                        continue;
                    }
                    self.log("手动触发 Wi-Fi 链路重连".into());
                    self.maybe_wifi_reconnect(true);
                    next_delay = self.schedule_next(None);
                    continue;
                }
                Ok(Cmd::RefreshDevices) => {
                    self.maybe_refresh_devices(true);
                    continue;
                }
                Ok(Cmd::DeviceAction(action)) => {
                    let label = match &action {
                        selfservice::DeviceAction::Rename { .. } => "设备改名",
                        selfservice::DeviceAction::Kick(_) => "强制下线",
                        selfservice::DeviceAction::CancelNoSense(_) => "关闭无感认证",
                    };
                    let _ = self.refresh_wifi_status();
                    if let Some(reason) = wifi::campus_block_reason(&self.cfg) {
                        let msg = format!("{reason}，已阻止访问学校自助服务");
                        self.log(msg.clone());
                        if let Ok(mut s) = self.snap.write() {
                            s.devices.error = msg;
                        }
                        self.wake();
                        continue;
                    }
                    match selfservice::device_action(&self.cfg, &action) {
                        Ok(_) => {
                            self.log(format!("自助服务{label}成功，正在刷新设备列表"));
                            self.last_device_refresh = None;
                            self.maybe_refresh_devices(true);
                        }
                        Err(err) => {
                            self.log(format!("自助服务{label}失败：{err}"));
                            if let Ok(mut s) = self.snap.write() {
                                s.devices.error = err;
                            }
                            self.wake();
                        }
                    }
                    continue;
                }
                Ok(Cmd::PauseAuto(secs)) => {
                    if secs == 0 {
                        self.paused_until = None;
                        if let Ok(mut s) = self.snap.write() {
                            s.paused = false;
                            s.label = "在线".into();
                        }
                        self.log("已恢复自动守护".into());
                    } else {
                        self.paused_until = Some(now_epoch() + secs);
                        if let Ok(mut s) = self.snap.write() {
                            s.paused = true;
                            s.label = "已手动暂停".into();
                        }
                        let text = if secs >= 6 * 3600 {
                            "已暂停自动守护至明天".to_string()
                        } else {
                            "已暂停自动守护 1 小时".to_string()
                        };
                        self.log(text);
                    }
                    self.wake();
                    next_delay = self.schedule_next(None);
                    continue;
                }
                Ok(Cmd::DoctorFix) => {
                    let state = self.snap.read().map(|s| s.diagnosis.state).unwrap_or(ConnectionState::Online);
                    match state {
                        ConnectionState::LinkDown | ConnectionState::IpUnavailable => {
                            self.maybe_wifi_reconnect(true);
                        }
                        ConnectionState::AuthCoolingDown | ConnectionState::SuspendedByPeer => {
                            self.log("当前处于冷却/让出状态，稍后自动重试".into());
                        }
                        _ => {
                            self.cycle(true);
                        }
                    }
                    next_delay = self.schedule_next(None);
                    continue;
                }
                Ok(Cmd::NetworkChanged) => {
                    self.log("系统网络接口发生变化，立即复检".into());
                    if self.cfg.enabled && !self.cfg.quiet_active() && self.paused_until.is_none() {
                        self.cycle(false);
                    }
                    next_delay = self.schedule_next(None);
                    continue;
                }
                Ok(Cmd::ImportSelfCookie(raw)) => {
                    let mut cfg = self.cfg.clone();
                    match selfservice::import_cookie(&mut cfg, &raw) {
                        Ok(count) => {
                            self.cfg = cfg;
                            selfservice::reset_auto_fetch();
                            self.last_device_refresh = None;
                            self.log(format!("已导入浏览器自助服务会话，当前 {} 台在线设备", count));
                            self.maybe_refresh_devices(true);
                        }
                        Err(err) => {
                            self.log(format!("导入浏览器会话失败：{err}"));
                            if let Ok(mut s) = self.snap.write() {
                                s.devices.error = err;
                            }
                            self.wake();
                        }
                    }
                    continue;
                }
                Err(RecvTimeoutError::Timeout) => {
                    // 休眠唤醒后系统时钟跳变，立即补探一次而不等下一轮节拍
                    if now_epoch().saturating_sub(self.last_probe_epoch) >= 120
                        && self.cfg.enabled
                        && !self.cfg.quiet_active()
                    {
                        self.log("休眠唤醒即时补探".into());
                    }
                    self.cycle(false);
                    next_delay = self.schedule_next(None);
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    }
}
