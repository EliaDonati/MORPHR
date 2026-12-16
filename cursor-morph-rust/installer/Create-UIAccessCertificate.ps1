# Erstellt ein selbstsigniertes MORPHR-Code-Signing-Zertifikat fuer Tests auf eigenen PCs.
# Dieses Zertifikat ist NICHT oeffentlich vertrauenswuerdig. Andere Nutzer muessen die CER-Datei
# bewusst in die Windows-Zertifikatsspeicher importieren.
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$out = Join-Path $here 'certificates'
New-Item -ItemType Directory -Force -Path $out | Out-Null
$pfxPath = Join-Path $out 'MORPHR-UIAccess.pfx'
$cerPath = Join-Path $out 'MORPHR-UIAccess.cer'
$b64Path = Join-Path $out 'MORPHR-UIAccess-base64.txt'

if (Test-Path $pfxPath) { throw "PFX existiert bereits: $pfxPath. Nicht ueberschreiben; fuer Updates dasselbe Zertifikat weiterverwenden." }
$password = Read-Host 'Neues PFX-Passwort eingeben' -AsSecureString
$cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=MORPHR Local UIAccess Signing' -FriendlyName 'MORPHR Local UIAccess Signing' -CertStoreLocation 'Cert:\CurrentUser\My' -KeyAlgorithm RSA -KeyLength 3072 -HashAlgorithm SHA256 -KeyExportPolicy Exportable -NotAfter (Get-Date).AddYears(3)
Export-PfxCertificate -Cert $cert -FilePath $pfxPath -Password $password | Out-Null
Export-Certificate -Cert $cert -FilePath $cerPath -Type CERT | Out-Null
$raw = [IO.File]::ReadAllBytes($pfxPath)
[IO.File]::WriteAllText($b64Path, [Convert]::ToBase64String($raw), [Text.Encoding]::ASCII)
Write-Host ''
Write-Host 'Zertifikat erstellt:' -ForegroundColor Green
Write-Host "PFX (geheim, NICHT hochladen): $pfxPath"
Write-Host "CER (oeffentlich):             $cerPath"
Write-Host "Base64 fuer GitHub Secret:     $b64Path"
Write-Host ''
Write-Host 'GitHub Actions Secrets anlegen:' -ForegroundColor Cyan
Write-Host 'MORPHR_SIGNING_CERT_BASE64 = kompletter Inhalt der Base64-TXT-Datei'
$plain = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($password)
try { $pw = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($plain) } finally { [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($plain) }
Write-Host 'MORPHR_SIGNING_CERT_PASSWORD = das eingegebene PFX-Passwort'
Write-Host ''
Write-Host 'WICHTIG: Zertifikat noch nicht automatisch vertrauenswuerdig. Fuer UIAccess muss die CER-Datei auf jedem Ziel-PC bewusst als vertrauenswuerdiger Herausgeber und Stammzertifizierungsstelle installiert werden.' -ForegroundColor Yellow
