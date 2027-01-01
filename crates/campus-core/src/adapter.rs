//! 声明式学校适配器（Epic D）。
//!
//! 把「某所学校如何探测、如何认证、如何访问自助服务」从散落的 if-else 收敛为
//! 可校验、可测试、可分享的 `SchoolAdapter`（schema v1）。当前内置：
//! - `hust`：华中科技大学 ePortal + 锐捷 SAM+ 自助服务；
//! - 任意 `eportal` 学校：根据 `SchoolProfile` 生成的通用适配器。
//!
//! 校验入口：`validate()`；命令行：`--school-validate <file|hust>` 与 `--school-test`。
//! 合同测试：内置本地 mock 门户，不访问真实校园网即可验证探测/参数提取链路。

use crate::schools::SchoolProfile;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const ADAPTER_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PortalSpec {
    /// 门户根地址，例如 `http://172.18.18.61:8080/eportal/`
    pub base: String,
    /// 门户入口页地址
    pub index_url: String,
    /// 登录方式：目前仅 `eportal`
    #[serde(default = "default_kind_eportal")]
    pub kind: String,
}

fn default_kind_eportal() -> String {
    "eportal".into()
}

/// 自助服务在线设备页的 HTML 解析规则。
///
/// 不同学校可能使用不同的 SAM+ 版本或页面结构；把这组标记沉淀到适配器后，
/// 解析器不再内置 HUST 专有标记，新增学校只需提供自己的字段/模板即可。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeviceParseSpec {
    /// 在线设备表格容器标记（用于区分普通会话与无感认证设备）
    #[serde(default = "default_container_marker")]
    pub container_marker: String,
    /// IP 地址单元格 title 属性标记
    #[serde(default = "default_ip_title_marker")]
    pub ip_title_marker: String,
    /// MAC 地址单元格 title 属性标记
    #[serde(default = "default_mac_title_marker")]
    pub mac_title_marker: String,
    /// 上线时间单元格 title 属性标记
    #[serde(default = "default_online_time_title_marker")]
    pub online_time_title_marker: String,
    /// 无感认证开启时间单元格 title 属性标记
    #[serde(default = "default_nosense_time_title_marker")]
    pub nosense_time_title_marker: String,
    /// 设备分类图标前缀
    #[serde(default = "default_category_prefix")]
    pub category_prefix: String,
    /// 无法识别分类时的默认值
    #[serde(default = "default_category")]
    pub default_category: String,
    /// 设备自定义标签容器标记
    #[serde(default = "default_label_marker")]
    pub label_marker: String,
    /// 设备无名称时的默认展示名
    #[serde(default = "default_device_name")]
    pub default_name: String,
}

fn default_container_marker() -> String { "mainNSDeviceDiv".into() }
fn default_ip_title_marker() -> String { "title=\"IP地址\"".into() }
fn default_mac_title_marker() -> String { "title=\"MAC地址\"".into() }
fn default_online_time_title_marker() -> String { "title=\"上线时间\"".into() }
fn default_nosense_time_title_marker() -> String { "title=\"无感认证的开启时间\"".into() }
fn default_category_prefix() -> String { "<img title=\"".into() }
fn default_category() -> String { "终端".into() }
fn default_label_marker() -> String { "class=\"devicelabel\"".into() }
fn default_device_name() -> String { "我的设备".into() }

impl Default for DeviceParseSpec {
    fn default() -> Self {
        Self {
            container_marker: default_container_marker(),
            ip_title_marker: default_ip_title_marker(),
            mac_title_marker: default_mac_title_marker(),
            online_time_title_marker: default_online_time_title_marker(),
            nosense_time_title_marker: default_nosense_time_title_marker(),
            category_prefix: default_category_prefix(),
            default_category: default_category(),
            label_marker: default_label_marker(),
            default_name: default_device_name(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SelfServiceSpec {
    /// 自助服务根地址（可以带或不带 `/selfservice/` 后缀）
    pub base: String,
    /// 在线设备列表页相对路径（旧版兼容字段）
    #[serde(default = "default_device_list_path")]
    pub device_list_path: String,
    /// 登录页相对路径
    #[serde(default = "default_login_path")]
    pub login_path: String,
    /// 页面编码（`gbk` / `utf-8`）
    #[serde(default = "default_encoding")]
    pub encoding: String,
    /// 在线设备列表页实际请求路径（相对于自助服务根地址）
    #[serde(default = "default_device_page_path")]
    pub device_page_path: String,
    /// SAM 登录表单页相对路径
    #[serde(default = "default_login_form_path")]
    pub login_form_path: String,
    /// SAM 登录提交相对路径
    #[serde(default = "default_login_judge_path")]
    pub login_judge_path: String,
    /// 统一身份认证入口相对路径
    #[serde(default = "default_sso_path")]
    pub sso_path: String,
    /// 设备操作 AJAX 路径模板，`{method}` 会被替换为方法名
    #[serde(default = "default_ajax_path")]
    pub ajax_path: String,
    /// 请求设备页时携带的 Referer 相对路径
    #[serde(default = "default_referer_path")]
    pub referer_path: String,
    /// CAS 登录地址模板，`{service}` 会被替换为 URL 编码后的 SSO 地址
    #[serde(default = "default_cas_login_url_template")]
    pub cas_login_url_template: String,
    /// 在线设备页 HTML 解析规则
    #[serde(default)]
    pub device_parse: DeviceParseSpec,
}

fn default_device_list_path() -> String {
    "/selfservice/onlinedevice_list.jsp".into()
}
fn default_login_path() -> String {
    "/selfservice/index.jsp".into()
}
fn default_encoding() -> String {
    "gbk".into()
}
fn default_device_page_path() -> String {
    "/module/webcontent/web/onlinedevice_list_hk.jsf".into()
}
fn default_login_form_path() -> String {
    "/module/scgroup/web/login_self_hk.jsf".into()
}
fn default_login_judge_path() -> String {
    "/module/scgroup/web/login_judge.jsf".into()
}
fn default_sso_path() -> String {
    "/module/scgroup/web/sso.jsf".into()
}
fn default_ajax_path() -> String {
    "/module/userself/web/userself_ajax.jsf?methodName={method}".into()
}
fn default_referer_path() -> String {
    "/module/scgroup/web/".into()
}
fn default_cas_login_url_template() -> String {
    "http://pass.hust.edu.cn/cas/login?service={service}".into()
}

impl Default for SelfServiceSpec {
    fn default() -> Self {
        Self {
            base: String::new(),
            device_list_path: default_device_list_path(),
            login_path: default_login_path(),
            encoding: default_encoding(),
            device_page_path: default_device_page_path(),
            login_form_path: default_login_form_path(),
            login_judge_path: default_login_judge_path(),
            sso_path: default_sso_path(),
            ajax_path: default_ajax_path(),
            referer_path: default_referer_path(),
            cas_login_url_template: default_cas_login_url_template(),
            device_parse: DeviceParseSpec::default(),
        }
    }
}

impl SelfServiceSpec {
    /// 规范化后的自助服务根地址（始终以 `/selfservice/` 结尾）。
    pub fn normalized_base(&self) -> String {
        let mut s = self.base.trim().trim_end_matches('/').to_string();
        if s.is_empty() {
            return String::new();
        }
        if !s.ends_with("/selfservice") && !s.contains("/selfservice/") {
            s.push_str("/selfservice");
        }
        s.push('/');
        s
    }

    /// 拼接相对于自助服务根地址的路径（自动处理前导斜杠）。
    pub fn endpoint(&self, path: &str) -> String {
        format!("{}{}", self.normalized_base(), path.trim_start_matches('/'))
    }

    pub fn cas_login_url(&self, sso: &str) -> String {
        self.cas_login_url_template
            .replace("{service}", &crate::net::enc_component(sso))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SchoolAdapter {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub short: String,
    pub portal: PortalSpec,
    #[serde(default)]
    pub self_service: Option<SelfServiceSpec>,
    /// 在线探测目标（按顺序尝试）
    pub probes: Vec<String>,
    /// 命中该标记即判定在线
    pub online_marker: String,
    /// 可选的自助服务/设备 API 地址
    #[serde(default)]
    pub device_api: Option<String>,
    /// 认证协议标识
    #[serde(default = "default_kind_eportal")]
    pub auth_mode: String,
    /// 品牌色等扩展参数
    #[serde(default)]
    pub extra: BTreeMap<String, String>,
}

impl SchoolAdapter {
    /// 通用 ePortal 适配器：由学校档案推导。
    pub fn from_profile(p: &SchoolProfile) -> Self {
        let auth_mode = if p.auth_mode.trim().is_empty() {
            "eportal".into()
        } else {
            p.auth_mode.trim().to_string()
        };
        let self_service = if p.self_service.trim().is_empty() {
            None
        } else {
            Some(SelfServiceSpec {
                base: p.self_service.trim().to_string(),
                ..SelfServiceSpec::default()
            })
        };
        Self {
            schema_version: ADAPTER_SCHEMA_VERSION,
            id: p.id.clone(),
            name: p.name.clone(),
            short: p.short.clone(),
            portal: PortalSpec {
                base: p.portal_base.clone(),
                index_url: p.portal_url.clone(),
                kind: "eportal".into(),
            },
            self_service,
            probes: p.check_targets.clone(),
            online_marker: p.online_marker.clone(),
            device_api: p.device_api.clone(),
            auth_mode,
            extra: BTreeMap::new(),
        }
    }

    /// 内置学校适配器（当前仅 HUST）。
    pub fn builtin(id: &str) -> Option<Self> {
        if id.eq_ignore_ascii_case("hust") {
            Some(Self::hust())
        } else {
            None
        }
    }

    pub fn hust() -> Self {
        let mut a = Self::from_profile(&crate::schools::hust());
        a.self_service = Some(SelfServiceSpec {
            base: "http://myself.hust.edu.cn:8080".into(),
            ..SelfServiceSpec::default()
        });
        a
    }

    /// 转回 `SchoolProfile`，便于复用现有 UI/持久化链路。
    pub fn to_profile(&self) -> SchoolProfile {
        SchoolProfile {
            id: self.id.clone(),
            name: self.name.clone(),
            short: self.short.clone(),
            en: String::new(),
            primary: 0x004B84,
            accent: 0xD20B17,
            portal_base: self.portal.base.clone(),
            portal_url: self.portal.index_url.clone(),
            self_service: self
                .self_service
                .as_ref()
                .map(|s| s.base.clone())
                .unwrap_or_default(),
            check_targets: self.probes.clone(),
            online_marker: self.online_marker.clone(),
            logo_source: String::new(),
            logo_path: None,
            auth_mode: self.auth_mode.clone(),
            device_api: self.device_api.clone(),
            custom: self.id != "hust",
        }
    }

    /// 静态校验：返回所有问题，空 Vec 表示可用。
    pub fn validate(&self) -> Vec<String> {
        let mut errs = Vec::new();
        if self.schema_version != ADAPTER_SCHEMA_VERSION {
            errs.push(format!(
                "schema_version 必须为 {ADAPTER_SCHEMA_VERSION}，当前为 {}",
                self.schema_version
            ));
        }
        if self.id.trim().is_empty() || crate::schools::safe_id(&self.id) != self.id {
            errs.push("id 只能包含字母、数字、下划线和连字符，且不能为空".into());
        }
        if self.name.trim().is_empty() {
            errs.push("name 不能为空".into());
        }
        if !is_http_url(&self.portal.base) {
            errs.push(format!("portal.base 必须是 http(s) 地址：{}", self.portal.base));
        }
        if !is_http_url(&self.portal.index_url) {
            errs.push(format!("portal.index_url 必须是 http(s) 地址：{}", self.portal.index_url));
        }
        if self.probes.is_empty() {
            errs.push("probes 至少需要一个在线探测地址".into());
        }
        let mut seen_probes = std::collections::BTreeSet::new();
        for p in &self.probes {
            if !is_http_url(p) {
                errs.push(format!("probes 包含非法地址：{p}"));
            }
            if !seen_probes.insert(p.trim().to_ascii_lowercase()) {
                errs.push(format!("probes 存在重复地址：{p}"));
            }
        }
        if self.online_marker.trim().is_empty() {
            errs.push("online_marker 不能为空".into());
        }
        if let Some(ss) = &self.self_service {
            if !is_http_url(&ss.base) {
                errs.push(format!("self_service.base 必须是 http(s) 地址：{}", ss.base));
            }
            if !matches!(ss.encoding.to_ascii_lowercase().as_str(), "gbk" | "utf-8" | "utf8") {
                errs.push(format!("self_service.encoding 不受支持：{}", ss.encoding));
            }
            if ss.device_page_path.trim().is_empty() || !ss.device_page_path.trim().starts_with('/') {
                errs.push("self_service.device_page_path 必须以 / 开头且不能为空".into());
            }
            if ss.sso_path.trim().is_empty() || !ss.sso_path.trim().starts_with('/') {
                errs.push("self_service.sso_path 必须以 / 开头且不能为空".into());
            }
            if ss.login_form_path.trim().is_empty() || !ss.login_form_path.trim().starts_with('/') {
                errs.push("self_service.login_form_path 必须以 / 开头且不能为空".into());
            }
            if ss.login_judge_path.trim().is_empty() || !ss.login_judge_path.trim().starts_with('/') {
                errs.push("self_service.login_judge_path 必须以 / 开头且不能为空".into());
            }
            if !ss.ajax_path.contains("{method}") {
                errs.push("self_service.ajax_path 必须包含 {method} 占位符".into());
            }
            if ss.cas_login_url_template.trim().is_empty()
                || !ss.cas_login_url_template.contains("{service}")
            {
                errs.push("self_service.cas_login_url_template 必须包含 {service} 占位符".into());
            }
            let dp = &ss.device_parse;
            if dp.container_marker.trim().is_empty()
                || dp.ip_title_marker.trim().is_empty()
                || dp.mac_title_marker.trim().is_empty()
            {
                errs.push("self_service.device_parse 的容器/IP/MAC 标记不能为空".into());
            }
        }
        if let Some(api) = &self.device_api {
            if !api.trim().is_empty() && !is_http_url(api) {
                errs.push(format!("device_api 必须是 http(s) 地址：{api}"));
            }
        }
        errs
    }

    /// 校验 JSON 文本并解析为适配器。
    pub fn parse_and_validate(text: &str) -> Result<Self, Vec<String>> {
        let adapter: SchoolAdapter = serde_json::from_str(text)
            .map_err(|e| vec![format!("适配器 JSON 解析失败：{e}")])?;
        let errs = adapter.validate();
        if errs.is_empty() {
            Ok(adapter)
        } else {
            Err(errs)
        }
    }

    /// 从自然语言描述编译适配器草案（D5 AI 配置编译器的离线确定性版本）。
    /// 自动提取首个 http(s) 地址作为门户、提取 `xx大学/学院/学校` 作为名称；
    /// 生成后仍必须通过 `validate()` 与人工确认才可导入。
    pub fn compile_draft(description: &str) -> Self {
        Self::compile_draft_report(description).0
    }

    /// 从自然语言描述生成适配器草案，同时返回需要人工确认的提示。
    pub fn compile_draft_report(description: &str) -> (Self, Vec<String>) {
        let urls = extract_all_urls(description);
        let mut notes = Vec::new();
        let portal_url = urls.first().cloned().unwrap_or_default();
        let base = normalize_portal_base(&portal_url);
        let index_url = if base.is_empty() {
            String::new()
        } else if base.contains("/eportal/") {
            format!("{base}index.jsp")
        } else {
            format!("{base}eportal/index.jsp")
        };
        if !portal_url.is_empty() && !portal_url.contains("eportal") {
            notes.push("未在门户地址中识别到 /eportal/，已按 ePortal 约定补全 /eportal/index.jsp，请核验".into());
        }

        let mentions_self = description.contains("自助")
            || description.to_ascii_lowercase().contains("selfservice");
        let self_url = urls
            .iter()
            .skip(1)
            .find(|u| {
                let low = u.to_ascii_lowercase();
                low.contains("selfservice") || low.contains("myself") || mentions_self
            })
            .cloned()
            .or_else(|| {
                urls.iter().skip(1).next().cloned().filter(|_| mentions_self)
            });
        let self_service = self_url.as_ref().map(|u| SelfServiceSpec {
            base: normalize_self_service_base(u),
            ..SelfServiceSpec::default()
        });
        if self_service.is_some() {
            notes.push("已识别自助服务地址，默认沿用 SAM/ePortal 标准路径与 HUST 页面标记，请按目标学校实际页面核对".into());
        } else {
            notes.push("未识别到自助服务地址；如学校提供在线设备管理，请补充 self_service 配置".into());
        }

        let name = extract_school_name(description).unwrap_or_else(|| "新学校".into());
        if name == "新学校" {
            notes.push("未识别到学校名称，已暂用“新学校”，请手动修改 id/name/short".into());
        }
        let mut id = crate::schools::safe_id(&name);
        if id.chars().all(|c| c == '_' || c == '-' || c.is_ascii_digit()) {
            // 纯中文校名经 ASCII 规范化后会全是下划线，生成稳定的短哈希 ID 便于选择与落盘
            let mut hash: u32 = 0x811c_9dc5;
            for b in name.as_bytes() {
                hash ^= *b as u32;
                hash = hash.wrapping_mul(0x0100_0193);
            }
            id = format!("school-{hash:08x}");
            notes.push(format!("已自动生成学校 ID「{id}」，可按需改为更易记的字母/数字标识"));
        }
        let mut probes = vec![
            "http://www.msftconnecttest.com/connecttest.txt".to_string(),
            "http://www.baidu.com".to_string(),
        ];
        probes.dedup();
        let auth_mode = if description.contains("portal") && description.contains("cas") {
            "portal+cas".to_string()
        } else {
            "eportal".into()
        };
        if auth_mode != "eportal" {
            notes.push(format!("根据描述推断 auth_mode={auth_mode}，请确认门户登录接口是否兼容 ePortal"));
        }
        notes.push("online_marker 默认使用 Microsoft Connect Test；如学校使用自定义在线检测页，请修改探测地址与标记".into());
        if !urls.is_empty() {
            notes.push("请用目标学校真实抓包/响应测试 probes 与 online_marker 后再发布".into());
        }
        let adapter = Self {
            schema_version: ADAPTER_SCHEMA_VERSION,
            id,
            name: name.clone(),
            short: name,
            portal: PortalSpec {
                base,
                index_url,
                kind: "eportal".into(),
            },
            self_service,
            probes,
            online_marker: "Microsoft Connect Test".into(),
            device_api: None,
            auth_mode,
            extra: BTreeMap::new(),
        };
        if adapter.portal.base.is_empty() {
            notes.push("未识别到 http(s) 门户地址，请补充 portal.base 与 portal.index_url".into());
        }
        (adapter, notes)
    }
}

/// 运行内置合同自检（本地回环 mock 门户，不访问真实校园网）。
/// 供 `--school-test` 与 CI 使用；返回逐项检查结果。
pub fn self_test_local() -> Result<Vec<String>, String> {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::Duration;

    let mut report = Vec::new();
    let hust = SchoolAdapter::hust();
    let errs = hust.validate();
    if !errs.is_empty() {
        return Err(format!("内置 hust 适配器校验失败：{errs:?}"));
    }
    report.push("内置 hust 适配器静态校验通过".to_string());

    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("mock 门户监听失败：{e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let handle = std::thread::spawn(move || {
        for _ in 0..2 {
            let Ok((mut stream, _)) = listener.accept() else { break };
            let mut buf = [0u8; 2048];
            let n = stream.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]);
            let resp = if req.starts_with("GET /eportal") {
                "HTTP/1.1 302 Found\r\nLocation: http://10.0.0.1/eportal/index.jsp?wlanuserip=10.1.2.3&wlanacip=10.0.0.1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
            } else {
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 22\r\nConnection: close\r\n\r\nMicrosoft Connect Test".to_string()
            };
            let _ = stream.write_all(resp.as_bytes());
        }
    });
    let resp = crate::net::http_req_lenient(
        &format!("http://127.0.0.1:{port}/eportal/index.jsp"),
        "GET",
        &[],
        &[],
        Duration::from_secs(3),
        4096,
    )
    .map_err(|e| format!("mock 门户请求失败：{e}"))?;
    let qs = crate::net::query_from_text(&resp.location);
    if !qs.contains("wlanuserip=") {
        return Err(format!("mock 门户 queryString 提取失败：HTTP {} location={}", resp.status, resp.location));
    }
    report.push(format!("mock 门户 302 queryString 提取通过（HTTP {}）", resp.status));
    let online = crate::net::http_req_lenient(
        &format!("http://127.0.0.1:{port}/connecttest.txt"),
        "GET",
        &[],
        &[],
        Duration::from_secs(3),
        4096,
    )
    .map_err(|e| format!("mock 探测目标请求失败：{e}"))?;
    if !String::from_utf8_lossy(&online.body).contains("Microsoft Connect Test") {
        return Err("mock 在线标记校验失败".into());
    }
    report.push("mock 在线标记校验通过".to_string());
    let _ = handle.join();
    Ok(report)
}

fn is_http_url(s: &str) -> bool {
    let t = s.trim();
    (t.starts_with("http://") && t.len() > 7) || (t.starts_with("https://") && t.len() > 8)
}

fn extract_all_urls(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for token in text.split_whitespace() {
        let candidate = token.trim_matches(|c: char| {
            matches!(c, '，' | ',' | '。' | '；' | ';' | '）' | ')' | '（' | '(' | '"' | '\'' | '“' | '”')
        });
        if is_http_url(candidate) {
            let mut url = candidate.trim_end_matches('/').to_string();
            if url.is_empty() {
                continue;
            }
            if !out.iter().any(|u: &String| u.eq_ignore_ascii_case(&url)) {
                out.push(std::mem::take(&mut url));
            }
        }
    }
    out
}

fn normalize_portal_base(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut s = trimmed.split(['?', '#']).next().unwrap_or(trimmed).trim_end_matches('/').to_string();
    if s.to_ascii_lowercase().ends_with("/index.jsp") {
        if let Some(pos) = s.rfind('/') {
            s.truncate(pos);
        }
    }
    if s.is_empty() {
        return String::new();
    }
    format!("{s}/")
}

fn normalize_self_service_base(url: &str) -> String {
    let mut s = url.trim().trim_end_matches('/').to_string();
    if s.to_ascii_lowercase().ends_with("/selfservice") {
        s.truncate(s.len() - "/selfservice".len());
    }
    s.trim_end_matches('/').to_string()
}

fn extract_school_name(text: &str) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    for i in 0..chars.len() {
        let is_end = (chars[i] == '大' && chars.get(i + 1) == Some(&'学'))
            || (chars[i] == '学' && chars.get(i + 1) == Some(&'院'));
        if is_end {
            let end = (i + 1).min(chars.len() - 1);
            let start = end.saturating_sub(10);
            let seg: String = chars[start..=end].iter().collect();
            let cut = seg
                .rfind(|c: char| matches!(c, ' ' | '，' | ',' | '：' | ':' | '是' | '为' | '用' | '在'))
                .map(|idx| &seg[idx + seg[idx..].chars().next().map(|c| c.len_utf8()).unwrap_or(1)..])
                .unwrap_or(seg.as_str());
            let name = cut.trim();
            if name.chars().count() >= 2 {
                return Some(name.to_string());
            }
        }
    }
    None
}

/// 本地 mock 门户合同测试（不触网）：
/// 启动一个回环 HTTP 服务，模拟 ePortal 302 下发 queryString 与外网在线探测页。
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::Duration;

    fn spawn_mock_portal() -> (u16, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            for _ in 0..2 {
                let Ok((mut stream, _)) = listener.accept() else { break };
                let mut buf = [0u8; 2048];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let resp = if req.starts_with("GET /eportal") {
                    "HTTP/1.1 302 Found\r\nLocation: http://10.0.0.1/eportal/index.jsp?wlanuserip=10.1.2.3&wlanacip=10.0.0.1&wlanacname=ac1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                } else {
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 22\r\nConnection: close\r\n\r\nMicrosoft Connect Test".to_string()
                };
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        (port, handle)
    }

    #[test]
    fn builtin_hust_adapter_is_valid_and_round_trips() {
        let a = SchoolAdapter::hust();
        assert!(a.validate().is_empty(), "{:?}", a.validate());
        let p = a.to_profile();
        assert_eq!(p.id, "hust");
        assert_eq!(p.portal_base, a.portal.base);
        let json = serde_json::to_string(&a).unwrap();
        let parsed = SchoolAdapter::parse_and_validate(&json).unwrap();
        assert_eq!(parsed, a);
    }

    #[test]
    fn validation_reports_all_structural_errors() {
        let bad = SchoolAdapter {
            schema_version: 9,
            id: "bad id!".into(),
            name: String::new(),
            short: String::new(),
            portal: PortalSpec {
                base: "ftp://x".into(),
                index_url: "nope".into(),
                kind: "eportal".into(),
            },
            self_service: Some(SelfServiceSpec {
                base: "x".into(),
                device_list_path: "/".into(),
                login_path: "/".into(),
                encoding: "latin1".into(),
                ..SelfServiceSpec::default()
            }),
            probes: vec!["not-a-url".into()],
            online_marker: String::new(),
            device_api: Some("bad".into()),
            auth_mode: "eportal".into(),
            extra: BTreeMap::new(),
        };
        let errs = bad.validate();
        assert!(errs.len() >= 8, "{errs:?}");
        assert!(errs.iter().any(|e| e.contains("schema_version")));
        assert!(errs.iter().any(|e| e.contains("encoding")));
    }

    #[test]
    fn mock_portal_contract_extracts_query_and_online_marker() {
        let (port, handle) = spawn_mock_portal();
        let mut a = SchoolAdapter::hust();
        a.portal.base = format!("http://127.0.0.1:{port}/eportal/");
        a.portal.index_url = format!("http://127.0.0.1:{port}/eportal/index.jsp");
        a.probes = vec![format!("http://127.0.0.1:{port}/connecttest.txt")];
        assert!(a.validate().is_empty());
        let resp = crate::net::http_req_lenient(
            &a.portal.index_url,
            "GET",
            &[],
            &[],
            Duration::from_secs(3),
            4096,
        )
        .unwrap();
        assert_eq!(resp.status, 302);
        let qs = crate::net::query_from_text(&resp.location);
        assert!(qs.contains("wlanuserip="), "{qs}");
        let online = crate::net::http_req_lenient(
            &a.probes[0],
            "GET",
            &[],
            &[],
            Duration::from_secs(3),
            4096,
        )
        .unwrap();
        assert!(String::from_utf8_lossy(&online.body).contains(&a.online_marker));
        handle.join().unwrap();
    }

    #[test]
    fn compile_draft_extracts_url_and_school_name() {
        let a = SchoolAdapter::compile_draft("帮我接入 武汉理工大学 门户是 http://10.1.1.1:8080/eportal/ 的校园网");
        assert_eq!(a.name, "武汉理工大学");
        assert!(a.id.starts_with("school-"), "中文校名不应生成全下划线 ID：{}", a.id);
        assert_eq!(a.portal.base, "http://10.1.1.1:8080/eportal/");
        assert!(a.validate().is_empty(), "{:?}", a.validate());
    }

    #[test]
    fn compile_draft_extracts_self_service_and_normalizes_full_index_url() {
        let (a, notes) = SchoolAdapter::compile_draft_report(
            "接入 华中农业大学，门户 http://10.2.2.2/eportal/index.jsp?wlanuserip=1，自助服务 http://myself.example.edu.cn:8080/selfservice/",
        );
        assert_eq!(a.name, "华中农业大学");
        assert!(a.id.starts_with("school-"), "中文校名不应生成全下划线 ID：{}", a.id);
        assert_eq!(a.portal.base, "http://10.2.2.2/eportal/");
        assert_eq!(a.portal.index_url, "http://10.2.2.2/eportal/index.jsp");
        let ss = a.self_service.as_ref().unwrap();
        assert_eq!(ss.base, "http://myself.example.edu.cn:8080");
        assert_eq!(ss.normalized_base(), "http://myself.example.edu.cn:8080/selfservice/");
        assert!(ss.endpoint("/module/webcontent/web/onlinedevice_list_hk.jsf").ends_with("/selfservice/module/webcontent/web/onlinedevice_list_hk.jsf"));
        assert!(a.validate().is_empty(), "{:?}", a.validate());
        assert!(!notes.is_empty());
    }

    #[test]
    fn adapter_validation_rejects_duplicate_probes_and_bad_templates() {
        let mut a = SchoolAdapter::hust();
        a.probes.push(a.probes[0].clone());
        let ss = a.self_service.as_mut().unwrap();
        ss.ajax_path = "/ajax".into();
        ss.cas_login_url_template = "http://cas/login".into();
        ss.device_page_path = "no-slash".into();
        let errs = a.validate();
        assert!(errs.iter().any(|e| e.contains("重复")), "{errs:?}");
        assert!(errs.iter().any(|e| e.contains("ajax_path")), "{errs:?}");
        assert!(errs.iter().any(|e| e.contains("cas_login_url_template")), "{errs:?}");
        assert!(errs.iter().any(|e| e.contains("device_page_path")), "{errs:?}");
    }
}
