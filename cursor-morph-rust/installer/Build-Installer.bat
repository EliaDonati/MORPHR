@echo off
rem Baut den MORPHR-Installer (dist\MORPHR-Setup-<Version>.exe).
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0build-installer.ps1" %*
echo.
pause
