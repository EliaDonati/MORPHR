# MORPHR UIAccess (selbstsigniertes Testzertifikat)

Der Build bettet `uiAccess="true"` in `morphr.exe` ein und signiert die App mit dem PFX aus den GitHub-Secrets. Der Installer enthaelt nur den oeffentlichen CER-Teil. Bei interaktiver Installation fragt er ausdruecklich, ob genau dieses Zertifikat in die Computer-Zertifikatsspeicher `Root` und `TrustedPublisher` importiert werden darf. Bei Ablehnung wird MORPHR normal installiert, UIAccess bleibt jedoch inaktiv. Bei stiller Installation (`/S`) wird das Zertifikat aus Sicherheitsgruenden nicht importiert.

## Zertifikat einmalig erstellen

Auf einem Windows-PC PowerShell im Projektordner oeffnen:

```powershell
Set-ExecutionPolicy -Scope Process Bypass
.\installer\Create-UIAccessCertificate.ps1
```

Das Skript erzeugt `installer\certificates\MORPHR-UIAccess.pfx`, `.cer` und eine Base64-TXT-Datei. PFX und Passwort sind geheim: niemals committen, hochladen oder weitergeben. Dasselbe Zertifikat fuer alle Versionen verwenden.

## GitHub Secrets

Repository → Settings → Secrets and variables → Actions → New repository secret:

- Name `MORPHR_SIGNING_CERT_BASE64`; Value = kompletter einzeiliger Inhalt von `MORPHR-UIAccess-base64.txt`.
- Name `MORPHR_SIGNING_CERT_PASSWORD`; Value = das PFX-Passwort.

Die Action signiert die App, exportiert nur das oeffentliche CER und bettet es in den Installer ein. Nur Setup-EXE und CER werden als Release-Assets veroeffentlicht.

## Wichtiger Sicherheitshinweis

Ein selbstsigniertes Zertifikat ist nicht allgemein vertrauenswuerdig. Die Zustimmung im Installer fuegt es als Stammzertifikat und vertrauenswuerdigen Herausgeber auf diesem Computer hinzu. Das ist eine bewusste Vertrauensentscheidung; Nutzer sollen den Installer nur aus einer vertrauenswuerdigen Quelle ausfuehren. Fuer eine oeffentliche Verteilung ist ein oeffentlich vertrauenswuerdiges Code-Signing-Zertifikat die richtige Loesung. UIAccess benoetigt ausserdem die Installation in einem geschuetzten Ordner wie `C:\Program Files`. UIAccess hebt UAC Secure Desktop, Sperrbildschirm oder Strg+Alt+Entf nicht auf.

Beim Deinstallieren entfernt MORPHR das von diesem Installer registrierte Zertifikat aus beiden Speichern. Andere Installationen/Programme, die dasselbe Zertifikat verwenden, koennen dadurch ebenfalls ihr Vertrauen verlieren; daher dieses Zertifikat nur fuer MORPHR verwenden.


Die Workflow-Datei muss im GitHub-Repository auf oberster Ebene unter `.github/workflows/release.yml` liegen (nicht innerhalb von `cursor-morph-rust`).
