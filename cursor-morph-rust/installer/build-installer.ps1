# Baut MORPHR-Setup-<Version>.exe mit UIAccess-Manifest und Code-Signatur.
# Aufruf: .\installer\build-installer.ps1 [-SkipBuild]
# Erwartete Umgebung fuer GitHub Actions:
#   MORPHR_SIGNING_CERT_BASE64   Base64-kodierte PFX-Datei
#   MORPHR_SIGNING_CERT_PASSWORD Passwort der PFX-Datei
# Nur ASCII, damit Windows PowerShell 5.1 die Datei sicher lesen kann.

param(
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
$script:BuildStart = Get-Date

function Write-Step {
    param([Parameter(Mandatory = $true)][string]$Message)
    $elapsed = (Get-Date) - $script:BuildStart
    Write-Host ("[{0}] [+{1}] {2}" -f (Get-Date -Format 'HH:mm:ss'), $elapsed.ToString('mm\:ss'), $Message)
}

function Find-WindowsSdkTool {
    param([Parameter(Mandatory = $true)][string]$ToolName)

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
            foreach ($arch in @('x64', 'x86')) {
                $candidate = Join-Path $versionFolder.FullName (Join-Path $arch $ToolName)
                if (Test-Path -LiteralPath $candidate -PathType Leaf) { return $candidate }
            }
        }
    }
    return $null
}

function Add-CertificateToStore {
    param(
        [Parameter(Mandatory = $true)][System.Security.Cryptography.X509Certificates.X509Certificate2]$Certificate,
        [Parameter(Mandatory = $true)][System.Security.Cryptography.X509Certificates.StoreName]$StoreName
    )

    Write-Step "[$StoreName] Erstelle X509Store-Objekt ..."
    $store = New-Object System.Security.Cryptography.X509Certificates.X509Store(
        $StoreName,
        [System.Security.Cryptography.X509Certificates.StoreLocation]::CurrentUser
    )
    try {
        Write-Step "[$StoreName] Oeffne Zertifikatsspeicher (ReadWrite) ..."
        $store.Open([System.Security.Cryptography.X509Certificates.OpenFlags]::ReadWrite)
        Write-Step "[$StoreName] Zertifikatsspeicher geoeffnet. Pruefe vorhandenen Thumbprint ..."
        $existing = @($store.Certificates | Where-Object { $_.Thumbprint -eq $Certificate.Thumbprint })
        if ($existing.Count -gt 0) {
            Write-Step "[$StoreName] Zertifikat ist bereits vorhanden; Import wird uebersprungen."
        }
        else {
            Write-Step "[$StoreName] Fuege Zertifikat hinzu (Thumbprint: $($Certificate.Thumbprint)) ..."
            $store.Add($Certificate)
            Write-Step "[$StoreName] Zertifikat erfolgreich hinzugefuegt."
        }
    }
    finally {
        Write-Step "[$StoreName] Schliesse Zertifikatsspeicher ..."
        $store.Close()
        $store.Dispose()
        Write-Step "[$StoreName] Zertifikatsspeicher geschlossen."
    }
}

function Find-Makensis {
    $command = Get-Command 'makensis.exe' -ErrorAction SilentlyContinue
    if ($command) {
        if ($command.Source) { return $command.Source }
        if ($command.Path) { return $command.Path }
    }
    $candidates = @(
        (Join-Path $env:ProgramFiles 'NSIS\makensis.exe'),
        (Join-Path ${env:ProgramFiles(x86)} 'NSIS\makensis.exe')
    )
    foreach ($candidate in $candidates) {
        if ($candidate -and (Test-Path -LiteralPath $candidate -PathType Leaf)) { return $candidate }
    }
    return $null
}

function Invoke-External {
    param(
        [Parameter(Mandatory = $true)][string]$FilePath,
        [Parameter(Mandatory = $true)][string[]]$Arguments,
        [Parameter(Mandatory = $true)][string]$Description
    )
    Write-Step "$Description ..."
    & $FilePath @Arguments
    $code = $LASTEXITCODE
    if ($code -ne 0) {
        throw "$Description fehlgeschlagen (Exit-Code $code)."
    }
    Write-Step "$Description erfolgreich."
}

$root = Split-Path -Parent $PSScriptRoot
$dist = Join-Path $root 'dist'
New-Item -ItemType Directory -Force -Path $dist | Out-Null

# Version aus Cargo.toml lesen.
$cargoToml = Join-Path $root 'Cargo.toml'
$versionLine = Select-String -Path $cargoToml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
if (-not $versionLine) { throw 'Keine Version in Cargo.toml gefunden.' }
$version = $versionLine.Matches[0].Groups[1].Value
$core = ($version -replace '[-+].*$', '')
$parts = @($core.Split('.') | ForEach-Object { if ($_ -match '^\d+$') { $_ } else { '0' } })
while ($parts.Count -lt 4) { $parts += '0' }
$version4 = ($parts[0..3] -join '.')
Write-Host "MORPHR Version $version"
Write-Step 'Installer-Vorbereitung gestartet.'

# 1. MORPHR-Build pruefen/erstellen.
$exe = Join-Path $root 'target\release\morphr.exe'
if (-not $SkipBuild) {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw 'cargo nicht gefunden. Rust installieren: https://rustup.rs'
    }
    Push-Location $root
    try {
        Invoke-External -FilePath 'cargo' -Arguments @('build', '--release', '--locked') -Description 'MORPHR Release-Build'
    }
    finally { Pop-Location }
}
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
    throw "MORPHR-Programmdatei nicht gefunden: $exe"
}

# 2. UIAccess-Manifest einbetten.
$manifest = Join-Path $PSScriptRoot 'morphr.manifest'
if (-not (Test-Path -LiteralPath $manifest -PathType Leaf)) { throw "UIAccess-Manifest fehlt: $manifest" }
Write-Step 'Suche mt.exe im Windows SDK ...'
$mtPath = Find-WindowsSdkTool -ToolName 'mt.exe'
if (-not $mtPath) { throw 'mt.exe (Windows SDK) nicht gefunden. Windows SDK muss installiert sein.' }
Write-Step "mt.exe gefunden: $mtPath"
$mtOut = Join-Path $env:TEMP 'morphr-mt-stdout.txt'
$mtErr = Join-Path $env:TEMP 'morphr-mt-stderr.txt'
Remove-Item $mtOut, $mtErr -Force -ErrorAction SilentlyContinue
Write-Step 'UIAccess-Manifest wird eingebettet ...'
$mtProcess = Start-Process -FilePath $mtPath -ArgumentList @('-manifest', "`"$manifest`"", "-outputresource:`"$exe`";#1") -PassThru -Wait -NoNewWindow -RedirectStandardOutput $mtOut -RedirectStandardError $mtErr
if ($mtProcess.ExitCode -ne 0) {
    $details = ''
    if (Test-Path $mtOut) { $details += Get-Content $mtOut -Raw }
    if (Test-Path $mtErr) { $details += Get-Content $mtErr -Raw }
    throw "Manifest-Einbettung fehlgeschlagen (Exit-Code $($mtProcess.ExitCode)). $details"
}
Write-Step 'UIAccess-Manifest erfolgreich eingebettet.'

# 3. Signaturzertifikat aus GitHub Secrets laden.
Write-Step 'Pruefe vorhandene GitHub-Signing-Secrets ...'
$certBase64 = $env:MORPHR_SIGNING_CERT_BASE64
$certPassword = $env:MORPHR_SIGNING_CERT_PASSWORD
if ([string]::IsNullOrWhiteSpace($certBase64)) { throw 'MORPHR_SIGNING_CERT_BASE64 fehlt.' }
if ([string]::IsNullOrWhiteSpace($certPassword)) { throw 'MORPHR_SIGNING_CERT_PASSWORD fehlt.' }
Write-Step "Signing-Secrets vorhanden (Base64-Laenge: $($certBase64.Length); Passwort ist gesetzt)."

$pfxPath = Join-Path $env:TEMP 'morphr-signing.pfx'
$cerPath = Join-Path $dist 'MORPHR-CodeSigning.cer'
Write-Step 'Dekodiere Base64-Zertifikat ...'
try { $pfxBytes = [Convert]::FromBase64String(($certBase64 -replace '\s', '')) }
catch { throw "MORPHR_SIGNING_CERT_BASE64 ist kein gueltiges Base64: $($_.Exception.Message)" }
[System.IO.File]::WriteAllBytes($pfxPath, $pfxBytes)
Write-Step "PFX-Datei geschrieben ($($pfxBytes.Length) Bytes)."

$securePassword = ConvertTo-SecureString -String $certPassword -AsPlainText -Force
Write-Step 'SecureString erstellt. Pruefe PFX-Datei und Passwort mit Get-PfxData ...'
$pfxData = Get-PfxData -FilePath $pfxPath -Password $securePassword
Write-Step 'Get-PfxData erfolgreich; PFX-Inhalt ist lesbar.'
$publicCert = $pfxData.EndEntityCertificates | Select-Object -First 1
if (-not $publicCert) { throw 'In der PFX-Datei wurde kein End-Entity-Zertifikat gefunden.' }
Write-Step "Zertifikat gefunden: Subject='$($publicCert.Subject)', Thumbprint=$($publicCert.Thumbprint), Ablauf=$($publicCert.NotAfter)."
[System.IO.File]::WriteAllBytes($cerPath, $publicCert.Export([System.Security.Cryptography.X509Certificates.X509ContentType]::Cert))
Write-Step "CER-Export erfolgreich ($((Get-Item $cerPath).Length) Bytes)."

# 4. Zertifikat nur im temporaeren GitHub-Runner vertrauen, damit SignTool pruefen kann.
$storeCert = New-Object System.Security.Cryptography.X509Certificates.X509Certificate2($cerPath)
try {
    Write-Step 'Importiere Zertifikat in Cert:\CurrentUser\Root (temporaerer GitHub-Runner) ...'
    Add-CertificateToStore -Certificate $storeCert -StoreName Root
    Write-Step 'Zertifikat erfolgreich in CurrentUser\Root importiert.'
    Write-Step 'Importiere Zertifikat in Cert:\CurrentUser\TrustedPublisher ...'
    Add-CertificateToStore -Certificate $storeCert -StoreName TrustedPublisher
    Write-Step 'Zertifikat erfolgreich in CurrentUser\TrustedPublisher importiert.'
}
finally { $storeCert.Dispose() }

# 5. SignTool suchen und MORPHR signieren/verifizieren.
$signtool = Find-WindowsSdkTool -ToolName 'signtool.exe'
if (-not $signtool) { throw 'signtool.exe (Windows SDK) nicht gefunden.' }
Write-Step "signtool.exe gefunden: $signtool"
Invoke-External -FilePath $signtool -Arguments @('sign', '/fd', 'SHA256', '/f', $pfxPath, '/p', $certPassword, $exe) -Description 'Signiere morphr.exe'
Invoke-External -FilePath $signtool -Arguments @('verify', '/pa', '/v', $exe) -Description 'Pruefe Signatur von morphr.exe'

# 6. Installer mit NSIS erstellen.
$makensis = Find-Makensis
if (-not $makensis) { throw 'makensis.exe nicht gefunden. NSIS muss installiert sein.' }
Write-Step "NSIS gefunden: $makensis"
$nsiFile = Join-Path $PSScriptRoot 'morphr.nsi'
if (-not (Test-Path -LiteralPath $nsiFile -PathType Leaf)) { throw "NSIS-Skript fehlt: $nsiFile" }
$icon = Join-Path $root 'assets\morphr.ico'
$outFile = Join-Path $dist "MORPHR-Setup-$version.exe"
$buildId = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant()
$nsiArgs = @(
    "/DVERSION=$version",
    "/DVERSION4=$version4",
    "/DBUILDID=$buildId",
    "/DPAYLOAD=`"$exe`"",
    "/DOUTFILE=`"$outFile`"",
    "/DCERTFILE=`"$cerPath`"",
    "/DCERTTHUMBPRINT=$($publicCert.Thumbprint)"
)
if (Test-Path -LiteralPath $icon -PathType Leaf) { $nsiArgs += "/DICON=`"$icon`"" }
$nsiArgs += $nsiFile
Invoke-External -FilePath $makensis -Arguments $nsiArgs -Description 'Erstelle MORPHR-Setup mit NSIS'
if (-not (Test-Path -LiteralPath $outFile -PathType Leaf)) { throw "NSIS hat keine Setup-Datei erstellt: $outFile" }

# 7. Auch den Installer signieren und Signatur pruefen.
Invoke-External -FilePath $signtool -Arguments @('sign', '/fd', 'SHA256', '/f', $pfxPath, '/p', $certPassword, $outFile) -Description 'Signiere MORPHR-Setup'
Invoke-External -FilePath $signtool -Arguments @('verify', '/pa', '/v', $outFile) -Description 'Pruefe Signatur von MORPHR-Setup'

Write-Step "FERTIG: $outFile"
Write-Step "Setup-Groesse: $((Get-Item $outFile).Length) Bytes."
Write-Step "Oeffentliches Zertifikat: $cerPath"
Remove-Item $pfxPath -Force -ErrorAction SilentlyContinue
Write-Step 'Temporaere PFX-Datei entfernt.'
