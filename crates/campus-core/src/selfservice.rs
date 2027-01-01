//! 校园网自助服务系统（锐捷 SAM+ Self-Service）设备列表同步。
//!
//! ePortal 的 getOnlineUserInfo 只返回本机会话，不包含「同账号其他在线设备」；
//! 真实设备清单位于自助服务系统的 onlinedevice_list_hk.jsf（服务端渲染 HTML）。
//! 本模块实现自助服务会话登录、设备 HTML 解析与严格失败节流，避免触发账号锁定。

use crate::config::Config;
use crate::net::{self, enc_component};
use encoding_rs::GBK;
use num_bigint::BigUint;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const FAIL_COOLDOWN: Duration = Duration::from_secs(900);
const AUTO_FAIL_COOLDOWN: Duration = Duration::from_secs(60);
const SESSION_TTL: Duration = Duration::from_secs(1200);
/// 跨进程重启后，超过 30 分钟未验证的已保存 Cookie 视为「待验证」，不再冒充「已导入」
const SESSION_STALE_AFTER: u64 = 30 * 60;
const HTTP_TIMEOUT: Duration = Duration::from_secs(6);
const MAX_BODY: usize = 256 * 1024;

/// 同一失败原因在冷却期内不再重试登录，防止自助服务/CAS 连续失败锁定账号
static LAST_LOGIN_FAIL: Mutex<Option<(Instant, String)>> = Mutex::new(None);
/// 自动沿用门户密码尝试的轻量节流；不计入 15 分钟防锁定冷却，避免阻塞用户随后手动登录
static AUTO_PORTAL_FAIL_AT: Mutex<Option<Instant>> = Mutex::new(None);

/// 已认证的自助服务会话（Cookie + 用户名），供设备查询与写操作复用
#[derive(Clone, Debug)]
struct SamSession {
    cookie: String,
    user_id: String,
    source: &'static str,
    obtained: Instant,
    fingerprint: String,
}

static SESSION: Mutex<Option<SamSession>> = Mutex::new(None);
/// 最近一次会话校验成功记录（配置指纹, UTC 秒），用于跨进程持久化同步时间
static LAST_VERIFIED: Mutex<Option<(String, u64)>> = Mutex::new(None);

/// 自动设备查询的熔断与指数退避状态：未登录自助服务时避免每次定时刷新都请求并累计报错日志。
const AUTO_MAX_FAILURES: u32 = 5;
const AUTO_BACKOFF_BASE_SECS: u64 = 45;
const AUTO_BACKOFF_MAX_SECS: u64 = 900;

#[derive(Clone)]
struct AutoFetchState {
    fp: String,
    failures: u32,
    next_at: Option<Instant>,
    stopped: bool,
}

static AUTO_FETCH: Mutex<Option<AutoFetchState>> = Mutex::new(None);

/// 自动设备查询失败/被熔断时的结果；`suppressed` 表示本次不应向用户写新日志。
#[derive(Clone, Debug)]
pub struct AutoFetchError {
    pub message: String,
    pub suppressed: bool,
    pub stopped: bool,
    pub retry_in_sec: u64,
}

fn auto_fingerprint(cfg: &Config) -> String {
    format!(
        "{}|{}|{}|{}|{}",
        self_base(cfg),
        cfg.username.trim(),
        cfg.self_service_username.trim(),
        cfg.self_service_password.trim(),
        cfg.self_service_cookie.trim(),
    )
}

fn auto_backoff_secs(failures: u32) -> u64 {
    let exp = failures.saturating_sub(1).min(6);
    AUTO_BACKOFF_BASE_SECS
        .saturating_mul(1u64 << exp)
        .min(AUTO_BACKOFF_MAX_SECS)
}

fn auto_reset_for(fp: &str) {
    if let Ok(mut g) = AUTO_FETCH.lock() {
        if let Some(st) = g.as_ref() {
            if st.fp != fp {
                *g = None;
            }
        }
    }
}

/// 配置变更、手动登录或成功同步后清除熔断计数。
pub fn reset_auto_fetch() {
    if let Ok(mut g) = AUTO_FETCH.lock() {
        *g = None;
    }
}

/// 当前自动设备查询是否处于指数退避或熔断（供界面展示友好说明）。
pub fn auto_fetch_status(cfg: &Config) -> Option<(u64, u32, bool)> {
    let fp = auto_fingerprint(cfg);
    let g = AUTO_FETCH.lock().ok()?;
    let st = g.as_ref()?;
    if st.fp != fp {
        return None;
    }
    let retry = st
        .next_at
        .map(|t| t.saturating_duration_since(Instant::now()).as_secs().max(1))
        .unwrap_or(0);
    Some((retry, st.failures, st.stopped))
}

/// 带熔断与指数退避的设备查询：自动刷新连续失败 5 次后停止自动探测；
/// 手动刷新不受熔断限制（成功或配置变化后自动恢复）。网络探测与门户保活完全不受此状态影响。
pub fn fetch_devices_auto(cfg: &Config, manual: bool) -> Result<Vec<OnlineDevice>, AutoFetchError> {
    let fp = auto_fingerprint(cfg);
    if manual {
        reset_auto_fetch();
    } else {
        auto_reset_for(&fp);
    }
    if !manual {
        if let Ok(g) = AUTO_FETCH.lock() {
            if let Some(st) = g.as_ref() {
                if st.fp == fp {
                    if st.stopped {
                        return Err(AutoFetchError {
                            message: "自助服务暂未登录，已暂停自动查询；需要时可手动刷新".into(),
                            suppressed: true,
                            stopped: true,
                            retry_in_sec: 0,
                        });
                    }
                    if let Some(next) = st.next_at {
                        let now = Instant::now();
                        if now < next {
                            return Err(AutoFetchError {
                                message: String::new(),
                                suppressed: true,
                                stopped: false,
                                retry_in_sec: next.duration_since(now).as_secs().max(1),
                            });
                        }
                    }
                }
            }
        }
    }
    match fetch_devices(cfg) {
        Ok(list) => {
            reset_auto_fetch();
            Ok(list)
        }
        Err(e) => {
            let mut failures = 1u32;
            if let Ok(mut g) = AUTO_FETCH.lock() {
                if let Some(st) = g.as_mut() {
                    if st.fp == fp {
                        failures = st.failures.saturating_add(1);
                    }
                }
                let stopped = failures >= AUTO_MAX_FAILURES;
                let retry = if stopped { 0 } else { auto_backoff_secs(failures) };
                *g = Some(AutoFetchState {
                    fp: fp.clone(),
                    failures,
                    next_at: if stopped {
                        None
                    } else {
                        Some(Instant::now() + Duration::from_secs(retry))
                    },
                    stopped,
                });
                let suppressed = if manual {
                    failures > 1
                } else {
                    failures > 1 && !stopped
                };
                let message = if stopped {
                    format!("自助服务暂不可用（{e}）；已暂停自动查询，需要时可手动刷新")
                } else {
                    e.clone()
                };
                return Err(AutoFetchError {
                    message,
                    suppressed,
                    stopped,
                    retry_in_sec: retry,
                });
            }
            Err(AutoFetchError {
                message: e,
                suppressed: false,
                stopped: false,
                retry_in_sec: AUTO_BACKOFF_BASE_SECS,
            })
        }
    }
}
/// 最近一次 Cookie 校验失败原因（配置指纹, 原因），仅会话过期/未登录时写入
static LAST_COOKIE_ERROR: Mutex<Option<(String, String)>> = Mutex::new(None);
/// 从门户 `getOnlineUserInfo` 的 selfUrl 学到的自助服务内网 origin（如 `http://192.168.240.27:8080`）。
/// 默认域名 myself.hust.edu.cn 在公网 DNS 下解析到 210.42.109.4，其 8080 端口不可达；
/// 门户下发的 selfUrl 始终指向当前网络可达的入口，因此配置仍为默认域名时优先使用学到的 origin。
static LEARNED_ORIGIN: Mutex<Option<String>> = Mutex::new(None);

/// 从门户 selfUrl 提取 origin 并记住（仅接受带 `/selfservice/` 标准入口的地址）
pub fn note_portal_self_url(self_url: &str) -> bool {
    let url = self_url.trim();
    let Some((scheme, rest)) = url.split_once("://") else { return false };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if scheme.is_empty() || authority.is_empty() || !rest.contains("/selfservice/") {
        return false;
    }
    let origin = format!("{scheme}://{authority}");
    if let Ok(mut g) = LEARNED_ORIGIN.lock() {
        if g.as_deref() != Some(origin.as_str()) {
            *g = Some(origin);
            return true;
        }
    }
    false
}

fn learned_origin() -> Option<String> {
    LEARNED_ORIGIN.lock().ok().and_then(|g| g.clone())
}

/// 自助服务地址是否仍是默认域名 myself.hust.edu.cn
fn is_default_self_host(cfg: &Config) -> bool {
    let s = cfg.self_service_url.trim();
    if s.is_empty() {
        return true;
    }
    let authority = s.split_once("://").map(|(_, r)| r).unwrap_or(s).split('/').next().unwrap_or("");
    let host = authority.rsplit_once(':').map(|(h, _)| h).unwrap_or(authority);
    host.eq_ignore_ascii_case("myself.hust.edu.cn")
}

/// 配置仍指向默认域名且尚未学到内网入口时，主动向门户 query 一次 selfUrl。
/// 失败不报错：后续仍走配置域名（或依赖 iOS 绑定 DNS 的系统解析回退）。
fn ensure_origin_learned(cfg: &Config) {
    if !is_default_self_host(cfg) || learned_origin().is_some() {
        return;
    }
    if let Ok((_, acc)) = net::get_online_info_with_retry(cfg, 2) {
        note_portal_self_url(&acc.self_url);
    }
}

/// 需要在 UI 中展示的会话来源，便于判断是否需要配置凭据
pub fn session_status() -> String {
    SESSION
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.source.to_string()))
        .unwrap_or_default()
}

/// 面向三端界面的真实会话状态；「配置里有 Cookie」不等于「会话仍有效」
#[derive(Clone, Debug, Serialize)]
pub struct SessionState {
    pub status: &'static str,
    pub label: String,
    pub detail: String,
    pub source: String,
    pub last_sync: u64,
    pub expired: bool,
}

pub fn session_state(cfg: &Config) -> SessionState {
    let now = crate::history::now_epoch();
    let has_cookie = !cfg.self_service_cookie.trim().is_empty();
    if !has_cookie {
        return SessionState {
            status: "empty",
            label: "未导入".into(),
            detail: "导入浏览器 Cookie，或使用统一身份认证图形验证码登录".into(),
            source: String::new(),
            last_sync: 0,
            expired: false,
        };
    }
    if cfg.self_service_session_expired {
        return SessionState {
            status: "expired",
            label: "会话已过期".into(),
            detail: "自助服务会话已失效，请重新导入浏览器 Cookie 或用图形验证码登录".into(),
            source: String::new(),
            last_sync: cfg.self_service_session_at,
            expired: true,
        };
    }
    let fp = credential_fingerprint(cfg);
    let active = SESSION.lock().ok().and_then(|g| {
        g.as_ref()
            .filter(|s| s.fingerprint == fp && s.obtained.elapsed() < SESSION_TTL)
            .map(|s| s.source.to_string())
    });
    if let Some(source) = active {
        let last_sync = if cfg.self_service_session_at > 0 {
            cfg.self_service_session_at
        } else {
            now
        };
        return SessionState {
            status: "active",
            label: "已验证".into(),
            detail: format!("当前会话来源：{source}"),
            source,
            last_sync,
            expired: false,
        };
    }
    if cfg.self_service_session_at == 0
        || now.saturating_sub(cfg.self_service_session_at) > SESSION_STALE_AFTER
    {
        return SessionState {
            status: "stale",
            label: "待验证".into(),
            detail: "已保存的会话超过 30 分钟未校验，刷新设备时将自动验证有效性".into(),
            source: String::new(),
            last_sync: cfg.self_service_session_at,
            expired: false,
        };
    }
    SessionState {
        status: "saved",
        label: "已导入".into(),
        detail: "会话将在访问自助服务时校验有效性".into(),
        source: String::new(),
        last_sync: cfg.self_service_session_at,
        expired: false,
    }
}

/// 将会话校验结果同步回配置，供下次启动后 UI 与错误提示继续使用
pub fn sync_session_meta(cfg: &mut Config) -> bool {
    let fp = credential_fingerprint(cfg);
    if cfg.self_service_cookie.trim().is_empty() {
        let changed = cfg.self_service_session_at != 0 || cfg.self_service_session_expired;
        cfg.self_service_session_at = 0;
        cfg.self_service_session_expired = false;
        if changed {
            let _ = cfg.save();
        }
        return changed;
    }
    let mut changed = false;
    if let Ok(guard) = LAST_VERIFIED.lock() {
        if let Some((vfp, at)) = guard.as_ref() {
            if vfp == &fp && *at > cfg.self_service_session_at {
                cfg.self_service_session_at = *at;
                cfg.self_service_session_expired = false;
                changed = true;
            }
        }
    }
    if let Ok(guard) = LAST_COOKIE_ERROR.lock() {
        if let Some((efp, _)) = guard.as_ref() {
            if efp == &fp && !cfg.self_service_session_expired {
                cfg.self_service_session_expired = true;
                changed = true;
            }
        }
    }
    if changed {
        let _ = cfg.save();
    }
    changed
}

fn mark_verified(cfg: &Config) {
    if let Ok(mut g) = LAST_VERIFIED.lock() {
        *g = Some((credential_fingerprint(cfg), crate::history::now_epoch()));
    }
    if let Ok(mut g) = LAST_COOKIE_ERROR.lock() {
        *g = None;
    }
}

fn mark_cookie_error(cfg: &Config, reason: String) {
    if let Ok(mut g) = LAST_COOKIE_ERROR.lock() {
        *g = Some((credential_fingerprint(cfg), reason));
    }
}

fn clear_session() {
    if let Ok(mut g) = SESSION.lock() {
        *g = None;
    }
    if let Ok(mut g) = LAST_COOKIE_ERROR.lock() {
        *g = None;
    }
}

fn credential_fingerprint(cfg: &Config) -> String {
    format!(
        "{}|{}|{}",
        self_base(cfg),
        if cfg.self_service_username.trim().is_empty() { &cfg.username } else { cfg.self_service_username.trim() },
        cfg.self_service_cookie.trim()
    )
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceKind {
    /// 门户在线会话设备（有 IP，可强制下线）
    Session,
    /// 无感认证（MAB）绑定的设备（显示 MAC 与开启时间）
    NoSense,
}

impl DeviceKind {
    pub fn label(&self) -> &'static str {
        match self {
            DeviceKind::Session => "在线会话",
            DeviceKind::NoSense => "无感认证",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnlineDevice {
    pub name: String,
    pub identifier: String,
    pub mac: String,
    pub time: String,
    pub category: String,
    pub kind: DeviceKind,
    /// 网页 showchangename / label id 的主键，改名时用于定位行
    #[serde(default)]
    pub uuid: String,
    /// 网页 offline() 的 uuid，对应隐藏字段 userIp4<uuid>
    #[serde(default)]
    pub kick_uuid: String,
    /// 网页 cancelNoSense() 的无感认证 uuid
    #[serde(default)]
    pub nosense_uuid: String,
    /// renameOnlineBindInfoforAjax 所需隐藏字段
    #[serde(default)]
    pub devicenameuuid: String,
    #[serde(default)]
    pub devicetype: String,
    #[serde(default)]
    pub systemtype: String,
    /// 强制下线使用的用户 IP（userIp4<uuid>）
    #[serde(default)]
    pub user_ip: String,
    /// 改名时提交的 MAC（网页 showchangename 第二参数）
    #[serde(default)]
    pub rename_mac: String,
}

impl OnlineDevice {
    pub fn can_rename(&self) -> bool {
        !self.uuid.is_empty() && !self.rename_mac.is_empty()
    }

    pub fn can_kick(&self) -> bool {
        self.kind == DeviceKind::Session && !self.user_ip.is_empty()
    }

    pub fn can_cancel_no_sense(&self) -> bool {
        !self.nosense_uuid.is_empty()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DeviceCache {
    pub devices: Vec<OnlineDevice>,
    pub fetched_at: String,
    pub source: String,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub session: String,
}

/// 复刻自助服务设备页的全部写操作
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceAction {
    /// indexBean.renameOnlineBindInfoforAjax
    Rename { device: OnlineDevice, new_name: String },
    /// indexBean.kickUserBySelfForAjax
    Kick(OnlineDevice),
    /// indexBean.cancelUserMabInfoforAjax
    CancelNoSense(OnlineDevice),
}

/// 是否允许发起一次自助服务登录（冷却期内拒绝）
pub fn cooldown_remaining() -> Option<u64> {
    let guard = LAST_LOGIN_FAIL.lock().ok()?;
    let (at, _) = guard.as_ref()?;
    let left = FAIL_COOLDOWN.checked_sub(at.elapsed()).unwrap_or_default();
    if left.is_zero() { None } else { Some(left.as_secs()) }
}

fn record_failure(reason: &str) {
    if let Ok(mut guard) = LAST_LOGIN_FAIL.lock() {
        *guard = Some((Instant::now(), reason.to_string()));
    }
}

fn clear_failure() {
    if let Ok(mut guard) = LAST_LOGIN_FAIL.lock() {
        *guard = None;
    }
    if let Ok(mut guard) = AUTO_PORTAL_FAIL_AT.lock() {
        *guard = None;
    }
    if let Ok(mut guard) = SELF_URL_FAIL_AT.lock() {
        *guard = None;
    }
}

fn auto_portal_cooling() -> bool {
    AUTO_PORTAL_FAIL_AT
        .lock()
        .ok()
        .and_then(|g| *g)
        .map(|at| at.elapsed() < AUTO_FAIL_COOLDOWN)
        .unwrap_or(false)
}

/// 门户单点登录失败后的轻量节流，避免每次刷新设备都重复请求无效 selfUrl
static SELF_URL_FAIL_AT: Mutex<Option<Instant>> = Mutex::new(None);

fn self_url_cooling() -> bool {
    SELF_URL_FAIL_AT
        .lock()
        .ok()
        .and_then(|g| *g)
        .map(|at| at.elapsed() < AUTO_FAIL_COOLDOWN)
        .unwrap_or(false)
}

/// 门户/CAS 回调可能仍返回规范域名 `myself.hust.edu.cn:8080`；在 Windows 等公网 DNS
/// 把该域名解析到不可达的 210.42.109.4 时，统一改写为当前已验证可达的 origin（如内网 IP:8080）。
fn rewrite_self_service_origin(cfg: &Config, url: &str) -> String {
    let u = url.trim();
    let Some((_, rest)) = u.split_once("://") else { return u.to_string() };
    let split = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = (&rest[..split], &rest[split..]);
    let host = authority.rsplit_once(':').map(|(h, _)| h).unwrap_or(authority);
    if !host.eq_ignore_ascii_case("myself.hust.edu.cn") {
        return u.to_string();
    }
    let base = self_base(cfg);
    if let Some((base_scheme, base_rest)) = base.split_once("://") {
        let base_authority = base_rest.split(['/', '?', '#']).next().unwrap_or("");
        if !base_authority.is_empty() && !base_authority.eq_ignore_ascii_case(authority) {
            return format!("{base_scheme}://{base_authority}{tail}");
        }
    }
    u.to_string()
}

/// 使用门户 `getOnlineUserInfo` 下发的 selfUrl 免密换取自助服务会话
fn login_portal_sso(cfg: &Config) -> Result<String, String> {
    // 门户在会话刚建立时常先返回 result:"wait" 且不携带 selfUrl，需多次轻量重试
    let (_, acc) = net::get_online_info_with_retry(cfg, 4)?;
    if acc.self_url.is_empty() {
        return Err("门户未下发自助服务单点登录地址".into());
    }
    let self_url = rewrite_self_service_origin(cfg, &acc.self_url);
    let resp = req(&self_url, "GET", &[], &[])?;
    let body = decode_gbk(&resp.body);
    if body.contains("login_self_hk.jsf") && body.contains("self.location") {
        return Err("门户单点登录凭据已失效".into());
    }
    let ck = decode_cookie(&resp);
    if ck.is_empty() {
        return Err("门户单点登录未返回会话凭证".into());
    }
    Ok(ck)
}

fn decode_gbk(bytes: &[u8]) -> String {
    let (s, _, _) = GBK.decode(bytes);
    s.into_owned()
}

/// 统一身份认证（pass.hust.edu.cn）页面为 UTF-8，自助服务页面为 GBK；
/// 按 UTF-8 优先解码，避免把 CAS 的真实失败原因解成乱码后被吞掉
fn decode_cas_html(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => decode_gbk(bytes),
    }
}

fn base64_decode(input: &str) -> Option<Vec<u8>> {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let clean: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace() && *b != b'=').collect();
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    for chunk in clean.chunks(4) {
        let padded = [
            chunk[0],
            *chunk.get(1).unwrap_or(&b'A'),
            *chunk.get(2).unwrap_or(&b'A'),
            *chunk.get(3).unwrap_or(&b'A'),
        ];
        let mut n = 0u32;
        for &b in &padded {
            let v = TABLE.iter().position(|&c| c == b)? as u32;
            n = (n << 6) | v;
        }
        for shift in [16, 8, 0].into_iter().take(3 - (4 - chunk.len())) {
            out.push((n >> shift) as u8);
        }
    }
    Some(out)
}

fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | (b[2] as u32);
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

/// DER TLV：返回 (tag, value, next_offset)
fn der_tlv(d: &[u8], pos: usize) -> Option<(u8, &[u8], usize)> {
    let tag = *d.get(pos)?;
    let mut i = pos + 1;
    let mut len = *d.get(i)? as usize;
    i += 1;
    if len & 0x80 != 0 {
        let count = len & 0x7f;
        if count == 0 || count > 4 {
            return None;
        }
        len = 0;
        for _ in 0..count {
            len = (len << 8) | (*d.get(i)? as usize);
            i += 1;
        }
    }
    let end = i.checked_add(len)?;
    Some((tag, d.get(i..end)?, end))
}

/// 解析 SubjectPublicKeyInfo（base64 DER）中的 (n, e)
pub fn parse_spki(b64: &str) -> Result<(BigUint, BigUint), String> {
    let der = base64_decode(b64.trim()).ok_or("CAS 公钥 Base64 无效")?;
    let (_, outer, _) = der_tlv(&der, 0).ok_or("CAS 公钥 DER 无效")?;
    let (_, _, i) = der_tlv(outer, 0).ok_or("CAS 公钥算法段无效")?;
    let (_, bits, _) = der_tlv(outer, i).ok_or("CAS 公钥位串无效")?;
    let inner = bits.strip_prefix(&[0u8]).ok_or("CAS 公钥位串填充无效")?;
    let (_, seq, _) = der_tlv(inner, 0).ok_or("CAS RSA 公钥结构无效")?;
    let (_, nb, j) = der_tlv(seq, 0).ok_or("CAS RSA 模数无效")?;
    let (_, eb, _) = der_tlv(seq, j).ok_or("CAS RSA 指数无效")?;
    Ok((BigUint::from_bytes_be(nb), BigUint::from_bytes_be(eb)))
}

/// JSEncrypt 等价的 RSAES-PKCS1-v1_5 加密，输出 Base64
pub fn rsa_pkcs1_b64(msg: &str, n: &BigUint, e: &BigUint) -> Result<String, String> {
    let klen = ((n.bits() + 7) / 8) as usize;
    let m = msg.as_bytes();
    if klen < m.len() + 11 {
        return Err("RSA 密钥过短".into());
    }
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64 ^ d.as_secs())
        .unwrap_or(0x9e37_79b9);
    let mut x = seed | 1;
    let mut ps = Vec::with_capacity(klen - m.len() - 3);
    while ps.len() < klen - m.len() - 3 {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let b = (x >> 33) as u8;
        if b != 0 {
            ps.push(b);
        }
    }
    let mut em = Vec::with_capacity(klen);
    em.push(0);
    em.push(2);
    em.extend_from_slice(&ps);
    em.push(0);
    em.extend_from_slice(m);
    let c = BigUint::from_bytes_be(&em).modpow(e, n);
    let mut bytes = c.to_bytes_be();
    if bytes.len() < klen {
        let mut padded = vec![0u8; klen - bytes.len()];
        padded.append(&mut bytes);
        bytes = padded;
    }
    Ok(base64_encode(&bytes))
}

fn pairs_form(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", enc_component(k), enc_component(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// 当前学校适配器的自助服务规格；运行时配置 `self_service_url` 优先覆盖适配器默认根地址。
fn self_service_spec(cfg: &Config) -> crate::adapter::SelfServiceSpec {
    use crate::adapter::{SchoolAdapter, SelfServiceSpec};
    let id = cfg.school_id.trim();
    let all = crate::schools::load_all();
    let adapter = if id.is_empty() {
        SchoolAdapter::hust()
    } else {
        SchoolAdapter::builtin(id)
            .or_else(|| crate::schools::find(&all, id).map(SchoolAdapter::from_profile))
            .unwrap_or_else(SchoolAdapter::hust)
    };
    let mut spec = adapter.self_service.unwrap_or_else(SelfServiceSpec::default);
    if !cfg.self_service_url.trim().is_empty() {
        spec.base = cfg.self_service_url.trim().to_string();
    }
    // 无自助服务适配器的学校若仍出现旧配置，沿用历史 HUST 默认根地址兜底，避免空 URL 崩溃
    if spec.normalized_base().is_empty() {
        spec.base = "http://myself.hust.edu.cn:8080/selfservice/".into();
    }
    spec
}

fn self_base(cfg: &Config) -> String {
    let spec = self_service_spec(cfg);
    // 配置仍是默认域名时，优先门户 selfUrl 下发的可达内网 origin；
    // 公网 DNS 把 myself.hust.edu.cn 解析到 210.42.109.4，该地址 8080 端口不可达
    if is_default_self_host(cfg) {
        if let Some(origin) = learned_origin() {
            return format!("{origin}/selfservice/");
        }
    }
    spec.normalized_base()
}

fn sso_url(cfg: &Config) -> String {
    let spec = self_service_spec(cfg);
    format!("{}{}", self_base(cfg), spec.sso_path.trim_start_matches('/'))
}

fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let authority = rest.split('/').next().unwrap_or(rest);
    format!("http://{authority}")
}

fn join_url(base: &str, rel: &str) -> String {
    if rel.starts_with("http://") || rel.starts_with("https://") {
        return rel.to_string();
    }
    // 必须先剥离 query，否则 ?service=... 中的斜杠会破坏相对路径目录
    let clean = base.split_once('?').map(|(p, _)| p).unwrap_or(base);
    let (dir, _) = clean.rsplit_once('/').unwrap_or((clean, ""));
    if rel.starts_with('/') {
        format!("{}{}", host_of(clean), rel)
    } else {
        format!("{dir}/{rel}")
    }
}

fn decode_cookie(resp: &net::HttpResp) -> String {
    if resp.cookie.is_empty() {
        String::new()
    } else {
        resp.cookie.clone()
    }
}

/// 合并登录链路上的多个 Set-Cookie（同名以后者为准）
fn merge_cookie(old: &str, new: &str) -> String {
    let mut parts: Vec<(String, String)> = Vec::new();
    for src in [old, new] {
        for kv in src.split(';') {
            let kv = kv.trim();
            if let Some((k, v)) = kv.split_once('=') {
                let k = k.trim();
                if k.is_empty() {
                    continue;
                }
                if let Some(e) = parts.iter_mut().find(|(ek, _)| ek == k) {
                    e.1 = v.trim().to_string();
                } else {
                    parts.push((k.to_string(), v.trim().to_string()));
                }
            }
        }
    }
    parts.into_iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; ")
}

fn req(url: &str, method: &str, body: &[u8], extra: &[(&str, &str)]) -> Result<net::HttpResp, String> {
    net::http_req(url, method, body, extra, HTTP_TIMEOUT, MAX_BODY)
}

/// 失败诊断摘要：状态码、响应长度、跳转与正文预览，方便在移动端日志中定位失败环节
fn diag_resp(resp: &net::HttpResp) -> String {
    let flat: String = decode_cas_html(&resp.body)
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let preview: String = flat.chars().take(160).collect();
    let loc: String = resp.location.chars().take(140).collect();
    let mut out = format!("HTTP {} / {}B", resp.status, resp.body.len());
    if !loc.is_empty() {
        out.push_str(&format!(", Location={loc}"));
    }
    if !preview.is_empty() {
        out.push_str(&format!(", body=\"{preview}\""));
    }
    out
}

/// SAM 自助服务登录：login_self_hk.jsf → login_judge.jsf
fn login_sam(
    base: &str,
    spec: &crate::adapter::SelfServiceSpec,
    user: &str,
    pwd: &str,
) -> Result<String, String> {
    let login_url = format!("{base}{}", spec.login_form_path.trim_start_matches('/'));
    let page = req(&login_url, "GET", &[], &[])?;
    let html = decode_gbk(&page.body);
    let key = html
        .split("name=\"publicKey\"")
        .nth(1)
        .and_then(|s| s.split("value=\"").nth(1))
        .and_then(|s| s.split('"').next())
        .ok_or("自助服务未返回 RSA 公钥")?;
    let (exp, modulus) = key.split_once('&').ok_or("自助服务公钥格式异常")?;
    let reversed: String = pwd.chars().rev().collect();
    let enc = net::rsa_encrypt(&reversed, exp.trim(), modulus.trim())?;
    let body = pairs_form(&[
        ("from", "rsa"),
        ("name", user),
        ("password", &enc),
        ("verify", ""),
        ("verifyMsg", "null"),
        ("errorCount", "null"),
    ]);
    let cookie = decode_cookie(&page);
    let resp = req(
        &format!("{base}{}", spec.login_judge_path.trim_start_matches('/')),
        "POST",
        body.as_bytes(),
        &[
            ("Content-Type", "application/x-www-form-urlencoded"),
            ("Referer", &login_url),
            ("Cookie", &cookie),
        ],
    )?;
    let text = decode_gbk(&resp.body);
    if text.contains("verifyError=true") {
        return Err("自助服务账号密码校验未通过".into());
    }
    Ok(decode_cookie(&resp))
}

/// 华科统一身份认证（CAS）登录：sso.jsf → pass.hust.edu.cn/cas/login
fn login_cas(
    base: &str,
    spec: &crate::adapter::SelfServiceSpec,
    user: &str,
    pwd: &str,
) -> Result<String, String> {
    let sso = format!("{base}{}", spec.sso_path.trim_start_matches('/'));
    let first = req(&sso, "GET", &[], &[])?;
    let cas_url = if first.location.is_empty() {
        String::new()
    } else {
        join_url(&sso, &first.location)
    };
    if cas_url.is_empty() || !cas_url.contains("/cas/login") {
        return Err("该校未启用 CAS 统一身份认证".into());
    }
    let rsa_url = join_url(&cas_url, "rsa");
    let key_resp = req(&rsa_url, "POST", &[], &[("Referer", &cas_url)])?;
    let key_json: serde_json::Value =
        serde_json::from_slice(&key_resp.body).map_err(|_| "CAS 公钥响应解析失败".to_string())?;
    let pk = key_json
        .get("publicKey")
        .and_then(|v| v.as_str())
        .ok_or("CAS 未返回公钥")?;
    let (n, e) = parse_spki(pk)?;
    let ul = rsa_pkcs1_b64(user, &n, &e)?;
    let pl = rsa_pkcs1_b64(pwd, &n, &e)?;
    // 需要从登录表单提取动态 lt / execution
    let login_page = req(&cas_url, "GET", &[], &[])?;
    let html = String::from_utf8_lossy(&login_page.body);
    let lt = html
        .split("name=\"lt\"")
        .nth(1)
        .and_then(|s| s.split("value=\"").nth(1))
        .and_then(|s| s.split('"').next())
        .unwrap_or("");
    let execution = html
        .split("name=\"execution\"")
        .nth(1)
        .and_then(|s| s.split("value=\"").nth(1))
        .and_then(|s| s.split('"').next())
        .unwrap_or("e1s1");
    let action = html
        .split("<form id=\"loginForm\" action=\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .map(|s| s.replace("&amp;", "&"))
        .unwrap_or_else(|| "/cas/login".into());
    let post_url = join_url(&cas_url, &action);
    let body = pairs_form(&[
        ("ul", &ul),
        ("pl", &pl),
        ("rsa", "true"),
        ("lt", lt),
        ("execution", execution),
        ("_eventId", "submit"),
    ]);
    let cookie = merge_cookie(&decode_cookie(&key_resp), &decode_cookie(&login_page));
    let resp = req(
        &post_url,
        "POST",
        body.as_bytes(),
        &[
            ("Content-Type", "application/x-www-form-urlencoded"),
            ("Referer", &cas_url),
            ("Cookie", &cookie),
        ],
    )?;
    let ok = !resp.location.is_empty() && !resp.location.contains("/cas/login");
    if !ok {
        return Err("统一身份认证校验未通过（可能需要图形验证码，请使用应用内验证码登录或导入浏览器会话）".into());
    }
    Ok(merge_cookie(&cookie, &decode_cookie(&resp)))
}

/// 统一身份认证验证码登录的一次性挑战（表单令牌 + 验证码图片 + 会话 Cookie）
#[derive(Clone, Debug)]
pub struct CasChallenge {
    pub cas_url: String,
    pub action: String,
    pub lt: String,
    pub execution: String,
    pub cookie: String,
    /// 自助服务域（myself.hust.edu.cn:8080）下发的 JSESSIONID；与 CAS 域 Cookie 隔离，
    /// 避免把 CAS 的 JSESSIONID 带去 sso.jsf 回调覆盖自助服务会话
    pub sso_cookie: String,
    pub captcha: Vec<u8>,
    /// 自助服务入口临时不可达，已直连统一身份认证获取验证码
    pub degraded: bool,
}

fn cas_form_fields(html: &str) -> (String, String, String) {
    let lt = html
        .split("name=\"lt\"")
        .nth(1)
        .and_then(|s| s.split("value=\"").nth(1))
        .and_then(|s| s.split('"').next())
        .unwrap_or("")
        .to_string();
    let execution = html
        .split("name=\"execution\"")
        .nth(1)
        .and_then(|s| s.split("value=\"").nth(1))
        .and_then(|s| s.split('"').next())
        .unwrap_or("e1s1")
        .to_string();
    let action = html
        .split("<form id=\"loginForm\" action=\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .map(|s| s.replace("&amp;", "&"))
        .unwrap_or_else(|| "/cas/login".into());
    (lt, execution, action)
}

fn cas_error_text(html: &str) -> String {
    if html.contains("authorise_title") && html.contains("请求出错") {
        return "统一身份认证请求异常，请重新获取验证码后重试".into();
    }
    let mut counter = String::new();
    for marker in [
        "id=\"errormsg\"",
        "id=\"errormsghide\"",
        "class=\"error-msg-box\"",
        "id=\"errorMsg\"",
        "id=\"error\"",
    ] {
        if let Some(part) = html.split(marker).nth(1) {
            let inner = part.split_once('>').map(|(_, s)| s).unwrap_or(part);
            let inner = inner.split("</div>").next().unwrap_or(inner);
            let text = strip_tags(inner).trim().to_string();
            if !text.is_empty() && text.len() < 120 {
                // 隐藏字段里常只有「连续登录失败5次…剩余次数4」的计数，不是失败原因本身
                if text.contains("连续登录失败") || text.contains("剩余次数") {
                    counter = text;
                    continue;
                }
                return text;
            }
        }
    }
    if !counter.is_empty() {
        return format!("验证码或密码未通过统一身份认证（{counter}）");
    }
    "统一身份认证未通过（若验证码无误，请确认填写的是智慧华中大统一身份认证密码，而非校园网 ePortal 密码）".into()
}

/// 自助服务入口暂不可达时，按适配器模板直接构造统一身份认证登录地址
fn cas_login_url_for(cfg: &Config, sso: &str) -> String {
    self_service_spec(cfg).cas_login_url(sso)
}

/// 拉取统一身份认证登录表单与图形验证码（不提交凭据，无锁定风险）
pub fn cas_challenge(cfg: &Config) -> Result<CasChallenge, String> {
    ensure_origin_learned(cfg);
    let sso = sso_url(cfg);
    let mut degraded = false;
    let mut sso_cookie = String::new();
    let cas_url = match req(&sso, "GET", &[], &[]) {
        Ok(first) if !first.location.is_empty() => {
            sso_cookie = decode_cookie(&first);
            join_url(&sso, &first.location)
        }
        _ => {
            // 学校自助服务 8080 偶发超时时仍可展示验证码，避免误报验证码通道故障
            degraded = true;
            cas_login_url_for(cfg, &sso)
        }
    };
    if !cas_url.contains("/cas/login") {
        return Err("该校未启用 CAS 统一身份认证".into());
    }
    let login_page = req(&cas_url, "GET", &[], &[("Accept", "text/html")])
        .map_err(|e| format!("统一身份认证登录页请求失败（{cas_url}）：{e}"))?;
    let html = decode_cas_html(&login_page.body);
    let (lt, execution, action) = cas_form_fields(&html);
    if lt.is_empty() {
        return Err(format!(
            "统一身份认证未返回表单令牌（{}）",
            diag_resp(&login_page)
        ));
    }
    let cookie = decode_cookie(&login_page);
    let cas_origin = cas_url
        .split_once("/cas/login")
        .map(|(p, _)| p)
        .unwrap_or("http://pass.hust.edu.cn");
    let code_url = format!("{cas_origin}/cas/code");
    let cap = req(
        &code_url,
        "GET",
        &[],
        &[("Cookie", &cookie), ("Accept", "image/jpeg,image/png"), ("Referer", &cas_url)],
    )
    .map_err(|e| format!("验证码图片请求失败（{code_url}）：{e}"))?;
    if cap.body.len() < 100
        || (!cap.body.starts_with(b"\xff\xd8")
            && !cap.body.starts_with(b"\x89PNG")
            && !cap.body.starts_with(b"GIF8"))
    {
        return Err(format!(
            "验证码图片获取异常，请重试（{}）",
            diag_resp(&cap)
        ));
    }
    Ok(CasChallenge {
        cas_url,
        action,
        lt,
        execution,
        cookie: merge_cookie(&cookie, &decode_cookie(&cap)),
        sso_cookie,
        captcha: cap.body,
        degraded,
    })
}

/// 把 CAS 动画 GIF 验证码逐帧合成 3 倍放大的 RGBA 位图，供各端 UI 自行渲染。
/// 学校验证码是 4 帧动画 GIF：每帧只把部分字符加深、其余淡化或擦除，单帧只能看到 3 位。
/// 逐帧按像素取最深色合成后，全部 4 位字符才会完整呈现。
/// JPEG / PNG 返回 None，由调用方直接按原字节解码。
pub fn captcha_rgba(bytes: &[u8]) -> Result<Option<(u32, u32, Vec<u8>)>, String> {
    if bytes.starts_with(b"\xff\xd8") || bytes.starts_with(b"\x89PNG") {
        return Ok(None);
    }
    let (w, h, rgba) = merge_gif_frames(bytes)?;
    Ok(Some(upscale_nearest(w, h, &rgba, 3)))
}

/// 把动画 GIF 验证码逐帧合成为可直接展示的完整 4 位 PNG。
/// 移动端直接解码原始 GIF 时只会显示第一帧（仅 3 位数字），因此统一由核心输出合成后的 PNG；
/// JPEG / PNG 原样返回。
pub fn captcha_png(bytes: &[u8]) -> Result<Vec<u8>, String> {
    match captcha_rgba(bytes)? {
        Some((w, h, rgba)) => {
            let mut out = Vec::new();
            {
                let mut enc = png::Encoder::new(&mut out, w, h);
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                let mut writer = enc
                    .write_header()
                    .map_err(|e| format!("验证码 PNG 编码失败：{e}"))?;
                writer
                    .write_image_data(&rgba)
                    .map_err(|e| format!("验证码 PNG 写入失败：{e}"))?;
            }
            Ok(out)
        }
        None => Ok(bytes.to_vec()),
    }
}

/// 解码动画 GIF 的每一帧，并在每个像素上取最深（最暗）颜色合成
fn merge_gif_frames(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    use std::io::Cursor;
    let mut opts = gif::DecodeOptions::new();
    opts.set_color_output(gif::ColorOutput::RGBA);
    let mut decoder = opts
        .read_info(Cursor::new(bytes))
        .map_err(|_| "验证码 GIF 解析失败".to_string())?;
    let w = decoder.width() as u32;
    let h = decoder.height() as u32;
    if w == 0 || h == 0 || w > 1000 || h > 1000 {
        return Err("验证码图片尺寸异常".into());
    }
    let mut merged = vec![255u8; (w as usize) * (h as usize) * 4];
    let mut frames = 0usize;
    while let Some(frame) = decoder
        .read_next_frame()
        .map_err(|_| "验证码 GIF 帧解码失败".to_string())?
    {
        frames += 1;
        let fw = frame.width as usize;
        let fh = frame.height as usize;
        let ox = frame.left as usize;
        let oy = frame.top as usize;
        let buf = &frame.buffer;
        for y in 0..fh {
            let dy = oy + y;
            if dy >= h as usize {
                continue;
            }
            for x in 0..fw {
                let dx = ox + x;
                if dx >= w as usize {
                    continue;
                }
                let si = (y * fw + x) * 4;
                if buf.len() < si + 4 {
                    continue;
                }
                let a = buf[si + 3];
                if a == 0 {
                    continue;
                }
                let di = (dy * w as usize + dx) * 4;
                for c in 0..3 {
                    let v = if a == 255 {
                        buf[si + c]
                    } else {
                        ((buf[si + c] as u32 * a as u32 + 255 * (255 - a) as u32) / 255) as u8
                    };
                    if v < merged[di + c] {
                        merged[di + c] = v;
                    }
                }
                merged[di + 3] = 255;
            }
        }
    }
    if frames == 0 {
        return Err("验证码 GIF 无有效帧".into());
    }
    Ok((w, h, merged))
}

fn upscale_nearest(w: u32, h: u32, rgba: &[u8], scale: u32) -> (u32, u32, Vec<u8>) {
    let (nw, nh) = (w * scale, h * scale);
    let mut out = vec![0u8; (nw as usize) * (nh as usize) * 4];
    for y in 0..h as usize {
        for x in 0..w as usize {
            let si = (y * w as usize + x) * 4;
            let px = &rgba[si..si + 4];
            for dy in 0..scale as usize {
                let row = ((y * scale as usize + dy) * nw as usize + x * scale as usize) * 4;
                for dx in 0..scale as usize {
                    out[row + dx * 4..row + dx * 4 + 4].copy_from_slice(px);
                }
            }
        }
    }
    (nw, nh, out)
}

/// 解析验证码登录使用的密码：本次输入 > 已配置的统一身份认证密码 > 上次登录成功后保存在本机的统一身份认证密码
/// > 校园网门户密码。验证码登录由用户手动发起，因此可安全沿用已保存的密码。
fn cas_login_password<'a>(cfg: &'a Config, pwd_override: Option<&'a str>) -> Result<&'a str, String> {
    if let Some(p) = pwd_override.map(str::trim).filter(|s| !s.is_empty()) {
        return Ok(p);
    }
    let self_pwd = cfg.self_service_password.trim();
    if !self_pwd.is_empty() {
        return Ok(self_pwd);
    }
    let saved_pwd = cfg.self_service_saved_password.trim();
    if !saved_pwd.is_empty() {
        return Ok(saved_pwd);
    }
    let portal_pwd = cfg.password.trim();
    if !portal_pwd.is_empty() {
        return Ok(portal_pwd);
    }
    Err("请先填写校园网/统一身份认证密码，或在验证码卡片中直接输入统一身份认证密码".into())
}

/// 用户本人填写验证码后完成 CAS 登录，并持久化自助服务会话（免后续重复验证）
pub fn login_cas_with_code(cfg: &mut Config, ch: &CasChallenge, code: &str) -> Result<usize, String> {
    login_cas_with_code_and_pwd(cfg, ch, code, None)
}

/// 同 `login_cas_with_code`，可传入本次输入的统一身份认证密码；
/// 登录成功后该密码会保存到本机（`self_service_saved_password`），下次验证码登录无需重新输入
pub fn login_cas_with_code_and_pwd(
    cfg: &mut Config,
    ch: &CasChallenge,
    code: &str,
    pwd_override: Option<&str>,
) -> Result<usize, String> {
    let code = code.trim();
    if code.is_empty() || code.len() > 12 || !code.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("请输入正确的图形验证码".into());
    }
    let user = if cfg.self_service_username.trim().is_empty() {
        cfg.username.as_str()
    } else {
        cfg.self_service_username.trim()
    };
    let pwd = cas_login_password(cfg, pwd_override)?;
    let used_pwd = pwd.to_string();
    let rsa_url = join_url(&ch.cas_url, "rsa");
    let key_resp = req(&rsa_url, "POST", &[], &[("Referer", &ch.cas_url), ("Cookie", &ch.cookie)])
        .map_err(|e| format!("CAS 公钥请求失败（{rsa_url}）：{e}"))?;
    let cookie = merge_cookie(&ch.cookie, &decode_cookie(&key_resp));
    let key_json: serde_json::Value = serde_json::from_slice(&key_resp.body)
        .map_err(|_| format!("CAS 公钥响应解析失败（{}）", diag_resp(&key_resp)))?;
    let pk = key_json
        .get("publicKey")
        .and_then(|v| v.as_str())
        .ok_or("CAS 未返回公钥")?;
    let (n, e) = parse_spki(pk)?;
    let ul = rsa_pkcs1_b64(user, &n, &e)?;
    let pl = rsa_pkcs1_b64(pwd, &n, &e)?;
    let body = pairs_form(&[
        ("ul", &ul),
        ("pl", &pl),
        ("rsa", "true"),
        ("code", code),
        ("lt", &ch.lt),
        ("execution", &ch.execution),
        ("_eventId", "submit"),
    ]);
    let post_url = join_url(&ch.cas_url, &ch.action);
    let resp = req(
        &post_url,
        "POST",
        body.as_bytes(),
        &[
            ("Content-Type", "application/x-www-form-urlencoded"),
            ("Referer", &ch.cas_url),
            ("Cookie", &cookie),
        ],
    )
    .map_err(|e| format!("统一身份认证提交失败（{post_url}）：{e}"))?;
    if resp.location.is_empty() || resp.location.contains("/cas/login") {
        let mut err = cas_error_text(&decode_cas_html(&resp.body));
        err.push_str(&format!("｜诊断：{}", diag_resp(&resp)));
        if pwd_override.is_none() && cfg.self_service_password.trim().is_empty() {
            err.push_str("；本次使用的是校园网门户密码，若统一身份认证密码不同，请在验证码卡片中直接输入后重试（连续失败 5 次会锁定 1 分钟）");
        }
        return Err(err);
    }
    // CAS 回调 sso.jsf 后才由自助服务系统下发最终 JSESSIONID。
    // 这里只带自助服务域的 Cookie：CAS 的 JSESSIONID / BIGipServerpool 属于 pass.hust.edu.cn，
    // 混发到 myself.hust.edu.cn:8080 会污染会话，导致「自助服务会话未登录或已过期」。
    let sso_callback = join_url(&ch.cas_url, &rewrite_self_service_origin(cfg, &resp.location));
    let mut ck = ch.sso_cookie.clone();
    if let Ok(r) = req(&sso_callback, "GET", &[], &[("Cookie", &ck)]) {
        ck = merge_cookie(&ck, &decode_cookie(&r));
        if !r.location.is_empty() {
            let target = join_url(
                &sso_callback,
                &rewrite_self_service_origin(cfg, &r.location),
            );
            if let Ok(r2) = req(&target, "GET", &[], &[("Cookie", &ck)]) {
                ck = merge_cookie(&ck, &decode_cookie(&r2));
            }
        }
    }
    let session = match make_session(cfg, ck, "统一身份认证验证码登录") {
        Ok(s) => s,
        Err(e) => {
            // 已在线时 CAS 已放行但自助服务回调偶发未同步，用门户 selfUrl 免密换会话兜底
            match login_portal_sso(cfg)
                .and_then(|sso_ck| make_session(cfg, sso_ck, "门户单点登录兜底"))
            {
                Ok(s) => s,
                Err(fallback) => return Err(format!("{e}｜门户单点登录兜底也失败：{fallback}")),
            }
        }
    };
    let html = device_page(cfg, &session).map_err(PageError::into_message)?;
    let count = parse_devices_for(cfg, &html).len();
    cfg.self_service_cookie = session.cookie.clone();
    cfg.self_service_session_at = crate::history::now_epoch();
    cfg.self_service_session_expired = false;
    // 记住本次验证码登录使用的统一身份认证密码，下次无需重新输入；
    // 写入独立字段而不是 self_service_password：后者会参与 ensure_session 的后台自动试探，可能触发锁定
    if !used_pwd.trim().is_empty() {
        cfg.self_service_saved_password = used_pwd.trim().to_string();
    }
    cfg.self_service_password.clear(); // 会话已可用，不再用显式配置密码自动试探，避免锁定
    cfg.save().map_err(|e| format!("保存会话失败：{e}"))?;
    if let Ok(mut g) = SESSION.lock() {
        *g = Some(session);
    }
    clear_failure();
    Ok(count)
}

/// 提取 `id="<full_id>" ... value="..."` 中的隐藏字段值
fn hidden_by_id(row: &str, full_id: &str) -> String {
    let marker = format!("id=\"{full_id}\"");
    for (pos, _) in row.match_indices(&marker) {
        let tail = match row.get(pos + marker.len()..) {
            Some(t) => t,
            None => continue,
        };
        if let Some(v) = tail.split_once("value=\"").and_then(|(_, s)| s.split('"').next()) {
            if !v.trim().is_empty() {
                return v.trim().to_string();
            }
        }
    }
    String::new()
}

/// 提取 `func('arg1','arg2')` 中的参数
fn call_args(row: &str, func: &str) -> Vec<String> {
    let marker = format!("{func}(");
    let mut out = Vec::new();
    for (pos, _) in row.match_indices(&marker) {
        let tail = match row.get(pos + marker.len()..) {
            Some(t) => t,
            None => continue,
        };
        let mut args = Vec::new();
        let mut cur = String::new();
        let mut in_quote = false;
        for ch in tail.chars().take(200) {
            if ch == '\'' {
                if in_quote {
                    args.push(cur.clone());
                    cur.clear();
                    in_quote = false;
                } else {
                    in_quote = true;
                }
            } else if in_quote {
                cur.push(ch);
            } else if ch == ')' {
                break;
            }
        }
        if !args.is_empty() {
            out.extend(args);
        }
    }
    out
}

fn first_arg(row: &str, func: &str) -> String {
    call_args(row, func)
        .into_iter()
        .next()
        .unwrap_or_default()
        .trim()
        .to_string()
}

/// 解析 onlinedevice_list_hk.jsf 的服务端渲染 HTML（不依赖外部 HTML 解析器）
/// 同时提取改名、强制下线、关闭无感认证所需的全部隐藏主键
pub fn parse_devices(html: &str) -> Vec<OnlineDevice> {
    parse_devices_with(html, &crate::adapter::DeviceParseSpec::default())
}

/// 按学校适配器提供的解析规则解析在线设备页。
pub fn parse_devices_with(
    html: &str,
    spec: &crate::adapter::DeviceParseSpec,
) -> Vec<OnlineDevice> {
    let ns_pos = html.find(&spec.container_marker).unwrap_or(usize::MAX);
    let mut out: Vec<OnlineDevice> = Vec::new();
    let mut cursor = 0usize;
    for (idx, row) in html.split("<tr").enumerate() {
        let start = cursor;
        cursor += row.len() + 3; // "<tr" 占 3 字节
        // 第一个分片是表格之前的内容，跳过
        if idx == 0 {
            continue;
        }
        let no_sense = start > ns_pos;
        let identifier = find_attr_text(row, &spec.ip_title_marker)
            .or_else(|| find_attr_text(row, &spec.mac_title_marker))
            .unwrap_or_default();
        if identifier.is_empty() {
            continue;
        }
        let time = find_attr_text(row, &spec.online_time_title_marker)
            .or_else(|| find_attr_text(row, &spec.nosense_time_title_marker))
            .unwrap_or_default();
        let uuid = call_args(row, "showchangename")
            .into_iter()
            .next()
            .unwrap_or_default()
            .trim()
            .to_string();
        let rename_mac = call_args(row, "showchangename")
            .into_iter()
            .nth(1)
            .unwrap_or_default()
            .trim()
            .to_string();
        let mut mac = if uuid.is_empty() {
            String::new()
        } else {
            hidden_by_id(row, &format!("usermac{uuid}"))
        };
        if mac.is_empty() {
            mac = row
                .split("id=\"usermac")
                .nth(1)
                .and_then(|s| s.split("value=\"").nth(1))
                .and_then(|s| s.split('"').next())
                .unwrap_or("")
                .trim()
                .to_string();
        }
        if mac.is_empty() && no_sense {
            mac = identifier.replace('-', "").to_uppercase();
        }
        let kick_uuid = first_arg(row, "offline");
        let nosense_uuid = first_arg(row, "cancelNoSense");
        let user_ip = if kick_uuid.is_empty() {
            String::new()
        } else {
            hidden_by_id(row, &format!("userIp4{kick_uuid}"))
        };
        let devicenameuuid = if uuid.is_empty() {
            "kn".into()
        } else {
            let v = hidden_by_id(row, &format!("devicenameuuid{uuid}"));
            if v.is_empty() { "kn".into() } else { v }
        };
        let devicetype = if uuid.is_empty() {
            "kn".into()
        } else {
            let v = hidden_by_id(row, &format!("devicetype{uuid}"));
            if v.is_empty() { "kn".into() } else { v }
        };
        let systemtype = if uuid.is_empty() {
            "kn".into()
        } else {
            let v = hidden_by_id(row, &format!("systemtype{uuid}"));
            if v.is_empty() { "kn".into() } else { v }
        };
        let category = row
            .split(&spec.category_prefix)
            .nth(1)
            .and_then(|s| s.split('"').next())
            .unwrap_or(&spec.default_category)
            .to_string();
        let label_name = row
            .split(&spec.label_marker)
            .nth(1)
            .and_then(|s| s.split("</div>").next())
            .map(|s| {
                let without_script = s.split("<script").next().unwrap_or(s);
                strip_tags(without_script).trim().to_string()
            })
            .unwrap_or_default();
        let custom_name = if uuid.is_empty() {
            String::new()
        } else {
            hidden_by_id(row, &format!("inputId{uuid}"))
        };
        let name = if !custom_name.is_empty() {
            custom_name
        } else if !label_name.is_empty() {
            label_name
        } else {
            spec.default_name.clone()
        };
        let dev = OnlineDevice {
            name,
            identifier: identifier.trim().to_string(),
            mac: mac.clone(),
            time: time.trim().to_string(),
            category,
            kind: if no_sense { DeviceKind::NoSense } else { DeviceKind::Session },
            uuid,
            kick_uuid,
            nosense_uuid,
            devicenameuuid,
            devicetype,
            systemtype,
            user_ip,
            rename_mac: if rename_mac.is_empty() { mac } else { rename_mac },
        };
        if !out.iter().any(|d| d.identifier == dev.identifier && d.time == dev.time) {
            out.push(dev);
        }
    }
    out
}

fn find_attr_text(html: &str, marker: &str) -> Option<String> {
    for (pos, _) in html.match_indices(marker) {
        let after = html.get(pos + marker.len()..)?.split_once('>')?.1;
        let text = after.split('<').next()?.trim();
        if !text.is_empty() {
            return Some(text.to_string());
        }
    }
    None
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for ch in s.chars() {
        match ch {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn device_url(cfg: &Config) -> String {
    let spec = self_service_spec(cfg);
    format!("{}{}", self_base(cfg), spec.device_page_path.trim_start_matches('/'))
}

fn ajax_url(cfg: &Config, method: &str) -> String {
    let spec = self_service_spec(cfg);
    let path = spec.ajax_path.replace("{method}", method);
    format!("{}{}", self_base(cfg), path.trim_start_matches('/'))
}

/// 设备页错误分类：区分「会话过期/未登录」与「网络异常」，避免把断网误报成 Cookie 过期
enum PageError {
    Expired(String),
    Other(String),
}

impl PageError {
    fn into_message(self) -> String {
        match self {
            PageError::Expired(m) | PageError::Other(m) => m,
        }
    }
}

/// 用会话 Cookie 拉取设备页 HTML，并校验会话确实绑定到账号
fn device_page(cfg: &Config, session: &SamSession) -> Result<String, PageError> {
    let r = req(
        &device_url(cfg),
        "GET",
        &[],
        &[
            ("Cookie", &session.cookie),
            ("Referer", &{
                let spec = self_service_spec(cfg);
                format!("{}{}", self_base(cfg), spec.referer_path.trim_start_matches('/'))
            }),
        ],
    )
    .map_err(|e| PageError::Other(format!("无法连接自助服务：{e}")))?;
    let html = decode_gbk(&r.body);
    if !html.contains("id=\"userId\"")
        || html.contains("value=\"guest\"")
        || html.contains("login_self_hk.jsf")
    {
        return Err(PageError::Expired(format!(
            "自助服务会话已过期或未登录（{}）；请从 {} 页面重新复制 Cookie，或用图形验证码登录",
            diag_resp(&r),
            host_of(&self_base(cfg)),
        )));
    }
    Ok(html)
}

fn make_session(cfg: &Config, cookie: String, source: &'static str) -> Result<SamSession, String> {
    let cookie = cookie.trim().trim_end_matches(';').trim().to_string();
    if cookie.is_empty() {
        return Err("未获得自助服务会话凭证".into());
    }
    let from_saved = cookie == cfg.self_service_cookie.trim().trim_end_matches(';').trim();
    let probe = SamSession {
        cookie,
        user_id: String::new(),
        source,
        obtained: Instant::now(),
        fingerprint: credential_fingerprint(cfg),
    };
    let html = device_page(cfg, &probe).map_err(|e| match e {
        PageError::Expired(m) => {
            if from_saved {
                mark_cookie_error(cfg, m.clone());
            }
            m
        }
        PageError::Other(m) => m,
    })?;
    let user_id = hidden_by_id(&html, "userId");
    if user_id.is_empty() || user_id == "guest" {
        let msg = "自助服务会话未绑定到账号，请重新导入浏览器 Cookie 或用图形验证码登录".to_string();
        if from_saved {
            mark_cookie_error(cfg, msg.clone());
        }
        return Err(msg);
    }
    mark_verified(cfg);
    Ok(SamSession { user_id, ..probe })
}

/// 获取可用的自助服务会话：优先浏览器导入的 Cookie，其次自助服务密码登录
fn ensure_session(cfg: &Config) -> Result<SamSession, String> {
    ensure_origin_learned(cfg);
    let fp = credential_fingerprint(cfg);
    if let Ok(guard) = SESSION.lock() {
        if let Some(s) = guard.as_ref() {
            if s.fingerprint == fp && s.obtained.elapsed() < SESSION_TTL {
                return Ok(s.clone());
            }
        }
    }
    // 先校验已保存的浏览器会话：即使处于密码登录防锁定冷却，有效 Cookie 仍应直接可用
    let mut cookie_error = None;
    if !cfg.self_service_cookie.trim().is_empty() {
        match make_session(cfg, cfg.self_service_cookie.clone(), "浏览器会话导入") {
            Ok(s) => {
                clear_failure();
                if let Ok(mut g) = SESSION.lock() {
                    *g = Some(s.clone());
                }
                return Ok(s);
            }
            Err(e) => cookie_error = Some(e),
        }
    }
    let with_cookie_hint = |fallback: String| match &cookie_error {
        Some(ce) if ce.contains("已过期") || ce.contains("未登录") || ce.contains("未绑定") => {
            format!("已保存的自助服务 Cookie 已失效（{ce}）；{fallback}")
        }
        _ => fallback,
    };
    if let Some(left) = cooldown_remaining() {
        return Err(with_cookie_hint(format!("自助服务登录处于防锁定冷却，{left} 秒后可重试")));
    }
    if cfg.self_service_password.trim().is_empty() {
        // 未单独配置凭据时，默认沿用门户账号与门户密码尝试一次自助服务（SAM）登录。
        // 只走 SAM、不走 CAS：部分学校统一身份认证密码与门户密码不同，且 CAS 有连续失败锁定策略；
        // 失败仅做 60 秒轻量节流，不触发 15 分钟防锁定冷却，用户仍可立即填写统一身份认证密码或导入 Cookie。
        if !cfg.username.trim().is_empty()
            && !cfg.password.trim().is_empty()
            && !auto_portal_cooling()
        {
            // 第一优先：门户 getOnlineUserInfo 下发的单点登录地址，完全无需额外凭据
            if !self_url_cooling() {
                if let Ok(ck) = login_portal_sso(cfg) {
                    if let Ok(s) = make_session(cfg, ck, "门户单点登录") {
                        clear_failure();
                        if let Ok(mut g) = SESSION.lock() {
                            *g = Some(s.clone());
                        }
                        return Ok(s);
                    }
                }
                if let Ok(mut g) = SELF_URL_FAIL_AT.lock() {
                    *g = Some(Instant::now());
                }
            }
            let base = self_base(cfg);
            let spec = self_service_spec(cfg);
            let user = cfg.username.trim();
            let pwd = cfg.password.trim();
            if let Ok(ck) = login_sam(&base, &spec, user, pwd) {
                if !ck.is_empty() {
                    if let Ok(s) = make_session(cfg, ck, "门户账号密码自动登录") {
                        clear_failure();
                        if let Ok(mut g) = SESSION.lock() {
                            *g = Some(s.clone());
                        }
                        return Ok(s);
                    }
                }
            }
            if let Ok(mut g) = AUTO_PORTAL_FAIL_AT.lock() {
                *g = Some(Instant::now());
            }
            return Err(with_cookie_hint(
                "门户密码未通过自助服务校验：该校统一身份认证密码可能与校园网密码不同，请重新导入自助服务 Cookie、填写统一身份认证密码，或用验证码登录一次".into(),
            ));
        }
        return Err(with_cookie_hint(
            "未配置自助服务密码或有效浏览器会话，无法连接自助服务；请重新导入 Cookie 或用图形验证码登录".into(),
        ));
    }
    let base = self_base(cfg);
    let spec = self_service_spec(cfg);
    let user = if cfg.self_service_username.trim().is_empty() {
        cfg.username.as_str()
    } else {
        cfg.self_service_username.trim()
    };
    let pwd = cfg.self_service_password.trim();
    let mut last = "自助服务登录失败".to_string();
    for kind in [0u8, 1u8] {
        let result = if kind == 0 {
            login_sam(&base, &spec, user, pwd)
        } else {
            login_cas(&base, &spec, user, pwd)
        };
        match result {
            Ok(ck) if !ck.is_empty() => match make_session(cfg, ck, "自助服务密码登录") {
                Ok(s) => {
                    clear_failure();
                    if let Ok(mut g) = SESSION.lock() {
                        *g = Some(s.clone());
                    }
                    return Ok(s);
                }
                Err(e) => last = e,
            },
            Ok(_) => last = "自助服务未返回会话凭证".into(),
            Err(e) => last = e,
        }
    }
    clear_session();
    record_failure(&last);
    Err(with_cookie_hint(last))
}

/// 清洗浏览器复制的 Cookie：剥离 `Cookie:` 前缀、换行与 Set-Cookie 属性，只保留键值对
pub fn sanitize_cookie(raw: &str) -> Result<String, String> {
    let mut s = raw.trim();
    if s.len() >= 7 && s[..7].eq_ignore_ascii_case("Cookie:") {
        s = s[7..].trim();
    }
    let mut pairs = Vec::new();
    // 浏览器复制时可能在 ; 或属性后换行，按分号与空白切词以兼容各种粘贴格式
    for part in s.split(|c: char| c == ';' || c.is_whitespace()) {
        let part = part.trim();
        let Some((k, v)) = part.split_once('=') else { continue };
        let k = k.trim();
        if k.is_empty() {
            continue;
        }
        let lower = k.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "path" | "domain" | "expires" | "max-age" | "httponly" | "secure"
                | "samesite" | "priority" | "version" | "comment"
        ) {
            continue;
        }
        let v = v.trim().trim_matches('"');
        if !v.is_empty() {
            pairs.push(format!("{k}={v}"));
        }
    }
    if pairs.is_empty() {
        return Err("Cookie 为空或格式不正确，请从浏览器请求头复制完整 Cookie".into());
    }
    if !pairs.iter().any(|p| {
        p.split_once('=')
            .map(|(k, _)| k.eq_ignore_ascii_case("JSESSIONID"))
            .unwrap_or(false)
    }) {
        return Err(
            "未找到 JSESSIONID：请从自助服务（userself）已登录页面重新复制请求 Cookie，或用图形验证码登录"
                .into(),
        );
    }
    Ok(pairs.join("; "))
}

/// 验证并导入浏览器已登录会话的 Cookie（如 JSESSIONID=...），成功后持久化到配置
pub fn import_cookie(cfg: &mut Config, cookie: &str) -> Result<usize, String> {
    let cleaned = sanitize_cookie(cookie)?;
    ensure_origin_learned(cfg);
    let s = make_session(cfg, cleaned.clone(), "浏览器会话导入")
        .map_err(|e| format!("Cookie 未通过自助服务校验：{e}"))?;
    let html = device_page(cfg, &s).map_err(PageError::into_message)?;
    let count = parse_devices_for(cfg, &html).len();
    cfg.self_service_cookie = cleaned;
    cfg.self_service_session_at = crate::history::now_epoch();
    cfg.self_service_session_expired = false;
    cfg.save().map_err(|e| format!("保存会话 Cookie 失败：{e}"))?;
    clear_failure();
    mark_verified(cfg);
    if let Ok(mut g) = SESSION.lock() {
        *g = Some(s);
    }
    Ok(count)
}

/// 解析 userself_ajax.jsf 的文本响应：false[:原因] 表示失败
pub fn parse_ajax_result(body: &[u8]) -> Result<String, String> {
    let text = decode_gbk(body).trim().to_string();
    if text.starts_with("false") {
        let reason = text.strip_prefix("false:").unwrap_or("").trim();
        return Err(if reason.is_empty() { "操作被自助服务拒绝".into() } else { reason.to_string() });
    }
    Ok(text)
}

fn ajax_post(cfg: &Config, session: &SamSession, method: &str, key: &str) -> Result<String, String> {
    if key.contains(['&', '=', '\r', '\n']) {
        return Err("操作参数包含非法字符".into());
    }
    // 与网页 jQuery $.ajax(data: "key=...") 保持一致，按 UTF-8 原样发送
    let body = format!("key={key}");
    let resp = req(
        &ajax_url(cfg, method),
        "POST",
        body.as_bytes(),
        &[
            ("Content-Type", "application/x-www-form-urlencoded; charset=UTF-8"),
            ("Referer", &device_url(cfg)),
            ("Cookie", &session.cookie),
            ("X-Requested-With", "XMLHttpRequest"),
        ],
    )?;
    parse_ajax_result(&resp.body)
}

/// 执行网页设备页上的写操作（改名 / 强制下线 / 关闭无感认证）
pub fn device_action(cfg: &Config, action: &DeviceAction) -> Result<String, String> {
    let session = ensure_session(cfg)?;
    match action {
        DeviceAction::Kick(dev) => {
            if !dev.can_kick() {
                return Err("该设备缺少强制下线所需的主键，请先刷新设备".into());
            }
            ajax_post(cfg, &session, "indexBean.kickUserBySelfForAjax", &format!("{}:{}", session.user_id, dev.user_ip))
        }
        DeviceAction::CancelNoSense(dev) => {
            if !dev.can_cancel_no_sense() {
                return Err("该设备缺少无感认证主键，请先刷新设备".into());
            }
            ajax_post(cfg, &session, "indexBean.cancelUserMabInfoforAjax", &format!("{}:{}", session.user_id, dev.nosense_uuid))
        }
        DeviceAction::Rename { device, new_name } => {
            if !device.can_rename() {
                return Err("该设备不支持改名（MAC 为空或缺少主键），请先刷新设备".into());
            }
            let name = new_name.trim();
            if name.len() > 64 {
                return Err("设备名称不能超过 64 字节".into());
            }
            if name.contains([':', '&', '=']) {
                return Err("设备名称不能包含 : & = 字符".into());
            }
            let usermac = if device.rename_mac.is_empty() { "kn" } else { &device.rename_mac };
            let key = format!(
                "{}:{}:{}:{}:{}:{}",
                device.devicenameuuid, session.user_id, device.devicetype, device.systemtype, name, usermac
            );
            ajax_post(cfg, &session, "indexBean.renameOnlineBindInfoforAjax", &key)
        }
    }
}

/// 查询在线设备清单：支持浏览器会话导入或自助服务密码，失败后冷却 15 分钟
pub fn fetch_devices(cfg: &Config) -> Result<Vec<OnlineDevice>, String> {
    let session = ensure_session(cfg)?;
    let html = device_page(cfg, &session).map_err(PageError::into_message)?;
    clear_failure();
    Ok(parse_devices_for(cfg, &html))
}

fn parse_devices_for(cfg: &Config, html: &str) -> Vec<OnlineDevice> {
    parse_devices_with(html, &self_service_spec(cfg).device_parse)
}

/// 设备记录是否与本机上报的 Wi‑Fi IPv4 一致
pub fn device_matches_ip(dev: &OnlineDevice, local_ip: &str) -> bool {
    let ip = local_ip.trim();
    if ip.is_empty() {
        return false;
    }
    dev.user_ip.trim() == ip
        || dev.identifier.trim() == ip
        || dev
            .identifier
            .split(|c: char| c == ' ' || c == ',' || c == '/' || c == ';')
            .any(|part| part.trim() == ip)
}

/// 门户 getOnlineUserInfo 在已在线无 queryString / MAB 场景拿不到会话时，
/// 用已登录的自助服务会话（userId + 在线设备表）补全当前在线账号元信息。
pub fn online_account_from_selfservice(
    cfg: &Config,
    local_ip: &str,
) -> Result<net::AccountInfo, String> {
    let session = ensure_session(cfg)?;
    let html = device_page(cfg, &session).map_err(PageError::into_message)?;
    clear_failure();
    let devices = parse_devices_for(cfg, &html);
    let current = devices.iter().find(|d| device_matches_ip(d, local_ip));
    let fallback = devices.first();
    let chosen = current.or(fallback);
    Ok(net::AccountInfo {
        user_name: session.user_id.clone(),
        user_id: session.user_id.clone(),
        user_ip: chosen
            .map(|d| {
                if !d.user_ip.trim().is_empty() {
                    d.user_ip.clone()
                } else {
                    d.identifier.clone()
                }
            })
            .unwrap_or_default(),
        user_mac: chosen.map(|d| d.mac.clone()).unwrap_or_default(),
        portal_devices: devices,
        welcome_tip: "来自自助服务会话".into(),
        synced: false,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrite_self_service_origin_maps_unreachable_canonical_host_to_learned_ip() {
        let mut cfg = Config::default();
        cfg.self_service_url = "http://192.168.240.27:8080/selfservice/".into();
        assert_eq!(
            rewrite_self_service_origin(
                &cfg,
                "http://myself.hust.edu.cn:8080/selfservice/sso.jsf?ticket=ST-123"
            ),
            "http://192.168.240.27:8080/selfservice/sso.jsf?ticket=ST-123"
        );
        // 其他域名与已一致地址保持原样
        let cas = "http://pass.hust.edu.cn/cas/login?service=x";
        assert_eq!(rewrite_self_service_origin(&cfg, cas), cas);
    }

    #[test]
    fn parse_live_device_html() {
        let html = include_str!("../../../assets/testdata/onlinedevice_list_hk.html");
        let devs = parse_devices(html);
        assert_eq!(devs.len(), 4, "应解析出 3 台在线会话 + 1 台无感认证设备");
        assert!(devs.iter().any(|d| d.identifier == "10.0.0.11" && d.kind == DeviceKind::Session));
        assert!(devs.iter().any(|d| d.identifier == "10.0.0.12"));
        assert!(devs.iter().any(|d| d.identifier == "10.0.0.13"));
        assert!(devs.iter().any(|d| d.identifier == "AA-BB-CC-DD-EE-22" && d.kind == DeviceKind::NoSense));
        assert!(devs.iter().all(|d| !d.time.is_empty() && d.name == "我的设备"));
    }

    #[test]
    fn parse_devices_respects_adapter_parse_spec() {
        let html = include_str!("../../../assets/testdata/onlinedevice_list_hk.html");
        let custom = html
            .replace("mainNSDeviceDiv", "customNSDiv")
            .replace("title=\"IP地址\"", "title=\"IP\"")
            .replace("title=\"MAC地址\"", "title=\"MAC\"")
            .replace("title=\"上线时间\"", "title=\"TIME\"")
            .replace("title=\"无感认证的开启时间\"", "title=\"NS\"")
            .replace("<img title=\"", "<img data-kind=\"")
            .replace("class=\"devicelabel\"", "class=\"lbl\"");
        // 默认 HUST 规则无法解析脱敏/改标记后的页面
        assert!(parse_devices(&custom).is_empty());
        let spec = crate::adapter::DeviceParseSpec {
            container_marker: "customNSDiv".into(),
            ip_title_marker: "title=\"IP\"".into(),
            mac_title_marker: "title=\"MAC\"".into(),
            online_time_title_marker: "title=\"TIME\"".into(),
            nosense_time_title_marker: "title=\"NS\"".into(),
            category_prefix: "<img data-kind=\"".into(),
            default_category: "自定义终端".into(),
            label_marker: "class=\"lbl\"".into(),
            default_name: "适配器设备".into(),
        };
        let devs = parse_devices_with(&custom, &spec);
        assert_eq!(devs.len(), 4);
        assert!(devs.iter().any(|d| d.identifier == "10.0.0.12"));
        assert!(devs.iter().any(|d| d.kind == DeviceKind::NoSense && d.identifier == "AA-BB-CC-DD-EE-22"));
    }

    #[test]
    fn adapter_self_service_base_and_endpoints() {
        let mut cfg = Config::default();
        let spec = self_service_spec(&cfg);
        assert_eq!(self_base(&cfg), "http://myself.hust.edu.cn:8080/selfservice/");
        assert!(device_url(&cfg).ends_with("/selfservice/module/webcontent/web/onlinedevice_list_hk.jsf"));
        assert!(sso_url(&cfg).ends_with("/selfservice/module/scgroup/web/sso.jsf"));
        assert_eq!(ajax_url(&cfg, "kick"), format!("{}module/userself/web/userself_ajax.jsf?methodName=kick", self_base(&cfg)));
        assert_eq!(spec.device_parse, crate::adapter::DeviceParseSpec::default());

        cfg.self_service_url = "http://10.9.8.7:9000/selfservice/".into();
        assert_eq!(self_base(&cfg), "http://10.9.8.7:9000/selfservice/");
        assert!(device_url(&cfg).starts_with("http://10.9.8.7:9000/selfservice/module/"));
    }

    #[test]
    fn parse_device_action_keys() {
        let html = include_str!("../../../assets/testdata/onlinedevice_list_hk.html");
        let devs = parse_devices(html);
        let pc = devs.iter().find(|d| d.identifier == "10.0.0.12").unwrap();
        assert_eq!(pc.uuid, "838383818f8724770190bd1e24db72cd0");
        assert_eq!(pc.kick_uuid, pc.uuid);
        assert_eq!(pc.user_ip, "10.0.0.12");
        assert_eq!(pc.devicetype, "3");
        assert_eq!(pc.systemtype, "Linux");
        assert_eq!(pc.rename_mac, "AABBCCDDEE33");
        assert_eq!(pc.nosense_uuid, "838383819ac0ff7a01a051bd083e5b74");
        assert!(pc.can_rename() && pc.can_kick() && pc.can_cancel_no_sense());
        // rename key = devicenameuuid:userId:devicetype:systemtype:newname:usermac
        assert_eq!(
            format!("{}:TESTUSER:{}:{}:{}:{}", pc.devicenameuuid, pc.devicetype, pc.systemtype, "宿舍电脑", pc.rename_mac),
            "kn:TESTUSER:3:Linux:宿舍电脑:AABBCCDDEE33"
        );
        let mab = devs.iter().find(|d| d.kind == DeviceKind::NoSense).unwrap();
        assert_eq!(mab.uuid, "3");
        assert_eq!(mab.nosense_uuid, "83838381a22821d401a2b060a2786fa83");
        assert!(!mab.can_kick() && mab.can_cancel_no_sense() && mab.can_rename());
    }

    #[test]
    fn join_url_ignores_query_directory() {
        let cas = "http://pass.hust.edu.cn/cas/login?service=http://myself.hust.edu.cn:8080/selfservice/module/scgroup/web/sso.jsf";
        assert_eq!(join_url(cas, "rsa"), "http://pass.hust.edu.cn/cas/rsa");
        assert_eq!(join_url(cas, "/cas/login?service=x"), "http://pass.hust.edu.cn/cas/login?service=x");
    }

    #[test]
    fn parse_cas_form_fields() {
        let html = r#"<form id="loginForm" action="/cas/login?service=http%3A%2F%2Fmyself.hust.edu.cn"><input type="hidden" name="lt" value="LT-1-abc"/><input type="hidden" name="execution" value="e1s1"/></form>"#;
        let (lt, exec, action) = cas_form_fields(html);
        assert_eq!(lt, "LT-1-abc");
        assert_eq!(exec, "e1s1");
        assert!(action.starts_with("/cas/login?service="));
    }

    #[test]
    fn cas_login_url_fallback_encodes_service() {
        let sso = "http://myself.hust.edu.cn:8080/selfservice/module/scgroup/web/sso.jsf";
        assert_eq!(
            cas_login_url_for(&Config::default(), sso),
            "http://pass.hust.edu.cn/cas/login?service=http%3A%2F%2Fmyself.hust.edu.cn%3A8080%2Fselfservice%2Fmodule%2Fscgroup%2Fweb%2Fsso.jsf"
        );
    }

    #[test]
    fn cas_login_password_precedence() {
        let mut cfg = Config::default();
        assert!(cas_login_password(&cfg, None).is_err());
        cfg.password = "portal-pwd".into();
        assert_eq!(cas_login_password(&cfg, None).unwrap(), "portal-pwd");
        assert_eq!(
            cas_login_password(&cfg, Some("cas-pwd")).unwrap(),
            "cas-pwd"
        );
        cfg.self_service_password = "saved-cas-pwd".into();
        assert_eq!(cas_login_password(&cfg, None).unwrap(), "saved-cas-pwd");
        assert_eq!(
            cas_login_password(&cfg, Some("  ")).unwrap(),
            "saved-cas-pwd"
        );
        assert_eq!(
            cas_login_password(&cfg, Some("typed-pwd")).unwrap(),
            "typed-pwd"
        );
        // 验证码登录成功后保存的统一身份认证密码：显式自助密码为空时自动沿用
        cfg.self_service_password.clear();
        cfg.self_service_saved_password = "remembered-pwd".into();
        assert_eq!(cas_login_password(&cfg, None).unwrap(), "remembered-pwd");
        assert_eq!(cas_login_password(&cfg, Some("typed-pwd")).unwrap(), "typed-pwd");
    }

    #[test]
    fn portal_self_url_teaches_internal_self_service_origin() {
        assert!(!note_portal_self_url(""));
        assert!(!note_portal_self_url("http://172.18.18.61:8080/eportal/login"));
        assert!(note_portal_self_url(
            "http://192.168.240.27:8080/selfservice/module/scgroup/web/login_judge.jsf?channel=cG9ydGFs"
        ));
        let cfg = Config::default();
        assert!(
            self_base(&cfg).starts_with("http://192.168.240.27:8080/selfservice/"),
            "{}",
            self_base(&cfg)
        );
        // 用户显式配置了非默认自助服务地址时不被学到的 origin 覆盖
        let mut custom = Config::default();
        custom.self_service_url = "http://10.0.0.9:9000/selfservice/".into();
        assert!(self_base(&custom).starts_with("http://10.0.0.9:9000/selfservice/"));
        assert!(!note_portal_self_url("http://192.168.240.27:8080/selfservice/other"));
    }

    #[test]
    fn cas_error_text_extracts_real_reason() {
        let html = "<div id=\"errormsg\" class=\"error-msg-box\"></div><div id=\"errormsghide\" style=\"display:none\">用户名或密码输入有误</div>";
        assert_eq!(cas_error_text(html), "用户名或密码输入有误");
        assert!(cas_error_text("<html>no message</html>").contains("统一身份认证未通过"));
        // 学校 CAS 失败页常只回填「连续登录失败…剩余次数」计数，需解释清楚而不是只显示计数
        let counter = "<span id=\"errormsghide\">连续登录失败5次，账号将被锁定1分钟，剩余次数4<br/></span>";
        let text = cas_error_text(counter);
        assert!(text.contains("验证码或密码未通过"), "{text}");
        assert!(text.contains("剩余次数4"), "{text}");
        assert!(cas_error_text("<span class=\"authorise_title\">请求出错</span>").contains("请求异常"));
    }

    #[test]
    fn animated_gif_merges_all_characters() {
        let mut bytes = Vec::new();
        {
            let palette = [0u8, 0, 0, 255, 255, 255];
            let mut enc = gif::Encoder::new(&mut bytes, 2, 1, &palette).unwrap();
            enc.set_repeat(gif::Repeat::Infinite).unwrap();
            // 第一帧只有左像素是深色；第二帧只有右像素是深色
            for indices in [&[0u8, 1u8][..], &[1u8, 0u8][..]] {
                let mut frame = gif::Frame::default();
                frame.width = 2;
                frame.height = 1;
                frame.buffer = std::borrow::Cow::Borrowed(indices);
                enc.write_frame(&frame).unwrap();
            }
        }
        let (w, h, rgba) = merge_gif_frames(&bytes).unwrap();
        assert_eq!((w, h), (2, 1));
        assert_eq!(&rgba[0..4], &[0, 0, 0, 255]);
        assert_eq!(&rgba[4..8], &[0, 0, 0, 255]);
        let (nw, nh, scaled) = upscale_nearest(w, h, &rgba, 3);
        assert_eq!((nw, nh), (6, 3));
        assert_eq!(scaled.len(), 6 * 3 * 4);
    }

    #[test]
    fn real_animated_captcha_bitmap() {
        let raw = include_bytes!("../../../assets/testdata/captcha_sample.gif");
        let (w, h, rgba) = merge_gif_frames(raw).unwrap();
        assert_eq!((w, h), (90, 58));
        let dark = rgba
            .chunks_exact(4)
            .filter(|p| p[0] < 130 && p[1] < 130 && p[2] < 130)
            .count();
        assert!(dark > 80, "合成后应包含完整 4 位字符，暗像素={dark}");
        assert!(captcha_rgba(raw).unwrap().is_some());
    }

    #[test]
    fn real_animated_captcha_png() {
        use std::io::Cursor;
        let raw = include_bytes!("../../../assets/testdata/captcha_sample.gif");
        let png_bytes = captcha_png(raw).unwrap();
        assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        let mut reader = png::Decoder::new(Cursor::new(&png_bytes)).read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        assert_eq!((info.width, info.height), (270, 174));
        let dark = buf[..info.buffer_size()]
            .chunks_exact(4)
            .filter(|p| p[0] < 130 && p[1] < 130 && p[2] < 130)
            .count();
        assert!(dark > 80, "合成 PNG 应包含完整 4 位字符，暗像素={dark}");
    }

    #[test]
    fn parse_ajax_response() {
        assert_eq!(parse_ajax_result(b"true").unwrap(), "true");
        let (gbk, _, _) = GBK.encode("false:不允许下线");
        assert!(parse_ajax_result(&gbk).unwrap_err().contains("不允许下线"));
    }

    #[test]
    fn base64_roundtrip() {
        assert_eq!(base64_encode(b"Ma"), "TWE=");
        assert_eq!(base64_encode(b"Man"), "TWFu");
        assert_eq!(base64_encode(b"M"), "TQ==");
    }

    #[test]
    fn parse_spki_der() {
        let b64 = "MFwwDQYJKoZIhvcNAQEBBQADSwAwSAJBAIj8cRim/6qhuJ6MXr092xzyXgRJTzJtuTupMGjmACYU5Yde4/sDJ7P329E6SzaFIa0hCHn8AQwd/H0y17AWbOECAwEAAQ==";
        let (n, e) = parse_spki(b64).unwrap();
        assert_eq!(n.bits(), 512);
        assert_eq!(e, BigUint::from(65537u32));
    }

    #[test]
    fn device_matches_local_ip() {
        let dev = OnlineDevice {
            name: "手机".into(),
            identifier: "192.0.2.10".into(),
            mac: "AA:BB:CC:DD:EE:FF".into(),
            user_ip: "192.0.2.10".into(),
            category: "终端".into(),
            time: "12:00".into(),
            kind: DeviceKind::Session,
            uuid: String::new(),
            kick_uuid: String::new(),
            nosense_uuid: String::new(),
            devicenameuuid: String::new(),
            devicetype: String::new(),
            systemtype: String::new(),
            rename_mac: String::new(),
        };
        assert!(device_matches_ip(&dev, "192.0.2.10"));
        assert!(!device_matches_ip(&dev, "192.0.2.11"));
        assert!(!device_matches_ip(&dev, ""));
    }

    #[test]
    fn auto_portal_failure_does_not_trigger_lockout() {
        clear_failure();
        if let Ok(mut g) = AUTO_PORTAL_FAIL_AT.lock() {
            *g = Some(Instant::now());
        }
        assert!(auto_portal_cooling());
        assert_eq!(cooldown_remaining(), None);
        clear_failure();
        assert!(!auto_portal_cooling());
    }

    #[test]
    fn sanitize_cookie_strips_attributes_and_requires_jsessionid() {
        let raw = "Cookie: JSESSIONID=ABC123; Path=/selfservice; HttpOnly\r\n BIGipServerpool=123";
        assert_eq!(
            sanitize_cookie(raw).unwrap(),
            "JSESSIONID=ABC123; BIGipServerpool=123"
        );
        assert!(sanitize_cookie("Path=/; HttpOnly").is_err());
        assert!(sanitize_cookie("   ").is_err());
    }

    #[test]
    fn session_state_reflects_expiry_and_stale_cookie() {
        let mut cfg = Config::default();
        assert_eq!(session_state(&cfg).status, "empty");
        cfg.self_service_cookie = "JSESSIONID=ABC123".into();
        cfg.self_service_session_at = crate::history::now_epoch();
        assert_eq!(session_state(&cfg).status, "saved");
        cfg.self_service_session_at = crate::history::now_epoch() - SESSION_STALE_AFTER - 10;
        assert_eq!(session_state(&cfg).status, "stale");
        cfg.self_service_session_expired = true;
        let st = session_state(&cfg);
        assert_eq!(st.status, "expired");
        assert!(st.expired);
        assert!(st.detail.contains("重新导入"));
    }

    #[test]
    fn page_error_distinguishes_expiry_from_transport() {
        let expired = PageError::Expired("自助服务会话已过期或未登录".into()).into_message();
        assert!(expired.contains("已过期"));
        let other = PageError::Other("无法连接自助服务：超时".into()).into_message();
        assert!(!other.contains("已过期"));
    }

    #[test]
    fn expired_cookie_marks_session_expired_and_reports_actionable_error() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        crate::config::set_data_dir_override(
            std::env::temp_dir().join(format!("cg-selfservice-test-{}", crate::history::now_epoch())),
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let t = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let _ = s.read(&mut buf);
            let body = b"<html><form action='login_self_hk.jsf'></form></html>";
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = s.write_all(head.as_bytes());
            let _ = s.write_all(body);
            let _ = s.flush();
        });
        let mut cfg = Config::default();
        cfg.self_service_url = format!("http://{addr}/selfservice/");
        cfg.self_service_cookie = "JSESSIONID=EXPIRED".into();
        cfg.self_service_session_at = crate::history::now_epoch();
        clear_session();
        let err = make_session(&cfg, cfg.self_service_cookie.clone(), "浏览器会话导入").unwrap_err();
        t.join().unwrap();
        assert!(err.contains("已过期"), "{err}");
        assert!(err.contains(&format!("http://{addr}")), "{err}");
        assert!(sync_session_meta(&mut cfg));
        assert!(cfg.self_service_session_expired);
        assert_eq!(session_state(&cfg).status, "expired");
        clear_session();
    }

    #[test]
    fn auto_backoff_is_exponential_and_capped() {
        assert_eq!(auto_backoff_secs(1), 45);
        assert_eq!(auto_backoff_secs(2), 90);
        assert_eq!(auto_backoff_secs(3), 180);
        assert_eq!(auto_backoff_secs(4), 360);
        assert_eq!(auto_backoff_secs(5), 720);
        assert_eq!(auto_backoff_secs(20), AUTO_BACKOFF_MAX_SECS);
        assert_eq!(AUTO_MAX_FAILURES, 5);
    }
}
