//! 桌面开机自启：
//! - Windows：用户级登录计划任务（无需管理员权限）
//! - macOS：用户级 LaunchAgent（~/Library/LaunchAgents/com.campusguard.autostart.plist）
use std::path::{Path, PathBuf};

/// 创建子进程时不分配控制台窗口，避免 GUI 程序调用命令行工具时闪烁黑框（仅 Windows）
#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// 从可执行文件路径向上查找 `.app` 包目录（macOS 应用包）。
pub fn app_bundle_path(exe: &Path) -> Option<PathBuf> {
    let mut cur = exe.parent();
    while let Some(dir) = cur {
        if dir
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.ends_with(".app"))
            .unwrap_or(false)
        {
            return Some(dir.to_path_buf());
        }
        cur = dir.parent();
    }
    None
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::os::windows::process::CommandExt;

    const AUTOSTART_TASK: &str = "CampusGuard Autostart";

    fn startup_vbs() -> Option<PathBuf> {
        let appdata = std::env::var_os("APPDATA")?;
        Some(
            PathBuf::from(appdata)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("Startup")
                .join("CampusGuard.vbs"),
        )
    }

    /// 界面里的「一键开机自启」通常运行在学校专属副本
    /// `schools/<id>/campus_guard_<id>.exe` 中；计划任务必须指回安装目录主程序，
    /// 否则会绕过启动器与自动更新，长期停留在旧版本。
    pub fn autostart_target_exe(current: &Path) -> PathBuf {
        let launcher = current
            .parent()
            .and_then(Path::parent)
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.eq_ignore_ascii_case("schools"))
                    .unwrap_or(false)
            })
            .and_then(Path::parent)
            .map(|install_dir| install_dir.join("campus_guard.exe"));
        match launcher {
            Some(main) if main.exists() => main,
            _ => current.to_path_buf(),
        }
    }

    fn ps_exec(script: &str) -> std::io::Result<()> {
        let mut cmd = std::process::Command::new("powershell.exe");
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            script,
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
        cmd.creation_flags(super::CREATE_NO_WINDOW);
        let out = cmd.output()?;
        if out.status.success() {
            Ok(())
        } else {
            Err(std::io::Error::other("PowerShell 自启配置命令执行失败"))
        }
    }

    pub fn enabled() -> bool {
        // 计划任务优先；旧版 Startup 文件夹脚本仍兼容识别
        let task = ps_exec(&format!(
            "$t = Get-ScheduledTask -TaskName '{}' -ErrorAction Stop; if ($t.State -eq 'Disabled') {{ exit 1 }}",
            AUTOSTART_TASK
        ))
        .is_ok();
        task || startup_vbs().map(|p| p.exists()).unwrap_or(false)
    }

    pub fn set(enable: bool) -> std::io::Result<()> {
        let legacy = startup_vbs();
        if enable {
            let current = std::env::current_exe()?;
            let exe = autostart_target_exe(&current);
            let exe = exe.to_string_lossy().replace('\'', "''");
            // 使用用户级登录计划任务：不依赖 WScript/Startup 文件夹脚本宿主，登录时直接启动 exe 并显示主窗口
            let script = format!(
                "$a = New-ScheduledTaskAction -Execute '{exe}'; \
                 $t = New-ScheduledTaskTrigger -AtLogOn -User \"$env:USERDOMAIN\\$env:USERNAME\"; \
                 $s = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable; \
                 Register-ScheduledTask -TaskName '{AUTOSTART_TASK}' -Action $a -Trigger $t -Settings $s -Force | Out-Null"
            );
            ps_exec(&script)?;
            // 清理旧版 Startup 脚本，避免重复拉起
            if let Some(p) = legacy {
                if p.exists() {
                    let _ = std::fs::remove_file(p);
                }
            }
        } else {
            let _ = ps_exec(&format!(
                "Unregister-ScheduledTask -TaskName '{AUTOSTART_TASK}' -Confirm:$false -ErrorAction SilentlyContinue"
            ));
            if let Some(p) = legacy {
                if p.exists() {
                    std::fs::remove_file(p)?;
                }
            }
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn school_copy_targets_installer_launcher() {
            let root = std::env::temp_dir().join(format!("cg-autostart-test-{}", std::process::id()));
            let main = root.join("campus_guard.exe");
            let school = root
                .join("schools")
                .join("hust")
                .join("campus_guard_hust.exe");
            std::fs::create_dir_all(school.parent().unwrap()).unwrap();
            std::fs::write(&main, b"").unwrap();
            std::fs::write(&school, b"").unwrap();
            assert_eq!(autostart_target_exe(&school), main);
            assert_eq!(autostart_target_exe(&main), main);
            let _ = std::fs::remove_dir_all(&root);
        }
    }
}

/// 生成 LaunchAgent plist。`ProgramArguments` 中的命令行参数逐项写入，
/// 路径由 plist XML 转义，支持带空格与中文的安装目录。
pub fn launch_agent_payload(label: &str, program_args: &[String]) -> String {
    let mut args_xml = String::new();
    for arg in program_args {
        args_xml.push_str("    <string>");
        args_xml.push_str(&xml_escape(arg));
        args_xml.push_str("</string>\n");
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{label}</string>
  <key>ProgramArguments</key>
  <array>
{args_xml}  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>ProcessType</key>
  <string>Interactive</string>
  <key>LimitLoadToSessionType</key>
  <string>Aqua</string>
</dict>
</plist>
"#,
        label = xml_escape(label),
    )
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// 开机自启要拉起的命令行：`.app` 包通过 LaunchServices 打开，开发态裸二进制直接执行。
pub fn autostart_program_args(exe: &Path) -> Vec<String> {
    if let Some(bundle) = app_bundle_path(exe) {
        return vec![
            "/usr/bin/open".to_string(),
            bundle.to_string_lossy().to_string(),
        ];
    }
    vec![exe.to_string_lossy().to_string()]
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;

    const LABEL: &str = "com.campusguard.autostart";

    fn plist_path() -> Option<PathBuf> {
        let home = std::env::var_os("HOME")?;
        Some(
            PathBuf::from(home)
                .join("Library")
                .join("LaunchAgents")
                .join(format!("{LABEL}.plist")),
        )
    }

    fn uid() -> Option<String> {
        let out = std::process::Command::new("/usr/bin/id")
            .arg("-u")
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!s.is_empty()).then_some(s)
    }

    pub fn enabled() -> bool {
        plist_path().map(|p| p.exists()).unwrap_or(false)
    }

    pub fn set(enable: bool) -> std::io::Result<()> {
        let path = plist_path()
            .ok_or_else(|| std::io::Error::other("无法定位用户 Library 目录"))?;
        if enable {
            let current = std::env::current_exe()?;
            let args = super::autostart_program_args(&current);
            let payload = super::launch_agent_payload(LABEL, &args);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&path, payload)?;
            // 新 plist 在下次登录时由 launchd 自动加载；无需立即 bootstrap，避免马上弹出主窗口。
            Ok(())
        } else {
            // 卸载已加载的任务（若存在）；再删除 plist，下次登录不再自启
            if let Some(uid) = uid() {
                let _ = std::process::Command::new("/bin/launchctl")
                    .args(["bootout", &format!("gui/{uid}/{LABEL}")])
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
            }
            if path.exists() {
                std::fs::remove_file(&path)?;
            }
            Ok(())
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod platform {
    pub fn enabled() -> bool {
        false
    }

    pub fn set(_enable: bool) -> std::io::Result<()> {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "当前平台暂不支持开机自启",
        ))
    }
}

pub fn autostart_enabled() -> bool {
    platform::enabled()
}

pub fn set_autostart(enable: bool) -> std::io::Result<()> {
    platform::set(enable)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_bundle_detects_macos_bundle_root() {
        let exe = Path::new("/Applications/CampusGuard.app/Contents/MacOS/campus_guard");
        assert_eq!(
            app_bundle_path(exe),
            Some(PathBuf::from("/Applications/CampusGuard.app"))
        );
        assert_eq!(app_bundle_path(Path::new("/tmp/campus_guard")), None);
    }

    #[test]
    fn launch_agent_plist_escapes_and_uses_open_for_bundle() {
        let bundle = PathBuf::from("/Applications/My & Guard.app");
        let exe = bundle.join("Contents/MacOS/campus_guard");
        let args = autostart_program_args(&exe);
        assert_eq!(args[0], "/usr/bin/open");
        assert_eq!(args.len(), 2);
        let payload = launch_agent_payload("com.campusguard.autostart", &args);
        assert!(payload.contains("<key>RunAtLoad</key>"));
        assert!(payload.contains("My &amp; Guard.app"));
        assert!(payload.contains("com.campusguard.autostart"));
    }

    #[test]
    fn launch_agent_plist_supports_raw_binary() {
        let exe = Path::new("/tmp/target/release/campus_guard");
        let args = autostart_program_args(exe);
        assert_eq!(args, vec!["/tmp/target/release/campus_guard"]);
        let payload = launch_agent_payload("com.campusguard.autostart", &args);
        assert!(payload.contains("<string>/tmp/target/release/campus_guard</string>"));
    }
}
