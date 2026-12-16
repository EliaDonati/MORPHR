# Baut MORPHR-Setup-<Version>.exe (normaler Setup-Assistent mit Update-Erkennung, ohne PowerShell).
#
#   Aufruf:  installer\Build-Installer.bat        (Doppelklick)
#      oder: .\installer\build-installer.ps1 [-SkipBuild]
#
# Schritte: 1. Release-Build (cargo)  2. NSIS finden/installieren  3. Installer bauen -> dist\
# Voraussetzung: Rust (cargo). NSIS wird bei Bedarf per winget installiert.
# Nur ASCII, damit Windows PowerShell 5.1 die Datei ohne BOM korrekt liest.

param(
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
$script:BuildStart = Get-Date
function Write-Step {
    param([Parameter(Mandatory=$true)][string]$Message)
    $elapsed = (Get-Date) - $script:BuildStart
    Write-Host ("[{0}] [+{1}] {2}" -f (Get-Date -Format 'HH:mm:ss'), $elapsed.ToString('mm\:ss'), $Message)
}
$root = Split-Path -Parent $PSScriptRoot
$dist = Join-Path $root 'dist'
New-Item -ItemType Directory -Force -Path $dist | Out-Null

# --- Version aus Cargo.toml ---------------------------------------------------------------------
$line = Select-String -Path (Join-Path $root 'Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
if (-not $line) { throw 'Keine Version in Cargo.toml gefunden.' }
$version = $line.Matches[0].Groups[1].Value
$core = ($version -replace '[-+].*$', '')
$parts = @($core.Split('.') | ForEach-Object { if ($_ -match '^\d+$') { $_ } else { '0' } })
while ($parts.Count -lt 4) { $parts += '0' }
$version4 = ($parts[0..3] -join '.')
Write-Host "MORPHR Version $version"
Write-Step "Installer-Vorbereitung gestartet."

# --- 1. Release-Build ---------------------------------------------------------------------------
$exe = Join-Path $root 'target\release\morphr.exe'
if (-not $SkipBuild) {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw 'cargo nicht gefunden. Rust installieren: https://rustup.rs'
    }
    Write-Host 'Release-Build wird erstellt (kann ein paar Minuten dauern) ...'
    Push-Location $root
    try {
        & cargo build --release
        if ($LASTEXITCODE -ne 0) { throw 'cargo build ist fehlgeschlagen.' }
    } finally { Pop-Location }
}
if (-not (Test-Path $exe)) { throw "Nicht gefunden: $exe  (zuerst 'cargo build --release' ausfuehren)" }

# --- UIAccess: Manifest einbetten und signierte App erzwingen ----------------------------------
# UIAccess funktioniert nur mit uiAccess=true, Installation in einem geschuetzten Ordner
# (standardmaessig Program Files) UND einer Signatur, der Windows vertraut.
$manifest = Join-Path $PSScriptRoot 'morphr.manifest'
if (-not (Test-Path $manifest)) { throw "UIAccess-Manifest fehlt: $manifest" }

function Find-WindowsSdkTool {
    param([Parameter(Mandatory=$true)][string]$ToolName)

    $command = Get-Command $ToolName -ErrorAction SilentlyContinue
    if ($command) {
        if ($command.Source) { return $command.Source }
        if ($command.Path) { return $command.Path }
    }

    $roots = @(
        (Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'),
        (Join-Path $env:ProgramFiles 'Windows Kits\10\bin')
    ) | Where-Object { $_ -and (Test-Path $_) }

    foreach ($rootPath in $roots) {
        $versions = Get-ChildItem -LiteralPath $rootPath -Directory -ErrorAction SilentlyContinue |
            Sort-Object Name -Descending

        foreach ($versionFolder in $versions) {
            $candidate = Join-Path $versionFolder.FullName ("x64\" + $ToolName)
            if (Test-Path -LiteralPath $candidate -PathType Leaf) {
                return $candidate
            }
        }
    }

    return $null
}

Write-Step 'Suche mt.exe im Windows SDK ...'
$mtPath = Find-WindowsSdkTool -ToolName 'mt.exe'
if (-not $mtPath) { throw 'mt.exe (Windows SDK) nicht gefunden. Windows SDK muss installiert sein.' }
Write-Step "mt.exe gefunden: $mtPath"

# Run mt.exe with a hard timeout and capture its output, so the Actions log shows
# whether manifest embedding is the step that is taking too long.
$mtStdout = Join-Path $env:TEMP 'morphr-mt-stdout.txt'
$mtStderr = Join-Path $env:TEMP 'morphr-mt-stderr.txt'
Remove-Item $mtStdout, $mtStderr -Force -ErrorAction SilentlyContinue
Write-Step "UIAccess-Manifest wird eingebettet ..."
$mtProcess = Start-Process -FilePath $mtPath `
    -ArgumentList @('-nologo', '-manifest', ('"' + $manifest + '"'), ('-outputresource:"' + $exe + '";#1')) `
    -PassThru -NoNewWindow -RedirectStandardOutput $mtStdout -RedirectStandardError $mtStderr
if (-not $mtProcess.WaitForExit(30000)) {
    Stop-Process -Id $mtProcess.Id -Force -ErrorAction SilentlyContinue
    throw 'mt.exe hat nach 30 Sekunden nicht beendet. Manifest-Einbettung abgebrochen.'
}
if (Test-Path $mtStdout) { Get-Content $mtStdout | ForEach-Object { Write-Host $_ } }
if (Test-Path $mtStderr) { Get-Content $mtStderr | ForEach-Object { Write-Host $_ } }
if ($mtProcess.ExitCode -ne 0) { throw "UIAccess-Manifest konnte nicht eingebettet werden (mt.exe Exit-Code $($mtProcess.ExitCode))." }
Write-Step "UIAccess-Manifest erfolgreich eingebettet."

# Zertifikat kommt als Base64-PFX aus GitHub Secrets (MORPHR_SIGNING_CERT_BASE64).
# Fortschrittsmeldungen enthalten niemals den Inhalt der Secrets oder das Passwort.
Write-Step 'Pruefe vorhandene GitHub-Signing-Secrets ...'
$certB64 = $env:MORPHR_SIGNING_CERT_BASE64
$certPassword = $env:MORPHR_SIGNING_CERT_PASSWORD
if ([string]::IsNullOrWhiteSpace($certB64) -or [string]::IsNullOrWhiteSpace($certPassword)) {
    throw 'UIAccess-Build abgebrochen: GitHub Secrets MORPHR_SIGNING_CERT_BASE64 und MORPHR_SIGNING_CERT_PASSWORD fehlen.'
}
Write-Step ("Signing-Secrets vorhanden (Base64-Laenge: {0}; Passwort ist gesetzt)." -f $certB64.Length)

$certPath = Join-Path $env:TEMP 'morphr-signing.pfx'
try {
    Write-Step 'Dekodiere Base64-Zertifikat ...'
    $pfxBytes = [Convert]::FromBase64String($certB64)
    Write-Step ("Base64 erfolgreich dekodiert ({0} Bytes)." -f $pfxBytes.Length)

    Write-Step "Schreibe temporaere PFX-Datei: $certPath"
    [IO.File]::WriteAllBytes($certPath, $pfxBytes)
    Write-Step ("PFX-Datei geschrieben ({0} Bytes)." -f (Get-Item $certPath).Length)
    Remove-Variable pfxBytes -ErrorAction SilentlyContinue

    Write-Step 'Wandle PFX-Passwort in SecureString um ...'
    $pfxPasswordSecure = ConvertTo-SecureString $certPassword -AsPlainText -Force
    Write-Step 'SecureString erstellt. Pruefe PFX-Datei und Passwort mit Get-PfxData ...'
    $pfxData = Get-PfxData -FilePath $certPath -Password $pfxPasswordSecure
    Write-Step 'Get-PfxData erfolgreich; PFX-Inhalt ist lesbar.'

    Write-Step 'Suche das oeffentliche End-Entity-Zertifikat in der PFX ...'
    $publicCert = $pfxData.EndEntityCertificates | Select-Object -First 1
    if (-not $publicCert) { throw 'Kein Signaturzertifikat in der PFX-Datei gefunden.' }
    $certThumbprint = $publicCert.Thumbprint
    Write-Step ("Zertifikat gefunden: Subject='{0}', Thumbprint={1}, Ablauf={2}." -f $publicCert.Subject, $certThumbprint, $publicCert.NotAfter)

    $certFile = Join-Path $dist 'MORPHR-CodeSigning.cer'
    Write-Step "Exportiere oeffentliches Zertifikat nach $certFile ..."
    Export-Certificate -Cert $publicCert -FilePath $certFile -Type CERT -Force | Out-Null
    Write-Step ("CER-Export erfolgreich ({0} Bytes)." -f (Get-Item $certFile).Length)

    # Zertifikatimport mit certutil in separatem Prozess und automatischen Wiederholungen.
    # Wenn der Import haengt oder fehlschlaegt, wird er bis zu 5-mal erneut versucht.
    $certutilPath = Join-Path $env:SystemRoot 'System32\certutil.exe'
    if (-not (Test-Path -LiteralPath $certutilPath -PathType Leaf)) {
        throw "certutil.exe wurde nicht gefunden: $certutilPath"
    }

    function Add-MorphrCertificateToUserStore {
        param(
            [Parameter(Mandatory=$true)]
            [ValidateSet('Root','TrustedPublisher')]
            [string]$StoreName,
            [Parameter(Mandatory=$true)]
            [string]$CertificatePath,
            [int]$MaxAttempts = 2,
            [int]$TimeoutSeconds = 30
        )

        for ($attempt = 1; $attempt -le $MaxAttempts; $attempt++) {
            $stdout = Join-Path $env:TEMP ("morphr-certutil-{0}-{1}-out.txt" -f $StoreName, $attempt)
            $stderr = Join-Path $env:TEMP ("morphr-certutil-{0}-{1}-err.txt" -f $StoreName, $attempt)
            Remove-Item $stdout, $stderr -Force -ErrorAction SilentlyContinue

            Write-Step ("Zertifikatimport nach {0}: Versuch {1}/{2} ..." -f $StoreName, $attempt, $MaxAttempts)
            $process = $null
            try {
                $arguments = @('-f', '-addstore', $StoreName, ('"' + $CertificatePath + '"'))
                $process = Start-Process -FilePath $certutilPath `
                    -ArgumentList $arguments `
                    -PassThru -NoNewWindow `
                    -RedirectStandardOutput $stdout `
                    -RedirectStandardError $stderr

                if (-not $process.WaitForExit($TimeoutSeconds * 1000)) {
                    Write-Warning ("Import nach {0} hat {1} Sekunden ueberschritten." -f $StoreName, $TimeoutSeconds)
                    Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
                    try { $process.WaitForExit() } catch { }
                    throw 'Zeitlimit beim Zertifikatimport erreicht.'
                }

                if (Test-Path $stdout) { Get-Content $stdout | ForEach-Object { Write-Host $_ } }
                if (Test-Path $stderr) { Get-Content $stderr | ForEach-Object { Write-Host $_ } }

                if ($process.ExitCode -eq 0) {
                    Write-Step ("Zertifikat erfolgreich in {0} importiert." -f $StoreName)
                    return
                }
                throw ("certutil fehlgeschlagen (Exit-Code {0})." -f $process.ExitCode)
            }
            catch {
                Write-Warning ("Versuch {0}/{1} fuer {2} fehlgeschlagen: {3}" -f $attempt, $MaxAttempts, $StoreName, $_.Exception.Message)
                if ($attempt -lt $MaxAttempts) {
                    Write-Step 'Warte 3 Sekunden und versuche den Zertifikatimport erneut ...'
                    Start-Sleep -Seconds 3
                }
            }
            finally {
                if ($process) { $process.Dispose() }
            }
        }

        throw ("Zertifikat konnte nach {0} Versuchen nicht in {1} importiert werden." -f $MaxAttempts, $StoreName)
    }

    Write-Step 'Importiere Zertifikat nach LocalMachine\Root (nur temporaerer GitHub-Runner) ...'
    Add-MorphrCertificateToUserStore -StoreName 'Root' -CertificatePath $certFile

    Write-Step 'Importiere Zertifikat nach LocalMachine\TrustedPublisher ...'
    Add-MorphrCertificateToUserStore -StoreName 'TrustedPublisher' -CertificatePath $certFile

    Write-Step 'Suche signtool.exe im Windows SDK ...'
    $signtoolPath = Find-WindowsSdkTool -ToolName 'signtool.exe'
    if (-not $signtoolPath) { throw 'signtool.exe (Windows SDK) nicht gefunden.' }
    Write-Step "signtool.exe gefunden: $signtoolPath"

    Write-Step 'Starte Code-Signierung von morphr.exe (Online-Zeitstempel; Netzwerk erforderlich) ...'
    $signStart = Get-Date
    $signExitCode = 1
    foreach ($ts in @('http://timestamp.digicert.com', 'http://timestamp.sectigo.com')) {
        & $signtoolPath sign /fd SHA256 /f $certPath /p $certPassword /tr $ts /td SHA256 $exe
        $signExitCode = $LASTEXITCODE
        if ($signExitCode -eq 0) { break }
        Write-Warning "Zeitstempel-Server $ts fehlgeschlagen, versuche den naechsten ..."
    }
    Write-Step ("SignTool sign beendet nach {0} mit Exit-Code {1}." -f ((Get-Date) - $signStart).ToString('mm\:ss'), $signExitCode)
    if ($signExitCode -ne 0) { throw "MORPHR-Code-Signierung fehlgeschlagen (SignTool Exit-Code $signExitCode)." }

    Write-Step 'Starte Signaturpruefung (signtool verify /pa /v) ...'
    $verifyStart = Get-Date
    & $signtoolPath verify /pa /v $exe
    $verifyExitCode = $LASTEXITCODE
    Write-Step ("SignTool verify beendet nach {0} mit Exit-Code {1}." -f ((Get-Date) - $verifyStart).ToString('mm\:ss'), $verifyExitCode)
    if ($verifyExitCode -ne 0) { throw "Signaturpruefung fehlgeschlagen (SignTool Exit-Code $verifyExitCode)." }
    Write-Step 'Signatur erfolgreich geprueft.'
} catch {
    Write-Step ("FEHLER im Zertifikats-/Signaturabschnitt: {0}" -f $_.Exception.Message)
    throw
} finally {
    Write-Step 'Entferne temporaere PFX-Datei ...'
    Remove-Item $certPath -Force -ErrorAction SilentlyContinue
    Write-Step 'Temporaere PFX-Bereinigung abgeschlossen.'
}

# Build-ID: erkennt einen neuen Build auch dann, wenn die Versionsnummer gleich geblieben ist.
Write-Step 'Berechne Build-ID (SHA-256) ...'
$buildId = (Get-FileHash $exe -Algorithm SHA256).Hash.Substring(0, 16).ToLower()
Write-Step "Build-ID erstellt: $buildId"

# Symbol fuer Installer, Verknuepfungen und Deinstallation (die App schreibt es selbst).
$ico = Join-Path $dist 'morphr.ico'
if (Test-Path $ico) { Remove-Item $ico -Force }
try {
    Write-Step 'Erzeuge App-Symbol (maximal 20 Sekunden) ...'
    $iconProcess = Start-Process -FilePath $exe -ArgumentList @('--write-icon', ('"' + $ico + '"')) -PassThru -WindowStyle Hidden
    if (-not $iconProcess.WaitForExit(20000)) {
        Stop-Process -Id $iconProcess.Id -Force -ErrorAction SilentlyContinue
        Write-Warning 'Symbol-Erzeugung dauerte zu lange und wurde uebersprungen.'
    }
} catch { Write-Warning 'Symbol konnte nicht erzeugt werden; der Installer nutzt das Standardsymbol.' }
if (-not (Test-Path $ico)) { Write-Warning 'Symbol wurde nicht erzeugt; der Installer nutzt das Standardsymbol.' }

# --- 2. NSIS ------------------------------------------------------------------------------------
function Find-Makensis {
    $cmd = Get-Command makensis.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    foreach ($base in @(${env:ProgramFiles(x86)}, $env:ProgramFiles)) {
        if (-not $base) { continue }
        $candidate = Join-Path $base 'NSIS\makensis.exe'
        if (Test-Path $candidate) { return $candidate }
    }
    return $null
}
Write-Step 'Suche NSIS makensis.exe ...'
$makensis = Find-Makensis
if (-not $makensis) {
    if (Get-Command winget -ErrorAction SilentlyContinue) {
        Write-Step 'NSIS wird per winget installiert (einmalig, UAC-Abfrage moeglich) ...'
        & winget install --id NSIS.NSIS -e --silent --accept-package-agreements --accept-source-agreements
        Write-Step 'Suche NSIS makensis.exe ...'
        $makensis = Find-Makensis
    }
}
if (-not $makensis) {
    throw 'NSIS (makensis.exe) nicht gefunden. Bitte installieren: https://nsis.sourceforge.io/Download  - danach dieses Skript erneut starten.'
}

# --- 3. Installer bauen -------------------------------------------------------------------------
$out = Join-Path $dist ("MORPHR-Setup-$version.exe")
if (Test-Path $out) { Remove-Item $out -Force }
$nsi = Join-Path $PSScriptRoot 'morphr.nsi'
$defs = @("/DVERSION=$version", "/DVERSION4=$version4", "/DBUILDID=$buildId", "/DPAYLOAD=$exe", "/DOUTFILE=$out", "/DCERTFILE=$certFile", "/DCERTTHUMBPRINT=$certThumbprint")
if ((Test-Path $ico) -and ((Get-Item $ico).Length -gt 0)) { $defs += "/DICON=$ico" }

Write-Step "Starte NSIS: $makensis"
Push-Location $PSScriptRoot
try {
    & $makensis /V2 @defs $nsi
    if ($LASTEXITCODE -ne 0) { throw "makensis ist fehlgeschlagen (Code $LASTEXITCODE)." }
} finally { Pop-Location }

Write-Host ''
Write-Step "Fertig: $out"
Write-Host 'Doppelklick auf diese Datei installiert MORPHR oder aktualisiert eine vorhandene Installation.'
Write-Host 'Protokoll der Installation: %TEMP%\MORPHR-Setup.log'
Write-Host 'Stille Installation/Update ohne Fenster:  MORPHR-Setup-<Version>.exe /S'
