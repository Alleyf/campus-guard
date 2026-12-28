//! 学校档案层：内置学校 + 用户手动新增学校（persisted in schools.json）。
//! 每所学校的门户、探针、品牌色与校徽资源独立配置，切换学校时进程与窗口图标同步切换。

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const HUST_SVG: &[u8] = include_bytes!("../../../assets/hust_logo.svg");

#[derive(Clone, Serialize, Deserialize)]
pub struct SchoolProfile {
    pub id: String,
    pub name: String,
    pub short: String,
    pub en: String,
    pub primary: u32,
    pub accent: u32,
    pub portal_base: String,
    pub portal_url: String,
    pub self_service: String,
    pub check_targets: Vec<String>,
    pub online_marker: String,
    pub logo_source: String,
    /// 自定义校徽文件路径（SVG / PNG / ICO），None 表示使用内置矢量校徽
    #[serde(default)]
    pub logo_path: Option<String>,
    /// 认证协议标识：eportal = 锐捷 SAM+ ePortal；其他值由 Agent 扩展适配器
    #[serde(default = "default_auth_mode")]
    pub auth_mode: String,
    #[serde(default)]
    pub device_api: Option<String>,
    #[serde(default)]
    pub custom: bool,
}

fn default_auth_mode() -> String {
    "eportal".into()
}

impl SchoolProfile {
    pub fn logo_bytes(&self) -> Option<Vec<u8>> {
        if !self.custom {
            return Some(HUST_SVG.to_vec());
        }
        let path = self.logo_path.as_deref()?.trim();
        if path.is_empty() {
            return None;
        }
        std::fs::read(resolve_logo_path(path)).ok()
    }
}

pub fn hust() -> SchoolProfile {
    SchoolProfile {
        id: "hust".into(),
        name: "华中科技大学".into(),
        short: "华科大".into(),
        en: "Huazhong University of Science and Technology".into(),
        primary: 0x004B84, // 华科蓝，vi.hust.edu.cn
        accent: 0xD20B17,  // 华科红
        portal_base: "http://172.18.18.61:8080/eportal/".into(),
        portal_url: "http://172.18.18.61:8080/eportal/index.jsp?wlanuserip=282ea181fb8ddb1c3b31109cdcac1062&wlanacname=31e4a47743279bf6ea846721f186502e&ssid=&nasip=bf154bd7033a365bc1f2795dda2e9033&snmpagentip=&mac=818e406a058b61785560ff1aeadc0803&t=wireless-v2&url=c9673a58c390d256016fcd5e988d3caf65b35707911972c279f763c4cfe3fad1&apmac=&nasid=31e4a47743279bf6ea846721f186502e&vid=0007d43cd32e9c16&port=26ef2a2baeda521b&nasportid=5b9da5b08a53a540806c821ff7c1438192809f271e1b10c359576d3e80119982".into(),
        self_service: "http://myself.hust.edu.cn".into(),
        check_targets: vec![
            "http://www.msftconnecttest.com/connecttest.txt".into(),
            "http://www.baidu.com".into(),
        ],
        online_marker: "Microsoft Connect Test".into(),
        logo_source: "https://www.urongda.com/logos/4142010487（同源矢量校徽）".into(),
        logo_path: None,
        auth_mode: "eportal".into(),
        device_api: None,
        custom: false,
    }
}

pub fn schools_path() -> PathBuf {
    crate::config::data_dir().join("schools.json")
}

fn resolve_logo_path(path: &str) -> PathBuf {
    let p = PathBuf::from(path);
    if p.is_absolute() {
        return p;
    }
    let base = crate::config::data_dir();
    let candidate = base.join(&p);
    if candidate.exists() {
        candidate
    } else {
        PathBuf::from(path)
    }
}

/// 内置学校 + 用户手动添加学校；自定义档案损坏时自动忽略而不影响启动
pub fn load_all() -> Vec<SchoolProfile> {
    let mut list = vec![hust()];
    if let Ok(text) = std::fs::read_to_string(schools_path()) {
        if let Ok(custom) = serde_json::from_str::<Vec<SchoolProfile>>(&text) {
            for mut s in custom {
                if s.id.trim().is_empty() || s.name.trim().is_empty() {
                    continue;
                }
                if s.id == "hust" {
                    continue;
                }
                s.custom = true;
                if s.auth_mode.trim().is_empty() {
                    s.auth_mode = "eportal".into();
                }
                list.push(s);
            }
        }
    }
    list
}

pub fn save_custom(all: &[SchoolProfile]) -> std::io::Result<()> {
    let custom: Vec<&SchoolProfile> = all.iter().filter(|s| s.custom).collect();
    std::fs::write(schools_path(), serde_json::to_string_pretty(&custom).unwrap())
}

pub fn find<'a>(all: &'a [SchoolProfile], id: &str) -> Option<&'a SchoolProfile> {
    all.iter().find(|s| s.id == id)
}

pub fn safe_id(id: &str) -> String {
    let mut out = String::new();
    for c in id.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            out.push(c);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "custom".into()
    } else {
        out
    }
}
