//! 矢量校徽光栅化、每校进程图标与剪贴板工具。
//! 窗口 / 托盘图标走 resvg 实时渲染；进程图标通过给当前 exe 的副本替换 RT_ICON 资源实现，
//! 因此每个学校都有独立的可执行文件，任务管理器与资源管理器显示对应校徽。

use crate::schools::{safe_id, SchoolProfile};
use resvg::{tiny_skia, usvg};
use std::ffi::c_void;
use std::path::PathBuf;

const ICON_SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];

/// 产品品牌矢量标志（与学校校徽分层呈现）
pub const BRAND_SVG: &[u8] = include_bytes!("../assets/brand/brand_mark.svg");

pub fn brand_bitmap(size: u32) -> cpui::Bitmap {
    let rgba = logo_rgba(BRAND_SVG, size).expect("embedded vector brand mark");
    cpui::Bitmap::from_rgba(size, size, rgba).expect("brand bitmap")
}

/// SVG / PNG / ICO -> 指定尺寸的直通 RGBA（size×size，等比居中，透明底）
pub fn logo_rgba(bytes: &[u8], size: u32) -> Option<Vec<u8>> {
    let svg = if bytes.starts_with(b"<") || bytes.starts_with(b"<?xml") {
        bytes.to_vec()
    } else {
        // 位图包装成 SVG <image>，复用 resvg 的缩放与透明合成
        let mime = if bytes.starts_with(b"\x89PNG") {
            "image/png"
        } else if bytes.starts_with(b"\xff\xd8") {
            "image/jpeg"
        } else if bytes.starts_with(b"GIF8") {
            "image/gif"
        } else {
            "image/png"
        };
        use std::fmt::Write;
        let mut b64 = String::new();
        for &b in bytes {
            write!(b64, "{:02X}", b).ok()?;
        }
        // 简单 hex -> base64（无额外依赖）
        let table = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let raw: Vec<u8> = b64
            .as_bytes()
            .chunks(2)
            .map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap_or("0"), 16).unwrap_or(0))
            .collect();
        let mut out = String::new();
        for chunk in raw.chunks(3) {
            let n = (chunk[0] as u32) << 16
                | (chunk.get(1).copied().unwrap_or(0) as u32) << 8
                | chunk.get(2).copied().unwrap_or(0) as u32;
            out.push(table[((n >> 18) & 63) as usize] as char);
            out.push(table[((n >> 12) & 63) as usize] as char);
            out.push(if chunk.len() > 1 { table[((n >> 6) & 63) as usize] as char } else { '=' });
            out.push(if chunk.len() > 2 { table[(n & 63) as usize] as char } else { '=' });
        }
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{size}\" height=\"{size}\" viewBox=\"0 0 {size} {size}\"><image href=\"data:{mime};base64,{out}\" width=\"{size}\" height=\"{size}\" preserveAspectRatio=\"xMidYMid meet\"/></svg>"
        )
        .into_bytes()
    };

    let opts = usvg::Options::default();
    let resolvers = usvg::Resolvers::default();
    let tree = usvg::Tree::from_data(&svg, &opts, &resolvers).ok()?;
    let s = tree.size();
    if s.width() <= 0.0 || s.height() <= 0.0 {
        return None;
    }
    // 超采样渲染，再按内容边界裁剪并面积平均降采样：16px 托盘图标也能保持矢量级锐利
    let hi = (size * 4).clamp(128, 1024);
    let scale = (hi as f32 / s.width()).min(hi as f32 / s.height());
    let tx = (hi as f32 - s.width() * scale) * 0.5;
    let ty = (hi as f32 - s.height() * scale) * 0.5;
    let mut pixmap = tiny_skia::Pixmap::new(hi, hi)?;
    resvg::render(&tree, tiny_skia::Transform::from_translate(tx, ty).post_scale(scale, scale), &mut pixmap.as_mut());

    // resvg 输出预乘 alpha；转换为直通 alpha 并求有效内容边界
    let src = pixmap.data();
    let mut hi_rgba = vec![0u8; (hi * hi * 4) as usize];
    let mut min_x = hi;
    let mut min_y = hi;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    for y in 0..hi {
        for x in 0..hi {
            let si = ((y * hi + x) * 4) as usize;
            let a = src[si + 3] as u32;
            if a == 0 {
                continue;
            }
            let di = si;
            if a == 255 {
                hi_rgba[di..di + 4].copy_from_slice(&src[si..si + 4]);
            } else {
                for c in 0..3 {
                    hi_rgba[di + c] = ((src[si + c] as u32 * 255 + a / 2) / a).min(255) as u8;
                }
                hi_rgba[di + 3] = a as u8;
            }
            if a > 4 {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if max_x <= min_x || max_y <= min_y {
        return Some(vec![0u8; (size * size * 4) as usize]);
    }
    // 裁剪到内容正方形（留少量边距），居中后面积平均缩放到目标尺寸
    let bw = max_x - min_x + 1;
    let bh = max_y - min_y + 1;
    let pad = ((bw.max(bh) as f32) * 0.02).ceil() as u32;
    let side = (bw.max(bh) + pad * 2).min(hi);
    let cx = (min_x + max_x + 1) / 2;
    let cy = (min_y + max_y + 1) / 2;
    let left = cx.saturating_sub(side / 2).min(hi - side);
    let top = cy.saturating_sub(side / 2).min(hi - side);
    let mut out = area_downsample(&hi_rgba, hi, left, top, side, size);
    // 小尺寸托盘图标适度增强细笔画的不透明度，避免 16px 下校徽发灰
    if size <= 40 {
        for px in out.chunks_exact_mut(4) {
            let a = px[3] as f32 / 255.0;
            px[3] = (a.powf(0.72) * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    Some(out)
}

/// 面积平均（按 alpha 加权）降采样，避免最近邻取整造成的锯齿与模糊
fn area_downsample(
    src: &[u8],
    src_side: u32,
    left: u32,
    top: u32,
    crop: u32,
    dst_side: u32,
) -> Vec<u8> {
    let mut out = vec![0u8; (dst_side * dst_side * 4) as usize];
    let ratio = crop as f64 / dst_side as f64;
    for dy in 0..dst_side {
        let y0 = top as f64 + dy as f64 * ratio;
        let y1 = top as f64 + (dy + 1) as f64 * ratio;
        for dx in 0..dst_side {
            let x0 = left as f64 + dx as f64 * ratio;
            let x1 = left as f64 + (dx + 1) as f64 * ratio;
            let mut sum = [0.0f64; 4];
            let mut total = 0.0f64;
            let sy0 = y0.floor() as u32;
            let sy1 = (y1.ceil() as u32).min(top + crop);
            let sx0 = x0.floor() as u32;
            let sx1 = (x1.ceil() as u32).min(left + crop);
            for sy in sy0..sy1 {
                let wy = (y1.min(sy as f64 + 1.0) - y0.max(sy as f64)).max(0.0);
                if wy <= 0.0 {
                    continue;
                }
                for sx in sx0..sx1 {
                    let wx = (x1.min(sx as f64 + 1.0) - x0.max(sx as f64)).max(0.0);
                    let w = wx * wy;
                    if w <= 0.0 {
                        continue;
                    }
                    let si = ((sy * src_side + sx) * 4) as usize;
                    let a = src[si + 3] as f64 / 255.0;
                    sum[0] += src[si] as f64 * a * w;
                    sum[1] += src[si + 1] as f64 * a * w;
                    sum[2] += src[si + 2] as f64 * a * w;
                    sum[3] += a * w;
                    total += w;
                }
            }
            let di = ((dy * dst_side + dx) * 4) as usize;
            if sum[3] > 0.0 && total > 0.0 {
                for c in 0..3 {
                    out[di + c] = (sum[c] / sum[3]).round().clamp(0.0, 255.0) as u8;
                }
                out[di + 3] = (sum[3] / total * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

pub fn logo_bitmap(profile: &SchoolProfile, size: u32) -> cpui::Bitmap {
    let rgba = profile
        .logo_bytes()
        .and_then(|b| logo_rgba(&b, size))
        .unwrap_or_else(|| {
            logo_rgba(crate::schools::HUST_SVG, size).expect("embedded vector HUST logo")
        });
    cpui::Bitmap::from_rgba(size, size, rgba).expect("logo bitmap")
}

/// 直接由矢量校徽生成 64×64 高分辨率托盘图标，并叠加抗锯齿状态圆点。
/// cpui-desktop 在 Windows 上会用面积平均把 64×64 缩放到系统小图标尺寸，保证清晰。
pub fn tray_bitmap(profile: &SchoolProfile, status_color: [u8; 4]) -> cpui::Bitmap {
    const SIDE: u32 = 64;
    let mut rgba = profile
        .logo_bytes()
        .and_then(|b| logo_rgba(&b, SIDE))
        .unwrap_or_else(|| {
            logo_rgba(crate::schools::HUST_SVG, SIDE).expect("embedded vector HUST logo")
        });
    // 状态点：中心 (54,54)，白色描边外圈 8.0px + 状态色内圈 5.8px，4×4 超采样抗锯齿
    let cx = 54.0f64;
    let cy = 54.0f64;
    for y in 44..SIDE {
        for x in 44..SIDE {
            let mut halo = 0u32;
            let mut core = 0u32;
            for sy in 0..4 {
                for sx in 0..4 {
                    let d = ((x as f64 + (sx as f64 + 0.5) / 4.0 - cx).powi(2)
                        + (y as f64 + (sy as f64 + 0.5) / 4.0 - cy).powi(2))
                        .sqrt();
                    if d <= 8.0 {
                        halo += 1;
                    }
                    if d <= 5.8 {
                        core += 1;
                    }
                }
            }
            if halo == 0 {
                continue;
            }
            let i = ((y * SIDE + x) * 4) as usize;
            let blend = |dst: &mut [u8], src: [u8; 4], cov: f64| {
                let a = cov * (src[3] as f64 / 255.0);
                let ba = dst[3] as f64 / 255.0;
                let oa = a + ba * (1.0 - a);
                if oa <= 0.0 {
                    return;
                }
                for c in 0..3 {
                    dst[c] = (((src[c] as f64 * a + dst[c] as f64 * ba * (1.0 - a)) / oa)
                        .round()
                        .clamp(0.0, 255.0)) as u8;
                }
                dst[3] = (oa * 255.0).round().clamp(0.0, 255.0) as u8;
            };
            blend(&mut rgba[i..i + 4], [255, 255, 255, 255], halo as f64 / 16.0);
            blend(&mut rgba[i..i + 4], status_color, core as f64 / 16.0);
        }
    }
    cpui::Bitmap::from_rgba(SIDE, SIDE, rgba).expect("tray bitmap")
}

fn put_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

/// 32bpp BMP-in-ICO 单帧（Windows 全版本兼容，无需 PNG 编码依赖）
fn ico_frame(rgba: &[u8], size: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(40 + (size * size * 4) as usize + size as usize);
    put_u32(&mut out, 40); // BITMAPINFOHEADER
    put_u32(&mut out, size);
    put_u32(&mut out, size * 2); // color + AND mask
    put_u16(&mut out, 1); // planes
    put_u16(&mut out, 32); // bit count
    put_u32(&mut out, 0); // BI_RGB
    put_u32(&mut out, size * size * 4);
    for _ in 0..4 {
        put_u32(&mut out, 0);
    }
    for y in (0..size).rev() {
        for x in 0..size {
            let i = ((y * size + x) * 4) as usize;
            out.extend_from_slice(&[rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
        }
    }
    let row_bytes = ((size + 31) / 32) * 4;
    for y in (0..size).rev() {
        for row in 0..row_bytes {
            let mut byte = 0u8;
            for bit in 0..8 {
                let x = row * 8 + bit;
                if x < size {
                    let a = rgba[((y * size + x) * 4 + 3) as usize];
                    if a < 8 {
                        byte |= 1 << (7 - bit);
                    }
                }
            }
            out.push(byte);
        }
    }
    out
}

/// 生成 ICO 文件字节与对应的 RT_GROUP_ICON 资源字节
fn build_ico(svg_or_img: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut frames = Vec::new();
    for &size in &ICON_SIZES {
        let rgba = logo_rgba(svg_or_img, size)?;
        frames.push((size, ico_frame(&rgba, size)));
    }
    let n = frames.len() as u16;
    let mut ico = Vec::new();
    put_u16(&mut ico, 0);
    put_u16(&mut ico, 1); // ICON
    put_u16(&mut ico, n);
    let mut group = Vec::new();
    put_u16(&mut group, 0);
    put_u16(&mut group, 1);
    put_u16(&mut group, n);

    let mut offset = 6 + 16 * frames.len() as u32;
    for (idx, (size, data)) in frames.iter().enumerate() {
        let dim = if *size >= 256 { 0u8 } else { *size as u8 };
        ico.push(dim);
        ico.push(dim);
        ico.push(0);
        ico.push(0);
        put_u16(&mut ico, 1);
        put_u16(&mut ico, 32);
        put_u32(&mut ico, data.len() as u32);
        put_u32(&mut ico, offset);
        offset += data.len() as u32;

        group.push(dim);
        group.push(dim);
        group.push(0);
        group.push(0);
        put_u16(&mut group, 1);
        put_u16(&mut group, 32);
        put_u32(&mut group, data.len() as u32);
        put_u16(&mut group, (idx + 1) as u16);
    }
    for (_, data) in &frames {
        ico.extend_from_slice(data);
    }
    Some((ico, group))
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn BeginUpdateResourceW(p_file_name: *const u16, delete_existing: i32) -> *mut c_void;
    fn UpdateResourceW(
        h_update: *mut c_void,
        lp_type: *const u16,
        lp_name: *const u16,
        w_language: u16,
        lp_data: *const c_void,
        cb_data: u32,
    ) -> i32;
    fn EndUpdateResourceW(h_update: *mut c_void, discard: i32) -> i32;
}

/// 为学校准备独立的带专属校徽的 exe；若当前 exe 已经是该校 exe 则返回 None。
/// 在 main 入口调用，确保进程图标（任务管理器 / 资源管理器 / 任务栏）与本学校一致。
#[cfg(windows)]
pub fn ensure_school_exe(profile: &SchoolProfile) -> Option<PathBuf> {
    let current = std::env::current_exe().ok()?;
    let target_name = format!("campus_guard_{}.exe", safe_id(&profile.id));
    if current.file_name().and_then(|x| x.to_str()) == Some(target_name.as_str()) {
        return None;
    }
    let logo = profile.logo_bytes()?;
    let (_, group) = build_ico(&logo)?;
    let base = current.parent()?;
    let dir = base.join("schools").join(safe_id(&profile.id));
    std::fs::create_dir_all(&dir).ok()?;
    let target = dir.join(&target_name);
    let marker = dir.join("logo.hash");
    // 缓存标记必须同时包含主程序版本与源文件签名：升级后主程序变化时，
    // 旧的学校专属 exe 需要重新生成，避免启动器继续拉起上一代界面。
    let src_meta = std::fs::metadata(&current).ok()?;
    let src_mtime = src_meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let expected = format!(
        "{:x}:{}:{}:{}:{}",
        logo.len(),
        group.len(),
        env!("CARGO_PKG_VERSION"),
        src_meta.len(),
        src_mtime
    );
    let fresh = std::fs::read_to_string(&marker).map(|s| s.trim() == expected).unwrap_or(false);
    if !fresh || !target.exists() {
        // 先删除旧文件（若其正在运行则保留旧进程可用的文件，避免更新失败）
        let _ = std::fs::remove_file(&target);
        std::fs::copy(&current, &target).ok()?;
        if !patch_exe_icon_frames(&target, &logo, &group) {
            let _ = std::fs::remove_file(&target);
            return None;
        }
        let _ = std::fs::write(&marker, expected);
    }
    Some(target)
}

#[cfg(windows)]
fn patch_exe_icon_frames(exe: &std::path::Path, logo: &[u8], group: &[u8]) -> bool {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut frames = Vec::new();
    for &size in &ICON_SIZES {
        let Some(rgba) = logo_rgba(logo, size) else { return false };
        frames.push(ico_frame(&rgba, size));
    }
    unsafe {
        let h = BeginUpdateResourceW(wide.as_ptr(), 0);
        if h.is_null() {
            return false;
        }
        let mut ok = true;
        for (idx, data) in frames.iter().enumerate() {
            ok &= UpdateResourceW(
                h,
                3 as *const u16,                 // RT_ICON
                (idx + 1) as *const u16,         // ID 1..N
                0,
                data.as_ptr() as *const c_void,
                data.len() as u32,
            ) != 0;
        }
        ok &= UpdateResourceW(
            h,
            14 as *const u16,      // RT_GROUP_ICON
            1 as *const u16,
            0,
            group.as_ptr() as *const c_void,
            group.len() as u32,
        ) != 0;
        EndUpdateResourceW(h, if ok { 0 } else { 1 }) != 0 && ok
    }
}

#[cfg(not(windows))]
pub fn ensure_school_exe(_profile: &SchoolProfile) -> Option<PathBuf> {
    None
}

/// 复制文本到 Windows 剪贴板（供「复制 Agent 配置提示词」使用）
#[cfg(windows)]
pub fn copy_to_clipboard(text: &str) -> bool {
    use std::ptr::null_mut;
    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(h_wnd: *mut c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(u_format: u32, h_mem: *mut c_void) -> *mut c_void;
        fn GlobalAlloc(u_flags: u32, dw_bytes: usize) -> *mut c_void;
        fn GlobalLock(h_mem: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(h_mem: *mut c_void) -> i32;
    }
    unsafe {
        if OpenClipboard(null_mut()) == 0 {
            return false;
        }
        let _ = EmptyClipboard();
        let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        let bytes = wide.len() * 2;
        let h = GlobalAlloc(0x0002, bytes); // GMEM_MOVEABLE
        if h.is_null() {
            let _ = CloseClipboard();
            return false;
        }
        let ptr = GlobalLock(h);
        if ptr.is_null() {
            let _ = CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr as *mut u16, wide.len());
        let _ = GlobalUnlock(h);
        let res = SetClipboardData(13, h); // CF_UNICODETEXT
        let _ = CloseClipboard();
        !res.is_null()
    }
}

#[cfg(target_os = "macos")]
pub fn copy_to_clipboard(text: &str) -> bool {
    use std::io::Write;
    let Ok(mut child) = std::process::Command::new("/usr/bin/pbcopy")
        .stdin(std::process::Stdio::piped())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        if stdin.write_all(text.as_bytes()).is_err() {
            let _ = child.wait();
            return false;
        }
    }
    child.wait().map(|s| s.success()).unwrap_or(false)
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn copy_to_clipboard(_text: &str) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_icon_has_status_dot_and_cropped_logo() {
        let mut p = crate::schools::hust();
        p.logo_path = None;
        let bmp = tray_bitmap(&p, [22, 163, 74, 255]);
        let (w, h) = bmp.size();
        assert_eq!((w, h), (64, 64));
        let px = bmp.rgba();
        let i = (54 * 64 + 54) * 4;
        assert!(px[i + 1] > 120 && px[i] < 80, "status dot should be green");
        // 内容裁剪后应接近铺满画布
        let min_x = (0..64usize)
            .find(|&x| (0..64).any(|y| px[(y * 64 + x) * 4 + 3] > 32))
            .unwrap_or(64);
        assert!(min_x <= 6, "logo should be cropped to fill icon, got left={min_x}");
    }
}
