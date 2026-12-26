; Campus Guard (校园网自愈守护) - per-user NSIS installer
; Build: makensis /DPRODUCT_VERSION=1.1.0 /DDIST_DIR="..\dist" /DASSET_DIR="..\assets" CampusGuard.nsi

Unicode true
RequestExecutionLevel user

!ifndef PRODUCT_VERSION
  !define PRODUCT_VERSION "1.2.0"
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

!define APP_NAME "校园网自愈守护"
!define APP_EN "Campus Guard"
!define PUBLISHER "Campus Guard Contributors"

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
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\campus_guard.exe"
!define MUI_FINISHPAGE_RUN_TEXT "立即启动 ${APP_NAME}"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "English"

Section "Main" SEC_MAIN
  SetOutPath "$INSTDIR"
  File "${DIST_DIR}\campus_guard.exe"
  File "${DIST_DIR}\AGENT_SETUP_PROMPT.txt"
  File "${DIST_DIR}\install_autostart.bat"
  File "${DIST_DIR}\uninstall_autostart.bat"
  File "${DIST_DIR}\start_tray.vbs"
  File "${PACKAGING_DIR}\README.txt"

  ; 注册带 AUMID 的开始菜单快捷方式（系统通知必要条件），由应用自身以 COM 创建
  ExecWait '"$INSTDIR\campus_guard.exe" --register-shortcut'

  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\CampusGuard" "DisplayName" "${APP_NAME} ${APP_EN}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\CampusGuard" "DisplayVersion" "${PRODUCT_VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\CampusGuard" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\CampusGuard" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\CampusGuard" "DisplayIcon" "$INSTDIR\campus_guard.exe"
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\CampusGuard" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\CampusGuard" "NoRepair" 1
SectionEnd

Section "Uninstall"
  ; 尽量先停止运行中的守护进程（不强制杀进程，仅提示若占用）
  Delete "$SMPROGRAMS\CampusGuard.lnk"
  Delete "$APPDATA\Microsoft\Windows\Start Menu\Programs\Startup\CampusGuard.vbs"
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
