; CampusGuard (CampusGuard) - per-user NSIS installer
; Build: makensis /DPRODUCT_VERSION=1.1.0 /DDIST_DIR="..\dist" /DASSET_DIR="..\assets" CampusGuard.nsi

Unicode true
RequestExecutionLevel user

!ifndef PRODUCT_VERSION
  !define PRODUCT_VERSION "1.9.4"
!endif
!ifndef PACKAGING_DIR
  !define PACKAGING_DIR "${__FILEDIR__}"
!endif
!ifndef DIST_DIR
  !define DIST_DIR "${PACKAGING_DIR}\..\dist"
!endif
!ifndef ASSET_DIR
  !define ASSET_DIR "..\assets"
!endif

!define APP_NAME "CampusGuard"
!define APP_EN "CampusGuard"
!define PUBLISHER "CampusGuard Contributors"

Name "${APP_NAME} ${APP_EN} ${PRODUCT_VERSION}"
OutFile "${DIST_DIR}\CampusGuard-${PRODUCT_VERSION}-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\CampusGuard"
InstallDirRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\CampusGuard" "InstallLocation"
ShowInstDetails show
ShowUninstDetails show
SetCompressor /SOLID lzma
SetCompressorDictSize 16

!include "MUI2.nsh"
!define MUI_ICON "${ASSET_DIR}\brand\brand_icon.ico"
!define MUI_UNICON "${ASSET_DIR}\brand\brand_icon.ico"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_BITMAP "${ASSET_DIR}\brand\installer_header.bmp"
!define MUI_HEADERIMAGE_RIGHT
!define MUI_ABORTWARNING
!define MUI_UNABORTWARNING

!insertmacro MUI_PAGE_WELCOME
!define MUI_COMPONENTSPAGE_NODESC
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\campus_guard.exe"
!define MUI_FINISHPAGE_RUN_TEXT "立即启动 ${APP_NAME}"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "English"

Section "主程序（必需）" SEC_MAIN
  SectionIn RO
  ; 升级安装：先结束正在运行的旧进程，避免学校专属 exe 被占用后继续拉起旧界面
  nsExec::ExecToLog "powershell.exe -NoProfile -NonInteractive -WindowStyle Hidden -Command $\"Stop-Process -Name 'campus_guard*' -Force -ErrorAction SilentlyContinue$\""
  Sleep 600
  RMDir /r "$INSTDIR\schools"
  SetOutPath "$INSTDIR"
  File "${DIST_DIR}\campus_guard.exe"
  File "${DIST_DIR}\AGENT_SETUP_PROMPT.txt"
  File "${DIST_DIR}\install_autostart.bat"
  File "${DIST_DIR}\uninstall_autostart.bat"
  File "${DIST_DIR}\start_tray.vbs"
  File "${PACKAGING_DIR}\README.txt"

  ; 注册带 AUMID 的开始菜单快捷方式（系统通知必要条件），由应用自身以 COM 创建
  ExecWait '"$INSTDIR\campus_guard.exe" --register-shortcut'

  ; 开始菜单提供随时启停开机自启的入口（静默执行，不弹控制台）
  CreateShortcut "$SMPROGRAMS\启用开机自启.lnk" "$INSTDIR\campus_guard.exe" "--autostart=on" "$INSTDIR\campus_guard.exe"
  CreateShortcut "$SMPROGRAMS\关闭开机自启.lnk" "$INSTDIR\campus_guard.exe" "--autostart=off" "$INSTDIR\campus_guard.exe"

  ; 先清理旧版自启项（可能指向便携版/旧目录），由下方组件决定是否重新启用
  ExecWait '"$INSTDIR\campus_guard.exe" --autostart=off'

  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\CampusGuard" "DisplayName" "${APP_NAME} ${APP_EN}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\CampusGuard" "DisplayVersion" "${PRODUCT_VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\CampusGuard" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\CampusGuard" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\CampusGuard" "DisplayIcon" "$INSTDIR\campus_guard.exe"
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\CampusGuard" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\CampusGuard" "NoRepair" 1
SectionEnd

Section "开机自启（推荐，登录 Windows 时后台自启）" SEC_AUTOSTART
  ExecWait '"$INSTDIR\campus_guard.exe" --autostart=on'
SectionEnd

; 静默升级（应用内一键更新）不显示完成页，由安装器自己重新拉起新版启动器，
; 兼容旧版更新脚本可能因路径解析错误而没有执行重启的情况。
Section "-SilentLaunch"
  IfSilent silent_launch_now
  Goto silent_launch_done
silent_launch_now:
  Exec '"$INSTDIR\campus_guard.exe"'
silent_launch_done:
SectionEnd

Section "Uninstall"
  ; 卸载时直接移除用户级登录计划任务与旧版 Startup 脚本，不调用即将被删除的程序
  nsExec::ExecToLog 'powershell.exe -NoProfile -NonInteractive -WindowStyle Hidden -Command "Unregister-ScheduledTask -TaskName \'CampusGuard Autostart\' -Confirm:0 -ErrorAction SilentlyContinue"'
  Delete "$SMSTARTUP\CampusGuard.vbs"
  Delete "$APPDATA\Microsoft\Windows\Start Menu\Programs\Startup\CampusGuard.vbs"
  Delete "$SMPROGRAMS\CampusGuard.lnk"
  Delete "$SMPROGRAMS\启用开机自启.lnk"
  Delete "$SMPROGRAMS\关闭开机自启.lnk"
  Delete "$INSTDIR\campus_guard.exe"
  Delete "$INSTDIR\AGENT_SETUP_PROMPT.txt"
  Delete "$INSTDIR\campus_guard_*.exe"
  Delete "$INSTDIR\config.json"
  Delete "$INSTDIR\guard_state.json"
  Delete "$INSTDIR\ui_state.json"
  Delete "$INSTDIR\disconnect_history.json"
  Delete "$INSTDIR\schools.json"
  Delete "$INSTDIR\install_autostart.bat"
  Delete "$INSTDIR\uninstall_autostart.bat"
  Delete "$INSTDIR\start_tray.vbs"
  Delete "$INSTDIR\README.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir /r "$INSTDIR\schools"
  RMDir /r "$INSTDIR\assets"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\CampusGuard"
SectionEnd
