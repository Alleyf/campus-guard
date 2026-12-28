//! Windows 桌面开机自启：用户级登录计划任务（无需管理员权限）
use std::os::windows::process::CommandExt;
use std::path::PathBuf;

/// 创建子进程时不分配控制台窗口，避免 GUI 程序调用命令行工具时闪烁黑框
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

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

const AUTOSTART_TASK: &str = "CampusGuard Autostart";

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
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output()?;
    if out.status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other("PowerShell 自启配置命令执行失败"))
    }
}

pub fn autostart_enabled() -> bool {
    // 计划任务优先；旧版 Startup 文件夹脚本仍兼容识别
    let task = ps_exec(&format!(
        "$t = Get-ScheduledTask -TaskName '{}' -ErrorAction Stop; if ($t.State -eq 'Disabled') {{ exit 1 }}",
        AUTOSTART_TASK
    ))
    .is_ok();
    task || startup_vbs().map(|p| p.exists()).unwrap_or(false)
}

pub fn set_autostart(enable: bool) -> std::io::Result<()> {
    let legacy = startup_vbs();
    if enable {
        let exe = std::env::current_exe()?;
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
