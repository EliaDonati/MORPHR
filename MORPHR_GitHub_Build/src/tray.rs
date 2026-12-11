//! Kontextmenü des Tray-Symbols (Rechtsklick).
//!
//! `build_menu` ist reine Logik (plattformunabhängig, getestet). Nur `win` zeigt das Menü unter
//! Windows an. Gewählte Befehle landen in `SharedState::tray_queue` und werden im Fenster-Thread
//! (`CursorApp::handle_tray_commands`) ausgeführt – dort liegt der Rest des Programmzustands.

use crate::effects::Fx;

/// Größen, die im Menü angeboten werden (wie die Schnellwahl im Tab „Cursor“).
pub const SIZE_CHOICES: [f32; 5] = [0.75, 1.0, 1.5, 2.0, 3.0];

#[derive(Clone, Debug, PartialEq)]
pub enum TrayCommand {
    OpenWindow,
    TogglePause,
    ToggleShadow,
    ToggleMotionBlur,
    TogglePhysics,
    ToggleRipple,
    ToggleSparks,
    ToggleGlow,
    SetSize(f32),
    ApplyProfile(String),
    Quit,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MenuEntry {
    Item {
        label: String,
        command: TrayCommand,
        checked: bool,
        enabled: bool,
        /// Standardeintrag (fett, Doppelklick-Aktion).
        bold: bool,
    },
    Submenu {
        label: String,
        entries: Vec<MenuEntry>,
    },
    Separator,
}

/// Was das Menü über den aktuellen Zustand wissen muss.
#[derive(Clone, Debug)]
pub struct MenuState {
    /// Live-Morph läuft (sonst ist „Pausieren“ ausgegraut).
    pub live: bool,
    pub paused: bool,
    pub fx: Fx,
    pub physics_enabled: bool,
    /// Alle Profilnamen (mitgelieferte zuerst).
    pub profiles: Vec<String>,
    /// Name des Profils, dessen Werte gerade exakt eingestellt sind (leer = keins).
    pub active_profile: String,
}

fn item(label: impl Into<String>, command: TrayCommand, checked: bool) -> MenuEntry {
    MenuEntry::Item {
        label: label.into(),
        command,
        checked,
        enabled: true,
        bold: false,
    }
}

/// „&“ würde im Windows-Menü als Tastenkürzel-Markierung gelten.
fn menu_text(text: &str) -> String {
    text.replace('&', "&&")
}

fn size_label(value: f32) -> String {
    format!("{value}×").replace('.', ",")
}

pub fn build_menu(state: &MenuState) -> Vec<MenuEntry> {
    let mut menu = vec![
        MenuEntry::Item {
            label: "MORPHR öffnen".to_owned(),
            command: TrayCommand::OpenWindow,
            checked: false,
            enabled: true,
            bold: true,
        },
        MenuEntry::Separator,
        MenuEntry::Item {
            label: if state.paused {
                "Live-Morph fortsetzen".to_owned()
            } else {
                "Live-Morph pausieren".to_owned()
            },
            command: TrayCommand::TogglePause,
            checked: false,
            enabled: state.live,
            bold: false,
        },
    ];

    if !state.profiles.is_empty() {
        menu.push(MenuEntry::Submenu {
            label: "Profile".to_owned(),
            entries: state
                .profiles
                .iter()
                .map(|name| {
                    item(
                        menu_text(name),
                        TrayCommand::ApplyProfile(name.clone()),
                        *name == state.active_profile,
                    )
                })
                .collect(),
        });
    }

    menu.push(MenuEntry::Submenu {
        label: "Effekte".to_owned(),
        entries: vec![
            item("Schatten", TrayCommand::ToggleShadow, state.fx.shadow),
            item(
                "Bewegungsunschärfe",
                TrayCommand::ToggleMotionBlur,
                state.fx.motion_blur,
            ),
            item("Physik", TrayCommand::TogglePhysics, state.physics_enabled),
            item("Klick-Wellen", TrayCommand::ToggleRipple, state.fx.ripple),
            item("Funken-Schweif", TrayCommand::ToggleSparks, state.fx.sparks),
            item("Cursor-Glühen", TrayCommand::ToggleGlow, state.fx.glow),
        ],
    });

    menu.push(MenuEntry::Submenu {
        label: "Cursor-Größe".to_owned(),
        entries: SIZE_CHOICES
            .iter()
            .map(|&value| {
                item(
                    size_label(value),
                    TrayCommand::SetSize(value),
                    (state.fx.size - value).abs() < 0.01,
                )
            })
            .collect(),
    });

    menu.push(MenuEntry::Separator);
    menu.push(item("Beenden", TrayCommand::Quit, false));
    menu
}

#[cfg(windows)]
pub use win::on_right_click;
#[cfg(windows)]
pub use win::{CTX, SHARED};

#[cfg(windows)]
mod win {
    use super::*;
    use crate::config::{builtin_profiles, list_profiles};
    use crate::{GetCursorPos, Point, SharedState};
    use eframe::egui;
    use std::ffi::c_void;
    use std::sync::atomic::Ordering;
    use std::sync::{Arc, OnceLock};

    /// Vom Fensterprozedur-Callback erreichbar (der Callback hat keinen eigenen Zustand).
    pub static SHARED: OnceLock<Arc<SharedState>> = OnceLock::new();
    pub static CTX: OnceLock<egui::Context> = OnceLock::new();

    #[link(name = "user32")]
    extern "system" {
        fn CreatePopupMenu() -> *mut c_void;
        fn AppendMenuW(menu: *mut c_void, flags: u32, id: usize, text: *const u16) -> i32;
        fn TrackPopupMenu(
            menu: *mut c_void,
            flags: u32,
            x: i32,
            y: i32,
            reserved: i32,
            window: *mut c_void,
            rect: *const c_void,
        ) -> i32;
        fn DestroyMenu(menu: *mut c_void) -> i32;
        fn SetMenuDefaultItem(menu: *mut c_void, item: u32, by_position: u32) -> i32;
        fn SetForegroundWindow(window: *mut c_void) -> i32;
        fn PostMessageW(window: *mut c_void, message: u32, wparam: usize, lparam: isize) -> i32;
    }

    const MF_GRAYED: u32 = 0x0001;
    const MF_CHECKED: u32 = 0x0008;
    const MF_POPUP: u32 = 0x0010;
    const MF_SEPARATOR: u32 = 0x0800;
    const TPM_RIGHTBUTTON: u32 = 0x0002;
    const TPM_BOTTOMALIGN: u32 = 0x0020;
    const TPM_NONOTIFY: u32 = 0x0080;
    const TPM_RETURNCMD: u32 = 0x0100;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Baut die Windows-Menüs auf. Jeder Eintrag bekommt die ID `Position in commands + 1`.
    unsafe fn append(
        menu: *mut c_void,
        entries: &[MenuEntry],
        commands: &mut Vec<TrayCommand>,
        default_item: &mut Option<u32>,
    ) {
        for entry in entries {
            match entry {
                MenuEntry::Separator => {
                    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                }
                MenuEntry::Item {
                    label,
                    command,
                    checked,
                    enabled,
                    bold,
                } => {
                    commands.push(command.clone());
                    let id = commands.len() as u32;
                    let mut flags = 0u32; // MF_STRING
                    if *checked {
                        flags |= MF_CHECKED;
                    }
                    if !*enabled {
                        flags |= MF_GRAYED;
                    }
                    if *bold {
                        *default_item = Some(id);
                    }
                    let text = wide(label);
                    AppendMenuW(menu, flags, id as usize, text.as_ptr());
                }
                MenuEntry::Submenu { label, entries } => {
                    let sub = CreatePopupMenu();
                    if sub.is_null() {
                        continue;
                    }
                    append(sub, entries, commands, default_item);
                    let text = wide(label);
                    // Das Untermenü gehört danach dem Elternmenü (DestroyMenu räumt mit auf).
                    AppendMenuW(menu, MF_POPUP, sub as usize, text.as_ptr());
                }
            }
        }
    }

    /// Zeigt das Menü an der Mausposition und gibt den gewählten Befehl zurück.
    unsafe fn show_menu(window: *mut c_void, state: &MenuState) -> Option<TrayCommand> {
        let entries = build_menu(state);
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        let mut commands: Vec<TrayCommand> = Vec::new();
        let mut default_item = None;
        append(menu, &entries, &mut commands, &mut default_item);
        if let Some(id) = default_item {
            SetMenuDefaultItem(menu, id, 0);
        }
        let mut point = Point { x: 0, y: 0 };
        GetCursorPos(&mut point);
        // Ohne Vordergrundfenster schließt sich das Menü beim Klick daneben nicht.
        SetForegroundWindow(window);
        let chosen = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            window,
            std::ptr::null(),
        );
        // Dokumentierter Kniff: WM_NULL nachschieben, damit das Menü sauber verschwindet.
        PostMessageW(window, 0, 0, 0);
        DestroyMenu(menu);
        if chosen > 0 {
            commands.get(chosen as usize - 1).cloned()
        } else {
            None
        }
    }

    fn collect_state(shared: &SharedState) -> MenuState {
        let fx = shared.fx.lock().map(|g| *g).unwrap_or_default();
        let physics_enabled = shared.physics.lock().map(|g| g.enabled).unwrap_or(true);
        let mut profiles: Vec<String> = builtin_profiles()
            .into_iter()
            .map(|(name, _)| name.to_owned())
            .collect();
        if let Some(dir) = crate::profiles_dir() {
            for name in list_profiles(&dir) {
                if !profiles.contains(&name) {
                    profiles.push(name);
                }
            }
        }
        MenuState {
            live: shared.live_on.load(Ordering::Relaxed),
            paused: shared.paused.load(Ordering::Relaxed),
            fx,
            physics_enabled,
            profiles,
            active_profile: shared
                .active_profile
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default(),
        }
    }

    /// Wird aus der Fensterprozedur des Tray-Fensters bei Rechtsklick aufgerufen.
    pub unsafe fn on_right_click(window: *mut c_void) {
        let Some(shared) = SHARED.get() else {
            return;
        };
        let state = collect_state(shared);
        if let Some(command) = show_menu(window, &state) {
            if let Ok(mut queue) = shared.tray_queue.lock() {
                queue.push(command);
            }
            if let Some(ctx) = CTX.get() {
                ctx.request_repaint();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> MenuState {
        MenuState {
            live: true,
            paused: false,
            fx: Fx::default(),
            physics_enabled: true,
            profiles: vec!["Standard".into(), "Verspielt".into(), "Tom & Jerry".into()],
            active_profile: "Verspielt".into(),
        }
    }

    fn all_items(entries: &[MenuEntry], out: &mut Vec<MenuEntry>) {
        for entry in entries {
            match entry {
                MenuEntry::Submenu { entries, .. } => all_items(entries, out),
                MenuEntry::Item { .. } => out.push(entry.clone()),
                MenuEntry::Separator => {}
            }
        }
    }

    fn find<'a>(items: &'a [MenuEntry], command: &TrayCommand) -> &'a MenuEntry {
        items
            .iter()
            .find(|e| matches!(e, MenuEntry::Item { command: c, .. } if c == command))
            .expect("Befehl fehlt im Menü")
    }

    #[test]
    fn menu_has_open_as_default_and_quit_last() {
        let menu = build_menu(&state());
        assert!(matches!(
            &menu[0],
            MenuEntry::Item { command: TrayCommand::OpenWindow, bold: true, .. }
        ));
        assert!(matches!(
            menu.last(),
            Some(MenuEntry::Item { command: TrayCommand::Quit, .. })
        ));
    }

    #[test]
    fn pause_entry_follows_state() {
        let mut s = state();
        let mut items = Vec::new();
        all_items(&build_menu(&s), &mut items);
        assert!(matches!(
            find(&items, &TrayCommand::TogglePause),
            MenuEntry::Item { enabled: true, label, .. } if label == "Live-Morph pausieren"
        ));
        s.paused = true;
        let mut items = Vec::new();
        all_items(&build_menu(&s), &mut items);
        assert!(matches!(
            find(&items, &TrayCommand::TogglePause),
            MenuEntry::Item { label, .. } if label == "Live-Morph fortsetzen"
        ));
        s.live = false;
        let mut items = Vec::new();
        all_items(&build_menu(&s), &mut items);
        assert!(matches!(
            find(&items, &TrayCommand::TogglePause),
            MenuEntry::Item { enabled: false, .. }
        ));
    }

    #[test]
    fn checks_reflect_effects_size_and_profile() {
        let mut s = state();
        s.fx.shadow = true;
        s.fx.ripple = false;
        s.fx.sparks = true;
        s.fx.glow = true;
        s.fx.size = 1.5;
        s.physics_enabled = false;
        let mut items = Vec::new();
        all_items(&build_menu(&s), &mut items);
        let checked = |c: &TrayCommand| {
            matches!(find(&items, c), MenuEntry::Item { checked: true, .. })
        };
        assert!(checked(&TrayCommand::ToggleShadow));
        assert!(!checked(&TrayCommand::ToggleMotionBlur));
        assert!(!checked(&TrayCommand::TogglePhysics));
        assert!(!checked(&TrayCommand::ToggleRipple));
        assert!(checked(&TrayCommand::ToggleSparks));
        assert!(checked(&TrayCommand::ToggleGlow));
        assert!(checked(&TrayCommand::SetSize(1.5)));
        assert!(!checked(&TrayCommand::SetSize(1.0)));
        assert!(checked(&TrayCommand::ApplyProfile("Verspielt".into())));
        assert!(!checked(&TrayCommand::ApplyProfile("Standard".into())));
    }

    #[test]
    fn profile_names_keep_command_but_escape_ampersand_in_label() {
        let mut items = Vec::new();
        all_items(&build_menu(&state()), &mut items);
        match find(&items, &TrayCommand::ApplyProfile("Tom & Jerry".into())) {
            MenuEntry::Item { label, .. } => assert_eq!(label, "Tom && Jerry"),
            _ => unreachable!(),
        }
    }

    #[test]
    fn no_profiles_means_no_profile_submenu() {
        let mut s = state();
        s.profiles.clear();
        let menu = build_menu(&s);
        assert!(!menu
            .iter()
            .any(|e| matches!(e, MenuEntry::Submenu { label, .. } if label == "Profile")));
    }

    #[test]
    fn size_labels_use_decimal_comma() {
        assert_eq!(size_label(0.75), "0,75×");
        assert_eq!(size_label(1.0), "1×");
        assert_eq!(size_label(2.0), "2×");
    }
}
