@echo off
setlocal
rem Baut MORPHR_Setup.exe mit der neuesten morphr.exe (packt sie selbst als morphr.exe.gz).
rem
rem   build.bat                      nimmt die erste gefundene morphr.exe:
rem                                    1. morphr.exe in diesem Ordner
rem                                    2. ..\cursor-morph-rust\target\release\morphr.exe
rem                                    3. ..\target\release\morphr.exe
rem   build.bat Pfad\zu\morphr.exe   nimmt genau diese Datei
rem
rem Ohne gefundene morphr.exe wird die vorhandene morphr.exe.gz unveraendert verwendet.
rem Der Ordner braucht ausserdem: main.go, peman.go, go.mod, morphr.exe.manifest, morphr.ico, installer.syso
rem Voraussetzung: Go (https://go.dev/dl/) ist installiert.
cd /d "%~dp0"

set "EXE=%~1"
if defined EXE goto :havepath
if exist "morphr.exe" set "EXE=morphr.exe"
if defined EXE goto :havepath
if exist "..\cursor-morph-rust\target\release\morphr.exe" set "EXE=..\cursor-morph-rust\target\release\morphr.exe"
if defined EXE goto :havepath
if exist "..\target\release\morphr.exe" set "EXE=..\target\release\morphr.exe"
:havepath

if not defined EXE goto :nopayload
if not exist "%EXE%" (echo FEHLER: %EXE% nicht gefunden & exit /b 1)
for %%F in ("%EXE%") do echo Nutzlast: %%~fF  [%%~zF Bytes, %%~tF]
set "MORPHR_SRC=%EXE%"
powershell -NoProfile -ExecutionPolicy Bypass -Command "$src=(Resolve-Path $env:MORPHR_SRC).Path; $in=[IO.File]::OpenRead($src); $out=[IO.File]::Create('morphr.exe.gz'); $gz=New-Object IO.Compression.GZipStream($out,[IO.Compression.CompressionMode]::Compress); $in.CopyTo($gz); $gz.Close(); $out.Close(); $in.Close()"
if errorlevel 1 (echo FEHLER beim Packen von morphr.exe & exit /b 1)
set "FRESH=1"
goto :build

:nopayload
echo Keine morphr.exe gefunden - verwende die vorhandene morphr.exe.gz.

:build
rem Version der App aus Cargo.toml lesen (nur wenn gerade eine frische morphr.exe gepackt wurde), damit der Installer
rem sie anzeigen und mit GitHub vergleichen kann. Ohne frische EXE gilt die Version aus update.go (= Version der vorhandenen morphr.exe.gz).
set "VER="
set "TOML="
if exist "..\cursor-morph-rust\Cargo.toml" set "TOML=..\cursor-morph-rust\Cargo.toml"
if not defined TOML if exist "..\Cargo.toml" set "TOML=..\Cargo.toml"
if not defined TOML if exist "Cargo.toml" set "TOML=Cargo.toml"
if defined FRESH if defined TOML for /f "tokens=2 delims== " %%V in ('findstr /b /c:"version = " "%TOML%"') do if not defined VER set "VER=%%~V"
set "LDX="
if defined VER (set "LDX= -X main.appVersion=%VER%") else (echo Hinweis: Version nicht aus Cargo.toml gelesen - der Installer zeigt die in update.go eingetragene Version.)
if defined VER echo App-Version: %VER%

set GOOS=windows
set GOARCH=amd64
set CGO_ENABLED=0
go build -trimpath -ldflags="-H=windowsgui -s -w%LDX%" -o MORPHR_Setup.exe .
if errorlevel 1 (echo FEHLER beim Bauen & exit /b 1)
echo Fertig: MORPHR_Setup.exe
