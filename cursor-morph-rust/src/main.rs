#![cfg_attr(windows, windows_subsystem = "windows")]

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::fs::File;
use std::io::{Read, Write};
#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::sync::Mutex;
#[cfg(windows)]
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use zip::ZipArchive;

mod anislim;
mod apprules;
mod comfort;
mod config;
mod cursorfmt;
mod effects;
mod fullscreen;
mod intro;
mod loading;
mod packdl;
mod packs;
mod settingsearch;
mod snow;
mod tray;
mod ui;
mod update;

use comfort::{Comfort, ComfortState, IdleMode};
use loading::{Loading, Progress};
use config::{default_hotkeys, Config, EcoMode, Hotkey, Profile, HOTKEY_COUNT};
use fullscreen::FullscreenMode;
use effects::{Fx, PhysState, Physics, Xf, OUT_H, OUT_W};
use tray::TrayCommand;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Cursor,
    Packs,
    Effects,
    Physics,
    Comfort,
    Profiles,
    Apps,
    Hotkeys,
    System,
    Performance,
}

/// Werte vor dem Wechsel durch eine Pro-App-Regel (dahin geht es beim Verlassen zurück).
#[derive(Clone)]
struct RuleBefore {
    profile: Profile,
    pack: Option<PathBuf>,
}

/// Eine gerade wirksame Pro-App-Regel.
struct ActiveRule {
    rule: apprules::Rule,
    before: RuleBefore,
    /// Profil, das die Regel eingestellt hat (nur wenn es sich vom vorherigen unterscheidet).
    applied_profile: Option<Profile>,
    /// Paket, das die Regel geladen hat (nur wenn es sich vom vorherigen unterscheidet).
    applied_pack: Option<PathBuf>,
}

/// Stand der Vorschau eines noch nicht heruntergeladenen Pakets.
enum OnlinePreview {
    Loading,
    Ready(Vec<PackThumbTex>),
    Failed(String),
}

/// Ein laufender Paket-Download.
struct PackDownload {
    name: String,
    done: Arc<std::sync::atomic::AtomicU64>,
    total: Option<u64>,
    rx: Receiver<Result<PathBuf, String>>,
}

/// Zustand, den Fenster-Thread und Overlay-Thread gemeinsam benutzen.
pub struct SharedState {
    pub fx: Mutex<Fx>,
    pub physics: Mutex<Physics>,
    pub hotkeys: Mutex<([Hotkey; HOTKEY_COUNT], bool)>,
    pub hotkey_gen: AtomicU32,
    pub hotkey_failed: AtomicU32,
    /// Animationsgeschwindigkeit der .ani-Dateien * 1000.
    pub anim_speed_milli: AtomicU32,
    pub paused: AtomicBool,
    pub blank_path: Mutex<Option<PathBuf>>,
    pub perf_render_us: AtomicU32,
    pub perf_fps_x10: AtomicU32,
    /// Der Prozess läuft mit UIAccess (Overlay liegt dann auch über Task-Manager & Co.).
    pub uiaccess: AtomicBool,
    /// Sicherer Desktop (UAC-Abfrage / Sperrbildschirm) ist aktiv; Overlay pausiert automatisch.
    pub desktop_blocked: AtomicBool,
    /// Vom Tray-Menü gewählte Befehle; der Fenster-Thread arbeitet sie ab.
    pub tray_queue: Mutex<Vec<TrayCommand>>,
    /// Live-Morph läuft (für das Tray-Menü, wird vom Fenster-Thread gepflegt).
    pub live_on: AtomicBool,
    /// Name des Profils, dessen Werte gerade genau eingestellt sind (leer = keins).
    pub active_profile: Mutex<String>,
    /// V-Sync: Bildrate = Bildwiederholrate des Monitors unter dem Mauszeiger.
    pub vsync: AtomicBool,
    /// Zuletzt erkannte Bildwiederholrate in Hz (0 = unbekannt); vom Overlay-Thread gepflegt.
    pub display_hz: AtomicU32,
    /// Gewählter Sparmodus (`EcoMode::index`).
    pub eco_mode: AtomicU8,
    /// Sparmodus ist gerade wirksam (vom Overlay-Thread gepflegt, auch im Modus „Automatisch“).
    pub eco_active: AtomicBool,
    /// Gewählter Vollbild-Modus (`FullscreenMode::index`).
    pub fullscreen_mode: AtomicU8,
    /// Ein Vollbild-Programm ist aktiv: Overlay pausiert, echter Cursor sichtbar (Overlay-Thread).
    pub fullscreen_hold: AtomicBool,
    /// Der Programm-Beobachter soll das aktive Programm abfragen (sonst schläft er).
    pub app_watch_on: AtomicBool,
    /// Zuletzt gemeldetes aktives Programm (Dateiname, klein geschrieben).
    pub app_foreground: Mutex<String>,
    /// Zählt hoch, wenn `app_foreground` neu gemeldet wurde.
    pub app_foreground_gen: AtomicU32,
}

impl Default for SharedState {
    fn default() -> Self {
        Self {
            fx: Mutex::new(Fx::recommended()),
            physics: Mutex::new(Physics::recommended()),
            hotkeys: Mutex::new((default_hotkeys(), true)),
            hotkey_gen: AtomicU32::new(0),
            hotkey_failed: AtomicU32::new(0),
            anim_speed_milli: AtomicU32::new(1000),
            paused: AtomicBool::new(false),
            blank_path: Mutex::new(None),
            perf_render_us: AtomicU32::new(0),
            perf_fps_x10: AtomicU32::new(0),
            uiaccess: AtomicBool::new(false),
            desktop_blocked: AtomicBool::new(false),
            tray_queue: Mutex::new(Vec::new()),
            live_on: AtomicBool::new(false),
            active_profile: Mutex::new(String::new()),
            vsync: AtomicBool::new(true),
            display_hz: AtomicU32::new(0),
            eco_mode: AtomicU8::new(0),
            eco_active: AtomicBool::new(false),
            fullscreen_mode: AtomicU8::new(FullscreenMode::default().index()),
            fullscreen_hold: AtomicBool::new(false),
            app_watch_on: AtomicBool::new(false),
            app_foreground: Mutex::new(String::new()),
            app_foreground_gen: AtomicU32::new(0),
        }
    }
}

const CANVAS_W: usize = 192;
const CANVAS_H: usize = 192;
const SDF_SCALE: usize = 1;
const SDF_W: usize = CANVAS_W / SDF_SCALE;
const SDF_H: usize = CANVAS_H / SDF_SCALE;
/// Versionsnummer der App (aus Cargo.toml; der Installer übernimmt sie von dort).
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const DEFAULT_LIVE_FPS: u32 = 120;
const DEFAULT_DURATION: f32 = 0.16;
fn reopen_event_name() -> String {
    let name = std::env::current_exe()
        .ok()
        .and_then(|path| {
            path.file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "MORPHR".to_owned());
    format!("Local\\MORPHR_{name}")
}

fn log_line(text: &str) {
    // Diagnosis log: %LOCALAPPDATA%\\MORPHR\\morphr.log
    let Some(base) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) else {
        return;
    };
    let dir = base.join("MORPHR");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("morphr.log");
    if std::fs::metadata(&path).map(|m| m.len() > 200_000).unwrap_or(false) {
        let _ = std::fs::remove_file(&path);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(file, "[{seconds}] {text}");
    }
}

fn run_registry(args: &[&str]) -> std::io::Result<std::process::ExitStatus> {
    let mut command = Command::new("reg.exe");
    command.args(args);
    command.stdout(std::process::Stdio::null());
    command.stderr(std::process::Stdio::null());
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    command.status()
}

/// Schreibt die Cursor-Pfade in die Registry; alle `reg.exe`-Aufrufe laufen gleichzeitig.
/// Bei einem Fehler wird der Name der ersten betroffenen Rolle zurückgegeben.
fn set_cursor_registry_values(values: &[(&'static str, String)]) -> Result<(), &'static str> {
    let mut children = Vec::with_capacity(values.len());
    for (role, path) in values {
        let mut command = Command::new("reg.exe");
        command.args([
            "add",
            r"HKCU\Control Panel\Cursors",
            "/v",
            role,
            "/t",
            "REG_EXPAND_SZ",
            "/d",
            path,
            "/f",
        ]);
        command.stdout(std::process::Stdio::null());
        command.stderr(std::process::Stdio::null());
        #[cfg(windows)]
        command.creation_flags(0x08000000);
        match command.spawn() {
            Ok(child) => children.push((*role, child)),
            Err(_) => {
                for (_, mut child) in children {
                    let _ = child.wait();
                }
                return Err(role);
            }
        }
    }
    let mut failed: Option<&'static str> = None;
    for (role, mut child) in children {
        let ok = matches!(child.wait(), Ok(status) if status.success());
        if !ok && failed.is_none() {
            failed = Some(role);
        }
    }
    failed.map_or(Ok(()), Err)
}

#[cfg(windows)]
fn restore_saved_cursor_settings(backup: &Path) -> bool {
    let backup_text = backup.to_string_lossy().into_owned();
    let imported =
        matches!(run_registry(&["import", &backup_text]), Ok(status) if status.success());
    let refreshed = unsafe { SystemParametersInfoW(0x0057, 0, std::ptr::null_mut(), 0) } != 0;
    if refreshed {
        ensure_cursor_visible();
    }
    imported && refreshed
}

#[cfg(windows)]
fn ensure_cursor_visible() {
    unsafe {
        for _ in 0..32 {
            let mut info = CursorInfo {
                cb_size: std::mem::size_of::<CursorInfo>() as u32,
                flags: 0,
                cursor: std::ptr::null_mut(),
                position: Point { x: 0, y: 0 },
            };
            if GetCursorInfo(&mut info) == 0 || info.flags & 1 != 0 {
                return;
            }
            ShowCursor(1);
        }
    }
}
#[cfg(windows)]
fn blank_system_cursors(blank_path: &Path) -> bool {
    let wide: Vec<u16> = blank_path
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    let mask = BLANK_ROLE_MASK.load(Ordering::Relaxed);
    for (role_index, role) in CURSOR_ROLES.iter().copied().enumerate() {
        // Rollen, die das Pack nicht enthält, behalten den normalen Windows-Cursor.
        if mask & (1 << role_index) == 0 {
            continue;
        }
        let Some(resource) = system_cursor_resource(role) else {
            continue;
        };
        let blank = unsafe { LoadCursorFromFileW(wide.as_ptr()) };
        if blank.is_null() || unsafe { SetSystemCursor(blank, resource) } == 0 {
            if !blank.is_null() {
                unsafe { DestroyCursor(blank) };
            }
            unsafe { SystemParametersInfoW(0x0057, 0, std::ptr::null_mut(), 0) };
            log_line(&format!("Systemcursor {role} konnte nicht ersetzt werden."));
            return false;
        }
    }
    true
}

#[cfg(windows)]
#[repr(C)]
struct Msg {
    window: *mut c_void,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    point: Point,
    private: u32,
}

#[cfg(windows)]
unsafe fn pump_thread_messages(hotkeys: &mut Vec<u32>) {
    // A thread that owns a window must process its message queue.
    let mut msg: Msg = std::mem::zeroed();
    while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, 1) != 0 {
        if msg.message == 0x0312 {
            // WM_HOTKEY
            hotkeys.push(msg.wparam as u32);
            continue;
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}

const CURSOR_ROLES: [&str; 17] = [
    "Arrow",
    "Hand",
    "IBeam",
    "Help",
    "AppStarting",
    "Wait",
    "Crosshair",
    "NWPen",
    "No",
    "SizeNS",
    "SizeWE",
    "SizeNWSE",
    "SizeNESW",
    "SizeAll",
    "UpArrow",
    "Pin",
    "Person",
];

fn system_cursor_resource(role: &str) -> Option<u32> {
    Some(match role {
        "Arrow" => 32512,
        "IBeam" => 32513,
        "Wait" => 32514,
        "Crosshair" => 32515,
        "UpArrow" => 32516,
        "NWPen" => 32631,
        "SizeNWSE" => 32642,
        "SizeNESW" => 32643,
        "SizeWE" => 32644,
        "SizeNS" => 32645,
        "SizeAll" => 32646,
        "No" => 32648,
        "Hand" => 32649,
        "AppStarting" => 32650,
        "Help" => 32651,
        "Pin" => 32671,
        "Person" => 32672,
        _ => return None,
    })
}

use cursorfmt::RawFrame;

#[derive(Clone)]
struct PreparedFrame {
    compressed_rgba: Vec<u8>,
    compressed_sdf: Vec<u8>,
    width: usize,
    height: usize,
    hot_x: usize,
    hot_y: usize,
    // Half-pixel signed distance values, compressed as bytes.
    bounds: (usize, usize, usize, usize),
    /// Deepest point inside the shape in pixels (used to let shapes flow in/out).
    depth: f32,
    /// Typical fill colour and outline colour, used to paint the flowing blob.
    body: [f32; 3],
    edge: [f32; 3],
}

/// Everything the morph needs to know about one side of a transition.
#[derive(Clone, Copy)]
struct SideInfo {
    depth: f32,
    body: [f32; 3],
    edge: [f32; 3],
    bounds: (usize, usize, usize, usize),
}

#[derive(Default)]
struct DecodedFrame {
    key: Option<(usize, usize)>,
    rgba: Vec<u8>,
    sdf: Vec<i8>,
}

#[derive(Clone)]
struct CursorAsset {
    frames: Vec<PreparedFrame>,
    fps: f32,
}

#[derive(Clone)]
struct CursorEntry {
    zip_index: usize,
    name: String,
    system_role: Option<&'static str>,
}

struct SystemCursorHandle {
    zip_index: usize,
    handle: *mut c_void,
    shape: Option<CursorShape>,
}

#[derive(Clone)]
struct CursorShape {
    width: i32,
    height: i32,
    mask: Vec<u8>,
}

#[cfg(windows)]
struct BackgroundRunner {
    reopen_event: *mut c_void,
    _tray: Option<TrayRunner>,
    repaint_worker: Option<JoinHandle<()>>,
    stop_worker: Arc<AtomicBool>,
    live_active: Arc<AtomicBool>,
    overlay_ready: bool,
    live_engine: Arc<Mutex<Option<LiveEngine>>>,
    live_fps: Arc<AtomicU32>,
    live_duration_ms: Arc<AtomicU32>,
    pending_blank: Arc<Mutex<Option<PathBuf>>>,
}

#[cfg(windows)]
struct TrayRunner {
    window: *mut c_void,
    icon: *mut c_void,
}

#[cfg(windows)]
impl Drop for TrayRunner {
    fn drop(&mut self) {
        unsafe {
            let mut data = NotifyIconDataW::new(self.window, self.icon);
            Shell_NotifyIconW(2, &mut data);
            DestroyIcon(self.icon);
            DestroyWindow(self.window);
        }
    }
}

#[cfg(windows)]
impl Drop for BackgroundRunner {
    fn drop(&mut self) {
        self.stop_worker.store(true, Ordering::Relaxed);
        if let Some(worker) = self.repaint_worker.take() {
            let _ = worker.join();
        }
        unsafe {
            CloseHandle(self.reopen_event);
        }
    }
}

#[cfg(windows)]
impl TrayRunner {
    unsafe fn create(reopen_event: *mut c_void) -> Option<Self> {
        let class_name: Vec<u16> = "MORPHRTrayHost\0".encode_utf16().collect();
        let instance = GetModuleHandleW(std::ptr::null());
        let class = WindowClassExW {
            size: std::mem::size_of::<WindowClassExW>() as u32,
            style: 0,
            procedure: Some(morphr_tray_window_proc),
            class_extra: 0,
            window_extra: 0,
            instance,
            icon: std::ptr::null_mut(),
            cursor: std::ptr::null_mut(),
            background: std::ptr::null_mut(),
            menu_name: std::ptr::null(),
            class_name: class_name.as_ptr(),
            icon_small: std::ptr::null_mut(),
        };
        if RegisterClassExW(&class) == 0 {
            return None;
        }
        let window = CreateWindowExW(
            0x00000080,
            class_name.as_ptr(),
            class_name.as_ptr(),
            0x80000000,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null_mut(),
        );
        if window.is_null() {
            return None;
        }
        SetWindowLongPtrW(window, -21, reopen_event as isize);
        // Symbol in exakt der Größe des Infobereichs (SM_CXSMICON), kantengeglättet.
        let icon = create_hicon(GetSystemMetrics(49).max(16) as usize);
        if icon.is_null() {
            DestroyWindow(window);
            return None;
        }
        let mut data = NotifyIconDataW::new(window, icon);
        if Shell_NotifyIconW(0, &mut data) == 0 {
            DestroyIcon(icon);
            DestroyWindow(window);
            return None;
        }
        Some(Self { window, icon })
    }
}

#[cfg(windows)]
unsafe extern "system" fn morphr_tray_window_proc(
    window: *mut c_void,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if message == 0x8007 && lparam == 0x0205 {
        // WM_RBUTTONUP auf dem Symbol: Kontextmenü.
        tray::on_right_click(window);
        return 0;
    }
    if message == 0x8007 && (lparam == 0x0202 || lparam == 0x0203) {
        let event = GetWindowLongPtrW(window, -21) as *mut c_void;
        if !event.is_null() {
            SetEvent(event);
        }
        return 0;
    }
    DefWindowProcW(window, message, wparam, lparam)
}

#[cfg(windows)]
#[repr(C)]
struct WindowClassExW {
    size: u32,
    style: u32,
    procedure: Option<unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> isize>,
    class_extra: i32,
    window_extra: i32,
    instance: *mut c_void,
    icon: *mut c_void,
    cursor: *mut c_void,
    background: *mut c_void,
    menu_name: *const u16,
    class_name: *const u16,
    icon_small: *mut c_void,
}

#[cfg(windows)]
#[repr(C)]
struct NotifyIconDataW {
    size: u32,
    window: *mut c_void,
    id: u32,
    flags: u32,
    callback_message: u32,
    icon: *mut c_void,
    tip: [u16; 128],
    state: u32,
    state_mask: u32,
    info: [u16; 256],
    timeout_or_version: u32,
    info_title: [u16; 64],
    info_flags: u32,
    guid: [u8; 16],
    balloon_icon: *mut c_void,
}

#[cfg(windows)]
impl NotifyIconDataW {
    fn new(window: *mut c_void, icon: *mut c_void) -> Self {
        let mut data: Self = unsafe { std::mem::zeroed() };
        data.size = std::mem::size_of::<Self>() as u32;
        data.window = window;
        data.id = 1;
        data.flags = 1 | 2 | 4;
        data.callback_message = 0x8007;
        data.icon = icon;
        let tip: Vec<u16> = format!("MORPHR {APP_VERSION} – Cursor-Morph aktiv\0")
            .encode_utf16()
            .collect();
        let n = tip.len().min(data.tip.len());
        data.tip[..n].copy_from_slice(&tip[..n]);
        data
    }
}

#[derive(Clone)]
struct ShapeSnapshot {
    rgba: Vec<u8>,
    sdf: Vec<i8>,
    info: SideInfo,
}

struct LiveTransition {
    source: usize,
    target: usize,
    started: Instant,
    clock_start: f32,
    /// Uhrzeit, zu der der Quellcursor seine Animation begonnen hat (läuft während des Übergangs weiter).
    source_start: f32,
    source_snapshot: Option<Arc<ShapeSnapshot>>,
}

/// Platzhalter für Cursorrollen, die das Pack nicht enthält: Windows zeigt dort den normalen Cursor.
const NATIVE_CURSOR: usize = usize::MAX;

/// Bit pro Eintrag von `CURSOR_ROLES`: Rolle wird vom Pack ersetzt (nur diese werden transparent).
static BLANK_ROLE_MASK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

#[derive(Clone)]
struct LiveCursorMatcher {
    zip_index: usize,
    handle: usize,
    shape: Option<CursorShape>,
}

struct LiveEngine {
    entries: Vec<CursorEntry>,
    assets: Arc<HashMap<usize, CursorAsset>>,
    system_handles: Vec<LiveCursorMatcher>,
    cursor_match_cache: HashMap<usize, Option<usize>>,
    source_frame: DecodedFrame,
    source_next_frame: DecodedFrame,
    target_frame: DecodedFrame,
    target_next_frame: DecodedFrame,
    live_transition: Option<LiveTransition>,
    /// Animationsuhr (läuft mit der eingestellten ANI-Geschwindigkeit).
    clock: f32,
    epoch_clock: f32,
    last_tick: Instant,
    last_system_cursor: Option<usize>,
    current_shape: Option<Arc<ShapeSnapshot>>,
    last_error: Option<String>,
    /// Cursor id whose single static frame is already on screen (no re-render needed).
    static_drawn: Option<usize>,
    /// Wahr, solange der normale Windows-Cursor sichtbar ist (Rolle fehlt im Pack): Overlay aus.
    native: bool,
    /// Der Zeiger ist ausgeblendet (Windows blendet ihn beim Tippen aus, Spiele und Videos tun es
    /// auch). Das Overlay-Fenster bleibt dann unverändert stehen und zeigt nur ein leeres Bild.
    pointer_hidden: bool,
}

impl LiveEngine {
    fn new(
        entries: Vec<CursorEntry>,
        assets: Arc<HashMap<usize, CursorAsset>>,
        system_handles: Vec<LiveCursorMatcher>,
    ) -> Self {
        Self {
            entries,
            assets,
            system_handles,
            cursor_match_cache: HashMap::new(),
            source_frame: DecodedFrame::default(),
            source_next_frame: DecodedFrame::default(),
            target_frame: DecodedFrame::default(),
            target_next_frame: DecodedFrame::default(),
            live_transition: None,
            clock: 0.0,
            epoch_clock: 0.0,
            last_tick: Instant::now(),
            last_system_cursor: None,
            current_shape: None,
            last_error: None,
            static_drawn: None,
            native: false,
            pointer_hidden: false,
        }
    }

    /// Gibt die entpackten Zwischenbilder frei (Sparmodus, wenn ein ruhender Cursor schon gezeichnet ist).
    fn trim_memory(&mut self) {
        if self.live_transition.is_none() && self.static_drawn.is_some() {
            self.source_frame = DecodedFrame::default();
            self.source_next_frame = DecodedFrame::default();
            self.target_frame = DecodedFrame::default();
            self.target_next_frame = DecodedFrame::default();
        }
    }

    /// Returns the new cursor position and, when the picture changed, its pixels.
    /// `None` pixels means: the picture on screen is still correct.
    fn tick(
        &mut self,
        duration: f32,
        speed: f32,
        ease: effects::Ease,
    ) -> Option<(Option<Arc<ShapeSnapshot>>, Point)> {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f32().min(0.25);
        self.last_tick = now;
        self.clock += dt * speed.clamp(0.05, 8.0);
        let mut info = CursorInfo {
            cb_size: std::mem::size_of::<CursorInfo>() as u32,
            flags: 0,
            cursor: std::ptr::null_mut(),
            position: Point { x: 0, y: 0 },
        };
        if unsafe { GetCursorInfo(&mut info) } == 0 {
            self.last_error = Some("GetCursorInfo ist fehlgeschlagen".to_owned());
            return None;
        }
        // Versteckt eine Anwendung den Zeiger (Spiele, „Zeiger beim Tippen ausblenden“), ruht das Overlay.
        let hidden = info.flags & 1 == 0 || info.cursor.is_null();
        if hidden {
            // Nichts umschalten: Der Zustand (Cursorform, Übergang) bleibt erhalten, der
            // Overlay-Thread leert nur das Bild. Das Fenster selbst wird NICHT versteckt, denn
            // jede Fensteränderung unter dem Zeiger lässt Windows den ausgeblendeten Zeiger
            // sofort wieder einblenden (Flackern bei jedem Tastendruck).
            self.pointer_hidden = true;
            return Some((None, info.position));
        }
        if self.pointer_hidden {
            // Zeiger ist wieder da: das (geleerte) Overlay neu zeichnen.
            self.pointer_hidden = false;
            self.static_drawn = None;
        }
        let current = {
            self.system_handles
            .iter()
            .find(|handle| handle.handle == info.cursor as usize)
            .map(|handle| handle.zip_index)
            .or_else(|| {
                let key = info.cursor as usize;
                if let Some(cached) = self.cursor_match_cache.get(&key) {
                    return *cached;
                }
                let shape = unsafe { cursor_shape(info.cursor) };
                // Ein sichtbarer Cursor, den das Pack nicht kennt (eigener Cursor eines Programms):
                // dann den normalen Cursor zeigen, statt den letzten Pack-Cursor stehen zu lassen.
                let looks_visible = shape
                    .as_ref()
                    .is_some_and(|shape| shape.mask.iter().any(|&value| value != 0));
                let matched = shape.and_then(|shape| {
                    self.system_handles
                        .iter()
                        .filter_map(|known| {
                            known.shape.as_ref().map(|known_shape| {
                                (known.zip_index, shape_similarity(&shape, known_shape))
                            })
                        })
                        .filter(|(_, score)| *score >= 0.88)
                        .max_by(|left, right| left.1.total_cmp(&right.1))
                        .map(|(zip_index, _)| zip_index)
                });
                // Programme, die ständig neue Cursor-Handles erzeugen, sollen den Speicher nicht füllen.
                let matched = matched.or(if looks_visible { Some(NATIVE_CURSOR) } else { None });
                if self.cursor_match_cache.len() >= 256 {
                    self.cursor_match_cache.clear();
                }
                self.cursor_match_cache.insert(key, matched);
                matched
            })
        };

        if current == Some(NATIVE_CURSOR) {
            // Die Rolle fehlt im Pack: der normale Windows-Cursor ist sichtbar, das Overlay ruht.
            if !self.native {
                self.native = true;
                self.live_transition = None;
                self.last_system_cursor = None;
                self.current_shape = None;
                self.static_drawn = None;
            }
            return Some((None, info.position));
        }
        if self.native && current.is_some() {
            self.native = false;
            self.epoch_clock = self.clock;
        }
        if let Some(target) = current {
            if self.last_system_cursor != Some(target) {
                if let Some(transition) = self.live_transition.as_mut() {
                    transition.source = transition.target;
                    transition.source_snapshot = self.current_shape.clone();
                    transition.source_start = self.clock;
                    transition.target = target;
                    transition.started = Instant::now();
                    transition.clock_start = self.clock;
                } else if let Some(previous) = self.last_system_cursor {
                    self.live_transition = Some(LiveTransition {
                        source: previous,
                        target,
                        started: Instant::now(),
                        clock_start: self.clock,
                        source_start: self.epoch_clock,
                        source_snapshot: self.current_shape.clone(),
                    });
                } else {
                    self.epoch_clock = self.clock;
                }
                self.static_drawn = None;
                self.last_system_cursor = Some(target);
            }
        }

        let display_target = match self.last_system_cursor.or_else(|| {
            self.entries
                .iter()
                .find(|entry| entry.system_role == Some("Arrow"))
                .map(|entry| entry.zip_index)
        }) {
            Some(value) => value,
            None => {
                // Kein Pfeil im Pack: normaler Windows-Cursor statt nichts.
                self.native = true;
                return Some((None, info.position));
            }
        };
        // A single-frame cursor with no running transition looks the same every frame:
        // render it once and then only move the overlay. This removes nearly all CPU
        // load while the pointer sits on a normal arrow/hand.
        let is_static = self.live_transition.is_none()
            && self
                .assets
                .get(&display_target)
                .is_some_and(|asset| asset.frames.len() == 1);
        if is_static && self.static_drawn == Some(display_target) {
            return Some((None, info.position));
        }
        let (source_id, target_id, started, source_started, source_snapshot, progress) = if let Some(
            transition,
        ) =
            self.live_transition.as_ref()
        {
            let progress = (transition.started.elapsed().as_secs_f32() / duration.clamp(0.03, 5.0))
                .clamp(0.0, 1.0);
            (
                transition.source,
                transition.target,
                transition.clock_start,
                transition.source_start,
                transition.source_snapshot.clone(),
                progress,
            )
        } else {
            (display_target, display_target, self.epoch_clock, self.epoch_clock, None, 1.0)
        };
        let target_elapsed = (self.clock - started).max(0.0);
        let source_elapsed = (self.clock - source_started).max(0.0);
        let rendered = render_cursor_frame(
            &self.assets,
            source_id,
            target_id,
            &mut self.source_frame,
            &mut self.source_next_frame,
            &mut self.target_frame,
            &mut self.target_next_frame,
            source_elapsed,
            target_elapsed,
            ease,
            progress,
            source_snapshot.as_deref(),
        );
        let result = match rendered {
            Ok(value) => value,
            Err(error) => {
                self.last_error = Some(error);
                return None;
            }
        };
        let shape = Arc::new(result.shape);
        self.current_shape = Some(Arc::clone(&shape));
        self.static_drawn = if is_static { Some(display_target) } else { None };
        if progress >= 1.0 {
            if let Some(transition) = self.live_transition.take() {
                self.epoch_clock = transition.clock_start;
            }
        }
        Some((Some(shape), info.position))
    }
}

struct RenderedCursor {
    /// Fertiges Bild (`rgba`), Randabstandsfeld und Infos; wird ohne Kopie weitergereicht.
    shape: ShapeSnapshot,
}

struct LayeredOverlay {
    window: *mut c_void,
    memory_dc: *mut c_void,
    bitmap: *mut c_void,
    old_bitmap: *mut c_void,
    pixels: *mut u8,
    visible: bool,
    failed_logged: bool,
    topmost_logged: bool,
    last_point: Option<(i32, i32)>,
    last_raise: Instant,
    /// Mindestabstand zwischen zwei „Ganz nach oben“-Aufrufen (Sparmodus: länger).
    raise_ms: u64,
    /// `UpdateLayeredWindowIndirect` mit Änderungsbereich funktioniert (sonst klassischer Aufruf).
    indirect_ok: bool,
}

/// Ergebnis des Hintergrund-Ladens eines Cursor-ZIPs.
type ZipLoaded = Result<(ZipArchive<File>, Vec<CursorEntry>), String>;

/// Hintergrund-Lader für die zwei Cursor der Vorschau.
struct PairLoader {
    task: u32,
    pair: (usize, usize),
    receiver: Receiver<Result<Vec<(usize, CursorAsset)>, String>>,
}

/// Arbeit, die den Fenster-Thread blockiert und deshalb erst nach einem gezeichneten
/// Ladebildschirm läuft.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Deferred {
    Apply,
    Restore,
}

/// Ein Vorschaubild eines Cursors im Paket samt Beschriftung.
#[derive(Clone)]
struct PackThumbTex {
    texture: TextureHandle,
    label: String,
}

/// Die Animation eines Cursors für die Hover-Vorschau.
struct PackAnimTex {
    frames: Vec<TextureHandle>,
    /// Abspielschritte: (Index in `frames`, Ende des Schritts in Sekunden seit Beginn).
    steps: Vec<(usize, f32)>,
}

impl PackAnimTex {
    /// Bild zur Zeit `time`; bei Animationen dazu das folgende Bild und der Anteil (0 bis 1),
    /// zu dem schon dorthin übergeblendet ist (`None` = Standbild).
    fn at(&self, time: f32) -> Option<(&TextureHandle, Option<(&TextureHandle, f32)>)> {
        let total = self.steps.last()?.1;
        if self.frames.len() < 2 || total <= 0.0 {
            return Some((self.frames.get(self.steps[0].0)?, None));
        }
        let t = time.rem_euclid(total);
        let at = self.steps.iter().position(|(_, end)| *end > t).unwrap_or(self.steps.len() - 1);
        let (index, end) = self.steps[at];
        let start = if at == 0 { 0.0 } else { self.steps[at - 1].1 };
        let next = self.steps[(at + 1) % self.steps.len()].0;
        let mix = ((t - start) / (end - start).max(f32::EPSILON)).clamp(0.0, 1.0);
        Some((self.frames.get(index)?, Some((self.frames.get(next)?, mix))))
    }
}

/// Animationen des Pakets unter der Maus. Es bleibt immer nur eines im Speicher.
struct PackAnim {
    path: PathBuf,
    /// Gleiche Reihenfolge wie die Vorschaubilder in `pack_thumbs`.
    cursors: Vec<PackAnimTex>,
    /// Liefert die Cursor nacheinander; wird er verworfen, hört der Lade-Thread auf.
    receiver: Option<Receiver<(Vec<packs::Thumb>, Vec<(usize, f32)>)>>,
    /// Zeitpunkt (egui), seit dem die Maus darüber ist; `None` = gerade nicht.
    since: Option<f64>,
}

struct CursorApp {
    archive: Option<ZipArchive<File>>,
    zip_path: Option<PathBuf>,
    asset_loader: Option<Receiver<Result<HashMap<usize, CursorAsset>, String>>>,
    /// Ladevorgänge für den Ladebildschirm und die Hintergrund-Lader.
    loading: Loading,
    loading_screen: bool,
    ui_animations: bool,
    /// Dauer-Animationen im offenen Fenster erlaubt (Standard aus).
    ui_ambient: bool,
    /// Schneefall im Fensterhintergrund: Schalter, Menge, Tempo und der Zustand der Flocken.
    snow_on: bool,
    snow_amount: f32,
    snow_speed: f32,
    snow: snow::Snow,
    /// Das Fenster ist sichtbar und im Vordergrund (nicht minimiert, nicht im Hintergrund).
    ui_attentive: bool,
    /// Zähler für „Fenster-Bilder pro Sekunde“ (Leistung-Tab).
    ui_frames: u32,
    ui_frame_since: Instant,
    ui_fps: f32,
    /// Beim Start nach einer neueren Version auf GitHub suchen.
    update_check: bool,
    /// Letzte Version, für die Rundgang/Neuheiten gezeigt wurden.
    intro_seen: String,
    /// Aktuelle Einführung (Rundgang oder Neuheiten) oder aus.
    intro: intro::Mode,
    /// Pro-App-Regeln: Schalter (Standard aus), Regeln, wirksame Regel und Hilfsdaten.
    app_rules_enabled: bool,
    app_rules: Vec<apprules::Rule>,
    app_rule_active: Option<ActiveRule>,
    /// Zuletzt gemeldetes fremdes Programm (MORPHR selbst zählt nicht).
    app_fg: String,
    app_fg_seen_gen: u32,
    app_recent: Vec<String>,
    app_rule_input: String,
    app_rules_message: String,
    app_watcher_started: bool,
    own_exe: String,
    /// Ergebnis der Versionsprüfung (wird im Hintergrund gefüllt).
    update: update::Shared,
    /// Fortschritt der Update-Installation (Download, Start des Setups).
    update_install: update::InstallShared,
    /// Meldung „Neue Version“ für diese Sitzung ausgeblendet.
    update_dismissed: bool,
    /// Das Setup wurde gestartet: Live-Morph ist beendet (echte Cursor zurück).
    update_handled: bool,
    loading_delay_ms: f32,
    zip_loader: Option<(u32, Receiver<(PathBuf, ZipLoaded)>)>,
    /// Einstellungen, die nach dem Laden des Packs beim Start wieder angewendet werden.
    startup_config: Option<Config>,
    pair_loader: Option<PairLoader>,
    asset_task: Option<u32>,
    /// Arbeit, die erst im nächsten Bild läuft, damit der Ladebildschirm vorher gezeichnet wird.
    deferred: Option<Deferred>,
    deferred_task: Option<u32>,
    deferred_ready: bool,
    entries: Vec<CursorEntry>,
    assets: Arc<HashMap<usize, CursorAsset>>,
    source_frame: DecodedFrame,
    source_next_frame: DecodedFrame,
    target_frame: DecodedFrame,
    target_next_frame: DecodedFrame,
    source: usize,
    target: usize,
    attempted_pair: Option<(usize, usize)>,
    duration: f32,
    playing_since: Option<Instant>,
    status: String,
    texture: Option<TextureHandle>,
    texture_dirty: bool,
    last_progress: f32,
    process_memory: Option<(usize, usize)>,
    last_memory_poll: Instant,
    live_enabled: bool,
    system_handles: Vec<SystemCursorHandle>,
    live_fps: u32,
    vsync: bool,
    eco: EcoMode,
    fullscreen_mode: FullscreenMode,
    watchdog_enabled: bool,
    watchdog: Option<std::process::Child>,
    backup_file: Option<std::path::PathBuf>,
    current_shape: Option<ShapeSnapshot>,
    blank_cursor_marker: Option<PathBuf>,
    blank_path: Option<PathBuf>,
    shared: Arc<SharedState>,
    tab: Tab,
    anim_speed: f32,
    loop_preview: bool,
    reverse: bool,
    loop_at: Option<Instant>,
    preview_base: Vec<u8>,
    preview_key: Option<(Fx, i32)>,
    preview_velocity: (f32, f32),
    preview_phys: PhysState,
    preview_xf: Xf,
    last_preview_tick: Instant,
    idle_clock: Instant,
    perf_hist: std::collections::VecDeque<f32>,
    last_perf_sample: Instant,
    cpu_percent: f32,
    last_cpu: Option<(u64, Instant)>,
    autostart: bool,
    last_saved: String,
    last_save_check: Instant,
    want_open_zip: bool,
    /// Cursor-Pakete (Bibliothek), Vorschaubilder und Zustand des Pakete-Tabs.
    packs: Vec<packs::PackInfo>,
    packs_loaded: bool,
    pack_thumbs: HashMap<PathBuf, Vec<PackThumbTex>>,
    /// Paket, über dessen Kachel die Maus im letzten Bild war (die Vorschau zeigt dann dieses).
    pack_hover: Option<PathBuf>,
    pack_anim: Option<PackAnim>,
    /// Text im Suchfeld der Einstellungen (leer = normale Tab-Ansicht).
    settings_search: String,
    /// Eingabe, zu der `settings_results` berechnet wurde (so wird nur bei Änderung neu gesucht).
    settings_search_done: String,
    settings_results: settingsearch::Results,
    pack_thumb_rx: Option<Receiver<(PathBuf, Vec<packs::Thumb>)>>,
    pack_add: Option<(u32, Receiver<Vec<Result<PathBuf, String>>>)>,
    /// Inhalt der GitHub-Ordner unter `CursorPacks`. Schlüssel = Pfad relativ zu `CursorPacks`
    /// (`""` = oberste Ebene, `"Spiele"` = Unterordner). Die Ordner werden nacheinander geladen.
    pack_listings: HashMap<String, packdl::Listing>,
    /// Gewählter Filter im Bereich „Pakete herunterladen“: Ordnername, `""` = „Alle“.
    pack_filter: String,
    /// Wurde die oberste Ebene schon von GitHub gelesen? (Vorher gibt es nur den eingebauten Eintrag.)
    pack_root_fetched: bool,
    /// Ordner, deren Abfrage fehlschlug (erst „Aktualisieren“ versucht es erneut).
    pack_failed: std::collections::HashSet<String>,
    /// Läuft gerade eine Ordnerabfrage? (Ordnerpfad, Antwort)
    pack_listing: Option<(String, Receiver<Result<packdl::Listing, String>>)>,
    /// „Alle installieren“: noch wartende Pakete und Zwischenstand.
    pack_queue: std::collections::VecDeque<packdl::OnlinePack>,
    pack_queue_total: usize,
    pack_queue_ok: usize,
    pack_queue_failed: Vec<String>,
    /// Läuft gerade ein Paket-Download?
    pack_dl: Option<PackDownload>,
    /// Vorschauen noch nicht heruntergeladener Pakete. Schlüssel = Adresse der kleinsten Fassung.
    /// Nur im Speicher: das kleine ZIP dafür wird nach dem Erzeugen sofort wieder gelöscht.
    online_previews: HashMap<String, OnlinePreview>,
    /// Läuft gerade das Laden einer Online-Vorschau? (Adresse, Ergebnis)
    online_preview_job: Option<(String, Receiver<Result<Vec<packs::Thumb>, String>>)>,
    /// Vorschauen, die der Nutzer per Klick angefordert hat (große Dateien laden nicht von selbst).
    online_preview_asked: HashSet<String>,
    /// Gewählte Qualität je Paket (Schlüssel = Name in Kleinbuchstaben).
    pack_quality: HashMap<String, u32>,
    /// Zuletzt gewählte Qualität (Vorauswahl für andere Pakete und für „Alle installieren“).
    quality_pref: u32,
    pack_message: String,
    pack_remove_armed: Option<PathBuf>,
    /// Suchfeld im Tab „Pakete“ (filtert Bibliothek und Download-Liste).
    pack_search: String,
    /// Geöffneter Ordner der Bibliothek (leer = Hauptordner).
    pack_folder: String,
    /// Unterordner der Bibliothek.
    pack_folders: Vec<String>,
    /// Eingabefeld „Neuer Ordner“.
    pack_new_folder: String,
    /// Paket, das gerade in einen Ordner verschoben werden soll.
    pack_moving: Option<PathBuf>,
    want_add_packs: bool,
    /// Beim Paketwechsel lief Live-Morph: nach dem Laden neu anwenden.
    reapply_live_after_zip: bool,
    /// Nach einem Update: Live-Morph war vorher an und soll nach dem Laden des Pakets wieder starten.
    resume_live: bool,
    /// Export/Import von Profilen (Dialoge laufen nach dem Zeichnen, wie beim ZIP-Dialog).
    want_import_profiles: bool,
    want_export_all_profiles: bool,
    want_export_profile: Option<(String, Profile)>,
    zip_text: String,
    saved_source: String,
    saved_target: String,
    /// Mitgelieferte und gespeicherte Profile (Name, Werte, mitgeliefert?).
    profiles: Vec<(String, Profile, bool)>,
    profiles_loaded: bool,
    profile_name_input: String,
    profile_message: String,
    last_active_check: Instant,
    #[cfg(windows)]
    background: Option<BackgroundRunner>,
}

impl Default for CursorApp {
    fn default() -> Self {
        Self {
            archive: None,
            zip_path: None,
            asset_loader: None,
            loading: Loading::default(),
            loading_screen: true,
            ui_animations: true,
            ui_ambient: false,
            snow_on: true,
            snow_amount: snow::DEFAULT_AMOUNT,
            snow_speed: snow::DEFAULT_SPEED,
            snow: snow::Snow::new(snow::DEFAULT_AMOUNT as usize),
            ui_attentive: true,
            ui_frames: 0,
            ui_frame_since: Instant::now(),
            ui_fps: 0.0,
            update_check: true,
            intro_seen: String::new(),
            intro: intro::Mode::Off,
            app_rules_enabled: false,
            app_rules: Vec::new(),
            app_rule_active: None,
            app_fg: String::new(),
            app_fg_seen_gen: 0,
            app_recent: Vec::new(),
            app_rule_input: String::new(),
            app_rules_message: String::new(),
            app_watcher_started: false,
            own_exe: std::env::current_exe()
                .ok()
                .and_then(|path| path.file_name().map(|n| n.to_string_lossy().to_lowercase()))
                .unwrap_or_default(),
            update: update::new_shared(),
            update_install: update::new_install_shared(),
            update_dismissed: false,
            update_handled: false,
            loading_delay_ms: 150.0,
            zip_loader: None,
            startup_config: None,
            pair_loader: None,
            asset_task: None,
            deferred: None,
            deferred_task: None,
            deferred_ready: false,
            entries: Vec::new(),
            assets: Arc::new(HashMap::new()),
            source_frame: DecodedFrame::default(),
            source_next_frame: DecodedFrame::default(),
            target_frame: DecodedFrame::default(),
            target_next_frame: DecodedFrame::default(),
            source: 0,
            target: 0,
            attempted_pair: None,
            duration: DEFAULT_DURATION,
            playing_since: None,
            status: "Wähle ein ZIP mit Cursors (.ani, .cur, .ico, .png) aus.".to_owned(),
            texture: None,
            texture_dirty: false,
            last_progress: 0.0,
            process_memory: None,
            last_memory_poll: Instant::now(),
            live_enabled: false,
            system_handles: Vec::new(),
            live_fps: DEFAULT_LIVE_FPS,
            vsync: true,
            eco: EcoMode::Off,
            fullscreen_mode: FullscreenMode::default(),
            watchdog_enabled: true,
            watchdog: None,
            backup_file: None,
            current_shape: None,
            blank_cursor_marker: None,
            blank_path: None,
            shared: Arc::new(SharedState::default()),
            tab: Tab::Cursor,
            anim_speed: 1.0,
            loop_preview: true,
            reverse: false,
            loop_at: None,
            preview_base: Vec::new(),
            preview_key: None,
            preview_velocity: (0.0, 0.0),
            preview_phys: PhysState::default(),
            preview_xf: Xf::default(),
            last_preview_tick: Instant::now(),
            idle_clock: Instant::now(),
            perf_hist: std::collections::VecDeque::new(),
            last_perf_sample: Instant::now(),
            cpu_percent: 0.0,
            last_cpu: None,
            autostart: false,
            last_saved: String::new(),
            last_save_check: Instant::now(),
            want_open_zip: false,
            packs: Vec::new(),
            packs_loaded: false,
            pack_thumbs: HashMap::new(),
            pack_hover: None,
            pack_anim: None,
            settings_search: String::new(),
            settings_search_done: String::new(),
            settings_results: settingsearch::Results::default(),
            pack_thumb_rx: None,
            pack_add: None,
            pack_listings: HashMap::from([(
                String::new(),
                packdl::Listing { packs: packdl::builtin(), dirs: Vec::new(), tags: Default::default() },
            )]),
            pack_filter: String::new(),
            pack_root_fetched: false,
            pack_failed: std::collections::HashSet::new(),
            pack_listing: None,
            pack_queue: std::collections::VecDeque::new(),
            pack_queue_total: 0,
            pack_queue_ok: 0,
            pack_queue_failed: Vec::new(),
            pack_dl: None,
            online_previews: HashMap::new(),
            online_preview_job: None,
            online_preview_asked: HashSet::new(),
            pack_quality: HashMap::new(),
            quality_pref: packdl::DEFAULT_QUALITY,
            pack_message: String::new(),
            pack_remove_armed: None,
            pack_search: String::new(),
            pack_folder: String::new(),
            pack_folders: Vec::new(),
            pack_new_folder: String::new(),
            pack_moving: None,
            want_add_packs: false,
            reapply_live_after_zip: false,
            resume_live: false,
            want_import_profiles: false,
            want_export_all_profiles: false,
            want_export_profile: None,
            zip_text: String::new(),
            saved_source: String::new(),
            saved_target: String::new(),
            profiles: Vec::new(),
            profiles_loaded: false,
            profile_name_input: String::new(),
            profile_message: String::new(),
            last_active_check: Instant::now(),
            #[cfg(windows)]
            background: None,
        }
    }
}

impl Drop for CursorApp {
    fn drop(&mut self) {
        self.stop_live();
    }
}

impl CursorApp {
    #[cfg(windows)]
    fn start_background_signal(&mut self, ctx: &egui::Context) {
        let name: Vec<u16> = format!("{}\0", reopen_event_name())
            .encode_utf16()
            .collect();
        let event = unsafe { CreateEventW(std::ptr::null_mut(), 0, 0, name.as_ptr()) };
        if !event.is_null() {
            let stop_worker = Arc::new(AtomicBool::new(false));
            let live_active = Arc::new(AtomicBool::new(false));
            let live_engine = Arc::new(Mutex::new(None::<LiveEngine>));
            let live_fps = Arc::new(AtomicU32::new(DEFAULT_LIVE_FPS));
            let live_duration_ms = Arc::new(AtomicU32::new((DEFAULT_DURATION * 1000.0) as u32));
            let pending_blank = Arc::new(Mutex::new(None::<PathBuf>));
            let worker_pending = Arc::clone(&pending_blank);
            let stop = Arc::clone(&stop_worker);
            let active = Arc::clone(&live_active);
            let worker_ctx = ctx.clone();
            let worker_engine = Arc::clone(&live_engine);
            let worker_fps = Arc::clone(&live_fps);
            let worker_duration = Arc::clone(&live_duration_ms);
            let worker_shared = Arc::clone(&self.shared);
            let event_value = event as usize;
            let (overlay_ready_tx, overlay_ready_rx) = mpsc::sync_channel(1);
            let repaint_worker = std::thread::spawn(move || {
                // The HWND and GDI objects are created, used, and destroyed on
                // this one thread. Moving them across the UI thread boundary
                // caused intermittent crashes when Live-Morph was activated.
                let mut overlay = unsafe { LayeredOverlay::create() };
                log_line(&format!(
                    "Overlay-Fenster erstellt: {}",
                    if overlay.is_some() { "ja" } else { "nein" }
                ));
                let _ = overlay_ready_tx.send(overlay.is_some());
                // Default Windows timers tick every ~15.6 ms, which caps the overlay near
                // 64 FPS and makes it stutter. Ask for 1 ms timer resolution.
                unsafe { timeBeginPeriod(1) };
                // Sparmodus: 1-ms-Timer kostet Akku; im Sparmodus wird er freigegeben.
                let mut period_on = true;
                let mut eco_active = false;
                let mut on_battery = false;
                let mut battery_checked: Option<Instant> = None;
                let mut last_move = Instant::now();
                let mut eco_animating = false;
                let mut trimmed = false;
                let shared = worker_shared;
                // Hochauflösender Timer für exakten Bildtakt (Windows 10 1803+); sonst normaler Timer.
                let frame_timer = unsafe {
                    let timer = CreateWaitableTimerExW(std::ptr::null_mut(), std::ptr::null(), 0x2, 0x1F0003);
                    if timer.is_null() {
                        CreateWaitableTimerExW(std::ptr::null_mut(), std::ptr::null(), 0, 0x1F0003)
                    } else {
                        timer
                    }
                };
                let ui_access = process_has_uiaccess();
                shared.uiaccess.store(ui_access, Ordering::Relaxed);
                log_line(&format!(
                    "UIAccess: {} (nur damit liegt das Overlay auch über Task-Manager und anderen Windows-Systemfenstern).",
                    if ui_access { "ja" } else { "nein" }
                ));
                let mut next_frame = Instant::now();
                let mut hz_checked: Option<Instant> = None;
                let mut display_hz: u32 = 0;
                let mut secure_desktop = false;
                let mut last_desktop_check = Instant::now();
                // Vollbild: dort kann das Overlay nicht angezeigt werden -> echter Cursor.
                let mut fullscreen_gate = fullscreen::Gate::default();
                let mut fullscreen_hold = false;
                let mut last_fullscreen_check = Instant::now();
                let mut last_ok = Instant::now();
                let mut ever_presented = false;
                let mut error_logged = false;
                // Tastenkürzel (werden im Overlay-Thread registriert, weil dieser
                // die Nachrichtenschleife besitzt).
                let mut hotkey_seen = u32::MAX;
                let mut hotkey_ids: Vec<i32> = Vec::new();
                let mut was_paused = false;
                // Bild-/Effektzustand
                let mut base: Option<Arc<ShapeSnapshot>> = None;
                let mut last_fx: Option<Fx> = None;
                let mut last_pos: Option<(i32, i32, Instant)> = None;
                let mut velocity = (0.0f32, 0.0f32);
                let mut last_blurred = false;
                let mut dirty = false;
                // Zeiger ausgeblendet und Overlay-Bild bereits geleert (Fenster bleibt unverändert).
                let mut pointer_blanked = false;
                // Klick-Wellen
                let mut ripples = effects::Ripples::default();
                let mut prev_left = false;
                let mut prev_right = false;
                let mut last_ripple_tick = Instant::now();
                let mut ripples_were_active = false;
                // Funken-Schweif
                let mut sparks = effects::Sparks::default();
                let mut last_spark_tick = Instant::now();
                let mut sparks_were_active = false;
                // Physik und Zeichenpuffer (nur der veränderte Bereich wird neu berechnet)
                let mut phys = PhysState::default();
                // Komfort: Idle-Verhalten und Schütteln zum Wiederfinden
                let mut comfort_state = ComfortState::default();
                let mut last_comfort_tick = Instant::now();
                let mut last_xf = Xf::default();
                let mut last_phys_time = Instant::now();
                let mut glow_tint = effects::GlowTint::default();
                let mut last_compose = Instant::now();
                let mut out_buf: Vec<u8> = vec![0u8; OUT_W * OUT_H * 4];
                let full_region: effects::Region = (0, 0, OUT_W, OUT_H);
                let mut last_region: effects::Region = full_region;
                let mut out_clean = true;
                // Leistungsmessung
                let mut work_us = 0.0f32;
                let mut frames = 0u32;
                let mut window_start = Instant::now();
                while !stop.load(Ordering::Relaxed) {
                    let generation = shared.hotkey_gen.load(Ordering::Relaxed);
                    if generation != hotkey_seen {
                        hotkey_seen = generation;
                        for id in hotkey_ids.drain(..) {
                            unsafe { UnregisterHotKey(std::ptr::null_mut(), id) };
                        }
                        let (keys, enabled) = shared
                            .hotkeys
                            .lock()
                            .map(|guard| *guard)
                            .unwrap_or((default_hotkeys(), false));
                        let mut failed = 0u32;
                        if enabled {
                            for (index, key) in keys.iter().enumerate() {
                                if key.vk == 0 {
                                    continue;
                                }
                                let id = index as i32 + 1;
                                // 0x4000 = MOD_NOREPEAT
                                let ok = unsafe {
                                    RegisterHotKey(std::ptr::null_mut(), id, key.mods | 0x4000, key.vk)
                                } != 0;
                                if ok {
                                    hotkey_ids.push(id);
                                } else {
                                    failed |= 1 << index;
                                }
                            }
                        }
                        shared.hotkey_failed.store(failed, Ordering::Relaxed);
                    }

                    // Bildwiederholrate des Monitors unter dem Zeiger (einmal pro Sekunde, sehr billig).
                    if hz_checked.map_or(true, |t| t.elapsed() >= Duration::from_millis(1000)) {
                        hz_checked = Some(Instant::now());
                        let hz = display_refresh_hz_at_cursor();
                        if hz != display_hz {
                            display_hz = hz;
                            shared.display_hz.store(hz, Ordering::Relaxed);
                            log_line(&format!("Bildwiederholrate des Monitors: {hz} Hz"));
                        }
                    }
                    // Sparmodus: Akkubetrieb alle 5 s prüfen, Zustand übernehmen.
                    if battery_checked.map_or(true, |t| t.elapsed() >= Duration::from_secs(5)) {
                        battery_checked = Some(Instant::now());
                        on_battery = system_on_battery();
                    }
                    let eco_now = EcoMode::from_index(shared.eco_mode.load(Ordering::Relaxed))
                        .active(on_battery);
                    if eco_now != eco_active {
                        eco_active = eco_now;
                        shared.eco_active.store(eco_now, Ordering::Relaxed);
                        log_line(if eco_now { "Sparmodus aktiv." } else { "Sparmodus beendet." });
                        worker_ctx.request_repaint();
                        dirty = true;
                        if eco_now && period_on {
                            unsafe { timeEndPeriod(1) };
                            period_on = false;
                        } else if !eco_now && !period_on {
                            unsafe { timeBeginPeriod(1) };
                            period_on = true;
                        }
                        if let Some(overlay) = overlay.as_mut() {
                            overlay.raise_ms = if eco_now { 100 } else { 20 };
                        }
                    }
                    let fps = if shared.vsync.load(Ordering::Relaxed) {
                        vsync_fps(display_hz)
                    } else {
                        worker_fps.load(Ordering::Relaxed).clamp(30, 240)
                    };
                    // Sparmodus: höchstens 60 Bilder pro Sekunde, im Stillstand deutlich seltener.
                    let fps = if eco_active { fps.min(60) } else { fps };
                    let mut frame_interval = Duration::from_secs_f64(1.0 / fps as f64);
                    if eco_active && last_move.elapsed() > Duration::from_millis(150) {
                        let slow = if eco_animating { 33 } else { 40 };
                        frame_interval = frame_interval.max(Duration::from_millis(slow));
                    } else if !eco_active
                        && !eco_animating
                        && last_move.elapsed() > Duration::from_millis(500)
                    {
                        // Auch ohne Sparmodus: Steht die Maus länger still und nichts animiert,
                        // genügt ein Prüftakt von ~60 Hz (weniger Aufwachen, weniger Akku/CPU).
                        frame_interval = frame_interval.max(Duration::from_millis(16));
                    }
                    let wait_handles = [event_value as *mut c_void, frame_timer];
                    let mut handle_count = 1u32;
                    let wait_ms = if active.load(Ordering::Relaxed) {
                        // Auf den festen Zeitpunkt des nächsten Bildes warten (kein Driften).
                        let now = Instant::now();
                        if next_frame <= now {
                            0
                        } else {
                            let remaining = next_frame - now;
                            let due: i64 = -(((remaining.as_nanos() / 100) as i64).max(1));
                            let armed = !frame_timer.is_null()
                                && unsafe {
                                    SetWaitableTimer(
                                        frame_timer,
                                        &due,
                                        0,
                                        std::ptr::null_mut(),
                                        std::ptr::null_mut(),
                                        0,
                                    )
                                } != 0;
                            if armed {
                                handle_count = 2;
                                100
                            } else {
                                (remaining.as_secs_f64() * 1000.0).ceil() as u32
                            }
                        }
                    } else {
                        100
                    };
                    let signalled = unsafe {
                        MsgWaitForMultipleObjects(handle_count, wait_handles.as_ptr(), 0, wait_ms, 0x04FF)
                    } == 0;
                    let mut pressed: Vec<u32> = Vec::new();
                    unsafe { pump_thread_messages(&mut pressed) };
                    for id in pressed {
                        match id {
                            1 => {
                                if active.load(Ordering::Relaxed) {
                                    shared.paused.fetch_xor(true, Ordering::Relaxed);
                                }
                            }
                            2 => {
                                worker_ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                                worker_ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                            }
                            3 | 4 => {
                                if let Ok(mut fx) = shared.fx.lock() {
                                    let step = if id == 3 { 0.1 } else { -0.1 };
                                    fx.size = (((fx.size + step) * 10.0).round() / 10.0)
                                        .clamp(effects::SIZE_MIN, effects::SIZE_MAX);
                                }
                            }
                            5 => {
                                if let Ok(mut fx) = shared.fx.lock() {
                                    fx.shadow = !fx.shadow;
                                }
                            }
                            6 => {
                                if let Ok(mut fx) = shared.fx.lock() {
                                    fx.motion_blur = !fx.motion_blur;
                                }
                            }
                            7 => {
                                if let Ok(mut ph) = shared.physics.lock() {
                                    ph.enabled = !ph.enabled;
                                }
                            }
                            _ => {}
                        }
                        worker_ctx.request_repaint();
                    }
                    // Read the flag only AFTER waiting. The UI thread may have installed
                    // the engine and set live_active while we were blocked above; using a
                    // value read before the wait made the idle branch below wipe the new
                    // engine, so no frame was ever drawn.
                    let is_live = active.load(Ordering::Relaxed);
                    if !is_live {
                        next_frame = Instant::now();
                        if secure_desktop {
                            secure_desktop = false;
                            shared.desktop_blocked.store(false, Ordering::Relaxed);
                        }
                        if fullscreen_hold || shared.fullscreen_hold.load(Ordering::Relaxed) {
                            fullscreen_hold = false;
                            shared.fullscreen_hold.store(false, Ordering::Relaxed);
                        }
                        fullscreen_gate.reset();
                        last_ok = Instant::now();
                        ever_presented = false;
                        error_logged = false;
                        shared.paused.store(false, Ordering::Relaxed);
                        base = None;
                        last_fx = None;
                        last_pos = None;
                        velocity = (0.0, 0.0);
                        last_blurred = false;
                        dirty = false;
                        pointer_blanked = false;
                        ripples.clear();
                        ripples_were_active = false;
                        sparks.clear();
                        sparks_were_active = false;
                        phys = PhysState::default();
                        comfort_state.reset();
                        last_xf = Xf::default();
                        if !out_clean {
                            out_buf.fill(0);
                            out_clean = true;
                            last_region = full_region;
                        }
                    }
                    // Sicherer Desktop (UAC-Abfrage, Sperrbildschirm): dort kann kein Overlay
                    // zeichnen. Dann echten Cursor zeigen und danach automatisch fortsetzen.
                    if is_live && last_desktop_check.elapsed() >= Duration::from_millis(100) {
                        last_desktop_check = Instant::now();
                        let blocked = input_desktop_blocked();
                        if blocked != secure_desktop {
                            secure_desktop = blocked;
                            shared.desktop_blocked.store(blocked, Ordering::Relaxed);
                            log_line(if blocked {
                                "Sicherer Desktop aktiv (UAC/Sperrbildschirm): Overlay pausiert."
                            } else {
                                "Sicherer Desktop beendet: Overlay wird fortgesetzt."
                            });
                        }
                    }
                    // Vollbild (exklusives Direct3D, Spiele, Videos): Windows zeigt dort keine
                    // Overlay-Fenster. Dann den echten Cursor zeigen, sonst wäre der Zeiger
                    // unsichtbar. Das Vollbild wirkt sofort; verlassen wird es erst nach kurzer
                    // Ruhezeit (kein Flackern bei Alt+Tab).
                    if is_live && last_fullscreen_check.elapsed() >= Duration::from_millis(250) {
                        last_fullscreen_check = Instant::now();
                        let mode = FullscreenMode::from_index(shared.fullscreen_mode.load(Ordering::Relaxed));
                        let want = mode != FullscreenMode::Off
                            && fullscreen::wants_real_cursor(mode, &fullscreen_probe());
                        let held = fullscreen_gate.update(Instant::now(), want);
                        if held != fullscreen_hold {
                            fullscreen_hold = held;
                            shared.fullscreen_hold.store(held, Ordering::Relaxed);
                            log_line(if held {
                                "Vollbild erkannt: Overlay pausiert, echter Cursor sichtbar."
                            } else {
                                "Vollbild beendet: Overlay wird fortgesetzt."
                            });
                        }
                    }
                    let paused = is_live
                        && (shared.paused.load(Ordering::Relaxed) || secure_desktop || fullscreen_hold);
                    if paused != was_paused {
                        was_paused = paused;
                        ripples.clear();
                        ripples_were_active = false;
                        sparks.clear();
                        sparks_were_active = false;
                        pointer_blanked = false;
                        last_ok = Instant::now();
                        if paused {
                            if let Some(overlay) = overlay.as_mut() {
                                unsafe { overlay.hide() };
                            }
                            // Lädt die ANI-Cursor aus der Registry: echter Windows-Cursor sichtbar.
                            unsafe { SystemParametersInfoW(0x0057, 0, std::ptr::null_mut(), 0) };
                        } else if let (Ok(path), Ok(mut pending)) =
                            (shared.blank_path.lock(), worker_pending.lock())
                        {
                            *pending = path.clone();
                            last_pos = None;
                            dirty = true;
                        }
                    }
                    if paused {
                        last_ok = Instant::now();
                        // Im Pausenzustand nur selten nachsehen (kein Dauerlauf des Threads).
                        next_frame = Instant::now() + Duration::from_millis(50);
                    }
                    if signalled {
                        worker_ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                        worker_ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                    let frame_due = Instant::now() + Duration::from_micros(400) >= next_frame;
                    if is_live && !paused && frame_due {
                        let frame_start = Instant::now();
                        next_frame += frame_interval;
                        if frame_start.saturating_duration_since(next_frame) > frame_interval {
                            // Zu weit im Rückstand: neu aufsetzen statt Bilder nachzuholen.
                            next_frame = frame_start;
                        }
                        let duration = worker_duration.load(Ordering::Relaxed) as f32 / 1000.0;
                        let speed = shared.anim_speed_milli.load(Ordering::Relaxed) as f32 / 1000.0;
                        let mut presented = false;
                        if overlay.is_none() && !error_logged {
                            error_logged = true;
                            log_line("Kein Overlay-Fenster vorhanden (Erstellung fehlgeschlagen).");
                        }
                        if let (Some(overlay), Ok(mut engine)) =
                            (overlay.as_mut(), worker_engine.lock())
                        {
                            if engine.is_none() && !error_logged {
                                error_logged = true;
                                log_line("Live-Engine fehlt, obwohl Live-Morph aktiv ist.");
                            }
                            if let Some(engine) = engine.as_mut() {
                                let fx_shared = shared.fx.lock().map(|guard| *guard).unwrap_or_default();
                                match engine.tick(duration, speed, fx_shared.ease) {
                                    Some((_, hidden_position)) if engine.pointer_hidden => {
                                        // Zeiger ausgeblendet (Windows beim Tippen, Spiele, Videos):
                                        // Overlay-Fenster NICHT verstecken oder neu anzeigen. Jede
                                        // Fensteränderung unter dem Zeiger lässt Windows den
                                        // ausgeblendeten Zeiger sofort wieder einblenden; bei jedem
                                        // Tastendruck wäre er dadurch kurz aufgeblitzt. Darum nur
                                        // das Bild einmal leeren und danach nichts mehr anfassen.
                                        if !pointer_blanked {
                                            pointer_blanked = true;
                                            ripples.clear();
                                            ripples_were_active = false;
                                            sparks.clear();
                                            sparks_were_active = false;
                                            glow_tint.reset();
                                            comfort_state.reset();
                                            if overlay.visible {
                                                effects::clear_region(&mut out_buf, last_region);
                                                unsafe { overlay.present(&out_buf, last_region, hidden_position) };
                                                last_region = (0, 0, 0, 0);
                                            }
                                            last_pos = None;
                                            dirty = true;
                                        }
                                        presented = true;
                                    }
                                    Some((_, _)) if engine.native => {
                                        // Rolle fehlt im Pack: normaler Windows-Cursor, Overlay ruht.
                                        if overlay.visible {
                                            unsafe { overlay.hide() };
                                        }
                                        ripples.clear();
                                        ripples_were_active = false;
                                        sparks.clear();
                                        sparks_were_active = false;
                                        glow_tint.reset();
                                        comfort_state.reset();
                                        last_pos = None;
                                        dirty = true;
                                        presented = true;
                                    }
                                    Some((pixels, mut position)) => {
                                        pointer_blanked = false;
                                        // Re-read the pointer right before drawing to
                                        // cut latency while rendering took time.
                                        unsafe { GetCursorPos(&mut position) };
                                        let animating_now = pixels.is_some();
                                        if let Some(shape) = pixels {
                                            base = Some(shape);
                                            dirty = true;
                                        }
                                        let fx = fx_shared;
                                        let fx = if eco_active { effects::eco_fx(fx) } else { fx };
                                        // Mausgeschwindigkeit (geglättet, Pixel pro Sekunde).
                                        let now = Instant::now();
                                        if let Some((lx, ly, lt)) = last_pos {
                                            let dt = now.duration_since(lt).as_secs_f32().max(0.0005);
                                            let inst_x = (position.x - lx) as f32 / dt;
                                            let inst_y = (position.y - ly) as f32 / dt;
                                            let k = (dt / 0.03).min(1.0);
                                            velocity.0 += (inst_x - velocity.0) * k;
                                            velocity.1 += (inst_y - velocity.1) * k;
                                        }
                                        if last_pos.map_or(true, |(lx, ly, _)| lx != position.x || ly != position.y) {
                                            last_move = now;
                                        }
                                        last_pos = Some((position.x, position.y, now));
                                        // Klick-Wellen: steigende Flanke einer Maustaste startet eine
                                        // Welle an der Klickposition (der Rest läuft in `Ripples`).
                                        let left_down = unsafe { GetAsyncKeyState(0x01) as u16 & 0x8000 != 0 };
                                        let right_down = unsafe { GetAsyncKeyState(0x02) as u16 & 0x8000 != 0 };
                                        let any_down = left_down || right_down;
                                        if fx.ripple {
                                            // Modus „Cursorfarbe“: Farbe des Cursors im Moment des Klicks merken.
                                            let click_started = (left_down && !prev_left) || (right_down && !prev_right);
                                            let click_tint = if click_started && fx.ripple_color == effects::RippleColor::Cursor {
                                                base.as_ref().map(|shape| effects::cursor_color(&shape.rgba))
                                            } else {
                                                None
                                            };
                                            if left_down && !prev_left {
                                                ripples.spawn_tinted(position.x, position.y, false, click_tint);
                                            }
                                            if right_down && !prev_right {
                                                ripples.spawn_tinted(position.x, position.y, true, click_tint);
                                            }
                                            ripples.step(now.duration_since(last_ripple_tick).as_secs_f32(), &fx);
                                        } else if ripples.active() {
                                            ripples.clear();
                                        }
                                        prev_left = left_down;
                                        prev_right = right_down;
                                        last_ripple_tick = now;
                                        // Funken-Schweif: entsteht bei schneller Mausbewegung entlang des Weges.
                                        let spark_dt = now.duration_since(last_spark_tick).as_secs_f32();
                                        last_spark_tick = now;
                                        if fx.sparks {
                                            let spark_rgb = if fx.spark_color == effects::SparkColor::Cursor
                                                && effects::Sparks::would_spawn(velocity)
                                            {
                                                base.as_ref().map(|shape| effects::cursor_color(&shape.rgba))
                                            } else {
                                                None
                                            };
                                            sparks.step(
                                                spark_dt,
                                                &fx,
                                                (position.x, position.y),
                                                velocity,
                                                spark_rgb,
                                            );
                                        } else if sparks.active() {
                                            sparks.clear();
                                        }
                                        let blur_now = fx.motion_blur && effects::blur_visible(&fx, velocity);
                                        // Physik: Feder-Dämpfer mit Mausgeschwindigkeit und Klick.
                                        let mut ph = shared
                                            .physics
                                            .lock()
                                            .map(|guard| *guard)
                                            .unwrap_or_default();
                                        if eco_active {
                                            ph = effects::eco_physics(ph);
                                        }
                                        let phys_dt = now.duration_since(last_phys_time).as_secs_f32();
                                        last_phys_time = now;
                                        let mut xf = if ph.enabled {
                                            phys.step(&ph, velocity, any_down, phys_dt);
                                            phys.transform()
                                        } else {
                                            phys = PhysState::default();
                                            Xf::default()
                                        };
                                        // Komfort: atmen / wackeln im Stillstand, gross werden beim Schütteln.
                                        // Im Sparmodus entfällt nur das dauernde Idle-Zeichnen.
                                        let comfort = if eco_active {
                                            Comfort { idle: IdleMode::Off, ..fx.comfort }
                                        } else {
                                            fx.comfort
                                        };
                                        let comfort_dt = now.duration_since(last_comfort_tick).as_secs_f32();
                                        last_comfort_tick = now;
                                        let co = comfort_state.step(&comfort, (position.x, position.y), comfort_dt, any_down);
                                        xf.scale *= co.scale;
                                        xf.rot += co.rot;
                                        xf.boost = co.boost;
                                        // Solange Wellen laufen (und einmal danach, zum Löschen) neu zeichnen.
                                        let ripple_now = ripples.active();
                                        let spark_now = sparks.active();
                                        let need = dirty
                                            || last_fx != Some(fx)
                                            || blur_now
                                            || last_blurred
                                            || ripple_now
                                            || ripples_were_active
                                            || spark_now
                                            || sparks_were_active
                                            || glow_tint.settling()
                                            || xf.differs(&last_xf);
                                        ripples_were_active = ripple_now;
                                        sparks_were_active = spark_now;
                                        presented = unsafe {
                                            if let (true, Some(shape)) = (need, base.as_ref()) {
                                                effects::clear_region(&mut out_buf, last_region);
                                                let compose_dt =
                                                    now.duration_since(last_compose).as_secs_f32();
                                                last_compose = now;
                                                let region = effects::compose_into_tinted(
                                                    &mut out_buf,
                                                    &shape.rgba,
                                                    &fx,
                                                    velocity,
                                                    &xf,
                                                    &mut glow_tint,
                                                    compose_dt,
                                                );
                                                // Wellen unter den Cursor legen; ihr Bereich gehört zum Bild.
                                                let ripple_region = ripples.draw_under(
                                                    &mut out_buf,
                                                    &fx,
                                                    (position.x, position.y),
                                                );
                                                let region = effects::region_union(region, ripple_region);
                                                // Funken ebenfalls unter den Cursor legen.
                                                let spark_region = sparks.draw_under(
                                                    &mut out_buf,
                                                    &fx,
                                                    (position.x, position.y),
                                                );
                                                let region = effects::region_union(region, spark_region);
                                                let union = effects::region_union(last_region, region);
                                                last_region = region;
                                                out_clean = false;
                                                dirty = false;
                                                last_fx = Some(fx);
                                                last_blurred = blur_now;
                                                last_xf = xf;
                                                overlay.present(&out_buf, union, position)
                                            } else {
                                                overlay.reposition(position)
                                            }
                                        };
                                        // Sparmodus: Arbeitsspeicher der Zwischenbilder freigeben, wenn nichts passiert.
                                        eco_animating = animating_now;
                                        if eco_active
                                            && !animating_now
                                            && !need
                                            && last_move.elapsed() > Duration::from_secs(3)
                                        {
                                            if !trimmed {
                                                engine.trim_memory();
                                                trimmed = true;
                                            }
                                        } else {
                                            trimmed = false;
                                        }
                                    }
                                    None => {
                                        if let Some(error) = engine.last_error.take() {
                                            if !error_logged {
                                                error_logged = true;
                                                log_line(&format!(
                                                    "Cursor konnte nicht gezeichnet werden: {error}"
                                                ));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        if presented {
                            last_ok = Instant::now();
                            let us = frame_start.elapsed().as_micros() as f32;
                            work_us = if work_us == 0.0 { us } else { work_us * 0.9 + us * 0.1 };
                            frames += 1;
                            shared.perf_render_us.store(work_us as u32, Ordering::Relaxed);
                            if !ever_presented {
                                ever_presented = true;
                                log_line("Erstes Overlay-Bild wurde gezeichnet.");
                            }
                            // Only hide the real Windows cursors after the overlay has
                            // proven that it can draw. Otherwise the pointer would vanish.
                            if let Ok(mut pending) = worker_pending.try_lock() {
                                if let Some(path) = pending.take() {
                                    if blank_system_cursors(&path) {
                                        log_line("Windows-Cursor durch transparente Platzhalter ersetzt.");
                                    }
                                }
                            }
                        } else {
                            let limit = if ever_presented { 5000 } else { 2000 };
                            if last_ok.elapsed() > Duration::from_millis(limit) {
                                log_line("Das Overlay liefert kein Bild; Live-Morph wird beendet.");
                                unsafe { SystemParametersInfoW(0x0057, 0, std::ptr::null_mut(), 0) };
                                active.store(false, Ordering::Relaxed);
                                last_ok = Instant::now();
                            }
                        }
                    } else if !(is_live && !paused) {
                        if let Some(overlay) = overlay.as_mut() {
                            if overlay.visible {
                                unsafe { overlay.hide() };
                            }
                            if !is_live {
                                if let Ok(mut engine) = worker_engine.lock() {
                                    *engine = None;
                                }
                            }
                        }
                    }
                    let window = window_start.elapsed();
                    if window >= Duration::from_secs(1) {
                        let value = if is_live && !paused {
                            (frames as f32 * 10.0 / window.as_secs_f32()).round() as u32
                        } else {
                            0
                        };
                        shared.perf_fps_x10.store(value, Ordering::Relaxed);
                        if !is_live {
                            shared.perf_render_us.store(0, Ordering::Relaxed);
                        }
                        frames = 0;
                        window_start = Instant::now();
                    }
                }
                for id in hotkey_ids.drain(..) {
                    unsafe { UnregisterHotKey(std::ptr::null_mut(), id) };
                }
                if !frame_timer.is_null() {
                    unsafe { CloseHandle(frame_timer) };
                }
                if period_on {
                    unsafe { timeEndPeriod(1) };
                }
            });
            let overlay_ready = overlay_ready_rx
                .recv_timeout(Duration::from_secs(2))
                .unwrap_or(false);
            // Der Tray-Callback hat keinen eigenen Zustand und erreicht ihn über diese Referenzen.
            let _ = tray::SHARED.set(Arc::clone(&self.shared));
            let _ = tray::CTX.set(ctx.clone());
            let tray = unsafe { TrayRunner::create(event) };
            if tray.is_none() {
                self.status =
                    "Live-Morph startet; das MORPHR-Tray-Symbol konnte nicht registriert werden."
                        .to_owned();
            }
            self.background = Some(BackgroundRunner {
                reopen_event: event,
                _tray: tray,
                repaint_worker: Some(repaint_worker),
                stop_worker,
                live_active,
                overlay_ready,
                live_engine,
                live_fps,
                live_duration_ms,
                pending_blank,
            });
        }
    }

    fn apply_windows_cursors(&mut self) {
        if !cfg!(windows) {
            self.status = "Die Desktop-Integration benötigt Windows.".to_owned();
            return;
        }
        let pack_roles = self.pack_roles();
        if pack_roles.is_empty() {
            self.status =
                "Für die Windows-Integration wird mindestens ein Cursor mit Rolle (Nummer 01–17 oder Windows-Name wie „Normal Select“) benötigt."
                    .to_owned();
            return;
        }
        let missing_roles = CURSOR_ROLES.len() - pack_roles.len();
        if !self
            .background
            .as_ref()
            .is_some_and(|background| background.overlay_ready)
        {
            self.status = "Das Cursor-Overlay konnte nicht initialisiert werden; Windows-Cursor wurden nicht verändert.".to_owned();
            return;
        }
        if self
            .entries
            .iter()
            .any(|entry| !self.assets.contains_key(&entry.zip_index))
        {
            if self.asset_loader.is_none() {
                let Some(path) = self.zip_path.clone() else {
                    self.status = "Lade das Cursor-ZIP erneut.".to_owned();
                    return;
                };
                let indices: Vec<usize> =
                    self.entries.iter().map(|entry| entry.zip_index).collect();
                let (sender, receiver) = mpsc::channel();
                let progress = Progress::new(indices.len());
                let thread_progress = progress.clone();
                let task = self.loading.begin("Cursorformen werden vorbereitet …", true);
                self.loading.set_progress(task, progress);
                self.asset_task = Some(task);
                std::thread::spawn(move || {
                    let result = (|| -> Result<HashMap<usize, CursorAsset>, String> {
                        let file = File::open(path).map_err(|e| e.to_string())?;
                        let mut archive = ZipArchive::new(file).map_err(|e| e.to_string())?;
                        let mut assets = HashMap::with_capacity(indices.len());
                        for index in indices {
                            assets.insert(index, load_cursor(&mut archive, index)?);
                            thread_progress.tick();
                        }
                        Ok(assets)
                    })();
                    let _ = sender.send(result);
                });
                self.asset_loader = Some(receiver);
            }
            self.status = "Cursorformen werden im Hintergrund vorbereitet …".to_owned();
            return;
        }
        // Vor dem Ausleihen des Archivs kopieren (sonst kollidiert `self.role_entries()` damit).
        let role_entries_owned: Vec<CursorEntry> = self.role_entries().into_iter().cloned().collect();
        let Some(archive) = self.archive.as_mut() else {
            self.status = "Wähle zuerst cursor.zip.".to_owned();
            return;
        };
        let Some(base) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) else {
            self.status = "LOCALAPPDATA ist nicht verfügbar.".to_owned();
            return;
        };
        let dir = base.join("MORPHR").join("Cursors");
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.status = format!("Cursorordner konnte nicht erstellt werden: {e}");
            return;
        }
        let backup = base.join("MORPHR").join("previous-cursors.reg");
        if !backup.exists() {
            let backup_text = backup.to_string_lossy().into_owned();
            let result =
                run_registry(&["export", r"HKCU\Control Panel\Cursors", &backup_text, "/y"]);
            if !matches!(result, Ok(s) if s.success()) {
                self.status = "Windows-Cursor konnten nicht gesichert werden.".to_owned();
                return;
            }
        }
        let mut paths = HashMap::new();
        for entry in &role_entries_owned {
            let Some(role) = entry.system_role else {
                continue;
            };
            let mut zip_entry = match archive.by_index(entry.zip_index) {
                Ok(v) => v,
                Err(e) => {
                    self.status = format!("ZIP-Lesezugriff fehlgeschlagen: {e}");
                    return;
                }
            };
            let target_path = dir.join(format!("{role}.ani"));
            let mut bytes = Vec::with_capacity(zip_entry.size() as usize);
            if let Err(e) = zip_entry.read_to_end(&mut bytes) {
                self.status = format!("Cursor konnte nicht gelesen werden: {e}");
                return;
            }
            // Andere Formate als .ani (.cur, .ico, .png) wandelt MORPHR in eine normale ANI-Datei um,
            // die Windows als Cursor laden kann.
            if !cursorfmt::is_ani(&bytes) {
                let role_index = CURSOR_ROLES.iter().position(|r| *r == role);
                match cursorfmt::still_to_ani(&bytes, system_cursor_size().max(32), role_index) {
                    Ok(converted) => bytes = converted,
                    Err(e) => {
                        self.status = format!("Cursor {role} konnte nicht umgewandelt werden: {e}");
                        return;
                    }
                }
            }
            if let Err(e) = std::fs::write(&target_path, &bytes) {
                self.status = format!("Cursor konnte nicht geschrieben werden: {e}");
                return;
            }
            paths.insert(role, target_path);
        }
        // Manche Windows-Systeme lehnen Cursor mit mehreren Bildgrössen je Frame ab
        // (LoadCursorFromFileW liefert NULL, Fehlercode 0). Dann liegt eine schlanke Kopie mit einem
        // Bild pro Frame an derselben Stelle; die Registry und die Erkennung benutzen sie automatisch.
        let slim_wanted = system_cursor_size().max(32);
        for role in CURSOR_ROLES.iter() {
            let Some(path) = paths.get(role) else {
                continue;
            };
            if !anislim::has_multiple_images(path) || windows_can_load_cursor(path) {
                continue;
            }
            match anislim::slim_file(path, slim_wanted) {
                Ok(_) if windows_can_load_cursor(path) => {
                    log_line(&format!("Cursor {role}: Windows lud die Originaldatei nicht; schlanke Kopie (ein Bild pro Frame) wird verwendet."));
                }
                Ok(_) => log_line(&format!("Cursor {role}: auch die schlanke Kopie lässt sich nicht laden.")),
                Err(error) => log_line(&format!("Cursor {role}: schlanke Kopie nicht möglich: {error}")),
            }
        }
        // Lädt Windows eine Datei trotzdem nicht (z. B. ungewöhnliche Bildformate wie 8 Bit, PNG oder
        // mehrere Größen, die MORPHR aber lesen kann), schreibt MORPHR sie als normalen 32-Bit-Cursor neu.
        for role in CURSOR_ROLES.iter() {
            let Some(path) = paths.get(role) else {
                continue;
            };
            if windows_can_load_cursor(path) {
                continue;
            }
            let rebuilt = std::fs::read(path)
                .map_err(|e| e.to_string())
                .and_then(|data| cursorfmt::rebuild_ani(&data, slim_wanted))
                .and_then(|data| std::fs::write(path, data).map_err(|e| e.to_string()));
            match rebuilt {
                Ok(()) if windows_can_load_cursor(path) => {
                    log_line(&format!("Cursor {role}: Windows lud die Datei nicht; sie wurde als normaler 32-Bit-Cursor neu geschrieben."));
                }
                Ok(()) => log_line(&format!("Cursor {role}: auch die neu geschriebene Datei lässt sich nicht laden.")),
                Err(error) => log_line(&format!("Cursor {role}: Neuschreiben nicht möglich: {error}")),
            }
        }
        // Alle Rollen gleichzeitig setzen (statt nacheinander): spart bei 17 Rollen den
        // grössten Teil der Wartezeit, weil die reg.exe-Prozesse parallel laufen.
        let values: Vec<(&'static str, String)> = CURSOR_ROLES
            .iter()
            .filter_map(|role| paths.get(role).map(|path| (*role, path.to_string_lossy().into_owned())))
            .collect();
        if let Err(role) = set_cursor_registry_values(&values) {
            self.status = format!("Windows-Cursorrolle {role} konnte nicht gesetzt werden.");
            return;
        }
        unsafe {
            SystemParametersInfoW(0x0057, 0, std::ptr::null_mut(), 0);
        }
        #[cfg(windows)]
        ensure_cursor_visible();
        self.backup_file = Some(backup.clone());
        let mut mask = 0u32;
        for (role_index, role) in CURSOR_ROLES.iter().enumerate() {
            if pack_roles.contains(role) {
                mask |= 1 << role_index;
            }
        }
        BLANK_ROLE_MASK.store(mask, Ordering::Relaxed);
        if self.start_live_handles(&paths) {
            let matchers = self
                .system_handles
                .iter()
                .map(|handle| LiveCursorMatcher {
                    zip_index: handle.zip_index,
                    handle: handle.handle as usize,
                    shape: handle.shape.clone(),
                })
                .collect();
            let engine = LiveEngine::new(self.entries.clone(), Arc::clone(&self.assets), matchers);
            let Some(background) = self.background.as_ref() else {
                let restored = restore_saved_cursor_settings(&backup);
                if restored {
                    if let Some(marker) = self.blank_cursor_marker.take() {
                        let _ = std::fs::remove_file(marker);
                    }
                }
                self.status =
                    "Der MORPHR-Hintergrunddienst konnte nicht gestartet werden.".to_owned();
                return;
            };
            let engine_installed = if let Ok(mut shared_engine) = background.live_engine.lock() {
                *shared_engine = Some(engine);
                true
            } else {
                false
            };
            if engine_installed {
                if let (Ok(mut pending), Some(path)) =
                    (background.pending_blank.lock(), self.blank_path.clone())
                {
                    *pending = Some(path);
                }
            }
            if !engine_installed {
                let restored = restore_saved_cursor_settings(&backup);
                if restored {
                    if let Some(marker) = self.blank_cursor_marker.take() {
                        let _ = std::fs::remove_file(marker);
                    }
                }
                self.status = "Der MORPHR-Hintergrunddienst konnte nicht vorbereitet werden; Windows-Cursor wurden wiederhergestellt.".to_owned();
                return;
            }
            background
                .live_fps
                .store(self.live_fps.clamp(30, 240), Ordering::Relaxed);
            self.shared.vsync.store(self.vsync, Ordering::Relaxed);
            background.live_duration_ms.store(
                (self.duration.clamp(0.03, 5.0) * 1000.0) as u32,
                Ordering::Relaxed,
            );
            self.shared.paused.store(false, Ordering::Relaxed);
            background.live_active.store(true, Ordering::Relaxed);
            self.live_enabled = true;
            let tray_available = self
                .background
                .as_ref()
                .is_some_and(|background| background._tray.is_some());
            self.status = if tray_available {
                if missing_roles == 0 {
                    "MORPHR ersetzt den Windows-Cursor; das Tray-Symbol ist aktiv.".to_owned()
                } else {
                    format!(
                        "MORPHR läuft. {missing_roles} Rolle(n) fehlen im Pack und zeigen den normalen Windows-Cursor."
                    )
                }
            } else {
                "Cursor läuft, aber das MORPHR-Tray-Symbol konnte nicht registriert werden."
                    .to_owned()
            };
        } else {
            let restored = restore_saved_cursor_settings(&backup);
            if restored {
                if let Some(marker) = self.blank_cursor_marker.take() {
                    let _ = std::fs::remove_file(marker);
                }
            }
        }
    }

    fn start_live_handles(&mut self, paths: &HashMap<&'static str, PathBuf>) -> bool {
        self.system_handles.clear();
        let Some(cursor_dir) = paths.values().next().and_then(|p| p.parent()) else {
            self.status = "Der Cursorordner konnte nicht bestimmt werden.".to_owned();
            return false;
        };
        let blank_path = cursor_dir.join("morphr-transparent.cur");
        if let Err(error) = std::fs::write(&blank_path, include_bytes!("../assets/transparent.cur"))
        {
            self.status =
                format!("Transparenter Windows-Cursor konnte nicht angelegt werden: {error}");
            return false;
        }
        let role_entries: Vec<CursorEntry> = self.role_entries().into_iter().cloned().collect();
        let present = role_entries.len();
        for entry in &role_entries {
            let Some(role) = entry.system_role else {
                continue;
            };
            let Some(path) = paths.get(role) else {
                continue;
            };
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            let handle = unsafe { LoadCursorFromFileW(wide.as_ptr()) };
            if handle.is_null() {
                let code = unsafe { GetLastError() };
                self.system_handles.clear();
                self.status = format!(
                    "Windows-Cursorrolle {role} konnte nicht geladen werden (Windows-Fehlercode {code}). Mögliche Gründe: Windows lehnt die Datei ab (z. B. mehrere Bildgrössen je Frame, auch eine schlanke Kopie liess sich nicht laden) oder bei sehr grossen Paketen fehlt Windows der Speicher dafür. Details stehen im Log."
                );
                log_line(&format!("LoadCursorFromFileW fehlgeschlagen für {role} (Fehlercode {code})."));
                return false;
            }
            let shape = unsafe { cursor_shape(handle) };
            // Der Windows-Handle wird nur gebraucht, um die Form zu merken. Jeden Handle offen zu
            // halten füllt bei grossen animierten Cursorn (z. B. 64 Bilder je 256×256) den
            // Windows-Speicher; ausserdem blieben sie nach einem Fehlschlag oder Stopp übrig, und der
            // nächste Start scheiterte dann schon bei der ersten Rolle. Darum sofort freigeben und
            // später nur über die Form erkennen (Handle 0 passt zu keinem sichtbaren Cursor).
            // Konnte keine Form gelesen werden, bleibt der Handle als Erkennungsmerkmal erhalten.
            let kept = if shape.is_some() {
                unsafe { DestroyCursor(handle) };
                std::ptr::null_mut()
            } else {
                handle
            };
            self.system_handles.push(SystemCursorHandle {
                zip_index: entry.zip_index,
                handle: kept,
                shape,
            });
        }
        if self.system_handles.len() != present {
            self.system_handles.clear();
            self.status =
                "Die ANI-Cursorrollen konnten nicht vollständig geladen werden.".to_owned();
            return false;
        }
        // Resolve every Windows cursor resource before replacing any of them.
        // Loading a system resource after SetSystemCursor can fail on some
        // Windows builds, leaving a partially transparent cursor scheme.
        for entry in &role_entries {
            let Some(role) = entry.system_role else {
                continue;
            };
            let Some(resource) = system_cursor_resource(role) else {
                continue;
            };
            let resource_name = resource as usize as *const u16;
            let handle = unsafe { LoadCursorW(std::ptr::null_mut(), resource_name) };
            if handle.is_null() {
                self.system_handles.clear();
                self.status = format!("Windows-Cursorrolle {role} konnte vor dem Anwenden nicht geladen werden; die vorhandenen Cursor bleiben aktiv.");
                return false;
            }
            self.system_handles.push(SystemCursorHandle {
                zip_index: entry.zip_index,
                handle,
                shape: unsafe { cursor_shape(handle) },
            });
        }
        // Rollen ohne Cursor im Pack: Windows-Handle merken, damit das Overlay dort ruht und
        // der normale Cursor sichtbar bleibt (diese Rollen werden nicht ersetzt).
        for role in CURSOR_ROLES {
            if role_entries.iter().any(|entry| entry.system_role == Some(role)) {
                continue;
            }
            let Some(resource) = system_cursor_resource(role) else {
                continue;
            };
            let handle = unsafe { LoadCursorW(std::ptr::null_mut(), resource as usize as *const u16) };
            if handle.is_null() {
                continue; // nicht erkennbar: bleibt wie bisher (nichts wird ersetzt)
            }
            self.system_handles.push(SystemCursorHandle {
                zip_index: NATIVE_CURSOR,
                handle,
                shape: unsafe { cursor_shape(handle) },
            });
        }
        if self.system_handles.len() < present * 2 {
            self.system_handles.clear();
            self.status = "Die Windows-Cursorressourcen konnten nicht vollständig vorbereitet werden; die vorhandenen Cursor bleiben aktiv.".to_owned();
            return false;
        }
        let marker_path = cursor_dir
            .parent()
            .unwrap_or(cursor_dir)
            .join("blank-cursors-active");
        if let Err(error) = std::fs::write(&marker_path, b"MORPHR") {
            self.status =
                format!("Cursorwiederherstellung konnte nicht vorbereitet werden: {error}");
            return false;
        }
        self.blank_cursor_marker = Some(marker_path.clone());
        self.sync_watchdog();
        // The real cursors are hidden later by the overlay thread, once it has
        // drawn its first frame (see blank_system_cursors).
        self.blank_path = Some(blank_path.clone());
        if let Ok(mut stored) = self.shared.blank_path.lock() {
            *stored = Some(blank_path.clone());
        }
        if self.system_handles.len() < present * 2 {
            unsafe { SystemParametersInfoW(0x0057, 0, std::ptr::null_mut(), 0) };
            ensure_cursor_visible();
            self.status = "Cursor wurden angewendet, aber das Live-Morph-Overlay konnte nicht gestartet werden.".to_owned();
            return false;
        }
        true
    }

    /// Pro Rolle der erste Cursor des Packs (Reihenfolge wie in `CURSOR_ROLES`).
    fn role_entries(&self) -> Vec<&CursorEntry> {
        CURSOR_ROLES
            .iter()
            .filter_map(|role| self.entries.iter().find(|e| e.system_role == Some(*role)))
            .collect()
    }

    /// Rollen, die das Pack abdeckt.
    fn pack_roles(&self) -> Vec<&'static str> {
        self.role_entries().iter().filter_map(|e| e.system_role).collect()
    }

    /// Startet bzw. beendet den Wächter-Prozess passend zur Einstellung.
    /// Er läuft nur, solange Live-Morph aktiv ist, und stellt die Cursor wieder her, falls
    /// MORPHR abstürzt oder beendet wird, ohne die Systemcursor zurückzugeben.
    fn sync_watchdog(&mut self) {
        #[cfg(windows)]
        {
            if let Some(child) = self.watchdog.as_mut() {
                if !matches!(child.try_wait(), Ok(None)) {
                    self.watchdog = None; // Wächter ist nicht mehr da
                }
            }
            let wanted =
                self.watchdog_enabled && (self.live_enabled || self.blank_cursor_marker.is_some());
            if wanted && self.watchdog.is_none() {
                self.watchdog = spawn_watchdog();
                if self.watchdog.is_none() {
                    log_line("Wächter-Prozess konnte nicht gestartet werden.");
                }
            } else if !wanted {
                if let Some(mut child) = self.watchdog.take() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
            }
        }
    }

    fn restore_windows_cursors(&mut self) {
        self.stop_live();
        let fallback = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|p| p.join("MORPHR").join("previous-cursors.reg"));
        if let Some(backup) = self.backup_file.as_ref().or(fallback.as_ref()) {
            let backup_text = backup.to_string_lossy().into_owned();
            let result = run_registry(&["import", &backup_text]);
            if matches!(result, Ok(s) if s.success()) {
                unsafe {
                    SystemParametersInfoW(0x0057, 0, std::ptr::null_mut(), 0);
                }
                #[cfg(windows)]
                ensure_cursor_visible();
                self.status = "Vorherige Windows-Cursor wurden wiederhergestellt.".to_owned();
                return;
            }
        }
        self.status =
            "Keine MORPHR-Sicherung gefunden oder Wiederherstellung fehlgeschlagen.".to_owned();
    }

    fn stop_live(&mut self) {
        let was_live = self.live_enabled;
        self.live_enabled = false;
        self.shared.paused.store(false, Ordering::Relaxed);
        if let Some(background) = &self.background {
            background.live_active.store(false, Ordering::Relaxed);
            if let Ok(mut engine) = background.live_engine.lock() {
                *engine = None;
            }
        }
        if was_live {
            let restored = self
                .backup_file
                .as_deref()
                .is_some_and(restore_saved_cursor_settings);
            if !restored {
                unsafe { SystemParametersInfoW(0x0057, 0, std::ptr::null_mut(), 0) };
                ensure_cursor_visible();
            }
            if let Some(marker) = self.blank_cursor_marker.take() {
                let _ = std::fs::remove_file(marker);
            }
        }
        self.current_shape = None;
    }

    fn poll_asset_preload(&mut self) {
        let Some(receiver) = self.asset_loader.as_ref() else {
            return;
        };
        let received = receiver.try_recv();
        if matches!(received, Err(mpsc::TryRecvError::Empty)) {
            return;
        }
        self.asset_loader = None;
        if let Some(task) = self.asset_task.take() {
            self.loading.end(task);
        }
        match received {
            Ok(Ok(assets)) => {
                Arc::make_mut(&mut self.assets).extend(assets);
                self.status =
                    "Vorbereitung abgeschlossen. Windows-Cursor werden angewendet …".to_owned();
                // Der Ladebildschirm bleibt nahtlos stehen, bis das Anwenden fertig ist.
                self.request_deferred(Deferred::Apply);
            }
            Ok(Err(error)) => self.status = format!("Cursor konnten nicht vorbereitet werden: {error}"),
            Err(_) => self.status = "Vorbereitung der Cursor wurde unerwartet beendet.".to_owned(),
        }
    }

    /// Meldet blockierende Arbeit an: Der Ladebildschirm wird sofort gezeigt und die Arbeit
    /// läuft im nächsten Bild (erst dann ist er schon gezeichnet).
    fn request_deferred(&mut self, what: Deferred) {
        if self.deferred.is_some() {
            return;
        }
        let label = match what {
            Deferred::Apply => "Windows-Cursor werden angewendet …",
            Deferred::Restore => "Original-Cursor werden wiederhergestellt …",
        };
        self.deferred_task = Some(self.loading.begin(label, true));
        self.deferred = Some(what);
        self.deferred_ready = false;
    }

    /// Führt aufgeschobene Arbeit aus, sobald der Ladebildschirm gezeichnet wurde.
    fn run_deferred(&mut self) {
        if !self.deferred_ready {
            return;
        }
        let Some(what) = self.deferred.take() else {
            return;
        };
        self.deferred_ready = false;
        match what {
            Deferred::Apply => self.apply_windows_cursors(),
            Deferred::Restore => self.restore_windows_cursors(),
        }
        if let Some(task) = self.deferred_task.take() {
            self.loading.end(task);
        }
    }

    /// Cursor-ZIP im Hintergrund öffnen (Fenster bleibt bedienbar, Ladebildschirm optional).
    fn start_zip_load(&mut self, ctx: &egui::Context, path: PathBuf, startup: Option<Config>) {
        if let Some((task, _)) = self.zip_loader.take() {
            self.loading.end(task);
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let task = self.loading.begin(format!("Cursor-Pack wird geladen: {name}"), false);
        self.startup_config = startup;
        self.status = "Cursor-Pack wird geladen …".to_owned();
        let (sender, receiver) = mpsc::channel();
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            // Eine Kopie im Paketordner behalten (Autostart, Umschalten); gelesen wird die Kopie.
            let path = adopt_pack(&path);
            let result = read_zip(&path);
            let _ = sender.send((path, result));
            repaint.request_repaint();
        });
        self.zip_loader = Some((task, receiver));
    }

    fn poll_zip_load(&mut self, ctx: &egui::Context) {
        let Some((task, receiver)) = self.zip_loader.as_ref() else {
            return;
        };
        let task = *task;
        let received = receiver.try_recv();
        if matches!(received, Err(mpsc::TryRecvError::Empty)) {
            return;
        }
        self.zip_loader = None;
        self.loading.end(task);
        let reapply_live = std::mem::take(&mut self.reapply_live_after_zip);
        match received {
            Ok((path, Ok((archive, entries)))) if !entries.is_empty() => {
                self.finish_zip_load(ctx, path, archive, entries);
                if std::mem::take(&mut self.resume_live) && !self.live_enabled {
                    // Nach einem Update lief der Live-Morph vorher: gleich wieder starten.
                    self.request_deferred(Deferred::Apply);
                }
                if reapply_live && self.live_enabled {
                    // Live-Morph lief: mit den Cursorn des neuen Pakets neu anwenden.
                    self.stop_live();
                    self.request_deferred(Deferred::Apply);
                }
                if let Some(config) = self.startup_config.take() {
                    self.restore_selection(&config);
                }
                // Das gewählte Paket gleich merken (nicht erst beim nächsten Takt).
                self.save_config_now();
            }
            Ok((_, Ok(_))) => {
                self.startup_config = None;
                self.status = "Das ZIP enthält keine Cursor-Dateien (.ani, .cur, .ico, .png).".to_owned();
            }
            Ok((_, Err(error))) => {
                self.startup_config = None;
                self.status = format!("ZIP konnte nicht geöffnet werden: {error}");
            }
            Err(_) => {
                self.startup_config = None;
                self.status = "Das Laden des ZIPs wurde unerwartet beendet.".to_owned();
            }
        }
    }

    /// Lädt die zwei Cursor der Vorschau im Hintergrund nach.
    fn poll_pair_load(&mut self, ctx: &egui::Context) {
        let Some(loader) = self.pair_loader.as_ref() else {
            return;
        };
        let received = loader.receiver.try_recv();
        if matches!(received, Err(mpsc::TryRecvError::Empty)) {
            return;
        }
        let Some(loader) = self.pair_loader.take() else {
            return;
        };
        self.loading.end(loader.task);
        // Eine inzwischen geänderte Auswahl macht das Ergebnis überflüssig.
        let current = (
            self.entries.get(self.source).map(|e| e.zip_index),
            self.entries.get(self.target).map(|e| e.zip_index),
        );
        let still_wanted = current == (Some(loader.pair.0), Some(loader.pair.1));
        match received {
            Ok(Ok(items)) => {
                Arc::make_mut(&mut self.assets).extend(items);
                if still_wanted {
                    self.status =
                        format!("Cursor bereit. Übergangsdauer: {:.2} Sekunden.", self.duration);
                    self.texture_dirty = true;
                    self.last_progress = 0.0;
                }
            }
            Ok(Err(error)) => {
                if still_wanted {
                    self.status = format!("Cursor konnte nicht geladen werden: {error}");
                }
            }
            Err(_) => self.status = "Das Laden der Cursor wurde unerwartet beendet.".to_owned(),
        }
        ctx.request_repaint();
    }

    fn cursor_data_bytes(&self) -> usize {
        let prepared: usize = self
            .assets
            .values()
            .flat_map(|asset| asset.frames.iter())
            .map(|frame| frame.compressed_rgba.len() + frame.compressed_sdf.len())
            .sum();
        prepared
            + self.source_frame.rgba.len()
            + self.source_frame.sdf.len()
            + self.source_next_frame.rgba.len()
            + self.source_next_frame.sdf.len()
            + self.target_frame.rgba.len()
            + self.target_frame.sdf.len()
            + self.target_next_frame.rgba.len()
            + self.target_next_frame.sdf.len()
    }

    // ---- Cursor-Pakete (Bibliothek) ------------------------------------------------------

    /// Liest nur die Liste der Pakete neu ein (ohne Vorschaubilder).
    fn reload_pack_list(&mut self) {
        if let Some(dir) = packs_dir() {
            // Vorschau-Dateien ohne Paket und alte halbe Kopien löschen.
            packs::clean_orphans(&dir);
        }
        self.packs = packs_dir().map(|dir| packs::list_packs(&dir)).unwrap_or_default();
        self.pack_folders = packs_dir().map(|dir| packs::list_folders(&dir)).unwrap_or_default();
        if !self.pack_folder.is_empty() && !self.pack_folders.contains(&self.pack_folder) {
            self.pack_folder.clear();
        }
        self.packs_loaded = true;
    }

    /// Liest den Paketordner neu ein und startet die Vorschaubilder für neue Pakete.
    fn reload_packs(&mut self, ctx: &egui::Context) {
        self.reload_pack_list();
        let known: Vec<PathBuf> = self.packs.iter().map(|pack| pack.path.clone()).collect();
        self.pack_thumbs.retain(|path, _| known.contains(path));
        self.start_pack_thumbs(ctx);
    }

    /// Ein Hintergrund-Thread liefert die Vorschaubilder nacheinander (Cache-Datei oder ZIP).
    fn start_pack_thumbs(&mut self, ctx: &egui::Context) {
        if self.pack_thumb_rx.is_some() {
            return;
        }
        let todo: Vec<PathBuf> = self
            .packs
            .iter()
            .filter(|pack| !self.pack_thumbs.contains_key(&pack.path))
            .map(|pack| pack.path.clone())
            .collect();
        if todo.is_empty() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            for path in todo {
                let thumbs = load_or_make_thumbs(&path).unwrap_or_default();
                if sender.send((path, thumbs)).is_err() {
                    break;
                }
                repaint.request_repaint();
            }
        });
        self.pack_thumb_rx = Some(receiver);
    }

    fn poll_pack_thumbs(&mut self, ctx: &egui::Context) {
        let Some(receiver) = self.pack_thumb_rx.as_ref() else {
            return;
        };
        let mut received = Vec::new();
        let mut finished = false;
        loop {
            match receiver.try_recv() {
                Ok(item) => received.push(item),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    finished = true;
                    break;
                }
            }
        }
        for (path, thumbs) in received {
            let textures = thumbs_to_textures(ctx, &format!("pack-thumb-{}", path.display()), &thumbs);
            // Auch eine leere Liste merken: das Paket hat keine Vorschau und wird nicht erneut versucht.
            self.pack_thumbs.insert(path, textures);
        }
        if finished {
            self.pack_thumb_rx = None;
            // Pakete, die während des Laufs dazukamen.
            self.start_pack_thumbs(ctx);
        }
    }

    /// Lädt die Animationen des Pakets unter der Maus im Hintergrund und gibt zurück, wie viele
    /// Sekunden die Maus schon darüber ist.
    fn update_pack_anim(&mut self, ctx: &egui::Context, path: &Path) -> f32 {
        let now = ctx.input(|i| i.time);
        if self.pack_anim.as_ref().is_none_or(|anim| anim.path != path) {
            let (sender, receiver) = mpsc::channel();
            let repaint = ctx.clone();
            let job = path.to_path_buf();
            std::thread::spawn(move || {
                // Fehler sind unkritisch: dann bleiben die Standbilder stehen.
                let _ = for_each_pack_cursor(&job, |_, bytes| {
                    let Some((frames, steps)) = make_thumb_animation(bytes) else {
                        return Some(false);
                    };
                    sender.send((frames, steps)).ok()?;
                    repaint.request_repaint();
                    Some(true)
                });
            });
            self.pack_anim = Some(PackAnim {
                path: path.to_path_buf(),
                cursors: Vec::new(),
                receiver: Some(receiver),
                since: None,
            });
        }
        let Some(anim) = self.pack_anim.as_mut() else {
            return 0.0;
        };
        if let Some(receiver) = anim.receiver.as_ref() {
            loop {
                match receiver.try_recv() {
                    Ok((frames, steps)) => {
                        let prefix = format!("pack-anim-{}", anim.cursors.len());
                        let frames =
                            thumbs_to_textures(ctx, &prefix, &frames).into_iter().map(|t| t.texture).collect();
                        anim.cursors.push(PackAnimTex { frames, steps });
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        anim.receiver = None;
                        break;
                    }
                }
            }
        }
        (now - *anim.since.get_or_insert(now)) as f32
    }

    /// Anderes Paket aus der Bibliothek laden; läuft Live-Morph, wird es danach neu angewendet.
    fn switch_pack(&mut self, ctx: &egui::Context, path: PathBuf) {
        if self.zip_path.as_deref() == Some(path.as_path()) || self.zip_loader.is_some() {
            return;
        }
        self.reapply_live_after_zip = self.live_enabled;
        self.start_zip_load(ctx, path, None);
    }

    /// Dialog: ein oder mehrere ZIPs wählen und im Hintergrund in die Bibliothek kopieren.
    fn add_packs(&mut self, ctx: &egui::Context) {
        if self.pack_add.is_some() {
            return;
        }
        let Some(files) = rfd::FileDialog::new()
            .add_filter("Cursor-ZIP", &["zip"])
            .pick_files()
        else {
            return;
        };
        let Some(dir) = packs_dir() else {
            self.pack_message = "LOCALAPPDATA ist nicht verfügbar.".to_owned();
            return;
        };
        let files: Vec<PathBuf> = files.into_iter().take(20).collect();
        let task = self.loading.begin("Cursor-Pakete werden hinzugefügt …", false);
        let (sender, receiver) = mpsc::channel();
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            let results: Vec<Result<PathBuf, String>> = files
                .iter()
                .map(|file| {
                    let name = file
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let copy = packs::import_pack(&dir, file).map_err(|e| format!("{name}: {e}"))?;
                    match read_zip(&copy) {
                        Ok((_, entries)) if !entries.is_empty() => Ok(copy),
                        Ok(_) => {
                            packs::remove_pack(&dir, &copy);
                            Err(format!("{name}: enthält keine Cursor-Dateien"))
                        }
                        Err(error) => {
                            packs::remove_pack(&dir, &copy);
                            Err(format!("{name}: kein gültiges ZIP ({error})"))
                        }
                    }
                })
                .collect();
            let _ = sender.send(results);
            repaint.request_repaint();
        });
        self.pack_add = Some((task, receiver));
    }

    fn poll_pack_add(&mut self, ctx: &egui::Context) {
        let Some((task, receiver)) = self.pack_add.as_ref() else {
            return;
        };
        let task = *task;
        let received = receiver.try_recv();
        if matches!(received, Err(mpsc::TryRecvError::Empty)) {
            return;
        }
        self.pack_add = None;
        self.loading.end(task);
        self.packs_loaded = false;
        let Ok(results) = received else {
            self.pack_message = "Das Hinzufügen wurde unerwartet beendet.".to_owned();
            return;
        };
        let added: Vec<PathBuf> = results.iter().filter_map(|r| r.as_ref().ok().cloned()).collect();
        let errors: Vec<String> = results.into_iter().filter_map(|r| r.err()).collect();
        let mut message = match added.len() {
            0 => String::new(),
            1 => "1 Paket hinzugefügt.".to_owned(),
            n => format!("{n} Pakete hinzugefügt."),
        };
        if !errors.is_empty() {
            if !message.is_empty() {
                message.push(' ');
            }
            message.push_str(&format!("Nicht hinzugefügt: {}", errors.join("; ")));
        }
        self.pack_message = message;
        // Ist noch gar kein Paket geladen, das erste neue gleich öffnen.
        if self.entries.is_empty() && self.zip_loader.is_none() {
            if let Some(first) = added.into_iter().next() {
                self.start_zip_load(ctx, first, None);
            }
        }
        ctx.request_repaint();
    }

    /// Liest die Ordnerliste von GitHub im Hintergrund. `rel` = Ordner relativ zu `CursorPacks`
    /// (`""` = oberste Ebene). Eine Anfrage pro Ordner; Ergebnisse bleiben bis zum Programmende.
    fn start_pack_listing(&mut self, ctx: &egui::Context, rel: String) {
        if self.pack_listing.is_some() || !packdl::is_safe_rel(&rel) {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let repaint = ctx.clone();
        let path = rel.clone();
        std::thread::spawn(move || {
            let _ = sender.send(packdl::fetch_listing(APP_VERSION, &path));
            repaint.request_repaint();
        });
        self.pack_listing = Some((rel, receiver));
    }

    /// Lädt von selbst, was für die Filter noch fehlt: erst die oberste Ebene, dann jeden Ordner.
    /// Immer nur eine Anfrage zugleich.
    fn load_pack_catalog(&mut self, ctx: &egui::Context) {
        if self.pack_listing.is_some() {
            return;
        }
        let next = if self.pack_root_fetched {
            packdl::next_unloaded(&self.pack_listings, &self.pack_failed, &self.pack_filter)
        } else {
            (!self.pack_failed.contains("")).then(String::new)
        };
        if let Some(rel) = next {
            self.start_pack_listing(ctx, rel);
        }
    }

    /// „Aktualisieren“: vergisst alle Ordnerlisten, danach werden sie neu geladen.
    fn reset_pack_catalog(&mut self) {
        if self.pack_listing.is_some() {
            return;
        }
        self.pack_listings.retain(|rel, _| rel.is_empty());
        self.pack_listings.insert(String::new(), packdl::Listing { packs: packdl::builtin(), dirs: Vec::new(), tags: Default::default() });
        self.pack_root_fetched = false;
        self.pack_failed.clear();
    }

    /// „Alle installieren“: lädt die übergebenen Pakete nacheinander (nur eines gleichzeitig).
    fn start_pack_batch(&mut self, ctx: &egui::Context, packs: Vec<packdl::OnlinePack>) {
        if self.pack_dl.is_some() || !self.pack_queue.is_empty() || packs.is_empty() {
            return;
        }
        self.pack_queue_total = packs.len();
        self.pack_queue_ok = 0;
        self.pack_queue_failed.clear();
        self.pack_queue = packs.into();
        self.advance_pack_queue(ctx);
    }

    /// Startet das nächste Paket der Warteschlange oder schreibt die Zusammenfassung.
    fn advance_pack_queue(&mut self, ctx: &egui::Context) {
        while let Some(next) = self.pack_queue.pop_front() {
            let position = self.pack_queue_total - self.pack_queue.len();
            let name = next.library_name();
            self.start_pack_download(ctx, next);
            if self.pack_dl.is_some() {
                self.pack_message =
                    format!("„{name}“ wird heruntergeladen … ({position} von {})", self.pack_queue_total);
                return;
            }
            self.pack_queue_failed.push(name);
        }
        if self.pack_queue_total == 0 {
            return;
        }
        let total = self.pack_queue_total;
        let ok = self.pack_queue_ok;
        let mut message = if ok == total {
            format!("Alle {total} Pakete installiert. Klicke oben auf eine Kachel, um eines zu verwenden.")
        } else {
            format!("{ok} von {total} Paketen installiert.")
        };
        if !self.pack_queue_failed.is_empty() {
            message.push_str(&format!(" Nicht geladen: {}", self.pack_queue_failed.join("; ")));
        }
        self.pack_message = message;
        self.pack_queue_total = 0;
        self.pack_queue_ok = 0;
        self.pack_queue_failed.clear();
    }

    /// Lädt ein Paket von GitHub, prüft es und legt es in der Bibliothek ab.
    fn start_pack_download(&mut self, ctx: &egui::Context, pack: packdl::OnlinePack) {
        if self.pack_dl.is_some() {
            return;
        }
        let Some(dir) = packs_dir() else {
            self.pack_message = "LOCALAPPDATA ist nicht verfügbar.".to_owned();
            return;
        };
        if !packdl::is_safe_file(&pack.file) || !packdl::is_safe_url(&pack.url) {
            self.pack_message = "Unerwarteter Paketname oder unerwartete Adresse.".to_owned();
            return;
        }
        let done = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let (sender, receiver) = mpsc::channel();
        let repaint = ctx.clone();
        let progress = Arc::clone(&done);
        let job = pack.clone();
        std::thread::spawn(move || {
            let result = (|| -> Result<PathBuf, String> {
                let temp = std::env::temp_dir().join("MORPHR-Packs");
                let _ = std::fs::remove_dir_all(&temp);
                std::fs::create_dir_all(&temp).map_err(|e| format!("Temp-Ordner nicht beschreibbar ({e})"))?;
                let mut clean = packs::sanitize_pack_name(&job.library_name());
                if clean.is_empty() {
                    clean = "Paket".to_owned();
                }
                let file = temp.join(format!("{clean}.zip"));
                let outcome = (|| {
                    packdl::download(&job.url, &file, packdl::MAX_BYTES, &progress, &|| repaint.request_repaint())?;
                    match read_zip(&file) {
                        Ok((_, entries)) if !entries.is_empty() => {}
                        Ok(_) => return Err("Das Paket enthält keine Cursor-Dateien.".to_owned()),
                        Err(error) => return Err(format!("Kein gültiges ZIP ({error})")),
                    }
                    packs::import_pack(&dir, &file)
                })();
                let _ = std::fs::remove_dir_all(&temp);
                outcome
            })();
            let _ = sender.send(result);
            repaint.request_repaint();
        });
        let shown = pack.library_name();
        self.pack_message = format!("„{shown}“ wird heruntergeladen …");
        self.pack_dl = Some(PackDownload { name: shown, done, total: pack.size, rx: receiver });
    }

    /// Startet für das erste Paket der Liste, dessen Vorschau fehlt, den Download der kleinsten
    /// Fassung. Von selbst nur bis `AUTO_PREVIEW_BYTES`; größere erst nach Klick. Immer nur eines.
    fn schedule_online_previews(&mut self, ctx: &egui::Context, groups: &[packdl::PackGroup], installed: &[String]) {
        if self.online_preview_job.is_some() {
            return;
        }
        for group in groups {
            // Von installierten Paketen gibt es die Vorschau schon (aus der Bibliothek).
            if group.is_installed(installed) {
                continue;
            }
            let variant = group.preview_variant();
            if self.online_previews.contains_key(&variant.url) {
                continue;
            }
            let small = variant.size.is_some_and(|size| size <= packdl::AUTO_PREVIEW_BYTES);
            if small || self.online_preview_asked.contains(&variant.url) {
                self.start_online_preview(ctx, variant.clone());
                return;
            }
        }
    }

    /// Lädt das ZIP in den Temp-Ordner, erzeugt daraus die Vorschaubilder und löscht das ZIP
    /// sofort wieder (auch bei Fehlern). Es bleibt nichts auf der Festplatte zurück.
    fn start_online_preview(&mut self, ctx: &egui::Context, pack: packdl::OnlinePack) {
        if self.online_preview_job.is_some() {
            return;
        }
        if !packdl::is_safe_file(&pack.file) || !packdl::is_safe_url(&pack.url) {
            self.online_previews.insert(pack.url, OnlinePreview::Failed("Unerwartete Adresse".to_owned()));
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let repaint = ctx.clone();
        let job = pack.clone();
        std::thread::spawn(move || {
            let result = (|| -> Result<Vec<packs::Thumb>, String> {
                let temp = std::env::temp_dir().join("MORPHR-Preview");
                let _ = std::fs::remove_dir_all(&temp);
                std::fs::create_dir_all(&temp).map_err(|e| format!("Temp-Ordner nicht beschreibbar ({e})"))?;
                let file = temp.join("vorschau.zip");
                let progress = Arc::new(std::sync::atomic::AtomicU64::new(0));
                let outcome = packdl::download(&job.url, &file, packdl::MAX_PREVIEW_BYTES, &progress, &|| {})
                    .and_then(|()| make_thumbs(&file));
                let _ = std::fs::remove_dir_all(&temp);
                outcome
            })();
            let _ = sender.send(result);
            repaint.request_repaint();
        });
        self.online_previews.insert(pack.url.clone(), OnlinePreview::Loading);
        self.online_preview_job = Some((pack.url, receiver));
    }

    fn poll_online_previews(&mut self, ctx: &egui::Context) {
        let Some((url, receiver)) = self.online_preview_job.as_ref() else {
            return;
        };
        let received = receiver.try_recv();
        if matches!(received, Err(mpsc::TryRecvError::Empty)) {
            return;
        }
        let url = url.clone();
        self.online_preview_job = None;
        let state = match received {
            Ok(Ok(thumbs)) => {
                OnlinePreview::Ready(thumbs_to_textures(ctx, &format!("online-thumb-{url}"), &thumbs))
            }
            Ok(Err(message)) => OnlinePreview::Failed(message),
            Err(_) => OnlinePreview::Failed("Vorschau unerwartet beendet".to_owned()),
        };
        self.online_previews.insert(url, state);
        ctx.request_repaint();
    }

    fn poll_pack_online(&mut self, ctx: &egui::Context) {
        if let Some((rel, receiver)) = self.pack_listing.as_ref() {
            let rel = rel.clone();
            let received = receiver.try_recv();
            if !matches!(received, Err(mpsc::TryRecvError::Empty)) {
                self.pack_listing = None;
                match received {
                    Ok(Ok(mut found)) => {
                        if rel.is_empty() {
                            // „Fluids Blue“ bleibt immer in der Liste, auch wenn GitHub es nicht nennt.
                            found.packs = packdl::merge(packdl::builtin(), found.packs);
                        }
                        if rel.is_empty() {
                            self.pack_root_fetched = true;
                            // Den gewählten Ordner gibt es nicht mehr: zurück zu „Alle“.
                            if !self.pack_filter.starts_with('#') && !found.dirs.iter().any(|d| d.name == self.pack_filter) {
                                self.pack_filter.clear();
                            }
                        }
                        self.pack_listings.insert(rel, found);
                    }
                    Ok(Err(message)) => {
                        self.pack_failed.insert(rel);
                        self.pack_message = format!("Suche nicht möglich: {message}");
                    }
                    Err(_) => {
                        self.pack_failed.insert(rel);
                        self.pack_message = "Die Suche wurde unerwartet beendet.".to_owned();
                    }
                }
            }
        }
        let Some(download) = self.pack_dl.as_ref() else {
            return;
        };
        let received = download.rx.try_recv();
        if matches!(received, Err(mpsc::TryRecvError::Empty)) {
            return;
        }
        let name = download.name.clone();
        self.pack_dl = None;
        self.packs_loaded = false;
        let batch = self.pack_queue_total > 0;
        match received {
            Ok(Ok(path)) => {
                if batch {
                    self.pack_queue_ok += 1;
                }
                // Ist noch gar kein Paket geladen, das neue gleich öffnen.
                if self.entries.is_empty() && self.zip_loader.is_none() {
                    self.pack_message = format!("„{name}“ heruntergeladen und geöffnet.");
                    self.start_zip_load(ctx, path, None);
                } else if !batch {
                    self.pack_message = format!("„{name}“ heruntergeladen. Klicke auf die Kachel, um es zu verwenden.");
                }
            }
            Ok(Err(message)) => {
                if batch {
                    self.pack_queue_failed.push(format!("{name} ({message})"));
                } else {
                    self.pack_message = format!("„{name}“ nicht geladen: {message}");
                }
            }
            Err(_) => {
                if batch {
                    self.pack_queue_failed.push(format!("{name} (Download unerwartet beendet)"));
                } else {
                    self.pack_message = "Der Download wurde unerwartet beendet.".to_owned();
                }
            }
        }
        if batch {
            self.advance_pack_queue(ctx);
        }
        ctx.request_repaint();
    }

    /// Legt einen Unterordner in der Bibliothek an (Name aus dem Eingabefeld).
    fn create_pack_folder(&mut self) {
        let Some(dir) = packs_dir() else { return };
        match packs::create_folder(&dir, &self.pack_new_folder) {
            Ok(name) => {
                self.pack_message = format!("Ordner „{name}“ angelegt.");
                self.pack_new_folder.clear();
            }
            Err(message) => self.pack_message = message,
        }
        self.packs_loaded = false;
    }

    /// Löscht einen leeren Unterordner.
    fn delete_pack_folder(&mut self, name: &str) {
        let Some(dir) = packs_dir() else { return };
        self.pack_message = match packs::delete_folder(&dir, name) {
            Ok(()) => format!("Ordner „{name}“ gelöscht."),
            Err(message) => message,
        };
        if self.pack_folder == name {
            self.pack_folder.clear();
        }
        self.packs_loaded = false;
    }

    /// Verschiebt ein Paket in einen Ordner der Bibliothek (`""` = Hauptordner).
    fn move_pack_to(&mut self, path: &Path, folder: &str) {
        self.pack_moving = None;
        // Das geöffnete Paket ist unter Windows gesperrt und lässt sich nicht verschieben.
        if self.zip_path.as_deref() == Some(path) {
            self.pack_message = "Das aktive Paket kann nicht verschoben werden. Wechsle zuerst zu einem anderen.".to_owned();
            return;
        }
        let Some(dir) = packs_dir() else { return };
        self.pack_message = match packs::move_pack(&dir, path, folder) {
            Ok(new_path) => {
                let target = if folder.is_empty() { "den Hauptordner".to_owned() } else { format!("den Ordner „{folder}“") };
                let name = new_path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                format!("„{name}“ liegt jetzt in {target}.")
            }
            Err(message) => message,
        };
        self.pack_thumbs.remove(path);
        self.pack_anim = None;
        if self.pack_hover.as_deref() == Some(path) {
            self.pack_hover = None;
        }
        self.packs_loaded = false;
    }

    fn remove_pack_file(&mut self, path: &Path) {
        // Das geöffnete Paket lässt sich unter Windows nicht löschen und wird auch gebraucht.
        if self.zip_path.as_deref() == Some(path) {
            self.pack_message = "Das aktive Paket kann nicht entfernt werden. Wechsle zuerst zu einem anderen.".to_owned();
            return;
        }
        let removed = packs_dir().is_some_and(|dir| packs::remove_pack(&dir, path));
        self.pack_message = if removed {
            "Paket entfernt.".to_owned()
        } else {
            "Paket konnte nicht entfernt werden.".to_owned()
        };
        self.pack_thumbs.remove(path);
        self.pack_anim = None;
        if self.pack_hover.as_deref() == Some(path) {
            self.pack_hover = None;
        }
        self.packs_loaded = false;
    }

    // ---- Profile teilen: Export / Import --------------------------------------------------

    fn export_profile_dialog(&mut self, name: &str, profile: &Profile) {
        let clean = config::sanitize_profile_name(name);
        let file_name = if clean.is_empty() { "MORPHR-Profil".to_owned() } else { clean };
        let Some(path) = rfd::FileDialog::new()
            .add_filter("MORPHR-Profil", &["ini"])
            .set_file_name(format!("{file_name}.ini"))
            .save_file()
        else {
            return;
        };
        let path = if path.extension().is_none() { path.with_extension("ini") } else { path };
        self.profile_message = match std::fs::write(&path, config::export_text(name, profile)) {
            Ok(()) => format!("Profil „{name}“ exportiert: {}", path.display()),
            Err(error) => format!("Export fehlgeschlagen: {error}"),
        };
    }

    /// Alle eigenen Profile in einen Ordner schreiben; vorhandene Dateien bleiben unberührt.
    fn export_all_profiles_dialog(&mut self) {
        let custom: Vec<(String, Profile)> = self
            .profiles
            .iter()
            .filter(|(_, _, builtin)| !*builtin)
            .map(|(name, profile, _)| (name.clone(), *profile))
            .collect();
        if custom.is_empty() {
            self.profile_message = "Es gibt noch keine eigenen Profile zum Exportieren.".to_owned();
            return;
        }
        let Some(folder) = rfd::FileDialog::new().pick_folder() else {
            return;
        };
        let (mut written, mut skipped) = (0usize, 0usize);
        for (name, profile) in &custom {
            let path = folder.join(format!("{}.ini", config::sanitize_profile_name(name)));
            let file = std::fs::OpenOptions::new().write(true).create_new(true).open(&path);
            match file {
                Ok(mut file) => {
                    if file.write_all(config::export_text(name, profile).as_bytes()).is_ok() {
                        written += 1;
                    } else {
                        skipped += 1;
                    }
                }
                Err(_) => skipped += 1,
            }
        }
        self.profile_message = if skipped == 0 {
            format!("{written} Profile exportiert nach {}", folder.display())
        } else {
            format!(
                "{written} Profile exportiert, {skipped} übersprungen (Datei gab es schon oder war nicht schreibbar)."
            )
        };
    }

    /// Dialog: eine oder mehrere Profil-Dateien wählen; jede wird als eigenes Profil gespeichert.
    fn import_profiles_dialog(&mut self) {
        let Some(files) = rfd::FileDialog::new()
            .add_filter("MORPHR-Profil", &["ini"])
            .pick_files()
        else {
            return;
        };
        let Some(dir) = profiles_dir() else {
            self.profile_message = "LOCALAPPDATA ist nicht verfügbar.".to_owned();
            return;
        };
        let mut imported: Vec<String> = Vec::new();
        let mut errors: Vec<String> = Vec::new();
        for file in files.iter().take(20) {
            let label = file
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let result = (|| -> Result<String, String> {
                let meta = std::fs::metadata(file).map_err(|e| e.to_string())?;
                if meta.len() > config::IMPORT_MAX_BYTES {
                    return Err("Datei ist zu groß für ein Profil".to_owned());
                }
                let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
                let profile = config::import_profile_text(&String::from_utf8_lossy(&bytes))?;
                let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                let name = config::unique_profile_name(&dir, &stem)
                    .or_else(|| config::unique_profile_name(&dir, "Importiert"))
                    .ok_or_else(|| "kein freier Profilname".to_owned())?;
                config::save_profile(&dir, &name, &profile).map_err(|e| e.to_string())
            })();
            match result {
                Ok(name) => imported.push(name),
                Err(error) => errors.push(format!("{label}: {error}")),
            }
        }
        let mut message = match imported.len() {
            0 => String::new(),
            1 => format!("Profil „{}“ importiert. Mit „Anwenden“ übernehmen.", imported[0]),
            n => format!("{n} Profile importiert ({}). Mit „Anwenden“ übernehmen.", imported.join(", ")),
        };
        if !errors.is_empty() {
            if !message.is_empty() {
                message.push(' ');
            }
            message.push_str(&format!("Nicht importiert: {}", errors.join("; ")));
        }
        self.profile_message = message;
        if !imported.is_empty() {
            self.reload_profiles();
        }
    }

    fn open_zip(&mut self, ctx: &egui::Context) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Cursor-ZIP", &["zip"])
            .pick_file()
        else {
            return;
        };
        self.start_zip_load(ctx, path, None);
    }

    /// Synchrones Laden (nur für den unsichtbaren Autostart, wo kein Fenster zeichnet).
    fn load_zip(&mut self, ctx: &egui::Context, path: PathBuf) -> bool {
        let path = adopt_pack(&path);
        match read_zip(&path) {
            Ok((archive, entries)) if !entries.is_empty() => {
                self.finish_zip_load(ctx, path, archive, entries);
                true
            }
            Ok(_) => {
                self.status = "Das ZIP enthält keine Cursor-Dateien (.ani, .cur, .ico, .png).".to_owned();
                false
            }
            Err(error) => {
                self.status = format!("ZIP konnte nicht geöffnet werden: {error}");
                false
            }
        }
    }

    fn finish_zip_load(
        &mut self,
        ctx: &egui::Context,
        path: PathBuf,
        archive: ZipArchive<File>,
        entries: Vec<CursorEntry>,
    ) {
        self.archive = Some(archive);
        self.zip_path = Some(path.clone());
        self.zip_text = path.to_string_lossy().into_owned();
        self.packs_loaded = false;
        self.entries = entries;
        self.source = 0;
        self.target = usize::from(self.entries.len() > 1);
        Arc::make_mut(&mut self.assets).clear();
        self.asset_loader = None;
        if let Some(task) = self.asset_task.take() {
            self.loading.end(task);
        }
        if let Some(loader) = self.pair_loader.take() {
            self.loading.end(loader.task);
        }
        self.attempted_pair = None;
        self.playing_since = None;
        self.texture = None;
        self.preview_key = None;
        self.reverse = false;
        self.loop_at = None;
        self.status = format!("{} Cursors gefunden.", self.entries.len());
        ctx.request_repaint();
    }

    /// Lädt alle Cursorformen sofort (für den Autostart ohne sichtbares Fenster).
    fn preload_assets_sync(&mut self) {
        let indices: Vec<usize> = self.entries.iter().map(|entry| entry.zip_index).collect();
        for index in indices {
            if self.assets.contains_key(&index) {
                continue;
            }
            let Some(archive) = self.archive.as_mut() else {
                return;
            };
            match load_cursor(archive, index) {
                Ok(asset) => {
                    Arc::make_mut(&mut self.assets).insert(index, asset);
                }
                Err(error) => {
                    self.status = format!("Cursor konnte nicht vorbereitet werden: {error}");
                    return;
                }
            }
        }
    }

    fn apply_config(&mut self, config: &Config) {
        if let Ok(mut fx) = self.shared.fx.lock() {
            *fx = config.fx;
        }
        if let Ok(mut physics) = self.shared.physics.lock() {
            *physics = config.physics;
        }
        if let Ok(mut keys) = self.shared.hotkeys.lock() {
            *keys = (config.hotkeys, config.hotkeys_enabled);
        }
        self.shared.hotkey_gen.fetch_add(1, Ordering::Relaxed);
        self.duration = config.duration;
        self.anim_speed = config.anim_speed;
        self.live_fps = config.fps;
        self.vsync = config.vsync;
        self.eco = config.eco;
        self.fullscreen_mode = config.fullscreen;
        self.shared
            .fullscreen_mode
            .store(config.fullscreen.index(), Ordering::Relaxed);
        self.shared.eco_mode.store(config.eco.index(), Ordering::Relaxed);
        self.watchdog_enabled = config.watchdog;
        self.loading_screen = config.loading_screen;
        self.ui_animations = config.ui_animations;
        self.ui_ambient = config.ui_ambient;
        self.snow_on = config.snow;
        self.snow_amount = config.snow_amount;
        self.snow_speed = config.snow_speed;
        self.update_check = config.update_check;
        self.intro_seen = config.intro_seen.clone();
        self.app_rules_enabled = config.app_rules_enabled;
        self.app_rules = config.app_rules.clone();
        self.loading_delay_ms = config.loading_delay_ms.clamp(0.0, 1000.0);
        self.shared.vsync.store(config.vsync, Ordering::Relaxed);
        self.loop_preview = config.loop_preview;
        self.zip_text = config.zip_path.clone();
        self.saved_source = config.source.clone();
        self.saved_target = config.target.clone();
    }

    fn current_config(&self) -> Config {
        let fx = self.shared.fx.lock().map(|g| *g).unwrap_or_default();
        let physics = self.shared.physics.lock().map(|g| *g).unwrap_or_default();
        let (hotkeys, hotkeys_enabled) = self
            .shared
            .hotkeys
            .lock()
            .map(|g| *g)
            .unwrap_or((default_hotkeys(), true));
        Config {
            fx,
            physics,
            duration: self.duration,
            anim_speed: self.anim_speed,
            fps: self.live_fps,
            vsync: self.vsync,
            watchdog: self.watchdog_enabled,
            eco: self.eco,
            fullscreen: self.fullscreen_mode,
            loading_screen: self.loading_screen,
            ui_animations: self.ui_animations,
            ui_ambient: self.ui_ambient,
            snow: self.snow_on,
            snow_amount: self.snow_amount,
            snow_speed: self.snow_speed,
            update_check: self.update_check,
            intro_seen: self.intro_seen.clone(),
            loading_delay_ms: self.loading_delay_ms,
            hotkeys_enabled,
            hotkeys,
            source: self
                .entries
                .get(self.source)
                .map(|entry| entry.name.clone())
                .unwrap_or_else(|| self.saved_source.clone()),
            target: self
                .entries
                .get(self.target)
                .map(|entry| entry.name.clone())
                .unwrap_or_else(|| self.saved_target.clone()),
            zip_path: self.zip_text.clone(),
            loop_preview: self.loop_preview,
            app_rules_enabled: self.app_rules_enabled,
            app_rules: self.app_rules.clone(),
        }
    }

    // ---- Profile -------------------------------------------------------------------------

    fn current_profile(&self) -> Profile {
        Profile::from_config(&self.current_config()).clamped()
    }

    /// Liest mitgelieferte und gespeicherte Profile neu ein.
    fn reload_profiles(&mut self) {
        let mut list: Vec<(String, Profile, bool)> = config::builtin_profiles()
            .into_iter()
            .map(|(name, profile)| (name.to_owned(), profile, true))
            .collect();
        if let Some(dir) = profiles_dir() {
            for name in config::list_profiles(&dir) {
                if list.iter().any(|(existing, _, _)| *existing == name) {
                    continue;
                }
                if let Some(profile) = config::find_profile(&dir, &name) {
                    list.push((name, profile, false));
                }
            }
        }
        self.profiles = list;
        self.profiles_loaded = true;
        self.refresh_active_profile();
    }

    /// Welches Profil entspricht genau den aktuellen Werten? (für Markierung in UI und Tray)
    fn active_profile_name(&self) -> Option<String> {
        let current = self.current_profile();
        self.profiles
            .iter()
            .find(|(_, profile, _)| *profile == current)
            .map(|(name, _, _)| name.clone())
    }

    fn refresh_active_profile(&mut self) {
        self.last_active_check = Instant::now();
        let name = self.active_profile_name().unwrap_or_default();
        if let Ok(mut guard) = self.shared.active_profile.lock() {
            if *guard != name {
                *guard = name;
            }
        }
    }

    /// Wendet ein Profil an (Effekte, Physik, Morph-Zeit, ANI-Tempo, Bildrate).
    fn apply_profile(&mut self, profile: &Profile) {
        let profile = profile.clamped();
        if let Ok(mut fx) = self.shared.fx.lock() {
            *fx = profile.fx;
        }
        if let Ok(mut physics) = self.shared.physics.lock() {
            *physics = profile.physics;
        }
        self.duration = profile.duration;
        self.anim_speed = profile.anim_speed;
        self.live_fps = profile.fps;
        self.vsync = profile.vsync;
        self.shared.vsync.store(profile.vsync, Ordering::Relaxed);
        self.refresh_active_profile();
    }

    fn apply_profile_by_name(&mut self, name: &str) -> bool {
        let Some(dir) = profiles_dir() else {
            return false;
        };
        match config::find_profile(&dir, name) {
            Some(profile) => {
                self.apply_profile(&profile);
                self.profile_message = format!("Profil „{name}“ angewendet.");
                true
            }
            None => {
                self.profile_message = format!("Profil „{name}“ wurde nicht gefunden.");
                false
            }
        }
    }

    fn save_profile_as(&mut self, name: &str, profile: &Profile) {
        let Some(dir) = profiles_dir() else {
            self.profile_message = "LOCALAPPDATA ist nicht verfügbar.".to_owned();
            return;
        };
        match config::save_profile(&dir, name, profile) {
            Ok(saved) => {
                self.profile_message = format!("Profil „{saved}“ gespeichert.");
                self.profile_name_input.clear();
                self.reload_profiles();
            }
            Err(error) => {
                self.profile_message = format!("Profil konnte nicht gespeichert werden: {error}");
            }
        }
    }

    fn delete_profile(&mut self, name: &str) {
        if let Some(dir) = profiles_dir() {
            if config::delete_profile(&dir, name) {
                self.profile_message = format!("Profil „{name}“ gelöscht.");
                self.reload_profiles();
                return;
            }
        }
        self.profile_message = format!("Profil „{name}“ konnte nicht gelöscht werden.");
    }

    // ---- Pro-App-Regeln ------------------------------------------------------------------

    /// Startet (einmal) den Beobachter, der das aktive Programm meldet, sobald es sich ändert.
    /// Er fragt Windows nur ab, solange `app_watch_on` gesetzt ist (alle 0,3 s, sonst schläft er).
    fn ensure_app_watcher(&mut self, ctx: &egui::Context) {
        if self.app_watcher_started {
            return;
        }
        self.app_watcher_started = true;
        let shared = Arc::clone(&self.shared);
        let repaint = ctx.clone();
        let _ = std::thread::Builder::new().name("morphr-app-watch".to_owned()).spawn(move || {
            let mut candidate = String::new();
            let mut confirmations = 0u8;
            let mut published = String::new();
            loop {
                if !shared.app_watch_on.load(Ordering::Relaxed) {
                    // Ruhe: keine Windows-Abfragen; beim Einschalten wird neu gemeldet.
                    candidate.clear();
                    confirmations = 0;
                    published.clear();
                    std::thread::sleep(Duration::from_millis(1000));
                    continue;
                }
                let now = foreground_exe_name().unwrap_or_default();
                if now == candidate {
                    confirmations = confirmations.saturating_add(1).min(2);
                } else {
                    candidate = now;
                    confirmations = 1;
                }
                // Erst melden, wenn das Programm zweimal hintereinander vorn war (Alt+Tab-Flackern).
                if confirmations >= 2 && !candidate.is_empty() && candidate != published {
                    published = candidate.clone();
                    if let Ok(mut guard) = shared.app_foreground.lock() {
                        *guard = published.clone();
                    }
                    shared.app_foreground_gen.fetch_add(1, Ordering::Relaxed);
                    repaint.request_repaint();
                }
                std::thread::sleep(Duration::from_millis(300));
            }
        });
    }

    /// Pro Bild: Beobachter steuern, neue Meldungen lesen, Regeln auswerten.
    fn sync_app_rules(&mut self, ctx: &egui::Context) {
        self.ensure_app_watcher(ctx);
        let rules_live = self.app_rules_enabled && self.live_enabled;
        let want_watch = rules_live || self.tab == Tab::Apps;
        let was_watching = self.shared.app_watch_on.swap(want_watch, Ordering::Relaxed);
        if want_watch && !was_watching {
            // Der Beobachter meldet das aktive Programm gleich neu; bis dahin gilt nichts Altes.
            self.app_fg.clear();
        }
        let generation = self.shared.app_foreground_gen.load(Ordering::Relaxed);
        if generation != self.app_fg_seen_gen {
            self.app_fg_seen_gen = generation;
            let exe = self.shared.app_foreground.lock().map(|g| g.clone()).unwrap_or_default();
            // MORPHR selbst zählt nicht: das Fenster zum Einstellen darf keine Regel beenden.
            if !exe.is_empty() && exe != self.own_exe {
                apprules::remember_recent(&mut self.app_recent, &exe, 8);
                self.app_fg = exe;
            }
        }
        self.evaluate_app_rules(ctx);
    }

    fn evaluate_app_rules(&mut self, ctx: &egui::Context) {
        let enabled = self.app_rules_enabled && self.live_enabled;
        let wanted: Option<apprules::Rule> = if enabled {
            apprules::find_rule(&self.app_rules, &self.app_fg).map(|i| self.app_rules[i].clone())
        } else {
            None
        };
        if self.app_rule_active.is_none() && wanted.is_none() {
            return;
        }
        if let (Some(active), Some(rule)) = (&self.app_rule_active, &wanted) {
            if &active.rule == rule {
                return;
            }
        }
        // Ein Paket wird gerade geladen: im nächsten Bild erneut prüfen.
        if self.zip_loader.is_some() {
            return;
        }
        match wanted {
            Some(rule) => {
                let before = match self.app_rule_active.take() {
                    Some(active) => active.before,
                    None => RuleBefore { profile: self.current_profile(), pack: self.zip_path.clone() },
                };
                self.enter_app_rule(ctx, rule, before);
            }
            None => self.leave_app_rule(ctx),
        }
    }

    fn enter_app_rule(&mut self, ctx: &egui::Context, rule: apprules::Rule, before: RuleBefore) {
        let mut notes: Vec<String> = Vec::new();
        if !self.profiles_loaded {
            self.reload_profiles();
        }
        // Profil: das der Regel, sonst die Werte von vor der Regel.
        let rule_profile = rule.profile.as_ref().and_then(|name| {
            let found = self
                .profiles
                .iter()
                .find(|(existing, _, _)| existing.eq_ignore_ascii_case(name))
                .map(|(_, profile, _)| *profile);
            if found.is_none() {
                notes.push(format!("Profil „{name}“ nicht gefunden"));
            }
            found
        });
        let profile = rule_profile.unwrap_or(before.profile).clamped();
        if profile != self.current_profile() {
            self.apply_profile(&profile);
        }
        let applied_profile = (profile != before.profile.clamped()).then_some(profile);
        // Paket: das der Regel, sonst das von vor der Regel.
        let mut rule_pack: Option<PathBuf> = None;
        if let Some(name) = &rule.pack {
            self.reload_pack_list();
            match self.packs.iter().find(|pack| pack.name.eq_ignore_ascii_case(name)) {
                Some(pack) => rule_pack = Some(pack.path.clone()),
                None => notes.push(format!("Paket „{name}“ nicht gefunden")),
            }
        }
        if let Some(path) = rule_pack.clone().or_else(|| before.pack.clone()) {
            if self.zip_path.as_deref() != Some(path.as_path()) && path.exists() {
                self.switch_pack(ctx, path);
            }
        }
        let applied_pack = rule_pack.filter(|path| Some(path) != before.pack.as_ref());
        self.app_rules_message = if notes.is_empty() {
            format!("Regel für {} ist aktiv.", rule.exe)
        } else {
            format!("Regel für {}: {}.", rule.exe, notes.join("; "))
        };
        self.app_rule_active = Some(ActiveRule { rule, before, applied_profile, applied_pack });
        self.refresh_active_profile();
    }

    /// Stellt Profil und Paket von vor der Regel wieder her, aber nur, was die Regel selbst
    /// eingestellt hat und was seitdem nicht von Hand geändert wurde.
    fn leave_app_rule(&mut self, ctx: &egui::Context) {
        let Some(active) = self.app_rule_active.take() else {
            return;
        };
        if let Some(applied) = active.applied_profile {
            if self.current_profile() == applied {
                self.apply_profile(&active.before.profile);
            }
        }
        if let (Some(applied), Some(before)) = (&active.applied_pack, &active.before.pack) {
            if self.zip_path.as_deref() == Some(applied.as_path()) && before.exists() {
                self.switch_pack(ctx, before.clone());
            }
        }
        self.app_rules_message = format!("Regel für {} beendet, vorherige Einstellungen zurück.", active.rule.exe);
        self.refresh_active_profile();
    }

    // ---- Tray-Menü -----------------------------------------------------------------------

    /// Führt die im Tray-Menü gewählten Befehle aus (im Fenster-Thread).
    fn handle_tray_commands(&mut self, ctx: &egui::Context) {
        let commands: Vec<TrayCommand> = match self.shared.tray_queue.lock() {
            Ok(mut queue) if !queue.is_empty() => std::mem::take(&mut *queue),
            _ => return,
        };
        for command in commands {
            match command {
                TrayCommand::OpenWindow => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                TrayCommand::TogglePause => {
                    if self.live_enabled {
                        self.shared.paused.fetch_xor(true, Ordering::Relaxed);
                    }
                }
                TrayCommand::ToggleShadow => {
                    if let Ok(mut fx) = self.shared.fx.lock() {
                        fx.shadow = !fx.shadow;
                    }
                }
                TrayCommand::ToggleMotionBlur => {
                    if let Ok(mut fx) = self.shared.fx.lock() {
                        fx.motion_blur = !fx.motion_blur;
                    }
                }
                TrayCommand::TogglePhysics => {
                    if let Ok(mut physics) = self.shared.physics.lock() {
                        physics.enabled = !physics.enabled;
                    }
                }
                TrayCommand::ToggleRipple => {
                    if let Ok(mut fx) = self.shared.fx.lock() {
                        fx.ripple = !fx.ripple;
                    }
                }
                TrayCommand::ToggleSparks => {
                    if let Ok(mut fx) = self.shared.fx.lock() {
                        fx.sparks = !fx.sparks;
                    }
                }
                TrayCommand::ToggleGlow => {
                    if let Ok(mut fx) = self.shared.fx.lock() {
                        fx.glow = !fx.glow;
                    }
                }
                TrayCommand::SetSize(value) => {
                    if let Ok(mut fx) = self.shared.fx.lock() {
                        fx.size = value.clamp(effects::SIZE_MIN, effects::SIZE_MAX);
                    }
                }
                TrayCommand::ApplyProfile(name) => {
                    self.apply_profile_by_name(&name);
                }
                TrayCommand::Quit => {
                    // Erst die echten Cursor zurückgeben, dann das Fenster wirklich schließen
                    // (bei laufendem Live-Morph würde „Schließen“ nur das Fenster verstecken).
                    self.stop_live();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        self.refresh_active_profile();
        ctx.request_repaint();
    }

    fn restore_selection(&mut self, config: &Config) {
        if let Some(index) = self.entries.iter().position(|e| e.name == config.source) {
            self.source = index;
        }
        if let Some(index) = self.entries.iter().position(|e| e.name == config.target) {
            self.target = index;
        }
        self.attempted_pair = None;
    }

    /// Speichert die Einstellungen sofort statt erst beim nächsten Sekundentakt, z. B. nach einem
    /// Paketwechsel (ein Neustart gleich danach verliert die Wahl so nicht).
    fn save_config_now(&mut self) {
        self.last_save_check = Instant::now()
            .checked_sub(Duration::from_secs(2))
            .unwrap_or_else(Instant::now);
        self.maybe_save_config();
    }

    fn maybe_save_config(&mut self) {
        if self.last_save_check.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.last_save_check = Instant::now();
        let mut config = self.current_config();
        // Solange eine Pro-App-Regel wirkt, werden deren Werte nicht dauerhaft gespeichert:
        // nach einem Absturz oder Beenden im Spiel startet MORPHR wieder mit den normalen.
        if let Some(active) = &self.app_rule_active {
            if let Some(applied) = active.applied_profile {
                if Profile::from_config(&config).clamped() == applied {
                    let before = active.before.profile;
                    config.fx = before.fx;
                    config.physics = before.physics;
                    config.duration = before.duration;
                    config.anim_speed = before.anim_speed;
                    config.fps = before.fps;
                    config.vsync = before.vsync;
                }
            }
            if let (Some(applied), Some(before)) = (&active.applied_pack, &active.before.pack) {
                if config.zip_path == applied.to_string_lossy() {
                    config.zip_path = before.to_string_lossy().into_owned();
                }
            }
        }
        let text = config.to_text();
        if text != self.last_saved {
            save_config_text(&text);
            self.last_saved = text;
        }
    }

    fn update_perf(&mut self) {
        if self.last_perf_sample.elapsed() < Duration::from_millis(250) {
            return;
        }
        self.last_perf_sample = Instant::now();
        let ms = self.shared.perf_render_us.load(Ordering::Relaxed) as f32 / 1000.0;
        self.perf_hist.push_back(ms);
        while self.perf_hist.len() > 90 {
            self.perf_hist.pop_front();
        }
        if let Some(cpu) = read_process_cpu_100ns() {
            let now = Instant::now();
            if let Some((previous, then)) = self.last_cpu {
                let seconds = now.duration_since(then).as_secs_f64();
                if seconds > 0.0 {
                    let cores = std::thread::available_parallelism()
                        .map(|n| n.get())
                        .unwrap_or(1) as f64;
                    let value =
                        (cpu.saturating_sub(previous) as f64 / 1e7 / seconds / cores * 100.0) as f32;
                    self.cpu_percent = self.cpu_percent * 0.5 + value * 0.5;
                }
            }
            self.last_cpu = Some((cpu, now));
        }
    }

    fn ensure_pair_loaded(&mut self) {
        if self.entries.is_empty()
            || self.source >= self.entries.len()
            || self.target >= self.entries.len()
        {
            return;
        }
        let pair = (
            self.entries[self.source].zip_index,
            self.entries[self.target].zip_index,
        );
        if self.attempted_pair == Some(pair) {
            return;
        }
        self.attempted_pair = Some(pair);
        self.reverse = false;
        self.loop_at = None;
        self.preview_key = None;
        self.texture = None;
        self.playing_since = None;
        self.source_frame = DecodedFrame::default();
        self.source_next_frame = DecodedFrame::default();
        self.target_frame = DecodedFrame::default();
        self.target_next_frame = DecodedFrame::default();

        if let Some(old) = self.pair_loader.take() {
            self.loading.end(old.task);
        }
        let mut missing: Vec<usize> = [pair.0, pair.1]
            .into_iter()
            .filter(|index| !self.assets.contains_key(index))
            .collect();
        missing.dedup();
        if missing.is_empty() {
            self.status = format!("Cursor bereit. Übergangsdauer: {:.2} Sekunden.", self.duration);
            self.texture_dirty = true;
            self.last_progress = 0.0;
            return;
        }
        let Some(path) = self.zip_path.clone() else {
            self.status = "Cursor konnte nicht geladen werden: Kein ZIP geöffnet".to_owned();
            return;
        };
        let task = self.loading.begin("Cursorformen werden vorbereitet …", false);
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let result = (|| -> Result<Vec<(usize, CursorAsset)>, String> {
                let file = File::open(path).map_err(|e| e.to_string())?;
                let mut archive = ZipArchive::new(file).map_err(|e| e.to_string())?;
                let mut loaded = Vec::with_capacity(missing.len());
                for index in missing {
                    loaded.push((index, load_cursor(&mut archive, index)?));
                }
                Ok(loaded)
            })();
            let _ = sender.send(result);
        });
        self.status = "Cursor wird geladen …".to_owned();
        self.pair_loader = Some(PairLoader { task, pair, receiver });
    }

    fn play(&mut self) {
        if self.assets.is_empty() {
            self.status = "Wähle zuerst ein ZIP und zwei Cursor aus.".to_owned();
            return;
        }
        self.duration = self.duration.clamp(0.03, 5.0);
        self.playing_since = Some(Instant::now());
        self.last_progress = 0.0;
    }

    fn preview_is_animated(&self) -> bool {
        let side = if self.reverse { self.target } else { self.source };
        self.entries
            .get(side)
            .and_then(|entry| self.assets.get(&entry.zip_index))
            .is_some_and(|asset| asset.frames.len() > 1)
    }

    fn schedule_loop(&mut self, ctx: &egui::Context) {
        if !self.loop_preview
            || !self.ui_attentive
            || self.assets.is_empty()
            || self.entries.len() < 2
            || self.source == self.target
        {
            return;
        }
        // Nur zum nächsten Start aufwachen (früher: alle 100 ms, also zehn volle Fensterbilder
        // pro Sekunde ohne dass sich etwas ändert).
        match self.loop_at {
            Some(at) if Instant::now() >= at => {
                self.loop_at = None;
                self.play();
                ctx.request_repaint();
            }
            Some(at) => ctx.request_repaint_after(
                at.saturating_duration_since(Instant::now()).max(Duration::from_millis(16)),
            ),
            None => {
                self.loop_at = Some(Instant::now() + Duration::from_millis(1100));
                ctx.request_repaint_after(Duration::from_millis(1100));
            }
        }
    }

    fn render(&mut self, ctx: &egui::Context) {
        let fx = self.shared.fx.lock().map(|g| *g).unwrap_or_default();
        let speed = self.anim_speed;
        let physics = self.shared.physics.lock().map(|g| *g).unwrap_or_default();
        let attentive = self.ui_attentive;
        let sim_blur = fx.motion_blur && self.tab == Tab::Effects && attentive;
        let sim_phys = physics.enabled && self.tab == Tab::Physics && attentive;
        let motion = sim_blur || sim_phys;
        let t = self.idle_clock.elapsed().as_secs_f32();
        let velocity = if sim_phys {
            ((t * 2.2).cos() * 2200.0, (t * 1.5).sin() * 900.0)
        } else if sim_blur {
            ((t * 2.2).cos() * 1500.0, 0.0)
        } else {
            (0.0, 0.0)
        };
        self.preview_velocity = velocity;
        let now = Instant::now();
        let dt = now.duration_since(self.last_preview_tick).as_secs_f32();
        self.last_preview_tick = now;
        if sim_phys {
            let pressed = t % 3.0 < 0.25;
            self.preview_phys.step(&physics, velocity, pressed, dt);
            self.preview_xf = self.preview_phys.transform();
        } else {
            self.preview_phys = PhysState::default();
            self.preview_xf = Xf::default();
        }
        let Some(start) = self.playing_since else {
            // Animierte Cursor in der Vorschau nur, wenn Dauer-Animationen erlaubt sind und das
            // Fenster im Vordergrund ist; sonst steht das erste Bild (kein Dauerzeichnen).
            let animated = self.preview_is_animated() && self.ui_ambient && attentive;
            let key = (fx, (velocity.0 / 25.0).round() as i32);
            let changed = self.preview_key != Some(key);
            if self.texture.is_some() && !self.texture_dirty && !animated && !changed && !motion {
                self.schedule_loop(ctx);
                return;
            }
            self.last_progress = 0.0;
            let elapsed = if animated {
                self.idle_clock.elapsed().as_secs_f32() * speed
            } else {
                0.0
            };
            self.render_at(ctx, elapsed, 0.0, 0.0, None);
            self.texture_dirty = false;
            if animated || motion {
                // Volle Bildrate (VSync folgt dem Monitor); nur der Sparmodus bremst.
                if self.shared.eco_active.load(Ordering::Relaxed) {
                    ctx.request_repaint_after(Duration::from_millis(66));
                } else {
                    ctx.request_repaint();
                }
            }
            self.schedule_loop(ctx);
            return;
        };

        let elapsed = start.elapsed().as_secs_f32();
        let progress = (elapsed / self.duration.clamp(0.03, 5.0)).clamp(0.0, 1.0);
        self.render_at(ctx, elapsed * speed, progress, progress, None);
        self.last_progress = progress;

        if progress >= 1.0 {
            self.playing_since = None;
            self.texture_dirty = false;
            self.status = "Übergang abgeschlossen.".to_owned();
            if self.loop_preview {
                self.reverse = !self.reverse;
                self.loop_at = Some(Instant::now() + Duration::from_millis(900));
            }
        } else if self.shared.eco_active.load(Ordering::Relaxed) {
            ctx.request_repaint_after(Duration::from_secs_f32(1.0 / 60.0));
        } else {
            ctx.request_repaint();
        }
    }

    fn render_at(
        &mut self,
        ctx: &egui::Context,
        elapsed: f32,
        _amount: f32,
        progress: f32,
        source_snapshot: Option<&ShapeSnapshot>,
    ) {
        if self.entries.is_empty()
            || self.source >= self.entries.len()
            || self.target >= self.entries.len()
        {
            return;
        }
        let (from, to) = if self.reverse {
            (self.target, self.source)
        } else {
            (self.source, self.target)
        };
        let source_id = self.entries[from].zip_index;
        let target_id = self.entries[to].zip_index;
        let rendered = match render_cursor_frame(
            &self.assets,
            source_id,
            target_id,
            &mut self.source_frame,
            &mut self.source_next_frame,
            &mut self.target_frame,
            &mut self.target_next_frame,
            elapsed,
            elapsed,
            self.shared.fx.lock().map(|g| g.ease).unwrap_or_default(),
            progress,
            source_snapshot,
        ) {
            Ok(rendered) => rendered,
            Err(error) => {
                self.status = error;
                return;
            }
        };
        self.preview_base = rendered.shape.rgba.clone();
        self.current_shape = Some(rendered.shape);
        self.upload_preview(ctx);
    }

    fn upload_preview(&mut self, ctx: &egui::Context) {
        let fx = self.shared.fx.lock().map(|g| *g).unwrap_or_default();
        let velocity = self.preview_velocity;
        let pixels = effects::compose_with(&self.preview_base, &fx, velocity, &self.preview_xf);
        let image = ColorImage::from_rgba_unmultiplied([OUT_W, OUT_H], &pixels);
        if let Some(texture) = self.texture.as_mut() {
            texture.set(image, TextureOptions::LINEAR);
        } else {
            self.texture =
                Some(ctx.load_texture("cursor-morph-preview", image, TextureOptions::LINEAR));
        }
        self.preview_key = Some((fx, (velocity.0 / 25.0).round() as i32));
    }
}

fn render_cursor_frame(
    assets: &HashMap<usize, CursorAsset>,
    source_id: usize,
    target_id: usize,
    source_frame_cache: &mut DecodedFrame,
    source_next_cache: &mut DecodedFrame,
    target_frame_cache: &mut DecodedFrame,
    target_next_cache: &mut DecodedFrame,
    source_elapsed: f32,
    target_elapsed: f32,
    ease: effects::Ease,
    progress: f32,
    source_snapshot: Option<&ShapeSnapshot>,
) -> Result<RenderedCursor, String> {
    let source = assets
        .get(&source_id)
        .ok_or_else(|| "Quellcursor fehlt im Speicher".to_owned())?;
    let target = assets
        .get(&target_id)
        .ok_or_else(|| "Zielcursor fehlt im Speicher".to_owned())?;
    if source.frames.is_empty() || target.frames.is_empty() {
        return Err("ANI-Cursor enthält keine Frames".to_owned());
    }
    let progress = progress.clamp(0.0, 1.0);
    // Verlauf der Form; bei 0 und 1 bleibt es exakt der echte Cursor.
    let t = if progress >= 1.0 { 1.0 } else { ease.apply(progress) };
    let source_position = source_elapsed * source.fps;
    let target_position = target_elapsed * target.fps;
    let source_index = source_position.floor() as usize % source.frames.len();
    let target_index = target_position.floor() as usize % target.frames.len();
    let source_next = (source_index + 1) % source.frames.len();
    let target_next = (target_index + 1) % target.frames.len();
    let source_mix = source_position.fract();
    let target_mix = target_position.fract();
    decode_cached(target_frame_cache, assets, target_id, target_index)?;
    decode_cached(target_next_cache, assets, target_id, target_next)?;
    // The source animation is only needed while a transition is running.
    let needs_source = progress < 1.0 && source_snapshot.is_none();
    if needs_source {
        decode_cached(source_frame_cache, assets, source_id, source_index)?;
        decode_cached(source_next_cache, assets, source_id, source_next)?;
    }

    let target_frames = (&target.frames[target_index], &target.frames[target_next]);
    let target_rgba = (&target_frame_cache.rgba, &target_next_cache.rgba);
    let target_sdf = (&target_frame_cache.sdf, &target_next_cache.sdf);
    let target_info = mix_info(
        &frame_info(target_frames.0),
        &frame_info(target_frames.1),
        target_mix,
    );
    let sdf_b = |field: usize| {
        target_sdf.0[field] as f32 * 0.5 * (1.0 - target_mix)
            + target_sdf.1[field] as f32 * 0.5 * target_mix
    };
    let pixel_b = |x: usize, y: usize| {
        blend_pixel(
            rgba_at(target_frames.0, target_rgba.0, x, y),
            rgba_at(target_frames.1, target_rgba.1, x, y),
            target_mix,
        )
    };

    let (raw_rgba, sdf, info) = if let Some(snapshot) = source_snapshot {
        blend_morph(
            |field: usize| snapshot.sdf[field] as f32 * 0.5,
            |x: usize, y: usize| {
                let i = (y * CANVAS_W + x) * 4;
                [
                    snapshot.rgba[i],
                    snapshot.rgba[i + 1],
                    snapshot.rgba[i + 2],
                    snapshot.rgba[i + 3],
                ]
            },
            &snapshot.info,
            sdf_b,
            pixel_b,
            &target_info,
            t,
        )
    } else if progress >= 1.0 {
        // Nothing to blend: show the target cursor exactly as it was drawn.
        blend_morph(
            |_field: usize| 0.0,
            |_x: usize, _y: usize| [0, 0, 0, 0],
            &target_info,
            sdf_b,
            pixel_b,
            &target_info,
            1.0,
        )
    } else {
        let source_frames = (&source.frames[source_index], &source.frames[source_next]);
        let source_rgba = (&source_frame_cache.rgba, &source_next_cache.rgba);
        let source_sdf = (&source_frame_cache.sdf, &source_next_cache.sdf);
        let source_info = mix_info(
            &frame_info(source_frames.0),
            &frame_info(source_frames.1),
            source_mix,
        );
        blend_morph(
            |field: usize| {
                source_sdf.0[field] as f32 * 0.5 * (1.0 - source_mix)
                    + source_sdf.1[field] as f32 * 0.5 * source_mix
            },
            |x: usize, y: usize| {
                blend_pixel(
                    rgba_at(source_frames.0, source_rgba.0, x, y),
                    rgba_at(source_frames.1, source_rgba.1, x, y),
                    source_mix,
                )
            },
            &source_info,
            sdf_b,
            pixel_b,
            &target_info,
            t,
        )
    };
    Ok(RenderedCursor {
        shape: ShapeSnapshot {
            rgba: raw_rgba,
            sdf,
            info,
        },
    })
}

#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy)]
struct Point {
    x: i32,
    y: i32,
}
#[cfg(windows)]
#[repr(C)]
struct CursorInfo {
    cb_size: u32,
    flags: u32,
    cursor: *mut c_void,
    position: Point,
}
#[cfg(windows)]
#[repr(C)]
struct BlendFunction {
    operation: u8,
    flags: u8,
    source_constant_alpha: u8,
    alpha_format: u8,
}
#[cfg(windows)]
#[repr(C)]
struct RectI {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}
#[cfg(windows)]
#[repr(C)]
struct UpdateLayeredWindowInfo {
    size: u32,
    dst_dc: *mut c_void,
    dst: *const Point,
    window_size: *const Point,
    src_dc: *mut c_void,
    src: *const Point,
    color: u32,
    blend: *const BlendFunction,
    flags: u32,
    dirty: *const RectI,
}
#[cfg(windows)]
#[repr(C)]
struct BitmapInfoHeader {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bit_count: u16,
    compression: u32,
    size_image: u32,
    x_pels_per_meter: i32,
    y_pels_per_meter: i32,
    colors_used: u32,
    colors_important: u32,
}
#[cfg(windows)]
#[repr(C)]
struct BitmapInfo {
    header: BitmapInfoHeader,
    colors: [u32; 1],
}

#[cfg(windows)]
#[repr(C)]
struct IconInfo {
    f_icon: i32,
    x_hotspot: u32,
    y_hotspot: u32,
    mask: *mut c_void,
    color: *mut c_void,
}

#[cfg(windows)]
#[repr(C)]
struct BitmapObject {
    kind: i32,
    width: i32,
    height: i32,
    width_bytes: i32,
    planes: u16,
    bits_pixel: u16,
    bits: *mut c_void,
}

#[cfg(windows)]
unsafe fn cursor_shape(cursor: *mut c_void) -> Option<CursorShape> {
    if cursor.is_null() {
        return None;
    }
    let mut icon: IconInfo = std::mem::zeroed();
    if GetIconInfo(cursor, &mut icon) == 0 {
        return None;
    }
    let bitmap = if !icon.color.is_null() {
        icon.color
    } else {
        icon.mask
    };
    let mut object: BitmapObject = std::mem::zeroed();
    let got = GetObjectW(
        bitmap,
        std::mem::size_of::<BitmapObject>() as i32,
        (&mut object as *mut BitmapObject).cast(),
    );
    let width = object.width;
    let mut height = object.height.abs();
    if icon.color.is_null() {
        height /= 2;
    }
    let result =
        if got == 0 || bitmap.is_null() || width <= 0 || height <= 0 || width > 512 || height > 512
        {
            None
        } else {
            let mut pixels = vec![0u8; width as usize * height as usize * 4];
            let dc = GetDC(std::ptr::null_mut());
            let mut info = BitmapInfo {
                header: BitmapInfoHeader {
                    size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                    width,
                    height: -height,
                    planes: 1,
                    bit_count: 32,
                    compression: 0,
                    size_image: pixels.len() as u32,
                    x_pels_per_meter: 0,
                    y_pels_per_meter: 0,
                    colors_used: 0,
                    colors_important: 0,
                },
                colors: [0],
            };
            let rows = GetDIBits(
                dc,
                bitmap,
                0,
                height as u32,
                pixels.as_mut_ptr().cast(),
                &mut info,
                0,
            );
            ReleaseDC(std::ptr::null_mut(), dc);
            if rows == 0 {
                None
            } else {
                let alpha_present = pixels.chunks_exact(4).any(|p| p[3] != 0);
                let mask = pixels
                    .chunks_exact(4)
                    .map(|p| {
                        if alpha_present {
                            u8::from(p[3] > 16)
                        } else {
                            u8::from(p[0] > 127 || p[1] > 127 || p[2] > 127)
                        }
                    })
                    .collect();
                Some(CursorShape {
                    width,
                    height,
                    mask,
                })
            }
        };
    if !icon.mask.is_null() {
        DeleteObject(icon.mask);
    }
    if !icon.color.is_null() {
        DeleteObject(icon.color);
    }
    result
}

#[cfg(windows)]
fn shape_similarity(a: &CursorShape, b: &CursorShape) -> f32 {
    if a.width != b.width || a.height != b.height || a.mask.len() != b.mask.len() {
        return 0.0;
    }
    let mut intersection = 0usize;
    let mut union = 0usize;
    for (&x, &y) in a.mask.iter().zip(&b.mask) {
        if x != 0 || y != 0 {
            union += 1;
        }
        if x != 0 && y != 0 {
            intersection += 1;
        }
    }
    if union == 0 {
        0.0
    } else {
        intersection as f32 / union as f32
    }
}

#[cfg(windows)]
impl LayeredOverlay {
    unsafe fn create() -> Option<Self> {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let window = CreateWindowExW(
            0x00080000 | 0x00000020 | 0x00000080 | 0x08000000 | 0x00000008,
            class.as_ptr(),
            std::ptr::null(),
            0x80000000,
            0,
            0,
            OUT_W as i32,
            OUT_H as i32,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null_mut(),
        );
        if window.is_null() {
            return None;
        }
        let memory_dc = CreateCompatibleDC(std::ptr::null_mut());
        if memory_dc.is_null() {
            return None;
        }
        let mut info = BitmapInfo {
            header: BitmapInfoHeader {
                size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                width: OUT_W as i32,
                height: -(OUT_H as i32),
                planes: 1,
                bit_count: 32,
                compression: 0,
                size_image: (OUT_W * OUT_H * 4) as u32,
                x_pels_per_meter: 0,
                y_pels_per_meter: 0,
                colors_used: 0,
                colors_important: 0,
            },
            colors: [0],
        };
        let mut pixels = std::ptr::null_mut();
        let bitmap = CreateDIBSection(
            memory_dc,
            &mut info,
            0,
            &mut pixels,
            std::ptr::null_mut(),
            0,
        );
        if bitmap.is_null() || pixels.is_null() {
            return None;
        }
        let old_bitmap = SelectObject(memory_dc, bitmap);
        Some(Self {
            window,
            memory_dc,
            bitmap,
            old_bitmap,
            pixels: pixels.cast(),
            visible: false,
            failed_logged: false,
            topmost_logged: false,
            last_point: None,
            last_raise: Instant::now(),
            raise_ms: 20,
            indirect_ok: true,
        })
    }

    unsafe fn present(&mut self, rgba: &[u8], region: effects::Region, point: Point) -> bool {
        if rgba.len() != OUT_W * OUT_H * 4 {
            if !self.failed_logged {
                self.failed_logged = true;
                log_line(&format!(
                    "Overlay-Bild hat falsche Größe: {} statt {} Bytes.",
                    rgba.len(),
                    OUT_W * OUT_H * 4
                ));
            }
            return false;
        }
        // Nur den veränderten Bereich in die Bitmap umrechnen (BGRA, vormultipliziert).
        let target = std::slice::from_raw_parts_mut(self.pixels, rgba.len());
        let x1 = region.2.min(OUT_W);
        let y1 = region.3.min(OUT_H);
        if region.0 < x1 {
            for y in region.1..y1 {
                let start = (y * OUT_W + region.0) * 4;
                let end = (y * OUT_W + x1) * 4;
                for (source, destination) in rgba[start..end]
                    .chunks_exact(4)
                    .zip(target[start..end].chunks_exact_mut(4))
                {
                    let a = source[3] as u16;
                    destination[0] = ((source[2] as u16 * a + 127) / 255) as u8;
                    destination[1] = ((source[1] as u16 * a + 127) / 255) as u8;
                    destination[2] = ((source[0] as u16 * a + 127) / 255) as u8;
                    destination[3] = source[3];
                }
            }
        }
        let dirty = (region.0 < x1 && region.1 < y1).then_some(region);
        self.commit(point, dirty)
    }

    /// Moves the overlay without touching its pixels (picture unchanged).
    unsafe fn reposition(&mut self, point: Point) -> bool {
        if self.last_point == Some((point.x, point.y)) && self.visible {
            self.raise_topmost();
            return true;
        }
        if self.visible && self.last_point.is_some() {
            // Nur verschieben: Das Bild bleibt unverändert, also kein teures UpdateLayeredWindow
            // (das würde die ganze 384×384-Fläche neu zusammensetzen). Der Aufruf setzt zugleich
            // „ganz oben“ (HWND_TOPMOST), ersetzt also auch `raise_topmost`.
            // Z-Reihenfolge nur ändern, wenn „ganz nach oben“ fällig ist; ein reiner Umzug
            // kostet sonst bei jedem Bild unnötig Zeit im Fenstermanager.
            let raise_due = self.last_raise.elapsed() >= Duration::from_millis(self.raise_ms);
            let (after, flags) = if raise_due {
                ((-1isize) as *mut c_void, 0x0001 | 0x0010) // NOSIZE | NOACTIVATE
            } else {
                (std::ptr::null_mut(), 0x0001 | 0x0010 | 0x0004) // + NOZORDER
            };
            let moved = SetWindowPos(
                self.window,
                after,
                point.x - OUT_W as i32 / 2,
                point.y - OUT_H as i32 / 2,
                0,
                0,
                flags,
            ) != 0;
            if moved {
                self.last_point = Some((point.x, point.y));
                if raise_due {
                    self.last_raise = Instant::now();
                }
                return true;
            }
        }
        self.commit(point, None)
    }

    unsafe fn commit(&mut self, point: Point, dirty: Option<effects::Region>) -> bool {
        let destination = Point {
            x: point.x - OUT_W as i32 / 2,
            y: point.y - OUT_H as i32 / 2,
        };
        let source = Point { x: 0, y: 0 };
        let size = Point {
            x: OUT_W as i32,
            y: OUT_H as i32,
        };
        let blend = BlendFunction {
            operation: 0,
            flags: 0,
            source_constant_alpha: 255,
            alpha_format: 1,
        };
        let mut updated = false;
        // Mit Änderungsbereich: Windows muss nur diesen Teil der 384×384-Fläche übernehmen.
        // Das erste Bild nach dem Einblenden wird immer vollständig übertragen.
        if let (true, true, Some(region)) = (self.indirect_ok, self.visible, dirty) {
            let rect = RectI {
                left: region.0.min(OUT_W) as i32,
                top: region.1.min(OUT_H) as i32,
                right: region.2.min(OUT_W) as i32,
                bottom: region.3.min(OUT_H) as i32,
            };
            let info = UpdateLayeredWindowInfo {
                size: std::mem::size_of::<UpdateLayeredWindowInfo>() as u32,
                dst_dc: std::ptr::null_mut(),
                dst: &destination,
                window_size: &size,
                src_dc: self.memory_dc,
                src: &source,
                color: 0,
                blend: &blend,
                flags: 2,
                dirty: &rect,
            };
            updated = UpdateLayeredWindowIndirect(self.window, &info) != 0;
            if !updated {
                self.indirect_ok = false;
                log_line("UpdateLayeredWindowIndirect nicht verfügbar; es wird der klassische Aufruf genutzt.");
            }
        }
        if !updated {
            // Das Ziel-DC darf laut Windows-Dokumentation NULL sein (nur für Paletten nötig).
            updated = UpdateLayeredWindow(
                self.window,
                std::ptr::null_mut(),
                &destination,
                &size,
                self.memory_dc,
                &source,
                0,
                &blend,
                2,
            ) != 0;
        }
        let error_code = if updated { 0 } else { GetLastError() };
        if !updated && !self.failed_logged {
            self.failed_logged = true;
            log_line(&format!(
                "UpdateLayeredWindow ist fehlgeschlagen (Windows-Fehlercode {error_code})."
            ));
        }
        if updated {
            self.last_point = Some((point.x, point.y));
        }
        if !self.visible {
            ShowWindow(self.window, 4);
            self.visible = true;
            self.last_raise = Instant::now() - Duration::from_secs(1);
        }
        self.raise_topmost();
        updated
    }

    /// Explorer, the taskbar and other windows can raise themselves above a topmost
    /// layered surface, so the overlay reasserts HWND_TOPMOST (at most every 20 ms).
    unsafe fn raise_topmost(&mut self) {
        if self.last_raise.elapsed() < Duration::from_millis(self.raise_ms) {
            return;
        }
        self.last_raise = Instant::now();
        let raised = SetWindowPos(
            self.window,
            (-1isize) as *mut c_void,
            0,
            0,
            0,
            0,
            0x0001 | 0x0002 | 0x0010,
        ) != 0;
        if !raised && !self.topmost_logged {
            self.topmost_logged = true;
            log_line(&format!(
                "SetWindowPos(HWND_TOPMOST) ist fehlgeschlagen (Windows-Fehlercode {}).",
                GetLastError()
            ));
        }
    }

    unsafe fn hide(&mut self) {
        ShowWindow(self.window, 0);
        self.visible = false;
        self.last_point = None;
    }
}

#[cfg(windows)]
impl Drop for LayeredOverlay {
    fn drop(&mut self) {
        unsafe {
            ShowWindow(self.window, 0);
            DestroyWindow(self.window);
            SelectObject(self.memory_dc, self.old_bitmap);
            DeleteObject(self.bitmap);
            DeleteDC(self.memory_dc);
        }
    }
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn GetCursorInfo(info: *mut CursorInfo) -> i32;
    fn GetCursorPos(point: *mut Point) -> i32;
    fn MonitorFromPoint(point: Point, flags: u32) -> *mut c_void;
    fn GetMonitorInfoW(monitor: *mut c_void, info: *mut MonitorInfoEx) -> i32;
    fn MonitorFromWindow(window: *mut c_void, flags: u32) -> *mut c_void;
    fn GetForegroundWindow() -> *mut c_void;
    fn GetShellWindow() -> *mut c_void;
    fn GetDesktopWindow() -> *mut c_void;
    fn GetWindowRect(window: *mut c_void, rect: *mut RectI) -> i32;
    fn GetWindowLongW(window: *mut c_void, index: i32) -> i32;
    fn GetClassNameW(window: *mut c_void, text: *mut u16, max_count: i32) -> i32;
    fn IsWindowVisible(window: *mut c_void) -> i32;
    fn IsIconic(window: *mut c_void) -> i32;
    fn EnumDisplaySettingsW(device: *const u16, mode: u32, devmode: *mut u32) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn GetIconInfo(cursor: *mut c_void, info: *mut IconInfo) -> i32;
    fn ShowCursor(show: i32) -> i32;
    fn MsgWaitForMultipleObjects(
        count: u32,
        handles: *const *mut c_void,
        wait_all: i32,
        milliseconds: u32,
        mask: u32,
    ) -> u32;
    fn PeekMessageW(msg: *mut Msg, window: *mut c_void, min: u32, max: u32, remove: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn LoadCursorFromFileW(path: *const u16) -> *mut c_void;
    fn LoadCursorW(instance: *mut c_void, name: *const u16) -> *mut c_void;
    fn SetSystemCursor(cursor: *mut c_void, resource_id: u32) -> i32;
    fn DestroyCursor(cursor: *mut c_void) -> i32;
    fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: *mut c_void,
        menu: *mut c_void,
        instance: *mut c_void,
        param: *mut c_void,
    ) -> *mut c_void;
    fn ShowWindow(hwnd: *mut c_void, command: i32) -> i32;
    fn SetWindowPos(
        hwnd: *mut c_void,
        after: *mut c_void,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        flags: u32,
    ) -> i32;
    fn UpdateLayeredWindow(
        hwnd: *mut c_void,
        dst_dc: *mut c_void,
        dst: *const Point,
        size: *const Point,
        src_dc: *mut c_void,
        src: *const Point,
        color: u32,
        blend: *const BlendFunction,
        flags: u32,
    ) -> i32;
    fn UpdateLayeredWindowIndirect(hwnd: *mut c_void, info: *const UpdateLayeredWindowInfo) -> i32;
    fn SystemParametersInfoW(action: u32, param: u32, data: *mut c_void, flags: u32) -> i32;
    fn GetDC(hwnd: *mut c_void) -> *mut c_void;
    fn ReleaseDC(hwnd: *mut c_void, dc: *mut c_void) -> i32;
    fn RegisterClassExW(class: *const WindowClassExW) -> u16;
    fn DefWindowProcW(window: *mut c_void, message: u32, wparam: usize, lparam: isize) -> isize;
    fn SetWindowLongPtrW(window: *mut c_void, index: i32, value: isize) -> isize;
    fn GetWindowLongPtrW(window: *mut c_void, index: i32) -> isize;
    fn DestroyWindow(window: *mut c_void) -> i32;
    fn CreateIconFromResourceEx(
        bits: *const u8,
        size: u32,
        icon: i32,
        version: u32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> *mut c_void;
    fn DestroyIcon(icon: *mut c_void) -> i32;
    fn RegisterHotKey(window: *mut c_void, id: i32, modifiers: u32, key: u32) -> i32;
    fn UnregisterHotKey(window: *mut c_void, id: i32) -> i32;
    fn GetAsyncKeyState(key: i32) -> i16;
    fn FindWindowW(class: *const u16, title: *const u16) -> *mut c_void;
    fn SendMessageW(window: *mut c_void, message: u32, wparam: usize, lparam: isize) -> isize;
    fn GetWindowThreadProcessId(window: *mut c_void, process_id: *mut u32) -> u32;
    fn OpenInputDesktop(flags: u32, inherit: i32, access: u32) -> *mut c_void;
    fn CloseDesktop(desktop: *mut c_void) -> i32;
}
#[cfg(windows)]
#[repr(C)]
struct SystemPowerStatus {
    ac_line_status: u8,
    battery_flag: u8,
    battery_life_percent: u8,
    system_status_flag: u8,
    battery_life_time: u32,
    battery_full_life_time: u32,
}

/// Läuft der PC im Akkubetrieb (oder ist der Windows-Energiesparmodus an)?
#[cfg(windows)]
fn system_on_battery() -> bool {
    let mut status = SystemPowerStatus {
        ac_line_status: 255,
        battery_flag: 0,
        battery_life_percent: 0,
        system_status_flag: 0,
        battery_life_time: 0,
        battery_full_life_time: 0,
    };
    if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
        return false;
    }
    status.ac_line_status == 0 || status.system_status_flag == 1
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn GetLastError() -> u32;
    fn GetSystemPowerStatus(status: *mut SystemPowerStatus) -> i32;
    fn GetObjectW(object: *mut c_void, size: i32, data: *mut c_void) -> i32;
    fn GetDIBits(
        dc: *mut c_void,
        bitmap: *mut c_void,
        start: u32,
        lines: u32,
        bits: *mut c_void,
        info: *mut BitmapInfo,
        usage: u32,
    ) -> i32;
    fn CreateEventW(
        attributes: *mut c_void,
        manual_reset: i32,
        initial_state: i32,
        name: *const u16,
    ) -> *mut c_void;
    fn OpenEventW(access: u32, inherit: i32, name: *const u16) -> *mut c_void;
    fn SetEvent(event: *mut c_void) -> i32;
    fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
    fn CloseHandle(handle: *mut c_void) -> i32;
    fn GetCurrentProcessId() -> u32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
    fn QueryFullProcessImageNameW(
        process: *mut c_void,
        flags: u32,
        name: *mut u16,
        size: *mut u32,
    ) -> i32;
    fn SetUnhandledExceptionFilter(
        filter: Option<unsafe extern "system" fn(*mut c_void) -> i32>,
    ) -> *mut c_void;
    fn CreateWaitableTimerExW(
        attributes: *mut c_void,
        name: *const u16,
        flags: u32,
        access: u32,
    ) -> *mut c_void;
    fn SetWaitableTimer(
        timer: *mut c_void,
        due_time: *const i64,
        period: i32,
        completion: *mut c_void,
        argument: *mut c_void,
        resume: i32,
    ) -> i32;
}
#[cfg(windows)]
#[link(name = "advapi32")]
extern "system" {
    fn OpenProcessToken(process: *mut c_void, access: u32, token: *mut *mut c_void) -> i32;
    fn GetTokenInformation(
        token: *mut c_void,
        class: u32,
        info: *mut c_void,
        length: u32,
        returned: *mut u32,
    ) -> i32;
}
#[cfg(windows)]
#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(milliseconds: u32) -> u32;
    fn timeEndPeriod(milliseconds: u32) -> u32;
}
#[cfg(windows)]
#[link(name = "shell32")]
extern "system" {
    fn Shell_NotifyIconW(operation: u32, data: *mut NotifyIconDataW) -> i32;
    fn SHQueryUserNotificationState(state: *mut i32) -> i32;
}
#[cfg(windows)]
#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(dc: *mut c_void) -> *mut c_void;
    fn CreateDIBSection(
        dc: *mut c_void,
        info: *mut BitmapInfo,
        usage: u32,
        bits: *mut *mut c_void,
        section: *mut c_void,
        offset: u32,
    ) -> *mut c_void;
    fn SelectObject(dc: *mut c_void, object: *mut c_void) -> *mut c_void;
    fn DeleteObject(object: *mut c_void) -> i32;
    fn DeleteDC(dc: *mut c_void) -> i32;
}

#[cfg(windows)]
#[repr(C)]
struct ProcessMemoryCountersEx {
    cb: u32,
    page_fault_count: u32,
    peak_working_set_size: usize,
    working_set_size: usize,
    quota_peak_paged_pool_usage: usize,
    quota_paged_pool_usage: usize,
    quota_peak_nonpaged_pool_usage: usize,
    quota_nonpaged_pool_usage: usize,
    pagefile_usage: usize,
    peak_pagefile_usage: usize,
    private_usage: usize,
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn GetProcessTimes(
        process: *mut c_void,
        creation: *mut u64,
        exit: *mut u64,
        kernel: *mut u64,
        user: *mut u64,
    ) -> i32;
}

#[cfg(windows)]
#[link(name = "psapi")]
extern "system" {
    fn GetProcessMemoryInfo(
        process: *mut c_void,
        counters: *mut ProcessMemoryCountersEx,
        size: u32,
    ) -> i32;
}

#[cfg(windows)]
fn read_process_memory() -> Option<(usize, usize)> {
    unsafe {
        let mut counters: ProcessMemoryCountersEx = std::mem::zeroed();
        let size = std::mem::size_of::<ProcessMemoryCountersEx>() as u32;
        counters.cb = size;
        let ok = GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size);
        (ok != 0).then_some((counters.working_set_size, counters.private_usage))
    }
}

#[cfg(not(windows))]
fn read_process_memory() -> Option<(usize, usize)> {
    None
}

/// Merkzettel für „nach dem Update direkt weitermorphen“.
fn resume_marker_path() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("resume-live.txt"))
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Vor dem Update aufgerufen, wenn Live-Morph läuft.
fn write_resume_marker() {
    if let Some(path) = resume_marker_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, unix_now().to_string());
    }
}

/// Beim Start: Merkzettel lesen und immer löschen. `true`, wenn er frisch ist.
fn take_resume_marker() -> bool {
    let Some(path) = resume_marker_path() else { return false };
    let Ok(content) = std::fs::read_to_string(&path) else { return false };
    let _ = std::fs::remove_file(&path);
    update::resume_marker_is_fresh(&content, unix_now())
}

fn config_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|base| PathBuf::from(base).join("MORPHR"))
}

/// Ordner der selbst gespeicherten Profile: %LOCALAPPDATA%\MORPHR\profiles
fn profiles_dir() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("profiles"))
}

fn load_config() -> Config {
    config_dir()
        .and_then(|dir| std::fs::read_to_string(dir.join("settings.ini")).ok())
        .map(|text| Config::from_text(&text))
        .unwrap_or_default()
}

fn save_config_text(text: &str) {
    if let Some(dir) = config_dir() {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("settings.ini"), text);
    }
}

/// Reihenfolge, in der beim Start nach dem Cursor-Paket gesucht wird: zuerst das zuletzt gewählte
/// (`zip_path` der Einstellungen; seit v0.25 eine Kopie im Paketordner), dann die alte
/// `library.zip`. Früher kam beim Autostart die `library.zip` zuerst: eine alte, nicht mehr
/// aktualisierte Datei verdrängte dann nach jedem Windows-Neustart das gewählte Paket.
fn startup_candidates(zip_path: &str, library: Option<PathBuf>) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if !zip_path.is_empty() {
        candidates.push(PathBuf::from(zip_path));
    }
    if let Some(library) = library {
        candidates.push(library);
    }
    candidates
}

fn library_zip_path() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("library.zip"))
}

/// Ordner der gespeicherten Cursor-Pakete: %LOCALAPPDATA%\MORPHR\packs
fn packs_dir() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("packs"))
}

/// Legt eine Kopie des ZIPs im Paketordner an (falls noch nicht dort) und gibt deren Pfad zurück.
/// So funktionieren Autostart und Umschalten auch, wenn das Original verschoben wird. Schlägt das
/// Kopieren fehl, wird das Original benutzt. Die alte `library.zip` bleibt unangetastet.
fn adopt_pack(path: &Path) -> PathBuf {
    if path.file_name().is_some_and(|name| name.eq_ignore_ascii_case("library.zip")) {
        return path.to_path_buf();
    }
    match packs_dir() {
        Some(dir) => packs::import_pack(&dir, path).unwrap_or_else(|_| path.to_path_buf()),
        None => path.to_path_buf(),
    }
}

/// Erstes Bild einer Cursordatei (.ani, .cur, .ico, .png), ohne die Formvorbereitung von `parse_ani`.
fn first_frame_raw(data: &[u8]) -> Option<RawFrame> {
    cursorfmt::first_frame(data)
}

/// Macht aus Vorschaubildern Texturen (Name = `prefix-<Nummer>`).
fn thumbs_to_textures(ctx: &egui::Context, prefix: &str, thumbs: &[packs::Thumb]) -> Vec<PackThumbTex> {
    thumbs
        .iter()
        .enumerate()
        .map(|(i, thumb)| {
            let image = ColorImage::from_rgba_unmultiplied([thumb.w, thumb.h], &thumb.rgba);
            PackThumbTex {
                texture: ctx.load_texture(format!("{prefix}-{i}"), image, TextureOptions::LINEAR),
                label: thumb.label.clone(),
            }
        })
        .collect()
}

/// Vorschaubilder eines Pakets: aus der Vorschau-Datei, sonst aus dem ZIP erzeugt und gespeichert.
fn load_or_make_thumbs(path: &Path) -> Result<Vec<packs::Thumb>, String> {
    let len = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    let cache = packs::thumb_path(path);
    if let Ok(bytes) = std::fs::read(&cache) {
        if let Some(thumbs) = packs::decode_thumbs(&bytes, len) {
            return Ok(thumbs);
        }
    }
    let thumbs = make_thumbs(path)?;
    // Das Paket kann inzwischen entfernt worden sein: dann keine Vorschau-Datei zurücklassen.
    if path.exists() {
        let _ = std::fs::write(&cache, packs::encode_thumbs(len, &thumbs));
        if !path.exists() {
            let _ = std::fs::remove_file(&cache);
        }
    }
    Ok(thumbs)
}

/// Geht die Cursordateien eines Pakets in der Reihenfolge der Vorschau durch: nummerierte Cursor
/// nach Nummer (01 Zeiger, 02 Hand, …), danach alle übrigen Dateien in ZIP-Reihenfolge.
/// `visit` bekommt Dateiname und Inhalt und antwortet `Some(true)` (gezeigt), `Some(false)`
/// (übersprungen) oder `None` (abbrechen). Nach `MAX_THUMBS` gezeigten Cursorn ist Schluss.
fn for_each_pack_cursor(
    path: &Path,
    mut visit: impl FnMut(&str, &[u8]) -> Option<bool>,
) -> Result<(), String> {
    let (mut archive, entries) = read_zip(path)?;
    let mut order: Vec<&CursorEntry> = entries.iter().collect();
    // `sort_by_key` ist stabil: Dateien ohne Nummer behalten ihre ZIP-Reihenfolge.
    order.sort_by_key(|entry| {
        entry
            .system_role
            .and_then(|role| CURSOR_ROLES.iter().position(|r| *r == role))
            .unwrap_or(usize::MAX)
    });
    let mut shown = 0;
    for entry in order {
        if shown >= packs::MAX_THUMBS {
            break;
        }
        let mut file = archive.by_index(entry.zip_index).map_err(|e| e.to_string())?;
        if file.size() > packs::MAX_ANI_BYTES {
            continue;
        }
        let mut bytes = Vec::with_capacity(file.size() as usize);
        if file.read_to_end(&mut bytes).is_err() {
            continue;
        }
        match visit(&entry.name, &bytes) {
            Some(true) => shown += 1,
            Some(false) => {}
            None => break,
        }
    }
    Ok(())
}

/// Alle Cursorbilder eines Pakets verkleinern (je das erste Bild der Animation).
/// Die Kachel zeigt davon nur die ersten zwei.
fn make_thumbs(path: &Path) -> Result<Vec<packs::Thumb>, String> {
    let mut thumbs = Vec::new();
    for_each_pack_cursor(path, |name, bytes| {
        let thumb = first_frame_raw(bytes)
            .and_then(|raw| packs::fit_thumb(&raw.rgba, raw.width, raw.height));
        let Some(mut thumb) = thumb else {
            return Some(false);
        };
        thumb.label = packs::thumb_label(name);
        thumbs.push(thumb);
        Some(true)
    })?;
    if thumbs.is_empty() {
        Err("Keine Vorschau möglich".to_owned())
    } else {
        Ok(thumbs)
    }
}

/// Alle Bilder eines Cursors in Vorschaugröße samt Zeitplan (Ende je Schritt in Sekunden).
/// `None` in denselben Fällen, in denen `make_thumbs` die Datei auslässt: So passen die
/// Animationen Platz für Platz zu den Standbildern.
fn make_thumb_animation(data: &[u8]) -> Option<(Vec<packs::Thumb>, Vec<(usize, f32)>)> {
    // Reicht für 64-px-Vorschauen und ist viel schneller als die größte Fassung.
    const WANTED: usize = 128;
    let animation = cursorfmt::animation(data, WANTED, packs::MAX_ANIM_STEPS)?;
    let first = animation.frames.first()?;
    packs::fit_thumb(&first.rgba, first.width, first.height)?;
    let sources: Vec<packs::AnimSource> = animation
        .frames
        .iter()
        .map(|f| (f.rgba.as_slice(), f.width, f.height, f.hot_x, f.hot_y))
        .collect();
    let frames = packs::fit_thumbs(&sources)?;
    let mut end = 0.0;
    let steps = animation
        .steps
        .iter()
        .map(|&(index, jiffies)| {
            end += jiffies as f32 / 60.0;
            (index, end)
        })
        .collect();
    Some((frames, steps))
}

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

fn autostart_enabled() -> bool {
    cfg!(windows)
        && matches!(
            run_registry(&["query", RUN_KEY, "/v", "MORPHR"]),
            Ok(status) if status.success()
        )
}

fn set_autostart(on: bool) -> bool {
    if on {
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let value = format!("\"{}\" --autostart", exe.display());
        matches!(
            run_registry(&["add", RUN_KEY, "/v", "MORPHR", "/t", "REG_SZ", "/d", &value, "/f"]),
            Ok(status) if status.success()
        )
    } else {
        matches!(
            run_registry(&["delete", RUN_KEY, "/v", "MORPHR", "/f"]),
            Ok(status) if status.success()
        )
    }
}

#[cfg(windows)]
fn read_process_cpu_100ns() -> Option<u64> {
    unsafe {
        let (mut created, mut exited, mut kernel, mut user) = (0u64, 0u64, 0u64, 0u64);
        let ok = GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        );
        (ok != 0).then_some(kernel + user)
    }
}

#[cfg(not(windows))]
fn read_process_cpu_100ns() -> Option<u64> {
    None
}

/// Rolle (Index in `CURSOR_ROLES`) aus der Nummer am Dateianfang („01_Zeiger“ → 0).
fn numbered_role(stem: &str) -> Option<usize> {
    stem.get(0..2)
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|n| (1..=17).contains(n))
        .map(|n| n - 1)
}

/// Dateiendung in Kleinbuchstaben.
fn lower_extension(name: &str) -> String {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default()
}

/// Müll, den Programme beim Packen anlegen (macOS-Ordner, „._“-Dateien, versteckte Dateien).
fn is_zip_junk(name: &str) -> bool {
    name.split(['/', '\\'])
        .any(|part| part == "__MACOSX" || part.starts_with("._") || part == ".DS_Store")
}

fn read_zip(path: &Path) -> Result<(ZipArchive<File>, Vec<CursorEntry>), String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mut archive = ZipArchive::new(file).map_err(|e| e.to_string())?;
    // (ZIP-Index, Anzeigename, Rolle nach Nummer, Rolle nach Name, Endung)
    let mut found: Vec<(usize, String, Option<usize>, Option<usize>, String)> = Vec::new();
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(|e| e.to_string())?;
        let ext = lower_extension(entry.name());
        if entry.is_dir() || is_zip_junk(entry.name()) || !cursorfmt::is_cursor_extension(&ext) {
            continue;
        }
        let path = Path::new(entry.name());
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let name = if stem.is_empty() { entry.name().to_owned() } else { stem.replace('_', " ") };
        found.push((index, name, numbered_role(stem), cursorfmt::role_index_from_name(stem), ext));
    }
    // Ohne Nummern im Paket: Rollen aus den Dateinamen ableiten (z. B. „Normal Select.cur“),
    // jede Rolle nur einmal.
    let any_numbered = found.iter().any(|f| f.2.is_some());
    let mut taken = [false; 17];
    let mut entries = Vec::new();
    for (zip_index, name, numbered, by_name, ext) in found {
        let role_index = if any_numbered {
            numbered
        } else {
            by_name.filter(|r| !std::mem::replace(&mut taken[*r], true))
        };
        // Einzelne PNG-Dateien sind nur dann Cursor, wenn sie eine Rolle haben
        // (sonst wären Vorschaubilder im Paket plötzlich Cursor).
        if ext == "png" && role_index.is_none() {
            continue;
        }
        entries.push(CursorEntry { zip_index, name, system_role: role_index.map(|n| CURSOR_ROLES[n]) });
    }
    Ok((archive, entries))
}

fn load_cursor(archive: &mut ZipArchive<File>, index: usize) -> Result<CursorAsset, String> {
    let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
    let name = entry.name().to_owned();
    let mut bytes = Vec::with_capacity(entry.size() as usize);
    entry.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    let stem = Path::new(&name).file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let role = numbered_role(stem).or_else(|| cursorfmt::role_index_from_name(stem));
    parse_cursor_file(&bytes, role)
}

/// Liest eine Cursordatei beliebigen Formats: .ani, .cur, .ico oder .png.
fn parse_cursor_file(data: &[u8], role: Option<usize>) -> Result<CursorAsset, String> {
    if cursorfmt::is_ani(data) {
        return parse_ani(data);
    }
    let wanted = system_cursor_size().clamp(8, CANVAS_W / 2);
    let decoded = cursorfmt::decode_still(data, wanted)?;
    let mut raw = decoded.frame;
    if !decoded.hotspot_known {
        let (x, y) = cursorfmt::default_hotspot(role, raw.width, raw.height);
        raw.hot_x = x.min(raw.width.saturating_sub(1));
        raw.hot_y = y.min(raw.height.saturating_sub(1));
    }
    Ok(CursorAsset { frames: vec![prepare_frame(raw)?], fps: 10.0 })
}

fn parse_ani(data: &[u8]) -> Result<CursorAsset, String> {
    let layout = cursorfmt::parse_ani_layout(data)?;
    // Dieselbe Zielgröße wie `fit_frame`: so wird nichts unnötig verkleinert.
    let wanted = system_cursor_size().clamp(8, CANVAS_W / 2);
    // Jedes Bild nur einmal vorbereiten, auch wenn die Reihenfolge es mehrfach nutzt.
    let mut prepared: Vec<Option<PreparedFrame>> = vec![None; layout.icons.len()];
    let mut first_error: Option<String> = None;
    let mut ready: Vec<(usize, u32)> = Vec::new();
    for (step, &icon_index) in layout.steps.iter().enumerate() {
        if prepared[icon_index].is_none() {
            let result = cursorfmt::decode_icon(layout.icons[icon_index], wanted)
                .and_then(|decoded| prepare_frame(decoded.frame));
            match result {
                Ok(frame) => prepared[icon_index] = Some(frame),
                Err(error) => {
                    first_error.get_or_insert(error);
                    continue;
                }
            }
        }
        ready.push((icon_index, layout.jiffies[step]));
    }
    // Nicht lesbare Bilder werden übersprungen; nur wenn gar keins lesbar ist, ist das ein Fehler.
    if ready.is_empty() {
        return Err(first_error.unwrap_or_else(|| "In der ANI-Datei sind keine Cursorbilder enthalten".to_owned()));
    }
    // Unterschiedliche Zeiten je Schritt werden zu einem gleichmäßigen Takt (Bilder wiederholen sich).
    let jiffies: Vec<u32> = ready.iter().map(|(_, j)| *j).collect();
    let (counts, fps) = cursorfmt::timeline(&jiffies);
    let mut frames = Vec::new();
    for ((icon_index, _), count) in ready.iter().zip(counts) {
        if let Some(frame) = &prepared[*icon_index] {
            for _ in 0..count {
                frames.push(frame.clone());
            }
        }
    }
    Ok(CursorAsset { frames, fps })
}

/// Liest ein Cursorbild (`.cur`/`.ico`, wie es in einer ANI als `icon` steckt). Ein Cursor darf mehrere
/// Bilder in verschiedenen Größen enthalten (z. B. 256×256 und 96×96); Bilder dürfen auch als PNG
/// oder mit 1–32 Bit vorliegen. Gewählt wird wie bei Windows: das kleinste Bild, das mindestens
/// `wanted` Pixel groß ist, sonst das größte. Mit `usize::MAX` ergibt das immer das größte.
#[cfg(test)]
fn decode_cursor_icon(icon: &[u8], wanted: usize) -> Result<RawFrame, String> {
    cursorfmt::decode_icon(icon, wanted).map(|decoded| decoded.frame)
}

fn compress_bytes(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(bytes).map_err(|e| e.to_string())?;
    encoder.finish().map_err(|e| e.to_string())
}

fn decode_cached(
    cache: &mut DecodedFrame,
    assets: &HashMap<usize, CursorAsset>,
    asset_id: usize,
    frame_index: usize,
) -> Result<(), String> {
    if cache.key == Some((asset_id, frame_index)) {
        return Ok(());
    }
    let frame = assets
        .get(&asset_id)
        .and_then(|asset| asset.frames.get(frame_index))
        .ok_or_else(|| "Cursorframe fehlt".to_owned())?;

    let mut rgba_decoder = ZlibDecoder::new(frame.compressed_rgba.as_slice());
    let mut rgba = Vec::with_capacity(frame.width * frame.height * 4);
    rgba_decoder
        .read_to_end(&mut rgba)
        .map_err(|e| e.to_string())?;
    if rgba.len() != frame.width * frame.height * 4 {
        return Err("Entpackte Cursorpixel haben eine falsche Größe".to_owned());
    }

    let mut sdf_decoder = ZlibDecoder::new(frame.compressed_sdf.as_slice());
    let mut sdf_bytes = Vec::with_capacity(SDF_W * SDF_H);
    sdf_decoder
        .read_to_end(&mut sdf_bytes)
        .map_err(|e| e.to_string())?;
    if sdf_bytes.len() != SDF_W * SDF_H {
        return Err("Entpacktes Formfeld hat eine falsche Größe".to_owned());
    }

    cache.rgba = rgba;
    cache.sdf = sdf_bytes.into_iter().map(|value| value as i8).collect();
    cache.key = Some((asset_id, frame_index));
    Ok(())
}

fn prepare_frame(frame: RawFrame) -> Result<PreparedFrame, String> {
    let frame = fit_frame(frame);
    let mut canvas = vec![0u8; CANVAS_W * CANVAS_H * 4];
    let left = CANVAS_W as isize / 2 - frame.hot_x as isize;
    let top = CANVAS_H as isize / 2 - frame.hot_y as isize;
    for y in 0..frame.height {
        for x in 0..frame.width {
            let dx = left + x as isize;
            let dy = top + y as isize;
            if dx < 0 || dy < 0 || dx >= CANVAS_W as isize || dy >= CANVAS_H as isize {
                continue;
            }
            let src = (y * frame.width + x) * 4;
            let dst = (dy as usize * CANVAS_W + dx as usize) * 4;
            canvas[dst..dst + 4].copy_from_slice(&frame.rgba[src..src + 4]);
        }
    }

    let mut mask = vec![0u8; SDF_W * SDF_H];
    for y in 0..SDF_H {
        for x in 0..SDF_W {
            let mut alpha_sum = 0u16;
            for oy in 0..SDF_SCALE {
                for ox in 0..SDF_SCALE {
                    alpha_sum += canvas
                        [((y * SDF_SCALE + oy) * CANVAS_W + x * SDF_SCALE + ox) * 4 + 3]
                        as u16;
                }
            }
            mask[y * SDF_W + x] = u8::from(alpha_sum >= (128 * SDF_SCALE * SDF_SCALE) as u16);
        }
    }
    let inside = distance_to(&mask, 1);
    let outside = distance_to(&mask, 0);
    let sdf: Vec<i8> = (0..mask.len())
        .map(|i| {
            let value = if mask[i] == 1 {
                outside[i] - 0.5
            } else {
                0.5 - inside[i]
            };
            (value * SDF_SCALE as f32 * 2.0)
                .round()
                .clamp(-127.0, 127.0) as i8
        })
        .collect();

    let mut min_x = CANVAS_W;
    let mut min_y = CANVAS_H;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    let mut any = false;
    for (pixel, rgba) in canvas.chunks_exact(4).enumerate() {
        if rgba[3] != 0 {
            let x = pixel % CANVAS_W;
            let y = pixel / CANVAS_W;
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
            any = true;
        }
    }
    let bounds = if any {
        (min_x, min_y, max_x, max_y)
    } else {
        (0, 0, 0, 0)
    };
    let depth = sdf.iter().copied().max().unwrap_or(0).max(0) as f32 * 0.5;
    let core_min = (depth * 0.5).max(1.0);
    let mut overall = ([0.0f32; 3], 0.0f32);
    let mut core = ([0.0f32; 3], 0.0f32);
    let mut rim = ([0.0f32; 3], 0.0f32);
    for (index, pixel) in canvas.chunks_exact(4).enumerate() {
        let alpha = pixel[3] as f32;
        if alpha <= 0.0 {
            continue;
        }
        let distance = sdf[index] as f32 * 0.5;
        for channel in 0..3 {
            overall.0[channel] += pixel[channel] as f32 * alpha;
        }
        overall.1 += alpha;
        if distance >= core_min {
            for channel in 0..3 {
                core.0[channel] += pixel[channel] as f32 * alpha;
            }
            core.1 += alpha;
        }
        if (0.0..=1.0).contains(&distance) {
            for channel in 0..3 {
                rim.0[channel] += pixel[channel] as f32 * alpha;
            }
            rim.1 += alpha;
        }
    }
    let average = |sum: ([f32; 3], f32)| {
        (sum.1 > 0.0).then(|| [sum.0[0] / sum.1, sum.0[1] / sum.1, sum.0[2] / sum.1])
    };
    let any_color = average(overall).unwrap_or([255.0; 3]);
    let body = average(core).unwrap_or(any_color);
    let edge = average(rim).unwrap_or(body);
    let sdf_bytes: Vec<u8> = sdf.iter().map(|&value| value as u8).collect();
    Ok(PreparedFrame {
        compressed_rgba: compress_bytes(&frame.rgba)?,
        compressed_sdf: compress_bytes(&sdf_bytes)?,
        width: frame.width,
        height: frame.height,
        hot_x: frame.hot_x,
        hot_y: frame.hot_y,
        bounds,
        depth,
        body,
        edge,
    })
}

fn edt_1d(values: &[f32]) -> Vec<f32> {
    const INF: f32 = 1.0e20;
    let n = values.len();
    let sites: Vec<usize> = (0..n).filter(|&i| values[i] < INF * 0.5).collect();
    if sites.is_empty() {
        return vec![INF; n];
    }

    let mut vertices = vec![0usize; sites.len()];
    let mut borders = vec![0.0f32; sites.len() + 1];
    let mut k = 0usize;
    vertices[0] = sites[0];
    borders[0] = f32::NEG_INFINITY;
    borders[1] = f32::INFINITY;

    for &q in sites.iter().skip(1) {
        let mut intersection;
        loop {
            let p = vertices[k];
            let qf = q as f32;
            let pf = p as f32;
            intersection = ((values[q] + qf * qf) - (values[p] + pf * pf)) / (2.0 * (qf - pf));
            if intersection > borders[k] || k == 0 {
                break;
            }
            k -= 1;
        }
        k += 1;
        vertices[k] = q;
        borders[k] = intersection;
        borders[k + 1] = f32::INFINITY;
    }

    let mut result = vec![0.0f32; n];
    k = 0;
    for q in 0..n {
        while borders[k + 1] < q as f32 {
            k += 1;
        }
        let delta = q as f32 - vertices[k] as f32;
        result[q] = delta * delta + values[vertices[k]];
    }
    result
}

fn distance_to(mask: &[u8], target: u8) -> Vec<f32> {
    const INF: f32 = 1.0e20;
    let mut horizontal = vec![INF; SDF_W * SDF_H];
    for y in 0..SDF_H {
        let values: Vec<f32> = (0..SDF_W)
            .map(|x| {
                if mask[y * SDF_W + x] == target {
                    0.0
                } else {
                    INF
                }
            })
            .collect();
        let row = edt_1d(&values);
        horizontal[y * SDF_W..(y + 1) * SDF_W].copy_from_slice(&row);
    }

    let mut distances = vec![INF; SDF_W * SDF_H];
    for x in 0..SDF_W {
        let column: Vec<f32> = (0..SDF_H).map(|y| horizontal[y * SDF_W + x]).collect();
        let transformed = edt_1d(&column);
        for y in 0..SDF_H {
            distances[y * SDF_W + x] = transformed[y].sqrt();
        }
    }
    distances
}

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
    let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn rgba_at(frame: &PreparedFrame, rgba: &[u8], x: usize, y: usize) -> [u8; 4] {
    let left = CANVAS_W as isize / 2 - frame.hot_x as isize;
    let top = CANVAS_H as isize / 2 - frame.hot_y as isize;
    let source_x = x as isize - left;
    let source_y = y as isize - top;
    if source_x < 0
        || source_y < 0
        || source_x >= frame.width as isize
        || source_y >= frame.height as isize
    {
        return [0, 0, 0, 0];
    }
    let index = (source_y as usize * frame.width + source_x as usize) * 4;
    [
        rgba[index],
        rgba[index + 1],
        rgba[index + 2],
        rgba[index + 3],
    ]
}

fn blend_pixel(first: [u8; 4], second: [u8; 4], amount: f32) -> [u8; 4] {
    let t = amount.clamp(0.0, 1.0);
    let a0 = first[3] as f32 / 255.0 * (1.0 - t);
    let a1 = second[3] as f32 / 255.0 * t;
    let alpha = a0 + a1;
    if alpha <= f32::EPSILON {
        return [0, 0, 0, 0];
    }
    let mut output = [0u8; 4];
    for channel in 0..3 {
        output[channel] =
            ((first[channel] as f32 * a0 + second[channel] as f32 * a1) / alpha).round() as u8;
    }
    output[3] = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
    output
}

/// Kann Windows diese .ani/.cur-Datei laden? (Der Handle wird sofort wieder freigegeben.)
fn windows_can_load_cursor(path: &Path) -> bool {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let handle = unsafe { LoadCursorFromFileW(wide.as_ptr()) };
    if handle.is_null() {
        false
    } else {
        unsafe { DestroyCursor(handle) };
        true
    }
}

#[cfg(windows)]
fn system_cursor_size() -> usize {
    let width = unsafe { GetSystemMetrics(13) }.max(1) as usize;
    let height = unsafe { GetSystemMetrics(14) }.max(1) as usize;
    width.max(height)
}

#[cfg(not(windows))]
fn system_cursor_size() -> usize {
    32
}

/// Shrinks a frame once, when it is imported, to the size Windows would show it at.
/// All later work (outline fields, morphing, overlay) then runs on small images.
fn fit_frame(frame: RawFrame) -> RawFrame {
    let side = frame.width.max(frame.height).max(1);
    // The hotspot sits in the middle of the canvas, so a frame may be half a canvas wide.
    let target = system_cursor_size().clamp(8, CANVAS_W / 2);
    if side <= target || frame.width == 0 || frame.height == 0 {
        return frame;
    }
    let scale = (target as f32 / side as f32).max(0.1);
    let new_w = ((frame.width as f32 * scale).round() as usize).max(1);
    let new_h = ((frame.height as f32 * scale).round() as usize).max(1);
    let step_x = frame.width as f32 / new_w as f32;
    let step_y = frame.height as f32 / new_h as f32;
    let mut rgba = vec![0u8; new_w * new_h * 4];
    for y in 0..new_h {
        let y0 = y as f32 * step_y;
        let y1 = (y0 + step_y).min(frame.height as f32);
        for x in 0..new_w {
            let x0 = x as f32 * step_x;
            let x1 = (x0 + step_x).min(frame.width as f32);
            let mut color = [0.0f32; 3];
            let mut alpha_sum = 0.0f32;
            let mut weight_sum = 0.0f32;
            for py in (y0.floor() as usize)..(y1.ceil() as usize).min(frame.height) {
                let wy = ((py as f32 + 1.0).min(y1) - (py as f32).max(y0)).max(0.0);
                for px in (x0.floor() as usize)..(x1.ceil() as usize).min(frame.width) {
                    let wx = ((px as f32 + 1.0).min(x1) - (px as f32).max(x0)).max(0.0);
                    let weight = wx * wy;
                    let index = (py * frame.width + px) * 4;
                    let alpha = frame.rgba[index + 3] as f32 / 255.0;
                    for channel in 0..3 {
                        color[channel] += frame.rgba[index + channel] as f32 * alpha * weight;
                    }
                    alpha_sum += alpha * weight;
                    weight_sum += weight;
                }
            }
            if weight_sum > 0.0 && alpha_sum > 0.0 {
                let out = (y * new_w + x) * 4;
                for channel in 0..3 {
                    rgba[out + channel] =
                        (color[channel] / alpha_sum).round().clamp(0.0, 255.0) as u8;
                }
                rgba[out + 3] = (alpha_sum / weight_sum * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    RawFrame {
        width: new_w,
        height: new_h,
        hot_x: ((frame.hot_x as f32 / step_x).round() as usize).min(new_w - 1),
        hot_y: ((frame.hot_y as f32 / step_y).round() as usize).min(new_h - 1),
        rgba,
    }
}

fn frame_info(frame: &PreparedFrame) -> SideInfo {
    SideInfo {
        depth: frame.depth,
        body: frame.body,
        edge: frame.edge,
        bounds: frame.bounds,
    }
}

fn lerp(first: f32, second: f32, t: f32) -> f32 {
    first + (second - first) * t
}

fn lerp3(first: [f32; 3], second: [f32; 3], t: f32) -> [f32; 3] {
    [
        lerp(first[0], second[0], t),
        lerp(first[1], second[1], t),
        lerp(first[2], second[2], t),
    ]
}

fn mix_info(first: &SideInfo, second: &SideInfo, t: f32) -> SideInfo {
    SideInfo {
        depth: lerp(first.depth, second.depth, t),
        body: lerp3(first.body, second.body, t),
        edge: lerp3(first.edge, second.edge, t),
        bounds: (
            first.bounds.0.min(second.bounds.0),
            first.bounds.1.min(second.bounds.1),
            first.bounds.2.max(second.bounds.2),
            first.bounds.3.max(second.bounds.3),
        ),
    }
}

fn grow_bounds(
    bounds: (usize, usize, usize, usize),
    margin: usize,
) -> (usize, usize, usize, usize) {
    (
        bounds.0.saturating_sub(margin),
        bounds.1.saturating_sub(margin),
        (bounds.2 + margin).min(CANVAS_W - 1),
        (bounds.3 + margin).min(CANVAS_H - 1),
    )
}

/// Copies one side unchanged: real pixels, no reconstruction from the outline.
fn settle<F, P>(sdf: F, pixel: P, info: &SideInfo) -> (Vec<u8>, Vec<i8>, SideInfo)
where
    F: Fn(usize) -> f32,
    P: Fn(usize, usize) -> [u8; 4],
{
    let mut out = vec![0u8; CANVAS_W * CANVAS_H * 4];
    let mut out_sdf = vec![-127i8; SDF_W * SDF_H];
    let (x0, y0, x1, y1) = grow_bounds(info.bounds, 3);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let field = y * SDF_W + x;
            out_sdf[field] = (sdf(field) * 2.0).round().clamp(-127.0, 127.0) as i8;
            let value = pixel(x, y);
            let index = (y * CANVAS_W + x) * 4;
            out[index..index + 4].copy_from_slice(&value);
        }
    }
    (out, out_sdf, *info)
}

/// Shape morph between two cursors.
///
/// Both outlines are signed distance fields (positive inside). They are interpolated
/// into one single solid shape whose area is kept at the interpolated area of both
/// cursors, so the cursor never shrinks, never gets thin and never turns transparent.
/// Edges are re-sharpened with the field gradient so they stay crisp in the middle of
/// the transition. At `t <= 0` / `t >= 1` the real cursor pixels are returned untouched.
fn blend_morph<FA, PA, FB, PB>(
    sdf_a: FA,
    pixel_a: PA,
    info_a: &SideInfo,
    sdf_b: FB,
    pixel_b: PB,
    info_b: &SideInfo,
    t: f32,
) -> (Vec<u8>, Vec<i8>, SideInfo)
where
    FA: Fn(usize) -> f32,
    PA: Fn(usize, usize) -> [u8; 4],
    FB: Fn(usize) -> f32,
    PB: Fn(usize, usize) -> [u8; 4],
{
    // Überschwingende Kurven liefern kurz Werte über 1: die Form wird dann über das Ziel
    // hinaus fortgesetzt (Extrapolation), die Farben bleiben beim Ziel.
    let te = t.clamp(0.0, effects::MAX_EASE);
    let over = (te - 1.0).max(0.0);
    let t = te.min(1.0);
    if over <= 0.0 && t >= 1.0 {
        return settle(sdf_b, pixel_b, info_b);
    }
    if te <= 0.0 {
        return settle(sdf_a, pixel_a, info_a);
    }
    let mut out = vec![0u8; CANVAS_W * CANVAS_H * 4];
    let mut out_sdf = vec![-127i8; SDF_W * SDF_H];

    let region = grow_bounds(mix_info(info_a, info_b, 0.0).bounds, 12);
    let (x0, y0, x1, y1) = region;
    let width = x1 - x0 + 1;
    let height = y1 - y0 + 1;
    // `t` ist bereits der gewählte Verlauf (Ease) des Aufrufers; `tc` für Farben auf 0–1 begrenzt.
    let tc = te.min(1.0);
    // Am Anfang/Ende wird zu den echten Pixeln übergeblendet, damit es kein Springen gibt.
    // Beim Überschwingen gilt die berechnete Form, nicht das Originalbild des Ziels.
    let real_a = 1.0 - smoothstep(0.0, 0.2, t);
    let real_b = smoothstep(0.8, 1.0, t) * (1.0 - smoothstep(0.0, 0.05, over));

    // Pass 1: interpolate both fields and measure how much area each cursor covers.
    let mut values: Vec<f32> = Vec::with_capacity(width * height);
    let mut diffs: Vec<f32> = Vec::with_capacity(width * height);
    let mut area_a = 0usize;
    let mut area_b = 0usize;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let field = y * SDF_W + x;
            let a = sdf_a(field);
            let b = sdf_b(field);
            if a > 0.0 {
                area_a += 1;
            }
            if b > 0.0 {
                area_b += 1;
            }
            values.push(a * (1.0 - te) + b * te);
            diffs.push(b - a);
        }
    }
    // Shift the field so the shape keeps the interpolated area (no shrinking).
    let target_area = (area_a as f32 * (1.0 - te) + area_b as f32 * te).round() as usize;
    let rank = target_area.clamp(1, values.len() - 1);
    let mut scratch = values.clone();
    scratch.select_nth_unstable_by(rank, |left, right| right.total_cmp(left));
    let bias = (-scratch[rank]).clamp(-1.0, 8.0);
    for value in values.iter_mut() {
        *value += bias;
    }

    let body = lerp3(info_a.body, info_b.body, tc);
    let edge = lerp3(info_a.edge, info_b.edge, tc);
    let shadow_a = 1.0 - smoothstep(0.0, 0.5, t);
    let shadow_b = smoothstep(0.5, 1.0, t);
    let at = |x: usize, y: usize| values[(y - y0) * width + (x - x0)];
    let mut deepest = 0.0f32;

    // Pass 2: sharpen the edge, then colour every pixel.
    for y in y0..=y1 {
        for x in x0..=x1 {
            let field = y * SDF_W + x;
            let left = x.saturating_sub(1).max(x0);
            let right = (x + 1).min(x1);
            let up = y.saturating_sub(1).max(y0);
            let down = (y + 1).min(y1);
            let gx = (at(right, y) - at(left, y)) * 0.5;
            let gy = (at(x, down) - at(x, up)) * 0.5;
            let gradient = (gx * gx + gy * gy).sqrt().clamp(0.35, 1.0);
            let signed = at(x, y) / gradient;
            deepest = deepest.max(signed);
            out_sdf[field] = (signed * 2.0).round().clamp(-127.0, 127.0) as i8;
            let cover = smoothstep(-0.75, 0.75, signed);

            let pa = pixel_a(x, y);
            let pb = pixel_b(x, y);
            let alpha_a = pa[3] as f32 / 255.0;
            let alpha_b = pb[3] as f32 / 255.0;
            // Soft pixels (drop shadows, anti-aliasing) fade over instead of popping.
            let soft_a = if alpha_a < 0.75 { alpha_a } else { 0.0 };
            let soft_b = if alpha_b < 0.75 { alpha_b } else { 0.0 };
            let floor = (soft_a * shadow_a + soft_b * shadow_b).min(1.0);
            let alpha = cover.max(floor);
            let fade = real_a > 0.0 || real_b > 0.0;
            if alpha <= 0.002 && !(fade && (alpha_a * real_a + alpha_b * real_b) > 0.002) {
                continue;
            }

            let edginess = 1.0 - smoothstep(0.0, 1.6, signed);
            let weight_b = (tc + (diffs[(y - y0) * width + (x - x0)] / 8.0).clamp(-0.5, 0.5) * 0.5)
                .clamp(0.0, 1.0);
            let wa = alpha_a * (1.0 - weight_b);
            let wb = alpha_b * weight_b;
            let wsum = wa + wb;
            let presence = (alpha_a + alpha_b).min(1.0);
            let index = (y * CANVAS_W + x) * 4;
            let mut premult = [0.0f32; 3];
            for channel in 0..3 {
                let fill = body[channel] * (1.0 - edginess) + edge[channel] * edginess;
                let real = if wsum > 0.0001 {
                    (pa[channel] as f32 * wa + pb[channel] as f32 * wb) / wsum
                } else {
                    fill
                };
                let color = fill * (1.0 - presence) + real * presence;
                let morph = color * alpha;
                premult[channel] = if fade {
                    // Vormultipliziert zwischen Morph und echten Pixeln mischen.
                    morph * (1.0 - real_a - real_b)
                        + pa[channel] as f32 * alpha_a * real_a
                        + pb[channel] as f32 * alpha_b * real_b
                } else {
                    morph
                };
            }
            let final_alpha = if fade {
                (alpha * (1.0 - real_a - real_b) + alpha_a * real_a + alpha_b * real_b).clamp(0.0, 1.0)
            } else {
                alpha
            };
            if final_alpha > 0.002 {
                for channel in 0..3 {
                    out[index + channel] =
                        (premult[channel] / final_alpha).round().clamp(0.0, 255.0) as u8;
                }
            }
            out[index + 3] = (final_alpha * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    (
        out,
        out_sdf,
        SideInfo {
            depth: deepest.max(0.0),
            body,
            edge,
            bounds: region,
        },
    )
}

/// Zeichnet das MORPHR-Symbol (Rundquadrat mit Verlauf und weißem „M“) kantengeglättet
/// in beliebiger Größe. Rückgabe: RGBA, nicht vormultipliziert.
/// Bildrate bei V-Sync: Bildwiederholrate des Monitors (unbekannt → 60).
fn vsync_fps(display_hz: u32) -> u32 {
    if display_hz < 24 {
        60
    } else {
        display_hz.min(360)
    }
}

/// Bildwiederholrate des Monitors unter dem Mauszeiger in Hz; 0 = unbekannt.
#[cfg(windows)]
fn display_refresh_hz_at_cursor() -> u32 {
    unsafe {
        let mut point = Point { x: 0, y: 0 };
        if GetCursorPos(&mut point) == 0 {
            return 0;
        }
        let monitor = MonitorFromPoint(point, 2); // MONITOR_DEFAULTTONEAREST
        if monitor.is_null() {
            return 0;
        }
        let mut info = MonitorInfoEx {
            size: std::mem::size_of::<MonitorInfoEx>() as u32,
            monitor: [0; 4],
            work: [0; 4],
            flags: 0,
            device: [0; 32],
        };
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return 0;
        }
        // DEVMODEW (220 Bytes) als u32-Feld: dmSize liegt bei Byte 68, dmDisplayFrequency bei Byte 184.
        let mut mode = [0u32; 55];
        mode[17] = 220;
        if EnumDisplaySettingsW(info.device.as_ptr(), 0xFFFF_FFFF, mode.as_mut_ptr()) == 0 {
            return 0;
        }
        let hz = mode[46];
        if hz > 1 {
            hz
        } else {
            0
        }
    }
}

#[cfg(windows)]
#[repr(C)]
struct MonitorInfoEx {
    size: u32,
    monitor: [i32; 4],
    work: [i32; 4],
    flags: u32,
    device: [u16; 32],
}
#[cfg(windows)]
const _: () = assert!(std::mem::size_of::<MonitorInfoEx>() == 104);

/// Baut eine .ico-Datei (32-Bit-BMP-Einträge) aus dem gezeichneten MORPHR-Symbol.
fn ico_file_bytes(sizes: &[usize]) -> Vec<u8> {
    let mut images: Vec<(usize, Vec<u8>)> = Vec::new();
    for &side in sizes {
        let rgba = icon_rgba(side);
        let mut dib = Vec::with_capacity(40 + side * side * 4 + side * side.div_ceil(32) * 4);
        dib.extend_from_slice(&40u32.to_le_bytes()); // BITMAPINFOHEADER
        dib.extend_from_slice(&(side as i32).to_le_bytes());
        dib.extend_from_slice(&((side * 2) as i32).to_le_bytes()); // Höhe inkl. AND-Maske
        dib.extend_from_slice(&1u16.to_le_bytes());
        dib.extend_from_slice(&32u16.to_le_bytes());
        dib.extend_from_slice(&[0u8; 24]); // keine Kompression, Rest 0
        for y in (0..side).rev() {
            for x in 0..side {
                let i = (y * side + x) * 4;
                dib.extend_from_slice(&[rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
            }
        }
        let mask_row = side.div_ceil(32) * 4;
        dib.extend(std::iter::repeat(0u8).take(mask_row * side)); // AND-Maske: alles sichtbar (Alpha zählt)
        images.push((side, dib));
    }
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + images.len() * 16;
    for (side, dib) in &images {
        out.push(if *side >= 256 { 0 } else { *side as u8 });
        out.push(if *side >= 256 { 0 } else { *side as u8 });
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(dib.len() as u32).to_le_bytes());
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += dib.len();
    }
    for (_, dib) in images {
        out.extend_from_slice(&dib);
    }
    out
}

fn icon_rgba(side: usize) -> Vec<u8> {
    let side = side.max(8);
    let n = side as f32;
    let mut rgba = vec![0u8; side * side * 4];
    let points = [
        (0.25f32, 0.73f32),
        (0.25, 0.28),
        (0.50, 0.53),
        (0.75, 0.28),
        (0.75, 0.73),
    ];
    let half = 0.47f32; // halbe Kantenlänge des Quadrats (Anteil der Bildgröße)
    let radius = 0.22f32;
    let stroke = 0.058f32.max(0.9 / n); // halbe Strichbreite, bei kleinen Größen nie dünner als ~1,8 px
    for y in 0..side {
        for x in 0..side {
            let px = (x as f32 + 0.5) / n;
            let py = (y as f32 + 0.5) / n;
            let qx = (px - 0.5).abs() - (half - radius);
            let qy = (py - 0.5).abs() - (half - radius);
            let box_distance = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius;
            let mut nearest = f32::MAX;
            for segment in points.windows(2) {
                let (ax, ay) = segment[0];
                let (bx, by) = segment[1];
                let (vx, vy) = (bx - ax, by - ay);
                let t = (((px - ax) * vx + (py - ay) * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
                nearest = nearest.min((px - ax - t * vx).hypot(py - ay - t * vy));
            }
            // Abdeckung pro Pixel aus dem Abstand: weiche Kanten statt Treppenstufen.
            let cover_box = (0.5 - box_distance * n).clamp(0.0, 1.0);
            let cover_m = (0.5 - (nearest - stroke) * n).clamp(0.0, 1.0);
            let mix = (px + py) / 2.0;
            let background = [70.0 + 69.0 * mix, 58.0 + 16.0 * mix, 198.0 + 57.0 * mix];
            let index = (y * side + x) * 4;
            for channel in 0..3 {
                let value = background[channel] + (255.0 - background[channel]) * cover_m;
                rgba[index + channel] = value.round().clamp(0.0, 255.0) as u8;
            }
            rgba[index + 3] = (cover_box * 255.0).round() as u8;
        }
    }
    rgba
}

fn morphr_window_icon() -> egui::IconData {
    const SIDE: usize = 64;
    egui::IconData {
        rgba: icon_rgba(SIDE),
        width: SIDE as u32,
        height: SIDE as u32,
    }
}

/// Erzeugt ein Windows-Symbol (HICON) in exakt der verlangten Größe, damit Windows
/// nichts mehr (hässlich) herunterskalieren muss.
#[cfg(windows)]
fn create_hicon(side: usize) -> *mut c_void {
    let rgba = icon_rgba(side);
    let mask_row = side.div_ceil(32) * 4;
    let image_bytes = side * side * 4 + mask_row * side;
    let mut data: Vec<u8> = Vec::with_capacity(40 + image_bytes);
    data.extend_from_slice(&40u32.to_le_bytes()); // BITMAPINFOHEADER
    data.extend_from_slice(&(side as i32).to_le_bytes());
    data.extend_from_slice(&((side * 2) as i32).to_le_bytes()); // XOR- plus AND-Maske
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&32u16.to_le_bytes());
    data.extend_from_slice(&0u32.to_le_bytes());
    data.extend_from_slice(&(image_bytes as u32).to_le_bytes());
    data.extend_from_slice(&[0u8; 16]);
    for y in (0..side).rev() {
        for x in 0..side {
            let i = (y * side + x) * 4;
            data.extend_from_slice(&[rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
        }
    }
    data.resize(data.len() + mask_row * side, 0);
    unsafe {
        CreateIconFromResourceEx(
            data.as_ptr(),
            data.len() as u32,
            1,
            0x0003_0000,
            side as i32,
            side as i32,
            0,
        )
    }
}

#[cfg(windows)]
static WINDOW_ICONS_DONE: AtomicBool = AtomicBool::new(false);
#[cfg(windows)]
static WINDOW_ICON_TRIES: AtomicU32 = AtomicU32::new(0);

/// Setzt für Fenster-/Taskleistensymbol passend große, scharfe Symbole (16 px klein, 32 px groß,
/// jeweils in der von Windows verlangten Größe). Wird bis zum Erfolg pro Frame versucht.
#[cfg(windows)]
fn try_set_window_icons() {
    if WINDOW_ICONS_DONE.load(Ordering::Relaxed)
        || WINDOW_ICON_TRIES.fetch_add(1, Ordering::Relaxed) > 600
    {
        return;
    }
    unsafe {
        let title: Vec<u16> = "MORPHR\0".encode_utf16().collect();
        let window = FindWindowW(std::ptr::null(), title.as_ptr());
        if window.is_null() {
            return;
        }
        let mut process_id = 0u32;
        GetWindowThreadProcessId(window, &mut process_id);
        if process_id != GetCurrentProcessId() {
            return;
        }
        let small = create_hicon(GetSystemMetrics(49).max(16) as usize); // SM_CXSMICON
        let big = create_hicon(GetSystemMetrics(11).max(32) as usize); // SM_CXICON
        if small.is_null() || big.is_null() {
            if !small.is_null() {
                DestroyIcon(small);
            }
            if !big.is_null() {
                DestroyIcon(big);
            }
            return;
        }
        SendMessageW(window, 0x0080, 0, small as isize); // WM_SETICON, ICON_SMALL
        SendMessageW(window, 0x0080, 1, big as isize); // WM_SETICON, ICON_BIG
        WINDOW_ICONS_DONE.store(true, Ordering::Relaxed);
    }
}

/// Wahr, wenn der Prozess mit UIAccess läuft (Token-Eigenschaft `TokenUIAccess`).
#[cfg(windows)]
fn process_has_uiaccess() -> bool {
    unsafe {
        let mut token: *mut c_void = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), 0x0008, &mut token) == 0 {
            return false;
        }
        let mut value: u32 = 0;
        let mut returned: u32 = 0;
        let ok = GetTokenInformation(
            token,
            26,
            (&mut value as *mut u32).cast::<c_void>(),
            4,
            &mut returned,
        );
        CloseHandle(token);
        ok != 0 && value != 0
    }
}

/// Dateiname (klein geschrieben) des Programms, dem das aktive Fenster gehört, z. B. `krita.exe`.
/// `None`, wenn es kein aktives Fenster gibt oder Windows den Zugriff verweigert (etwa bei
/// geschützten Prozessen). Braucht nur das Recht „Informationen abfragen (eingeschränkt)“.
#[cfg(windows)]
fn foreground_exe_name() -> Option<String> {
    unsafe {
        let window = GetForegroundWindow();
        if window.is_null() {
            return None;
        }
        let mut process_id = 0u32;
        GetWindowThreadProcessId(window, &mut process_id);
        if process_id == 0 {
            return None;
        }
        // PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
        let process = OpenProcess(0x1000, 0, process_id);
        if process.is_null() {
            return None;
        }
        let mut buffer = [0u16; 520];
        let mut length = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut length);
        CloseHandle(process);
        if ok == 0 || length == 0 || length as usize > buffer.len() {
            return None;
        }
        let path = String::from_utf16_lossy(&buffer[..length as usize]);
        let name = apprules::exe_from_path(&path);
        (!name.is_empty()).then_some(name)
    }
}

#[cfg(not(windows))]
fn foreground_exe_name() -> Option<String> {
    None
}

/// Messwerte für die Vollbild-Erkennung (die Entscheidung trifft `fullscreen::wants_real_cursor`).
#[cfg(windows)]
fn fullscreen_probe() -> fullscreen::Probe {
    let mut state = 0i32;
    // S_OK = 0; bei Fehler bleibt der Status „unbekannt“.
    let notification_state = if unsafe { SHQueryUserNotificationState(&mut state) } >= 0 {
        state
    } else {
        0
    };
    fullscreen::Probe {
        notification_state,
        foreground_fullscreen: foreground_is_fullscreen(),
    }
}

/// Wahr, wenn das aktive Fenster ein Vollbild ist: kein Titelbalken und es deckt den ganzen
/// Monitor ab (auch Randlos-Vollbild von Spielen). Normale, auch maximierte Fenster zählen nicht,
/// ebenso wenig Desktop, Taskleiste und MORPHR selbst.
#[cfg(windows)]
fn foreground_is_fullscreen() -> bool {
    unsafe {
        let window = GetForegroundWindow();
        if window.is_null() || window == GetShellWindow() || window == GetDesktopWindow() {
            return false;
        }
        if IsWindowVisible(window) == 0 || IsIconic(window) != 0 {
            return false;
        }
        let mut process_id = 0u32;
        GetWindowThreadProcessId(window, &mut process_id);
        if process_id == GetCurrentProcessId() {
            return false;
        }
        let mut class = [0u16; 64];
        let length = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
        let class = String::from_utf16_lossy(&class[..length.min(class.len())]);
        if matches!(
            class.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        ) {
            return false;
        }
        // GWL_STYLE = -16; WS_CAPTION = 0x00C00000 (normale Fenster haben einen Titelbalken).
        if (GetWindowLongW(window, -16) as u32) & 0x00C0_0000 != 0 {
            return false;
        }
        let mut rect = RectI { left: 0, top: 0, right: 0, bottom: 0 };
        if GetWindowRect(window, &mut rect) == 0 {
            return false;
        }
        let monitor = MonitorFromWindow(window, 2); // MONITOR_DEFAULTTONEAREST
        if monitor.is_null() {
            return false;
        }
        let mut info = MonitorInfoEx {
            size: std::mem::size_of::<MonitorInfoEx>() as u32,
            monitor: [0; 4],
            work: [0; 4],
            flags: 0,
            device: [0; 32],
        };
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return false;
        }
        let area = info.monitor;
        rect.left <= area[0] && rect.top <= area[1] && rect.right >= area[2] && rect.bottom >= area[3]
    }
}

/// Wahr, wenn der aktuelle Eingabe-Desktop nicht zugänglich ist (UAC-Abfrage auf dem
/// sicheren Desktop, Sperrbildschirm, Strg+Alt+Entf).
#[cfg(windows)]
fn input_desktop_blocked() -> bool {
    unsafe {
        let desktop = OpenInputDesktop(0, 0, 0x0100); // DESKTOP_SWITCHDESKTOP
        if desktop.is_null() {
            true
        } else {
            CloseDesktop(desktop);
            false
        }
    }
}

#[cfg(windows)]
fn recover_abandoned_cursor_override() {
    let Some(base) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) else {
        return;
    };
    let marker = base.join("MORPHR").join("blank-cursors-active");
    if marker.exists() {
        let backup = base.join("MORPHR").join("previous-cursors.reg");
        let recovered = restore_saved_cursor_settings(&backup)
            || unsafe { SystemParametersInfoW(0x0057, 0, std::ptr::null_mut(), 0) } != 0;
        if recovered {
            ensure_cursor_visible();
            let _ = std::fs::remove_file(marker);
        }
    }
}

/// Nach `--watchdog <pid>`: wartet auf das Ende des MORPHR-Hauptprozesses und stellt danach die
/// Cursor wieder her, falls noch transparente Platzhalter installiert sind.
#[cfg(windows)]
fn run_watchdog(parent_pid: u32) {
    unsafe {
        let parent = OpenProcess(0x0010_0000, 0, parent_pid); // SYNCHRONIZE
        if !parent.is_null() {
            WaitForSingleObject(parent, 0xFFFF_FFFF);
            CloseHandle(parent);
        }
    }
    // Dem Hauptprozess einen Moment geben, falls er sich gerade regulär beendet.
    std::thread::sleep(Duration::from_millis(400));
    let marker_present = std::env::var_os("LOCALAPPDATA")
        .map(|base| PathBuf::from(base).join("MORPHR").join("blank-cursors-active").exists())
        .unwrap_or(false);
    if marker_present {
        log_line("Wächter: MORPHR wurde unerwartet beendet, Cursor werden wiederhergestellt.");
        recover_abandoned_cursor_override();
    }
}

#[cfg(windows)]
fn spawn_watchdog() -> Option<std::process::Child> {
    let exe = std::env::current_exe().ok()?;
    Command::new(exe)
        .arg("--watchdog")
        .arg(std::process::id().to_string())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn()
        .ok()
}

/// Notfall-Rückgabe der Cursor aus dem Absturz-Hook (Panic): vollständige Wiederherstellung.
#[cfg(windows)]
fn emergency_restore_cursors(full: bool) {
    let Some(base) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) else {
        return;
    };
    let dir = base.join("MORPHR");
    if !dir.join("blank-cursors-active").exists() {
        return;
    }
    if full && restore_saved_cursor_settings(&dir.join("previous-cursors.reg")) {
        let _ = std::fs::remove_file(dir.join("blank-cursors-active"));
    } else {
        unsafe { SystemParametersInfoW(0x0057, 0, std::ptr::null_mut(), 0) };
        ensure_cursor_visible();
    }
}

#[cfg(windows)]
unsafe extern "system" fn crash_exception_filter(_info: *mut c_void) -> i32 {
    // Harter Absturz (z. B. Zugriffsverletzung): nur das Allernötigste, kein neuer Prozess.
    log_line("Absturz (Ausnahme) erkannt, Systemcursor werden neu geladen.");
    emergency_restore_cursors(false);
    0 // EXCEPTION_CONTINUE_SEARCH
}

#[cfg(windows)]
fn install_crash_guard() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log_line(&format!("Absturz (Panic): {info}"));
        emergency_restore_cursors(true);
        previous(info);
    }));
    unsafe { SetUnhandledExceptionFilter(Some(crash_exception_filter)) };
}

/// Räumt Temp-Ordner früherer Downloads/Vorschauen auf (z. B. nach einem Absturz mitten im Laden).
fn clean_temp_downloads() {
    for name in ["MORPHR-Packs", "MORPHR-Preview"] {
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join(name));
    }
}

fn main() -> eframe::Result<()> {
    clean_temp_downloads();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--watchdog" => {
                #[cfg(windows)]
                {
                    if let Some(pid) = args.next().and_then(|value| value.parse::<u32>().ok()) {
                        run_watchdog(pid);
                    }
                }
                return Ok(());
            }
            "--write-icon" => {
                // Wird vom Installer genutzt: schreibt ein mehrgrößiges .ico für Verknüpfungen.
                if let Some(path) = args.next() {
                    if let Err(error) = std::fs::write(&path, ico_file_bytes(&[16, 24, 32, 48, 64, 128, 256])) {
                        log_line(&format!("Icon konnte nicht geschrieben werden: {error}"));
                    }
                }
                return Ok(());
            }
            _ => {}
        }
    }
    #[cfg(windows)]
    install_crash_guard();
    let autostart = std::env::args().any(|arg| arg == "--autostart");
    #[cfg(windows)]
    unsafe {
        let name: Vec<u16> = format!("{}\0", reopen_event_name())
            .encode_utf16()
            .collect();
        let running = OpenEventW(2, 0, name.as_ptr());
        if !running.is_null() {
            SetEvent(running);
            CloseHandle(running);
            return Ok(());
        }
    }
    #[cfg(windows)]
    recover_abandoned_cursor_override();
    if autostart {
        // Beim Windows-Start dem Desktop (Taskleiste, Infobereich) etwas Zeit geben.
        std::thread::sleep(Duration::from_millis(3000));
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1180.0, 800.0])
            .with_min_inner_size([880.0, 600.0])
            .with_visible(!autostart)
            .with_icon(morphr_window_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "MORPHR",
        options,
        Box::new(move |cc| {
            let config = load_config();
            let mut app = CursorApp::default();
            app.apply_config(&config);
            let first_run = config_dir().is_some_and(|dir| !dir.join("settings.ini").exists());
            app.intro = intro::startup_mode(&app.intro_seen, first_run, APP_VERSION);
            app.resume_live = take_resume_marker();
            if app.update_check {
                // Erst nach ein paar Sekunden, damit das Laden des Cursor-Packs nicht konkurriert.
                let repaint = cc.egui_ctx.clone();
                update::start_check(&app.update, APP_VERSION, 4000, move || repaint.request_repaint());
            }
            #[cfg(windows)]
            app.start_background_signal(&cc.egui_ctx);
            app.autostart = autostart_enabled();
            let candidates = startup_candidates(&config.zip_path, library_zip_path());
            if let Some(path) = candidates.into_iter().find(|path| path.is_file()) {
                if autostart {
                    // Unsichtbarer Start: hier zeichnet kein Fenster, also direkt und ohne Umweg.
                    if app.load_zip(&cc.egui_ctx, path) {
                        app.restore_selection(&config);
                        app.preload_assets_sync();
                        app.apply_windows_cursors();
                        app.resume_live = false;
                    }
                } else {
                    // Sichtbarer Start: das Fenster erscheint sofort (mit Ladebildschirm), das
                    // Pack wird im Hintergrund gelesen und danach die letzte Auswahl wiederhergestellt.
                    app.start_zip_load(&cc.egui_ctx, path, Some(config.clone()));
                }
            }
            if autostart {
                let visible = !app.live_enabled;
                cc.egui_ctx
                    .send_viewport_cmd(egui::ViewportCommand::Visible(visible));
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Baut ein 32-Bit-Cursorbild (DIB mit Maske) der Größe `side`, einfarbig mit Alpha 255.
    fn test_dib(side: usize, color: [u8; 3]) -> Vec<u8> {
        let mut dib = Vec::new();
        dib.extend_from_slice(&40u32.to_le_bytes());
        dib.extend_from_slice(&(side as i32).to_le_bytes());
        dib.extend_from_slice(&((side * 2) as i32).to_le_bytes());
        dib.extend_from_slice(&1u16.to_le_bytes());
        dib.extend_from_slice(&32u16.to_le_bytes());
        dib.extend_from_slice(&[0u8; 24]);
        for _ in 0..side * side {
            dib.extend_from_slice(&[color[2], color[1], color[0], 255]);
        }
        dib.extend(std::iter::repeat(0u8).take(((side + 31) / 32) * 4 * side));
        dib
    }

    /// Cursor mit beliebig vielen Bildern: (Kantenlänge, Hotspot, Farbe).
    fn test_cursor(images: &[(usize, (u16, u16), [u8; 3])]) -> Vec<u8> {
        let mut out = vec![0, 0, 2, 0];
        out.extend_from_slice(&(images.len() as u16).to_le_bytes());
        let mut offset = 6 + 16 * images.len();
        let dibs: Vec<Vec<u8>> = images.iter().map(|(side, _, color)| test_dib(*side, *color)).collect();
        for ((side, hot, _), dib) in images.iter().zip(&dibs) {
            // 256 steht im Verzeichnis als 0, wie in echten Cursordateien.
            let dir = if *side >= 256 { 0 } else { *side as u8 };
            out.extend_from_slice(&[dir, dir, 0, 0]);
            out.extend_from_slice(&hot.0.to_le_bytes());
            out.extend_from_slice(&hot.1.to_le_bytes());
            out.extend_from_slice(&(dib.len() as u32).to_le_bytes());
            out.extend_from_slice(&(offset as u32).to_le_bytes());
            offset += dib.len();
        }
        for dib in dibs {
            out.extend_from_slice(&dib);
        }
        out
    }

    #[test]
    fn cursor_with_one_image_still_loads() {
        let icon = test_cursor(&[(32, (3, 4), [10, 20, 30])]);
        let frame = decode_cursor_icon(&icon, 32).unwrap();
        assert_eq!((frame.width, frame.height, frame.hot_x, frame.hot_y), (32, 32, 3, 4));
        assert_eq!(&frame.rgba[0..4], &[10, 20, 30, 255]);
    }

    #[test]
    fn cursor_with_several_images_picks_like_windows() {
        // Wie die Sticker-Pakete: 256×256 und 96×96 im selben Cursor, jeweils mit eigenem Hotspot.
        let icon = test_cursor(&[(256, (21, 16), [1, 1, 1]), (96, (8, 6), [2, 2, 2])]);
        // Üblicher Cursor (32–48 px): das 96er, nicht das riesige 256er.
        let small = decode_cursor_icon(&icon, 32).unwrap();
        assert_eq!((small.width, small.hot_x, small.hot_y), (96, 8, 6));
        assert_eq!(small.rgba[0], 2);
        // Gewünscht 100: kleinstes, das reicht, ist das 256er (mit seinem Hotspot).
        let big = decode_cursor_icon(&icon, 100).unwrap();
        assert_eq!((big.width, big.hot_x, big.hot_y), (256, 21, 16));
        // Für Vorschaubilder: immer das größte, egal in welcher Reihenfolge sie stehen.
        let flipped = test_cursor(&[(96, (8, 6), [2, 2, 2]), (256, (21, 16), [1, 1, 1])]);
        assert_eq!(decode_cursor_icon(&flipped, usize::MAX).unwrap().width, 256);
        // Wird mehr verlangt als vorhanden ist, nimmt Windows das größte.
        assert_eq!(decode_cursor_icon(&icon, 1000).unwrap().width, 256);
        // Genau passende Größe wird bevorzugt.
        assert_eq!(decode_cursor_icon(&icon, 96).unwrap().width, 96);
    }

    #[test]
    fn unreadable_images_are_skipped_or_reported() {
        let good = test_cursor(&[(48, (1, 1), [9, 9, 9])]);
        // Ein kaputter Eintrag (Größe 0) neben einem guten: das gute wird genommen.
        let mut mixed = test_cursor(&[(64, (0, 0), [1, 1, 1]), (48, (1, 1), [9, 9, 9])]);
        mixed[6 + 8..6 + 12].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(decode_cursor_icon(&mixed, 32).unwrap().width, 48);
        // Ein Bild mit nicht unterstützter Bittiefe: verständliche Fehlermeldung.
        let mut odd = good.clone();
        odd[6 + 16 + 14..6 + 16 + 16].copy_from_slice(&7u16.to_le_bytes());
        let error = decode_cursor_icon(&odd, 32).err().expect("7 Bit wird nicht gelesen");
        assert!(error.contains("7 Bit"), "{error}");
        // Kein Cursor, null Bilder, abgeschnittenes Verzeichnis.
        assert!(decode_cursor_icon(&[1, 2, 3], 32).is_err());
        let mut none = good.clone();
        none[4] = 0;
        assert!(decode_cursor_icon(&none, 32).is_err());
        assert!(decode_cursor_icon(&good[..10], 32).is_err());
    }

    #[test]
    fn vsync_follows_display_rate() {
        assert_eq!(vsync_fps(60), 60);
        assert_eq!(vsync_fps(120), 120);
        assert_eq!(vsync_fps(144), 144);
        assert_eq!(vsync_fps(0), 60, "unbekannt → 60");
        assert_eq!(vsync_fps(1), 60);
        assert_eq!(vsync_fps(1000), 360);
    }

    #[test]
    fn ico_file_is_well_formed() {
        let sizes = [16usize, 32, 256];
        let bytes = ico_file_bytes(&sizes);
        assert_eq!(&bytes[..4], &[0, 0, 1, 0]);
        assert_eq!(u16::from_le_bytes([bytes[4], bytes[5]]) as usize, sizes.len());
        let mut end = 0usize;
        for i in 0..sizes.len() {
            let e = 6 + i * 16;
            let len = u32::from_le_bytes(bytes[e + 8..e + 12].try_into().unwrap()) as usize;
            let off = u32::from_le_bytes(bytes[e + 12..e + 16].try_into().unwrap()) as usize;
            let side = sizes[i];
            assert_eq!(len, 40 + side * side * 4 + side.div_ceil(32) * 4 * side);
            assert_eq!(u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap()), 40);
            end = off + len;
        }
        assert_eq!(end, bytes.len());
    }

    #[test]
    fn icon_is_smooth_and_filled_at_all_sizes() {
        for side in [16usize, 24, 32, 48, 64, 256] {
            let rgba = icon_rgba(side);
            assert_eq!(rgba.len(), side * side * 4);
            // Ecke transparent, Mitte deckend.
            assert_eq!(rgba[3], 0, "Ecke bei {side}px");
            let mid = ((side / 2) * side + side / 2) * 4;
            assert_eq!(rgba[mid + 3], 255, "Mitte bei {side}px");
            // Kantenglättung: es gibt Zwischenwerte beim Alpha.
            assert!(rgba.chunks_exact(4).any(|p| p[3] > 0 && p[3] < 255), "keine weichen Kanten bei {side}px");
        }
    }

    #[test]
    fn startup_prefers_the_chosen_pack_over_the_old_library_file() {
        let library = Some(PathBuf::from("library.zip"));
        // Gewähltes Paket zuerst – auch beim Autostart nach einem Windows-Neustart.
        assert_eq!(
            startup_candidates("packs/Blau.zip", library.clone()),
            vec![PathBuf::from("packs/Blau.zip"), PathBuf::from("library.zip")]
        );
        // Ohne gemerkte Wahl bleibt die alte library.zip als Rückfall.
        assert_eq!(startup_candidates("", library.clone()), vec![PathBuf::from("library.zip")]);
        assert!(startup_candidates("", None).is_empty());
        assert_eq!(startup_candidates("a.zip", None), vec![PathBuf::from("a.zip")]);
    }
}
