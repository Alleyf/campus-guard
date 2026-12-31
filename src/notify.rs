//! Windows 系统通知（Toast）：断线与自愈成功时主动提醒用户。
//! 不额外拉起 PowerShell 等进程，直接调用 WinRT ToastNotificationManager；
//! 同时在开始菜单创建带 AUMID 的快捷方式，使非商店桌面应用也能正常弹出通知。

pub const APP_ID: &str = "CampusGuard.App";
pub const BRAND: &str = "CampusGuard";

/// 当前学校简称：用于系统通知与快捷方式描述，保持品牌与学校一致
fn school_short() -> String {
    let dir = crate::config::data_dir();
    let cfg: crate::config::Config = std::fs::read_to_string(dir.join("config.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    crate::schools::find(&crate::schools::load_all(), &cfg.school_id)
        .map(|s| s.short.clone())
        .unwrap_or_else(|| "校园网".into())
}

/// 供安装器与每次守护启动调用：创建/刷新带 AUMID 与当前学校图标的开始菜单快捷方式。
pub fn register_shortcut() {
    #[cfg(windows)]
    ensure_start_shortcut();
}

pub fn init_app_id() {
    #[cfg(windows)]
    {
        use windows::core::HSTRING;
        use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
        // 与开始菜单快捷方式的 AUMID 保持一致，保证通知归属本应用
        let _ = unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(APP_ID)) };
        let shortcut = std::env::var_os("APPDATA")
            .map(|p| std::path::PathBuf::from(p).join("Microsoft/Windows/Start Menu/Programs/CampusGuard.lnk"))
            .unwrap_or_default();
        if !shortcut.exists() {
            ensure_start_shortcut();
        }
    }
}

/// 在开始菜单创建/更新带 `System.AppUserModel.ID` 的快捷方式。
/// 安装版与便携版都能因此获得系统通知权限；失败不影响守护主流程。
#[cfg(windows)]
fn ensure_start_shortcut() {
    use windows::core::{Interface, HSTRING, PCWSTR};
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemAlloc, CoTaskMemFree, CoUninitialize,
        IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PROPVARIANT_0_0};
    use windows::Win32::System::Variant::VT_LPWSTR;
    use windows::Win32::UI::Shell::{
        PropertiesSystem::{IPropertyStore, SHGetPropertyStoreFromParsingName, GPS_READWRITE},
        SHGetKnownFolderPath, IShellLinkW, ShellLink, FOLDERID_Programs, KNOWN_FOLDER_FLAG,
    };

    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let result = (|| -> windows::core::Result<()> {
        let exe = std::env::current_exe()?;
        let target = exe.to_string_lossy().to_string();
        let programs = unsafe { SHGetKnownFolderPath(&FOLDERID_Programs, KNOWN_FOLDER_FLAG(0), None) }?;
        let programs_dir = unsafe { programs.to_string()?.to_string() };
        unsafe { CoTaskMemFree(Some(programs.as_ptr() as *const std::ffi::c_void)) };
        // 清理旧版安装器因脚本编码错误生成的乱码快捷方式（UTF-8 被当作 ANSI 写入）
        if let Ok(entries) = std::fs::read_dir(&programs_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with('å') && name.contains("å¼€æœº") {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
        let link_path = format!("{}\\CampusGuard.lnk", programs_dir);
        let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }?;
        let target_h = HSTRING::from(&target);
        let desc = format!("{} · {}", BRAND, school_short());
        let desc_h = HSTRING::from(&desc);
        let path_h = HSTRING::from(&link_path);
        unsafe {
            link.SetPath(PCWSTR(target_h.as_ptr()))?;
            link.SetDescription(PCWSTR(desc_h.as_ptr()))?;
            // 使用当前学校专属 exe 的图标，让开始菜单与任务栏/进程品牌一致
            link.SetIconLocation(PCWSTR(target_h.as_ptr()), 0)?;
            let persist: IPersistFile = link.cast()?;
            persist.Save(PCWSTR(path_h.as_ptr()), true)?;
        }
        // 给快捷方式写入 AppUserModelID：非商店桌面应用发送 Toast 的必要条件
        let wide: Vec<u16> = APP_ID.encode_utf16().chain(Some(0)).collect();
        let ptr = unsafe { CoTaskMemAlloc(wide.len() * 2) } as *mut u16;
        if ptr.is_null() {
            return Err(windows::Win32::Foundation::E_OUTOFMEMORY.into());
        }
        unsafe { std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len()) };
        let mut inner = PROPVARIANT_0_0::default();
        inner.vt = VT_LPWSTR;
        inner.Anonymous.pwszVal = windows::core::PWSTR(ptr);
        let mut value = PROPVARIANT::default();
        value.Anonymous.Anonymous = std::mem::ManuallyDrop::new(inner);
        let key = PROPERTYKEY {
            fmtid: PKEY_AppUserModel_ID.fmtid,
            pid: PKEY_AppUserModel_ID.pid,
        };
        let result = (|| -> windows::core::Result<()> {
            let store: IPropertyStore =
                unsafe { SHGetPropertyStoreFromParsingName(PCWSTR(path_h.as_ptr()), None, GPS_READWRITE) }?;
            unsafe {
                let _ = store.SetValue(&key, &value);
                store.Commit()?;
            }
            Ok(())
        })();
        // IPropertyStore::SetValue 会复制字符串；COM 分配的内存交给 PropVariantClear 之外的
        // CoTaskMemFree 释放，但部分 shell 属性实现会接管该指针，因此这里不重复释放。
        let _ = result;
        Ok(())
    })();
    let _ = result;
    unsafe { CoUninitialize() };
}

/// 发送一条系统通知；失败只返回 false，不影响守护主流程。
pub fn toast(title: &str, body: &str) -> bool {
    #[cfg(windows)]
    {
        use windows::core::HSTRING;
        use windows::UI::Notifications::{ToastNotification, ToastNotificationManager, ToastTemplateType};
        let r = std::panic::catch_unwind(|| {
            let xml = ToastNotificationManager::GetTemplateContent(ToastTemplateType::ToastText02).ok()?;
            let nodes = xml.GetElementsByTagName(&windows::core::HSTRING::from("text")).ok()?;
            if nodes.Length().ok()? < 2 {
                return None;
            }
            let t = nodes.Item(0).ok()?;
            let b = nodes.Item(1).ok()?;
            t.SetInnerText(&windows::core::HSTRING::from(title)).ok()?;
            b.SetInnerText(&windows::core::HSTRING::from(body)).ok()?;
            let notification = ToastNotification::CreateToastNotification(&xml).ok()?;
            // 桌面应用必须用与开始菜单快捷方式一致的 AUMID 创建通知器，
            // 否则 CreateToastNotifier() 可能上报 "Element not found"。
            let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))
                .or_else(|_| ToastNotificationManager::CreateToastNotifier())
                .ok()?;
            notifier.Show(&notification).ok()?;
            Some(())
        });
        return r.ok().flatten().is_some();
    }
    #[cfg(target_os = "macos")]
    {
        fn esc(s: &str) -> String {
            s.replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace(['\r', '\n'], " ")
        }
        let script = format!(
            "display notification \"{}\" with title \"{}\"",
            esc(body),
            esc(title)
        );
        return std::process::Command::new("/usr/bin/osascript")
            .args(["-e", &script])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (title, body);
        false
    }
}

/// 断线 / 自愈事件通知（标题带学校简称，保持品牌一致）
pub fn notify_disconnect(cause: &str, detail: &str) {
    toast(
        &format!("{} · 校园网已断开", school_short()),
        &format!("{cause} · {detail}"),
    );
}

pub fn notify_recovered(heal: &str, offline: &str) {
    toast(
        &format!("{} · 校园网已恢复", school_short()),
        &format!("{heal} · 离线 {offline}，已自动恢复连接"),
    );
}

/// Wi-Fi 链路自愈事件通知
pub fn notify_wifi(title: &str, detail: &str) {
    toast(
        &format!("{} · {title}", school_short()),
        detail,
    );
}

/// 开机后台自启通知：托盘模式下告知用户守护已在运行
pub fn notify_started() {
    toast(
        &format!("{} · 已开机自启", school_short()),
        "校园网守护已在后台运行，点击托盘图标可打开主界面",
    );
}
