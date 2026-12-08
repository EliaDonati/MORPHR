# MORPHR über Task-Manager & Co. anzeigen (UIAccess)

## Warum liegt die Maus bei manchen Fenstern darunter?
Windows ordnet Fenster in *Ebenen* (Z-Order-Bänder). Normale Programme – auch „Als Administrator ausgeführte“ –
liegen in der Standard-Ebene; ein topmost-Overlay liegt darüber. Der **Task-Manager**, die Bildschirmtastatur
und andere Systemwerkzeuge liegen aber in der höheren **UIAccess-Ebene**. Dort kommt ein normales Programm
nicht hin, egal wie oft es `HWND_TOPMOST` setzt.

## Was MORPHR jetzt tut
| Situation | Verhalten |
|---|---|
| Normale Fenster (auch mit Adminrechten) | Overlay liegt oben (wie bisher, Topmost wird alle 20 ms erneuert). |
| **UAC-Abfrage / Sperrbildschirm / Strg+Alt+Entf** (sicherer Desktop) | Dort kann *kein* Programm zeichnen. MORPHR erkennt das (`OpenInputDesktop`), pausiert automatisch, zeigt den **echten Cursor** und macht danach von selbst weiter. Siehe `morphr.log`. |
| **Task-Manager, Systemfenster** | Nur mit UIAccess-Installation (unten) liegt das Overlay darüber. |

## UIAccess-Installation (ein Befehl)
PowerShell im Projektordner öffnen und ausführen:

```powershell
.\uiaccess\install-uiaccess.ps1
```

Das Skript fragt selbst nach Administratorrechten und erledigt alles: Release-Build (falls nötig), Manifest mit
`uiAccess="true"` einbetten, mit selbstsigniertem Zertifikat signieren (nur auf diesem PC vertraut), nach
`C:\Program Files\MORPHR` installieren, **Startmenü-Eintrag mit Symbol** anlegen, Eintrag unter
**Apps & Features** erzeugen und einen vorhandenen Autostart-Eintrag auf den neuen Pfad umstellen.
Danach ist MORPHR eine normale App: Windows-Taste, „MORPHR“ tippen, Enter; in der Taskleiste anheften geht ebenfalls.
Im Tab **System** steht dann „UIAccess aktiv“ (grün).

Windows verlangt alle drei Dinge (Manifest, Signatur, Ort in `Program Files`), sonst startet die EXE nicht
(„Vom Server wurde ein Verweis zurückgegeben“) – deshalb gibt es genau diesen einen Weg.

- Aktualisieren nach Codeänderungen: Skript einfach erneut ausführen (baut neu, ersetzt die Installation).
- Deinstallieren: `.\uiaccess\install-uiaccess.ps1 -Uninstall` oder über **Apps & Features**. Einstellungen in
  `%LOCALAPPDATA%\MORPHR\` bleiben erhalten.
- Ohne automatischen Start: Schalter `-NoLaunch`.

Hinweis: `cargo run` bleibt unverändert und läuft ohne UIAccess.

## Absturzschutz
Stürzt MORPHR ab, während Live-Morph die echten Cursor durch transparente ersetzt hat, wäre die Maus unsichtbar.
Dagegen gibt es drei Stufen:
1. **Wächter-Prozess** (`morphr.exe --watchdog <pid>`, Tab *System* → Absturzschutz, standardmäßig an): läuft nur
   während Live-Morph, wartet auf das Ende von MORPHR und stellt dann die ursprünglichen Cursor wieder her.
2. **Absturz-Hooks** im Programm (Panic und Ausnahmen) laden die Systemcursor sofort neu.
3. **Beim nächsten Start** holt MORPHR liegengebliebene Cursor automatisch zurück (Marker `blank-cursors-active`).
Grenze: „Prozessstruktur beenden“ im Task-Manager beendet auch den Wächter; dann greift Stufe 3 (oder Ab-/Anmelden).
