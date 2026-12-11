# MORPHR – automatischer Windows-Build und GitHub-Release

Dieses Repository enthält die MORPHR-Rust-App und den Go-Installer. GitHub Actions installiert Rust/Cargo und Go in einer Windows-Build-Umgebung, kompiliert die App, bettet exakt diese EXE in den Installer ein und baut `MORPHR_Setup.exe`.

## Einmalig einrichten

1. Den Inhalt dieses Ordners in das Repository `EliaDonati/MORPHR` hochladen (die Dateien `Cargo.toml` und `Cargo.lock` sowie die Ordner `.github`, `src`, `assets` und `installer-go` müssen direkt im Repository-Hauptordner liegen).
2. Auf GitHub unter **Settings → Actions → General** sicherstellen, dass Actions erlaubt sind und der Workflow Schreibrechte für Releases besitzt. Der Workflow fordert `contents: write` selbst an.
3. Den Commit auf den Standardbranch pushen.

## Eine neue Version veröffentlichen

Die beigefügte Version ist bereits auf **0.21.0** gesetzt. Für den ersten Release diesen Stand committen und pushen. Bei jeder späteren Version zuerst `version` in `Cargo.toml` erhöhen und `Cargo.lock` mitcommitten. Danach einen exakt passenden Tag pushen:

```powershell
git tag v0.21.0
git push origin main
git push origin v0.21.0
```

Der Tag muss exakt zur Version in `Cargo.toml` passen. Bei einer Abweichung bricht der Workflow absichtlich ab.

## Was automatisch passiert

- GitHub Actions installiert die aktuelle stabile Rust-Toolchain (inklusive Cargo) und Go 1.23 auf `windows-latest`.
- `cargo build --release` erstellt `morphr.exe` für Windows x64.
- Diese frisch gebaute EXE wird als `morphr.exe.gz` in den Go-Installer eingebettet.
- Der Installer wird mit derselben Versionsnummer gebaut. Seine Anzeige „Enthält MORPHR vX.Y.Z“ kommt aus derselben `Cargo.toml`-Version.
- `MORPHR_Setup.exe` wird als Workflow-Artefakt abgelegt und bei einem Tag zusätzlich an den GitHub-Release angehängt.

## Wie MORPHR das Update erkennt

Die Update-Prüfung bleibt ausschließlich in der installierten MORPHR-App. Sie prüft beim Start standardmäßig nach vier Sekunden GitHub (sofern „Beim Start nach Updates suchen“ aktiviert ist). Sobald der Workflow einen Release mit höherer Versionsnummer veröffentlicht hat, zeigt MORPHR in der App „Neue Version verfügbar“ an. Der Nutzer kann dann die Release-Seite öffnen und den neuen Installer herunterladen.

Der Installer selbst führt keine GitHub-Abfrage aus und aktualisiert sich nicht selbst. Er installiert immer die App-EXE, die beim Build frisch eingebettet wurde. Die App installiert das Update nicht still im Hintergrund; der neue Installer muss heruntergeladen und ausgeführt werden.

## Manuelles Testen

Unter **Actions → MORPHR Windows Release → Run workflow** lässt sich ein Build manuell starten. Das erzeugt ein herunterladbares Artefakt, aber keinen Release. Für einen Release muss ein Versions-Tag `vX.Y.Z` gepusht werden.
