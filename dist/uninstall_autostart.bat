@echo off
setlocal
set "STARTUP=%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup"
if exist "%STARTUP%\CampusGuard.vbs" del /F /Q "%STARTUP%\CampusGuard.vbs"
echo [OK] Autostart removed.
pause
