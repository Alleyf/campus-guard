use crate::config::Config;
use crate::selfservice::{DeviceKind, OnlineDevice};
use num_bigint::BigUint;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) CampusGuard/1.0";

/// iOS 上物理 Wi-Fi 的 BSD 接口索引（由 Swift 通过 set_network 上报）。
/// 非 0 时所有门户请求通过 IP_BOUND_IF 直连物理 Wi-Fi，绕过全局 VPN（utun）对路由与 DNS 的劫持。
static WIFI_IFINDEX: AtomicU32 = AtomicU32::new(0);

pub fn set_wifi_ifindex(index: u32) {
    WIFI_IFINDEX.store(index, Ordering::Relaxed);
}

pub fn wifi_ifindex() -> u32 {
    WIFI_IFINDEX.load(Ordering::Relaxed)
}

/// 当前设备在校园网内的 IPv4（由移动端 set_network 上报）。
/// 用于校验门户返回的在线会话确实属于本机，避免误用同账号其它设备的会话。
static LOCAL_IP: Mutex<String> = Mutex::new(String::new());

pub fn set_local_ip(ip: &str) {
    if let Ok(mut g) = LOCAL_IP.lock() {
        *g = ip.trim().to_string();
    }
}

pub fn local_ip() -> String {
    LOCAL_IP.lock().map(|g| g.clone()).unwrap_or_default()
}

/// 通过 UDP 路由表探测当前默认出口的本机 IPv4（不发送任何网络报文）。
/// 断网/无默认路由时返回空字符串，用于判断是否仍处于校园网 10.x 网段。
pub fn detect_local_ipv4() -> String {
    let Ok(sock) = std::net::UdpSocket::bind("0.0.0.0:0") else {
        return String::new();
    };
    if sock.connect("8.8.8.8:80").is_err() {
        return String::new();
    }
    match sock.local_addr() {
        Ok(SocketAddr::V4(v4)) if !v4.ip().is_unspecified() => v4.ip().to_string(),
        _ => String::new(),
    }
}

/// 是否为校园网地址（HUST 校园网为 10.x 私网段；不发起任何网络请求）
pub fn is_campus_ipv4(ip: &str) -> bool {
    match ip.trim().parse::<std::net::Ipv4Addr>() {
        Ok(v4) => v4.octets()[0] == 10,
        Err(_) => false,
    }
}

/// 系统无法读取 SSID 时的占位文案，不算“已知 SSID”
fn ssid_is_known(ssid: &str) -> bool {
    let s = ssid.trim();
    if s.is_empty() {
        return false;
    }
    let lower = s.to_lowercase();
    if lower.contains("ssid需定位权限")
        || lower == "<unknown ssid>"
        || lower == "unknown ssid"
        || lower == "unknown"
        || lower == "0x"
    {
        return false;
    }
    true
}

/// 识别 SSID 是否可用于确认“当前在校园网”：
/// - 用户在设置中指定了 wifi_ssid：必须与指定 SSID 完全一致；
/// - 未指定：仅接受 HUST / 华中 / 校园 等明确的校园网标识（不再使用 campus / eduroam / wlan 等宽泛词）。
pub fn ssid_is_campus(ssid: &str, expected_ssid: &str) -> bool {
    let current = ssid.trim();
    if current.is_empty() || !ssid_is_known(current) {
        return false;
    }
    let expected = expected_ssid.trim();
    if !expected.is_empty() {
        return current.eq_ignore_ascii_case(expected);
    }
    let lower = current.to_lowercase();
    lower.contains("hust") || current.contains("华中") || current.contains("校园")
}

/// 校园网本地门控：仅依据本机网卡/SSID/IP 判断，不发起任何网络请求。
/// 断网、未连 Wi‑Fi、连接家庭/公共 Wi‑Fi、蜂窝网络或无法确认在校园网时均返回阻断原因；
/// 只有明确处于校园网（校园 SSID 或 10.x 校园地址）才返回 None。
pub fn campus_network_block_reason(
    wifi_connected: Option<bool>,
    ssid: &str,
    ethernet_connected: bool,
    expected_ssid: &str,
    local_ipv4: &str,
) -> Option<String> {
    let current = ssid.trim();
    let known_ssid = ssid_is_known(current);
    let campus_ip = is_campus_ipv4(local_ipv4);
    // 有线校园网（默认出口为 10.x）优先放行，即使同时连接了非校园 Wi-Fi
    if ethernet_connected && campus_ip {
        return None;
    }
    // 原生层明确报告未连接 Wi‑Fi（蜂窝/断网）：即使有残留 SSID/IP 也不放行
    if wifi_connected == Some(false) {
        if ethernet_connected {
            return Some("当前有线网络不是校园网".into());
        }
        return Some("当前未连接校园网 Wi‑Fi".into());
    }
    if known_ssid {
        if ssid_is_campus(current, expected_ssid) {
            return None;
        }
        return Some(format!("当前 Wi‑Fi「{current}」不是校园网"));
    }
    if campus_ip {
        return None;
    }
    if wifi_connected == Some(true) {
        return Some("无法确认当前 Wi‑Fi 为校园网".into());
    }
    if ethernet_connected {
        return Some("当前有线网络不是校园网".into());
    }
    Some("当前未检测到校园网连接".into())
}

/// 最近一次从门户拿到的 userIndex（登录响应 / 成功页跳转 / getOnlineUserInfo 返回）。
/// 门户 getOnlineUserInfo 的 userIndex 形如 hex("<token>_<ip>_<账号>")，
/// 带真实 userIndex 查询不依赖“按来源 IP 反查会话”，是已认证状态下取回会话的稳定通道。
static LAST_USER_INDEX: Mutex<Option<(String, String)>> = Mutex::new(None);

/// 最近一次 portal queryString 抓取尝试的逐项诊断（哪个探测地址被拦截、返回什么 Location）
static LAST_FETCH_DIAG: Mutex<String> = Mutex::new(String::new());

pub fn last_portal_fetch_diag() -> String {
    LAST_FETCH_DIAG.lock().map(|g| g.clone()).unwrap_or_default()
}

/// 本机物理 Wi‑Fi 的 MAC（iOS 由 Swift 从 en0 读取，用于取消该终端的无感认证绑定）
static LOCAL_MAC: Mutex<String> = Mutex::new(String::new());

pub fn set_local_mac(mac: &str) {
    let clean: String = mac
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect::<String>()
        .to_ascii_uppercase();
    if let Ok(mut g) = LOCAL_MAC.lock() {
        *g = clean;
    }
}

pub fn local_mac() -> String {
    LOCAL_MAC.lock().map(|g| g.clone()).unwrap_or_default()
}

/// 最近一次在线会话查询的诊断摘要（成功页状态、各候选通道结果），供失败时写入日志定位问题
static LAST_ONLINE_DIAG: Mutex<String> = Mutex::new(String::new());

pub fn last_online_info_diag() -> String {
    LAST_ONLINE_DIAG.lock().map(|g| g.clone()).unwrap_or_default()
}

fn set_online_diag(text: String) {
    if let Ok(mut g) = LAST_ONLINE_DIAG.lock() {
        *g = text;
    }
}

fn user_index_cache_path() -> std::path::PathBuf {
    crate::config::data_dir().join("portal_user_index.json")
}

/// 启动时加载上次记住的 userIndex，避免 App 重启后丢失“带真实 userIndex 查询”的会话通道
pub fn load_user_index_cache() {
    let Ok(text) = std::fs::read_to_string(user_index_cache_path()) else {
        return;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return;
    };
    let ui = json_str(&v, "userIndex");
    if ui.is_empty() {
        return;
    }
    let ip = json_str(&v, "ip");
    let ip = if ip.is_empty() { user_index_ip(&ui) } else { ip };
    if let Ok(mut g) = LAST_USER_INDEX.lock() {
        if g.is_none() {
            *g = Some((ui, ip));
        }
    }
}

pub fn remember_user_index(ui: &str) {
    let ui = ui.trim();
    if ui.is_empty() {
        return;
    }
    let ip = user_index_ip(ui);
    let path = user_index_cache_path();
    let changed = if let Ok(mut g) = LAST_USER_INDEX.lock() {
        let same = g
            .as_ref()
            .map(|(u, i)| u == ui && i == &ip)
            .unwrap_or(false);
        *g = Some((ui.to_string(), ip.clone()));
        !same
    } else {
        false
    };
    if changed || !path.exists() {
        let payload = serde_json::json!({ "userIndex": ui, "ip": ip });
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, payload.to_string()).is_ok() {
            if std::fs::rename(&tmp, &path).is_err() {
                let _ = std::fs::remove_file(&path);
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }
}

/// 解析 userIndex 中编码的设备 IP（hex 解码后为 `<token>_<ip>_<账号>`），解析失败返回空串
pub fn user_index_ip(ui: &str) -> String {
    let hex = ui.trim();
    if hex.is_empty() || hex.len() % 2 != 0 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return String::new();
    }
    let mut bytes = Vec::with_capacity(hex.len() / 2);
    for i in (0..hex.len()).step_by(2) {
        match u8::from_str_radix(&hex[i..i + 2], 16) {
            Ok(b) => bytes.push(b),
            Err(_) => return String::new(),
        }
    }
    let decoded = String::from_utf8_lossy(&bytes);
    let parts: Vec<&str> = decoded.split('_').collect();
    if parts.len() >= 3 && parts[1].parse::<std::net::Ipv4Addr>().is_ok() {
        parts[1].to_string()
    } else {
        String::new()
    }
}

fn cached_user_index_for_here() -> Option<String> {
    let cur = local_ip();
    let g = LAST_USER_INDEX.lock().ok()?;
    let (ui, ip) = g.clone()?;
    if !ip.is_empty() && !cur.is_empty() && ip != cur {
        return None;
    }
    Some(ui)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NetStatus {
    Online,
    Portal,
    LinkDown,
}

impl NetStatus {
    pub fn key(&self) -> &'static str {
        match self {
            NetStatus::Online => "online",
            NetStatus::Portal => "portal",
            NetStatus::LinkDown => "linkdown",
        }
    }
}

#[derive(Clone, Debug)]
pub struct HttpResp {
    pub status: u16,
    pub location: String,
    pub cookie: String,
    pub body: Vec<u8>,
}

fn parse_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| "仅支持 http:// 地址（门户为纯 HTTP）".to_string())?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rfind(':') {
        Some(i) => (
            &authority[..i],
            authority[i + 1..].parse::<u16>().map_err(|_| "端口无效".to_string())?,
        ),
        None => (authority, 80),
    };
    if host.is_empty() {
        return Err("主机名缺失".into());
    }
    Ok((host.to_string(), port, path.to_string()))
}

/// 极简 HTTP/1.1 客户端：只依赖 std，按需读取，不做 TLS，零后台线程
pub fn http_req(
    url: &str,
    method: &str,
    body: &[u8],
    extra: &[(&str, &str)],
    timeout: Duration,
    max_body: usize,
) -> Result<HttpResp, String> {
    http_req_inner(url, method, body, extra, timeout, max_body, true)
}

/// 门户探测/HTML 页面用宽松读取：允许提前 EOF 或截断时返回已收到的数据，
/// 避免声明的 Content-Length 不准确时整个探测被放弃；JSON API 仍走严格的 `http_req`。
pub fn http_req_lenient(
    url: &str,
    method: &str,
    body: &[u8],
    extra: &[(&str, &str)],
    timeout: Duration,
    max_body: usize,
) -> Result<HttpResp, String> {
    http_req_inner(url, method, body, extra, timeout, max_body, false)
}

fn http_req_inner(
    url: &str,
    method: &str,
    body: &[u8],
    extra: &[(&str, &str)],
    timeout: Duration,
    max_body: usize,
    strict_body: bool,
) -> Result<HttpResp, String> {
    let (host, port, path) = parse_url(url)?;
    let bound_if = wifi_ifindex();
    let ips = resolve_ips(&host, bound_if, timeout)?;
    let mut addrs: Vec<SocketAddr> = ips.into_iter().map(|ip| SocketAddr::new(ip, port)).collect();
    if addrs.is_empty() {
        return Err("无法解析地址".into());
    }
    // 移动端解析结果常把 IPv6 排前；校园门户只拦截 IPv4，优先尝试 IPv4 避免等待/失败
    addrs.sort_by_key(|a| if a.is_ipv4() { 0 } else { 1 });
    // 校园网 DNS 常同时返回 IPv6/IPv4，逐个尝试避免单个地址超时导致整次失败
    let mut connected = None;
    let mut last_err = String::new();
    for addr in addrs.iter().take(4) {
        match connect_bound(addr, timeout, bound_if) {
            Ok(s) => {
                connected = Some(s);
                break;
            }
            Err(e) => last_err = e,
        }
    }
    let mut stream = connected.ok_or_else(|| last_err)?;
    stream.set_read_timeout(Some(timeout)).ok();
    stream.set_write_timeout(Some(timeout)).ok();
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: {ua}\r\nAccept: */*\r\nConnection: close\r\n",
        ua = UA
    );
    if !body.is_empty() {
        req.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    for (k, v) in extra {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).map_err(|e| format!("发送失败: {e}"))?;
    if !body.is_empty() {
        stream.write_all(body).map_err(|e| format!("发送失败: {e}"))?;
    }

    let mut raw = Vec::with_capacity(2048);
    let mut buf = [0u8; 2048];
    let header_end = loop {
        let n = stream.read(&mut buf).map_err(|e| format!("读取失败: {e}"))?;
        if n == 0 {
            return Err("空响应".into());
        }
        raw.extend_from_slice(&buf[..n]);
        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        if raw.len() > 32768 {
            return Err("响应头过大".into());
        }
    };
    let head = String::from_utf8_lossy(&raw[..header_end]);
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let mut location = String::new();
    // 保留全部 Set-Cookie（含 BIGipServerpool-icdc-cas2 等负载均衡粘滞 Cookie）：
    // 统一身份认证验证码与 lt 绑定到后端节点，只发 JSESSIONID 可能被调度到另一节点而校验失败
    let mut cookies: Vec<(String, String)> = Vec::new();
    let mut chunked = false;
    let mut content_length: Option<usize> = None;
    for line in lines {
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("location:") {
            location = line[10..].trim().to_string();
        } else if lower.starts_with("set-cookie:") {
            if let Some(v) = line[11..].split(';').next() {
                let kv = v.trim();
                if let Some((k, _)) = kv.split_once('=') {
                    let k = k.trim().to_string();
                    cookies.retain(|(key, _)| !key.eq_ignore_ascii_case(&k));
                    cookies.push((k, kv.to_string()));
                }
            }
        } else if lower.contains("transfer-encoding: chunked") {
            chunked = true;
        } else if let Some(v) = lower.strip_prefix("content-length:") {
            content_length = v.trim().parse().ok();
        }
    }

    let mut data = raw[header_end..].to_vec();
    if max_body > 0 {
        let limit = content_length.map(|n| n.min(max_body)).unwrap_or(max_body);
        let deadline = Instant::now() + timeout;
        while data.len() < limit {
            if Instant::now() >= deadline {
                if strict_body {
                    return Err(format!("响应体读取超时（已收 {}/{limit} 字节）", data.len()));
                }
                break;
            }
            match stream.read(&mut buf) {
                Ok(0) => {
                    // 声明了 Content-Length 却提前结束：JSON API 绝不能把半包交给解析层；
                    // 门户 HTML/探测允许返回已收到的部分内容（queryString 往往在前几 KB）
                    if strict_body && content_length.is_some() {
                        return Err(format!("响应体不完整（已收 {}/{limit} 字节）", data.len()));
                    }
                    break;
                }
                Ok(n) => data.extend_from_slice(&buf[..n.min(limit - data.len())]),
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    if strict_body {
                        return Err(format!("响应体读取超时（已收 {}/{limit} 字节）", data.len()));
                    }
                    break;
                }
                Err(_) => {
                    if strict_body && content_length.is_some() {
                        return Err(format!("响应体读取失败（已收 {}/{limit} 字节）", data.len()));
                    }
                    break;
                }
            }
        }
        if chunked {
            data = decode_chunked(&data);
        }
        if data.len() > max_body {
            data.truncate(max_body);
        }
    }
    let cookie = cookies
        .into_iter()
        .map(|(_, v)| v)
        .collect::<Vec<_>>()
        .join("; ");
    Ok(HttpResp { status, location, cookie, body: data })
}

/// 绑定物理 Wi-Fi 时直连公共 DNS，避免系统解析器把域名指向 VPN 的 DNS（含 fake-ip）。
/// 但公共 DNS 只有公网记录：校内域名（如 myself.hust.edu.cn）在公网解析到 210.42.109.4:8080（不可达），
/// 只有绑定接口上的系统解析器（校园 DNS）才能拿到内网地址（192.168.240.27）。
/// 因此先并入系统解析结果（过滤 VPN fake-ip 198.18.0.0/15），再追加公共 DNS 结果作为备选；
/// 全部为空时回退系统解析，保证普通网络下行为不变。
fn resolve_ips(host: &str, bound_if: u32, timeout: Duration) -> Result<Vec<IpAddr>, String> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Ok(vec![ip]);
    }
    if bound_if != 0 {
        let mut ips: Vec<IpAddr> = Vec::new();
        if let Ok(it) = (host, 0).to_socket_addrs() {
            for ip in it.map(|a| a.ip()) {
                let fake_v4 = matches!(ip, IpAddr::V4(v4) if v4.octets()[0] == 198 && (v4.octets()[1] & 0xfe) == 18);
                if !fake_v4 && !ips.contains(&ip) {
                    ips.push(ip);
                }
            }
        }
        if let Ok(public) = dns_query_bound(host, bound_if, timeout) {
            for ip in public {
                if !ips.contains(&ip) {
                    ips.push(ip);
                }
            }
        }
        if !ips.is_empty() {
            return Ok(ips);
        }
    }
    (host, 0)
        .to_socket_addrs()
        .map(|it| it.map(|a| a.ip()).collect())
        .map_err(|e| format!("DNS 失败: {e}"))
}

#[cfg(target_os = "ios")]
const BOUND_DNS: &[&str] = &["223.5.5.5:53", "119.29.29.29:53", "8.8.8.8:53", "1.1.1.1:53"];

#[cfg(any(target_os = "ios", test))]
fn build_dns_query(host: &str) -> Vec<u8> {
    let mut q = Vec::with_capacity(host.len() + 18);
    q.extend_from_slice(&[0x12, 0x34, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]);
    for label in host.trim_end_matches('.').split('.') {
        let bytes = label.as_bytes();
        let len = bytes.len().min(63);
        q.push(len as u8);
        q.extend_from_slice(&bytes[..len]);
    }
    q.push(0);
    q.extend_from_slice(&[0x00, 0x01, 0x00, 0x01]);
    q
}

#[cfg(any(target_os = "ios", test))]
fn skip_dns_name(resp: &[u8], pos: usize) -> Result<usize, String> {
    let mut cursor = pos;
    let mut jumps = 0;
    loop {
        if cursor >= resp.len() {
            return Err("DNS 名称越界".into());
        }
        let len = resp[cursor];
        if len == 0 {
            return Ok(if jumps == 0 { cursor + 1 } else { pos + 2 });
        }
        if len & 0xC0 == 0xC0 {
            if cursor + 1 >= resp.len() {
                return Err("DNS 压缩指针越界".into());
            }
            let ptr = (((len & 0x3F) as usize) << 8) | (resp[cursor + 1] as usize);
            if ptr >= resp.len() {
                return Err("DNS 压缩指针无效".into());
            }
            jumps += 1;
            if jumps > 16 {
                return Err("DNS 名称循环".into());
            }
            // 首次遇到指针：指针本身占 2 字节，后续字段紧跟其后；跳转目标仅用于校验
            if cursor == pos {
                return Ok(pos + 2);
            }
            cursor = ptr;
        } else if len & 0xC0 == 0 {
            cursor += 1 + len as usize;
            if cursor > resp.len() {
                return Err("DNS 标签越界".into());
            }
        } else {
            return Err("DNS 标签格式无效".into());
        }
    }
}

#[cfg(any(target_os = "ios", test))]
fn parse_dns_a(resp: &[u8]) -> Result<Vec<IpAddr>, String> {
    use std::net::Ipv4Addr;
    if resp.len() < 12 {
        return Err("DNS 响应过短".into());
    }
    let qd = u16::from_be_bytes([resp[4], resp[5]]) as usize;
    let an = u16::from_be_bytes([resp[6], resp[7]]) as usize;
    let mut pos = 12;
    for _ in 0..qd {
        pos = skip_dns_name(resp, pos)?;
        if pos + 4 > resp.len() {
            return Err("DNS 问题区截断".into());
        }
        pos += 4;
    }
    let mut ips = Vec::new();
    for _ in 0..an {
        pos = skip_dns_name(resp, pos)?;
        if pos + 10 > resp.len() {
            return Err("DNS 答案区截断".into());
        }
        let rtype = u16::from_be_bytes([resp[pos], resp[pos + 1]]);
        let rclass = u16::from_be_bytes([resp[pos + 2], resp[pos + 3]]);
        let rdlen = u16::from_be_bytes([resp[pos + 8], resp[pos + 9]]) as usize;
        pos += 10;
        if pos + rdlen > resp.len() {
            return Err("DNS 记录截断".into());
        }
        if rtype == 1 && rclass == 1 && rdlen == 4 {
            ips.push(IpAddr::V4(Ipv4Addr::new(
                resp[pos],
                resp[pos + 1],
                resp[pos + 2],
                resp[pos + 3],
            )));
        }
        pos += rdlen;
    }
    Ok(ips)
}

#[cfg(target_os = "ios")]
fn set_socket_bound_if(fd: libc::c_int, bound_if: u32) -> bool {
    let idx = bound_if as libc::c_int;
    unsafe {
        libc::setsockopt(
            fd,
            libc::IPPROTO_IP,
            libc::IP_BOUND_IF,
            &idx as *const _ as *const libc::c_void,
            std::mem::size_of::<libc::c_int>() as libc::socklen_t,
        ) == 0
    }
}

fn dns_query_bound(host: &str, bound_if: u32, timeout: Duration) -> Result<Vec<IpAddr>, String> {
    #[cfg(target_os = "ios")]
    {
        use std::os::unix::io::{AsRawFd, FromRawFd};
        let query = build_dns_query(host);
        let mut last_err = String::new();
        for dns in BOUND_DNS {
            let result = (|| -> Result<Vec<IpAddr>, String> {
                let addr: SocketAddr = dns.parse().map_err(|_| "DNS 地址无效".to_string())?;
                let fd = unsafe { libc::socket(libc::AF_INET, libc::SOCK_DGRAM, 0) };
                if fd < 0 {
                    return Err("创建 UDP socket 失败".into());
                }
                let sock = unsafe { std::net::UdpSocket::from_raw_fd(fd) };
                if !set_socket_bound_if(sock.as_raw_fd(), bound_if) {
                    return Err("绑定物理 Wi-Fi 接口失败".into());
                }
                sock.set_read_timeout(Some(timeout)).map_err(|e| e.to_string())?;
                sock.send_to(&query, addr).map_err(|e| e.to_string())?;
                let mut buf = [0u8; 2048];
                let (n, _) = sock.recv_from(&mut buf).map_err(|e| e.to_string())?;
                parse_dns_a(&buf[..n])
            })();
            match result {
                Ok(ips) if !ips.is_empty() => return Ok(ips),
                Ok(_) => last_err = "DNS 无 A 记录".into(),
                Err(e) => last_err = e,
            }
        }
        Err(last_err)
    }
    #[cfg(not(target_os = "ios"))]
    {
        let _ = (host, bound_if, timeout);
        Err("直连 DNS 仅 iOS 启用".into())
    }
}

#[cfg(target_os = "ios")]
fn connect_bound(addr: &SocketAddr, timeout: Duration, bound_if: u32) -> Result<TcpStream, String> {
    use std::os::unix::io::FromRawFd;
    if bound_if == 0 || !addr.is_ipv4() {
        return TcpStream::connect_timeout(addr, timeout).map_err(|e| format!("连接失败: {e}"));
    }
    unsafe {
        let fd = libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0);
        if fd < 0 {
            return Err("创建 TCP socket 失败".into());
        }
        if !set_socket_bound_if(fd, bound_if) {
            libc::close(fd);
            return Err("绑定物理 Wi-Fi 接口失败".into());
        }
        let flags = libc::fcntl(fd, libc::F_GETFL, 0);
        if flags < 0 || libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) < 0 {
            libc::close(fd);
            return Err("设置非阻塞失败".into());
        }
        let sa = libc::sockaddr_in {
            sin_len: std::mem::size_of::<libc::sockaddr_in>() as u8,
            sin_family: libc::AF_INET as u8,
            sin_port: addr.port().to_be(),
            sin_addr: libc::in_addr {
                s_addr: match addr.ip() {
                    IpAddr::V4(v4) => u32::from(v4).to_be(),
                    _ => 0,
                },
            },
            sin_zero: [0; 8],
        };
        let rc = libc::connect(
            fd,
            &sa as *const _ as *const libc::sockaddr,
            std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t,
        );
        if rc != 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() != Some(libc::EINPROGRESS) {
                libc::close(fd);
                return Err(format!("连接失败: {err}"));
            }
            let mut pfd = libc::pollfd { fd, events: libc::POLLOUT, revents: 0 };
            let ms = timeout.as_millis().min(i32::MAX as u128) as i32;
            let n = libc::poll(&mut pfd, 1, ms);
            if n <= 0 {
                let reason = if n == 0 {
                    "连接超时".to_string()
                } else {
                    format!("连接失败: {}", std::io::Error::last_os_error())
                };
                libc::close(fd);
                return Err(reason);
            }
            let mut so_err: libc::c_int = 0;
            let mut len = std::mem::size_of::<libc::c_int>() as libc::socklen_t;
            let check = libc::getsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_ERROR,
                &mut so_err as *mut _ as *mut libc::c_void,
                &mut len,
            );
            if check != 0 || so_err != 0 {
                libc::close(fd);
                return Err(format!(
                    "连接失败: {}",
                    std::io::Error::from_raw_os_error(if check != 0 {
                        std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
                    } else {
                        so_err
                    })
                ));
            }
        }
        if libc::fcntl(fd, libc::F_SETFL, flags) < 0 {
            libc::close(fd);
            return Err("恢复阻塞模式失败".into());
        }
        let stream = TcpStream::from_raw_fd(fd);
        stream.set_read_timeout(Some(timeout)).ok();
        stream.set_write_timeout(Some(timeout)).ok();
        Ok(stream)
    }
}

#[cfg(not(target_os = "ios"))]
fn connect_bound(
    addr: &SocketAddr,
    timeout: Duration,
    _bound_if: u32,
) -> Result<TcpStream, String> {
    TcpStream::connect_timeout(addr, timeout).map_err(|e| format!("连接失败: {e}"))
}

fn decode_chunked(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < input.len() {
        let line_end = match input[pos..].windows(2).position(|w| w == b"\r\n") {
            Some(i) => pos + i,
            None => break,
        };
        let size_str = String::from_utf8_lossy(&input[pos..line_end]);
        let size = match usize::from_str_radix(size_str.trim().split(';').next().unwrap_or(""), 16) {
            Ok(n) => n,
            Err(_) => break,
        };
        pos = line_end + 2;
        if size == 0 {
            break;
        }
        if pos + size > input.len() {
            out.extend_from_slice(&input[pos..]);
            break;
        }
        out.extend_from_slice(&input[pos..pos + size]);
        pos += size + 2;
    }
    out
}

pub fn enc_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn dq(s: &str) -> String {
    enc_component(&enc_component(s))
}

pub fn query_from_url(url: &str) -> String {
    let q = match url.split_once('?') {
        Some((_, rest)) => rest.split('#').next().unwrap_or(""),
        None => "",
    };
    if q.contains("wlanuserip=") || q.contains("nasip=") {
        q.to_string()
    } else {
        String::new()
    }
}

/// 门户拦截页可能返回 200 HTML/JS 而非 302 Location；从正文中提取 queryString
pub fn query_from_body(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    for marker in ["wlanuserip=", "nasip="] {
        if let Some(pos) = text.find(marker) {
            let tail = &text[pos..];
            let end = tail
                .find(|c: char| {
                    c == '"' || c == '\'' || c == '<' || c == '>' || c == '\\' || c.is_whitespace()
                })
                .unwrap_or(tail.len());
            let mut q = tail[..end].replace("&amp;", "&");
            while let Some(last) = q.chars().last() {
                if matches!(last, ')' | ']' | '}' | ';' | ',' | '&') {
                    q.pop();
                } else {
                    break;
                }
            }
            if q.contains("wlanuserip=") || q.contains("nasip=") {
                return q;
            }
        }
    }
    String::new()
}

pub fn param_from_query(query: &str, key: &str) -> String {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return v.to_string();
            }
        }
    }
    String::new()
}

/// 复刻门户 security.js 的 RSAUtils.encryptedString（无 PKCS#1 填充）
pub fn rsa_encrypt(plain: &str, exp_hex: &str, mod_hex: &str) -> Result<String, String> {
    let n = BigUint::parse_bytes(mod_hex.as_bytes(), 16)
        .ok_or_else(|| "公钥模数无效".to_string())?;
    let e = BigUint::parse_bytes(exp_hex.as_bytes(), 16)
        .ok_or_else(|| "公钥指数无效".to_string())?;
    let chunk_size = 2 * ((((n.bits() + 15) / 16) as usize).saturating_sub(1));
    if chunk_size == 0 {
        return Err("公钥长度异常".into());
    }
    let chars: Vec<u16> = plain.encode_utf16().collect();
    let mut blocks = Vec::new();
    for chunk in chars.chunks(chunk_size) {
        let mut padded = chunk.to_vec();
        padded.resize(chunk_size, 0);
        let bytes: Vec<u8> = padded.iter().rev().map(|&c| c as u8).collect();
        let m = BigUint::from_bytes_be(&bytes);
        let c = m.modpow(&e, &n);
        let width = (((c.bits() + 15) / 16) * 4) as usize;
        blocks.push(format!("{:0width$x}", c, width = width));
    }
    Ok(blocks.join(" "))
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

/// 一次轻量探测：返回 (状态, 门户 queryString, 描述)。
/// 只访问外部连通性探测目标，绝不访问学校门户/自助服务接口：
/// 因此断网或不在校园网时不会对门户产生任何请求。
pub fn probe(cfg: &Config) -> (NetStatus, String, String) {
    let timeout = Duration::from_secs(cfg.timeout_sec);
    let marker = cfg.online_marker.trim().to_ascii_lowercase();
    let here = local_ip();
    let mut empty_portal_detail = String::new();
    for target in &cfg.check_targets {
        if let Ok(resp) = http_req_lenient(target, "GET", &[], &[], timeout, 4096) {
            let body_lower = String::from_utf8_lossy(&resp.body).to_ascii_lowercase();
            let loc_lower = resp.location.to_ascii_lowercase();
            let mut q = query_from_text(&resp.location);
            if q.is_empty() {
                q = query_from_text(&String::from_utf8_lossy(&resp.body));
            }
            if !q.is_empty() && !query_is_for_here(&q, &here) {
                q.clear();
            }
            let is_portal = !q.is_empty()
                || loc_lower.contains("eportal")
                || body_lower.contains("eportal")
                || contains_bytes(&resp.body, "上网认证".as_bytes());
            if is_portal {
                if !q.is_empty() {
                    return (NetStatus::Portal, q, "被认证门户拦截".into());
                }
                if empty_portal_detail.is_empty() {
                    empty_portal_detail =
                        "被认证门户拦截（未从响应中取得认证参数）".into();
                }
                continue;
            }
            if resp.status == 200 {
                let target_lower = target.to_ascii_lowercase();
                let requires_marker = !marker.is_empty()
                    && (target_lower.contains("connecttest") || target_lower.contains("msft"));
                if !requires_marker || body_lower.contains(&marker) {
                    return (NetStatus::Online, String::new(), format!("出口正常 · {target}"));
                }
            }
        }
    }
    if !empty_portal_detail.is_empty() {
        // 再试几个常见的 HTTP 强制门户探测地址（均为外部公共地址，不触碰学校门户）
        for target in [
            "http://1.1.1.1/",
            "http://captive.apple.com/hotspot-detect.html",
            "http://connectivitycheck.gstatic.com/generate_204",
            "http://www.google.com/",
        ] {
            if let Ok(resp) = http_req_lenient(target, "GET", &[], &[], timeout, 4096) {
                let mut q = query_from_text(&resp.location);
                if q.is_empty() {
                    q = query_from_text(&String::from_utf8_lossy(&resp.body));
                }
                if !q.is_empty() && query_is_for_here(&q, &here) {
                    return (NetStatus::Portal, q, "被认证门户拦截".into());
                }
            }
        }
        return (NetStatus::Portal, String::new(), empty_portal_detail);
    }
    // 外网目标全部失败时直接判定链路不可达；不再兜底请求学校门户 index.jsp。
    (NetStatus::LinkDown, String::new(), "链路不可达（仅外部探测失败，未访问学校门户）".into())
}

/// 会话状态与网络出口状态分离：online 只代表外网可达，不代表本机已认证/已拿到用户信息
pub fn session_view(status_key: &str, has_account: bool) -> (&'static str, &'static str) {
    match status_key {
        "online" if has_account => ("valid", "有效"),
        "online" => ("unknown", "未确认（未获取到用户信息）"),
        "portal" => ("expired", "需要重新认证"),
        "linkdown" => ("unknown", "不可达"),
        _ => ("unknown", "待探测"),
    }
}

/// 认证失败文案去重，避免门户原文「认证失败」被拼成「认证失败：认证失败」
pub fn auth_failure_text(err: &str) -> String {
    let msg = err.trim();
    if msg.is_empty() {
        return "认证失败".into();
    }
    if msg.contains("设备未注册") {
        return "当前设备已在线，网关不再下发门户认证参数（无参数访问门户会提示「设备未注册」）；无需重复认证，可直接刷新在线信息或使用自助服务".into();
    }
    if msg.starts_with("认证失败") || msg.starts_with("认证被拒绝") {
        msg.to_string()
    } else {
        format!("认证失败：{msg}")
    }
}

/// 从门户 queryString 中提取 wlanuserip，用于判断历史参数是否仍属于当前在线设备
fn query_param(qs: &str, key: &str) -> String {
    let prefix = format!("{key}=");
    for part in qs.split('&') {
        if let Some(v) = part.strip_prefix(&prefix) {
            return v.split('&').next().unwrap_or(v).to_string();
        }
    }
    String::new()
}

fn json_str(v: &serde_json::Value, key: &str) -> String {
    v.get(key)
        .and_then(|x| x.as_str())
        .map(|s| s.to_string())
        .unwrap_or_default()
}

/// 主动向门户索取当前设备的 queryString（wlanuserip/mac/nasip 等）。
/// probe 没拿到参数、或已在线但未建立本账号会话时作为兜底；全部失败才回退同门户记住的参数。
fn percent_decode_lossy(s: &str) -> String {
    fn hex(b: u8) -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// 从任意文本（302 Location、HTML/JS 正文、甚至已 URL 编码的跳转参数）里提取门户认证 queryString。
/// 部分入口会把原始门户地址作为参数再次编码（如 `index.jsp?redirect=...%3Fwlanuserip%3D...`），
/// 因此先按原文匹配，再逐层 URL 解码后匹配。
pub fn query_from_text(source: &str) -> String {
    let mut cur = source.to_string();
    for _ in 0..3 {
        let q = query_from_body(cur.as_bytes());
        if !q.is_empty() {
            return q;
        }
        let q = query_from_url(&cur);
        if !q.is_empty() {
            return q;
        }
        let decoded = percent_decode_lossy(&cur);
        if decoded == cur {
            break;
        }
        cur = decoded;
    }
    String::new()
}

/// 判断门户 queryString 是否可能属于本机：
/// 真实门户的 wlanuserip 是网关加密令牌（hex），无法与明文 IP 比较；
/// 仅当它本身是明文 IPv4 时才校验是否等于本机 IP，避免把 VPN/其他设备的明文参数误用于本机登录。
pub fn query_is_for_here(q: &str, here: &str) -> bool {
    if q.is_empty() {
        return false;
    }
    if !q.contains("wlanuserip=") && !q.contains("nasip=") {
        return false;
    }
    let raw_ip = percent_decode_lossy(&query_param(q, "wlanuserip"));
    let plain_ip = raw_ip.parse::<std::net::Ipv4Addr>().is_ok();
    !(plain_ip && !here.is_empty() && raw_ip != here)
}

pub fn fetch_portal_query(cfg: &Config) -> String {
    let timeout = Duration::from_secs(cfg.timeout_sec.min(2));
    let base = cfg.portal_base.trim_end_matches('/').to_string() + "/";
    let here = local_ip();
    // 1) 门户本地入口：redirectortosuccess.jsp 在未建立网页会话时也会 302 回登录页并带上网关参数
    //    （如 index.jsp?wlanuserip=...&nasip=...），这是已在线但门户无 userIndex 时最可靠的参数来源；
    // 2) 外部 HTTP 探测目标：若 Wi‑Fi 实际未认证、只是 VPN 让外网看起来正常，网关会在此返回带参跳转。
    //    优先使用 IP 字面量：开启全局 VPN 时系统 DNS 常返回 fake-ip（198.18.0.0/15），
    //    按域名请求可能连到假地址；1.1.1.1 无需 DNS，未认证时会被网关拦截并返回带参跳转。
    let mut urls = vec![
        format!("{base}redirectortosuccess.jsp"),
        format!("{base}index.jsp"),
        base.clone(),
        "http://1.1.1.1/".into(),
        "http://www.msftconnecttest.com/connecttest.txt".into(),
        "http://www.baidu.com/".into(),
        "http://captive.apple.com/hotspot-detect.html".into(),
    ];
    let mut diag: Vec<String> = Vec::new();
    let mut found = String::new();
    for url in urls.drain(..) {
        let pb = cfg.portal_base.trim_end_matches('/');
        let pb = pb.split("://").nth(1).unwrap_or(pb);
        let label = url
            .split("://")
            .nth(1)
            .unwrap_or(&url)
            .trim_start_matches(pb)
            .trim_start_matches('/')
            .to_string();
        let label = if label.is_empty() { "portal/".to_string() } else { label };
        match http_req_lenient(&url, "GET", &[], &[], timeout, 8192) {
            Ok(resp) => {
                let q = query_from_text(&resp.location);
                if !q.is_empty() && query_is_for_here(&q, &here) {
                    diag.push(format!("{label}→HTTP {} 已带参数", resp.status));
                    found = q;
                    break;
                }
                let body_text = String::from_utf8_lossy(&resp.body);
                let q = query_from_text(&body_text);
                if !q.is_empty() && query_is_for_here(&q, &here) {
                    diag.push(format!("{label}→HTTP {} 正文已带参数", resp.status));
                    found = q;
                    break;
                }
                if resp.location.trim().is_empty() {
                    diag.push(format!("{label}→HTTP {}（无跳转）", resp.status));
                } else {
                    diag.push(format!(
                        "{label}→HTTP {}（{}）",
                        resp.status,
                        describe_portal_location(&resp.location)
                    ));
                }
            }
            Err(e) => diag.push(format!("{label}→失败({e})")),
        }
    }
    let joined: String = diag.join("；");
    let joined: String = joined.chars().take(560).collect();
    if let Ok(mut g) = LAST_FETCH_DIAG.lock() {
        *g = joined;
    }
    if !found.is_empty() {
        return found;
    }
    let saved = query_from_text(&cfg.portal_url);
    if !saved.is_empty() && query_is_for_here(&saved, &here) {
        saved
    } else {
        String::new()
    }
}

/// 取消当前账号在本机 MAC 上的无感认证（MAB）绑定。
/// 门户成功页的“取消无感认证”调用同一接口 `cancelMacWithUserNameAndMac`，只需 userId 与 usermac；
/// 设备通过无感认证在线时门户不会建立网页会话，重连也不会被网关拦截，因此先解除本机无感绑定，
/// 再让网关重新拦截并走 web-portal 认证以取回真实会话。不存在绑定时接口返回“取消无感认证失败”，无副作用。
pub fn cancel_mab_binding(cfg: &Config, mac: &str) -> Result<String, String> {
    let user = cfg.username.trim();
    let mac_clean: String = mac.chars().filter(|c| c.is_ascii_hexdigit()).collect::<String>();
    if user.is_empty() {
        return Err("未配置学号，无法取消无感认证".into());
    }
    if mac_clean.len() != 12 {
        return Err("未获取到本机 Wi‑Fi MAC".into());
    }
    let url = format!(
        "{}InterFace.do?method=cancelMacWithUserNameAndMac",
        cfg.portal_base.trim_end_matches('/').to_string() + "/"
    );
    let body = format!("userId={}&usermac={}", dq(user), dq(&mac_clean));
    let timeout = Duration::from_secs(cfg.timeout_sec.max(2));
    let resp = http_req(
        &url,
        "POST",
        body.as_bytes(),
        &[
            ("Content-Type", "application/x-www-form-urlencoded; charset=UTF-8"),
            ("Referer", &url),
        ],
        timeout,
        16384,
    )?;
    let v = parse_json_body(&resp, "cancelMacWithUserNameAndMac")?;
    Ok(json_str(&v, "message"))
}

fn current_user_index() -> String {
    LAST_USER_INDEX
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .map(|(u, _)| u)
        .unwrap_or_default()
}

fn clear_user_index() {
    if let Ok(mut g) = LAST_USER_INDEX.lock() {
        *g = None;
    }
    let _ = std::fs::remove_file(user_index_cache_path());
}

fn is_online_user_conflict(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    msg.contains("当前已存在在线用户")
        || msg.contains("已存在在线用户")
        || msg.contains("在线用户已存在")
        || msg.contains("已经在线")
        || msg.contains("已在线")
        || msg.contains("在线用户")
        || lower.contains("already online")
        || lower.contains("online user")
}

/// 主动注销当前设备的门户网页会话，用于“已登录状态下切换账号”：
/// 门户会以「当前已存在在线用户」拒绝同一终端重新登录另一个账号，
/// 此时先带 userIndex 调 InterFace.do?method=logout 释放会话，再重新认证即可替换在线账号。
pub fn portal_logout(cfg: &Config) -> Result<String, String> {
    let base = cfg.portal_base.trim_end_matches('/').to_string() + "/";
    let timeout = Duration::from_secs(cfg.timeout_sec.max(2));
    let mut ui = current_user_index();
    if ui.is_empty() {
        if let Ok((found, _)) = get_online_info(cfg) {
            if !found.is_empty() {
                ui = found;
            }
        }
    }
    let url = format!("{base}InterFace.do?method=logout");
    let mut attempts: Vec<(String, String, Option<String>)> = Vec::new();
    if !ui.is_empty() {
        attempts.push((
            format!("{base}success.jsp?userIndex={ui}"),
            url.clone(),
            Some(format!("userIndex={}", dq(&ui))),
        ));
        attempts.push((
            format!("{base}success.jsp?userIndex={ui}"),
            url.clone(),
            Some(format!("userIndex={}&queryString=", dq(&ui))),
        ));
        attempts.push((
            format!("{base}success.jsp?userIndex={ui}"),
            format!("{url}&userIndex={}", dq(&ui)),
            None,
        ));
    } else {
        attempts.push((format!("{base}index.jsp"), url.clone(), Some(String::new())));
        attempts.push((format!("{base}index.jsp"), url.clone(), None));
    }
    let mut last = String::new();
    for (referer, endpoint, body) in attempts {
        let resp = match body.as_deref() {
            Some(b) => http_req(
                &endpoint,
                "POST",
                b.as_bytes(),
                &[
                    ("Content-Type", "application/x-www-form-urlencoded; charset=UTF-8"),
                    ("Referer", &referer),
                ],
                timeout,
                4096,
            ),
            None => http_req(&endpoint, "GET", &[], &[("Referer", &referer)], timeout, 4096),
        };
        match resp {
            Ok(r) => {
                let text = String::from_utf8_lossy(&r.body).to_string();
                let ok = text.to_ascii_lowercase().contains("\"success\"")
                    || text.contains("成功")
                    || text.contains("已下线")
                    || text.contains("已注销")
                    || text.contains("已经下线")
                    || text.contains("未在线")
                    || text.contains("不存在");
                if ok {
                    clear_user_index();
                    return Ok("已注销当前在线会话".into());
                }
                last = text.chars().filter(|c| !c.is_control()).take(120).collect();
            }
            Err(e) => last = e,
        }
    }
    Err(if last.is_empty() {
        "门户未返回注销结果".into()
    } else {
        format!("门户注销失败：{last}")
    })
}

fn login_post(cfg: &Config, qs: &str, timeout: Duration) -> Result<serde_json::Value, String> {
    let base = cfg.portal_base.trim_end_matches('/').to_string() + "/";
    let index_url = format!("{base}index.jsp?{qs}");
    let index_resp = http_req(&index_url, "GET", &[], &[], timeout, 256)?;
    let pi_body = format!("queryString={}", dq(qs));
    let pi = http_req(
        &format!("{base}InterFace.do?method=pageInfo"),
        "POST",
        pi_body.as_bytes(),
        &[
            ("Content-Type", "application/x-www-form-urlencoded; charset=UTF-8"),
            ("Referer", &index_url),
            ("Cookie", &index_resp.cookie),
        ],
        timeout,
        16384,
    )?;
    let pi_json = parse_json_body(&pi, "pageInfo")?;
    let enc = json_str(&pi_json, "passwordEncrypt").eq_ignore_ascii_case("true");
    let password = if enc {
        let mac = param_from_query(qs, "mac");
        let mac = if mac.is_empty() { "111111111".to_string() } else { mac };
        let raw = format!("{}>{}", cfg.password, mac);
        let reversed: String = raw.chars().rev().collect();
        rsa_encrypt(
            &reversed,
            &json_str(&pi_json, "publicKeyExponent"),
            &json_str(&pi_json, "publicKeyModulus"),
        )?
    } else {
        cfg.password.clone()
    };
    let service = json_str(&pi_json, "service");

    let body = [
        ("userId", dq(&cfg.username)),
        ("password", dq(&password)),
        ("service", dq(&service)),
        ("queryString", dq(qs)),
        ("operatorPwd", String::new()),
        ("operatorUserId", String::new()),
        ("validcode", String::new()),
        ("passwordEncrypt", dq(if enc { "true" } else { "false" })),
    ]
    .iter()
    .map(|(k, v)| format!("{k}={v}"))
    .collect::<Vec<_>>()
    .join("&");

    let resp = http_req(
        &format!("{base}InterFace.do?method=login"),
        "POST",
        body.as_bytes(),
        &[
            ("Content-Type", "application/x-www-form-urlencoded; charset=UTF-8"),
            ("Referer", &index_url),
            ("Cookie", &index_resp.cookie),
        ],
        timeout,
        16384,
    )?;
    parse_json_body(&resp, "登录响应")
}

pub fn login(cfg: &Config, query_string: &str) -> Result<String, String> {
    let mut qs = if query_string.is_empty() {
        fetch_portal_query(cfg)
    } else {
        query_string.to_string()
    };
    if qs.is_empty() {
        return Err("未获取到认证参数 queryString：请确认已连接校园网 Wi‑Fi 并等待门户重定向".into());
    }
    let timeout = Duration::from_secs(cfg.timeout_sec);
    let mut logout_tried = false;
    loop {
        let res = match login_post(cfg, &qs, timeout) {
            Ok(res) => res,
            Err(e) if !logout_tried && is_online_user_conflict(&e) => {
                logout_tried = true;
                if portal_logout(cfg).is_ok() {
                    let fresh = fetch_portal_query(cfg);
                    if !fresh.is_empty() {
                        qs = fresh;
                    }
                    continue;
                }
                return Err(e);
            }
            Err(e) => return Err(e),
        };
        if json_str(&res, "result").eq_ignore_ascii_case("success") {
            // 登录成功响应会带回本次认证的 userIndex，记住它用于后续免重登刷新会话信息
            let ui = json_str(&res, "userIndex");
            if !ui.is_empty() {
                remember_user_index(&ui);
            }
            let msg = json_str(&res, "message");
            return Ok(if msg.is_empty() { "认证成功".into() } else { msg });
        }
        let msg = json_str(&res, "message");
        if !logout_tried && is_online_user_conflict(&msg) {
            logout_tried = true;
            if portal_logout(cfg).is_ok() {
                let fresh = fetch_portal_query(cfg);
                if !fresh.is_empty() {
                    qs = fresh;
                }
                continue;
            }
        }
        return Err(if msg.is_empty() { "认证被拒绝".into() } else { msg });
    }
}

/// 当前在线账号的元信息（来自门户 getOnlineUserInfo）
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AccountInfo {
    pub user_name: String,
    pub user_id: String,
    pub user_group: String,
    pub user_package: String,
    pub account_fee: String,
    pub max_leaving_time: String,
    pub user_ip: String,
    pub user_mac: String,
    pub login_type: String,
    pub ssid: String,
    pub ap_mac: String,
    pub vlan_id: String,
    pub portal_ip: String,
    pub welcome_tip: String,
    pub user_url: String,
    pub mab_allowed: String,
    pub mab_max_count: String,
    /// 门户随会话直接下发的设备清单（当前在线会话 + mabInfo 无感认证设备），无需自助服务登录
    pub portal_devices: Vec<OnlineDevice>,
    /// 门户签发的自助服务单点登录地址（如有效可用于免密进入设备管理页）
    pub self_url: String,
    /// maxLeavingTime 解析出的剩余秒数，供移动端做倒计时动画
    pub max_leaving_secs: u64,
    /// 门户下发的同账号/设备相关事件，例如"另一台同用户名设备被抢占下线"
    pub events: Vec<String>,
    /// 计费与到期信息是否已由 RADIUS 同步完成
    pub synced: bool,
}

/// 解析门户 `maxLeavingTime`，例如 "61 天 23 小时 17 分钟 53 秒"
pub fn parse_max_leaving_secs(text: &str) -> u64 {
    let mut total = 0u64;
    let mut num = 0u64;
    let mut has_num = false;
    for ch in text.chars() {
        if ch.is_ascii_digit() {
            num = num.saturating_mul(10).saturating_add((ch as u8 - b'0') as u64);
            has_num = true;
        } else if has_num {
            let mult = match ch {
                '天' => 86_400,
                '小' => 3_600,
                '分' => 60,
                '秒' => 1,
                _ => 0,
            };
            if mult > 0 {
                total = total.saturating_add(num.saturating_mul(mult));
                num = 0;
                has_num = false;
            }
        }
    }
    // "小时"/"分钟" 的第二字不携带数字，此处只按首个汉字单位结算
    total
}

/// 解析门户 `getOnlineUserInfo` 直接下发的 mabInfo（已登记的无感认证设备）+ 当前会话
pub fn parse_portal_devices(info: &serde_json::Value) -> Vec<OnlineDevice> {
    let mut out = Vec::new();
    let user_ip = json_str(info, "userIp");
    let user_mac = json_str(info, "userMac");
    let user_name = json_str(info, "userName");
    if !user_ip.is_empty() || !user_mac.is_empty() {
        out.push(OnlineDevice {
            name: if user_name.is_empty() { "当前设备".into() } else { user_name },
            identifier: if user_ip.is_empty() { user_mac.clone() } else { user_ip.clone() },
            mac: user_mac.to_uppercase(),
            time: "当前在线".into(),
            category: "在线会话".into(),
            kind: DeviceKind::Session,
            uuid: String::new(),
            kick_uuid: String::new(),
            nosense_uuid: String::new(),
            devicenameuuid: String::new(),
            devicetype: String::new(),
            systemtype: String::new(),
            user_ip,
            rename_mac: String::new(),
        });
    }
    let raw = json_str(info, "mabInfo");
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return out;
    };
    let Some(list) = parsed.as_array() else {
        return out;
    };
    for item in list {
        let mac = json_str(item, "userMac").to_uppercase();
        if mac.is_empty() {
            continue;
        }
        let sys = json_str(item, "systemType");
        let dtype = json_str(item, "deviceType");
        let label = json_str(item, "deviceName");
        let name = if !label.is_empty() {
            label
        } else if !sys.is_empty() && sys != "未知" {
            format!("{sys} 设备")
        } else if !dtype.is_empty() {
            format!("{dtype} 设备")
        } else {
            format!("设备 {}", mac.chars().rev().take(4).collect::<String>())
        };
        let uuid = json_str(item, "userMabInfoUuid");
        out.push(OnlineDevice {
            name,
            identifier: mac.clone(),
            mac,
            time: json_str(item, "createTime"),
            category: if dtype.is_empty() { "无感认证".into() } else { dtype },
            kind: DeviceKind::NoSense,
            uuid: uuid.clone(),
            kick_uuid: String::new(),
            nosense_uuid: uuid,
            devicenameuuid: String::new(),
            devicetype: String::new(),
            systemtype: sys,
            user_ip: String::new(),
            rename_mac: String::new(),
        });
    }
    out
}

/// 解析门户 JSON 响应；失败时携带状态码、字节数与正文预览，便于在移动端日志定位
fn parse_json_body(resp: &HttpResp, api: &str) -> Result<serde_json::Value, String> {
    let raw = resp
        .body
        .strip_prefix(&[0xEF, 0xBB, 0xBF])
        .unwrap_or(&resp.body);
    let text = String::from_utf8_lossy(raw).trim().to_string();
    serde_json::from_str(&text).map_err(|e| {
        let preview: String = text.chars().filter(|c| !c.is_control()).take(120).collect();
        let preview = if preview.is_empty() {
            "<空响应>".to_string()
        } else {
            preview
        };
        format!(
            "{api} 响应解析失败（HTTP {}，{} 字节，{e}：{preview}）",
            resp.status,
            resp.body.len()
        )
    })
}

fn post_json(url: &str, body: &str, timeout: Duration) -> Option<serde_json::Value> {
    http_req(
        url,
        "POST",
        body.as_bytes(),
        &[("Content-Type", "application/x-www-form-urlencoded; charset=UTF-8")],
        timeout,
        16384,
    )
    .ok()
    .and_then(|r| parse_json_body(&r, "门户接口").ok())
}

/// 门户通知分类：区分「本机被挤掉」与「本机登录挤掉另一台设备」
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EvictionSignal {
    None,
    SelfEvicted(String),
    OtherDeviceEvicted(String),
}

fn clean_notice(s: &str) -> String {
    let t: String = s
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    t.chars().take(180).collect()
}

/// 根据门户原文判断抢占方向；避免把「本机挤掉别人」误判成「本机被挤掉」
pub fn classify_notice(text: &str) -> EvictionSignal {
    let s = text.trim();
    if s.is_empty() {
        return EvictionSignal::None;
    }
    let self_markers = [
        "您的账号已在其他",
        "账号已在其他",
        "已在其他设备",
        "已在其他终端",
        "已在另一台",
        "被强制下线",
        "被迫下线",
        "被挤下线",
        "被踢下线",
        "被挤掉",
        "重复登录",
        "已被下线",
        "当前会话已被",
        "强制下线",
        "账号被抢占",
        "已被抢占",
        "同账号登录冲突",
        "同一账号只能",
        "用户已在线",
        "账号已在线",
        "登录人数已达上限",
        "在线数量已达上限",
    ];
    let other_prefix = ["另一台", "其他设备", "其他终端", "其他用户"];
    let other_action = ["被抢占下线", "被强制下线", "被踢下线", "被挤下线", "下线"];
    let is_other = other_prefix.iter().any(|k| s.contains(k))
        && other_action.iter().any(|k| s.contains(k));
    if is_other && !s.contains("您的账号") && !s.contains("本机") {
        return EvictionSignal::OtherDeviceEvicted(clean_notice(s));
    }
    if self_markers.iter().any(|k| s.contains(k))
        || (s.contains("被抢占下线") && !is_other)
    {
        return EvictionSignal::SelfEvicted(clean_notice(s));
    }
    EvictionSignal::None
}

fn notices_from_json(v: &serde_json::Value) -> Vec<String> {
    let mut out = Vec::new();
    let msg = json_str(v, "message");
    if !msg.is_empty() {
        out.push(msg);
    }
    let notify = json_str(v, "notify");
    if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&notify) {
        if let Some(list) = parsed.as_array() {
            for item in list {
                if let Some(s) = item.as_str() {
                    let t = s.trim();
                    if !t.is_empty() {
                        out.push(t.to_string());
                    }
                }
            }
        }
    }
    out
}

/// 断线后向门户索取一次抢占/下线证据（单次小响应，不触发登录）
pub fn disconnect_evidence(cfg: &Config, query_string: &str) -> (EvictionSignal, String) {
    let base = cfg.portal_base.trim_end_matches('/').to_string() + "/";
    let body = if query_string.is_empty() {
        "userIndex=".to_string()
    } else {
        format!("queryString={}", dq(query_string))
    };
    let Some(info) = post_json(
        &format!("{base}InterFace.do?method=getOnlineUserInfo"),
        &body,
        Duration::from_secs(cfg.timeout_sec.min(3)),
    ) else {
        return (EvictionSignal::None, String::new());
    };
    for notice in notices_from_json(&info) {
        match classify_notice(&notice) {
            EvictionSignal::SelfEvicted(text) => {
                return (EvictionSignal::SelfEvicted(text), clean_notice(&notice));
            }
            EvictionSignal::OtherDeviceEvicted(text) => {
                return (EvictionSignal::OtherDeviceEvicted(text), clean_notice(&notice));
            }
            EvictionSignal::None => {}
        }
    }
    (EvictionSignal::None, String::new())
}

/// 已在线时走门户官方成功页跳转：GET /eportal/redirectortosuccess.jsp → 302
/// success.jsp?userIndex=<hex>。这是门户网页在“已认证”状态下获取当前会话的正式入口，
/// 返回 (userIndex, 本次门户会话的 Cookie) 以及用于日志定位的简短诊断。
struct PortalSuccessProbe {
    pair: Option<(String, String)>,
    /// 成功页 302/正文里顺带携带的门户认证参数（例如未登录时重定向到 index.jsp?wlanuserip=...）
    query: String,
    diag: String,
}

fn brief_body_preview(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let mut out = String::new();
    for ch in text.chars() {
        if ch.is_control() || ch.is_whitespace() {
            if !out.ends_with(' ') {
                out.push(' ');
            }
        } else {
            out.push(ch);
        }
        if out.chars().count() >= 60 {
            break;
        }
    }
    out.trim().to_string()
}

/// 日志用 Location 摘要：只输出路径和查询参数名，不输出参数值与任何凭证/账号信息
fn describe_portal_location(loc: &str) -> String {
    if loc.trim().is_empty() {
        return "Location=空".to_string();
    }
    let before_query = loc.split(['?', '#']).next().unwrap_or(loc);
    let path = match before_query.find("://") {
        Some(i) => {
            let rest = &before_query[i + 3..];
            match rest.find('/') {
                Some(j) => &rest[j..],
                None => "/",
            }
        }
        None => before_query,
    };
    let path: String = path.chars().take(80).collect();
    let params = match loc.split_once('?') {
        Some((_, q)) => q
            .split('#')
            .next()
            .unwrap_or("")
            .split('&')
            .filter_map(|p| p.split('=').next())
            .map(|k| k.trim())
            .filter(|k| !k.is_empty())
            .take(16)
            .collect::<Vec<_>>()
            .join(","),
        None => String::new(),
    };
    format!("Location路径={path}；参数=[{params}]")
}

fn portal_success_probe(base: &str, timeout: Duration) -> PortalSuccessProbe {
    let resp = match http_req_lenient(
        &format!("{base}redirectortosuccess.jsp"),
        "GET",
        &[],
        &[],
        timeout,
        512,
    ) {
        Ok(r) => r,
        Err(e) => {
            return PortalSuccessProbe {
                pair: None,
                query: String::new(),
                diag: format!("成功页请求失败：{e}"),
            }
        }
    };
    let mut ui = String::new();
    let body_text = String::from_utf8_lossy(&resp.body).to_string();
    for source in [resp.location.as_str(), body_text.as_str()] {
        let v = extract_portal_user_index(source);
        if !v.is_empty() {
            ui = v;
            break;
        }
    }
    let mut query = query_from_text(&resp.location);
    if query.is_empty() {
        query = query_from_text(&body_text);
    }
    let here = local_ip();
    let query_ok = query_is_for_here(&query, &here);
    if !query_ok {
        query.clear();
    }
    if ui.is_empty() {
        let loc_desc = describe_portal_location(&resp.location);
        let preview = brief_body_preview(&resp.body);
        let preview = if preview.is_empty() { "<空>".to_string() } else { preview };
        let q_desc = if query_ok {
            let ip = param_from_query(&query, "wlanuserip");
            format!(
                "已从Location/正文取到认证参数(wlanuserip={})",
                if ip.is_empty() { "未知" } else { ip.as_str() }
            )
        } else {
            "未取到认证参数".to_string()
        };
        return PortalSuccessProbe {
            pair: None,
            query,
            diag: format!(
                "成功页 HTTP {} 未下发userIndex（{loc_desc}；{q_desc}；正文={preview}）",
                resp.status
            ),
        };
    }
    let ui_ip = user_index_ip(&ui);
    let diag = format!(
        "成功页 HTTP {} 已下发userIndex(ip={})",
        resp.status,
        if ui_ip.is_empty() { "未知" } else { ui_ip.as_str() }
    );
    PortalSuccessProbe {
        pair: Some((ui, resp.cookie)),
        query,
        diag,
    }
}

/// 从门户 302 Location / 正文中提取 `userIndex=` 参数值（如 `success.jsp?userIndex=<hex>`）
fn extract_portal_user_index(source: &str) -> String {
    let mut s = source;
    while let Some(pos) = s.find("userIndex=") {
        let tail = &s[pos + "userIndex=".len()..];
        let end = tail
            .find(|c: char| {
                c == '&' || c == '#' || c == '"' || c == '\'' || c == '<' || c == '>' || c.is_whitespace()
            })
            .unwrap_or(tail.len());
        let v = &tail[..end];
        if !v.is_empty() && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'%') {
            return v.to_string();
        }
        s = tail;
    }
    String::new()
}

fn post_online_info(
    url: &str,
    body: &str,
    referer: &str,
    cookie: &str,
    timeout: Duration,
) -> Result<serde_json::Value, String> {
    let mut extra: Vec<(&str, &str)> = vec![
        ("Content-Type", "application/x-www-form-urlencoded; charset=UTF-8"),
        ("Referer", referer),
    ];
    if !cookie.is_empty() {
        extra.push(("Cookie", cookie));
    }
    match http_req(url, "POST", body.as_bytes(), &extra, timeout, 16384) {
        Ok(r) => parse_json_body(&r, "getOnlineUserInfo"),
        Err(e) => Err(format!("getOnlineUserInfo 请求失败：{e}")),
    }
}

pub fn get_online_info(cfg: &Config) -> Result<(String, AccountInfo), String> {
    get_online_info_with_retry(cfg, 4)
}

/// 查询当前在线会话，返回 (userIndex, 账号元信息)
/// 门户在会话刚建立/恢复时可能短暂返回空 userIndex，内置多次轻量重试与多候选通道：
/// 1. 门户官方成功页 `redirectortosuccess.jsp` 下发当前设备 userIndex（不再依赖空 userIndex 按来源 IP 反查）；
/// 2. 最近一次登录响应 / 历史查询记住的 userIndex（自动校验编码 IP 与本机一致）；
/// 3. 旧通道 `userIndex=` + index.jsp Cookie / 历史 queryString 兜底。
pub fn get_online_info_with_retry(
    cfg: &Config,
    attempts: u32,
) -> Result<(String, AccountInfo), String> {
    let base = cfg.portal_base.trim_end_matches('/').to_string() + "/";
    let url = format!("{base}InterFace.do?method=getOnlineUserInfo");
    let qs = query_from_url(&cfg.portal_url);
    let timeout = Duration::from_secs(cfg.timeout_sec);
    let here = local_ip();
    let mut last = "getOnlineUserInfo 无响应".to_string();
    let mut best: Option<(String, AccountInfo)> = None;
    let mut success_page: Option<(String, String)> = None;
    let mut success_diag = String::new();
    let mut probe_qs = String::new();
    let mut last_cand_diag: Vec<String> = Vec::new();

    for i in 0..attempts.max(1) {
        // 每次尝试都可能伴随门户会话刚建立，成功页尚未拿到 userIndex 时重试
        if success_page.is_none() {
            let probe = portal_success_probe(&base, timeout);
            success_diag = probe.diag;
            if probe_qs.is_empty() && !probe.query.is_empty() {
                probe_qs = probe.query;
            }
            if let Some((ui, ck)) = probe.pair {
                remember_user_index(&ui);
                success_page = Some((ui, ck));
            }
        }
        // 候选通道：(来源标签, userIndex 标识, POST body, Cookie, Referer)
        let mut candidates: Vec<(String, String, String, String, String)> = Vec::new();
        if let Some((ui, ck)) = &success_page {
            let referer = format!("{base}success.jsp?userIndex={ui}");
            candidates.push((
                "成功页".to_string(),
                ui.clone(),
                format!("userIndex={}", dq(ui)),
                ck.clone(),
                referer,
            ));
        }
        if let Some(ui) = cached_user_index_for_here() {
            if !candidates.iter().any(|(_, u, _, _, _)| u == &ui) {
                let referer = format!("{base}success.jsp?userIndex={ui}");
                candidates.push((
                    "缓存".to_string(),
                    ui.clone(),
                    format!("userIndex={}", dq(&ui)),
                    String::new(),
                    referer,
                ));
            }
        }
        // 成功页/历史 queryString 都可以作为门户网页会话入口（官方 index.jsp 流程）：
        // GET index.jsp?<queryString> 建立会话后，POST getOnlineUserInfo(userIndex=) 即可取当前在线会话。
        // 仍只使用指向本机在线 IP 的参数，避免手机重连换 IP 后查询到旧设备的错误会话。
        let saved_qs = if !qs.is_empty() && query_is_for_here(&qs, &here) {
            qs.clone()
        } else {
            String::new()
        };
        let active_qs = if !probe_qs.is_empty() { probe_qs.clone() } else { saved_qs };
        let active_ip = param_from_query(&active_qs, "wlanuserip");
        let ip_matches = best
            .as_ref()
            .map(|(_, a)| a.user_ip.is_empty() || active_ip.is_empty() || a.user_ip == active_ip)
            .unwrap_or(true);
        let use_query =
            !active_qs.is_empty() && (i > 0 || !probe_qs.is_empty()) && ip_matches;
        // 模拟浏览器顺序：先 GET 门户入口建立会话，再带 Referer / Cookie 调 InterFace.do。
        // 已在线、无 queryString 时同样要带门户会话凭证，否则部分终端会被判为「设备未注册」
        let entry = if use_query {
            format!("{base}index.jsp?{active_qs}")
        } else {
            format!("{base}index.jsp")
        };
        let legacy_cookie = http_req(&entry, "GET", &[], &[], timeout, 256)
            .map(|r| r.cookie)
            .unwrap_or_default();
        let legacy_body = if use_query {
            format!("queryString={}", dq(&active_qs))
        } else {
            "userIndex=".to_string()
        };
        candidates.push((
            if use_query { "旧queryString" } else { "空userIndex" }.to_string(),
            String::new(),
            legacy_body,
            legacy_cookie,
            entry,
        ));

        let mut attempt_err: Option<String> = None;
        let mut cand_diag: Vec<String> = Vec::new();
        for (label, cand_ui, body, cookie, referer) in candidates {
            let info = match post_online_info(&url, &body, &referer, &cookie, timeout) {
                Ok(v) => v,
                Err(e) => {
                    cand_diag.push(format!("{label}→{e}"));
                    attempt_err = Some(e);
                    continue;
                }
            };
            let user_index = json_str(&info, "userIndex");
            if user_index.is_empty() {
                let msg = json_str(&info, "message");
                if msg.is_empty() {
                    cand_diag.push(format!("{label}→未返回会话"));
                    attempt_err = Some("未获取到在线会话".to_string());
                } else {
                    cand_diag.push(format!("{label}→{msg}"));
                    attempt_err = Some(format!("未获取到在线会话（{msg}）"));
                }
                continue;
            }
            let acc = parse_account(&info);
            // 本机 IP 已知时拒绝同账号其它设备的会话，防止换 Wi-Fi / 多设备导致误判在线
            if !here.is_empty() && !acc.user_ip.is_empty() && acc.user_ip != here {
                cand_diag.push(format!("{label}→异机会话({})，本机IP={here}", acc.user_ip));
                attempt_err = Some("门户返回的在线会话属于同账号其它设备，已忽略".to_string());
                continue;
            }
            cand_diag.push(format!("{label}→ok"));
            let _ = cand_ui;
            remember_user_index(&user_index);
            // 顺手记住门户下发的自助服务内网入口（selfUrl），供自助服务模块绕过不可达的公网域名
            crate::selfservice::note_portal_self_url(&acc.self_url);
            // 门户刚认证时常先返回 `result:"wait"` 且计费字段为空；多试几次拿完整元信息
            if acc.synced {
                let here_disp = if here.is_empty() { "未知" } else { here.as_str() };
                let if_disp = if wifi_ifindex() != 0 {
                    format!("，ifindex={}", wifi_ifindex())
                } else {
                    String::new()
                };
                set_online_diag(format!(
                    "本机IP={here_disp}{if_disp}；{}；候选[{}]",
                    if success_diag.is_empty() { "成功页未尝试" } else { &success_diag },
                    cand_diag.join("，")
                ));
                return Ok((user_index, acc));
            }
            if best.is_none() {
                best = Some((user_index, acc));
            }
            attempt_err = Some(format!("未获取到在线会话（{}）", json_str(&info, "message")));
        }
        last_cand_diag = cand_diag;
        if let Some(e) = attempt_err {
            last = e;
        }
        if i + 1 < attempts.max(1) {
            std::thread::sleep(Duration::from_millis(700 * (i as u64 + 1)));
        }
    }
    let here_disp = if here.is_empty() { "未知" } else { here.as_str() };
    let if_disp = if wifi_ifindex() != 0 {
        format!("，ifindex={}", wifi_ifindex())
    } else {
        String::new()
    };
    set_online_diag(format!(
        "本机IP={here_disp}{if_disp}；{}；候选[{}]",
        if success_diag.is_empty() { "成功页未尝试" } else { &success_diag },
        last_cand_diag.join("，")
    ));
    best.ok_or(last)
}

fn parse_account(info: &serde_json::Value) -> AccountInfo {
    let mut acc = AccountInfo {
        user_name: json_str(&info, "userName"),
        user_id: json_str(&info, "userId"),
        user_group: json_str(&info, "userGroup"),
        user_package: json_str(&info, "userPackage"),
        account_fee: json_str(&info, "accountFee"),
        max_leaving_time: json_str(&info, "maxLeavingTime"),
        user_ip: json_str(&info, "userIp"),
        user_mac: json_str(&info, "userMac"),
        login_type: json_str(&info, "loginType"),
        ssid: json_str(&info, "ssid"),
        ap_mac: json_str(&info, "apMac"),
        vlan_id: json_str(&info, "vlanId"),
        portal_ip: json_str(&info, "portalIp"),
        welcome_tip: json_str(&info, "welcomeTip"),
        user_url: json_str(&info, "userUrl"),
        mab_allowed: json_str(&info, "isAlowMab"),
        mab_max_count: json_str(&info, "mabInfoMaxCount"),
        portal_devices: parse_portal_devices(&info),
        self_url: json_str(&info, "selfUrl"),
        max_leaving_secs: parse_max_leaving_secs(&json_str(&info, "maxLeavingTime")),
        synced: !json_str(&info, "accountFee").is_empty()
            || !json_str(&info, "maxLeavingTime").is_empty(),
        events: Vec::new(),
    };
    let notify = json_str(&info, "notify");
    if let Ok(arr) = serde_json::from_str::<serde_json::Value>(&notify) {
        if let Some(list) = arr.as_array() {
            for v in list {
                if let Some(s) = v.as_str() {
                    let t = s.trim();
                    if !t.is_empty() && (t.contains("设备") || t.contains("下线") || t.contains("登录")) {
                        acc.events.push(t.to_string());
                    }
                }
            }
        }
    }
    acc
}

/// 向门户发送一次会话保活；成功时返回 (门户提示消息, 账号元信息)
pub fn keepalive(cfg: &Config) -> Result<(String, AccountInfo), String> {
    let base = cfg.portal_base.trim_end_matches('/').to_string() + "/";
    let (user_index, acc) = get_online_info(cfg)?;
    let resp = post_json(
        &format!("{base}InterFace.do?method=keepalive"),
        &format!("userIndex={}", dq(&user_index)),
        Duration::from_secs(cfg.timeout_sec),
    )
    .ok_or_else(|| "keepalive 接口无响应".to_string())?;
    if json_str(&resp, "result").eq_ignore_ascii_case("success") {
        let msg = json_str(&resp, "message");
        Ok((if msg.is_empty() { "保活成功".into() } else { msg }, acc))
    } else {
        Err(format!("keepalive 返回：{}", json_str(&resp, "message")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    #[test]
    fn campus_gate_blocks_off_campus_and_disconnected_networks() {
        // 未连接任何网络 / Wi‑Fi 关闭 / 蜂窝：一律阻断
        assert!(campus_network_block_reason(None, "", false, "", "").is_some());
        assert!(campus_network_block_reason(Some(false), "", false, "", "").is_some());
        assert!(campus_network_block_reason(Some(false), "HUST-WLAN", false, "", "10.1.2.3").is_some());
        // 明确的校园 SSID：放行
        assert!(campus_network_block_reason(Some(true), "HUST-WLAN", false, "", "").is_none());
        assert!(campus_network_block_reason(Some(true), "HUST_WIRELESS_2.4G", false, "", "").is_none());
        // 明确的非校园 SSID：即使拿到 10.x 地址也阻断（家庭路由常见 10.x）
        assert!(campus_network_block_reason(Some(true), "HomeWiFi", false, "", "10.1.2.3").is_some());
        // 宽泛词 campus / eduroam 不再单独作为校园网证明
        assert!(campus_network_block_reason(Some(true), "Campus-5G", false, "", "").is_some());
        assert!(campus_network_block_reason(Some(true), "eduroam", false, "", "").is_some());
        // 用户指定 SSID 时必须完全一致
        assert!(campus_network_block_reason(Some(true), "HUST-WLAN", false, "HUST-WIRELESS", "").is_some());
        assert!(campus_network_block_reason(Some(true), "HUST-WLAN", false, "hust-wlan", "").is_none());
        // SSID 无法读取（无定位权限/占位符）：仅 10.x 校园地址可放行
        assert!(campus_network_block_reason(Some(true), "（SSID需定位权限）", false, "", "10.9.8.7").is_none());
        assert!(campus_network_block_reason(Some(true), "（SSID需定位权限）", false, "", "192.168.1.9").is_some());
        assert!(campus_network_block_reason(Some(true), "<unknown ssid>", false, "", "172.20.10.3").is_some());
        // 桌面有线：10.x 校园网放行，非 10.x / 无 IP 阻断
        assert!(campus_network_block_reason(None, "", true, "", "10.5.6.7").is_none());
        assert!(campus_network_block_reason(None, "", true, "", "192.168.0.5").is_some());
        assert!(campus_network_block_reason(None, "", true, "", "").is_some());
        assert!(campus_network_block_reason(None, "", false, "", "10.5.6.7").is_none());
        // 有线 10.x 优先于同时连接的非校园 Wi‑Fi
        assert!(campus_network_block_reason(Some(true), "HomeWiFi", true, "", "10.5.6.7").is_none());
        assert!(campus_network_block_reason(Some(true), "HomeWiFi", true, "", "192.168.0.5").is_some());
    }

    #[test]
    fn campus_ipv4_helper_only_accepts_10_slash_8() {
        assert!(is_campus_ipv4("10.0.0.1"));
        assert!(is_campus_ipv4("10.255.255.254"));
        assert!(!is_campus_ipv4("192.168.1.1"));
        assert!(!is_campus_ipv4("172.18.18.61"));
        assert!(!is_campus_ipv4(""));
        assert!(!is_campus_ipv4("not-an-ip"));
    }

    #[test]
    fn rsa_matches_portal_js() {
        // 与 cpui 之前 Python 复刻 + 官方 security.js(Node) 实测向量一致
        let exp = "10001";
        let modulus = "94dd2a8675fb779e6b9f7103698634cd400f27a154afa67af6166a43fc26417222a79506d34cacc7641946abda1785b7acf9910ad6a0978c91ec84d40b71d2891379af19ffb333e7517e390bd26ac312fe940c340466b4a5d4af1d65c3b5944078f96a1a51a5a53e4bc302818b7c9f63c4a1b07bd7d874cef1c3d4b2f5eb7871";
        let raw = "123456>00112233445566778899aabbccddeeff";
        let reversed: String = raw.chars().rev().collect();
        let got = rsa_encrypt(&reversed, exp, modulus).unwrap();
        assert_eq!(
            got,
            "408f2c46b89f4ec5dc8366ce828d62bc80626b52c43fb1c8b07894d3046fbdbca33b709eb70e455c1e734da6c8c73433f5916191ce2f55797de1b995311fa6cbae14620217cf6a39a9dd0a1de1327038fc6d3f7d9a9dd1c439a9dcbd29832c74077afab3a6bc9c9ff4e45ad8bcec546557f6718814acbfb7a608e8df457af7f9"
        );
    }

    #[test]
    fn double_encode_matches_js() {
        assert_eq!(dq("abc!~*'()"), "abc!~*'()");
        assert_eq!(dq("中文"), "%25E4%25B8%25AD%25E6%2596%2587");
        assert_eq!(dq("a&b=c"), "a%2526b%253Dc");
    }

    #[test]
    fn query_from_body_extracts_portal_redirect() {
        let html = br#"<script>top.location.href="http://172.18.18.61:8080/eportal/index.jsp?wlanuserip=abc&mac=123&amp;t=wireless-v2";</script>"#;
        assert_eq!(
            query_from_body(html),
            "wlanuserip=abc&mac=123&t=wireless-v2"
        );
    }

    #[test]
    fn query_from_text_handles_encoded_redirect_and_location() {
        // 302 直接跳到登录页并携带网关参数
        let loc = "http://172.18.18.61:8080/eportal/./index.jsp?wlanuserip=10.12.56.93&wlanacname=HUST-AC&nasip=10.1.1.1&mac=aa:bb:cc";
        let q = query_from_text(loc);
        assert!(q.starts_with("wlanuserip=10.12.56.93&wlanacname=HUST-AC"));
        // 跳转参数被 URL 编码了一层（%3F / %3D / %26）
        let nested = "http://172.18.18.61:8080/eportal/success.jsp?redirect=http%3A%2F%2F172.18.18.61%3A8080%2Feportal%2Findex.jsp%3Fwlanuserip%3D10.12.56.93%26nasip%3D10.1.1.1";
        let q = query_from_text(nested);
        assert_eq!(q, "wlanuserip=10.12.56.93&nasip=10.1.1.1");
        // 普通无参数跳转不应误判为认证参数
        assert!(query_from_text("http://172.18.18.61:8080/eportal/index.jsp?message=hello").is_empty());
    }

    #[test]
    fn query_is_for_here_checks_plain_ip_only() {
        let q = "wlanuserip=10.12.56.93&nasip=10.1.1.1&t=wireless-v2";
        assert!(query_is_for_here(q, "10.12.56.93"));
        assert!(!query_is_for_here(q, "10.17.120.37"));
        assert!(query_is_for_here(q, "")); // 本机 IP 未知时不误拦截
        assert!(!query_is_for_here("message=hello", "10.12.56.93"));
        // 真实门户参数是网关加密令牌（非明文 IPv4），不能与 IP 直接比较
        let enc = "wlanuserip=282ea181fb8ddb1c3b31109cdcac1062&wlanacname=abc&nasip=def";
        assert!(query_is_for_here(enc, "10.12.56.93"));
        assert!(query_is_for_here(enc, ""));
    }

    #[test]
    fn describe_portal_location_hides_query_values() {
        let d = describe_portal_location(
            "http://172.18.18.61:8080/eportal/./success.jsp?userIndex=deadbeef&ip=10.0.0.1",
        );
        assert!(d.contains("Location路径=/eportal/./success.jsp"));
        assert!(d.contains("参数=[userIndex,ip]"));
        assert!(!d.contains("deadbeef"));
        assert!(describe_portal_location("").contains("空"));
    }

    #[test]
    fn session_view_separates_network_and_session() {
        assert_eq!(session_view("online", true), ("valid", "有效"));
        assert_eq!(session_view("online", false).0, "unknown");
        assert_eq!(session_view("portal", true).0, "expired");
        assert_eq!(session_view("linkdown", true).0, "unknown");
    }

    #[test]
    fn auth_failure_text_explains_online_portal() {
        let text = auth_failure_text("设备未注册,请联系管理员");
        assert!(text.contains("已在线"));
        assert!(text.contains("网关不再下发门户认证参数"));
    }

    #[test]
    fn brief_preview_compacts_success_page_body() {
        let p = brief_body_preview(b"<script>alert('x');</script>\r\n");
        assert_eq!(p, "<script>alert('x');</script>");
        let long = "a".repeat(200);
        assert!(brief_body_preview(long.as_bytes()).chars().count() <= 60);
    }

    #[test]
    fn extract_user_index_from_success_redirect() {
        let hex: String = b"token0123456789abcdef0123456789ab_10.1.2.3_M0001"
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let loc = format!("http://172.18.18.61:8080/eportal/./success.jsp?userIndex={hex}");
        assert_eq!(extract_portal_user_index(&loc), hex);
        let html = format!("<script>location.href='success.jsp?userIndex={hex}&x=1'</script>");
        assert_eq!(extract_portal_user_index(&html), hex);
        assert_eq!(extract_portal_user_index("http://172.18.18.61:8080/eportal/index.jsp"), "");
        assert_eq!(user_index_ip(&hex), "10.1.2.3");
        assert_eq!(user_index_ip("deadbeef"), "");
    }

    #[test]
    fn query_param_extracts_wlanuserip() {
        assert_eq!(
            query_param("wlanuserip=10.1.2.3&nasip=10.0.0.1", "wlanuserip"),
            "10.1.2.3"
        );
        assert_eq!(query_param("nasip=10.0.0.1", "wlanuserip"), "");
    }

    #[test]
    fn auth_failure_text_avoids_duplicate_prefix() {
        assert_eq!(auth_failure_text("认证失败"), "认证失败");
        assert_eq!(auth_failure_text("密码错误"), "认证失败：密码错误");
    }

    #[test]
    fn classify_eviction_direction() {
        assert!(matches!(
            classify_notice("另一台同用户名设备(IP: 10.0.0.12)被抢占下线"),
            EvictionSignal::OtherDeviceEvicted(_)
        ));
        assert!(matches!(
            classify_notice("您的账号已在其他设备登录，本机已被强制下线"),
            EvictionSignal::SelfEvicted(_)
        ));
        assert!(matches!(
            classify_notice("用户信息不完整，请稍后重试"),
            EvictionSignal::None
        ));
    }

    #[test]
    fn dns_query_and_compressed_a_answer() {
        let q = build_dns_query("www.msftconnecttest.com");
        assert_eq!(&q[..2], &[0x12, 0x34]);
        assert_eq!(&q[12..], b"\x03www\x0fmsftconnecttest\x03com\x00\x00\x01\x00\x01");

        let mut resp = vec![0x12, 0x34, 0x81, 0x80, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00];
        resp.extend_from_slice(&q[12..]);
        resp.extend_from_slice(&[0xC0, 0x0C, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x3C, 0x00, 0x04, 39, 156, 66, 10]);
        assert_eq!(parse_dns_a(&resp).unwrap(), vec![IpAddr::V4(Ipv4Addr::new(39, 156, 66, 10))]);
    }

    #[test]
    fn wifi_ifindex_roundtrip() {
        set_wifi_ifindex(0);
        assert_eq!(wifi_ifindex(), 0);
        set_wifi_ifindex(7);
        assert_eq!(wifi_ifindex(), 7);
        set_wifi_ifindex(0);
    }

    #[test]
    fn parse_json_body_handles_bom_and_reports_html_diagnostic() {
        let bom = b"\xEF\xBB\xBF  {\"result\":\"success\"} \r\n";
        let v = parse_json_body(
            &HttpResp {
                status: 200,
                location: String::new(),
                cookie: String::new(),
                body: bom.to_vec(),
            },
            "getOnlineUserInfo",
        )
        .unwrap();
        assert_eq!(json_str(&v, "result"), "success");

        let html = b"<!DOCTYPE html><html><body>device not registered</body></html>";
        let err = parse_json_body(
            &HttpResp {
                status: 200,
                location: String::new(),
                cookie: String::new(),
                body: html.to_vec(),
            },
            "getOnlineUserInfo",
        )
        .unwrap_err();
        assert!(err.contains("getOnlineUserInfo 响应解析失败"), "{err}");
        assert!(err.contains("HTTP 200"), "{err}");
        assert!(err.contains("device not registered"), "{err}");
    }

    #[test]
    fn http_req_rejects_truncated_content_length_body() {
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let t = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let _ = s.read(&mut buf);
            let _ = s.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 200\r\nConnection: close\r\n\r\n{\"userIndex\":\"abc\"",
            );
            let _ = s.flush();
            drop(s);
        });
        let err = http_req(
            &format!("http://{addr}/test"),
            "GET",
            &[],
            &[],
            Duration::from_secs(2),
            16384,
        )
        .unwrap_err();
        t.join().unwrap();
        assert!(err.contains("响应体不完整"), "{err}");
    }

    #[test]
    fn http_req_lenient_keeps_partial_portal_html() {
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let t = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let _ = s.read(&mut buf);
            let _ = s.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 200\r\nConnection: close\r\n\r\nwlanuserip=10.1.1.1&nasip=172.18.18.61",
            );
            drop(s);
        });
        let resp = http_req_lenient(
            &format!("http://{addr}/test"),
            "GET",
            &[],
            &[],
            Duration::from_secs(2),
            8192,
        )
        .unwrap();
        t.join().unwrap();
        assert_eq!(
            query_from_body(&resp.body),
            "wlanuserip=10.1.1.1&nasip=172.18.18.61"
        );
    }

    #[test]
    fn parse_max_leaving_secs_units() {
        assert_eq!(parse_max_leaving_secs("61 天 23 小时 17 分钟 53 秒"), 61 * 86400 + 23 * 3600 + 17 * 60 + 53);
        assert_eq!(parse_max_leaving_secs("2 小时 5 分钟"), 2 * 3600 + 5 * 60);
        assert_eq!(parse_max_leaving_secs(""), 0);
    }

    #[test]
    fn parse_portal_devices_from_info() {
        let info = serde_json::json!({
            "userIp": "10.0.0.21",
            "userMac": "aabbccddeeff",
            "userName": "测试",
            "mabInfo": r#"[{"userMac":"112233445566","deviceName":"","deviceType":"无线移动终端","systemType":"Android","createTime":"2026-12-29","userMabInfoUuid":"uuid-1"}]"#
        });
        let devs = parse_portal_devices(&info);
        assert_eq!(devs.len(), 2);
        assert_eq!(devs[0].kind, DeviceKind::Session);
        assert_eq!(devs[0].identifier, "10.0.0.21");
        assert_eq!(devs[1].kind, DeviceKind::NoSense);
        assert_eq!(devs[1].mac, "112233445566");
        assert_eq!(devs[1].nosense_uuid, "uuid-1");
        assert_eq!(devs[1].name, "Android 设备");
    }

    #[test]
    fn http_req_retains_all_set_cookies() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let resp = "HTTP/1.1 200 OK\r\nSet-Cookie: BIGipServerpool-icdc-cas2=nodeA; path=/; HttpOnly\r\nSet-Cookie: JSESSIONID=sess123; path=/; HttpOnly\r\nContent-Length: 2\r\n\r\nok";
            stream.write_all(resp.as_bytes()).unwrap();
        });
        let resp = http_req(
            &format!("http://127.0.0.1:{port}/"),
            "GET",
            &[],
            &[],
            Duration::from_secs(3),
            256,
        )
        .unwrap();
        handle.join().unwrap();
        assert!(resp.cookie.contains("BIGipServerpool-icdc-cas2=nodeA"), "{}", resp.cookie);
        assert!(resp.cookie.contains("JSESSIONID=sess123"), "{}", resp.cookie);
    }
}
