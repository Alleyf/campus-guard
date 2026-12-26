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
const HTTP_TIMEOUT: Duration = Duration::from_secs(6);
const MAX_BODY: usize = 256 * 1024;

/// 同一失败原因在冷却期内不再重试登录，防止自助服务/CAS 连续失败锁定账号
static LAST_LOGIN_FAIL: Mutex<Option<(Instant, String)>> = Mutex::new(None);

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
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DeviceCache {
    pub devices: Vec<OnlineDevice>,
    pub fetched_at: String,
    pub source: String,
    #[serde(default)]
    pub error: String,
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
}

fn decode_gbk(bytes: &[u8]) -> String {
    let (s, _, _) = GBK.decode(bytes);
    s.into_owned()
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

fn self_base(cfg: &Config) -> String {
    let s = cfg.self_service_url.trim();
    let s = if s.is_empty() {
        "http://myself.hust.edu.cn:8080/selfservice/"
    } else {
        s
    };
    let s = if s.ends_with('/') { s.to_string() } else { format!("{s}/") };
    if s.contains("/selfservice/") {
        s
    } else {
        format!("{s}selfservice/")
    }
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
    let (dir, _) = base.rsplit_once('/').unwrap_or((base, ""));
    if rel.starts_with('/') {
        format!("{}{}", host_of(base), rel)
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

fn req(url: &str, method: &str, body: &[u8], extra: &[(&str, &str)]) -> Result<net::HttpResp, String> {
    net::http_req(url, method, body, extra, HTTP_TIMEOUT, MAX_BODY)
}

/// SAM 自助服务登录：login_self_hk.jsf → login_judge.jsf
fn login_sam(base: &str, user: &str, pwd: &str) -> Result<String, String> {
    let login_url = format!("{base}module/scgroup/web/login_self_hk.jsf");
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
        &format!("{base}module/scgroup/web/login_judge.jsf"),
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
fn login_cas(base: &str, user: &str, pwd: &str) -> Result<String, String> {
    let sso = format!("{base}module/scgroup/web/sso.jsf");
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
    let cookie = decode_cookie(&login_page);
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
        return Err("统一身份认证校验未通过".into());
    }
    Ok(decode_cookie(&resp))
}

/// 解析 onlinedevice_list_hk.jsf 的服务端渲染 HTML（不依赖外部 HTML 解析器）
pub fn parse_devices(html: &str) -> Vec<OnlineDevice> {
    let ns_pos = html.find("mainNSDeviceDiv").unwrap_or(usize::MAX);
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
        let identifier = find_attr_text(row, "title=\"IP地址\"")
            .or_else(|| find_attr_text(row, "title=\"MAC地址\""))
            .unwrap_or_default();
        if identifier.is_empty() {
            continue;
        }
        let time = find_attr_text(row, "title=\"上线时间\"")
            .or_else(|| find_attr_text(row, "title=\"无感认证的开启时间\""))
            .unwrap_or_default();
        let mut mac = row
            .split("id=\"usermac")
            .nth(1)
            .and_then(|s| s.split("value=\"").nth(1))
            .and_then(|s| s.split('"').next())
            .unwrap_or("")
            .trim()
            .to_string();
        if mac.is_empty() && no_sense {
            mac = identifier.replace('-', "").to_uppercase();
        }
        let category = row
            .split("<img title=\"")
            .nth(1)
            .and_then(|s| s.split('"').next())
            .unwrap_or("终端")
            .to_string();
        let name = row
            .split("class=\"devicelabel\"")
            .nth(1)
            .and_then(|s| s.split("</div>").next())
            .map(|s| {
                let without_script = s.split("<script").next().unwrap_or(s);
                let clean = strip_tags(without_script);
                let clean = clean.trim();
                if clean.is_empty() { "我的设备".to_string() } else { clean.to_string() }
            })
            .unwrap_or_else(|| "我的设备".to_string());
        let dev = OnlineDevice {
            name,
            identifier: identifier.trim().to_string(),
            mac,
            time: time.trim().to_string(),
            category,
            kind: if no_sense { DeviceKind::NoSense } else { DeviceKind::Session },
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

/// 查询在线设备清单：仅在用户填写了自助服务密码后才登录，且失败后冷却 15 分钟
pub fn fetch_devices(cfg: &Config) -> Result<Vec<OnlineDevice>, String> {
    if cfg.self_service_password.trim().is_empty() {
        return Err("未配置自助服务密码，无法读取同账号在线设备".into());
    }
    if let Some(left) = cooldown_remaining() {
        return Err(format!("自助服务登录处于防锁定冷却，{left} 秒后可重试"));
    }
    let base = self_base(cfg);
    let user = if cfg.self_service_username.trim().is_empty() {
        cfg.username.as_str()
    } else {
        cfg.self_service_username.trim()
    };
    let pwd = cfg.self_service_password.trim();
    let device_url = format!("{base}module/webcontent/web/onlinedevice_list_hk.jsf");

    // 若已有会话则直接读取设备页，减少认证次数
    if let Ok(r) = req(&device_url, "GET", &[], &[]) {
        let html = decode_gbk(&r.body);
        if html.contains("id=\"userId\"") && !html.contains("value=\"guest\"") {
            clear_failure();
            return Ok(parse_devices(&html));
        }
    }

    let mut last = "自助服务登录失败".to_string();
    for login in [login_sam, login_cas] {
        match login(&base, user, pwd) {
            Ok(ck) if !ck.is_empty() => {
                let r = req(
                    &device_url,
                    "GET",
                    &[],
                    &[("Cookie", &ck), ("Referer", &format!("{base}module/scgroup/web/"))],
                )?;
                let html = decode_gbk(&r.body);
                if html.contains("value=\"guest\"") {
                    last = "自助服务会话未绑定到账号".into();
                    continue;
                }
                let devs = parse_devices(&html);
                clear_failure();
                return Ok(devs);
            }
            Ok(_) => last = "自助服务未返回会话凭证".into(),
            Err(e) => last = e,
        }
    }
    record_failure(&last);
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_live_device_html() {
        let html = include_str!("../assets/testdata/onlinedevice_list_hk.html");
        let devs = parse_devices(html);
        assert_eq!(devs.len(), 4, "应解析出 3 台在线会话 + 1 台无感认证设备");
        assert!(devs.iter().any(|d| d.identifier == "10.0.0.11" && d.kind == DeviceKind::Session));
        assert!(devs.iter().any(|d| d.identifier == "10.0.0.12"));
        assert!(devs.iter().any(|d| d.identifier == "10.0.0.13"));
        assert!(devs.iter().any(|d| d.identifier == "AA-BB-CC-DD-EE-22" && d.kind == DeviceKind::NoSense));
        assert!(devs.iter().all(|d| !d.time.is_empty() && d.name == "我的设备"));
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
}
