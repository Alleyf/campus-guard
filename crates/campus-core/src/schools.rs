//! 学校档案层：内置学校 + 用户手动新增学校（persisted in schools.json）。
//! 每所学校的门户、探针、品牌色与校徽资源独立配置，切换学校时进程与窗口图标同步切换。

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const HUST_SVG: &[u8] = include_bytes!("../../../assets/hust_logo.svg");
/// 内置学校高清校徽（透明底 PNG，640px 长边），供移动端总览页展示当前校园网身份
pub const HUST_LOGO_PNG: &[u8] = include_bytes!("../../../assets/school_logo_hust.png");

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

    /// 返回可直接用于 Android Bitmap / iOS UIImage 的高清 PNG 校徽。
    /// 自定义学校的 SVG 校徽会按 512px 光栅化；内置学校直接使用预渲染高清 PNG。
    pub fn logo_png_bytes(&self) -> Option<Vec<u8>> {
        if !self.custom {
            return Some(HUST_LOGO_PNG.to_vec());
        }
        let bytes = self.logo_bytes()?;
        if bytes.starts_with(b"\x89PNG") || bytes.starts_with(b"\xff\xd8\xff") {
            return Some(bytes);
        }
        let opts = resvg::usvg::Options::default();
        let tree = resvg::usvg::Tree::from_data(
            &bytes,
            &opts,
            &resvg::usvg::Resolvers::default(),
        )
        .ok()?;
        let size = tree.size();
        let max_side = size.width().max(size.height());
        if max_side <= 0.0 {
            return None;
        }
        let scale = 512.0 / max_side;
        let w = (size.width() * scale).ceil() as u32;
        let h = (size.height() * scale).ceil() as u32;
        let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        pixmap.encode_png().ok()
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
        portal_url: "http://172.18.18.61:8080/eportal/index.jsp".into(),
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
    let path = schools_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, serde_json::to_string_pretty(&custom).unwrap())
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
