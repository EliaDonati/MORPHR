# Installer und Anzeige über Systemfenstern

## Installer
**Bauen** (einmal pro Version, auf dem Entwicklungs-PC): `installer\Build-Installer.bat` doppelklicken. Das Skript liest die
Version aus `Cargo.toml`, baut `cargo build --release`, findet NSIS (oder installiert es per `winget`) und erzeugt
`dist\MORPHR-Setup-<Version>.exe`. Voraussetzung: Rust (MSVC). Wichtig: Die Versionsnummer in `Cargo.toml` vor jedem
Bau erhöhen, sonst fragt der Installer „Reparatur?“.

**Installieren**: `MORPHR-Setup-<Version>.exe` doppelklicken, UAC bestätigen und den Assistenten durchklicken. Er
- beendet ein laufendes MORPHR (und gibt vorher die Windows-Cursor zurück),
- ersetzt die Programmdatei im bisherigen Installationsordner (Standard `C:\Program Files\MORPHR`); lässt sie sich nicht
  löschen, wird sie umbenannt und beim nächsten Neustart entfernt,
- legt Startmenü-Eintrag, optional Desktop-Symbol und optional den Autostart-Eintrag an,
- trägt MORPHR unter *Apps & Features* ein (daran erkennt er spätere Updates).

Update-Erkennung (Registry `HKLM\...\Uninstall\MORPHR`): nicht installiert = Neuinstallation; installiert ist älter oder
gleiche Version mit anderem Build = Update; gleiche Version und gleicher Build = Reparatur; installiert ist neuer =
Rückfrage. Bisherige Auswahl bleibt erhalten (Autostart, Desktop-Symbol). Einstellungen und Profile werden nie angefasst.

**Deinstallieren**: *Apps & Features* → MORPHR, oder `C:\Program Files\MORPHR\Uninstall.exe`. Auf Wunsch werden auch die
Einstellungen gelöscht.

**Fehlersuche**: Protokoll `%TEMP%\MORPHR-Setup.log` (Zielordner, Dateigröße der installierten EXE, Fehler).
Die Setup-Datei ist nicht von einer Zertifizierungsstelle signiert; SmartScreen kann auf anderen PCs „Unbekannter
Herausgeber“ zeigen.

## Warum liegt die Maus bei manchen Fenstern darunter?
Windows ordnet Fenster in *Ebenen*. Normale Programme (auch „Als Administrator ausgeführt“) liegen in der Standard-Ebene; ein
topmost-Overlay liegt darüber. Der **Task-Manager** und einige Systemwerkzeuge liegen in einer höheren Ebene („UIAccess“).
Der frühere Installer richtete dafür ein selbst signiertes Zertifikat ein. Das war fehleranfällig und ist entfallen; der
neue Installer entfernt ein solches altes Zertifikat (`MORPHR Local UIAccess`) beim Installieren und Deinstallieren.

| Situation | Verhalten |
|---|---|
| Normale Fenster (auch mit Adminrechten) | Overlay liegt oben (Topmost wird alle 20 ms erneuert). |
| **UAC-Abfrage / Sperrbildschirm / Strg+Alt+Entf** (sicherer Desktop) | Dort kann kein Programm zeichnen. MORPHR erkennt das, pausiert automatisch, zeigt den echten Cursor und macht danach von selbst weiter. |
| **Task-Manager, Systemfenster** | Können über dem Overlay liegen (Windows-Einschränkung). |

## Absturzschutz
Stürzt MORPHR ab, während Live-Morph die echten Cursor durch transparente ersetzt hat, wäre die Maus unsichtbar. Dagegen:
1. **Wächter-Prozess** (`morphr.exe --watchdog <pid>`, Tab *System* → Absturzschutz): läuft nur während Live-Morph und stellt
   nach dem Ende von MORPHR die ursprünglichen Cursor wieder her.
2. **Absturz-Hooks** (Panic und Ausnahmen) laden die Systemcursor sofort neu.
3. **Beim nächsten Start** holt MORPHR liegengebliebene Cursor automatisch zurück (Marker `blank-cursors-active`).
Grenze: „Prozessstruktur beenden“ im Task-Manager beendet auch den Wächter; dann greift Stufe 3 (oder Ab-/Anmelden).
