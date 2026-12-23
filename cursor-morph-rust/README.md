# MORPHR

MORPHR is a Windows desktop app that imports animated `.ani` cursors and morphs between their shapes. It uses the MORPHR icon in the window, task switcher, and Task Manager app list, plus a notification-area icon that reopens the app while it runs in the background. The transition duration defaults to **0.16 seconds** and can be adjusted from **0.03 to 3 seconds**.

## How the morph works

Both cursor outlines are turned into signed distance fields and interpolated into one single solid shape. The shape keeps the interpolated area of both cursors, so it never shrinks, gets thin or turns transparent, and its edges are re-sharpened so they stay crisp mid-transition. Frames are shrunk once on import to the size Windows shows them at (canvas 192x192), so every later step works on small images.

## Run the app

Use `MORPHR_V2.5.exe` in the output folder, or build from source with Rust:

```powershell
cargo run --release
```

The executable is written to `target\release\morphr.exe`.

## Use desktop-wide morphing

1. Use the large **Cursor-ZIP auswählen** button to select the supplied `cursor.zip` (or a ZIP containing the 17 numbered Windows `.ani` cursor roles).
2. Choose a transition duration. It starts at 0.16 seconds.
3. Click **Auf Windows anwenden & starten**. MORPHR extracts cursors under `%LOCALAPPDATA%\MORPHR\Cursors`, saves the existing cursor registry settings once, and applies the cursor set.
4. While Live-Morph is active, MORPHR replaces the Windows system cursor roles with transparent placeholders and draws the matching animated cursor in a topmost overlay. A dedicated background renderer owns the overlay window and advances both cursor transitions and ANI frames even while the main window is minimized or hidden. With V-Sync on (default) the overlay frame rate follows the refresh rate of the monitor under the pointer (e.g. 120 FPS only on a 120 Hz display); with V-Sync off the FPS control can be set from 30 to 240. The overlay reasserts topmost order over normal windows and the taskbar, and uses a larger drawing canvas to avoid cropping larger cursors. The main panel is vertically scrollable so its bottom controls remain reachable in shorter windows.
5. Click **Live-Morph stoppen** or **Windows-Cursor wiederherstellen** to reload the saved original Windows cursor settings.

Closing the window while Live-Morph is active hides MORPHR and keeps it running. Click the MORPHR icon in the notification area to reopen the window, or start `MORPHR.exe` again. If the app is interrupted while transparent cursors are installed, MORPHR imports the saved original cursor settings and reloads them on its next launch. The app only writes the current user's cursor settings and does not require administrator rights.

The app shows total process Working Set and Private Bytes separately from its compressed cursor image buffers.






## Neu in v4

Das Fenster ist grösser (1180x800) und in eine Vorschau-Spalte und eine Einstellungs-Spalte mit fünf Tabs geteilt (inzwischen sieben, siehe unten).

| Tab | Inhalt |
| --- | --- |
| **Cursor** | Cursorgrösse (0,5x bis 3x), Morph-Dauer (0,03 bis 3 s), Animationsgeschwindigkeit der `.ani`-Dateien (0,1x bis 4x), V-Sync (Bildrate = Monitor-Hz) oder feste Overlay-Bildrate |
| **Effekte** | Schatten (Deckkraft, Weichzeichnung, Versatz X/Y), Bewegungsunschärfe (Stärke in ms) mit simulierter Mausbewegung in der Vorschau |
| **Tastenkürzel** | Globale Hotkeys, frei belegbar (Standard: Strg+Alt+M pausieren, O Fenster öffnen, Pfeil hoch/runter Grösse, S Schatten, B Unschärfe) |
| **System** | Autostart mit Windows, Cursor-Paket wechseln, Einstellungen zurücksetzen |
| **Leistung** | Overlay-FPS, Renderzeit, Frame-Budget, CPU, RAM, Verlaufsgrafik |

Alle Einstellungen werden automatisch in `%LOCALAPPDATA%\MORPHR\settings.ini` gespeichert.

### Autostart
Der Schalter legt unter `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` den Eintrag `MORPHR` an (`morphr.exe --autostart`). Beim Anmelden wartet MORPHR 3 s, laedt das zuletzt benutzte Cursor-Paket (Kopie in `%LOCALAPPDATA%\MORPHR\packs\`), startet Live-Morph und bleibt unsichtbar im Tray. Schlaegt das fehl, oeffnet sich das Fenster.

### Hinweise
- Gross skalierte Cursor werden bei mehr als ca. 192 px Abstand vom Hotspot abgeschnitten.
- Die Bewegungsunschärfe zeichnet bei schneller Bewegung jedes Bild neu; die Leistung-Seite zeigt, wie viel Zeit das kostet.
- Ist ein Hotkey schon von einem anderen Programm belegt, markiert MORPHR ihn rot.


## Cursor-Physik (neu)

Im Tab **Physik** reagiert der Cursor auf Mausbewegung und Klicks. Ein Feder-Dämpfer-Modell steuert drei Dinge, der Hotspot bleibt dabei exakt unter der Maus:

- **Neigung**: Bei Seitwärtsbewegung schwingt der Cursor-Körper nach und federt zurück.
- **Dehnung**: In Bewegungsrichtung wird der Cursor bei hohem Tempo leicht gestreckt (und senkrecht dazu gestaucht, das Volumen bleibt ungefähr gleich).
- **Klick**: Beim Drücken der linken oder rechten Maustaste federt er kurz ein.

Vorlagen: **Dezent** (Standard), **Verspielt**, **Gummi**, **Straff**. Alle Werte (Neigung, Dehnung, Federhärte, Dämpfung, Einfedern) sind frei einstellbar. Hotkey: Strg+Alt+P schaltet die Physik ein oder aus. Die Vorschau simuliert Bewegung und Klicks, solange der Tab offen ist.

### Optimierung
Das Overlay berechnet und kopiert nur noch den Bildbereich, der sich geändert hat (statt 384x384 px je Bild). Steht der Cursor still und die Feder ist zur Ruhe gekommen, wird nichts neu gezeichnet. Die Seite **Leistung** zeigt Renderzeit und Frame-Budget.

## Cursor-Pakete und Profile teilen (0.25.0)

**Cursor-Pakete:** Im Tab **Pakete** liegen alle gespeicherten Cursor-ZIPs als Kacheln mit Vorschau (Zeiger und Hand). **Pakete hinzufügen …** nimmt ein oder mehrere ZIPs und legt Kopien unter `%LOCALAPPDATA%\MORPHR\packs\` ab; die Originale darfst du danach löschen. Ein Klick auf eine Kachel wechselt das Paket (läuft Live-Morph, wird es mit den neuen Cursorn automatisch neu angewendet). „Entfernen“ (mit Rückfrage) löscht die Kopie; das aktive Paket lässt sich nicht entfernen. Vorschaubilder werden einmal erzeugt, als `<Name>.thumbs` neben dem ZIP gespeichert und danach nur noch gelesen. Frühere Einstellungen mit einem ZIP-Pfad werden beim ersten Start automatisch in die Bibliothek übernommen.

**Profile teilen:** Im Tab **Profile** exportiert **Exportieren** (pro Profil), **Aktuelle Einstellungen exportieren …** oder **Alle eigenen exportieren …** kleine `.ini`-Dateien im Profilformat. **Profile importieren …** speichert jede gewählte Datei als eigenes Profil (bei gleichem Namen „Name (2)“, nichts wird überschrieben). Aus fremden Dateien werden nur Profilwerte gelesen, nie Tastenkürzel oder Dateipfade, und Werte werden auf gültige Grenzen gesetzt.

## Pro-App-Regeln (0.27.0)

Im Tab **Apps** legst du Regeln fest, z. B. „in `krita.exe` Profil *Präzision* und Paket *Stift*“. Ist das Programm im Vordergrund, stellt MORPHR Profil und/oder Cursor-Paket ein; beim Wechsel zu einem anderen Programm (oder beim Beenden von Live-Morph) kommt alles wieder zurück. Was du in der Zwischenzeit von Hand änderst, bleibt erhalten. **Standardmäßig ist die Funktion aus** und wirkt nur bei laufendem Live-Morph. Mit eingeschalteter Funktion wird das aktive Programm etwa dreimal pro Sekunde abgefragt, sonst gar nicht. Unter „Zuletzt aktive Programme“ findest du Programme zum Anklicken, nachdem du kurz in sie gewechselt hast. Regeln gehören zum Gerät und sind nicht Teil von Profilen (also auch nicht von Export/Import). Nach einem Absturz im Spiel startet MORPHR wieder mit deinen normalen Einstellungen, weil die Regelwerte nicht dauerhaft gespeichert werden.

## Fenster schont die Grafikkarte (0.27.1)

Ein offenes Fenster zeichnet im Ruhezustand nur noch etwa einmal pro Sekunde. Das pulsierende „LIVE“ und die animierte Cursor-Vorschau sind jetzt ein Schalter (**System → Oberfläche → Dauer-Animationen im Fenster**, standardmäßig aus) und laufen nur, solange das Fenster im Vordergrund ist. Im Tab **Leistung** zeigt „Fenster zeichnet gerade … Bilder pro Sekunde“, wie viel das Fenster arbeitet.

## Schneefall im Hintergrund (0.30.0)

Schneeflocken fallen hinter den Karten durchs Fenster; nahe Flocken sind größer und schneller als ferne. Unter **System → Schneefall** lässt er sich **ausschalten** (dann wird nichts gezeichnet und nichts angefordert) und Menge sowie Tempo einstellen. Der Schnee bewegt sich nur, solange das Fenster im Vordergrund ist (dabei etwa 30 Bilder pro Sekunde, im Tab Leistung zu sehen); im Hintergrund oder minimiert steht er still und kostet nichts.

## Vorschau der Cursor-Pakete links (0.30.1)

Oben links zeigt die Vorschau jetzt alle Cursor des gewählten Cursor-Pakets als Raster. Im Tab **Pakete** wechselt sie, sobald du mit der Maus über ein anderes Paket fährst (Hinweis „aktiv“ oder „unter der Maus“). Die frühere Übergangs-Vorschau (Von → Nach, „Übergang abspielen“) gibt es nur noch in den Tabs **Effekte** und **Physik**, wo man die Wirkung von Schatten, Glühen, Unschärfe und Physik sehen muss; in den anderen Tabs wird sie nicht mehr berechnet.

## Tray-Menü, Profile und Klick-Wellen (neu)

### Tray-Menü
Rechtsklick auf das MORPHR-Symbol im Infobereich öffnet ein Menü: **MORPHR öffnen** (Standard, auch Links-/Doppelklick), **Live-Morph pausieren / fortsetzen**, **Profile**, **Effekte** (Schatten, Bewegungsunschärfe, Physik, Klick-Wellen, Cursor-Glühen), **Cursor-Grösse** (0,75x bis 3x) und **Beenden**. „Beenden“ gibt zuerst die echten Windows-Cursor zurück und schliesst dann das Programm. Haken im Menü zeigen den aktuellen Zustand.

### Profile
Im Tab **Profile** lassen sich die aktuellen Einstellungen unter einem Namen speichern und wieder anwenden. Ein Profil enthält Effekte (inkl. Klick-Wellen und Cursor-Glühen), Physik, Morph-Dauer, Animationstempo, V-Sync/Overlay-Bildrate, aber keine Tastenkürzel, kein ZIP und keine Cursor-Auswahl. Mitgeliefert: **Standard**, **Verspielt**, **Präzision**, **Präsentation**, **Minimal** (nicht löschbar). Eigene Profile liegen als `.ini` unter `%LOCALAPPDATA%\MORPHR\profiles\`. Das Profil, das genau den aktuellen Werten entspricht, ist im Tab und im Tray-Menü markiert.

### Klick-Wellen
Im Tab **Effekte** (Abschnitt „Klick-Wellen“): Beim Klicken laufen zwei Ringe vom Mauszeiger aus (links blau, rechts türkis). Sie bleiben am Ort des Klicks und liegen unter dem Cursor. Einstellbar sind Grösse (20 bis 90 px), Dauer (150 bis 1500 ms) und Deckkraft. Standardmässig eingeschaltet. Die Wellen erscheinen nur im Live-Morph auf dem Desktop, nicht in der Vorschau. Sie sind auf die 384x384 px grosse Overlay-Fläche begrenzt.

### Cursor-Glühen (neu)
Im Tab **Effekte** (Abschnitt „Cursor-Glühen“, standardmässig aus): ein farbiger Schein um die Form des Cursors, auch während des Morphs und der Physik-Verformung. Farbe wahlweise **Akzentfarbe**, **Cursorfarbe** (Hauptfarbe der Cursorfüllung ohne dünnen Umriss, folgt dem Morph) oder **Eigene Farbe**. Einstellbar sind Reichweite (2 bis 32 px bei Grösse 1x, wächst mit der Cursorgrösse) und Stärke. Der Schein erscheint auch in der Vorschau, liegt unter Cursor und Schatten und ist im Tray-Menü schaltbar. Performance: Der Schein wird nur neu berechnet, wenn sich das Bild ändert; der Aufwand hängt von der Grösse des betroffenen Bereichs ab, nicht vom Radius. Er ist wie die Klick-Wellen auf die 384x384 px grosse Overlay-Fläche begrenzt.

### Neues Design
Die Oberfläche ist ruhiger: flache Gruppen statt Rahmen und Trennlinien, Schiebeschalter statt Kontrollkästchen, eine einzeilige Tab-Leiste, Einstellungszeilen mit kurzer Beschriftung links und Regler rechts. Längere Erklärungen stehen als Tooltip an der Beschriftung. Alle Einstellungen sind unverändert vorhanden.


## Installer (empfohlen)
`installer\Build-Installer.bat` (Doppelklick) baut die App und erzeugt `dist\MORPHR-Setup-<Version>.exe`.
Das ist ein normaler Setup-Assistent (Willkommen, Komponenten, Zielordner, Installation, Fertig). Er installiert nach
`C:\Program Files\MORPHR`, legt den Startmenü-Eintrag an (optional Desktop-Symbol und „Mit Windows starten“) und trägt
MORPHR unter *Apps & Features* ein. Ist MORPHR schon installiert, erkennt der Installer das und ersetzt die Programmdatei
am bisherigen Ort (Einstellungen, Profile und Cursor in `%LOCALAPPDATA%\MORPHR` bleiben erhalten). Ein laufendes MORPHR
wird dafür beendet und die Windows-Cursor werden zurückgegeben. Stille Installation/Update: `MORPHR-Setup-<Version>.exe /S`.
Protokoll: `%TEMP%\MORPHR-Setup.log`. Details: `UIACCESS.md`.

## Funken-Schweif (v0.19)

Tab **Effekte → Funken-Schweif** (standardmäßig aus; im Profil „Verspielt“ an, im Tray-Menü unter „Effekte“ schaltbar). Bei schneller Mausbewegung (ab ca. 350 Pixel pro Sekunde) hinterlässt der Cursor kleine Funken oder vierzackige Sterne. Sie entstehen entlang des zurückgelegten Weges, bleiben am Ort, treiben leicht auseinander, sinken und verblassen. Einstellbar: Form (Funken / Sterne / Gemischt), Farbe (Akzent / Cursorfarbe / Eigene / Regenbogen), Dichte, Lebensdauer, Größe. Wie die Klick-Wellen wird der Schweif in die 384×384-Overlayfläche unter den Cursor gezeichnet; er ist daher auf rund 190 Pixel Länge begrenzt und blendet zum Rand hin aus. In der Vorschau erscheint er nicht, nur live. Im Sparmodus sind es weniger und schlichtere Funken.

## Vollbild-Programme
In einem exklusiven Vollbild (viele Spiele, manche Videos) kann Windows keine Overlay-Fenster anzeigen. Damit der Zeiger nicht unsichtbar wird, gibt MORPHR dort den normalen Windows-Cursor zurück und setzt danach von selbst fort. Einstellbar unter *System → Vollbild-Programme*: **Bei jedem Vollbild** (Standard), **Nur exklusives Vollbild** oder **Nie**.

## Zeiger beim Tippen
Blendet Windows den Zeiger beim Tippen aus („Zeiger beim Eingeben ausblenden“), bleibt das MORPHR-Overlay-Fenster unverändert und zeigt nur ein leeres Bild. So blitzt der Zeiger bei einem Tastendruck nicht mehr kurz auf. Sobald du die Maus bewegst, ist der Morph-Cursor sofort wieder da.

## Unterstützte Cursor-Formate (0.29.4)

- **Dateien im ZIP:** `.ani`, `.cur`, `.ico` und `.png` (eine PNG-Datei nur, wenn ihr Name eine Rolle hat).
- **Bilder in den Cursorn:** 32-Bit mit Alpha, außerdem 1, 4, 8, 16 und 24 Bit (mit Farbpalette und AND-Maske), BI_BITFIELDS und **PNG-komprimierte Bilder** (alle Farbtypen und Bittiefen, auch Interlace).
- **Animation:** Abspielreihenfolge (`seq`) und Zeit je Bild (`rate`) werden gelesen. Unterschiedliche Zeiten wandelt MORPHR in einen gleichmäßigen Takt um (Bilder wiederholen sich entsprechend).
- **Rollen:** Dateiname mit Nummer `01`–`17` (wie bisher). Hat kein Cursor im Paket eine Nummer, erkennt MORPHR die Rolle am Namen, z. B. `Normal Select`, `Link Select`, `Text Select`, `Busy`, `Unavailable`, `Zeiger`, `Hand`, `Beschäftigt`. Jede Rolle wird nur einmal vergeben.
- **Hotspot:** `.cur` und `.ani` bringen ihn mit. Bei `.ico` und `.png` schätzt MORPHR ihn nach Rolle (Pfeile oben links, Text/Fadenkreuz/Größe in der Mitte, Pin unten Mitte).
- **Windows-Cursor:** `.cur`, `.ico` und `.png` schreibt MORPHR beim Anwenden als normale ANI-Datei. Lädt Windows eine Datei trotzdem nicht, wird sie als 32-Bit-Cursor neu geschrieben (Eintrag im Log).
- Nicht lesbare Einzelbilder einer Animation werden übersprungen; nur wenn gar keins lesbar ist, gibt es einen Fehler. Nicht unterstützt: RLE-komprimierte Bitmaps, Bildformate außer DIB/PNG.
