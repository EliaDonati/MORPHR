
    
  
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
Write-Host "[$(Get-Date -Format 'HH:mm:ss')] Installer-Vorbereitung gestartet."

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

Write-Host 'Suche mt.exe im Windows SDK ...'
$mtPath = Find-WindowsSdkTool -ToolName 'mt.exe'
if (-not $mtPath) { throw 'mt.exe (Windows SDK) nicht gefunden. Windows SDK muss installiert sein.' }
Write-Host "mt.exe gefunden: $mtPath"

# Run mt.exe with a hard timeout and capture its output, so the Actions log shows
# whether manifest embedding is the step that is taking too long.
$mtStdout = Join-Path $env:TEMP 'morphr-mt-stdout.txt'
$mtStderr = Join-Path $env:TEMP 'morphr-mt-stderr.txt'
Remove-Item $mtStdout, $mtStderr -Force -ErrorAction SilentlyContinue
Write-Host "[$(Get-Date -Format 'HH:mm:ss')] UIAccess-Manifest wird eingebettet ..."
$mtProcess = Start-Process -FilePath $mtPath `
    -ArgumentList @('-nologo', '-manifest', ('"' + $manifest + '"'), ('-outputresource:"' + $exe + '";#1')) `
    -PassThru -NoNewWindow -RedirectStandardOutput $mtStdout -RedirectStandardError $mtStderr
if (-not $mtProcess.WaitForExit(30000)) {
    Stop-Process -Id $mtProcess.Id -Force -ErrorAction SilentlyContinue
    throw 'mt.exe hat nach 30 Sekunden nicht beendet. Manifest-Einbettung abgebrochen.'

