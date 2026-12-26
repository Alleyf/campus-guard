@echo off
setlocal
set "DIR=%~dp0"
set "STARTUP=%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup"
>"%STARTUP%\CampusGuard.vbs" echo CreateObject("WScript.Shell").Run """%DIR%campus_guard.exe"" --minimized", 0, False
echo [OK] Autostart installed (no admin required): "%STARTUP%\CampusGuard.vbs"
cscript //nologo "%DIR%start_tray.vbs"
pause
