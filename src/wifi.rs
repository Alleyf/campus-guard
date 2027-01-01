//! Windows WLAN 链路自愈：读取无线接口状态与已保存配置，链路断开时自动重连校园 Wi-Fi。
//! 使用系统 `wlanapi.dll`，无需管理员权限；不存储或绕过任何无线凭据。

#[derive(Clone, Debug, Default)]
pub struct WifiStatus {
    pub available: bool,
    pub radio_on: bool,
    pub connected_ssid: Option<String>,
    pub profiles: Vec<String>,
    pub reason: String,
}

impl WifiStatus {
    pub fn summary(&self) -> String {
        if !self.available {
            return format!("无线接口不可用（{}）", self.reason);
        }
        if !self.radio_on {
            return format!("无线开关已关闭 · 已保存配置 {} 个", self.profiles.len());
        }
        match &self.connected_ssid {
            Some(ssid) => format!("已连接 Wi-Fi：{ssid} · 已保存配置 {} 个", self.profiles.len()),
            None => format!("Wi-Fi 未连接 · 已保存配置 {} 个", self.profiles.len()),
        }
    }
}

/// 桌面端有线以太网状态（移动端无此能力，仅 Wi-Fi）。
#[derive(Clone, Debug, Default)]
pub struct EthernetStatus {
    pub connected: bool,
    pub name: Option<String>,
}

/// 校园网络关键词，用于从已保存配置中自动识别目标 SSID
const CAMPUS_HINTS: &[&str] = &[
    "hust", "华中", "campus", "校园", "eduroam", "student", "edu", "wlan", "wifi",
];

/// 选择要重连的 Wi-Fi 配置：优先用户指定，否则按校园关键词从已保存配置中识别
pub fn auto_select_ssid(status: &WifiStatus, preferred: &str) -> Option<String> {
    let p = preferred.trim();
    if !p.is_empty() {
        return Some(p.to_string());
    }
    if status.connected_ssid.is_some() || !status.radio_on {
        return None;
    }
    for hint in CAMPUS_HINTS {
        if let Some(found) = status
            .profiles
            .iter()
            .find(|name| name.to_lowercase().contains(hint))
        {
            return Some(found.clone());
        }
    }
    if status.profiles.len() == 1 {
        return Some(status.profiles[0].clone());
    }
    None
}

#[cfg(windows)]
mod win {
    use super::WifiStatus;
    use windows::core::{GUID, HSTRING, PCWSTR, PWSTR};
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, GAA_FLAG_INCLUDE_GATEWAYS, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::NetworkManagement::WiFi::{
        dot11_BSS_type_infrastructure, dot11_radio_state_off, wlan_connection_mode_profile,
        wlan_intf_opcode_current_connection, wlan_intf_opcode_radio_state,
        wlan_interface_state_connected, WlanCloseHandle, WlanConnect, WlanEnumInterfaces,
        WlanFreeMemory, WlanGetProfileList, WlanOpenHandle, WlanQueryInterface,
        WLAN_CONNECTION_ATTRIBUTES, WLAN_CONNECTION_PARAMETERS, WLAN_INTERFACE_INFO,
        WLAN_PROFILE_INFO, WLAN_RADIO_STATE,
    };

    struct WlanHandle(HANDLE);

    impl WlanHandle {
        fn open() -> Option<Self> {
            let mut version = 0u32;
            let mut handle = HANDLE::default();
            let code = unsafe { WlanOpenHandle(2, None, &mut version, &mut handle) };
            (code == 0).then_some(Self(handle))
        }
    }

    impl Drop for WlanHandle {
        fn drop(&mut self) {
            unsafe {
                WlanCloseHandle(self.0, None);
            }
        }
    }

    fn utf16_str(buf: &[u16]) -> Option<String> {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        if len == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..len]))
    }

    unsafe fn interfaces(handle: HANDLE) -> Option<(Vec<GUID>, *mut std::ffi::c_void)> {
        let mut raw = std::ptr::null_mut();
        if WlanEnumInterfaces(handle, None, &mut raw) != 0 || raw.is_null() {
            return None;
        }
        let list = &*raw;
        let base = std::ptr::addr_of!(list.InterfaceInfo) as *const WLAN_INTERFACE_INFO;
        let guids: Vec<GUID> = (0..list.dwNumberOfItems as isize)
            .map(|i| (*base.offset(i)).InterfaceGuid)
            .collect();
        Some((guids, raw as *mut std::ffi::c_void))
    }

    unsafe fn profiles(handle: HANDLE, guid: *const GUID) -> Vec<String> {
        let mut raw = std::ptr::null_mut();
        if WlanGetProfileList(handle, guid, None, &mut raw) != 0 || raw.is_null() {
            return Vec::new();
        }
        let list = &*raw;
        let base = std::ptr::addr_of!(list.ProfileInfo) as *const WLAN_PROFILE_INFO;
        let mut out = Vec::with_capacity(list.dwNumberOfItems as usize);
        for i in 0..list.dwNumberOfItems as isize {
            if let Some(name) = utf16_str(&(*base.offset(i)).strProfileName) {
                out.push(name);
            }
        }
        WlanFreeMemory(raw as *const std::ffi::c_void);
        out
    }

    unsafe fn connected_profile(handle: HANDLE, guid: *const GUID) -> Option<String> {
        let mut size = 0u32;
        let mut raw = std::ptr::null_mut();
        if WlanQueryInterface(
            handle,
            guid,
            wlan_intf_opcode_current_connection,
            None,
            &mut size,
            &mut raw,
            None,
        ) != 0
            || raw.is_null()
        {
            return None;
        }
        let attrs = &*(raw as *const WLAN_CONNECTION_ATTRIBUTES);
        let connected = attrs.isState == wlan_interface_state_connected;
        let name = if connected {
            utf16_str(&attrs.strProfileName)
        } else {
            None
        };
        WlanFreeMemory(raw as *const std::ffi::c_void);
        name
    }

    unsafe fn radio_on(handle: HANDLE, guid: *const GUID) -> bool {
        let mut size = 0u32;
        let mut raw = std::ptr::null_mut();
        if WlanQueryInterface(
            handle,
            guid,
            wlan_intf_opcode_radio_state,
            None,
            &mut size,
            &mut raw,
            None,
        ) != 0
            || raw.is_null()
        {
            return true; // 无法判定时不误判为关闭
        }
        let state = &*(raw as *const WLAN_RADIO_STATE);
        let on = (0..state.dwNumberOfPhys.min(64) as usize).any(|i| {
            let phy = &state.PhyRadioState[i];
            phy.dot11SoftwareRadioState != dot11_radio_state_off
                && phy.dot11HardwareRadioState != dot11_radio_state_off
        });
        WlanFreeMemory(raw as *const std::ffi::c_void);
        on
    }

    unsafe fn pwstr_string(p: PWSTR) -> Option<String> {
        if p.is_null() {
            return None;
        }
        let mut len = 0usize;
        while *p.0.add(len) != 0 && len < 512 {
            len += 1;
        }
        if len == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(std::slice::from_raw_parts(p.0, len)))
    }

    fn looks_virtual(name: &str) -> bool {
        let n = name.to_lowercase();
        [
            "hyper-v",
            "vethernet",
            "virtual",
            "vmware",
            "virtualbox",
            "loopback",
            "tap-windows",
            "wintun",
            "wireguard",
            "zerotier",
            "tailscale",
            "bluetooth",
            "teredo",
            "isatap",
            "pseudo",
            "vpn",
            "docker",
            "wsl",
        ]
        .iter()
        .any(|k| n.contains(k))
    }

    fn looks_wireless(name: &str) -> bool {
        let n = name.to_lowercase();
        [
            "wi-fi",
            "wifi",
            "wireless",
            "wlan",
            "802.11",
            "无线",
            "wlan0",
            "rz608",
            "rz616",
            "mt792",
            "ax200",
            "ax210",
            "be200",
        ]
        .iter()
        .any(|k| n.contains(k))
    }

    struct LinkScan {
        wifi_up: bool,
        wifi_name: Option<String>,
        ethernet: super::EthernetStatus,
    }

    fn scan_links() -> LinkScan {
        let flags = GAA_FLAG_INCLUDE_GATEWAYS;
        let mut size = 0u32;
        let first = unsafe { GetAdaptersAddresses(0, flags, None, None, &mut size) };
        // ERROR_BUFFER_OVERFLOW = 111，首次调用只获取所需缓冲区大小
        if first != 111 && first != 0 {
            return LinkScan { wifi_up: false, wifi_name: None, ethernet: super::EthernetStatus::default() };
        }
        if size == 0 {
            return LinkScan { wifi_up: false, wifi_name: None, ethernet: super::EthernetStatus::default() };
        }
        let mut buf = vec![0u8; size as usize];
        let code = unsafe {
            GetAdaptersAddresses(
                0,
                flags,
                None,
                Some(buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH),
                &mut size,
            )
        };
        if code != 0 {
            return LinkScan { wifi_up: false, wifi_name: None, ethernet: super::EthernetStatus::default() };
        }
        let mut out = LinkScan { wifi_up: false, wifi_name: None, ethernet: super::EthernetStatus::default() };
        let mut cur = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        let mut count = 0usize;
        while !cur.is_null() && count < 256 {
            count += 1;
            let a = unsafe { &*cur };
            let up = a.IfType != 0
                && a.OperStatus == IfOperStatusUp
                && !a.FirstUnicastAddress.is_null()
                && !a.FirstGatewayAddress.is_null();
            if up {
                let friendly = unsafe { pwstr_string(a.FriendlyName) };
                let desc = unsafe { pwstr_string(a.Description) };
                let label = friendly.clone().or(desc.clone()).unwrap_or_default();
                let check_text =
                    format!("{} {}", friendly.unwrap_or_default(), desc.unwrap_or_default());
                if !looks_virtual(&check_text) {
                    // IF_TYPE_IEEE80211 = 71；也有部分无线网卡驱动错误上报为以太网类型 6，
                    // 因此同时结合名称/描述中的 Wi-Fi / 无线关键词兜底识别，避免已连 Wi-Fi 被显示未连接。
                    let wireless = a.IfType == 71 || looks_wireless(&check_text);
                    if wireless {
                        if !out.wifi_up {
                            out.wifi_up = true;
                            out.wifi_name = Some(if label.is_empty() { "无线网卡".into() } else { label });
                        }
                    } else if a.IfType == 6 && !out.ethernet.connected {
                        out.ethernet = super::EthernetStatus {
                            connected: true,
                            name: Some(if label.is_empty() { "以太网".into() } else { label }),
                        };
                    }
                }
            }
            cur = a.Next;
        }
        out
    }

    pub fn ethernet_status() -> super::EthernetStatus {
        scan_links().ethernet
    }

    /// 当系统未授予“定位”权限时，WLAN API 会返回错误 5 导致读不到 SSID；
    /// 此时退回到 IP Helper 判断无线接口是否已 Up 且拥有默认网关，避免把已联网误判成未连接。
    fn wifi_adapter_up() -> bool {
        scan_links().wifi_up
    }

    pub fn status() -> WifiStatus {
        let Some(wlan) = WlanHandle::open() else {
            return WifiStatus {
                available: false,
                reason: "无法打开 WLAN 服务（可能未启用无线网卡）".into(),
                ..WifiStatus::default()
            };
        };
        unsafe {
            let Some((guids, raw)) = interfaces(wlan.0) else {
                return WifiStatus {
                    available: false,
                    reason: "未检测到无线网卡".into(),
                    ..WifiStatus::default()
                };
            };
            let mut connected = None;
            let mut names = Vec::new();
            let mut radio = false;
            for guid in &guids {
                radio |= radio_on(wlan.0, guid);
                if connected.is_none() {
                    connected = connected_profile(wlan.0, guid);
                }
                for name in profiles(wlan.0, guid) {
                    if !names.contains(&name) {
                        names.push(name);
                    }
                }
            }
            WlanFreeMemory(raw);
            if connected.is_none() && wifi_adapter_up() {
                connected = Some("（SSID需定位权限）".into());
            }
            WifiStatus {
                available: true,
                radio_on: radio,
                connected_ssid: connected,
                profiles: names,
                reason: String::new(),
            }
        }
    }

    pub fn connect(ssid: &str) -> Result<String, String> {
        let target = ssid.trim();
        if target.is_empty() {
            return Err("未指定 Wi-Fi 配置名称".into());
        }
        let Some(wlan) = WlanHandle::open() else {
            return Err("无法打开 WLAN 服务".into());
        };
        unsafe {
            let Some((guids, raw)) = interfaces(wlan.0) else {
                return Err("未检测到无线网卡".into());
            };
            let mut all_profiles = Vec::new();
            for guid in &guids {
                for name in profiles(wlan.0, guid) {
                    if !all_profiles.contains(&name) {
                        all_profiles.push(name);
                    }
                }
            }
            if !all_profiles.iter().any(|p| p.eq_ignore_ascii_case(target)) {
                WlanFreeMemory(raw);
                return Err(format!("未找到已保存的 Wi-Fi 配置「{target}」，请先在系统里连接并保存该网络"));
            }
            let profile_h = HSTRING::from(target);
            let params = WLAN_CONNECTION_PARAMETERS {
                wlanConnectionMode: wlan_connection_mode_profile,
                strProfile: PCWSTR(profile_h.as_ptr()),
                pDot11Ssid: std::ptr::null_mut(),
                pDesiredBssidList: std::ptr::null_mut(),
                dot11BssType: dot11_BSS_type_infrastructure,
                dwFlags: 0,
            };
            let mut last_err = String::new();
            for guid in &guids {
                let code = WlanConnect(wlan.0, guid, &params, None);
                if code == 0 {
                    WlanFreeMemory(raw);
                    for _ in 0..10 {
                        std::thread::sleep(std::time::Duration::from_millis(600));
                        let st = status();
                        if st
                            .connected_ssid
                            .as_deref()
                            .map(|s| s.eq_ignore_ascii_case(target))
                            .unwrap_or(false)
                        {
                            return Ok(format!("已连接校园 Wi-Fi：{target}"));
                        }
                    }
                    return Err(format!("已发出重连请求，但 6 秒内未确认连接到「{target}」"));
                }
                last_err = format!("WlanConnect 失败（错误码 {code}）");
            }
            WlanFreeMemory(raw);
            Err(last_err)
        }
    }
}

#[cfg(target_os = "macos")]
mod win {
    //! macOS 链路自愈：通过系统自带的 `networksetup` / `ipconfig` 读取 Wi-Fi 与以太网状态，
    //! 并用 `networksetup -setairportnetwork` 重连系统已保存密码的 Wi-Fi（不接触钥匙串内容）。
    use super::{EthernetStatus, WifiStatus};
    use std::process::Command;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    const NETWORKSETUP: &str = "/usr/sbin/networksetup";
    const IPCONFIG: &str = "/usr/sbin/ipconfig";
    const CACHE_TTL: Duration = Duration::from_secs(4);

    static WIFI_CACHE: Mutex<Option<(Instant, WifiStatus)>> = Mutex::new(None);
    static ETH_CACHE: Mutex<Option<(Instant, EthernetStatus)>> = Mutex::new(None);

    fn run(program: &str, args: &[&str]) -> Result<String, String> {
        let out = Command::new(program)
            .args(args)
            .output()
            .map_err(|e| format!("无法执行 {}：{e}", program))?;
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                format!("{} 退出状态异常", program)
            } else {
                err
            });
        }
        Ok(text)
    }

    fn parse_hardware_ports(text: &str) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let mut port: Option<String> = None;
        for line in text.lines() {
            let line = line.trim();
            if let Some(rest) = line.strip_prefix("Hardware Port:") {
                port = Some(rest.trim().to_string());
            } else if let Some(rest) = line.strip_prefix("Device:") {
                let dev = rest.trim();
                if let Some(p) = port.take() {
                    if !p.is_empty() && !dev.is_empty() {
                        out.push((p, dev.to_string()));
                    }
                }
            }
        }
        out
    }

    fn is_wifi_port(port: &str) -> bool {
        let p = port.to_lowercase();
        p.contains("wi-fi") || p.contains("airport") || p.contains("wlan") || p.contains("wireless")
    }

    fn is_ethernet_port(port: &str) -> bool {
        if is_wifi_port(port) {
            return false;
        }
        let p = port.to_lowercase();
        p.contains("ethernet")
            || p.contains("thunderbolt")
            || p.contains(" lan")
            || p.ends_with("lan")
            || p.contains("usb 10/100")
    }

    fn parse_airport_power(text: &str) -> Option<bool> {
        let token = text
            .trim()
            .rsplit([':', ' '])
            .next()
            .unwrap_or("")
            .trim()
            .to_lowercase();
        match token.as_str() {
            "on" | "yes" | "1" => Some(true),
            "off" | "no" | "0" => Some(false),
            _ => None,
        }
    }

    /// 解析 `ipconfig getsummary <dev>` 的 SSID 字段；未关联时返回 None。
    fn parse_ssid_summary(text: &str) -> Option<String> {
        for line in text.lines() {
            let Some((k, v)) = line.split_once(':') else {
                continue;
            };
            if k.trim() == "SSID" {
                let v = v.trim();
                if !v.is_empty() && !v.eq_ignore_ascii_case("<redacted>") {
                    return Some(v.to_string());
                }
            }
        }
        None
    }

    /// 解析 `networksetup -getairportnetwork <dev>` 的当前网络名；未关联返回 None。
    fn parse_airport_network(text: &str) -> Option<String> {
        for line in text.lines() {
            let line = line.trim();
            if let Some((k, v)) = line.split_once(':') {
                if k.trim().eq_ignore_ascii_case("Current Wi-Fi Network") {
                    let v = v.trim();
                    if !v.is_empty() {
                        return Some(v.to_string());
                    }
                }
            }
        }
        None
    }

    fn parse_preferred_networks(text: &str) -> Vec<String> {
        let mut out = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty()
                || line.ends_with(':')
                || line.starts_with("**")
                || line.to_lowercase().starts_with("preferred networks")
            {
                continue;
            }
            if !out.iter().any(|x: &String| x == line) {
                out.push(line.to_string());
            }
        }
        out
    }

    fn wifi_device() -> Result<(String, String), String> {
        let text = run(NETWORKSETUP, &["-listallhardwareports"])?;
        parse_hardware_ports(&text)
            .into_iter()
            .find(|(port, _)| is_wifi_port(port))
            .ok_or_else(|| "未检测到 Wi-Fi 网卡".to_string())
    }

    fn query_status() -> WifiStatus {
        let (_port, dev) = match wifi_device() {
            Ok(v) => v,
            Err(reason) => {
                return WifiStatus {
                    available: false,
                    reason,
                    ..WifiStatus::default()
                };
            }
        };
        let radio_on = run(NETWORKSETUP, &["-getairportpower", &dev])
            .ok()
            .and_then(|t| parse_airport_power(&t))
            .unwrap_or(true);
        let profiles = run(NETWORKSETUP, &["-listpreferredwirelessnetworks", &dev])
            .map(|t| parse_preferred_networks(&t))
            .unwrap_or_default();
        let connected_ssid = run(IPCONFIG, &["getsummary", &dev])
            .ok()
            .and_then(|t| parse_ssid_summary(&t))
            .or_else(|| {
                run(NETWORKSETUP, &["-getairportnetwork", &dev])
                    .ok()
                    .and_then(|t| parse_airport_network(&t))
            });
        WifiStatus {
            available: true,
            radio_on,
            connected_ssid,
            profiles,
            reason: String::new(),
        }
    }

    pub fn status() -> WifiStatus {
        if let Ok(guard) = WIFI_CACHE.lock() {
            if let Some((at, st)) = guard.as_ref() {
                if at.elapsed() < CACHE_TTL {
                    return st.clone();
                }
            }
        }
        let st = query_status();
        if let Ok(mut guard) = WIFI_CACHE.lock() {
            *guard = Some((Instant::now(), st.clone()));
        }
        st
    }

    fn clear_wifi_cache() {
        if let Ok(mut guard) = WIFI_CACHE.lock() {
            *guard = None;
        }
    }

    pub fn connect(ssid: &str) -> Result<String, String> {
        let target = ssid.trim();
        if target.is_empty() {
            return Err("未指定 Wi-Fi 名称".into());
        }
        let (_port, dev) = wifi_device()?;
        let st = query_status();
        if !st.radio_on {
            return Err("Wi-Fi 开关已关闭，请先在系统菜单栏打开 Wi-Fi".into());
        }
        if !st.profiles.iter().any(|p| p.eq_ignore_ascii_case(target)) {
            return Err(format!(
                "未找到已保存的 Wi-Fi 配置「{target}」，请先在系统里连接并保存该网络"
            ));
        }
        clear_wifi_cache();
        let out = run(NETWORKSETUP, &["-setairportnetwork", &dev, target])?;
        let lower = out.to_lowercase();
        if lower.contains("** error") || lower.contains("could not find") {
            return Err(format!("连接 Wi-Fi 失败：{}", out.trim()));
        }
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(500));
            let cur = query_status();
            if cur
                .connected_ssid
                .as_deref()
                .map(|s| s.eq_ignore_ascii_case(target))
                .unwrap_or(false)
            {
                clear_wifi_cache();
                return Ok(format!("已连接校园 Wi-Fi：{target}"));
            }
        }
        clear_wifi_cache();
        Err(format!(
            "已发出重连请求，但 10 秒内未确认连接到「{target}」"
        ))
    }

    pub fn ethernet_status() -> EthernetStatus {
        if let Ok(guard) = ETH_CACHE.lock() {
            if let Some((at, st)) = guard.as_ref() {
                if at.elapsed() < CACHE_TTL {
                    return st.clone();
                }
            }
        }
        let mut result = EthernetStatus::default();
        if let Ok(text) = run(NETWORKSETUP, &["-listallhardwareports"]) {
            for (port, dev) in parse_hardware_ports(&text) {
                if !is_ethernet_port(&port) {
                    continue;
                }
                let ip = run(IPCONFIG, &["getifaddr", &dev])
                    .ok()
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                if !ip.is_empty() && !ip.starts_with("169.254.") {
                    result.connected = true;
                    result.name = Some(port);
                    break;
                }
            }
        }
        if let Ok(mut guard) = ETH_CACHE.lock() {
            *guard = Some((Instant::now(), result.clone()));
        }
        result
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn parses_ports_and_selects_wifi_and_ethernet() {
            let text = "Hardware Port: Wi-Fi\nDevice: en0\nEthernet Address: aa:bb\n\nHardware Port: Thunderbolt Ethernet Slot 1\nDevice: en5\nEthernet Address: cc:dd\n\nHardware Port: Thunderbolt Bridge\nDevice: bridge0\n";
            let ports = parse_hardware_ports(text);
            assert_eq!(ports[0], ("Wi-Fi".to_string(), "en0".to_string()));
            assert!(is_wifi_port(&ports[0].0));
            assert!(!is_ethernet_port(&ports[0].0));
            assert!(is_ethernet_port(&ports[1].0));
            assert_eq!(ports[1].1, "en5");
        }

        #[test]
        fn parses_power_ssid_and_networks() {
            assert_eq!(parse_airport_power("Wi-Fi Power (en0): On\n"), Some(true));
            assert_eq!(parse_airport_power("Wi-Fi Power (en0): Off\n"), Some(false));
            let summary = "  SSID : HUST-WLAN\n  BSSID : aa:bb\n";
            assert_eq!(parse_ssid_summary(summary).as_deref(), Some("HUST-WLAN"));
            assert_eq!(
                parse_airport_network("Current Wi-Fi Network: HUST-WLAN\n").as_deref(),
                Some("HUST-WLAN")
            );
            assert_eq!(parse_airport_network("You are not associated with an AirPort network.\n"), None);
            let prefs = "Preferred networks on en0:\n\tHUST-WLAN\n\tHome 5G\n\tHUST-WLAN\n";
            assert_eq!(parse_preferred_networks(prefs), vec!["HUST-WLAN", "Home 5G"]);
        }
    }
}

#[cfg(all(not(windows), not(target_os = "macos")))]
mod win {
    use super::WifiStatus;

    pub fn status() -> WifiStatus {
        WifiStatus {
            available: false,
            reason: "当前平台不支持 WLAN 链路自愈".into(),
            ..WifiStatus::default()
        }
    }

    pub fn connect(_ssid: &str) -> Result<String, String> {
        Err("当前平台不支持 WLAN 链路自愈".into())
    }

    pub fn ethernet_status() -> super::EthernetStatus {
        super::EthernetStatus::default()
    }
}

pub fn status() -> WifiStatus {
    win::status()
}

pub fn ethernet_status() -> EthernetStatus {
    win::ethernet_status()
}

pub fn connect(ssid: &str) -> Result<String, String> {
    win::connect(ssid)
}

/// 桌面端校园网本地门控：只读本机 Wi-Fi/有线/IP 状态，不产生任何网络请求。
/// 断网、未连接、家庭/公共 Wi-Fi 或非校园网有线时返回阻断原因。
pub fn campus_block_reason(cfg: &campus_core::config::Config) -> Option<String> {
    let st = status();
    let eth = ethernet_status();
    let ssid = st.connected_ssid.clone().unwrap_or_default();
    let wifi_connected = if st.connected_ssid.is_some() {
        Some(true)
    } else {
        None
    };
    let local = campus_core::net::detect_local_ipv4();
    campus_core::net::campus_network_block_reason(
        wifi_connected,
        &ssid,
        eth.connected,
        cfg.wifi_ssid.trim(),
        &local,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_select_respects_preference_and_campus_hints() {
        let st = WifiStatus {
            available: true,
            radio_on: true,
            connected_ssid: None,
            profiles: vec!["Home_5G".into(), "HUST-WLAN".into()],
            reason: String::new(),
        };
        assert_eq!(auto_select_ssid(&st, "").as_deref(), Some("HUST-WLAN"));
        assert_eq!(auto_select_ssid(&st, "Home_5G").as_deref(), Some("Home_5G"));
        assert_eq!(auto_select_ssid(&st, "Custom").as_deref(), Some("Custom"));

        let connected = WifiStatus {
            connected_ssid: Some("HUST-WLAN".into()),
            ..st
        };
        assert_eq!(auto_select_ssid(&connected, ""), None);
    }

    #[test]
    fn auto_select_avoids_guessing_among_unrelated_profiles() {
        let st = WifiStatus {
            available: true,
            radio_on: true,
            connected_ssid: None,
            profiles: vec!["Cafe".into(), "Neighbor".into()],
            reason: String::new(),
        };
        assert_eq!(auto_select_ssid(&st, ""), None);
        let single = WifiStatus {
            profiles: vec!["CampusWiFi".into()],
            ..st
        };
        assert_eq!(auto_select_ssid(&single, "").as_deref(), Some("CampusWiFi"));
    }
}
