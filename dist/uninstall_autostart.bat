@echo off
setlocal
set "DIR=%~dp0"
set "STARTUP=%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup"
if exist "%STARTUP%\CampusGuard.vbs" del /F /Q "%STARTUP%\CampusGuard.vbs"
"%DIR%campus_guard.exe" --autostart=off
echo [OK] Autostart removed.
pause
