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

## 20. v15 – Optimierungsrunde (Frame-Budget)

**Status: Windows-Teile (main.rs) wurden nicht kompiliert/getestet** – bitte `cargo build --release` und `cargo test` lokal ausführen.

- effects.rs: `compose_into_tinted` nutzt wiederverwendete Puffer (`thread_local! SCRATCH`), Sprite/Bewegungsunschärfe nur innerhalb der Bounding-Box, Glow/Schatten-Blur (`blur_alpha`) mit halber Auflösung bei großen Radien. Messung (µs): Glow 89→42, Schatten 80→43, Bewegungsunschärfe 731→53, alle Effekte 1660→498 (×3-Skalierung 8742→2897). Pixelabweichung gegenüber v14: Mittel ≤ 2,4/255.
- main.rs: `ShapeSnapshot` wird als `Arc` an den Overlay-Thread gereicht (keine 147-KB-Kopie pro Bild); ein Lock auf `fx` pro Bild.
- Overlay: `UpdateLayeredWindowIndirect` mit Änderungsbereich (Fallback auf klassischen Aufruf, `indirect_ok`), kein GetDC/ReleaseDC, `SetWindowPos` nur noch mit HWND_TOPMOST wenn `raise_ms` fällig, sonst `SWP_NOZORDER`.
- Fallback: versteckter Cursor oder unbekannter sichtbarer Cursor → `NATIVE_CURSOR` (normaler Windows-Cursor).

## 21. v16 – Ladebildschirm, Idle-Verhalten, Schütteln zum Wiederfinden

**Status:** `cargo check --target x86_64-pc-windows-msvc` (auch `--tests`) ohne Fehler. Logik-Tests (comfort, loading, config, effects: 53 Stück) laufen auf Linux grün. **Nicht auf echtem Windows gestartet** – bitte `cargo build --release` und `cargo test` lokal ausführen und die drei Funktionen von Hand ausprobieren.

### Neue Dateien
- `src/comfort.rs` (reine Logik, 9 Tests): `IdleMode` (Aus/Atmen/Wackeln), `Comfort` (Einstellungen, `clamped`), `ComfortState::step(c, pos, dt, pressed) -> ComfortOut {scale, rot, boost}`.
- `src/loading.rs` (reine Logik, 5 Tests): `Loading` (begin/end/view), `Progress` (fertig/gesamt als Atomics).

### Komfort (Tab „Komfort“, Teil von `Fx.comfort`, daher auch in Profilen)
| Schlüssel (`settings.ini`) | Default | Bereich |
|---|---|---|
| `idle_mode` | 1 (Atmen) | 0 Aus, 1 Atmen, 2 Wackeln |
| `idle_delay` | 4 s | 1–30 |
| `idle_strength` | 0,5 | 0,05–1 |
| `idle_speed` | 1,0 | 0,3–3 |
| `shake` | true | – |
| `shake_scale` | 3,0 | 1,5–6 |
| `shake_sensitivity` | 0,5 | 0,1–1 |
| `shake_hold_ms` | 900 | 200–3000 |
- Idle: „bewegt“ heisst ≥ 3 px Abstand vom Bezugspunkt (Sensorzittern zählt nicht, langsames Wandern schon) oder Mausklick. Einblenden 0,5 s, bei Bewegung Ausblenden 0,12 s. Atmen: Periode 3,4 s, bis ±9 % bei Stärke 1. Wackeln: alle 3,5 s ein 0,7-s-Ausschlag (3 Schwingungen, abklingend, bis ca. 23°). Berechnung höchstens 40×/s.
- Schütteln: Spitzenerkennung pro Achse mit Hysterese (40–160 px je nach Empfindlichkeit), 3–5 Richtungswechsel innerhalb 0,8 s bei ausreichender Geschwindigkeit. Wachsen in ca. 0,08 s, Rückweg ca. 0,18 s nach der Haltedauer.
- Einbau im Overlay-Thread (`main.rs`, direkt nach der Physik): Ergebnis wird mit der Physik-Verformung zusammengesetzt (`xf.scale *= …`, `xf.rot += …`, `xf.boost = …`). Neues Feld `Xf.boost`; `compose_impl` begrenzt die Vergrösserung so, dass der Cursor in die 384×384-Overlayfläche passt. Im Sparmodus entfällt nur das Idle-Verhalten, das Schütteln bleibt.
- Die Vorschau zeigt Idle/Schütteln nicht (wirkt nur live).
- Messung (µs/Bild, Release, einfacher Pfeil): normal 42, Atmen 66, Wackeln 71, Schütteln 3× 252, 5× 598, 3× mit Schatten+Glow 1313. `ComfortState::step` ≈ 47 ns.

### Ladebildschirm
- Einstellungen (System-Tab, nicht in Profilen): `loading_screen` (true), `loading_delay_ms` (150, 0–1000).
- Regeln: keine Mindestanzeigedauer, kein Ausblenden (verschwindet im selben Bild, in dem der Vorgang endet). Normale Hintergrundvorgänge erscheinen erst nach `loading_delay_ms`; blockierende Arbeit (`immediate`) sofort.
- Hintergrund-Laden statt Blockieren des Fenster-Threads: `start_zip_load`/`poll_zip_load` (ZIP lesen, Sicherungskopie `library.zip` erst nach dem Ergebnis), `ensure_pair_loaded`/`poll_pair_load` (zwei Vorschau-Cursor), `asset_loader` mit `Progress` (Balken mit Anteil beim Anwenden). Start mit Fenster: Pack wird im Hintergrund geladen, danach `restore_selection(startup_config)`. Autostart ohne Fenster bleibt synchron (`load_zip`).
- Blockierende Aktionen „Live-Morph starten“ und „Original-Cursor wiederherstellen“ laufen über `request_deferred`/`run_deferred`: Ladebildschirm wird im aktuellen Bild gezeichnet, die Arbeit startet im nächsten Bild (1 Bildzeit Verzögerung, dafür ist das Fenster nicht leer eingefroren).
- Schneller: `set_cursor_registry_values` startet alle 17 `reg.exe`-Aufrufe gleichzeitig statt nacheinander.
- Zeichnen: `draw_loading` in `ui.rs` (Spinner, Titel, Beschriftung, Balken, fängt Klicks ab). Neuzeichnen nur, solange `loading.is_busy()`.

### Offen / nicht verifiziert
- Alles auf echtem Windows ausprobieren (Spinner, Aufschub um ein Bild, parallele `reg.exe`, Schüttel-Empfindlichkeit mit der eigenen Maus). Schwellen (`MIN_SPEED`, Hysterese, 3 px) sind aus Rechnung/Tests gewählt, nicht an realer Hardware.
- Kein Tray-Eintrag und kein Hotkey für Komfort (würde `HOTKEY_COUNT` ändern).

## 22. v17 – Installer mit Update-Erkennung (ÜBERHOLT durch Abschnitt 23, `helper.ps1`/UIAccess gibt es nicht mehr)

**Status:** `installer/morphr.nsi` kompiliert mit NSIS 3.09 (mit/ohne Icon, keine Warnungen), `helper.ps1` und `build-installer.ps1` bestehen den PowerShell-Parser, der Ablauf von `helper.ps1` wurde mit nachgebauten Windows-Funktionen in 6 Szenarien geprüft (Erfolg, Update, Fallback ohne UIAccess ×2, Rollback, Fehler). `cargo check` (Windows-Target) ohne Fehler. **Nicht auf echtem Windows ausgeführt:** Installer selbst, Zertifikat/Signatur, UIAccess-Start, Wine lief in der Sitzung nicht.

### Dateien (`installer/`)
- `Build-Installer.bat` → `build-installer.ps1`: Version aus `Cargo.toml`, `cargo build --release`, Build-ID = SHA256-Anfang der EXE, Icon per `--write-icon`, NSIS suchen oder per `winget install NSIS.NSIS`, `makensis` → `dist\MORPHR-Setup-<Version>.exe`. Schalter `-SkipBuild`.
- `morphr.nsi`: Oberfläche (Willkommen → Installation → Fertig, Deutsch), Update-Erkennung, Verknüpfung, Uninstaller, Registry. Defines: `VERSION`, `VERSION4`, `BUILDID`, `PAYLOAD`, `OUTFILE`, `ICON`.
- `helper.ps1` (nur ASCII!, Windows PowerShell 5.1): Aktionen `Install` / `Uninstall`. Rückgabe 0 = UIAccess, 10 = ohne UIAccess, 20 = fehlgeschlagen + Rollback, 30 = unerwartet (NSIS fällt dann auf einfache Kopie zurück).
- `morphr-uiaccess.manifest` (`asInvoker`, `uiAccess="true"`).

### Ablauf Update-Erkennung
Registry `HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\MORPHR`: `DisplayVersion`, `BuildId`, `InstallLocation`, `UIAccess`. `${VersionCompare}`: älter → Update; gleich + anderer Build → Update; gleich + gleicher Build → Reparatur (Rückfrage); neuer installiert → Downgrade-Rückfrage (still: Abbruch mit Code 3). Einstellungen unter `%LOCALAPPDATA%\MORPHR` werden nie angefasst. Altinstallationen des früheren Skripts (Version 0.1.0) werden als Update erkannt, Zertifikat-Subject unverändert `CN=MORPHR Local UIAccess`.

### `helper.ps1 -Action Install` im Detail
1. MORPHR beenden (erst Hauptprozess, 1,8 s warten, damit der Wächter die Cursor zurückgibt, dann Rest), Cursor-Marker prüfen.
2. Arbeitskopien (plain/signed) in `%TEMP%`; Manifest per `BeginUpdateResource/UpdateResource` (RT_MANIFEST 24, ID 1) einbetten (kein SDK/mt.exe nötig), Gegenprobe auf `uiAccess="true"` im Binärtext.
3. `New-SelfSignedCertificate` (CodeSigning, RSA 2048, SHA256, 10 Jahre, nicht exportierbar) in `LocalMachine\My`; öffentlicher Teil in `Root` + `TrustedPublisher`; `Set-AuthenticodeSignature`, Status muss `Valid` sein; privater Schlüssel danach sofort gelöscht (`Remove-Item -DeleteKey`).
4. Alte EXE → `morphr.exe.bak`; signierte EXE nach `C:\Program Files\MORPHR\morphr.exe`; **Startprobe** `morphr.exe --write-icon <ico>` (Datei > 1000 Byte, Beenden < 20 s); das erzeugt zugleich `morphr.ico` für die Verknüpfung. Scheitert sie → normale EXE; scheitert auch das → Rollback auf `.bak` (nur das neue Zertifikat wird entfernt, alte bleiben).
5. Erfolg: `.bak` weg, alte Zertifikate weg (`Remove-Certs <neuer Fingerabdruck>`), bei Fallback ohne UIAccess alle Zertifikate weg. Ergebnisdatei `result.ini` (`wasrunning`, `uiaccess`) für NSIS.

### NSIS-Details
- 32-Bit-Installer: `SetRegView 64`, `$PROGRAMFILES64`, `${DisableX64FSRedirection}` nur um den PowerShell-Aufruf (sonst würde 32-Bit-PowerShell mit eigener Umgebung laufen).
- Start nach dem Setup über `explorer.exe "<exe>"` (normale Rechte, nicht die erhöhten des Installers). Bei `/S` wird nur neu gestartet, wenn MORPHR vorher lief.
- Autostart-Wert `HKCU\...\Run\MORPHR` wird auf `"<exe>" --autostart` im Installationspfad gesetzt, falls vorhanden.
- Uninstaller (`Uninstall.exe`, `/S` möglich) nutzt `helper.ps1` aus dem Installationsordner (`-Action Uninstall [-Purge]`), fragt, ob `%LOCALAPPDATA%\MORPHR` gelöscht werden soll; Notlösung ohne PowerShell: `taskkill`, `reg import previous-cursors.reg`, SPI_SETCURSORS.
- Log: `%TEMP%\MORPHR-Setup.log`.

### Sonstige Änderungen
`Cargo.toml` Version `0.16.0` (vorher 0.1.0); Tab System zeigt `MORPHR <CARGO_PKG_VERSION>` statt festem „0.2“. Ordner `uiaccess/` und `install-uiaccess.ps1` entfernt. README und `UIACCESS.md` neu geschrieben.

### Offen / zuerst prüfen
Erster Lauf auf echtem Windows: Installer starten, `%TEMP%\MORPHR-Setup.log` lesen, im Tab System „UIAccess aktiv“ prüfen, dann denselben Installer erneut laufen lassen (Reparatur-Rückfrage) und eine zweite Version testen (Update). Annahmen, die nur Windows bestätigen kann: `Remove-Item -DeleteKey` löscht den Schlüssel wirklich; `explorer.exe <exe>` startet die EXE; Startprobe einer UIAccess-EXE aus einem erhöhten Prozess.


---

## 17. Änderungen nach v16: neue Morph-Kurven und Versionsanzeige (v0.17.0)

### Morph-Kurven (`effects.rs` `Ease`, `main.rs` `blend_morph`)
- v16 hatte schon `Ease` mit 4 Kurven (Index 0 Sanft, 1 Flott = Standard, 2 Linear, 3 Sehr sanft). **Neu:** 4 `Overshoot` („Überschwingen“, easeOutBack mit c1 = 1,4, Spitze ≈ 1,07), 5 `Snap` („Schnappen“: erste 30 % unverändert, dann in 50 % der Zeit steile smootherstep-Flanke, letzte 20 % fertig), 6 `Spring` („Federn“: `1 − e^(−5p)·cos(2π·1,25·p)`, Spitze ≈ 1,13, danach kleine Delle). Indizes in `settings.ini` (`ease=`) stabil; unbekannt → Flott. `Ease::ALL` hat 7 Einträge, `overshoots()`, Konstante `MAX_EASE = 1.2`.
- `blend_morph` bekommt jetzt `t` bis `MAX_EASE`: `te = t.clamp(0, 1.2)`, `over = te − 1`. Die SDF-Mischung und die Flächenerhaltung **extrapolieren** über das Ziel hinaus (`a·(1−te)+b·te`), Farben nutzen `tc = min(te,1)`. Die Überblendung zu den echten Zielpixeln (`real_b`) wird bei `over` bis 0,05 auf 0 gezogen, sonst würde das Originalbild das Überschwingen verdecken. Bei genau `t = 1` weiterhin `settle(B)` (exaktes Originalbild), `progress ≥ 1` setzt `t = 1`. Alle bisherigen Kurven verhalten sich unverändert.
- UI: Tab Cursor → Morph-Zeit → „Verlauf“ zeigt jetzt 7 Chips samt erweitertem Hinweistext; die Vorschau nutzt dieselbe Kurve. Profile enthalten die Kurve automatisch (liegt in `Fx`).
- Tests: `ease_curves_are_monotonic_and_hit_endpoints` (Monotonie nur für nicht überschwingende Kurven, Wertebereich für alle), neu `overshoot_curves_pass_the_target_and_snap_holds_then_jumps`, `config.rs` `ease_and_glow_follow_roundtrip_and_clamp` prüft alle 7 Kurven im Roundtrip.
- Bekannte Grenze: Überschwingen extrapoliert nur die Form (Silhouette), nicht die Farben; bei sehr unterschiedlichen Formen kann sie kurz ungewohnt aussehen. Nur per Augenschein beurteilbar, nicht getestet.

### Version
- `Cargo.toml` und `Cargo.lock`: **0.17.0**. `pub const APP_VERSION` in `main.rs` (`env!("CARGO_PKG_VERSION")`). Sichtbar: Kopfzeile neben „MORPHR“ (`v0.17.0`), Tab System → Gruppe „Über MORPHR“, Tray-Tooltip („MORPHR 0.17.0 – Cursor-Morph aktiv“).
- Installer (`installer/morphr.nsi`, `build-installer.ps1`) liest die Version selbst aus `Cargo.toml` → `MORPHR-Setup-0.17.0.exe`, **keine Änderung am Installer nötig**. Immer erst `Cargo.toml` erhöhen, dann `Build-Installer.bat`.

### Nicht verifiziert
Kein Rust-Toolchain in dieser Sitzung → nicht kompiliert und nicht getestet. Zuerst `cargo test` und `cargo build --release`.


---

## 18. Änderungen nach v0.17: Animationen (v0.18.0)

### Neue Hilfsfunktionen in `ui.rs`
`UI_ANIMATIONS` (static `AtomicBool`, jedes Bild aus `CursorApp::ui_animations` gesetzt), `animations_on()`, `dur(sek)` (liefert 0 bei ausgeschalteten Animationen, dadurch springen alle `animate_*_with_time` sofort), `ease_out_cubic`, `ease_out_back`. Alle Zeiten laufen über `dur()`.

### Überarbeitete Animationen
- **Schalter (`paint_switch`)**: Knopf federt über das Ende hinaus (beim Ausschalten über den linken Rand), streckt sich unterwegs, wird beim Drücken flacher, Hover-Schein.
- **Chips**: Hover, Auswahl und Drücken blenden weich über (statt zu springen).
- **Buttons**: Hover-Aufhellung und Drücken (leicht kleiner, dunkler) animiert.
- **Klick-Wellen am Cursor (`Ripples::draw_under`)**: zusätzlich ein weicher Schein knapp innerhalb des Rings (`halo`, ≤ 12 px breit, quadratischer Abfall, max. 32 % Stärke; Mitte bleibt frei; im Sparmodus `lite` aus).
- **Übergangs-Fortschritt auf der Bühne**: Farbe läuft von Akzent zu Mint, leuchtender Kopf an der Spitze.

### Neue Animationen
- **Tab-Unterstreichung** gleitet zum neuen Tab und dehnt sich dabei (vordere Kante 0,15 s, hintere 0,30 s; Richtung wird in `ctx.data` als `tab_moves_right` gemerkt). Tab-Beschriftungen blenden Hover/Aktiv weich über.
- **Tab-Inhalt** blendet beim Wechsel ein und gleitet 14 px nach oben (0,22 s, `ui.set_opacity`, Zeitpunkt in `ctx.data` als `tab_switch_at`).
- **Button-Klick**: kurzes Aufblitzen plus Ring von der Klickstelle (0,5 s).
- **Logo**: beim Start gleiten die zwei Kreise aus der Mitte auseinander (0,9 s, mit Federn); unter der Maus rücken sie zusammen und wachsen.
- **LIVE-Badge** mit pulsierendem Punkt und auslaufendem Ring (`badge_pulse`, ~30 Bilder/s, nur solange das Fenster sichtbar ist).
- **Start-Einblenden** der ganzen Oberfläche (0,4 s).
- **Einstellung „Animationen“** (System → Oberfläche, `settings.ini`-Schlüssel `ui_animations`, Standard an, nicht Teil von Profilen). Aus = alles springt sofort, keine Dauer-Neuzeichnung.

### Tests
`config.rs`: `ui_animations_default_on_roundtrip_and_stay_out_of_profiles`. `effects.rs`: `ripple_has_a_soft_inner_glow_weaker_than_the_ring` (die bestehenden Wellen-Tests prüfen weiterhin „Mitte frei“ und Position).

### Nicht verifiziert (wichtig)
Kein Rust-Toolchain → **nicht kompiliert, nicht getestet, nicht angesehen**. Zuerst `cargo test`, `cargo build --release`. Egui-0.36-Annahmen, falls der Compiler an `ui.rs` meckert: `Ui::set_opacity`, `Context::animate_bool_with_time` / `animate_value_with_time`, `Response::is_pointer_button_down_on` / `interact_pointer_pos`, `Context::data_mut(...).insert_temp` mit `(f32, f32, f64)`, `Color32::from_white_alpha`, `Painter::circle_stroke`. Die Werte (Dauern, Stärke, Federung) sind nach Gefühl gewählt und müssen auf dem Bildschirm beurteilt werden.

---

## 23. v19 (0.18.1) – Installer als normaler Setup-Assistent (ersetzt Abschnitt 22)

**Anlass:** Der v17/v18-Installer meldete Erfolg, am Ende war MORPHR aber nicht installiert und die alte Version nicht ersetzt. Ursache nicht eindeutig feststellbar (Windows-Verhalten von PowerShell/UIAccess-Signatur/Startprobe/Dateisystem-Umleitung war hier nicht prüfbar). Entscheidung: **kein PowerShell, kein Zertifikat, kein UIAccess, keine Startprobe mehr.** Der Installer kopiert die Dateien direkt mit NSIS.

### Dateien (`installer/`)
- `morphr.nsi` komplett neu (UTF-8 mit BOM, NSIS 3, Unicode). **Gelöscht:** `helper.ps1`, `morphr-uiaccess.manifest`. Unverändert: `Build-Installer.bat`, `build-installer.ps1` (nur Kommentare und eine Warnung, falls `dist\morphr.ico` fehlt).
- Seiten: Willkommen (Text je nach Modus install/update/repair/downgrade) → **Komponenten** → **Zielordner** → Installation → Fertig („MORPHR jetzt starten“). Komponenten: `MORPHR` (Pflicht), `Desktop-Verknüpfung`, `Mit Windows starten` (Autostart, `/o`, vorgewählt wenn `HKCU\...\Run\MORPHR` schon existiert), versteckt `-Neustart`.
- Zielordner: Standard `$PROGRAMFILES64\MORPHR`; bei vorhandener Installation `InstallLocation` aus `HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\MORPHR` (wird in `.onInit` gelesen, weil `InstallDirRegKey` die 32-Bit-Sicht nutzen würde). Bei Update keine neue Desktop-Verknüpfung, wenn bisher keine existierte.

### Ablauf der Hauptsektion
1. Protokoll `%TEMP%\MORPHR-Setup.log` (Makro `Log`: Modus, Zielordner, Schritte, **Dateigröße der installierten EXE**, Fehler).
2. Lief MORPHR? (`tasklist` + `${StrStr}`; für den Neustart nach `/S`).
3. Makro `StopMorphr`: `taskkill /F /IM morphr.exe` (Hauptprozess und Wächter), 1,5 s warten, dann falls Marker `blank-cursors-active` existiert: `reg import previous-cursors.reg`, Marker löschen, `SPI_SETCURSORS`.
4. Alte `morphr.exe` löschen; geht das nicht → in `morphr.exe.old` umbenennen und `Delete /REBOOTOK`.
5. `SetOverwrite try` + `File /oname=morphr.exe`; bei Fehler oder fehlender Datei **Meldung + `Abort` (Exit 21)** statt stillem Erfolg.
6. `morphr.ico` (aus `/DICON`) mitinstallieren, Startmenü-Verknüpfung (`$SMPROGRAMS`, All Users), `Uninstall.exe`, Uninstall-Registry (`DisplayName`, `DisplayVersion`, `BuildId`, `InstallLocation`, `DisplayIcon`, `UninstallString`, `QuietUninstallString`, `EstimatedSize`, NoModify/NoRepair).
7. Aufräumen früherer Installer: `helper.ps1`, `install-uiaccess.ps1`, `morphr.exe.bak`; Zertifikat `MORPHR Local UIAccess` per `certutil -delstore` aus Root/TrustedPublisher/My (3 Durchläufe, Fehler egal). Alter Autostart-Wert wird gelöscht; die Komponente „Mit Windows starten“ schreibt ihn bei Bedarf neu auf den Zielordner (`"<exe>" --autostart`).
- Update-Erkennung wie zuvor (`${VersionCompare}`: älter/gleich+anderer Build = Update, gleich+gleicher Build = Reparatur ohne Rückfrage, neuer installiert = Rückfrage, still: Exit 3).
- Deinstallation: fragt, ob `%LOCALAPPDATA%\MORPHR` gelöscht werden soll; `StopMorphr`, Dateien, Verknüpfungen, Autostart-Wert, Registry, Zertifikat.

### App-Änderungen
- `Cargo.toml`/`Cargo.lock`: **0.18.1** (Installer-Vergleich: größer als die installierte 0.18.0).
- `ui.rs` System-Tab: Hinweistext zu „UIAccess nicht aktiv“ neu (verweist nicht mehr auf `install-uiaccess.ps1`; erklärt die Windows-Ebene). Code für `process_has_uiaccess()`/`shared.uiaccess` bleibt (zeigt grün, falls jemand selbst ein UIAccess-Build einrichtet).
- Doku: `README.md` (Abschnitt Installer) und `UIACCESS.md` (jetzt „Installer und Anzeige über Systemfenstern“) neu.

### Prüfstand
- `makensis` 3.09 (Linux): kompiliert **ohne Warnungen**, mit und ohne `/DICON`. `cargo check --target x86_64-pc-windows-msvc`: ohne Fehler. `build-installer.ps1` besteht den PowerShell-Parser.
- **Nicht ausgeführt:** Der Installer selbst (Wine stürzt in der Sitzung schon bei `cmd /c echo` ab). Zuerst auf Windows prüfen: Neuinstallation, dann Update über eine laufende Version (Datei wird ersetzt? Log lesen), Deinstallation. Annahmen nur für Windows prüfbar: `explorer.exe "<exe>"` startet die EXE nicht erhöht; `certutil -delstore ... "MORPHR Local UIAccess"` entfernt das alte Zertifikat; `$LOCALAPPDATA` im erhöhten Installer ist der des angemeldeten Benutzers (bei Anmeldung über ein anderes Admin-Konto wäre es das des Admins).
- Bei erneutem Fehlverhalten zuerst `%TEMP%\MORPHR-Setup.log` lesen: Die Zeile „Installiert: … (N Bytes)“ zeigt, ob die Datei geschrieben wurde.


---

## 24. v20 (0.18.2) – Fix: Fenster friert beim Klick auf einen Tab ein

**Symptom:** App „stürzt ab“ (Fenster reagiert nicht mehr), sobald man etwas anklickt (Tab-Wechsel).
**Ursache (`ui.rs`, `tab_bar`):** Im Klick-Zweig wurde `ctx.input(|i| i.time)` **innerhalb** von `ctx.data_mut(|d| { … })` aufgerufen. `data_mut` hält die Sperre des egui-Kontexts, `input` will sie ebenfalls → **Deadlock** (Release: Hänger, Debug: Panic).
**Fix:** Zeit vorher lesen (`let switched_at = ctx.input(|i| i.time);`), dann `data_mut`. Regel für alle Zukunft: **innerhalb von `ctx.data_mut/data/input/memory(|…| …)` keine weiteren `ctx.*`- oder `ui.*`-Aufrufe.** Alle anderen Stellen in `ui.rs` geprüft (`paint_button`, `draw_right`, `draw_loading`, `badge_pulse`): sauber.
Version: `Cargo.toml`/`Cargo.lock` 0.18.2 (größer als 0.18.1, damit der Installer als Update erkennt).
**Nicht verifiziert:** kein Rust-Toolchain in der Sitzung → nicht kompiliert/gestartet. Der Installer (`morphr.nsi`, `build-installer.ps1`) wurde nur gelesen, nicht verändert und nicht ausgeführt; Fehlerursache dort ist offen (siehe `%TEMP%\MORPHR-Setup.log`).

## 25. v21 (0.18.3) – Installer räumt alte Installationen und Verknüpfungen auf

**Symptom:** Installer meldet keinen Fehler, aber die Windows-Suche startet weiter die alte MORPHR-Version.
**Wahrscheinliche Ursache (nicht bestätigt):** Alte Reste zeigen auf eine alte `morphr.exe`: Startmenü-Verknüpfung des Benutzers (`%APPDATA%\Microsoft\Windows\Start Menu\Programs`) oder eine Kopie in einem anderen Ordner (frühere Installer: `C:\Program Files\MORPHR`, `%LOCALAPPDATA%\Programs\MORPHR`, 32-Bit-Registry-Sicht). Die Suche nimmt dann diese.
**Änderungen in `installer/morphr.nsi`:**
- Makro `CleanOldDir`: entfernt `morphr.exe`, `.old`, `.bak`, `morphr.ico`, `helper.ps1`, `install-uiaccess.ps1`, `Uninstall.exe` und den leeren Ordner in: `InstallLocation` aus HKCU, HKLM (32-Bit-Sicht), `Program Files (x86)`, `Program Files`, `%LOCALAPPDATA%\Programs\MORPHR` – außer im Zielordner. Jeder Fund steht im Protokoll („Alte Installation gefunden und entfernt: …“).
- Makro `CleanOldShortcuts`: löscht Startmenü-Verknüpfungen (Benutzer und alle Benutzer, auch im Unterordner `MORPHR`), danach wird die neue angelegt; Protokollzeile mit Ziel. Eine vorhandene Desktop-Verknüpfung des Benutzers wird auf die neue EXE umgestellt.
- Uninstall-Einträge in HKCU und HKLM-32-Bit werden gelöscht; `.onInit` liest Version/Ort auch aus der 32-Bit-Sicht. Protokoll enthält den alten Autostart-Eintrag. Danach `SHChangeNotify(SHCNE_ASSOCCHANGED)`, damit Explorer/Suche die Verknüpfungen neu lesen.
- Version 0.18.3 (neuer Dateiname `MORPHR-Setup-0.18.3.exe`, damit kein alter Installer verwechselt wird). App-Code unverändert gegenüber 0.18.2 (Tab-Deadlock-Fix aus Abschnitt 24).
**Nicht verifiziert:** `makensis` war nicht verfügbar → NSIS-Code nicht kompiliert, Installer nicht ausgeführt. Prüfen: `%TEMP%\MORPHR-Setup.log`.

## 26. v22 (0.19.0) – Funken-Schweif (Partikel bei schneller Bewegung)

**Status:** Nicht kompiliert und nicht gestartet (kein Rust-Toolchain in der Sitzung). Bitte `cargo build --release` und `cargo test` lokal ausführen. Spawn-Logik vorab in Python simuliert (Raten, Limit); Rust-Tests bewusst mit großzügigen Grenzen.

### Verhalten
- Neue Fx-Felder (alle in Profilen, `settings.ini`-Schlüssel in Klammern): `sparks` (`sparks`, **Default false**), `spark_style` (`spark_style`: 0 Funken, 1 Sterne, 2 Gemischt = Default), `spark_color` (`spark_color`: 0 Akzent = Default, 1 Cursorfarbe, 2 Eigene, 3 Regenbogen), `spark_custom` (`spark_custom`, `r,g,b`, Default Akzent), `spark_amount` 0,6 (0,1–1), `spark_ms` 650 (200–1500), `spark_size` 1,0 (0,5–2,0).
- `effects::Sparks` (`step`, `draw_under`, `active`, `clear`, `would_spawn`) – gleiches Muster wie `Ripples`. Entstehen: ab `SPARK_MIN_SPEED` = 350 px/s, Dichte wächst bis 1800 px/s; Funken liegen zufällig entlang des Weges seit dem letzten Bild; Sprünge > 600 px pro Bild und Stillstand erzeugen nichts. Limits: 160 gleichzeitig (Sparmodus 70), höchstens 8 neue pro Bild. Bewegung: Abbremsen (e^-2,2t), leichtes Sinken (90 px/s²), Drehen. Zeichnen **unter** dem Cursor (dst over src), Einblenden 8 %, Ausklingen (1-p)^1,3, Funkeln, Schrumpfen; **Ausblenden zum Rand der 384×384-Fläche** (`SPARK_EDGE_FADE` 40 px) – deshalb ist der Schweif ca. 190 px lang. Das ist eine bewusste Grenze (kein zweites Fenster, wie bei den Klick-Wellen).
- Formen: Funke = weicher Punkt mit Halo und aufgehelltem Kern; Stern = vierzackige Astroide (u^0,5 + v^0,5), gedreht. Sparmodus (`lite`): ohne Halo/Glow.
- Farbe „Cursorfarbe“: `effects::cursor_color(base)` (Hauptfarbe wie beim Glühen), wird nur berechnet, solange Funken wirklich entstehen würden. Regenbogen: Farbton wandert mit der Laufzeit (0,4/s) + kleiner Zufall.
- `eco_fx`: Dichte ×0,6, Lebensdauer ×0,7.

### Einbau
- `main.rs` Overlay-Thread: Zustand `sparks`, `last_spark_tick`, `sparks_were_active`; Zurücksetzen an denselben drei Stellen wie die Klick-Wellen; `step` direkt nach dem Klick-Wellen-Block; `need` berücksichtigt aktive Funken; `draw_under` nach `ripples.draw_under`, Bereiche per `region_union`.
- `tray.rs`: `TrayCommand::ToggleSparks`, Menüpunkt „Funken-Schweif“ unter „Effekte“ (Test ergänzt); Handler in `handle_tray_commands`.
- `ui.rs` Effekte-Tab: neue Gruppe zwischen Bewegungsunschärfe und Klick-Wellen (Form-/Farb-Chips, Farbwähler bei „Eigene“, drei Slider, Hinweis). Nicht in der Vorschau.
- `config.rs`: Schlüssel, Parsing, Profil „Verspielt“ mit `sparks: true`. Alte `settings.ini` laden unverändert.
- **Falle:** `all_effects_at_max_do_not_panic` (effects.rs) baut `Fx` ohne `..`; neue Fx-Felder müssen dort ergänzt werden (ist geschehen).
- Tests neu (effects.rs, 11): Geschwindigkeitsschwelle, Ausklingen, kein Start nach Sprung, Limits, Zeichnen unter vorhandenen Pixeln und innerhalb der Fläche, ferne Funken, Form-/Farbeinstellungen, alle Kombinationen ohne Panik, `clear`, Clamping/Eco/Indizes, HSV und Cursorfarbe; config.rs (2), tray.rs (Zusatzprüfung). Version 0.19.0.

### Offen / nur auf Windows prüfbar
- Optik und Dichte mit der eigenen Maus (Schwellen 350/1800 px/s, Größen, Sinken) – reine Rechnung, nicht an Hardware abgestimmt.
- Kosten bei maximaler Größe/Dichte (bis ca. 160 Funken × ~50×50 px): geschätzt wenige ms/Bild; Messung in der Leistungs-Tab-Anzeige.
- Falls der Schweif länger sein soll: eigenes durchsichtiges Fenster (wie ein Vollbild-Overlay) – nicht umgesetzt.


## 27. Go-Installer auf MORPHR v22 (0.19.0) aktualisiert

**Hinweis:** Der aktuell verwendete Installer ist ein **Go-Programm** (`MORPHR_Installer_Quelle.zip`: `main.go`, `peman.go`, `build.bat`, `installer.syso`, `installer.manifest`, `morphr.exe.manifest`, `morphr.ico`, `morphr.exe.gz`). Die NSIS-Installer aus den Abschnitten 22–25 (`installer/morphr.nsi` im Projekt) sind Vorgänger und werden dafür nicht gebraucht.

### Wie der Go-Installer aufgebaut ist (aus Kopfkommentar und Funktionsliste gelesen, nicht ausgeführt)
- Die App steckt als `morphr.exe.gz` per `//go:embed` im Installer, ebenso `morphr.exe.manifest` und `morphr.ico`. **Der Installer hat keine eigene Versionslogik**: Er installiert genau die eingebettete EXE. „Auf eine neue App-Version aktualisieren“ heißt also nur: `morphr.exe.gz` austauschen und neu bauen.
- Ablauf laut Kommentar: Fenster mit Optionen (Autostart, „Danach starten“, UIAccess), erst in eine Temp-Datei entpacken und prüfen, dann ersetzen (laufende EXE wird nach `.old` umbenannt), Verknüpfungen mit Symbol (Startmenü/Desktop über `SHGetKnownFolderPath`), Autostart `"pfad\morphr.exe" --autostart`, Start nach der Installation über `explorer.exe` (nicht erhöht). Wird die Administrator-Abfrage abgelehnt: Installation nach `%LOCALAPPDATA%\Programs\MORPHR`. Optional UIAccess: `peman.go` bettet das Manifest ein (`embedManifest`, `manifestWithUIAccess`), dazu lokales Zertifikat und Signatur über PowerShell (`setupUIAccess`).

### Was in dieser Sitzung gemacht wurde
- Die bisherige Nutzlast (v21) war ein MSVC-Build vom PC des Entwicklers (7,2 MB, Pfade `C:\Users\eliaa`). Für v22 lag nur der Quellcode vor, also wurde die EXE hier gebaut.
- `cargo check --target x86_64-pc-windows-gnu`: ohne Fehler (nur die zwei bekannten Warnungen). Logik-Tests (`effects`, `comfort`, `config`, `tray`, `loading`, als Lib unter Linux): **75 bestanden**, darunter die neuen Funken-Tests.
- Release-Build (Rust 1.100.1, Ziel `x86_64-pc-windows-gnu`, mingw) mit `CARGO_PROFILE_RELEASE_LTO=false` und `CODEGEN_UNITS=16`, weil die Sitzungs-Maschine nur 1 Kern und 3 GB RAM hat. **Unterschied zum üblichen Build:** kein Fat-LTO, GNU- statt MSVC-ABI → die EXE ist größer (14,2 MB statt ca. 7 MB) und etwas weniger optimiert; sie hängt nur an Windows-System-DLLs (kein MinGW-Laufzeit-DLL nötig). Enthält die Versionszeichenfolge `0.19.0`.
- `morphr.exe.gz` ersetzt (gzip -9, 6,2 MB), Installer mit Go 1.23.1 neu gebaut (`GOOS=windows GOARCH=amd64 CGO_ENABLED=0`, `-trimpath -ldflags="-H=windowsgui -s -w"`), Ergebnis `MORPHR_Setup_v22.exe` (8,2 MB). Gegenprobe: Die EXE im Installer ist bitgenau die v22-EXE (SHA-256 verglichen); der alte Installer enthielt die v21-Nutzlast; Abschnitte (`.text … .rsrc`) entsprechen dem alten Installer.
- `build.bat` verbessert: nimmt die frische `morphr.exe` selbst (Argument, sonst `.\morphr.exe`, `..\cursor-morph-rust\target\release\morphr.exe`, `..\target\release\morphr.exe`), packt sie per PowerShell/GZipStream zu `morphr.exe.gz` und baut `MORPHR_Setup.exe`. Ohne gefundene EXE bleibt die vorhandene `.gz` unverändert.

### So aktualisiert man künftig (mit dem eigenen MSVC-Build)
1. `cargo build --release` im Projekt, 2. im Installer-Ordner `build.bat` (Go nötig) → `MORPHR_Setup.exe`.

### Nicht verifiziert
Weder der Installer noch die v22-App wurden hier gestartet (Wine läuft in der Sitzung nicht). Auf Windows prüfen: Setup starten, Version im Tab System („MORPHR 0.19.0“), Funken-Schweif im Effekte-Tab, ggf. SmartScreen-Hinweis bei der unsignierten EXE.

## 28. v23 (0.20.0) – Neueste Version von GitHub erkennen und anzeigen (App + Go-Installer)

**Quelle:** `https://github.com/EliaDonati/MORPHR` (Repo des Nutzers). Beide Programme fragen die öffentliche GitHub-API ab: zuerst `GET /repos/EliaDonati/MORPHR/releases/latest` (`tag_name`), wenn es kein Release gibt `GET /tags?per_page=100` (höchste Versionsnummer). `v0.20.1` und `0.20.1` sind gleichwertig; Tags ohne Versionsnummer (z. B. `nightly`) werden ignoriert, Vorabversionen (`-rc1`) verlieren gegen die fertige Version. Nur Lesen, keine Daten werden gesendet. Ohne Anmeldung gilt das GitHub-Limit von 60 Anfragen/Stunde je IP (reicht: 1 Anfrage pro App-Start/Installer-Start, max. 2).
**Status:** Weder Rust noch Go waren in der Sitzung verfügbar → **nichts kompiliert, nichts ausgeführt**. Das Repo selbst konnte nicht eingesehen werden (Abruf blockiert); ob es öffentlich ist und Releases/Tags hat, ist **ungeprüft**.

### App (`src/update.rs` neu, Rest: `main.rs`, `config.rs`, `ui.rs`)
- `update.rs` ist reines `std` (kein egui, keine neue Abhängigkeit): `parse_version`, `is_newer`, JSON-Suche (`string_values`), `parse_latest_release`, `pick_newest_tag`, `classify`, `check`, `start_check`, `open_url`. HTTP über das in Windows 10/11 mitgelieferte **`%SystemRoot%\System32\curl.exe`** (`--silent --show-error --location --max-time 10`, `CREATE_NO_WINDOW`), weil die App keine HTTP-Bibliothek hat (alle Win32-Aufrufe handgeschrieben) und `Cargo.lock` nicht neu aufgelöst werden musste. Fehlt curl.exe → Meldung „Update-Prüfung nicht möglich“.
- Zustand `UpdateState` (`Idle`/`Checking`/`UpToDate`/`Available`/`Failed`) in `Arc<Mutex<…>>` (`CursorApp.update`); Hintergrund-Thread `morphr-update-check`, danach `request_repaint`. `start_check` ist nicht wiedereintretend (läuft schon eine Prüfung, passiert nichts).
- **Einstellung `update_check`** (Config, Default **an**, Schlüssel `update_check`, bewusst **nicht** in Profilen → `is_profile_foreign_key`). Start: 4 s nach App-Start (`main()`, nach `apply_config`), auch im Autostart. Manuell: Tab System → „Jetzt prüfen“.
- Anzeige: Kopfzeile: Chip „Neu: v…“ neben `v0.20.0` (Klick → Tab System); Tab System → Gruppe „Über MORPHR“: Status (grün aktuell / gelb neu verfügbar / rot Fehler), Buttons „Jetzt prüfen“ und „Neue Version ansehen“ / „Auf GitHub ansehen“, Schalter „Beim Start nach Updates suchen“.
- Sicherheit: `open_url` öffnet nur Adressen, die mit `https://github.com/EliaDonati/MORPHR` beginnen (über `explorer.exe`); die Adresse wird aus dem Tag-Namen selbst gebaut (`…/releases/tag/<tag>`, nur Zeichen `A-Za-z0-9._+-`), nicht aus der JSON-Antwort übernommen.
- Tests: `update.rs` (6), `config.rs` `update_check_default_on_roundtrip_and_stays_out_of_profiles`.

### Go-Installer (`update.go`, `update_test.go` neu; `main.go`, `build.bat`)
- Der Installer kennt jetzt die Version seiner eingebetteten EXE: `var appVersion` (Standard `0.19.0` = Version der **mitgelieferten, noch alten** `morphr.exe.gz`; **`build.bat` setzt sie aus `Cargo.toml`** per `-ldflags "-X main.appVersion=…"`, aber nur wenn es gerade eine frische `morphr.exe` gepackt hat; sucht `..\cursor-morph-rust\Cargo.toml`, `..\Cargo.toml`, `Cargo.toml`). **Wichtig:** Die `morphr.exe.gz` im Installer-ZIP ist weiterhin v22 (0.19.0) – für 0.20.0 zuerst `cargo build --release`, dann `build.bat`.
- Beim Start läuft `fetchLatest()` in einem Goroutine (`net/http`, 8 s Timeout, Systemzertifikate); Ergebnis per `PostMessageW(WM_APP+1)` an das Fenster. Die Zeile unter „MORPHR“ zeigt: „Version X · prüfe auf neuere Version …“ → „Version X · aktuell (neueste auf GitHub: vY)“ oder „Dieser Installer enthält vX – auf GitHub ist vY verfügbar.“ (dann erscheint der Knopf „Neue Version ansehen“ → öffnet die GitHub-Seite) oder „… Update-Prüfung nicht möglich (Grund)“. Der Installer lädt **nichts** nach und installiert weiterhin genau die eingebettete EXE; die Prüfung blockiert die Installation nie.
- Der alte Untertitel „Eigenständiger Windows-Installer“ ist dafür entfallen.

### Was auf GitHub nötig ist (dem Nutzer mitgeteilt)
1. Repository **öffentlich** (sonst 404 ohne Anmeldung). 2. Pro Version ein **Release** mit Tag `vX.Y.Z`, **gleich der Version in `Cargo.toml`** (z. B. `v0.20.0`); Tag allein genügt als Notlösung. 3. Setup als Datei (`MORPHR_Setup.exe`) ans Release hängen. 4. Beim Veröffentlichen immer erst `Cargo.toml`/`Cargo.lock` erhöhen, dann App und Installer bauen.

### Zuerst prüfen
`cargo test`, `cargo build --release`; im Installer-Ordner `go vet`/`go test` und `build.bat`. Annahmen, die nur der Compiler/Windows bestätigt: Typen in `update.rs` (z. B. `max_by_key` mit `(&[u64;3], bool)`), curl.exe vorhanden, `explorer.exe <https-Adresse>` öffnet den Browser, Go-`net/http` ohne CGO erreicht GitHub (Proxy: nur Umgebungsvariablen, nicht die Windows-Proxy-Einstellung).

---

## 29. v25 (0.24.4) – Vollbild: echter Cursor statt unsichtbarem Zeiger

**Problem:** In Vollbild-Programmen (v. a. exklusives Direct3D-Vollbild, teils auch Videos mit Hardware-Overlay) wurde der Zeiger unsichtbar. **Ursache:** MORPHR ersetzt die echten Systemcursor per `SetSystemCursor` durch transparente und zeichnet den Zeiger in einem topmost Layered-Fenster. Über einem exklusiven Vollbild zeigt Windows keine anderen Fenster; die echten Cursor sind aber schon transparent, also sieht man gar nichts.

**Lösung (wie beim sicheren Desktop):** Im Overlay-Thread wird alle 250 ms geprüft, ob ein Vollbild aktiv ist. Dann gilt `paused` (Overlay verstecken + `SPI_SETCURSORS` = echter Windows-Cursor); nach dem Vollbild wird der Blank-Cursor automatisch wieder angewendet (bestehender Pfad über `blank_path`/`pending`).

- Neues Modul `src/fullscreen.rs` (reine Logik, 4 Tests): `FullscreenMode` (Off, Exclusive, **Any = Standard**; `index` 0/1/2, unbekannt → Any), `Probe` (`notification_state`, `foreground_fullscreen`), `wants_real_cursor(mode, &probe)`, `Gate` (Vollbild wirkt sofort, wird erst nach **600 ms** Ruhe verlassen – kein Flackern bei Alt+Tab).
  - Exclusive: nur `SHQueryUserNotificationState == QUNS_RUNNING_D3D_FULL_SCREEN (3)`.
  - Any: zusätzlich Status `QUNS_BUSY (2)` **oder** `foreground_is_fullscreen()`.
- `main.rs` (nur Windows): `fullscreen_probe()`, `foreground_is_fullscreen()` (Vordergrundfenster sichtbar, nicht minimiert, nicht MORPHR selbst, nicht Desktop/Taskleiste [`Progman`, `WorkerW`, `Shell_TrayWnd`, `Shell_SecondaryTrayWnd`], **ohne `WS_CAPTION`**, Fensterrechteck deckt `rcMonitor` ganz ab). Neue FFI: `MonitorFromWindow`, `GetForegroundWindow`, `GetShellWindow`, `GetDesktopWindow`, `GetWindowRect`, `GetWindowLongW`, `GetClassNameW`, `IsWindowVisible`, `IsIconic` (user32), `SHQueryUserNotificationState` (shell32).
- `SharedState`: `fullscreen_mode: AtomicU8`, `fullscreen_hold: AtomicBool`. `paused = is_live && (paused || secure_desktop || fullscreen_hold)`. Beim Ende von Live-Morph werden Gate und Flag zurückgesetzt. Log-Zeilen: „Vollbild erkannt …“ / „Vollbild beendet …“.
- Einstellung `fullscreen_mode` (`config.rs`, `Config.fullscreen`, Standard Any), **nicht Teil von Profilen** (`is_profile_foreign_key`). UI: Tab **System** → „Vollbild-Programme“ (3 Chips, Erklärtext, Statuszeile „Vollbild erkannt …“ in Amber).

**Prüfstand:** Scratch-Crate (`effects`, `comfort`, `config`, `fullscreen`, `tray`): 77 Tests grün. `cargo check` und `cargo check --tests` für `x86_64-pc-windows-msvc`: ohne Fehler, nur die 2 alten Warnungen (`unused unsafe` bei `input_desktop_blocked`, `compose` ungenutzt). **Nicht auf echtem Windows ausgeführt.**

**Zuerst auf Windows prüfen:** (1) Exklusives Vollbild-Spiel starten → Zeiger sichtbar? Das Log `%LOCALAPPDATA%\MORPHR\morphr.log` enthält „Vollbild erkannt“. (2) Alt+Tab raus → Morph-Cursor kommt nach ~0,6 s zurück. (3) Randlos-Vollbild und Browser-F11 mit „Nur exklusives Vollbild“ vs. „Bei jedem Vollbild“. **Bekannte Grenzen:** Hat ein Spiel den Standard-Cursorhandle schon vor der Erkennung zwischengespeichert, kann der Zeiger erst nach dem nächsten `SetCursor` des Spiels erscheinen (Erkennung greift nach höchstens 250 ms). Bei mehreren Monitoren zählt das Vollbild auf dem Monitor des aktiven Fensters; `QUNS_BUSY` bezieht sich auf den Hauptmonitor. Ein Vollbild-Spiel, das den Titelbalken-Stil (`WS_CAPTION`) behält, wird nur über den Windows-Status erkannt.

---

## 30. v25 (0.24.4) – Zeiger flackert beim Tippen

**Problem:** Bei jedem Tastendruck flackerte der Zeiger. **Ursache:** Windows blendet den Zeiger beim Tippen aus („Zeiger beim Eingeben ausblenden“; auch Spiele/Videos tun das). `LiveEngine::tick` behandelte „ausgeblendet“ wie `NATIVE_CURSOR`, und der Overlay-Thread rief dann `overlay.hide()` (`ShowWindow(SW_HIDE)`) auf, danach beim Wiedereinblenden `ShowWindow(SW_SHOWNOACTIVATE)` + `raise_topmost`. Jede Änderung eines Fensters direkt unter dem Zeiger lässt Windows den ausgeblendeten Zeiger wieder einblenden (neue Hit-Test-/`WM_SETCURSOR`-Runde) – der nächste Tastendruck blendet ihn wieder aus: Flackern bei jeder Taste. (Ursache aus dem Code geschlossen, nicht auf Windows gemessen.)

**Fix:**
- `LiveEngine.pointer_hidden: bool` (neu). Ist der Zeiger ausgeblendet (`flags & CURSOR_SHOWING == 0` oder `cursor == NULL`), setzt `tick` nur dieses Flag und gibt `Some((None, position))` zurück. Cursorform, Übergang, `native` bleiben unverändert. Beim Wiedereinblenden wird `static_drawn = None` gesetzt (geleertes Overlay wird neu gezeichnet).
- Overlay-Thread: neuer erster Match-Zweig `if engine.pointer_hidden`: einmal (`pointer_blanked`) Wellen/Funken/Glow/Komfort zurücksetzen und **das Bild leeren** (`clear_region` + `present`), das Fenster bleibt **sichtbar und unverändert** (kein `ShowWindow`, kein `SetWindowPos`, kein `raise_topmost`); danach pro Bild nichts mehr anfassen. Beim nächsten sichtbaren Zeiger zeichnet der normale Zweig sofort (Fenster war nie weg). `pointer_blanked` wird beim normalen Zweig, beim Ende von Live-Morph und beim Pausieren/Fortsetzen zurückgesetzt.
- `native` (Rolle fehlt im Pack: echter Windows-Cursor sichtbar) verhält sich wie vorher, das Overlay wird dort weiter versteckt (der Zeiger ist dann sichtbar, kein Problem).

**Version:** `Cargo.toml` und `Cargo.lock` stehen auf **0.24.4** (`cargo check --locked` ok; die `0.24.1` in der Lock-Datei gehört zu `accesskit`). Der Release-Workflow (`.github/workflows/release.yml`) verlangt den Tag `v0.24.4`. Die Vollbild-Änderung (Abschnitt davor) ist in 0.24.4 enthalten.

**Prüfstand:** `cargo check`, `cargo check --tests` (Windows-Target) ohne Fehler, nur die 2 alten Warnungen. **Nicht auf echtem Windows ausgeführt.** Zuerst prüfen: (1) In Notepad/Browser tippen: Zeiger blendet sich einmal aus und bleibt weg, kein Aufblitzen mehr; Maus bewegen → Morph-Cursor ist sofort wieder da. (2) Log-Zeile „Das Overlay liefert kein Bild“ darf nicht auftauchen (während der Zeiger ausgeblendet ist, zählt jedes Bild als gezeichnet). (3) Bleibt Flackern, kommt es vermutlich vom Zeiger selbst (App setzt ständig `SetCursor`); dann bitte App/Fenster nennen.

## 31. v26 (0.25.0) – Cursor-Pakete (Bibliothek) und Profile teilen

**Basis:** Quellstand 0.24.4 (Vollbild + Tipp-Flackern). `Cargo.toml`/`Cargo.lock` auf **0.25.0**.

### Cursor-Pakete (`src/packs.rs` neu, reine std-Logik, 5 Tests; Rest `main.rs`, `ui.rs`)
- Ordner `%LOCALAPPDATA%\MORPHR\packs\`: `<Name>.zip` (Kopie) und `<Name>.thumbs` (Vorschau-Cache: Magic `MTH1`, ZIP-Länge, 1–2 Bilder RGBA ≤ 64×64; ungültig, sobald sich die ZIP-Länge ändert).
- `import_pack`: kopiert nach `.part`, dann umbenennen; gleicher Name + gleiche Größe → wiederverwendet; gleicher Name + andere Größe → „Name (2)“; nie überschreiben (aktives ZIP ist unter Windows geöffnet).
- `adopt_pack` (`main.rs`): wird von `start_zip_load` (im Hintergrund-Thread) und `load_zip` (Autostart, synchron) aufgerufen; gelesen wird immer die Kopie, `zip_path`/`zip_text` zeigen deshalb auf `packs\…`. `library.zip` wird **nicht mehr geschrieben** (spart ein zweites Kopieren), bleibt aber als Rückfall-Kandidat beim Start und wird nie übernommen/verändert.
- Vorschau: `make_thumbs` liest nur Zeiger (Rolle 01) und Hand (02) bzw. die ersten Dateien, `first_frame_raw` decodiert nur das erste Bild (kein SDF), `packs::fit_thumb` schneidet zu und mittelt; ein Hintergrund-Thread liefert nacheinander, `poll_pack_thumbs` legt Texturen an. Wird erst beim Öffnen des Tabs gestartet.
- UI: neuer Tab **Pakete** (`Tab::Packs`, `tab_packs`, `pack_tile`): Kachel anklicken = `switch_pack`; „Entfernen“ mit zweitem Klick („Sicher?“); aktives Paket nicht entfernbar. `reapply_live_after_zip`: lief Live-Morph, folgt nach dem Laden `stop_live()` + `Deferred::Apply`.
- Hinzufügen: `add_packs` (rfd `pick_files`, höchstens 20), Kopieren + Prüfung (`read_zip` muss `.ani` enthalten, sonst wird die Kopie gelöscht) im Hintergrund; ist noch nichts geladen, wird das erste neue Paket geöffnet.

### Export/Import von Profilen (`config.rs`, `main.rs`, `ui.rs` Tab Profile)
- Exportdatei = Profiltext mit zwei Kommentarzeilen (`# MORPHR-Profil: …`, ohne „=“), `config::export_text`. Importierbar auch durch Hineinlegen in `profiles\`.
- `config::import_profile_text`: BOM/CRLF ok, mindestens ein bekannter Profilschlüssel nötig, sonst Fehler; nur Profilwerte (Hotkeys, ZIP-Pfad, Source/Target, Geräteeinstellungen werden ignoriert), Werte geklemmt; Datei ≤ 64 kB (`IMPORT_MAX_BYTES`), höchstens 20 Dateien je Import.
- `config::unique_profile_name`: Kollision mit mitgelieferten/vorhandenen Profilen → „Name (2)“ …; nichts wird überschrieben.
- UI: Knopf „Exportieren“ je Profilzeile; Gruppe „Teilen“ mit „Aktuelle Einstellungen exportieren …“, „Profile importieren …“, „Alle eigenen exportieren …“ (Ordnerwahl, vorhandene Dateien bleiben). Dialoge laufen wie `open_zip` im UI-Thread nach dem Zeichnen (`want_*`-Flags).
- Das Pack gehört bewusst **nicht** ins Profil (Profile werden per `PartialEq` mit den Live-Werten verglichen; ein Pack-Feld würde „AKTIV“-Erkennung und Tray-Menü verändern).

### Prüfstand
- **Nicht kompiliert und nicht getestet** (in der Sitzung gab es kein Rust). Syntax aller geänderten Dateien mit tree-sitter-rust geprüft: keine Fehler. Zuerst `cargo test` und `cargo build --release`.
- Neue Tests: `packs.rs` (5), `config.rs` (`export_import_roundtrip_and_safety`, `unique_names_avoid_builtin_and_existing`).
- Annahmen, die nur der Compiler bestätigt: `rfd 0.15` (`pick_files`, `pick_folder`, `set_file_name`), `Ui::interact`, `Painter::image`, `TextureHandle::size_vec2`.
- Auf Windows prüfen: (1) Pakete-Tab öffnen, zwei ZIPs hinzufügen → Kacheln mit Vorschau; (2) Kachel anklicken bei laufendem Live-Morph → Cursor wechseln ohne Neustart; (3) Autostart nach Neustart nimmt das zuletzt gewählte Paket; (4) Profil exportieren, anderswo importieren.


## 32. v27 (0.26.0) – Klick-Wellen: eigene und an den Cursor angepasste Farben

**Wunsch:** Klick-Ringe sollen eigene Farben und an den Cursor angepasste Farben erlauben.
**Basis:** Quellstand 0.25.0. `Cargo.toml`/`Cargo.lock` auf **0.26.0** (der Release-Workflow verlangt den Tag `v0.26.0`).

### Verhalten
- Neuer Modus `effects::RippleColor` (`ALL`, `index`, `from_index`, `name`): **Standard** (= bisher: Linksklick blau `RIPPLE_LEFT`, Rechtsklick türkis `RIPPLE_RIGHT`, **Default**, alte Einstellungen bleiben unverändert), **Cursorfarbe**, **Eigene**.
- Neue Fx-Felder (alle in Profilen; `settings.ini`-Schlüssel in Klammern): `ripple_color` (`ripple_color`: 0 Standard, 1 Cursorfarbe, 2 Eigene; unbekannt → Standard), `ripple_left` (`ripple_left`, `r,g,b`, Default `RIPPLE_LEFT`), `ripple_right` (`ripple_right`, Default `RIPPLE_RIGHT`). Ungültige Werte werden ignoriert. `Fx::default()` und `Fx::recommended()` bleiben bei Standard.
- **Cursorfarbe:** `effects::cursor_color(base)` (dieselbe Hauptfarbe wie bei Glühen/Funken) wird **einmal beim Klick** berechnet (nur im Modus Cursorfarbe und nur bei steigender Flanke einer Maustaste) und in der Welle gespeichert (`Ripple.tint`). Die Welle behält ihre Farbe, auch wenn der Cursor danach weitermorpht. Linksklick = Cursorfarbe; Rechtsklick = `right_click_shade` (helle Farbe → ×0,6 dunkler, dunkle Farbe → 45 % zu Weiß), damit beide Tasten unterscheidbar bleiben. Ohne gemerkte Farbe: Akzentfarbe (`GLOW_ACCENT`).
- **Eigene:** zwei Farbwähler (Linksklick/Rechtsklick), live aus `Fx` gelesen.
- `effects::ripple_rgb(fx, right, tint)` löst die Farbe auf; `Ripples::spawn` bleibt (ohne Farbe), neu `Ripples::spawn_tinted(x, y, right, tint)`. `draw_under` nutzt `ripple_rgb`. Kein zusätzlicher Aufwand beim Zeichnen.

### Einbau
- `effects.rs`: Enum, Felder (+ Defaults, `recommended`, Test `all_effects_at_max_do_not_panic` mit Custom-Farben), `Ripple.tint`, `right_click_shade`, `ripple_rgb`, 2 neue Tests (`ripple_colors_follow_the_selected_mode`, `ripple_is_drawn_in_the_chosen_color`).
- `config.rs`: Schlüssel schreiben/lesen (`parse_rgb` wie bei Glühen/Funken), Test `ripple_colors_roundtrip_default_and_garbage`. Die Schlüssel zählen zu den Profilwerten (nicht in `is_profile_foreign_key`), Profilexport/-import nehmen sie mit.
- `main.rs` Overlay-Thread: Klick-Block nutzt `spawn_tinted` mit `click_tint`.
- `ui.rs` Effekte-Tab, Gruppe „Klick-Wellen“: Chips „Standard / Cursorfarbe / Eigene“, bei „Eigene“ zwei Farbwähler, Hinweistext je Modus. Nicht in der Vorschau (wie die Wellen selbst).

### Vollbild
Das in dieser Sitzung zuerst gemeldete Problem „Cursor bei Vollbild unsichtbar“ ist in diesem Stand bereits behoben (Abschnitt 29, `fullscreen.rs`); dafür wurde nichts geändert.

### Prüfstand
**Nicht kompiliert und nicht getestet** (kein Rust in der Sitzung). Klammern aller geänderten Dateien geprüft (ausgeglichen). Zuerst `cargo test` und `cargo build --release`. Auf Windows prüfen: (1) Effekte → Klick-Wellen → Farbe „Cursorfarbe“, klicken: Ring hat die Hauptfarbe des Cursors; mit rechter Taste hellere/dunklere Variante. (2) „Eigene“: beide Farbwähler wirken sofort. (3) Altes `settings.ini` ohne die neuen Schlüssel: Wellen bleiben blau/türkis.

## 33. v28 (0.27.0) – Pro-App-Regeln (Profil/Paket je Programm)

**Wunsch:** In einem Spiel oder Zeichenprogramm soll das Profil oder das Pack wechseln. **Auf Default ausgeschaltet.**
**Basis:** Quellstand 0.26.0. `Cargo.toml`/`Cargo.lock` auf **0.27.0** (der Release-Workflow verlangt den Tag `v0.27.0`).

### Verhalten
- Neuer Tab **Apps** (`Tab::Apps`, `tab_apps`). Schalter `app_rules_enabled` (**Default false**), Regeln `app_rules` (höchstens 32). Eine Regel = Programmname (`photoshop.exe`, immer klein geschrieben, ohne Pfad) + optional Profil + optional Paket („unverändert“ = `None`).
- Wirkt **nur bei laufendem Live-Morph** (`app_rules_enabled && live_enabled`). Endet Live-Morph oder wird der Schalter ausgeschaltet, gilt „kein Programm“ → alles zurück.
- Ist das Programm einer Regel im Vordergrund: Profil per `apply_profile`, Paket per `switch_pack` (läuft Live-Morph, wird nach dem Laden neu angewendet, siehe v26-Abschnitt 31). Wechsel zu einem Programm ohne Regel stellt die Werte **von vor der ersten Regel** wieder her. Regel→Regel behält diese Ausgangswerte.
- Zurückgestellt wird nur, was die Regel selbst eingestellt hat **und was seitdem unverändert ist** (`ActiveRule.applied_profile` / `applied_pack`): hat der Nutzer in der Zwischenzeit Profilwerte oder das Paket von Hand geändert, bleibt seine Wahl.
- MORPHR selbst zählt nicht als Programm (`own_exe`): das Einstellungsfenster beendet keine Regel. Unbekannte/leere Abfrage (kein Zugriff, kein Fenster) ändert nichts.
- Fehlende Profile/Pakete (gelöscht): Teil wird übersprungen, Hinweis in `app_rules_message`, in der UI „(fehlt)“ am Namen.
- Solange eine Regel wirkt, speichert `maybe_save_config` die **Werte von vor der Regel** (Profilwerte und `zip_path`, sofern noch unverändert): nach Absturz/Beenden im Spiel startet MORPHR wieder normal. Die Regeln selbst (und Schalter) werden normal gespeichert.

### Einbau
- `src/apprules.rs` neu, reine std-Logik, 4 Tests: `Rule {exe, profile, pack}`, `normalize_exe` (Pfad/Anführungszeichen/Endung `.exe` ergänzen/Groß-klein), `exe_from_path`, `Rule::to_line/from_line` (Format `exe|Profil|Paket`, `|` und Steuerzeichen werden entfernt, Profil ≤ 40, Paket ≤ 48 Zeichen), `find_rule`, `add_rule` (Duplikate, Maximum), `remember_recent`/`is_noise` (Liste „zuletzt aktiv“, ohne explorer.exe & Co.).
- `config.rs`: Felder `app_rules_enabled`, `app_rules`; Schlüssel `app_rules_enabled` und `app_rule0…app_rule31` in `settings.ini`; ungültige Zeilen, Nummern ≥ 32 und doppelte Programme (erste gewinnt) werden ignoriert. **Beide gehören nicht zu Profilen** (`is_profile_foreign_key`: Präfix `app_rule`), also auch nicht in Export/Import. Test `app_rules_default_off_roundtrip_and_stay_out_of_profiles`.
- `main.rs`: `foreground_exe_name()` (`GetForegroundWindow` → `GetWindowThreadProcessId` → `OpenProcess(0x1000)` → `QueryFullProcessImageNameW`, neue FFI-Deklaration in kernel32). Beobachter-Thread `morphr-app-watch` (einmal gestartet von `ensure_app_watcher`): **schläft (1 s, keine Windows-Abfrage), solange `SharedState.app_watch_on` aus ist**; sonst alle 300 ms; meldet ein Programm erst, wenn es zweimal hintereinander vorn war (Alt+Tab-Flackern), über `app_foreground` + `app_foreground_gen` und `ctx.request_repaint()`. `app_watch_on` setzt `sync_app_rules` (pro Bild) auf `app_rules_enabled && live_enabled` **oder** Tab Apps sichtbar (für die Liste „zuletzt aktiv“). Beim Einschalten wird `app_fg` geleert und neu gemeldet.
- `evaluate_app_rules` / `enter_app_rule` / `leave_app_rule` (Fenster-Thread, nur bei Änderung Arbeit; läuft gerade ein Paket-Laden, wird im nächsten Bild erneut geprüft). `reload_pack_list` neu (Paketliste ohne Vorschaubilder).
- `ui.rs`: Tab „Apps“: Schalter, Statuszeilen, je Regel zwei Auswahlfelder (Profil/Paket) und „Entfernen“, Eingabefeld + „Hinzufügen“, Chips „zuletzt aktive Programme“.

### Grenzen (bewusst)
- Store-Apps melden sich teils als `applicationframehost.exe`; geschützte Prozesse (z. B. mit Anti-Cheat) lassen sich evtl. nicht abfragen → dann greift keine Regel.
- Beim Paketwechsel durch eine Regel läuft Live-Morph kurz neu an (wie beim manuellen Wechsel); Quelle/Ziel der Vorschau werden dabei wie immer zurückgesetzt.
- Regeln hängen am Programmnamen, nicht am Fenstertitel oder Pfad.

### Prüfstand
**Nicht kompiliert und nicht getestet** (kein Rust in der Sitzung). Syntax aller geänderten Dateien mit tree-sitter-rust geprüft (keine Fehler). Zuerst `cargo test` und `cargo build --release`. Annahmen, die nur der Compiler bestätigt: FFI-Signatur `QueryFullProcessImageNameW`, `ComboBox::selected_text(String)`, `AtomicBool::swap`. Auf Windows prüfen: (1) Standard: Tab Apps → Schalter aus; nichts ändert sich beim Programmwechsel. (2) Regel für ein Programm mit Profil „Präzision“ und anderem Paket, Schalter an, Live-Morph starten, ins Programm wechseln: nach etwa einer Sekunde Profil/Paket gewechselt, Chip „AKTIV“. (3) Zurück zum Desktop: alles wie vorher. (4) Im Programm MORPHR beenden/abstürzen: `settings.ini` hat noch die alten Werte.

## 34. v29 (0.27.1) – Offenes Fenster belastet die Grafikkarte weniger

**Problem:** Bei offenem Fenster ca. 30 % GPU (RTX 3060), bei geschlossenem Fenster (nur Overlay) ca. 3 %. Der Unterschied kommt vom Fenster selbst: jedes Bild zeichnet das ganze Fenster neu.
**Basis:** 0.27.0. `Cargo.toml`/`Cargo.lock` auf **0.27.1** (Tag `v0.27.1`).

### Ursachen (im Code gefunden, nicht gemessen)
- `badge_pulse` (pulsierender „LIVE“-Punkt) forderte bei laufendem Live-Morph **alle 33 ms** ein neues Fensterbild an (dauerhaft ca. 30 Bilder/s).
- Animierte Cursor in der Vorschau: Neuberechnung und Neuzeichnen alle 33 ms, solange das Fenster offen war (auch im Hintergrund).
- `schedule_loop` weckte die Oberfläche alle 100 ms (10 Bilder/s) nur zum Abwarten der Schleifenpause, obwohl sich nichts änderte.
- `ctx.set_visuals(...)` wurde in jedem Bild neu aufgebaut.

### Änderungen
- Neue Einstellung `ui_ambient` (`settings.ini`: `ui_ambient`, **Default false**, nicht Teil von Profilen, Test in `config.rs`). UI: System → Oberfläche → „Dauer-Animationen im Fenster“. Aus: LIVE-Punkt ohne Ring, animierte Vorschau zeigt das erste Bild. `ambient_on()` = `animations_on() && UI_AMBIENT`; `UI_AMBIENT` wird pro Bild aus `ui_ambient && ui_attentive` gesetzt.
- `ui_attentive` = Fenster im Vordergrund und nicht minimiert (`ViewportInfo.focused/minimized`). Ohne Vordergrund: keine Bewegungs-Vorschau (Effekte/Physik-Tab), keine Vorschau-Schleife.
- `schedule_loop` weckt nur noch zum nächsten Start (statt alle 100 ms); beim ersten Aufruf 1,1 s.
- Stil nur noch setzen, wenn `ctx.style_of(egui::Theme::Dark).visuals.panel_fill != BG` (egui 0.36 hat kein `Context::style()`); dann für `Theme::Light` und `Theme::Dark` per `set_visuals_of`, damit ein Systemtheme-Wechsel den Stil nicht verliert.
- Leistung-Tab: Zeile „Fenster zeichnet gerade N Bilder pro Sekunde“ (`ui_frames`/`ui_fps`, Messung im Fenster-Thread), zum Nachprüfen. Im Ruhezustand sollten es ca. 1 Bild/s sein (Grundtakt 1 s in `ui()`).

### Prüfstand
**Nicht kompiliert, nicht gemessen** (kein Rust, keine Windows-GPU in der Sitzung). Syntax mit tree-sitter-rust geprüft. Zu prüfen: (1) Leistung-Tab öffnen: Bilder/s mit Live-Morph und ruhigem Fenster ≈ 1 (vorher ≈ 30). (2) Task-Manager: GPU von MORPHR bei offenem, ruhigem Fenster nahe dem Wert bei geschlossenem. (3) Schalter an: LIVE pulsiert wieder, Last steigt wieder. Bleibt die Last hoch, bitte den Wert aus dem Leistung-Tab und den aktiven Tab nennen: Dann sind weitere Quellen (z. B. Effekte-/Physik-Tab mit Bewegungs-Vorschau, Ladebildschirm) zu prüfen.


## 35. v30 (0.28.0) – Pakete von GitHub herunterladen + Einführung

**Wunsch:** Das Standard-Pack soll nicht im Installer stecken (Installer klein). Im Tab „Pakete“ gibt es eine Auswahl; „Herunterladen“ holt das ZIP von GitHub, Ordner `CursorPacks`, erstes Paket `CursorPackFluidsBlue.zip`.
**Basis:** 0.27.1. `Cargo.toml`/`Cargo.lock` auf **0.28.0** (Tag `v0.28.0`). Die früher von mir gebaute eingebettete `default-pack.zip` (alter Zweig „0.27.0 Standard-Pack“) ist **nicht** Teil dieses Stands und wird nicht gebraucht.

### Pack-Download (`src/packdl.rs` neu, reine std-Logik, 5 Tests; Rest `main.rs`, `ui.rs`, `update.rs`)
- Feste Quelle: `https://raw.githubusercontent.com/EliaDonati/MORPHR/main/CursorPacks/<Datei>`. Eingebaut (`packdl::builtin`) ist „Fluids Blue“ (18,6 MB). Weitere ZIPs im Ordner findet „Weitere Pakete suchen“ über die GitHub-Ordnerliste (`api.github.com/repos/EliaDonati/MORPHR/contents/CursorPacks`, nur lesend, nur auf Knopfdruck). `merge` führt beides zusammen.
- Anzeigename aus dem Dateinamen (`display_name`): Präfix `CursorPack` weg, Großbuchstaben trennen Wörter → „Fluids Blue“. Dieser Name ist auch der Name in der Bibliothek (`Fluids Blue.zip`); „✓ In deinen Paketen“, sobald ein Paket dieses Namens vorhanden ist.
- Sicherheit: nur Dateinamen `[A-Za-z0-9._-]+.zip` (`is_safe_file`) und Adressen mit dem Präfix oben (`is_safe_url`); bei der Ordnerliste muss die Adresse auf den Dateinamen enden; höchstens 400 MB (`--max-filesize`). Keine Prüfsumme, damit du die Datei auf GitHub ersetzen kannst; geprüft wird, dass es ein gültiges ZIP mit `.ani`-Dateien ist (`read_zip`).
- Ablauf (`start_pack_download`, Hintergrund-Thread): `curl.exe` → `%TEMP%\MORPHR-Packs\<Name>.zip` → `read_zip` → `packs::import_pack` (Kopie nach `packs\`, nie überschreiben) → Temp-Ordner löschen. Fortschritt über `AtomicU64` (Dateigröße alle 250 ms), Balken in der Kachel. Nur ein Download gleichzeitig. Ist noch gar kein Paket geladen (`entries.is_empty()`), wird das neue gleich geöffnet; sonst Hinweis „Klicke auf die Kachel“.
- `update::fetch` ist jetzt `pub(crate)` (wird für die Ordnerliste mitgenutzt).
- Leerer Zustand links: Knopf „Pakete herunterladen“ (wechselt in den Tab Pakete) vor „Cursor-ZIP auswählen“.
- Repository: neuer Ordner `CursorPacks/` (Wurzel des Repos, neben `cursor-morph-rust/`) mit `CursorPackFluidsBlue.zip` und README. **Muss auf `main` liegen**, sonst gibt der Download 404 („Die Datei liegt nicht (mehr) im GitHub-Ordner CursorPacks.“).

### Einführung (`src/intro.rs` neu, 5 Tests)
- Erster Start (keine `settings.ini`): Rundgang (`Mode::Tour`) durch alle Tabs, Karte oben im Fenster mit Zurück/Weiter/Überspringen, schaltet beim Weiterklicken den passenden Tab ein. Bestehende Installation ohne Eintrag `intro_seen` (also nach dem Update auf diese Version): „Neu in MORPHR“ mit allen Neuheiten. Spätere Updates: nur die Einträge seit der zuletzt gesehenen Version.
- Neuer Config-Schlüssel `intro_seen` (zuletzt gesehene Version; nicht Teil von Profilen). Wird mit „Verstanden“/„Fertig“/„Überspringen“ auf die aktuelle Version gesetzt und über `maybe_save_config` gespeichert.
- Jederzeit wieder: Tab System → „Über MORPHR“ → „Rundgang ansehen“ / „Neuheiten ansehen“.
- **Bei jeder neuen Version `CHANGELOG` in `intro.rs` oben ergänzen.** Test `newest_entry_matches_cargo_version` schlägt sonst fehl. Die Zuordnung älterer Einträge (0.16–0.24) ist von mir aus den Wissensabschnitten abgeleitet, Texte bitte nach Wunsch anpassen.

### Prüfstand
**Nicht auf Windows kompiliert, nicht getestet.** Unter Linux: Tests von `packdl.rs`, `intro.rs`, `update.rs` laufen (20 grün); Typprüfung des Gesamtprojekts zeigt nur die bekannten `cfg(windows)`-Fehler (Borrow-Checker läuft dabei nicht). Annahmen, die nur der Compiler/Windows bestätigt: egui-Aufrufe in `draw_intro`/Download-Kachel (nur bereits benutzte APIs), curl-Download. Auf Windows prüfen: (1) Tab Pakete → „Herunterladen“ bei „Fluids Blue“: Balken läuft, Kachel erscheint, Klick wechselt das Paket. (2) Ohne jedes Paket (`packs\` leer, `settings.ini` gelöscht): Rundgang startet, links „Pakete herunterladen“. (3) Zweiter Start: kein Rundgang mehr. (4) Ordner `CursorPacks` auf GitHub vorhanden? Sonst 404.


## 36. Ordner in CursorPacks (Basis 0.28.0, Version nicht erhöht)

**Wunsch:** Legt man auf GitHub einen Ordner in `CursorPacks/` an, soll er in der App als Ordner erscheinen; dort lassen sich die Pakete einzeln oder alle zusammen installieren.

- `packdl.rs`: neue Typen `OnlineDir` und `Listing { packs, dirs }`. `parse_listing` liefert jetzt beides (Ordner = Eintrag mit `"type":"dir"`, direkt hinter `download_url`). Neu: `is_safe_dir`/`is_safe_rel` (Ordnernamen: Buchstaben, Ziffern, Leerzeichen, `.`, `_`, `-`, höchstens 60 Zeichen, höchstens `MAX_DEPTH` = 4 Ebenen), `listing_url` (Namen werden prozentkodiert, Leerzeichen → `%20`), `join_rel`, `parent_rel`, `dir_display_name`, `missing`. `fetch_listing(current, rel)` fragt einen Ordner ab; ein leerer Ordner ist kein Fehler, „Not Found“/Anfragelimit schon.
- `main.rs`: `pack_online` ersetzt durch `pack_listings` (Ordnerpfad → Inhalt, `""` = oberste Ebene, startet mit „Fluids Blue“), `pack_nav` (offener Ordner), `pack_listing` (läuft gerade eine Abfrage). `open_pack_dir` lädt einen Ordner beim ersten Öffnen (eine GitHub-Anfrage pro Ordner, danach aus dem Zwischenspeicher). Klappt das Laden nicht, geht die Ansicht eine Ebene zurück.
- „Alle installieren“: `start_pack_batch` lädt die noch fehlenden Pakete der **aktuellen Ansicht** nacheinander (`pack_queue`, ein Download gleichzeitig); schon vorhandene werden übersprungen, Fehler einzelner Pakete stoppen die Reihe nicht und stehen am Ende in der Meldung. Der Knopf erscheint ab zwei fehlenden Paketen. Unterordner werden dabei **nicht** mit eingelesen.
- `ui.rs`: Im Bereich „Pakete herunterladen“ erscheinen Ordner als Kacheln (Symbol, Name, „Öffnen“) oberhalb der Pakete; im Ordner oben „Zurück“ und der Pfad `CursorPacks / …`. Der Knopf unten heißt in einem Ordner „Aktualisieren“.
- Die Ordnerliste wird wie bisher **nur auf Knopfdruck** („Weitere Pakete suchen“) bzw. beim Öffnen eines Ordners abgefragt, nicht automatisch beim Start. Neu angelegte Ordner erscheinen also nach „Weitere Pakete suchen“.
- GitHub begrenzt Anfragen ohne Anmeldung auf 60 pro Stunde und IP-Adresse; jede Ordneröffnung zählt eine.
- Gleich benannte ZIPs in verschiedenen Ordnern ergeben denselben Namen in der Bibliothek (Anzeige „✓ In deinen Paketen“ gilt dann für beide; `import_pack` legt bei anderer Größe „Name (2)“ an).
- `CursorPacks/README.md` und `CHANGELOG` (0.28.0) in `intro.rs` ergänzt.

### Prüfstand
`packdl.rs` mit Stub-Crate unter Linux kompiliert und getestet (9 Tests grün, 4 neu: Ordner, Pfade/Kodierung, Dateien in Ordnern, `missing`). `main.rs`/`ui.rs`: nur Syntax mit tree-sitter geprüft, **nicht kompiliert, nicht auf Windows getestet**. Auf Windows prüfen: (1) Ordner mit zwei ZIPs auf `main` anlegen → „Weitere Pakete suchen“ → Ordnerkachel erscheint. (2) „Öffnen“ → Pakete, „Zurück“ führt hoch. (3) „Alle installieren“: Reihenfolge, Meldung „(2 von 3)“, am Ende Zusammenfassung. (4) Ordner mit Leerzeichen im Namen. (5) Leerer Ordner: „Dieser Ordner ist leer.“

## 37. Live-Morph startet nicht: „Windows-Cursorrolle … konnte nicht geladen werden“

**Meldung:** Erster Versuch „SizeNESW“ (13. Rolle), danach bei jedem weiteren Versuch schon „Arrow“ (1. Rolle). Der normale Cursor bleibt sichtbar, MORPHR startet nicht (Einstellungen werden zurückgesetzt).
**Ursache (aus dem Code, nicht auf Windows bestätigt):** `start_live_handles` lud jede Rolle mit `LoadCursorFromFileW` und hielt den Handle für die ganze Laufzeit offen (nie `DestroyCursor`). Das Pack „Fluids Blue“ hat je Cursor 64 Bilder mit 256×256 Pixeln (ca. 4,3 MB je ANI); dazu kommen die 17 Kopien, die Windows selbst über die Registry lädt. Bei der 13. Rolle war der Windows-Speicher für Cursor voll. Beim Abbruch wurden die schon geladenen Handles nur vergessen (nicht freigegeben), darum scheiterte der nächste Versuch gleich bei der ersten Rolle.
**Änderung:** Der Handle wird nur noch gebraucht, um die Form (erstes Bild) zu lesen; danach sofort `DestroyCursor`. Der Handle im `SystemCursorHandle` ist dann 0, erkannt wird über die Form (bestehender Pfad `shape_similarity`). Konnte keine Form gelesen werden, bleibt der Handle offen (alter Weg). Die Meldung nennt jetzt den Windows-Fehlercode und steht im Log.
**Prüfen auf Windows:** Live-Morph mit „Fluids Blue“ starten; erkennt MORPHR beim Wechsel zwischen Zeiger, Hand, Text usw. weiterhin die richtige Rolle? Scheitert es immer noch, bitte den Fehlercode melden. Dann hilft ein Pack mit weniger oder kleineren Bildern (z. B. 32 statt 64 Bilder oder 128 px).



## Änderung: Pack-Vorschau zeigt alle Cursor (Version 0.29.2)

- Pakete-Tab: Über den Kacheln steht eine **Vorschau mit allen Cursorn** des Pakets als Raster (Bild + Name). Gezeigt wird das Paket unter der Maus, sonst das aktive. Hinweis „unter der Maus“ / „aktiv“ neben dem Paketnamen.
- `packs.rs`: `MAX_THUMBS` 2 → 32, `Thumb` hat `label`, `thumb_label()` macht aus „01 Zeiger“ → „Zeiger“. Cache-Format `MTH2` (Länge + UTF-8-Name je Bild); alte `.thumbs`-Dateien (`MTH1`) werden automatisch neu erzeugt.
- `main.rs`: `make_thumbs` liest alle ANIs (nummerierte nach Nummer 01–17, danach übrige in ZIP-Reihenfolge). `pack_thumbs: HashMap<PathBuf, Vec<PackThumbTex>>`, neues Feld `pack_hover` (Stand des letzten Bildes).
- `ui.rs`: `pack_tile` gibt zusätzlich „Maus darüber“ zurück und zeigt weiter nur Zeiger + Hand; neu `pack_preview_grid`.
- Geprüft: `cargo check --tests --target x86_64-pc-windows-msvc` ohne neue Warnungen; `packs.rs`-Tests (7) grün. Nicht auf echtem Windows ausprobiert (Layout/Hover).


## Änderung: Qualitäten, Online-Vorschau, sauberes Entfernen

- **Qualität wählen:** Dateien `Name_64x64.zip` / `_128x128` / `_256x256` im GitHub-Ordner `CursorPacks` werden zu *einem* Eintrag zusammengefasst (`packdl::group_packs`, `split_quality`). Unter dem Namen stehen Chips mit den vorhandenen Qualitäten. Vorauswahl = zuletzt gewählte (`quality_pref`, nur pro Sitzung). „Alle installieren“ nimmt die zuletzt gewählte bzw. nächstliegende Qualität. Installierter Name: „Name 128x128“ (`OnlinePack::library_name`); Dateien ohne `_NxN` bleiben wie bisher.
- **Vorschau vor dem Download:** neben jedem Online-Eintrag bis zu 3 Cursor. Die App lädt die *kleinste* Fassung (max. 40 MB) in `%TEMP%\MORPHR-Preview`, erzeugt Bilder (`make_thumbs`) und löscht das ZIP sofort (auch bei Fehlern). Nur im Speicher (`online_previews`), nie auf der Festplatte. Von selbst bis 8 MB, größere erst per Klick auf „Vorschau (x MB)“. Immer nur ein Vorschau-Download zugleich. Ist ein Paket schon installiert, kommt die Vorschau aus der Bibliothek.
- **Entfernen:** `packs::remove_pack` löscht ZIP, `.thumbs` und `.part` (die Vorschau-Datei auch, wenn das ZIP schon fehlt; bei kurz gesperrter Datei bis zu 6 Versuche). `packs::clean_orphans` löscht beim Neuladen der Liste verwaiste `.thumbs` und `.part`-Dateien älter als 1 Stunde. Vorschau-Cache wird nur geschrieben, wenn das ZIP noch existiert. Beim Programmstart werden die Temp-Ordner `MORPHR-Packs` und `MORPHR-Preview` geleert. Das aktive Paket lässt sich weiter nicht entfernen.
- Geprüft: `cargo check --tests --target x86_64-pc-windows-msvc` ohne neue Warnungen, Tests von `packs.rs` (9) und `packdl.rs` (13) grün. Download/Vorschau selbst nicht gegen GitHub getestet.


## Fix: Cursor mit mehreren Bildern (Sticker-Pakete, Version 0.29.2)

- **Ursache:** `decode_cursor_icon` akzeptierte nur Cursorbilder mit genau *einem* Bild (Kopf `00 00 02 00 01 00`). Die Sticker-Pakete (Berry, Mint, Ocean) enthalten je Frame **zwei** Bilder (256×256 und 96×96, eigener Hotspot je Bild, 32 Bit, unkomprimiert) und wurden darum komplett abgelehnt („Nicht unterstütztes Cursorbild“): keine Vorschau, kein Morphing.
- **Lösung:** `decode_cursor_icon(icon, wanted)` liest alle Bilder des Verzeichnisses und wählt wie Windows das kleinste Bild mit mindestens `wanted` Pixeln, sonst das größte. `parse_ani` nutzt die Zielgröße von `fit_frame` (Systemcursorgröße), die Vorschau (`first_frame_raw`) `usize::MAX` = größtes Bild. Kaputte oder nicht lesbare Einträge (z. B. PNG, 8 Bit) werden übersprungen; nur wenn keiner lesbar ist, kommt der Fehler. Das Setzen der System-Cursor (`LoadCursorFromFileW`) war nie betroffen.
- Geprüft an den echten Dateien: alle 1020 Frames (3 Pakete × 17 Cursor × 20 Frames) lesbar (vorher 0). Neue Tests in `main.rs`: ein Bild, mehrere Bilder (Auswahlregel, Hotspot), kaputte Einträge.


## Fix: Windows lädt Cursor mit mehreren Bildgrößen nicht (Version 0.29.3)

**Meldung (Aufnahme vom 18.12.):** „Windows-Cursorrolle Arrow konnte nicht geladen werden (Windows-Fehlercode 0)“ beim Start von Live-Morph mit *Prism Drift Ember*. Fehlercode 0 heißt: `LoadCursorFromFileW` gibt NULL zurück, ohne einen Fehler zu setzen (typisch für „Datei wird abgelehnt“, nicht für „Speicher voll“).
**Befund an den echten Dateien:** Die Dateien sind in Ordnung (RIFF-Größen, Bildverzeichnis, 32-Bit-DIB, Hotspots geprüft). Auffällig ist nur: Alle Pakete mit **zwei Bildgrößen je Frame** (Prism Drift Ember/Aurora/Standard: 256 + 128, 48 Frames, 16 MB je Datei; Sticker Berry/Mint/Ocean: 256 + 96, 20 Frames) sind die, bei denen es scheitert. Pakete mit **einem** Bild je Frame (Fluids Blue 128, Neon Ocean 256, Aether Ember 256, Liquid Sun 256, Basic) sind es nicht. Das ist ein Zusammenhang, kein Beweis; auf Windows nicht bestätigt.
**Änderung:** Neues Modul `anislim.rs` (nur std, 5 Tests): `slim()` baut aus einer ANI eine Kopie mit einem Bild je Frame (wie Windows: kleinstes Bild mit mindestens `wanted` Pixeln, sonst das größte; Hotspot, `anih`, `rate`, `seq `, `INFO` unverändert). `apply_windows_cursors` prüft jede Rolle mit mehreren Bildern vorab (`windows_can_load_cursor`: laden, sofort `DestroyCursor`). Lehnt Windows die Datei ab, wird die extrahierte Datei in `%LOCALAPPDATA%\MORPHR\Cursors` durch die schlanke Kopie ersetzt, **bevor** die Registry gesetzt wird; Registry, Windows selbst und `start_live_handles` benutzen dann dieselbe Datei. Pakete, die schon funktionieren, bleiben unberührt (kein Umbau, keine zusätzliche Ladezeit). Die ZIP-Datei in der Bibliothek wird nie verändert; die App-eigene Darstellung nutzt weiter das größte passende Bild.
**An den echten Dateien geprüft:** Sticker Ocean 6025 KB → 743 KB je ANI (96×96), Prism Drift Ember 15845 KB → 3171 KB (128×128); Hotspots (8,6) und (12,8) bleiben, alle Verzeichnisse gültig.
**Log:** `Cursor <Rolle>: Windows lud die Originaldatei nicht; schlanke Kopie … wird verwendet` bzw. `auch die schlanke Kopie lässt sich nicht laden`. Die Fehlermeldung nennt jetzt beide möglichen Gründe.
**Auf Windows prüfen:** Prism Drift Ember und Sticker Ocean starten. Klappt es nicht, bitte die Datei `MORPHR.log` (oder was `log_line` schreibt) schicken, dann liegt die Ursache woanders (z. B. Speicher oder Bildgröße 256).

---

## Mehr Cursor-Formate (Version 0.29.4)

- Neues Modul `src/cursorfmt.rs` (nur std + flate2, ohne Windows-Aufrufe, mit eigenen Tests). `RawFrame` liegt jetzt dort.
- Liest `.ani` (inkl. `seq `/`rate`), `.cur`, `.ico`, `.png`; DIB mit 1/4/8/16/24/32 Bit (BI_RGB, BI_BITFIELDS), PNG in Cursorn (eigener PNG-Decoder, alle Farbtypen/Bittiefen, Adam7). Kein neues Crate nötig.
- `parse_ani` (main.rs) nutzt `parse_ani_layout` + `timeline`: Schritte mit unterschiedlicher Dauer werden zu einem gleichmäßigen Takt (höchstens 240 Takte, Bildrate = 60 / Takt, 1–120). Nicht lesbare Frames werden übersprungen.
- `read_zip`: nimmt `.ani/.cur/.ico/.png`, ignoriert `__MACOSX`/`._*`; ohne Nummern im Paket Rollen aus Namen (`cursorfmt::role_index_from_name`), jede Rolle einmal; `.png` nur mit Rolle.
- Anwenden: Nicht-ANI wird mit `cursorfmt::still_to_ani` zu `<Rolle>.ani`; lädt Windows die Datei nicht (nach der schlanken Kopie aus 0.29.3), schreibt `cursorfmt::rebuild_ani` sie als 32-Bit-ANI neu.
- Hotspot ohne Angabe (.ico/.png): `cursorfmt::default_hotspot` nach Rolle.
- DIB-Höhe: normalerweise doppelte Höhe (Farbe + Maske); ist die Höhe gleich der Breite, wird sie als einfache Höhe gelesen.
- Tests des Moduls laufen unabhängig von der App (`cargo test` der ganzen App geht nur unter Windows, weil winit/Win32 benötigt werden).

## Fix: Vorschau springt im Pakete-Tab, gewähltes Paket nach Neustart (Version 0.29.5)
**Probleme:** (1) Beim Start war im Pakete-Tab keine Vorschau da. Beim Darüberfahren erschien sie, schob aber die Kacheln nach unten; die Maus war dann nicht mehr auf der Kachel, die Vorschau verschwand, die Kacheln sprangen zurück usw. (2) Nach einem Windows-Neustart war nicht mehr das gewählte Cursor-Paket aktiv.
**Ursachen:** (1) `tab_packs` zeichnete den Vorschau-Block nur, wenn ein Paket unter der Maus oder aktiv war, und seine Höhe hing vom Paket ab (Reihenzahl, „wird geladen“-Zeile). (2) `main()` suchte beim **Autostart** erst `library.zip`, dann `zip_path` (`candidates.reverse()`). Seit 0.25.0 wird `library.zip` nicht mehr geschrieben, eine alte Datei aus früheren Versionen verdrängte aber nach jedem Windows-Start das gewählte Paket. Außerdem setzte `poll_zip_load` (und der Autostart-Zweig) `zip_text` nach dem Laden zurück auf den alten Pfad aus den Einstellungen statt auf die geladene Kopie in `packs\`, und gespeichert wurde nur im Sekundentakt.
**Änderungen:**
- `ui.rs`: Vorschau-Kasten (`pack_preview_grid`) hat **immer** eine feste Höhe (`pack_preview_height`: mindestens 3, höchstens 8 Reihen, sonst nach dem Paket mit den meisten Cursorn und der Breite) und steht immer da. Ohne Auswahl: „Fahre mit der Maus über ein Paket …“, beim Laden/ohne Vorschau ein Hinweis im Kasten. Raster wird mit festen Positionen gezeichnet (kein Layout-Rückkopplung). Zeile „Vorschau“ ist immer da. Welches Paket gezeigt wird, bleibt: unter der Maus, sonst das aktive.
- `main.rs`: `startup_candidates(zip_path, library)` = zuerst das gewählte Paket (`zip_path`), dann `library.zip`, **auch beim Autostart**. Kein Zurücksetzen von `zip_text` mehr (die geladene Kopie in `packs\` bleibt gemerkt). Neu `save_config_now()` (Einstellungen sofort speichern), aufgerufen am Ende jedes erfolgreichen Paket-Ladens nach `restore_selection`.
- Test `startup_prefers_the_chosen_pack_over_the_old_library_file`.
**Prüfstand:** nicht kompiliert, nicht gestartet (kein Rust in der Sitzung); Klammern aller geänderten Dateien geprüft. Auf Windows prüfen: (1) Pakete-Tab öffnen: Vorschau-Kasten sofort da, Hinweistext; (2) über Kacheln fahren: nichts springt, Vorschau wechselt; (3) Paket wählen, Windows neu starten (Autostart an): gleiches Paket aktiv; (4) Kasten bei Paketen mit wenigen und vielen Cursorn gleich hoch.



## Neu: Suche in den Einstellungen (Version 0.29.6)

**Bedienung:** Suchfeld über der Tab-Leiste (Strg+F springt hinein, Esc oder × leert es, Enter öffnet den ersten Treffer). Solange etwas drinsteht, ersetzt die Trefferliste Tab-Leiste und Inhalt. Ein Klick auf einen Treffer wechselt zum Tab, scrollt zur Einstellung und hebt sie ca. 2,4 s farbig hervor (Zeile pulsiert, blendet aus).

**Treffer:** Genaue Treffer zuerst (alle Suchwörter kommen vor), darunter „Ähnliche Einstellungen“ (Tippfehler oder nur ein Teil der Suchwörter passt). Ohne genauen Treffer steht „Keine genaue Übereinstimmung. Meintest du vielleicht:“.

**Sprachen:** Jeder Index-Eintrag hat Suchwörter auf Deutsch (`de`, Synonyme), Englisch (`en`), Französisch (`fr`), Spanisch (`es`) und Italienisch (`it`). Verglichen wird in gefalteter Form (`fold`): Kleinbuchstaben, ohne Akzente/Umlaute, `ß`→`ss`, `ae/oe/ue`→`a/o/u`. „grösse“, „groesse“, „Größe“, „démarrage“, „opacità“ funktionieren also gleich. Füllwörter und allgemeine Verben („how to change the“, „comment changer la“, „wo ist der“) werden aus der Anfrage entfernt (`STOPWORDS`).

**Ähnlichkeit:** Edit-Distanz mit Vertauschung (`edit_distance`), erlaubte Tippfehler nach Wortlänge (4–6 Buchstaben: 1, ab 7: 2, darunter keine), auch gegen den gleich langen Wortanfang. Einzahl/Mehrzahl und Endungen zählen über `same_stem` (≥5 gemeinsame Anfangsbuchstaben, höchstens 2 abweichende Endbuchstaben) als genau, Tippfehler in der Wortmitte nur als ähnlich. Höchstens 30 genaue und 8 ähnliche Treffer.

**Dateien:**
- `src/settingsearch.rs` (nur `std`, eigene Tests): `ENTRIES` (95 Einträge: Einstellungen, Gruppenüberschriften, einige Schaltflächen), `search()`, `fold()`, `TAB_TITLES`. `ENTRIES` ist ein `static` (nicht `const`), damit Zeigervergleiche `ptr::eq` stimmen.
- `src/ui.rs`: `SearchFocus`, `search_begin_tab` / `search_note_title` / `search_note_main_switch` / `search_highlight` (Haken in `title`, `field_label`, `switch_row`/`paint_switch`, `setting_label`, `paint_button`), `settings_search_bar`, `settings_search_results`, `search_result_row`, `open_settings_hit`, `tab_key`. Felder in `CursorApp`: `settings_search`, `settings_search_done`, `settings_results` (Suche läuft nur bei geänderter Eingabe).
- Hervorhebung erkennt eine Einstellung an **Tab + Gruppe + Beschriftung**. Gruppe = zuletzt gezeichnete Überschrift; in Tabs ganz ohne Überschrift (Effekte, Tastenkürzel) beginnt jeder Hauptschalter (`switch_row`) eine Gruppe. Dieselbe Regel steckt im Index.

**Neue Einstellung hinzufügen:** In `ui.rs` einbauen, dann in `ENTRIES` (`settingsearch.rs`) einen Eintrag mit Tab, Gruppe, Beschriftung, Hilfetext und Suchwörtern in allen fünf Sprachen ergänzen. Der Test `index_matches_ui_source` schlägt fehl, wenn eine Einstellung in einer `tab_*`-Funktion nicht im Index steht (oder eine Beschriftung im Index nicht mehr in `ui.rs`). `every_entry_can_be_found_by_its_own_texts` prüft, dass jeder Eintrag über seine Beschriftung und über jede Sprache auffindbar ist. Beschriftungen müssen als Textliteral im Aufruf stehen (`format!` wird nicht erkannt).

**Geprüft:** `cargo check --tests --target x86_64-pc-windows-msvc --locked` ohne neue Warnungen. Tests von `settingsearch.rs` (12) und `intro.rs` (5) laufen als eigenständige Crates (die ganze App baut nur unter Windows). **Nicht** geprüft (kein Windows in der Sitzung): Aussehen und Bedienung (Strg+F, Scrollen zur Einstellung, Hervorhebung, Zeilen der Trefferliste).
**Auf Windows prüfen:** (1) „schatten“, „shadow“, „ombre“ eingeben, auf „Schatten“ klicken: Tab Effekte, Zeile pulsiert. (2) „schaten“: erscheint unter „Ähnliche Einstellungen“. (3) Strg+F, Esc, ×, Enter. (4) Bei 100 % und 150 % Skalierung: Zeilenhöhe und Text der Trefferliste. (5) Eine Einstellung in langer Gruppe (z. B. Effekte › Klick-Wellen › Dauer): scrollt sie ins Bild?

## Changelog-Nachtrag
Der Eintrag für 0.29.5 fehlte in `intro.rs` (der Test `newest_entry_matches_cargo_version` wäre rot gewesen). Er steht jetzt neben dem Eintrag für 0.29.6.

## Neu: Schneefall im Hintergrund (Version 0.30.0)

**Wunsch:** Schneeflocken sollen im Hintergrund der App von oben nach unten fallen. Es muss sich ausschalten lassen.
**Basis:** 0.29.6. `Cargo.toml`/`Cargo.lock` auf **0.30.0** (Tag `v0.30.0`), Eintrag in `CHANGELOG` (`intro.rs`), die Tests `releases_since_filters` an die neue Version angepasst.

### Verhalten
- Schalter **System → Schneefall → „Schneefall im Hintergrund“** (`snow`, **Default an**). **Aus: `paint_snow` kehrt sofort zurück, es wird nichts gezeichnet und kein Neuzeichnen angefordert** (also keine Zusatzlast). Darunter (nur bei „an“): „Schneeflocken“ (`snow_amount`, 10–200, Default 60) und „Schnee-Tempo“ (`snow_speed`, 0,3–2,5, Default 1,0).
- Die Flocken fallen hinter dem Inhalt: `paint_snow(ui)` wird in `CentralPanel` vor der `ScrollArea` aufgerufen. Karten (`group`) sind deckend, der Schnee ist also in den Lücken und am Rand sichtbar und scrollt nicht mit.
- Nahe Flocken: größer (Radius 1,2–6,5 px), schneller, deutlicher; ferne klein und zart. Kleine (< 2,4 px) sind Kreise, größere Eiskristalle (3 Achsen, ab 4,2 px mit Seitenästen).
- **Last:** bewegt sich nur bei `ui_attentive` (Fenster im Vordergrund, nicht minimiert) und fordert dann alle 33 ms ein Bild an (≈ 30 Bilder/s; Anzeige im Tab Leistung). Im Hintergrund/minimiert bleiben die Flocken stehen, ohne Neuzeichnen. Schnee ist unabhängig von „Dauer-Animationen im Fenster“ (`ui_ambient`) und von „Animationen“.

### Einbau
- `src/snow.rs` neu (reine std-Logik, 6 Tests): `Snow { flakes, rng, time }`, `Flake`, `set_count`, `update(dt, speed)` (dt und Tempo werden begrenzt, NaN/negativ harmlos), `position` (mit seitlichem Schwingen). Positionen sind Anteile der Fenstergröße. Eigener xorshift-Zufall mit festem Startwert, kein Zusatz-Crate.
- `config.rs`: `snow`, `snow_amount`, `snow_speed` (`settings.ini`), geklemmt, kaputte Werte → Standard. **Nicht Teil von Profilen** (Präfix `snow` in `is_profile_foreign_key`), also auch nicht in Export/Import. Test `snow_default_on_can_be_switched_off_and_stays_out_of_profiles`.
- `main.rs`: Felder `snow_on/snow_amount/snow_speed/snow`, `apply_config`, `current_config`. `ui.rs`: `paint_snow`, Gruppe „Schneefall“. `settingsearch.rs`: vier Einträge (Gruppe, Schalter, zwei Regler) mit Suchwörtern in allen fünf Sprachen; der Test `index_matches_ui_source` verlangt, dass Beschriftung und Hilfetext wörtlich in `ui.rs` stehen.

### Prüfstand
**Nicht kompiliert und nicht getestet** (in dieser Sitzung gab es kein Rust). Syntax aller geänderten Dateien mit tree-sitter-rust geprüft: keine Fehler. Zuerst `cargo test` und `cargo build --release`. Annahmen, die nur der Compiler bestätigt: `InputState::stable_dt` (f32), `Painter::line_segment` mit `Stroke`, `Pos2 ± Vec2`. **Auf Windows prüfen:** (1) Fenster öffnen: Flocken fallen von oben nach unten, hinter den Karten. (2) System → Schneefall → Schalter aus: Schnee weg, Tab Leistung zeigt wieder ≈ 1 Bild/s. (3) Schalter an, anderes Fenster anklicken: Schnee bleibt stehen. (4) Neustart: der Zustand des Schalters bleibt. (5) Suche (Strg+F) „Schnee“/„snow“ findet die Einstellungen.

## Vorschau der Cursor-Pakete links (Version 0.30.1)

**Wunsch:** Die Vorschau der Cursor-Pakete soll auf der linken Seite stehen und die erste normale Vorschau (Übergangs-Bühne) ersetzen.
**Basis:** 0.30.0. `Cargo.toml`/`Cargo.lock` auf **0.30.1** (Tag `v0.30.1`), `CHANGELOG`-Eintrag, Test `releases_since_filters` auf 0.30.1 angepasst, Rundgang-Schritt „Vorschau der Cursor“ (statt „Vorschau und Von/Nach“).

### Verhalten
- `draw_left` zeigt oben jetzt `draw_pack_stage`: Gruppe „Vorschau“ mit Paketname und Hinweis („aktiv“ / „unter der Maus“) und dem Cursor-Raster (`pack_preview_grid`, feste Höhe über `pack_preview_height`, damit nichts springt).
- Welches Paket: `pack_preview_target`: im Tab **Pakete** das Paket unter der Maus (`pack_hover`, wird von den Kacheln in `tab_packs` gesetzt, ein Bild Verzögerung), sonst das aktive (`zip_path`). In anderen Tabs wird `pack_hover` ignoriert.
- Aus `tab_packs` ist der alte „Vorschau“-Kasten entfernt (Kacheln und Hover-Logik bleiben).
- Paketliste und Vorschaubilder werden jetzt auch außerhalb des Pakete-Tabs geladen (`reload_packs`/`start_pack_thumbs` in `draw_pack_stage`), im Hintergrund-Thread, aus der `.thumbs`-Zwischenspeicherdatei.
- **Die Übergangs-Bühne** (`morph_stage_visible()` = Tab Effekte oder Physik) bleibt nur dort, weil man dort die Wirkung der Einstellungen (Schatten, Glühen, Bewegungsunschärfe, Physik) sehen muss. Nur dann gehört auch die Gruppe „Übergang“ (Von/Nach, Kreis, Abspielen) dazu. Ohne Paket (`entries` leer) steht die Gruppe mit „Pakete herunterladen“ weiterhin in jedem Tab. `ensure_pair_loaded`/`render` laufen nur noch bei sichtbarer Bühne (spart CPU in den anderen Tabs).
- Die Einstellungen „Von/Nach/Kreis“ stehen nicht im Suchindex (nicht in `tab_*`-Funktionen), die Suche zeigt also nie auf eine versteckte Zeile.

### Prüfstand
**Nicht kompiliert und nicht getestet** (kein Rust in der Sitzung). Syntax mit tree-sitter-rust geprüft. Zuerst `cargo test` und `cargo build --release`. **Auf Windows prüfen:** (1) Tab Cursor: links das Cursor-Raster des aktiven Pakets. (2) Tab Pakete: Maus über eine Kachel, Vorschau links wechselt, „unter der Maus“; Maus weg: wieder das aktive Paket. (3) Tab Effekte/Physik: Übergangs-Bühne und Von/Nach wie bisher. (4) Fenster schmaler als 900 px: Vorschau steht über den Tabs.


## Vorschau bleibt stehen (Version 0.30.2)
- Wunsch: Beim Scrollen im Tab „Pakete“ soll die Vorschau links sichtbar bleiben.
- `ui.rs`, `CursorApp::ui`: Ab 900 px Breite steht der Kopf (`draw_page_top`: Update-Hinweis, Einführung, Kopfzeile) fest oben; darunter zwei Spalten mit **je einer eigenen `ScrollArea`** (`id_salt` „scroll-left“ / „scroll-right“, `auto_shrink([false, false])`). Schmaler als 900 px bleibt alles in einer gemeinsamen Spalte mit einer `ScrollArea` („scroll-page“).
- Vorher scrollte eine einzige `ScrollArea` die ganze Seite, deshalb wanderte die Vorschau mit.
- Nicht auf Windows gebaut. Auf Windows prüfen: (1) breites Fenster: rechts scrollen, Vorschau bleibt; (2) links scrollen (bei kleiner Fensterhöhe); (3) schmales Fenster (< 900 px): wie vorher; (4) Update-Banner/Einführung sind nicht mehr mit der Seite scrollbar (sie stehen im festen Kopf).

### Nach dem Update weitermorphen (ebenfalls 0.30.2)
- Vorher startete MORPHR nach einem Update ohne Live-Morph. Jetzt: Sobald das Setup gestartet ist (`InstallState::Started` in `draw_update_banner`), schreibt MORPHR, falls Live-Morph lief, den Merkzettel `%LOCALAPPDATA%\MORPHR\resume-live.txt` (Unix-Sekunden, `write_resume_marker`) und beendet den Live-Morph wie bisher.
- Beim nächsten Start liest `take_resume_marker` den Zettel und löscht ihn immer. Ist er höchstens 15 Minuten alt (`update::resume_marker_is_fresh`, getestet), wird `resume_live` gesetzt. Nach dem Laden des Pakets (`poll_zip_load`, nach `restore_selection`) startet `Deferred::Apply` den Live-Morph. Das Fenster bleibt dabei sichtbar (damit „Neu in MORPHR“ zu sehen ist). Beim unsichtbaren `--autostart`-Start wird der Zettel nur gelöscht (dort startet ohnehin alles).
- Ohne Live-Morph vor dem Update gibt es keinen Zettel, also auch keinen Auto-Start. Nicht auf Windows getestet; Annahme: Das Setup startet MORPHR nach dem Update wieder (wie bisher in der Meldung angekündigt).

### Suche im Tab „Pakete“ (Version 0.30.3)
- Suchfeld ganz oben im Tab (`CursorApp::pack_search`, nicht gespeichert). Es filtert (1) die Kacheln deiner Bibliothek nach Name, (2) die Download-Liste (Gruppen und Ordner der **geöffneten** Ansicht). Jedes eingegebene Wort muss im Namen vorkommen, Groß-/Kleinschreibung und Reihenfolge egal (`packdl::matches_query`, getestet). Esc oder „×“ leert das Feld.
- „Alle installieren“ und die Vorschau-Downloads beziehen sich nur auf die gefilterten Pakete (praktisch: suchen, dann „Alle installieren“).
- Nicht gefunden: Pakete in anderen, noch nicht geöffneten Ordnern (die Ordnerliste wird erst beim Öffnen geladen). Dafür zeigt die App „Keine Treffer … in dieser Ansicht“.
- Nicht auf Windows gebaut; Typprüfung unter Linux ohne neue Fehler.

### Eigene Ordner für Pakete (Version 0.30.3)
- Bibliothek `%LOCALAPPDATA%\MORPHR\packs\` darf jetzt **eine Ebene** Unterordner haben (`packs\<Ordner>\<Paket>.zip`). `PackInfo` hat das Feld `folder` (leer = Hauptordner). `packs.rs` neu: `list_folders`, `create_folder` (Name wird bereinigt, keine Doppelten), `delete_folder` (nur leere Ordner), `move_pack` (Vorschau-Datei `.thumbs` wandert mit, nie überschreiben: „Name (2)“, Namen bleiben in der ganzen Bibliothek eindeutig), `in_library` (Haupt- oder Unterordner). `import_pack`, `remove_pack` und `clean_orphans` kennen die Unterordner (ein Paket in einem Unterordner wird nicht noch einmal in den Hauptordner kopiert). 3 neue Tests.
- Tab „Pakete“ → Gruppe „Cursor-Pakete“: im Hauptordner ein Feld „Neuer Ordner …“ + „Ordner anlegen“, darunter Ordnerkarten („Öffnen“, bei 0 Paketen auch „Löschen“). Im Ordner: „Zurück“ + Pfad. Jede Paketkachel zeigt beim Darüberfahren links unten **„In Ordner“** → Leiste „… verschieben nach:“ mit „Hauptordner“ und allen Ordnern („Abbrechen“). Mit Suchbegriff werden alle Ordner durchsucht (Ordnerkarten ausgeblendet).
- **Das aktive Paket lässt sich nicht verschieben** (die ZIP ist unter Windows geöffnet, `ZipArchive<File>`; genau wie beim Entfernen). Erst ein anderes Paket aktivieren.
- Pro-App-Regeln und Profile verweisen weiter per **Namen** auf Pakete; die Ordner ändern daran nichts. Neue Downloads landen im Hauptordner.
- Nicht auf Windows gebaut; Typprüfung unter Linux ohne neue Fehler. Auf Windows prüfen: Ordner anlegen, Paket verschieben (inkl. Vorschau), Ordner öffnen/zurück, leeren Ordner löschen, aktives Paket verschieben (Meldung), Neustart (Pakete in Ordnern werden gefunden).

### Download-Fenster mit Ordner-Filtern
- „Pakete herunterladen“: Filter-Chips „Alle“ + ein Chip je Ordner direkt unter `CursorPacks` (Unterordner zählen zum obersten Ordner). Darunter Karten in zwei Spalten (schmal: eine). Die Ordnerkarten mit „Öffnen“/„Zurück“ sind entfallen.
- Die Listen werden beim Öffnen des Tabs von selbst geladen (`load_pack_catalog`, eine Anfrage pro Ordner, bleibt bis Programmende). Fehlschläge werden erst nach „Aktualisieren“ wiederholt. GitHub erlaubt ohne Anmeldung 60 Anfragen pro Stunde.
- Reine Logik in `packdl.rs`: `catalog`, `next_unloaded`, `top_folder` (Test `catalog_collects_all_folders`).
- Nicht kompiliert (keine Rust-Umgebung); auf Windows mit `cargo test` und `cargo build --release` prüfen.


## Animierte Paket-Vorschau (Version 0.31.0)
- Maus über einer Paketkachel: Die Vorschau links spielt die Animationen aller Cursor ab (Tempo = `anim_speed`). Ohne Hover Standbilder. Läuft unabhängig von der Einstellung für Dauer-Animationen. Download-Karten sind unverändert.
- `cursorfmt::animation`, `packs::fit_thumbs` (gemeinsamer Ausschnitt am Klickpunkt), `main.rs` `PackAnim`/`update_pack_anim`/`for_each_pack_cursor`. Volle Bildrate: Solange animiert wird, zeichnet die App dauernd neu (VSync) und blendet zwischen den Bildern über. Höchstens 240 Schritte je Cursor, nur ein Paket im Speicher, nicht in der `.thumbs`-Datei gespeichert.
- Nicht gebaut (`eframe` fehlte): auf Windows mit `cargo test` und `cargo build --release` prüfen.

## Übergangs-Vorschau mit voller Bildrate
- `CursorApp::render`: Bewegungs-/Animationsvorschau (vorher alle 33 ms) und Übergang (vorher 1/60 s) zeichnen jetzt mit `request_repaint()`, also im Takt des Monitors (VSync). Sparmodus unverändert (66 ms bzw. 1/60 s).
- Nicht kompiliert und nicht gemessen; auf Windows mit `cargo test` und `cargo build --release` prüfen.
