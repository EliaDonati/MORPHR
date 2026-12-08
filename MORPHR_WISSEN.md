# MORPHR – Wissensdatei (Schnellstart für neue Sitzungen)

> Zweck: Alles, was beim Durchlesen des Projekts `MORPHR.zip` gesammelt wurde, damit man nicht erneut den ganzen Code lesen muss.
> Stand: Analyse von `cursor-morph-rust-v5`, danach überarbeitet (siehe Abschnitt 14). Zeilenangaben in 1–13 beziehen sich auf v5 und verschieben sich leicht.
> Nicht gelesen/verändert: `target/` (nur Build-Artefakte: `morphr.exe` ≈ 6,8 MB, `morphr.pdb`, `.d`-Datei).

---

## 1. Was ist MORPHR?

Eine **Windows-Desktop-App in Rust** (egui/eframe), die animierte `.ani`-Cursor importiert und beim Wechsel der Cursor-Rolle (Pfeil → Hand → Textcursor …) **weich zwischen den Formen morpht**. Das Ganze läuft **systemweit**:

1. Die echten Windows-Systemcursor werden durch **transparente Platzhalter** ersetzt.
2. Ein **topmost Layered-Overlay-Fenster** (384×384 px) folgt der Maus und zeichnet den passenden (gemorphten) Cursor.
3. Zusätzlich: Schatten, Bewegungsunschärfe, Größe, Feder-Physik, globale Hotkeys, Autostart, Tray-Icon.

UI-Sprache: **Deutsch**. Zielplattform: **nur Windows** (`#![cfg_attr(windows, windows_subsystem = "windows")]`; viele Teile `#[cfg(windows)]`).

---

## 2. Projektstruktur

```
cursor-morph-rust-v5/cursor-morph-rust/
├── Cargo.toml / Cargo.lock
├── README.md                  (teils veraltet, siehe Abschnitt 11)
├── assets/
│   ├── morphr.ico             Tray-Icon (per include_bytes!, Bild-Offset aus ICO-Header)
│   └── transparent.cur        transparenter Platzhalter-Cursor (include_bytes!)
└── src/
    ├── main.rs     3630 Zeilen  Kern: Win32-FFI, Overlay, LiveEngine, ANI-Parser, Morph-Algorithmus, main()
    ├── ui.rs        741 Zeilen  egui-Oberfläche (impl eframe::App for CursorApp, Tabs, Widgets)
    ├── effects.rs   643 Zeilen  Nachbearbeitung: Größe, Schatten, Bewegungsunschärfe, Physik (reine CPU-Logik, getestet)
    └── config.rs    246 Zeilen  settings.ini lesen/schreiben, Hotkey-Tabelle
```

### Abhängigkeiten (Cargo.toml, Paket `morphr` v0.1.0, edition 2021)
- `eframe 0.36.2` (default-features aus, Features: `default_fonts`, `glow`)
- `flate2 1.1` (zlib-Kompression der Frames im RAM)
- `rfd 0.15` (Datei-Dialog)
- `zip 2.2` (nur `deflate`)
- Kein `windows`-Crate: **alle Win32-Aufrufe sind handgeschriebene `extern "system"`-Deklarationen** (`#[link(name="user32")]` etc., ab ca. Zeile 2521).
- Profile: `dev opt-level=1`; `release opt-level=3, lto="fat", codegen-units=1, strip=true`.
- Gebaut zuletzt mit rustc 1.100.1 (stable-x86_64-pc-windows-msvc). Entwickler-Pfad laut `.d`-Datei: `C:\Users\eliaa\Downloads\cursor-morph-rust-v5\...`

### Build / Start
```powershell
cargo run --release        # oder: cargo build --release → target\release\morphr.exe
cargo test                 # Tests in effects.rs und config.rs
```
`main.rs` hat selbst keine Tests.

---

## 3. Laufzeit-Dateien (alles unter `%LOCALAPPDATA%\MORPHR\`)

| Datei/Ordner | Inhalt |
|---|---|
| `settings.ini` | Einstellungen (`key=value`, wird alle ~1 s bei Änderung gespeichert) |
| `library.zip` | Kopie des zuletzt geladenen Cursor-ZIPs (für Autostart, auch wenn Original verschoben wird) |
| `Cursors\<Rolle>.ani` | extrahierte Cursor, z. B. `Arrow.ani`; dazu `morphr-transparent.cur` |
| `previous-cursors.reg` | einmaliges Backup von `HKCU\Control Panel\Cursors` (wird nur angelegt, wenn nicht vorhanden) |
| `blank-cursors-active` | Marker-Datei: solange vorhanden, sind transparente Cursor installiert → Crash-Recovery |
| `morphr.log` | Diagnose-Log (wird bei >200 kB gelöscht), Format `[unix-sekunden] Text` |

Registry: Autostart unter `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, Wert `MORPHR` = `"<exe>" --autostart`. Keine Admin-Rechte nötig.

---

## 4. Cursor-ZIP-Format (Eingabe)

- ZIP mit `.ani`-Dateien. Alle `.ani` erscheinen in den Dropdowns (Namen = Dateiname ohne Endung, `_` → Leerzeichen).
- **Für Live-Morph werden genau 17 nummerierte Dateien benötigt**: Dateiname beginnt mit `01`…`17` (zwei Ziffern). Zuordnung zu Rollen (`CURSOR_ROLES`):

| Nr | Rolle | Win32-Resource-ID |
|---|---|---|
| 01 | Arrow | 32512 |
| 02 | Hand | 32649 |
| 03 | IBeam | 32513 |
| 04 | Help | 32651 |
| 05 | AppStarting | 32650 |
| 06 | Wait | 32514 |
| 07 | Crosshair | 32515 |
| 08 | NWPen | 32631 |
| 09 | No | 32648 |
| 10 | SizeNS | 32645 |
| 11 | SizeWE | 32644 |
| 12 | SizeNWSE | 32642 |
| 13 | SizeNESW | 32643 |
| 14 | SizeAll | 32646 |
| 15 | UpArrow | 32516 |
| 16 | Pin | 32671 |
| 17 | Person | 32672 |

- Standard-Auswahl nach dem Laden: Quelle = Index 0, Ziel = Index 1.
- Beispielname im Test: `"01 Zeiger"`.

### ANI-/Icon-Parser (`parse_ani`, `decode_cursor_icon`)
- RIFF/`ACON`; liest `anih` (Jiffies bei Offset 28), `rate`, `LIST fram` → `icon`-Chunks.
- **Nur 32-Bit-DIB-Cursor ohne Kompression** werden unterstützt (`bpp==32`, `compression==0`, `planes==1`). Andere Formate → Fehler „Nicht unterstütztes Cursorformat“. **PNG-komprimierte Frames werden nicht unterstützt.**
- Alpha: hat das XOR-Bild kein Alpha, wird die AND-Maske genutzt.
- FPS = `60 / jiffies`, begrenzt auf 1–120. Es wird nur **ein globaler Takt pro ANI** verwendet (kein `seq`-Chunk, keine per-Frame-`rate`-Liste: spätere `rate`-Chunks überschreiben nur den Einzelwert).

---

## 5. Der Morph-Algorithmus (Herzstück, `main.rs` ab ~2995)

**Import (einmal pro Frame, `prepare_frame`):**
1. `fit_frame`: Frame wird per Box-Filter auf Windows-Cursorgröße geschrumpft (`GetSystemMetrics(13/14)`, begrenzt auf 8…96 px).
2. Auf **192×192-Canvas** setzen, Hotspot in die Mitte (96,96). `CANVAS_W/H = 192`, `SDF_SCALE = 1`.
3. Maske aus Alpha (≥128) → **Signed Distance Field** (EDT in `edt_1d`/`distance_to`), gespeichert als `i8` (Wert = Abstand·2, geclampt ±127, positiv = innen).
4. Metadaten pro Frame: `bounds`, `depth` (tiefster Punkt), `body`-Farbe (Kern), `edge`-Farbe (Rand).
5. RGBA + SDF werden **zlib-komprimiert** (`Compression::fast`) im RAM gehalten (`PreparedFrame`), erst bei Bedarf entpackt (`decode_cached`, 4 Cache-Slots: source/source_next/target/target_next).

**Morph (`blend_morph`, Parameter t = 0..1):**
- `t>=1` → `settle(B)`, `t<=0` → `settle(A)` (echte Original-Pixel, keine Rekonstruktion).
- Dazwischen: SDFs beider Seiten mit `te = smoothstep(t)` linear mischen, dann **Flächen-Erhalt**: per `select_nth_unstable` wird ein Bias so gesetzt, dass die Fläche = interpolierte Fläche beider Cursor ist (Form schrumpft/verschwindet nie; Bias geclampt −1…8).
- **Kanten nachschärfen** über SDF-Gradient (`gradient.clamp(0.35,1.0)`), `cover = smoothstep(-0.75, 0.75, signed)`.
- Farbe: Mischung aus echten Pixeln (gewichtet nach Alpha und SDF-Differenz) und generierter Fläche (`body`/`edge`); weiche Pixel (Alpha<0.75, z. B. Schatten) blenden separat über.
- Ergebnis wird als `ShapeSnapshot` (rgba+sdf+info) gespeichert → Basis für **mitten im Übergang unterbrochene Morphs** (neuer Übergang startet vom aktuellen Zwischenbild).

**ANI-Animation während des Morphs:** `render_cursor_frame` mischt zusätzlich **benachbarte ANI-Frames** (`source_mix`/`target_mix` = Nachkommaanteil der Frame-Position) → flüssige Animation. Die Uhr läuft mit `anim_speed`.

**Easing:** Live: `progress²·(3−2·progress)` (smoothstep). Vorschau: `progress − 0.12·sin(2π·progress)/(2π)`.

---

## 6. Live-Morph – Architektur & Threads

### Threads
- **UI-Thread** (egui): Fenster, Einstellungen, Vorschau. Hat `CursorApp`.
- **Overlay-/Background-Thread** (`start_background_signal`, ~Zeile 854–1237): erstellt und besitzt **Overlay-HWND, GDI-Objekte und Hotkeys**; Nachrichtenschleife über `MsgWaitForMultipleObjects` + `pump_thread_messages`. `timeBeginPeriod(1)` für 1-ms-Timer. (Kommentar im Code: HWND wurde vorher über Threadgrenzen verschoben → Abstürze.)
- Thread für Asset-Preload beim Anwenden (`asset_loader`, mpsc-Channel).

### Gemeinsamer Zustand
- `SharedState` (Arc): `fx: Mutex<Fx>`, `physics: Mutex<Physics>`, `hotkeys: Mutex<([Hotkey;7], bool)>`, Atomics: `hotkey_gen`, `hotkey_failed` (Bitmaske), `anim_speed_milli`, `paused`, `blank_path`, `perf_render_us`, `perf_fps_x10`.
- `BackgroundRunner`: `live_active`, `live_engine: Arc<Mutex<Option<LiveEngine>>>`, `live_fps`, `live_duration_ms`, `pending_blank`, `reopen_event`, `_tray`, `overlay_ready`.

### Ablauf „Auf Windows anwenden & starten“ (`apply_windows_cursors`, ~1239)
1. Prüfen: 17 nummerierte Rollen vorhanden; Overlay bereit; Assets geladen (sonst im Hintergrund laden und danach erneut aufrufen).
2. `%LOCALAPPDATA%\MORPHR\Cursors` anlegen, **Registry-Backup** (`reg export`, nur einmal).
3. `.ani` extrahieren, per `reg add … REG_EXPAND_SZ` für alle 17 Rollen setzen, `SystemParametersInfoW(0x0057)` (SPI_SETCURSORS) neu laden.
4. `start_live_handles`: Handles via `LoadCursorFromFileW` (eigene ANI) **und** `LoadCursorW` (Windows-Standard-Ressourcen) laden → `system_handles` (je 34 Einträge = 17·2) inkl. `CursorShape`-Maske (zur Erkennung). Transparente `.cur` schreiben, Marker `blank-cursors-active` anlegen.
5. `LiveEngine` erstellen und in den Hintergrund-Thread installieren, `live_active = true`.
6. **Erst nach dem ersten erfolgreich gezeichneten Overlay-Bild** ersetzt der Thread die echten Systemcursor per `SetSystemCursor` durch den transparenten (`blank_system_cursors`) – damit der Zeiger nie verschwindet, falls das Overlay nicht zeichnen kann.

### Erkennung des aktuellen Cursors (`LiveEngine::tick`)
- `GetCursorInfo` → Handle. Erst Handle-Vergleich mit `system_handles`; sonst **Formvergleich** (`cursor_shape` via `GetIconInfo`/`GetDIBits`, `shape_similarity` = IoU der Masken, Schwelle **≥ 0,88**, nur bei identischer Größe), Ergebnis in `cursor_match_cache`.
- Bei Wechsel: neuer `LiveTransition` (source = vorheriger, target = neuer; läuft schon einer, startet er vom `current_shape`-Snapshot).
- **Statische Cursor** (1 Frame, kein Übergang): nur einmal rendern (`static_drawn`), danach nur noch Overlay verschieben → nahezu 0 % CPU.

### Overlay (`LayeredOverlay`)
- Fenster-Styles: `WS_EX_LAYERED | TRANSPARENT | TOOLWINDOW | NOACTIVATE | TOPMOST`-Mix (`0x00080000|0x20|0x80|0x08000000|0x08`), Klasse `"STATIC"`, Popup.
- 384×384, Hotspot in der Mitte; Position = Mauszeiger − 192.
- `CreateDIBSection` 32 Bit BGRA, **vormultipliziert**; `present()` konvertiert nur die geänderte Region; `UpdateLayeredWindow` (ULW_ALPHA = 2).
- `raise_topmost` alle ≥50 ms (`SetWindowPos HWND_TOPMOST`), weil Explorer/Taskleiste sich darüber schieben können.
- `GetCursorPos` wird direkt vor dem Zeichnen neu gelesen (Latenz).

### Sicherheitsnetze (wichtig beim Debuggen!)
- Liefert das Overlay >2 s (vor erstem Bild) bzw. >5 s kein Bild → Log-Eintrag, **SPI_SETCURSORS**, `live_active=false`; UI zeigt Hinweis und ruft `stop_live()`.
- `ensure_cursor_visible()`: ruft bis zu 32× `ShowCursor(1)`, bis `CURSOR_SHOWING`.
- `recover_abandoned_cursor_override()` in `main()`: existiert `blank-cursors-active`, wird `previous-cursors.reg` importiert + Cursor neu geladen.
- Pausieren (Hotkey/Button): Overlay verstecken + SPI_SETCURSORS (echter Cursor sichtbar); Fortsetzen: Blank-Cursor erneut anwenden.

### Single-Instance & Tray
- Benannter Event `Local\MORPHR_<exe-Name>`: zweiter Start setzt den Event und beendet sich → erste Instanz zeigt ihr Fenster.
- Tray-Icon (`TrayRunner`, verstecktes Fenster `MORPHRTrayHost`, Callback-Message `0x8007`): Links-Klick (`0x0202`) / Doppelklick (`0x0203`) → Event → Fenster sichtbar + Fokus.
- Fenster schließen bei aktivem Live-Morph: `CancelClose` + `Visible(false)`; Texturen und Frame-Puffer werden freigegeben (RAM sparen).

---

## 7. Effekte & Physik (`effects.rs`)

Konstanten: `BASE_W/H = 192`, `OUT_W/H = 384`, `SIZE_MIN 0.5`, `SIZE_MAX 3.0`.

### `Fx` (Standardwerte / Grenzen)
| Feld | Default | Bereich |
|---|---|---|
| `size` | 1.0 | 0,5–3,0 |
| `shadow` | false | – |
| `shadow_opacity` | 0.45 | 0–1 |
| `shadow_blur` | 3.0 | 0–12 px |
| `shadow_dx / dy` | 2.0 / 3.0 | −12…12 px |
| `motion_blur` | false | – |
| `blur_ms` | 30 | 5–100 ms |

### `Physics` (Feder-Dämpfer; Presets in `PHYSICS_PRESETS`)
| Preset | tilt° | stretch | stiffness | damping | click_squash |
|---|---|---|---|---|---|
| Dezent (Default) | 6 | 0.08 | 260 | 0.55 | 0.05 |
| Verspielt | 14 | 0.18 | 180 | 0.32 | 0.12 |
| Gummi | 24 | 0.35 | 120 | 0.18 | 0.20 |
| Straff | 4 | 0.05 | 480 | 0.80 | 0.03 |

Grenzen: tilt 0–35, stretch 0–0.6, stiffness 40–600, damping 0.05–1.2, click_squash 0–0.3.

`PhysState::step`: 3 Federn (Rotation, Dehnung, Klick-Puls), Sub-Stepping (~4 ms, max 12 Schritte, `dt` ≤ 0.05 s). Zielrotation ≈ `(vx − 0.4·vy)/3000` · tilt; Zielstreckung ≈ `speed/3500` · stretch; Klick → `−click_squash`. Richtung (`dir`) zieht um 50 % pro Schritt zur Bewegungsrichtung, wenn `speed > 80`. Geschwindigkeit wird im Overlay-Thread mit ~30 ms Glättung aus `GetCursorPos`-Deltas berechnet; Klickstatus via `GetAsyncKeyState(0x01|0x02)`.

### `compose_into` (Render-Pipeline)
1. Sichtbaren Inhalt (Bounding Box) bestimmen.
2. Vorwärtsmatrix `F = scale · S · R` (Drehung um Hotspot, Streckung in Bewegungsrichtung, Flächenerhalt `s_perp = 1/√s_par`); Inverse für Rück-Sampling, **bilinear** auf vormultiplizierten Texeln. Identitätsfall = direkte Kopie.
3. **Bewegungsunschärfe**: bis zu 24 abgeschwächte Kopien entlang des Weges (`MAX_TRAIL = 96 px`), sichtbar erst ab ≥ 0,75 px Schweiflänge.
4. **Schatten**: Alpha → 2× Box-Blur (Prefix-Summen), versetzt, *unter* alles gelegt.
5. Rückkonvertierung zu nicht-vormultipliziertem RGBA; gibt **geänderte Region** zurück → Aufrufer löscht alte Region (`clear_region`) und vereint (`region_union`). Nur dieser Bereich wird neu berechnet/kopiert (Performance-Optimierung).

Neuzeichnen nur wenn: `dirty`, Fx geändert, Blur aktiv/gerade beendet oder `Xf::differs` (Schwellen 0,0015/0,002/0,02).

### Tests in `effects.rs` (9)
identity_keeps_shape, scaling_grows, shadow_adds_pixels_below_right, motion_blur_needs_speed, all_effects_at_max_do_not_panic, physics_follows_and_settles, physics_is_stable_for_all_presets, hotspot_stays_put_under_rotation, region_clear_and_reuse. In `config.rs` (3): roundtrip, garbage_is_safe, labels.

---

## 8. Einstellungen & Hotkeys (`config.rs`)

### `settings.ini` – Schlüssel
`size, shadow, shadow_opacity, shadow_blur, shadow_dx, shadow_dy, motion_blur, blur_ms, phys_enabled, phys_tilt, phys_stretch, phys_stiffness, phys_damping, phys_squash, phys_sensitivity, phys_deadzone, phys_vtilt, phys_dir_follow, phys_click_speed, phys_click_bounce, phys_tilt_invert, duration, anim_speed, fps, hotkeys_enabled, hotkey0..hotkey6 ("mods,vk"), source, target, zip_path, loop_preview`

Beim Laden: ungültige Werte werden ignoriert, danach geclampt: `duration 0.03–3.0`, `anim_speed 0.1–4.0`, `fps 30–240`, `mods & 0xF`.
Defaults: `duration 0.16`, `anim_speed 1.0`, `fps 120`, `hotkeys_enabled true`, `loop_preview true`.

### Hotkeys (global, `RegisterHotKey` im Overlay-Thread, `MOD_NOREPEAT 0x4000`)
Modifier-Bits: ALT=1, CONTROL=2, SHIFT=4, WIN=8. Hotkey-ID = Index + 1. Standard = **Strg+Alt +**:

| ID | Funktion | Taste |
|---|---|---|
| 1 | Live-Morph pausieren/fortsetzen | M |
| 2 | MORPHR-Fenster öffnen | O |
| 3 | Cursor größer (+0,1) | ↑ |
| 4 | Cursor kleiner (−0,1) | ↓ |
| 5 | Schatten ein/aus | S |
| 6 | Bewegungsunschärfe ein/aus | B |
| 7 | Physik ein/aus | P |

Schon belegte Kürzel → `hotkey_failed`-Bit → rote Warnung im UI. Änderungen im UI erhöhen `hotkey_gen` → Thread registriert neu.

---

## 9. UI (`ui.rs`)

- Fenster 1180×800 (min 880×600), eigenes Icon (prozedural in `morphr_window_icon`, 64×64, Pfeil/„M“-Zickzack auf blauviolettem Quadrat).
- Dunkles Theme; Farben: `ACCENT (112,120,255)`, `MINT (64,214,168)`, `DANGER (214,84,98)`, `AMBER (232,176,72)`, `MUTED`, `TEXT`, `STAGE`.
- Layout: `ScrollArea` vertikal; ab ≥900 px Breite **2 Spalten** (links Vorschau/Übergang/Desktop, rechts Tabs), sonst untereinander.
- Header: Logo (2 Kreise), Badge `LIVE`/`PAUSIERT`/`BEREIT`, bei Live zusätzlich FPS- und CPU-Badge.
- **Links:** große Vorschau-Bühne (zeigt Ausschnitt um Hotspot, „VON/NACH“, Fortschrittsbalken), Karte „ÜBERGANG“ (Von/Nach-Dropdowns, Tauschen, Loop-Checkbox, „Übergang abspielen“), Karte „AUF DEM DESKTOP“ (Live-Morph starten/stoppen, Pausieren, Original-Cursor wiederherstellen, Statuszeile).
- **Rechts: 6 Tabs** – `Cursor` (Größe + Presets 0,75/1/1,5/2/3×, Morph-Zeit + Presets Schnell 0,08 / Weich 0,16 / Fließend 0,4 / Langsam 1,0, ANI-Tempo 0,1–4×, Overlay-FPS 30–240 in 10er-Schritten), `Effekte`, `Physik`, `Tastenkürzel`, `System` (Autostart, ZIP wechseln, Dateipfade, alles zurücksetzen – behält zip_path/source/target), `Leistung` (FPS, Renderzeit, Frame-Budget %, CPU, RAM Working-Set/Private, Sparkline der letzten 90 Messpunkte à 250 ms, Cursorpuffer-Größe).
- Vorschau simuliert Bewegung/Klicks nur, solange Tab **Effekte** (Blur) bzw. **Physik** offen ist.
- Preview-Rendering ist idle-sparsam (Repaint nur bei Animation/Bewegung, sonst 1 s bzw. 250 ms im Leistungs-Tab).

### Autostart-Ablauf (`--autostart`)
`main()` wartet 3 s → Fenster unsichtbar starten → ZIP laden (bei Autostart wird `library.zip` bevorzugt, Kandidatenliste umgedreht) → `preload_assets_sync` → `apply_windows_cursors` → Fenster nur sichtbar, wenn Live-Morph **nicht** läuft (Fallback bei Fehler).

---

## 10. Wichtige Konstanten & Magic Numbers

- Overlay 384×384, Canvas 192×192, Cursor-Zielgröße 8…96 px, Overlay-FPS 30–240 (Default 120).
- Dauer: UI 0,03–3 s; intern wird teils auf 0,03–5 s geclampt.
- Shape-Match-Schwelle 0,88; Topmost-Reassert 50 ms; Overlay-Timeout 2 s / 5 s; Autostart-Delay 3 s; Config-Save-Check 1 s; Log-Limit 200 kB.
- SPI-Code `0x0057` = `SPI_SETCURSORS`; `CREATE_NO_WINDOW 0x08000000` für `reg.exe`.
- Loop-Vorschau: 1,1 s Pause beim ersten Mal, 0,9 s nach jedem Durchlauf; Richtung wird dann umgekehrt (`reverse`).

---

## 11. Bekannte Unstimmigkeiten / Auffälligkeiten (beim Lesen bemerkt)

1. **Versionen uneinheitlich:** `Cargo.toml` = 0.1.0, Hinweis in `ui.rs` (System-Tab) = „MORPHR 0.2“, README erwähnt `MORPHR_V2.5.exe` und „Neu in v4“. Ordnername `…-v5`.
2. **README teils veraltet:** erwähnt „fünf Tabs“, es sind **sechs** (Physik kam dazu). Button-Namen im README („Auf Windows anwenden & starten“, „Cursor-ZIP auswählen“) weichen von der UI ab („Live-Morph starten“, „Cursor-ZIP auswählen“). README erwähnt „Strg+Alt+Pfeil hoch/runter“ ✔, Physik-Hotkey P ✔.
3. README beschreibt SDF-Größe/„shrunk to 192×192“ – im Code bestätigt (`CANVAS`), aber `fit_frame` begrenzt auf max. **96 px** Kantenlänge (`CANVAS_W/2`).
4. `LiveEngine` ignoriert `_amount` in `render_cursor_frame` (Parameter unbenutzt, `_amount`).
5. `animierte Vorschau` nutzt anderes Easing als Live-Modus (siehe Abschnitt 5).
6. Nicht unterstützt: PNG-komprimierte Cursor-Frames, 24/8-Bit-Cursor, `seq`/per-Frame-`rate` in ANI, `.cur`/`.ico` direkt, Nicht-Windows.
7. Große Skalierung (>~192 px Abstand vom Hotspot) wird abgeschnitten (Overlay 384×384).
8. `README` und UI-Texte sind Deutsch mit gemischter Schreibweise (ä/ae, ß/ss; z. B. „laedt“, „Schlaegt“).
9. Viel `unsafe`/Raw-FFI; Handles aus `LoadCursorFromFileW` werden bei `stop_live` nicht explizit mit `DestroyCursor` freigegeben (nur beim Blanking bei Fehler) – möglicher kleiner Handle-Leak beim mehrfachen Starten (nicht verifiziert).
10. `Cursor-Wechsel wird per Handle/Form erkannt` – Cursor, die Programme selbst zeichnen/ersetzen (eigene Handles), werden nur über die IoU-Formerkennung zugeordnet; bei Nichttreffer bleibt der letzte Cursor stehen.

---

## 12. Schnell-Referenz: Wo ändere ich was?

| Aufgabe | Datei / Funktion |
|---|---|
| Neuen Effekt (Glow, Farbtönung …) | `effects.rs` → `Fx` erweitern, `clamped()`, `compose_into`; `config.rs` (`to_text`/`from_text`); `ui.rs` → `tab_effects` |
| Neuer Physik-Parameter/Preset | `effects.rs` (`Physics`, `PHYSICS_PRESETS`, `PhysState::step`), `config.rs`, `ui.rs` → `tab_physics` |
| Neuer Hotkey | `config.rs` (`HOTKEY_COUNT`, `HOTKEY_NAMES`, `default_hotkeys`) + Behandlung in `main.rs` Overlay-Thread (`match id { … }`, ca. Zeile ~1000) |
| Morph-Qualität/Look | `main.rs` → `blend_morph`, `prepare_frame`, `settle` |
| Andere ANI-/Cursor-Formate | `main.rs` → `decode_cursor_icon`, `parse_ani` |
| Mehr/andere Cursor-Rollen | `CURSOR_ROLES`, `system_cursor_resource`, Prüfung auf 17 in `apply_windows_cursors`, `read_zip` (Bereich 1..=17) |
| Overlay-Größe | `effects.rs` `OUT_W/OUT_H` (+ Annahmen: Hotspot-Mitte, `96`-Offsets in `compose_into`, UI-UV-Ausschnitt in `draw_left`) |
| Overlay-Verhalten (Topmost, Latenz) | `LayeredOverlay` (`present`, `commit`, `raise_topmost`) |
| Registry/Backup/Recovery | `apply_windows_cursors`, `restore_windows_cursors`, `stop_live`, `recover_abandoned_cursor_override`, `restore_saved_cursor_settings` |
| Autostart | `set_autostart`, `autostart_enabled`, `main()` |
| Einstellungen speichern | `config.rs`, `main.rs` → `current_config`/`apply_config`/`maybe_save_config` |
| Performance-Anzeige | `ui.rs` → `tab_performance`, `main.rs` → `update_perf`, Overlay-Thread (`work_us`, `frames`) |
| UI-Layout/Farben | `ui.rs` (Konstanten oben, `draw_left`, `draw_right`, `card`, `tile`, `slider_f32`) |

### Zeilen-Orientierung `main.rs`
`1–31` Imports/Module · `33–73` Tab/SharedState · `75–180` Konstanten, Log, Registry-Helfer · `207–250` Rollen · `251–340` Datentypen · `364–500` Tray · `501–710` LiveEngine · `712–850` LayeredOverlay-/CursorApp-Struct · `854–1237` Overlay-Thread (Hotkeys, Loop) · `1239–1585` Apply/Restore/Stop · `1626–1790` ZIP/Config/Perf · `1792–2007` Vorschau-Rendering · `2009–2137` `render_cursor_frame` · `2140–2315` Win32-Structs, `cursor_shape` · `2315–2520` LayeredOverlay · `2521–2700` FFI-Deklarationen · `2707–2790` Config-Pfade/Autostart · `2789–2950` ZIP/ANI/Icon-Decoder · `2951–3110` Kompression, `prepare_frame` · `3112–3225` EDT/Distanz · `3229–3300` `fit_frame` · `3297–3500` Morph · `3500–3540` Icon · `3544–3630` Recovery + `main()`.

---

## 13. Ideen / mögliche nächste Schritte (nur Vorschläge, nichts davon umgesetzt)

- README und Versionsnummern vereinheitlichen (Cargo.toml, UI-Text, Dateiname der EXE).
- Handle-Freigabe (`DestroyCursor`) beim Stoppen prüfen.
- PNG-komprimierte Cursor-Frames und `seq`/per-Frame-Raten im ANI-Parser unterstützen.
- Tests für `main.rs` (ANI-Parser, `blend_morph`: Flächenerhalt, `t=0/1` identisch).
- Overlay größer/dynamisch machen, damit stark skalierte Cursor nicht abgeschnitten werden.
- Mehrmonitor-/High-DPI-Verhalten gezielt testen (im Code nicht explizit behandelt).

---

## 14. Änderungen nach v5 (diese Sitzung)

### Physik – 7 neue Parameter (`effects.rs` `Physics`, `config.rs`, `ui.rs` `tab_physics`)
| Feld | Default | Bereich | Wirkung |
|---|---|---|---|
| `sensitivity` | 1.0 | 0,2–3,0 | skaliert Wirkung der Mausgeschwindigkeit (Neigung + Dehnung) |
| `deadzone` | 0 | 0–800 px/s | darunter bleibt der Cursor ruhig; hebt auch die Schwelle für die Richtungsaktualisierung (min. 80) |
| `vertical_tilt` | 0.4 | 0–1 | Anteil der senkrechten Bewegung an der Neigung (vorher fest 0,4) |
| `dir_follow` | 0.5 | 0,05–1 | Richtungsfolge der Dehnung; **jetzt bildratenunabhängig** (Wert gilt pro 1/120 s, vorher 0,5 pro Frame) |
| `click_speed` | 1.5 | 0,5–4 | Klick-Feder-Härte als Faktor von `stiffness` (vorher fest 1,5) |
| `click_bounce` | 0.5 | 0,1–1,2 | Klick-Feder-Dämpfung (vorher fest 0,5) |
| `tilt_invert` | false | – | Neigung umkehren |
Defaults reproduzieren das alte Verhalten. Presets nutzen `..PHYS_BASE`. Neue Tests: `physics_extreme_settings_stay_stable`, `deadzone_keeps_cursor_calm_and_invert_flips_tilt`, `sensitivity_scales_reaction`. UI: Abschnitte BEWEGUNG / KLICK-FEDER + Button „Auf Vorlage Dezent zurücksetzen“.

### FPS-Takt (Overlay-Thread in `main.rs`)
Ursachen der falschen FPS in v5: (1) `last_frame = now` pro Frame + Aufrunden auf ganze ms → Drift/Untertakt (~111 statt 120); (2) **jede** Windows-Nachricht weckte `MsgWaitForMultipleObjects` und löste sofort ein Bild aus (ungleichmäßig/zu schnell); (3) FPS-Anzeige zählte Wiederholungen ohne Änderung mit.
Neu: fester Zeitpunkt `next_frame += interval` (Rückstand > 1 Intervall → Reset), **hochauflösender Waitable Timer** (`CreateWaitableTimerExW`, Flag 0x2, Fallback normaler Timer) als zweites Wait-Handle, Bild nur wenn `frame_due`. Pausiert: nur alle 50 ms nachsehen.

### Layering
- `OpenInputDesktop` schlägt fehl → sicherer Desktop (UAC/Sperrbildschirm/Strg+Alt+Entf): Overlay pausiert automatisch (echter Cursor via SPI_SETCURSORS), setzt von selbst fort. `SharedState.desktop_blocked`.
- Topmost wird alle **20 ms** (vorher 50) erneuert.
- Task-Manager u. ä. liegen im UIAccess-Z-Order-Band → nur mit UIAccess erreichbar: `UIACCESS.md`, `uiaccess/morphr-uiaccess.manifest`, `uiaccess/install-uiaccess.ps1` (Manifest + selbstsigniertes Zertifikat + `C:\Program Files\MORPHR`). `process_has_uiaccess()` (TokenUIAccess=26) → `SharedState.uiaccess`, Anzeige im System-Tab, Log-Zeile.

### Taskleisten-/Tray-Symbol
Ursachen: Fenstericon in v5 war nur ein **36×36-Quadrat in 64×64-Feld ohne Rundung**, hart (alpha 0/255); Tray nutzte die 64-px-PNG aus `morphr.ico`, von Windows heruntergerechnet. Neu: `icon_rgba(side)` zeichnet Rundquadrat + „M“ kantengeglättet in jeder Größe; `create_hicon(side)` baut ein 32-bit-HICON in exakt `SM_CXSMICON`/`SM_CXICON`; `try_set_window_icons()` (aufgerufen am Anfang von `CursorApp::ui`) setzt per `WM_SETICON` (Titel „MORPHR“ + PID-Prüfung). Tray nutzt `create_hicon`. `assets/morphr.ico` wird nicht mehr verwendet. Test: `icon_is_smooth_and_filled_at_all_sizes`.

### Nicht verifiziert
Kein Rust-Toolchain in der Sitzung → **nicht kompiliert/getestet**. Zuerst `cargo test` und `cargo build --release` ausführen.

---

## 15. Änderungen nach v6: Tray-Menü, Profile, Klick-Wellen

### Neue Datei `src/tray.rs`
- `TrayCommand` (OpenWindow, TogglePause, ToggleShadow, ToggleMotionBlur, TogglePhysics, ToggleRipple, SetSize(f32), ApplyProfile(String), Quit), `MenuEntry` (Item/Submenu/Separator), `MenuState`, `build_menu()` = **reine Logik, 6 Tests**.
- `#[cfg(windows)] mod win`: `CreatePopupMenu`/`AppendMenuW`/`TrackPopupMenu` (mit `TPM_RETURNCMD`), Menü-ID = Position in `commands` + 1. Statics `SHARED` (Arc<SharedState>) und `CTX` (egui::Context) werden in `start_background_signal` gesetzt, weil die Tray-Fensterprozedur keinen eigenen Zustand hat.
- Ablauf: Rechtsklick (`0x8007`, lparam `0x0205`) → `tray::on_right_click` (läuft im **UI-Thread**) → Menü → gewählter Befehl in `SharedState::tray_queue` + `request_repaint` → `CursorApp::handle_tray_commands` (am Anfang von `ui()`, vor dem Lesen von `fx`/`physics`).
- „Beenden“: `stop_live()` + `ViewportCommand::Close` (bei `live_enabled` würde der Close-Handler sonst nur verstecken).
- Neue SharedState-Felder: `tray_queue`, `live_on` (vom UI-Thread gepflegt), `active_profile` (Name des Profils mit exakt gleichen Werten).

### Profile (`config.rs`, `main.rs`, `ui.rs` Tab `Profile`)
- `Profile { fx, physics, duration, anim_speed, fps }`; Text = `Config::to_text` ohne `hotkey*`, `source`, `target`, `zip_path`, `loop_preview`. `builtin_profiles()`: Standard, Verspielt, Präzision, Präsentation, Minimal (geschützt: nicht überschreib-/löschbar).
- Speicherort `%LOCALAPPDATA%\MORPHR\profiles\<Name>.ini` (`profiles_dir()`), Namen per `sanitize_profile_name` (keine `\/:*?"<>|`, max. 40 Zeichen). Funktionen: `list_profiles`, `save_profile`, `load_profile`-Ersatz `find_profile`, `delete_profile`.
- `CursorApp`: `profiles` (Cache), `reload_profiles`, `apply_profile`, `apply_profile_by_name`, `save_profile_as`, `delete_profile`, `active_profile_name`/`refresh_active_profile` (jede Sekunde, vergleicht exakt per `PartialEq`). Anwenden setzt auch `duration`, `anim_speed`, `live_fps` (gehen im nächsten Bild an den Overlay-Thread).
- 7 Tabs jetzt: Cursor, Effekte, Physik, **Profile**, Tastenkürzel, System, Leistung.

### Klick-Wellen (`effects.rs`, Overlay-Thread in `main.rs`)
- `Fx` neu: `ripple` (Default **true**), `ripple_radius` 48 (20–90), `ripple_ms` 450 (150–1500), `ripple_opacity` 0,6 (0,1–1). `settings.ini`-Schlüssel: `ripple`, `ripple_radius`, `ripple_ms`, `ripple_opacity`.
- `effects::Ripples` (`spawn`, `step`, `draw_under`, `active`, `clear`): max. 6 gleichzeitig, `step` begrenzt dt auf 0,1 s. Zwei Ringe (zweiter 62 %, 0,18 verzögert), Ease-out, Dicke und Alpha klingen aus; Position = Klickort, relativ zur aktuellen Maus umgerechnet (Welle bleibt stehen). Gezeichnet **nach** `compose_into` per „dst over src“ (also unter dem Cursor); der Bereich wird mit dem Cursor-Bereich vereinigt (`last_region`).
- Overlay-Thread: steigende Flanke von `GetAsyncKeyState(0x01/0x02)` → `spawn`; `need` ist wahr, solange Wellen laufen und einmal danach (zum Löschen). Pause/Nicht-Live → `clear`.
- Nicht in der Vorschau. Grenze: Overlay 384×384, Wellen am Rand abgeschnitten.

### Prüfstand
- `cargo check` und `cargo check --tests` für `x86_64-pc-windows-msvc` (rustc 1.100.1, Linux-Cross-Check): **ohne Fehler**; 3 alte Warnungen (`unused unsafe` bei `input_desktop_blocked`, ungenutzte `WaitForSingleObject`, `compose` nur in Tests genutzt).
- Tests von `effects.rs`, `config.rs`, `tray.rs` liefen auf Linux (31 grün). **Nicht auf echtem Windows ausgeführt:** Tray-Menü, Overlay-Zeichnen der Wellen, Quit-Ablauf, Repaint bei verstecktem Fenster.


---

## 16. Änderungen nach v7: Cursor-Glühen und neues Design (v8)

### Cursor-Glühen (`effects.rs`, `config.rs`, `tray.rs`, `ui.rs`)
- `Fx` neu: `glow` (Default **false**), `glow_mode: GlowColor` (`Accent` | `Cursor` | `Custom`, Default Accent), `glow_radius` 10 (2–32 px, bei Größe 1×), `glow_intensity` 0,6 (0,05–1), `glow_color: [u8;3]` (nur für `Custom`, Default = Akzent 112,120,255). Konstanten `GLOW_RADIUS_*`, `GLOW_INTENSITY_MIN`, `GLOW_ACCENT`.
- `settings.ini`-Schlüssel: `glow`, `glow_mode` (0/1/2), `glow_radius`, `glow_intensity`, `glow_color` ("r,g,b"; ungültig → ignoriert, `parse_rgb`). Profile enthalten den Glow automatisch (Profil-Text = Config ohne Hotkeys usw.).
- Umsetzung in `compose_into` (keine Änderung am Overlay-Thread nötig, die Vorschau zeigt den Glow ebenfalls):
  1. `glow_r = round(glow_radius · size · 0.5)`, Rand (`margin`) wächst um `2·glow_r`.
  2. Nach der Bewegungsunschärfe: Alpha der Silhouette (`result`) kopieren, **2× `box_blur`** (Prefix-Summen → Aufwand unabhängig vom Radius) → Reichweite ≈ `2·glow_r`. Wird *vor* dem Schatten gebildet.
  3. Nach dem Schatten: Schein *unter* alles legen: `s = min(g·3, 1)`, `a = smoothstep(s) · intensity`, vormultipliziert `p += color · a·(1−p.alpha)`.
  4. Farbe: Accent = `GLOW_ACCENT`, Custom = `glow_color`, Cursor = `dominant_color` (Mittel der **Füllpixel**: Alpha ≥ 250 und alle vier Nachbarn ≥ 250, dünner Umriss zählt nicht; Fallback: alle Pixel mit Alpha ≥ 128). Wird nur im Modus Cursor berechnet.
- Neu zeichnen wie bisher nur bei `dirty`/geändertem `Fx`/Bewegung; im Stillstand 0 Mehraufwand. Grenze: 384×384-Overlay (bei Größe 3× und Reichweite 32 wird der Schein am Rand abgeschnitten).
- Tray: Menü „Effekte“ → „Cursor-Glühen“ (`TrayCommand::ToggleGlow`, Handler in `handle_tray_commands`). Kein Hotkey (würde `HOTKEY_COUNT` und den `match id` im Overlay-Thread ändern).
- Neue Tests: `effects.rs` (`glow_is_off_by_default_and_adds_halo_when_on`, `glow_color_modes_pick_the_right_color`, `glow_cursor_color_ignores_thin_outline`, `glow_respects_size_and_stays_inside_buffer`, `glow_values_are_clamped_and_modes_roundtrip`, `all_effects_at_max_do_not_panic` um Glow erweitert), `config.rs` (`glow_settings_roundtrip_and_garbage_is_ignored`; Hinweis: `1e99` wird wie ungültig behandelt, also Default statt Maximum), `tray.rs` (`checks_reflect_effects_size_and_profile` prüft `ToggleGlow`).

### Neues Design (`ui.rs` komplett überarbeitet; alle Einstellungen unverändert vorhanden)
- Ziel: weniger überladen. Flache Gruppen (`group`, Fläche `SURFACE`, ohne Rahmen/Trennlinien) statt Karten mit Rahmen + `ui.separator()`; Titel in Satzschreibung statt GROSSBUCHSTABEN; Hauptfarben `BG`, `SURFACE`, `SURFACE_HI`, `SURFACE_HOVER`, `STAGE`, `TEXT`, `TEXT_DIM`, `MUTED` (+ `ACCENT`, `MINT`, `DANGER`, `AMBER` wie vorher; ACCENT muss zu `RIPPLE_LEFT`/`GLOW_ACCENT` passen).
- Bausteine (alle mit `Painter` gezeichnet, nur bekannte egui-Aufrufe): `group`, `title`, `field_label`, `hint`, `badge`, `tile`, `paint_switch`/`switch_row`/`option_row` (Schiebeschalter mit `animate_bool`, ersetzt Kontrollkästchen), `chip` + `preset_chips` (ersetzt `selectable_label`/Modifikator-Checkboxen), `paint_button`/`action`/`small_button` (`Look::Primary|Success|Danger|Quiet`), `setting_label` + `slider_f32(ui, label, tip, value, range, step, suffix, decimals)` (**neue Signatur mit `tip`**; eine Zeile: Label links 168 px, Regler rechts), `sparkline`, `text_width`.
- Lange Erklärungen aus Slider-Beschriftungen sind jetzt **Tooltips** (Maus über die Beschriftung), z. B. Physik: „Totzone“, „Richtungsfolge“, „Klick-Geschwindigkeit“.
- Tab-Leiste: eine Zeile, Text mit Unterstreichung des aktiven Tabs (`tab_bar`, statt `selectable_value`-Reihe). 7 Tabs wie vorher.
- Layout: `CentralPanel` mit `Frame` (BG, Rand 20 px); Header = Logo + „MORPHR“ + Status-Badge; FPS/CPU als ein kleiner Text daneben (statt zwei Badges). Zwei Spalten ab ≥ 900 px wie vorher.
- Bühne: kleiner (Höhe 0,66 × Breite, 230–400 px), ohne Punktraster; VON/NACH-Beschriftung und dünner Fortschrittsbalken bleiben. **Entfallen sind nur reine Anzeigen:** die Textzeile „Größe · s · Tempo“ auf der Bühne und der Untertitel „Fließende Übergänge …“ im Header.
- Visuals: abgerundete Widgets (`corner_radius` 8), ohne Rand, `slider … trailing_fill(true)`.
- Effekte-Tab: vier Gruppen (Schatten, **Cursor-Glühen**, Bewegungsunschärfe, Klick-Wellen) mit Hauptschalter; Einstellungen klappen nur auf, wenn der Effekt an ist.

### Nicht verifiziert (wichtig)
Kein Rust-Toolchain in der Sitzung → **nicht kompiliert, nicht getestet**. Zuerst `cargo test` und `cargo build --release`. Falls der Compiler an `ui.rs` meckert, sind das die egui-0.36-Annahmen, die ich nicht prüfen konnte: `Painter::layout_no_wrap(..).size()` (in `text_width`), `egui::CornerRadius::from(8.0_f32)` und `WidgetVisuals::corner_radius` (im Visuals-Block in `ui()`), `Context::animate_bool`, `Slider::trailing_fill`, `Ui::color_edit_button_srgb`, `Response::on_hover_cursor`, `CentralPanel::frame`. Alles andere nutzt nur Aufrufe, die schon in v7 vorkamen.
Zahlen in den Glow-Tests (z. B. Alpha > 20 drei Pixel neben dem Test-Pfeil) sind von Hand überschlagen (erwartet ≈ 110), nicht gemessen.


---

## 17. Änderungen nach v8: Absturzschutz, V-Sync, Installer (v9)

### Absturzschutz (Maus bleibt sichtbar)
- **Wächter-Prozess:** `morphr.exe --watchdog <pid>` (frühe Verzweigung in `main()`, ohne Fenster/Single-Instance). `run_watchdog` wartet per `OpenProcess(SYNCHRONIZE)` + `WaitForSingleObject` auf den Hauptprozess, wartet 400 ms und ruft – falls Marker `blank-cursors-active` existiert – `recover_abandoned_cursor_override()` (Backup `previous-cursors.reg` importieren + SPI_SETCURSORS).
- `CursorApp::sync_watchdog()` startet/beendet das Kind (`watchdog: Option<Child>`): aktiv, wenn `watchdog_enabled && (live_enabled || Marker gesetzt)`. Aufruf direkt nach dem Anlegen des Markers in `start_live_handles`, danach 1×/s (neben `refresh_active_profile`) und beim Umschalten im UI. Der Wächter läuft nur während Live-Morph.
- **Hooks:** `install_crash_guard()` (nur Windows, in `main()`): Panic-Hook → `emergency_restore_cursors(true)` (voller Restore via Backup) und `SetUnhandledExceptionFilter` → `emergency_restore_cursors(false)` (nur SPI_SETCURSORS, kein neuer Prozess). Log-Zeilen „Absturz …“ in `morphr.log`.
- Dritte Stufe unverändert: Wiederherstellung beim nächsten Start. Grenze: „Prozessstruktur beenden“ im Task-Manager killt auch den Wächter.
- Einstellung: `watchdog` (Default true), Tab **System** → „Absturzschutz“. Gehört nicht zu Profilen (`is_profile_foreign_key`).

### V-Sync
- `Config.vsync` (Default **true**, Schlüssel `vsync`), auch in `Profile` (neben `fps`). `SharedState.vsync` (AtomicBool) und `SharedState.display_hz` (AtomicU32).
- Overlay-Thread liest 1×/s die Bildwiederholrate des Monitors unter dem Mauszeiger (`display_refresh_hz_at_cursor`: `MonitorFromPoint` → `GetMonitorInfoW` → `EnumDisplaySettingsW(ENUM_CURRENT_SETTINGS)`, DEVMODEW als `[u32;55]`, dmSize bei Byte 68, dmDisplayFrequency bei Byte 184). Bildrate = `vsync_fps(hz)` (unbekannt/<24 → 60, max 360); sonst der FPS-Regler (30–240).
- UI: Tab Cursor → „Bildrate des Overlays“ mit Schalter „V-Sync“; Regler nur bei V-Sync aus; Anzeige „Erkannt: N Hz“. Tab Leistung nutzt die effektive Rate fürs Frame-Budget. Takt weiterhin Waitable Timer (kein `DwmFlush`), also exakt Hz-Intervall, nicht phasengleich zum Vblank.

### Installer (`uiaccess/install-uiaccess.ps1`, Version „ein Befehl“)
- Fordert Admin selbst an (RunAs), baut bei Bedarf (`cargo build --release`), beendet laufende Instanzen (erst Hauptprozess, dann Wächter), erzeugt mehrgrößiges Icon (`morphr.exe --write-icon <pfad>` → `ico_file_bytes`), bettet Manifest ein (mt.exe), signiert selbst, installiert nach `C:\Program Files\MORPHR`, legt Startmenü-Verknüpfung (All Users) mit Icon an (→ Windows-Suche), trägt „Apps & Features“ ein (HKLM Uninstall, `-Uninstall` per Kopie des Skripts im Zielordner), stellt vorhandenen HKCU-Autostart auf den neuen Pfad um, startet MORPHR über den Explorer (nicht erhöht). Schalter `-Uninstall`, `-NoLaunch`.

### Prüfstand
- Windows-Target war in dieser Sitzung **nicht installierbar** (rustup-Download blockiert) → Windows-Code (`#[cfg(windows)]`: Wächter, Hooks, Hz-Abfrage, FFI) **nicht kompiliert**. Reines Logik-Testcrate (config/effects/tray + `vsync_fps`, `ico_file_is_well_formed`): 40 Tests grün. Zuerst `cargo build --release` und `cargo test` ausführen; mögliche Compilerfehler stecken in den neuen FFI-Deklarationen (`MonitorFromPoint`, `GetMonitorInfoW`, `EnumDisplaySettingsW`, `OpenProcess`, `SetUnhandledExceptionFilter`).
- Installer-Skript nicht auf Windows ausgeführt.
