# MORPHR - UIAccess-Installation (ein Skript, alles drin)
#
#   Installieren / Aktualisieren:   .\uiaccess\install-uiaccess.ps1
#   Deinstallieren:                 .\uiaccess\install-uiaccess.ps1 -Uninstall
#
# Das Skript fragt selbst nach Administratorrechten (UAC) und erledigt:
#   1. Release-Build erstellen (cargo build --release), falls fehlend oder veraltet
#   2. Manifest mit uiAccess="true" einbetten, mit selbstsigniertem Zertifikat signieren
#   3. Nach C:\Program Files\MORPHR installieren (Windows verlangt diesen sicheren Ort)
#   4. Startmenue-Eintrag mit Symbol anlegen -> MORPHR ist ueber die Windows-Suche startbar
#   5. Eintrag unter "Apps & Features" (Deinstallation) anlegen
#   6. Einen vorhandenen Autostart-Eintrag auf den neuen Pfad umstellen
# Danach startest du MORPHR wie jede andere App (Windows-Suche "MORPHR", Startmenue, Taskleiste anheften).
# Voraussetzung: Rust (cargo) und das Windows SDK (mt.exe; in den Visual Studio Build Tools enthalten).

param(
    [switch]$Uninstall,
    [switch]$NoLaunch
)

$ErrorActionPreference = "Stop"

# --- Administratorrechte selbst anfordern -------------------------------------------------------
$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Host "Administratorrechte werden angefordert ..."
    $argList = @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$PSCommandPath`"")
    if ($Uninstall) { $argList += "-Uninstall" }
    if ($NoLaunch)  { $argList += "-NoLaunch" }
    $p = Start-Process -FilePath (Get-Process -Id $PID).Path -ArgumentList $argList -Verb RunAs -Wait -PassThru
    exit $p.ExitCode
}

$appName   = "MORPHR"
$root      = Split-Path -Parent $PSScriptRoot
$destDir   = Join-Path $env:ProgramFiles $appName
$dest      = Join-Path $destDir "morphr.exe"
$iconPath  = Join-Path $destDir "morphr.ico"
$selfCopy  = Join-Path $destDir "install-uiaccess.ps1"
$lnkPath   = Join-Path $env:ProgramData "Microsoft\Windows\Start Menu\Programs\$appName.lnk"
$uninstKey = "HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$appName"
$subject   = "CN=MORPHR Local UIAccess"
$dataDir   = Join-Path $env:LOCALAPPDATA $appName

function Stop-Morphr {
    # Erst die Hauptprozesse beenden, damit der Waechter-Prozess die Cursor zurueckgeben kann,
    # dann alles Uebrige.
    $all = @(Get-CimInstance Win32_Process -Filter "Name='morphr.exe'" -ErrorAction SilentlyContinue)
    foreach ($proc in ($all | Where-Object { $_.CommandLine -notmatch "--watchdog" })) {
        Stop-Process -Id $proc.ProcessId -Force -ErrorAction SilentlyContinue
    }
    if ($all.Count -gt 0) { Start-Sleep -Milliseconds 1800 }
    Get-Process morphr -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 400
}

function Restore-Cursors {
    # Falls noch transparente Platzhalter installiert sind: urspruengliche Cursor zurueckgeben.
    $marker = Join-Path $dataDir "blank-cursors-active"
    $backup = Join-Path $dataDir "previous-cursors.reg"
    if (Test-Path $marker) {
        if (Test-Path $backup) { & reg.exe import $backup 2>$null | Out-Null }
        Remove-Item $marker -Force -ErrorAction SilentlyContinue
    }
    try {
        Add-Type -Namespace MorphrNative -Name Spi -MemberDefinition '[DllImport("user32.dll", SetLastError=true)] public static extern bool SystemParametersInfo(uint a, uint b, IntPtr c, uint d);' -ErrorAction SilentlyContinue
        [void][MorphrNative.Spi]::SystemParametersInfo(0x57, 0, [IntPtr]::Zero, 0)
    } catch { }
}

# --- Deinstallieren -------------------------------------------------------------------------------
if ($Uninstall) {
    Write-Host "MORPHR wird deinstalliert ..."
    Stop-Morphr
    Restore-Cursors
    Remove-Item $lnkPath -Force -ErrorAction SilentlyContinue
    Remove-Item $uninstKey -Recurse -Force -ErrorAction SilentlyContinue
    $runValue = (Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name MORPHR -ErrorAction SilentlyContinue).MORPHR
    if ($runValue -and $runValue -like "*$destDir*") {
        Remove-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name MORPHR -ErrorAction SilentlyContinue
    }
    if (Test-Path $destDir) { Remove-Item $destDir -Recurse -Force -ErrorAction SilentlyContinue }
    foreach ($store in @("Cert:\LocalMachine\My", "Cert:\LocalMachine\Root", "Cert:\LocalMachine\TrustedPublisher")) {
        Get-ChildItem $store -ErrorAction SilentlyContinue | Where-Object { $_.Subject -eq $subject } | Remove-Item -Force -ErrorAction SilentlyContinue
    }
    Write-Host "Fertig. Einstellungen bleiben in $dataDir erhalten (kann man loeschen)."
    exit 0
}

# --- 1. Build -------------------------------------------------------------------------------------
$source = Join-Path $root "target\release\morphr.exe"
$needBuild = -not (Test-Path $source)
if (-not $needBuild) {
    $newest = Get-ChildItem (Join-Path $root "src"), (Join-Path $root "Cargo.toml"), (Join-Path $root "assets") -Recurse -File -ErrorAction SilentlyContinue |
              Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if ($newest -and $newest.LastWriteTime -gt (Get-Item $source).LastWriteTime) { $needBuild = $true }
}
if ($needBuild) {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw "cargo nicht gefunden. Rust installieren (https://rustup.rs) oder zuerst 'cargo build --release' ausfuehren."
    }
    Write-Host "Release-Build wird erstellt (das kann ein paar Minuten dauern) ..."
    Push-Location $root
    try { & cargo build --release; if ($LASTEXITCODE -ne 0) { throw "cargo build ist fehlgeschlagen." } } finally { Pop-Location }
}

# --- 2. Werkzeuge --------------------------------------------------------------------------------
$mt = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\mt.exe" -ErrorAction SilentlyContinue |
      Sort-Object FullName -Descending | Select-Object -First 1
if (-not $mt) { throw "mt.exe nicht gefunden. Windows SDK installieren (Visual Studio Build Tools enthalten es)." }
$manifest = Join-Path $PSScriptRoot "morphr-uiaccess.manifest"

# --- 3. Installieren -----------------------------------------------------------------------------
Write-Host "Laufende MORPHR-Instanz wird beendet ..."
Stop-Morphr
Restore-Cursors

New-Item -ItemType Directory -Force -Path $destDir | Out-Null
Copy-Item $source $dest -Force

# Symbol (mehrere Groessen) aus dem Programm selbst erzeugen - vor dem Signieren, mit dem Quell-Build.
Start-Process -FilePath $source -ArgumentList @("--write-icon", "`"$iconPath`"") -Wait -WindowStyle Hidden
if (-not (Test-Path $iconPath)) { Write-Warning "Symboldatei konnte nicht erzeugt werden; die Verknuepfung nutzt das Standardsymbol." }

Write-Host "Manifest einbetten ..."
& $mt.FullName -nologo -manifest $manifest "-outputresource:$dest;#1"
if ($LASTEXITCODE -ne 0) { throw "mt.exe ist fehlgeschlagen (Code $LASTEXITCODE)." }

# Selbstsigniertes Code-Signing-Zertifikat (einmalig) erstellen und als vertrauenswuerdig eintragen
$cert = Get-ChildItem Cert:\LocalMachine\My | Where-Object { $_.Subject -eq $subject } | Select-Object -First 1
if (-not $cert) {
    Write-Host "Zertifikat erstellen ..."
    $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject $subject `
            -CertStoreLocation Cert:\LocalMachine\My -KeyExportPolicy NonExportable `
            -NotAfter (Get-Date).AddYears(10)
}
$cer = Join-Path $env:TEMP "morphr-uiaccess.cer"
Export-Certificate -Cert $cert -FilePath $cer | Out-Null
Import-Certificate -FilePath $cer -CertStoreLocation Cert:\LocalMachine\Root | Out-Null
Import-Certificate -FilePath $cer -CertStoreLocation Cert:\LocalMachine\TrustedPublisher | Out-Null
Remove-Item $cer -Force

Write-Host "Signieren ..."
$result = Set-AuthenticodeSignature -FilePath $dest -Certificate $cert -HashAlgorithm SHA256
if ($result.Status -ne "Valid") { throw "Signatur fehlgeschlagen: $($result.Status) $($result.StatusMessage)" }

# --- 4. Startmenue / Windows-Suche ---------------------------------------------------------------
Write-Host "Startmenue-Eintrag anlegen ..."
$shell = New-Object -ComObject WScript.Shell
$lnk = $shell.CreateShortcut($lnkPath)
$lnk.TargetPath       = $dest
$lnk.WorkingDirectory = $destDir
$lnk.Description      = "MORPHR - weiche Cursor-Uebergaenge"
if (Test-Path $iconPath) { $lnk.IconLocation = "$iconPath,0" } else { $lnk.IconLocation = "$dest,0" }
$lnk.Save()

# --- 5. Apps & Features --------------------------------------------------------------------------
Copy-Item $PSCommandPath $selfCopy -Force -ErrorAction SilentlyContinue
$psExe = (Get-Process -Id $PID).Path
$version = (Select-String -Path (Join-Path $root "Cargo.toml") -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches.Groups[1].Value
New-Item -Path $uninstKey -Force | Out-Null
$entries = @{
    DisplayName     = $appName
    DisplayVersion  = $version
    Publisher       = "MORPHR"
    InstallLocation = $destDir
    DisplayIcon     = $iconPath
    UninstallString = "`"$psExe`" -NoProfile -ExecutionPolicy Bypass -File `"$selfCopy`" -Uninstall"
}
foreach ($k in $entries.Keys) { Set-ItemProperty -Path $uninstKey -Name $k -Value $entries[$k] }
Set-ItemProperty -Path $uninstKey -Name NoModify -Value 1 -Type DWord
Set-ItemProperty -Path $uninstKey -Name NoRepair -Value 1 -Type DWord

# --- 6. Autostart auf den neuen Pfad umstellen ---------------------------------------------------
$runKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
if (Get-ItemProperty $runKey -Name MORPHR -ErrorAction SilentlyContinue) {
    Set-ItemProperty $runKey -Name MORPHR -Value "`"$dest`" --autostart"
    Write-Host "Autostart-Eintrag auf den neuen Pfad umgestellt."
}

Write-Host ""
Write-Host "Fertig: $dest"
Write-Host "MORPHR ist jetzt eine normale App: Windows-Taste druecken, 'MORPHR' tippen, Enter."
if (-not $NoLaunch) {
    # Ueber den Explorer starten, damit MORPHR mit normalen (nicht erhoehten) Rechten laeuft.
    Start-Process explorer.exe -ArgumentList "`"$lnkPath`""
}
