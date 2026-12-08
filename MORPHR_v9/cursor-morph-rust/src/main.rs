#![cfg_attr(windows, windows_subsystem = "windows")]

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::collections::HashMap;
use std::ffi::c_void;
use std::fs::File;
use std::io::{Read, Write};
#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::sync::Mutex;
#[cfg(windows)]
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use zip::ZipArchive;

mod config;
mod effects;
mod tray;
mod ui;

use config::{default_hotkeys, Config, Hotkey, Profile, HOTKEY_COUNT};
use effects::{Fx, PhysState, Physics, Xf, OUT_H, OUT_W};
use tray::TrayCommand;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Cursor,
    Effects,
    Physics,
    Profiles,
    Hotkeys,
    System,
    Performance,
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
}

impl Default for SharedState {
    fn default() -> Self {
        Self {
            fx: Mutex::new(Fx::default()),
            physics: Mutex::new(Physics::default()),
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
        }
    }
}

const CANVAS_W: usize = 192;
const CANVAS_H: usize = 192;
const SDF_SCALE: usize = 1;
const SDF_W: usize = CANVAS_W / SDF_SCALE;
const SDF_H: usize = CANVAS_H / SDF_SCALE;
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
    for role in CURSOR_ROLES {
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

#[derive(Clone)]
struct RawFrame {
    width: usize,
    height: usize,
    hot_x: usize,
    hot_y: usize,
    rgba: Vec<u8>,
}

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
        let tip: Vec<u16> = "MORPHR – Cursor-Morph aktiv\0".encode_utf16().collect();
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
    source_snapshot: Option<Arc<ShapeSnapshot>>,
}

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
        }
    }

    /// Returns the new cursor position and, when the picture changed, its pixels.
    /// `None` pixels means: the picture on screen is still correct.
    fn tick(&mut self, duration: f32, speed: f32) -> Option<(Option<Vec<u8>>, Point)> {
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
        let current = self
            .system_handles
            .iter()
            .find(|handle| handle.handle == info.cursor as usize)
            .map(|handle| handle.zip_index)
            .or_else(|| {
                let key = info.cursor as usize;
                if let Some(cached) = self.cursor_match_cache.get(&key) {
                    return *cached;
                }
                let shape = unsafe { cursor_shape(info.cursor) };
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
                self.cursor_match_cache.insert(key, matched);
                matched
            });

        if let Some(target) = current {
            if self.last_system_cursor != Some(target) {
                if let Some(transition) = self.live_transition.as_mut() {
                    transition.source = transition.target;
                    transition.source_snapshot = self.current_shape.clone();
                    transition.target = target;
                    transition.started = Instant::now();
                    transition.clock_start = self.clock;
                } else if let Some(previous) = self.last_system_cursor {
                    self.live_transition = Some(LiveTransition {
                        source: previous,
                        target,
                        started: Instant::now(),
                        clock_start: self.clock,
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
                self.last_error = Some("Kein Cursor für die Rolle Arrow (01_...) gefunden".to_owned());
                return None;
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
        let (source_id, target_id, started, source_snapshot, progress) = if let Some(transition) =
            self.live_transition.as_ref()
        {
            let progress = (transition.started.elapsed().as_secs_f32() / duration.clamp(0.03, 5.0))
                .clamp(0.0, 1.0);
            (
                transition.source,
                transition.target,
                transition.clock_start,
                transition.source_snapshot.clone(),
                progress,
            )
        } else {
            (display_target, display_target, self.epoch_clock, None, 1.0)
        };
        let elapsed = (self.clock - started).max(0.0);
        let eased = if progress >= 1.0 {
            1.0
        } else {
            progress * progress * (3.0 - 2.0 * progress)
        };
        let rendered = render_cursor_frame(
            &self.assets,
            source_id,
            target_id,
            &mut self.source_frame,
            &mut self.source_next_frame,
            &mut self.target_frame,
            &mut self.target_next_frame,
            elapsed,
            eased,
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
        self.current_shape = Some(Arc::new(result.shape));
        self.static_drawn = if is_static { Some(display_target) } else { None };
        if progress >= 1.0 {
            if let Some(transition) = self.live_transition.take() {
                self.epoch_clock = transition.clock_start;
            }
        }
        Some((Some(result.pixels), info.position))
    }
}

struct RenderedCursor {
    pixels: Vec<u8>,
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
}

struct CursorApp {
    archive: Option<ZipArchive<File>>,
    zip_path: Option<PathBuf>,
    asset_loader: Option<Receiver<Result<HashMap<usize, CursorAsset>, String>>>,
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
            status: "Wähle ein ZIP mit ANI-Cursors aus.".to_owned(),
            texture: None,
            texture_dirty: false,
            last_progress: 0.0,
            process_memory: None,
            last_memory_poll: Instant::now(),
            live_enabled: false,
            system_handles: Vec::new(),
            live_fps: DEFAULT_LIVE_FPS,
            vsync: true,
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
                let mut last_ok = Instant::now();
                let mut ever_presented = false;
                let mut error_logged = false;
                // Tastenkürzel (werden im Overlay-Thread registriert, weil dieser
                // die Nachrichtenschleife besitzt).
                let mut hotkey_seen = u32::MAX;
                let mut hotkey_ids: Vec<i32> = Vec::new();
                let mut was_paused = false;
                // Bild-/Effektzustand
                let mut base: Vec<u8> = Vec::new();
                let mut last_fx: Option<Fx> = None;
                let mut last_pos: Option<(i32, i32, Instant)> = None;
                let mut velocity = (0.0f32, 0.0f32);
                let mut last_blurred = false;
                let mut dirty = false;
                // Klick-Wellen
                let mut ripples = effects::Ripples::default();
                let mut prev_left = false;
                let mut prev_right = false;
                let mut last_ripple_tick = Instant::now();
                let mut ripples_were_active = false;
                // Physik und Zeichenpuffer (nur der veränderte Bereich wird neu berechnet)
                let mut phys = PhysState::default();
                let mut last_xf = Xf::default();
                let mut last_phys_time = Instant::now();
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
                    let fps = if shared.vsync.load(Ordering::Relaxed) {
                        vsync_fps(display_hz)
                    } else {
                        worker_fps.load(Ordering::Relaxed).clamp(30, 240)
                    };
                    let frame_interval = Duration::from_secs_f64(1.0 / fps as f64);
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
                        last_ok = Instant::now();
                        ever_presented = false;
                        error_logged = false;
                        shared.paused.store(false, Ordering::Relaxed);
                        base.clear();
                        last_fx = None;
                        last_pos = None;
                        velocity = (0.0, 0.0);
                        last_blurred = false;
                        dirty = false;
                        ripples.clear();
                        ripples_were_active = false;
                        phys = PhysState::default();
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
                        let blocked = unsafe { input_desktop_blocked() };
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
                    let paused = is_live && (shared.paused.load(Ordering::Relaxed) || secure_desktop);
                    if paused != was_paused {
                        was_paused = paused;
                        ripples.clear();
                        ripples_were_active = false;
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
                                match engine.tick(duration, speed) {
                                    Some((pixels, mut position)) => {
                                        // Re-read the pointer right before drawing to
                                        // cut latency while rendering took time.
                                        unsafe { GetCursorPos(&mut position) };
                                        if let Some(pixels) = pixels {
                                            base = pixels;
                                            dirty = true;
                                        }
                                        let fx = shared
                                            .fx
                                            .lock()
                                            .map(|guard| *guard)
                                            .unwrap_or_default();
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
                                        last_pos = Some((position.x, position.y, now));
                                        // Klick-Wellen: steigende Flanke einer Maustaste startet eine
                                        // Welle an der Klickposition (der Rest läuft in `Ripples`).
                                        let left_down = unsafe { GetAsyncKeyState(0x01) as u16 & 0x8000 != 0 };
                                        let right_down = unsafe { GetAsyncKeyState(0x02) as u16 & 0x8000 != 0 };
                                        if fx.ripple {
                                            if left_down && !prev_left {
                                                ripples.spawn(position.x, position.y, false);
                                            }
                                            if right_down && !prev_right {
                                                ripples.spawn(position.x, position.y, true);
                                            }
                                            ripples.step(now.duration_since(last_ripple_tick).as_secs_f32(), &fx);
                                        } else if ripples.active() {
                                            ripples.clear();
                                        }
                                        prev_left = left_down;
                                        prev_right = right_down;
                                        last_ripple_tick = now;
                                        let blur_now = fx.motion_blur && effects::blur_visible(&fx, velocity);
                                        // Physik: Feder-Dämpfer mit Mausgeschwindigkeit und Klick.
                                        let ph = shared
                                            .physics
                                            .lock()
                                            .map(|guard| *guard)
                                            .unwrap_or_default();
                                        let phys_dt = now.duration_since(last_phys_time).as_secs_f32();
                                        last_phys_time = now;
                                        let xf = if ph.enabled {
                                            let pressed = unsafe {
                                                (GetAsyncKeyState(0x01) as u16 | GetAsyncKeyState(0x02) as u16)
                                                    & 0x8000
                                                    != 0
                                            };
                                            phys.step(&ph, velocity, pressed, phys_dt);
                                            phys.transform()
                                        } else {
                                            phys = PhysState::default();
                                            Xf::default()
                                        };
                                        // Solange Wellen laufen (und einmal danach, zum Löschen) neu zeichnen.
                                        let ripple_now = ripples.active();
                                        let need = dirty
                                            || last_fx != Some(fx)
                                            || blur_now
                                            || last_blurred
                                            || ripple_now
                                            || ripples_were_active
                                            || xf.differs(&last_xf);
                                        ripples_were_active = ripple_now;
                                        presented = unsafe {
                                            if need && !base.is_empty() {
                                                effects::clear_region(&mut out_buf, last_region);
                                                let region = effects::compose_into(
                                                    &mut out_buf,
                                                    &base,
                                                    &fx,
                                                    velocity,
                                                    &xf,
                                                );
                                                // Wellen unter den Cursor legen; ihr Bereich gehört zum Bild.
                                                let ripple_region = ripples.draw_under(
                                                    &mut out_buf,
                                                    &fx,
                                                    (position.x, position.y),
                                                );
                                                let region = effects::region_union(region, ripple_region);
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
                unsafe { timeEndPeriod(1) };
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
        if self
            .entries
            .iter()
            .filter(|e| e.system_role.is_some())
            .count()
            != CURSOR_ROLES.len()
        {
            self.status =
                "Für die Windows-Integration werden die 17 nummerierten ANI-Cursor benötigt."
                    .to_owned();
            return;
        }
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
                std::thread::spawn(move || {
                    let result = (|| -> Result<HashMap<usize, CursorAsset>, String> {
                        let file = File::open(path).map_err(|e| e.to_string())?;
                        let mut archive = ZipArchive::new(file).map_err(|e| e.to_string())?;
                        let mut assets = HashMap::with_capacity(indices.len());
                        for index in indices {
                            assets.insert(index, load_cursor(&mut archive, index)?);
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
        for entry in &self.entries {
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
            let mut out = match File::create(&target_path) {
                Ok(v) => v,
                Err(e) => {
                    self.status = format!("Cursor konnte nicht extrahiert werden: {e}");
                    return;
                }
            };
            if let Err(e) = std::io::copy(&mut zip_entry, &mut out) {
                self.status = format!("Cursor konnte nicht geschrieben werden: {e}");
                return;
            }
            paths.insert(role, target_path);
        }
        for role in CURSOR_ROLES {
            let Some(path) = paths.get(role) else {
                continue;
            };
            let path_text = path.to_string_lossy().into_owned();
            let status = run_registry(&[
                "add",
                r"HKCU\Control Panel\Cursors",
                "/v",
                role,
                "/t",
                "REG_EXPAND_SZ",
                "/d",
                &path_text,
                "/f",
            ]);
            if !matches!(status, Ok(s) if s.success()) {
                self.status = format!("Windows-Cursorrolle {role} konnte nicht gesetzt werden.");
                return;
            }
        }
        unsafe {
            SystemParametersInfoW(0x0057, 0, std::ptr::null_mut(), 0);
        }
        #[cfg(windows)]
        ensure_cursor_visible();
        self.backup_file = Some(backup.clone());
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
                "MORPHR ersetzt den Windows-Cursor; das Tray-Symbol ist aktiv.".to_owned()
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
        for entry in &self.entries {
            let Some(role) = entry.system_role else {
                continue;
            };
            let Some(path) = paths.get(role) else {
                continue;
            };
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            let handle = unsafe { LoadCursorFromFileW(wide.as_ptr()) };
            if handle.is_null() {
                self.system_handles.clear();
                self.status = format!("Windows-Cursorrolle {role} konnte nicht geladen werden.");
                return false;
            }
            self.system_handles.push(SystemCursorHandle {
                zip_index: entry.zip_index,
                handle,
                shape: unsafe { cursor_shape(handle) },
            });
        }
        if self.system_handles.len() != CURSOR_ROLES.len() {
            self.system_handles.clear();
            self.status =
                "Die 17 ANI-Cursorrollen konnten nicht vollständig geladen werden.".to_owned();
            return false;
        }
        // Resolve every Windows cursor resource before replacing any of them.
        // Loading a system resource after SetSystemCursor can fail on some
        // Windows builds, leaving a partially transparent cursor scheme.
        for entry in &self.entries {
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
        if self.system_handles.len() != CURSOR_ROLES.len() * 2 {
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
        if self.system_handles.len() != CURSOR_ROLES.len() * 2 {
            unsafe { SystemParametersInfoW(0x0057, 0, std::ptr::null_mut(), 0) };
            ensure_cursor_visible();
            self.status = "Cursor wurden angewendet, aber das Live-Morph-Overlay konnte nicht gestartet werden.".to_owned();
            return false;
        }
        true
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
        match receiver.try_recv() {
            Ok(Ok(assets)) => {
                Arc::make_mut(&mut self.assets).extend(assets);
                self.asset_loader = None;
                self.status =
                    "Vorbereitung abgeschlossen. Windows-Cursor werden angewendet …".to_owned();
                self.apply_windows_cursors();
            }
            Ok(Err(error)) => {
                self.asset_loader = None;
                self.status = format!("Cursor konnten nicht vorbereitet werden: {error}");
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.asset_loader = None;
                self.status = "Vorbereitung der Cursor wurde unerwartet beendet.".to_owned();
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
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

    fn open_zip(&mut self, ctx: &egui::Context) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Cursor-ZIP", &["zip"])
            .pick_file()
        else {
            return;
        };
        self.load_zip(ctx, path);
    }

    fn load_zip(&mut self, ctx: &egui::Context, path: PathBuf) -> bool {
        match read_zip(&path) {
            Ok((archive, entries)) if !entries.is_empty() => {
                self.archive = Some(archive);
                self.zip_path = Some(path.clone());
                self.zip_text = path.to_string_lossy().into_owned();
                copy_to_library(&path);
                self.entries = entries;
                self.source = 0;
                self.target = usize::from(self.entries.len() > 1);
                Arc::make_mut(&mut self.assets).clear();
                self.asset_loader = None;
                self.attempted_pair = None;
                self.playing_since = None;
                self.texture = None;
                self.preview_key = None;
                self.reverse = false;
                self.loop_at = None;
                self.status = format!("{} ANI-Cursors gefunden.", self.entries.len());
                ctx.request_repaint();
                true
            }
            Ok(_) => {
                self.status = "Das ZIP enthält keine .ani-Dateien.".to_owned();
                false
            }
            Err(error) => {
                self.status = format!("ZIP konnte nicht geöffnet werden: {error}");
                false
            }
        }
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
        self.watchdog_enabled = config.watchdog;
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

    fn maybe_save_config(&mut self) {
        if self.last_save_check.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.last_save_check = Instant::now();
        let text = self.current_config().to_text();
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

        let result = (|| -> Result<(), String> {
            for index in [pair.0, pair.1] {
                if self.assets.contains_key(&index) {
                    continue;
                }
                let archive = self.archive.as_mut().ok_or("Kein ZIP geöffnet")?;
                let asset = load_cursor(archive, index)?;
                Arc::make_mut(&mut self.assets).insert(index, asset);
            }
            Ok(())
        })();

        match result {
            Ok(()) => {
                self.status = format!("Cursor bereit. Übergangsdauer: {:.2} Sekunden.", self.duration);
                self.texture_dirty = true;
                self.last_progress = 0.0;
            }
            Err(error) => self.status = format!("Cursor konnte nicht geladen werden: {error}"),
        }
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
            || self.assets.is_empty()
            || self.entries.len() < 2
            || self.source == self.target
        {
            return;
        }
        match self.loop_at {
            Some(at) if Instant::now() >= at => {
                self.loop_at = None;
                self.play();
                ctx.request_repaint();
            }
            Some(_) => ctx.request_repaint_after(Duration::from_millis(100)),
            None => {
                self.loop_at = Some(Instant::now() + Duration::from_millis(1100));
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
    }

    fn render(&mut self, ctx: &egui::Context) {
        let fx = self.shared.fx.lock().map(|g| *g).unwrap_or_default();
        let speed = self.anim_speed;
        let physics = self.shared.physics.lock().map(|g| *g).unwrap_or_default();
        let sim_blur = fx.motion_blur && self.tab == Tab::Effects;
        let sim_phys = physics.enabled && self.tab == Tab::Physics;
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
            let animated = self.preview_is_animated();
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
                ctx.request_repaint_after(Duration::from_millis(33));
            }
            self.schedule_loop(ctx);
            return;
        };

        let elapsed = start.elapsed().as_secs_f32();
        let progress = (elapsed / self.duration.clamp(0.03, 5.0)).clamp(0.0, 1.0);
        let eased = progress
            - 0.12 * (2.0 * std::f32::consts::PI * progress).sin() / (2.0 * std::f32::consts::PI);
        self.render_at(ctx, elapsed * speed, eased, progress, None);
        self.last_progress = progress;

        if progress >= 1.0 {
            self.playing_since = None;
            self.texture_dirty = false;
            self.status = "Übergang abgeschlossen.".to_owned();
            if self.loop_preview {
                self.reverse = !self.reverse;
                self.loop_at = Some(Instant::now() + Duration::from_millis(900));
            }
        } else {
            ctx.request_repaint_after(Duration::from_secs_f32(1.0 / 60.0));
        }
    }

    fn render_at(
        &mut self,
        ctx: &egui::Context,
        elapsed: f32,
        amount: f32,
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
            amount,
            progress,
            source_snapshot,
        ) {
            Ok(rendered) => rendered,
            Err(error) => {
                self.status = error;
                return;
            }
        };
        self.current_shape = Some(rendered.shape);
        self.preview_base = rendered.pixels;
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
    elapsed: f32,
    _amount: f32,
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
    let source_position = elapsed * source.fps;
    let target_position = elapsed * target.fps;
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
            progress,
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
            progress,
        )
    };
    let pixels = raw_rgba.clone();
    Ok(RenderedCursor {
        pixels,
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
        self.commit(point)
    }

    /// Moves the overlay without touching its pixels (picture unchanged).
    unsafe fn reposition(&mut self, point: Point) -> bool {
        if self.last_point == Some((point.x, point.y)) && self.visible {
            self.raise_topmost();
            return true;
        }
        self.commit(point)
    }

    unsafe fn commit(&mut self, point: Point) -> bool {
        let screen = GetDC(std::ptr::null_mut());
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
        let updated = UpdateLayeredWindow(
            self.window,
            screen,
            &destination,
            &size,
            self.memory_dc,
            &source,
            0,
            &blend,
            2,
        ) != 0;
        let error_code = if updated { 0 } else { GetLastError() };
        ReleaseDC(std::ptr::null_mut(), screen);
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
        if self.last_raise.elapsed() < Duration::from_millis(20) {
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
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn GetLastError() -> u32;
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

fn library_zip_path() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("library.zip"))
}

/// Eine Kopie des Cursor-ZIPs, damit der Autostart auch nach dem Verschieben der Datei funktioniert.
fn copy_to_library(path: &Path) {
    if let Some(destination) = library_zip_path() {
        if destination.as_path() != path {
            if let Some(parent) = destination.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::copy(path, &destination);
        }
    }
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

fn read_zip(path: &Path) -> Result<(ZipArchive<File>, Vec<CursorEntry>), String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mut archive = ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(|e| e.to_string())?;
        if entry.is_dir() || !entry.name().to_ascii_lowercase().ends_with(".ani") {
            continue;
        }
        let path = Path::new(entry.name());
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(entry.name())
            .replace('_', " ");
        let leaf = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let role_index = leaf
            .get(0..2)
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|n| (1..=17).contains(n));
        let system_role = role_index.map(|n| CURSOR_ROLES[n - 1]);
        entries.push(CursorEntry {
            zip_index: index,
            name,
            system_role,
        });
    }
    Ok((archive, entries))
}

fn load_cursor(archive: &mut ZipArchive<File>, index: usize) -> Result<CursorAsset, String> {
    let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
    let mut bytes = Vec::with_capacity(entry.size() as usize);
    entry.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    parse_ani(&bytes)
}

fn read_u16(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn read_u32(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn read_i32(data: &[u8], at: usize) -> Option<i32> {
    Some(i32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn parse_ani(data: &[u8]) -> Result<CursorAsset, String> {
    if data.get(0..4) != Some(&b"RIFF"[..]) || data.get(8..12) != Some(&b"ACON"[..]) {
        return Err("Ungültige ANI-Datei".to_owned());
    }
    let mut frames = Vec::new();
    let mut jiffies = 3u32;
    let mut pos = 12usize;
    while pos + 8 <= data.len() {
        let tag = &data[pos..pos + 4];
        let size = read_u32(data, pos + 4).unwrap_or(0) as usize;
        let start = pos + 8;
        let end = start.saturating_add(size);
        if end > data.len() {
            break;
        }
        let payload = &data[start..end];
        if tag == b"anih" && payload.len() >= 32 {
            jiffies = read_u32(payload, 28).unwrap_or(3).max(1);
        } else if tag == b"rate" && payload.len() >= 4 {
            jiffies = read_u32(payload, 0).unwrap_or(jiffies).max(1);
        } else if tag == b"LIST" && payload.get(0..4) == Some(&b"fram"[..]) {
            let mut inner = 4usize;
            while inner + 8 <= payload.len() {
                let inner_tag = &payload[inner..inner + 4];
                let inner_size = read_u32(payload, inner + 4).unwrap_or(0) as usize;
                let inner_start = inner + 8;
                let inner_end = inner_start.saturating_add(inner_size);
                if inner_end > payload.len() {
                    break;
                }
                if inner_tag == b"icon" {
                    let raw = decode_cursor_icon(&payload[inner_start..inner_end])?;
                    frames.push(prepare_frame(raw)?);
                }
                inner = inner_end + (inner_size & 1);
            }
        }
        pos = end + (size & 1);
    }
    if frames.is_empty() {
        return Err("In der ANI-Datei sind keine Cursorbilder enthalten".to_owned());
    }
    Ok(CursorAsset {
        frames,
        fps: (60.0 / jiffies as f32).clamp(1.0, 120.0),
    })
}

fn decode_cursor_icon(icon: &[u8]) -> Result<RawFrame, String> {
    if !icon.starts_with(&[0, 0, 2, 0, 1, 0]) || icon.len() < 22 {
        return Err("Nicht unterstütztes Cursorbild".to_owned());
    }
    let hot_x = read_u16(icon, 10).unwrap_or(0) as usize;
    let hot_y = read_u16(icon, 12).unwrap_or(0) as usize;
    let size = read_u32(icon, 14).unwrap_or(0) as usize;
    let offset = read_u32(icon, 18).unwrap_or(0) as usize;
    let dib = icon
        .get(offset..offset.saturating_add(size))
        .ok_or_else(|| "Cursorbild ist unvollständig".to_owned())?;
    if dib.len() < 40 {
        return Err("Cursorbild enthält keinen DIB-Header".to_owned());
    }
    let header_size = read_u32(dib, 0).unwrap_or(40) as usize;
    let dib_width = read_i32(dib, 4).unwrap_or(0);
    let dib_height = read_i32(dib, 8).unwrap_or(0);
    let planes = read_u16(dib, 12).unwrap_or(0);
    let bpp = read_u16(dib, 14).unwrap_or(0);
    let compression = read_u32(dib, 16).unwrap_or(1);
    let width = dib_width.unsigned_abs() as usize;
    let height = (dib_height.unsigned_abs() as usize) / 2;
    if width == 0 || height == 0 || planes != 1 || bpp != 32 || compression != 0 {
        return Err(format!(
            "Nicht unterstütztes Cursorformat: {width}×{height}, {bpp} Bit"
        ));
    }
    let pixels_len = width * height * 4;
    let xor = dib
        .get(header_size..header_size.saturating_add(pixels_len))
        .ok_or_else(|| "Cursorpixel sind unvollständig".to_owned())?;
    let mask_stride = ((width + 31) / 32) * 4;
    let mask_start = header_size + pixels_len;
    let mask = dib.get(mask_start..mask_start.saturating_add(mask_stride * height));
    let has_alpha = xor.chunks_exact(4).any(|p| p[3] != 0);
    let mut rgba = vec![0u8; pixels_len];
    for y in 0..height {
        let src_y = if dib_height > 0 { height - 1 - y } else { y };
        let mask_y = src_y;
        for x in 0..width {
            let src = (src_y * width + x) * 4;
            let dst = (y * width + x) * 4;
            let [b, g, r, mut a] = [xor[src], xor[src + 1], xor[src + 2], xor[src + 3]];
            if !has_alpha {
                if let Some(mask) = mask {
                    let byte = mask[mask_y * mask_stride + x / 8];
                    a = if byte & (0x80 >> (x & 7)) != 0 {
                        0
                    } else {
                        255
                    };
                }
            }
            rgba[dst..dst + 4].copy_from_slice(&[r, g, b, a]);
        }
    }
    Ok(RawFrame {
        width,
        height,
        hot_x,
        hot_y,
        rgba,
    })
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
    let t = t.clamp(0.0, 1.0);
    if t >= 1.0 {
        return settle(sdf_b, pixel_b, info_b);
    }
    if t <= 0.0 {
        return settle(sdf_a, pixel_a, info_a);
    }
    let mut out = vec![0u8; CANVAS_W * CANVAS_H * 4];
    let mut out_sdf = vec![-127i8; SDF_W * SDF_H];

    let region = grow_bounds(mix_info(info_a, info_b, 0.0).bounds, 12);
    let (x0, y0, x1, y1) = region;
    let width = x1 - x0 + 1;
    let height = y1 - y0 + 1;
    let te = smoothstep(0.0, 1.0, t);

    // Pass 1: interpolate both fields and measure how much area each cursor covers.
    let mut values: Vec<f32> = Vec::with_capacity(width * height);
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

    let body = lerp3(info_a.body, info_b.body, te);
    let edge = lerp3(info_a.edge, info_b.edge, te);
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
            if alpha <= 0.002 {
                continue;
            }

            let edginess = 1.0 - smoothstep(0.0, 1.6, signed);
            let weight_b = (te + ((sdf_b(field) - sdf_a(field)) / 8.0).clamp(-0.5, 0.5) * 0.5)
                .clamp(0.0, 1.0);
            let wa = alpha_a * (1.0 - weight_b);
            let wb = alpha_b * weight_b;
            let wsum = wa + wb;
            let presence = (alpha_a + alpha_b).min(1.0);
            let index = (y * CANVAS_W + x) * 4;
            for channel in 0..3 {
                let fill = body[channel] * (1.0 - edginess) + edge[channel] * edginess;
                let real = if wsum > 0.0001 {
                    (pa[channel] as f32 * wa + pb[channel] as f32 * wb) / wsum
                } else {
                    fill
                };
                let color = fill * (1.0 - presence) + real * presence;
                out[index + channel] = color.round().clamp(0.0, 255.0) as u8;
            }
            out[index + 3] = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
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

fn main() -> eframe::Result<()> {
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
            #[cfg(windows)]
            app.start_background_signal(&cc.egui_ctx);
            app.autostart = autostart_enabled();
            let mut candidates: Vec<PathBuf> = Vec::new();
            if !config.zip_path.is_empty() {
                candidates.push(PathBuf::from(&config.zip_path));
            }
            if let Some(library) = library_zip_path() {
                candidates.push(library);
            }
            if autostart {
                candidates.reverse();
            }
            if let Some(path) = candidates.into_iter().find(|path| path.is_file()) {
                if app.load_zip(&cc.egui_ctx, path) {
                    app.restore_selection(&config);
                    // load_zip hat zip_text auf den geladenen Pfad gesetzt; den vom Benutzer
                    // gewählten Pfad behalten, falls dieser noch existiert.
                    if !config.zip_path.is_empty() {
                        app.zip_text = config.zip_path.clone();
                    }
                    if autostart {
                        app.preload_assets_sync();
                        app.apply_windows_cursors();
                    }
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
}
