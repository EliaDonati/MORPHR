//! Einstellungen (settings.ini) und Tastenkürzel-Tabelle.

use crate::effects::{Fx, GlowColor, Physics};

pub const HOTKEY_COUNT: usize = 7;
pub const MOD_ALT: u32 = 1;
pub const MOD_CONTROL: u32 = 2;
pub const MOD_SHIFT: u32 = 4;
pub const MOD_WIN: u32 = 8;

pub const HOTKEY_NAMES: [&str; HOTKEY_COUNT] = [
    "Live-Morph pausieren / fortsetzen",
    "MORPHR-Fenster öffnen",
    "Cursor größer",
    "Cursor kleiner",
    "Schatten ein / aus",
    "Bewegungsunschärfe ein / aus",
    "Physik ein / aus",
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Hotkey {
    pub mods: u32,
    pub vk: u32,
}

pub fn default_hotkeys() -> [Hotkey; HOTKEY_COUNT] {
    let m = MOD_CONTROL | MOD_ALT;
    [
        Hotkey { mods: m, vk: 0x4D }, // M
        Hotkey { mods: m, vk: 0x4F }, // O
        Hotkey { mods: m, vk: 0x26 }, // Pfeil hoch
        Hotkey { mods: m, vk: 0x28 }, // Pfeil runter
        Hotkey { mods: m, vk: 0x53 }, // S
        Hotkey { mods: m, vk: 0x42 }, // B
        Hotkey { mods: m, vk: 0x50 }, // P
    ]
}

/// Auswahlliste für die Taste: (Anzeigename, virtueller Tastencode).
pub fn key_options() -> Vec<(String, u32)> {
    let mut v = Vec::new();
    for c in b'A'..=b'Z' {
        v.push(((c as char).to_string(), c as u32));
    }
    for c in b'0'..=b'9' {
        v.push(((c as char).to_string(), c as u32));
    }
    for i in 1..=12u32 {
        v.push((format!("F{i}"), 0x6F + i));
    }
    v.push(("↑".to_owned(), 0x26));
    v.push(("↓".to_owned(), 0x28));
    v.push(("←".to_owned(), 0x25));
    v.push(("→".to_owned(), 0x27));
    v.push(("+".to_owned(), 0xBB));
    v.push(("-".to_owned(), 0xBD));
    v
}

pub fn key_name(vk: u32) -> String {
    key_options()
        .into_iter()
        .find(|(_, code)| *code == vk)
        .map(|(name, _)| name)
        .unwrap_or_else(|| format!("0x{vk:02X}"))
}

pub fn hotkey_label(h: &Hotkey) -> String {
    let mut parts: Vec<String> = Vec::new();
    if h.mods & MOD_CONTROL != 0 {
        parts.push("Strg".into());
    }
    if h.mods & MOD_ALT != 0 {
        parts.push("Alt".into());
    }
    if h.mods & MOD_SHIFT != 0 {
        parts.push("Umschalt".into());
    }
    if h.mods & MOD_WIN != 0 {
        parts.push("Win".into());
    }
    parts.push(key_name(h.vk));
    parts.join(" + ")
}

#[derive(Clone, PartialEq, Debug)]
pub struct Config {
    pub fx: Fx,
    pub physics: Physics,
    pub duration: f32,
    pub anim_speed: f32,
    pub fps: u32,
    /// Bildrate an die Bildwiederholrate des Monitors koppeln (`fps` wird dann ignoriert).
    pub vsync: bool,
    /// Wächter-Prozess, der bei einem Absturz die Cursor wiederherstellt.
    pub watchdog: bool,
    pub hotkeys_enabled: bool,
    pub hotkeys: [Hotkey; HOTKEY_COUNT],
    pub source: String,
    pub target: String,
    pub zip_path: String,
    pub loop_preview: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            fx: Fx::default(),
            physics: Physics::default(),
            duration: 0.16,
            anim_speed: 1.0,
            fps: 120,
            vsync: true,
            watchdog: true,
            hotkeys_enabled: true,
            hotkeys: default_hotkeys(),
            source: String::new(),
            target: String::new(),
            zip_path: String::new(),
            loop_preview: true,
        }
    }
}

/// Liest „r,g,b“ (je 0–255).
fn parse_rgb(text: &str) -> Option<[u8; 3]> {
    let mut parts = text.split(',').map(|part| part.trim().parse::<u8>().ok());
    let rgb = [parts.next()??, parts.next()??, parts.next()??];
    if parts.next().is_some() {
        return None;
    }
    Some(rgb)
}

impl Config {
    pub fn to_text(&self) -> String {
        let mut s = String::new();
        let mut add = |k: &str, v: String| {
            s.push_str(k);
            s.push('=');
            s.push_str(&v);
            s.push('\n');
        };
        add("size", self.fx.size.to_string());
        add("shadow", self.fx.shadow.to_string());
        add("shadow_opacity", self.fx.shadow_opacity.to_string());
        add("shadow_blur", self.fx.shadow_blur.to_string());
        add("shadow_dx", self.fx.shadow_dx.to_string());
        add("shadow_dy", self.fx.shadow_dy.to_string());
        add("motion_blur", self.fx.motion_blur.to_string());
        add("blur_ms", self.fx.blur_ms.to_string());
        add("ripple", self.fx.ripple.to_string());
        add("ripple_radius", self.fx.ripple_radius.to_string());
        add("ripple_ms", self.fx.ripple_ms.to_string());
        add("ripple_opacity", self.fx.ripple_opacity.to_string());
        add("glow", self.fx.glow.to_string());
        add("glow_mode", self.fx.glow_mode.index().to_string());
        add("glow_radius", self.fx.glow_radius.to_string());
        add("glow_intensity", self.fx.glow_intensity.to_string());
        add(
            "glow_color",
            format!("{},{},{}", self.fx.glow_color[0], self.fx.glow_color[1], self.fx.glow_color[2]),
        );
        add("phys_enabled", self.physics.enabled.to_string());
        add("phys_tilt", self.physics.tilt.to_string());
        add("phys_stretch", self.physics.stretch.to_string());
        add("phys_stiffness", self.physics.stiffness.to_string());
        add("phys_damping", self.physics.damping.to_string());
        add("phys_squash", self.physics.click_squash.to_string());
        add("phys_sensitivity", self.physics.sensitivity.to_string());
        add("phys_deadzone", self.physics.deadzone.to_string());
        add("phys_vtilt", self.physics.vertical_tilt.to_string());
        add("phys_dir_follow", self.physics.dir_follow.to_string());
        add("phys_click_speed", self.physics.click_speed.to_string());
        add("phys_click_bounce", self.physics.click_bounce.to_string());
        add("phys_tilt_invert", self.physics.tilt_invert.to_string());
        add("duration", self.duration.to_string());
        add("anim_speed", self.anim_speed.to_string());
        add("fps", self.fps.to_string());
        add("vsync", self.vsync.to_string());
        add("watchdog", self.watchdog.to_string());
        add("hotkeys_enabled", self.hotkeys_enabled.to_string());
        for (i, h) in self.hotkeys.iter().enumerate() {
            add(&format!("hotkey{i}"), format!("{},{}", h.mods, h.vk));
        }
        add("source", self.source.clone());
        add("target", self.target.clone());
        add("zip_path", self.zip_path.clone());
        add("loop_preview", self.loop_preview.to_string());
        s
    }

    pub fn from_text(text: &str) -> Self {
        let mut c = Config::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let v = v.trim_end_matches('\r');
            let f = || v.trim().parse::<f32>().ok().filter(|x| x.is_finite());
            let b = || v.trim().parse::<bool>().ok();
            match k.trim() {
                "size" => c.fx.size = f().unwrap_or(c.fx.size),
                "shadow" => c.fx.shadow = b().unwrap_or(c.fx.shadow),
                "shadow_opacity" => c.fx.shadow_opacity = f().unwrap_or(c.fx.shadow_opacity),
                "shadow_blur" => c.fx.shadow_blur = f().unwrap_or(c.fx.shadow_blur),
                "shadow_dx" => c.fx.shadow_dx = f().unwrap_or(c.fx.shadow_dx),
                "shadow_dy" => c.fx.shadow_dy = f().unwrap_or(c.fx.shadow_dy),
                "motion_blur" => c.fx.motion_blur = b().unwrap_or(c.fx.motion_blur),
                "blur_ms" => c.fx.blur_ms = f().unwrap_or(c.fx.blur_ms),
                "ripple" => c.fx.ripple = b().unwrap_or(c.fx.ripple),
                "ripple_radius" => c.fx.ripple_radius = f().unwrap_or(c.fx.ripple_radius),
                "ripple_ms" => c.fx.ripple_ms = f().unwrap_or(c.fx.ripple_ms),
                "ripple_opacity" => c.fx.ripple_opacity = f().unwrap_or(c.fx.ripple_opacity),
                "glow" => c.fx.glow = b().unwrap_or(c.fx.glow),
                "glow_mode" => {
                    if let Ok(index) = v.trim().parse::<u8>() {
                        c.fx.glow_mode = GlowColor::from_index(index);
                    }
                }
                "glow_radius" => c.fx.glow_radius = f().unwrap_or(c.fx.glow_radius),
                "glow_intensity" => c.fx.glow_intensity = f().unwrap_or(c.fx.glow_intensity),
                "glow_color" => {
                    if let Some(rgb) = parse_rgb(v) {
                        c.fx.glow_color = rgb;
                    }
                }
                "phys_enabled" => c.physics.enabled = b().unwrap_or(c.physics.enabled),
                "phys_tilt" => c.physics.tilt = f().unwrap_or(c.physics.tilt),
                "phys_stretch" => c.physics.stretch = f().unwrap_or(c.physics.stretch),
                "phys_stiffness" => c.physics.stiffness = f().unwrap_or(c.physics.stiffness),
                "phys_damping" => c.physics.damping = f().unwrap_or(c.physics.damping),
                "phys_squash" => c.physics.click_squash = f().unwrap_or(c.physics.click_squash),
                "phys_sensitivity" => c.physics.sensitivity = f().unwrap_or(c.physics.sensitivity),
                "phys_deadzone" => c.physics.deadzone = f().unwrap_or(c.physics.deadzone),
                "phys_vtilt" => c.physics.vertical_tilt = f().unwrap_or(c.physics.vertical_tilt),
                "phys_dir_follow" => c.physics.dir_follow = f().unwrap_or(c.physics.dir_follow),
                "phys_click_speed" => c.physics.click_speed = f().unwrap_or(c.physics.click_speed),
                "phys_click_bounce" => c.physics.click_bounce = f().unwrap_or(c.physics.click_bounce),
                "phys_tilt_invert" => c.physics.tilt_invert = b().unwrap_or(c.physics.tilt_invert),
                "duration" => c.duration = f().unwrap_or(c.duration),
                "anim_speed" => c.anim_speed = f().unwrap_or(c.anim_speed),
                "fps" => c.fps = v.trim().parse().unwrap_or(c.fps),
                "vsync" => c.vsync = b().unwrap_or(c.vsync),
                "watchdog" => c.watchdog = b().unwrap_or(c.watchdog),
                "hotkeys_enabled" => c.hotkeys_enabled = b().unwrap_or(c.hotkeys_enabled),
                "source" => c.source = v.to_owned(),
                "target" => c.target = v.to_owned(),
                "zip_path" => c.zip_path = v.to_owned(),
                "loop_preview" => c.loop_preview = b().unwrap_or(c.loop_preview),
                key if key.starts_with("hotkey") && key != "hotkeys_enabled" => {
                    if let Ok(i) = key["hotkey".len()..].parse::<usize>() {
                        if i < HOTKEY_COUNT {
                            if let Some((m, vk)) = v.split_once(',') {
                                if let (Ok(m), Ok(vk)) =
                                    (m.trim().parse::<u32>(), vk.trim().parse::<u32>())
                                {
                                    c.hotkeys[i] = Hotkey { mods: m & 0xF, vk };
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        c.fx = c.fx.clamped();
        c.physics = c.physics.clamped();
        c.duration = c.duration.clamp(0.03, 3.0);
        c.anim_speed = c.anim_speed.clamp(0.1, 4.0);
        c.fps = c.fps.clamp(30, 240);
        c
    }
}

// ---------------------------------------------------------------------------------------------
// Profile: benannte Sätze von Aussehen und Verhalten (ohne Tastenkürzel, ZIP und Cursor-Auswahl)
// ---------------------------------------------------------------------------------------------

/// Alles, was ein Profil umschaltet: Effekte, Physik, Morph-Zeit, ANI-Tempo und Bildrate.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Profile {
    pub fx: Fx,
    pub physics: Physics,
    pub duration: f32,
    pub anim_speed: f32,
    pub fps: u32,
    pub vsync: bool,
}

impl Default for Profile {
    fn default() -> Self {
        Self::from_config(&Config::default())
    }
}

/// Schlüssel der Einstellungsdatei, die *nicht* zu einem Profil gehören.
fn is_profile_foreign_key(key: &str) -> bool {
    key.starts_with("hotkey") || matches!(key, "source" | "target" | "zip_path" | "loop_preview" | "watchdog")
}

impl Profile {
    pub fn from_config(c: &Config) -> Self {
        Self {
            fx: c.fx,
            physics: c.physics,
            duration: c.duration,
            anim_speed: c.anim_speed,
            fps: c.fps,
            vsync: c.vsync,
        }
    }

    pub fn clamped(mut self) -> Self {
        self.fx = self.fx.clamped();
        self.physics = self.physics.clamped();
        self.duration = self.duration.clamp(0.03, 3.0);
        self.anim_speed = self.anim_speed.clamp(0.1, 4.0);
        self.fps = self.fps.clamp(30, 240);
        self
    }

    pub fn to_text(self) -> String {
        let config = Config {
            fx: self.fx,
            physics: self.physics,
            duration: self.duration,
            anim_speed: self.anim_speed,
            fps: self.fps,
            vsync: self.vsync,
            ..Config::default()
        };
        config
            .to_text()
            .lines()
            .filter(|line| {
                line.split_once('=')
                    .is_some_and(|(key, _)| !is_profile_foreign_key(key.trim()))
            })
            .map(|line| format!("{line}\n"))
            .collect()
    }

    /// Liest ein Profil; fehlende oder ungültige Werte bleiben auf den Standardwerten.
    pub fn from_text(text: &str) -> Self {
        Self::from_config(&Config::from_text(text)).clamped()
    }
}

/// Mitgelieferte Profile (nicht löschbar, nicht überschreibbar).
pub fn builtin_profiles() -> Vec<(&'static str, Profile)> {
    use crate::effects::PHYSICS_PRESETS;
    let base = Profile::default();
    vec![
        ("Standard", base),
        (
            "Verspielt",
            Profile {
                fx: Fx {
                    shadow: true,
                    motion_blur: true,
                    ripple_radius: 60.0,
                    ripple_ms: 600.0,
                    ..base.fx
                },
                physics: PHYSICS_PRESETS[1].1,
                duration: 0.25,
                ..base
            },
        ),
        (
            "Präzision",
            Profile {
                fx: Fx { ripple: false, shadow: false, motion_blur: false, ..base.fx },
                physics: PHYSICS_PRESETS[3].1,
                duration: 0.08,
                ..base
            },
        ),
        (
            "Präsentation",
            Profile {
                fx: Fx {
                    size: 1.8,
                    shadow: true,
                    ripple_radius: 80.0,
                    ripple_ms: 700.0,
                    ripple_opacity: 0.85,
                    ..base.fx
                },
                duration: 0.2,
                ..base
            },
        ),
        (
            "Minimal",
            Profile {
                fx: Fx { ripple: false, shadow: false, motion_blur: false, ..base.fx },
                physics: Physics { enabled: false, ..base.physics },
                ..base
            },
        ),
    ]
}

/// Macht aus Eingabe einen Dateinamen: ohne Sonderzeichen, höchstens 40 Zeichen.
pub fn sanitize_profile_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').trim();
    cleaned.chars().take(40).collect::<String>().trim().to_owned()
}

pub fn is_builtin_profile(name: &str) -> bool {
    builtin_profiles()
        .iter()
        .any(|(builtin, _)| builtin.eq_ignore_ascii_case(name.trim()) || *builtin == name.trim())
}

fn profile_path(dir: &std::path::Path, name: &str) -> Option<std::path::PathBuf> {
    let clean = sanitize_profile_name(name);
    if clean.is_empty() {
        return None;
    }
    Some(dir.join(format!("{clean}.ini")))
}

/// Namen der selbst gespeicherten Profile (alphabetisch).
pub fn list_profiles(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok())
                .filter_map(|entry| {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) != Some("ini") {
                        return None;
                    }
                    path.file_stem().map(|stem| stem.to_string_lossy().into_owned())
                })
                .collect()
        })
        .unwrap_or_default();
    names.sort_by_key(|name| name.to_lowercase());
    names
}

/// Speichert ein Profil und gibt den tatsächlich verwendeten Namen zurück.
pub fn save_profile(
    dir: &std::path::Path,
    name: &str,
    profile: &Profile,
) -> std::io::Result<String> {
    let clean = sanitize_profile_name(name);
    if clean.is_empty() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "Name fehlt"));
    }
    if is_builtin_profile(&clean) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Dieser Name gehört zu einem mitgelieferten Profil",
        ));
    }
    std::fs::create_dir_all(dir)?;
    let path = profile_path(dir, &clean)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "Name ungültig"))?;
    std::fs::write(path, profile.to_text())?;
    Ok(clean)
}

pub fn delete_profile(dir: &std::path::Path, name: &str) -> bool {
    !is_builtin_profile(name)
        && profile_path(dir, name).is_some_and(|path| std::fs::remove_file(path).is_ok())
}

/// Sucht zuerst unter den mitgelieferten, dann unter den gespeicherten Profilen.
pub fn find_profile(dir: &std::path::Path, name: &str) -> Option<Profile> {
    if let Some((_, profile)) = builtin_profiles()
        .into_iter()
        .find(|(builtin, _)| *builtin == name.trim())
    {
        return Some(profile);
    }
    let path = profile_path(dir, name)?;
    std::fs::read_to_string(path)
        .ok()
        .map(|text| Profile::from_text(&text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let mut c = Config::default();
        c.fx.size = 1.75;
        c.physics = crate::effects::PHYSICS_PRESETS[2].1;
        c.physics.deadzone = 123.0;
        c.physics.tilt_invert = true;
        c.fx.shadow = true;
        c.duration = 0.4;
        c.anim_speed = 2.0;
        c.hotkeys[2] = Hotkey { mods: MOD_SHIFT | MOD_WIN, vk: 0x70 };
        c.source = "01 Zeiger".into();
        c.zip_path = r"C:\a b\cursor.zip".into();
        let back = Config::from_text(&c.to_text());
        assert_eq!(c, back);
    }

    #[test]
    fn garbage_is_safe() {
        let c = Config::from_text("size=abc\nfps=9999\nhotkey9=1,2\nnonsense\nduration=-4\n");
        assert_eq!(c.fps, 240);
        assert_eq!(c.duration, 0.03);
        assert_eq!(c.fx.size, 1.0);
    }

    #[test]
    fn labels() {
        assert_eq!(hotkey_label(&default_hotkeys()[0]), "Strg + Alt + M");
        assert_eq!(key_name(0x70), "F1");
    }

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "morphr-test-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn ripple_settings_roundtrip_in_config() {
        let mut c = Config::default();
        c.fx.ripple = false;
        c.fx.ripple_radius = 77.0;
        c.fx.ripple_ms = 900.0;
        c.fx.ripple_opacity = 0.35;
        assert_eq!(Config::from_text(&c.to_text()), c);
    }

    #[test]
    fn glow_settings_roundtrip_and_garbage_is_ignored() {
        let mut c = Config::default();
        c.fx.glow = true;
        c.fx.glow_mode = GlowColor::Custom;
        c.fx.glow_radius = 17.5;
        c.fx.glow_intensity = 0.8;
        c.fx.glow_color = [12, 200, 99];
        assert_eq!(Config::from_text(&c.to_text()), c);
        let bad = Config::from_text("glow_color=1,2\nglow_mode=abc\nglow_radius=1e99\nglow_color=300,0,0\n");
        assert_eq!(bad.fx.glow_color, Fx::default().glow_color);
        assert_eq!(bad.fx.glow_mode, GlowColor::Accent);
        assert_eq!(bad.fx.glow_radius, Fx::default().glow_radius);
        assert_eq!(parse_rgb("1, 2 ,3"), Some([1, 2, 3]));
        assert_eq!(parse_rgb("1,2,3,4"), None);
    }

    #[test]
    fn vsync_and_watchdog_default_on_and_roundtrip() {
        let c = Config::default();
        assert!(c.vsync && c.watchdog);
        let off = Config { vsync: false, watchdog: false, ..Config::default() };
        let back = Config::from_text(&off.to_text());
        assert!(!back.vsync && !back.watchdog);
        let bad = Config::from_text("vsync=vielleicht\nwatchdog=\n");
        assert!(bad.vsync && bad.watchdog);
    }

    #[test]
    fn profile_text_has_no_foreign_keys_and_roundtrips() {
        let mut p = Profile::default();
        p.fx.size = 2.0;
        p.fx.ripple_radius = 70.0;
        p.physics.tilt_invert = true;
        p.duration = 0.4;
        p.fps = 90;
        p.vsync = false;
        let text = p.to_text();
        for foreign in ["hotkey", "source", "target", "zip_path", "loop_preview", "watchdog"] {
            assert!(!text.contains(foreign), "{foreign} gehört nicht in ein Profil");
        }
        assert_eq!(Profile::from_text(&text), p);
    }

    #[test]
    fn profile_garbage_is_safe() {
        let p = Profile::from_text("size=abc\nfps=99999\nduration=-5\n\u{0}\n===\nripple_radius=1e99");
        assert_eq!(p, p.clamped());
        assert_eq!(p.fps, 240);
        assert_eq!(p.duration, 0.03);
    }

    #[test]
    fn builtin_profiles_are_valid_and_unique() {
        let all = builtin_profiles();
        assert!(all.len() >= 4);
        for (i, (name, profile)) in all.iter().enumerate() {
            assert_eq!(*profile, profile.clamped(), "{name} liegt außerhalb der Grenzen");
            assert_eq!(sanitize_profile_name(name), *name);
            assert!(all.iter().skip(i + 1).all(|(other, _)| other != name));
        }
    }

    #[test]
    fn sanitize_names() {
        assert_eq!(sanitize_profile_name("  Mein/Profil:1? "), "MeinProfil1");
        assert_eq!(sanitize_profile_name("..\\..\\evil"), "evil");
        assert_eq!(sanitize_profile_name("   "), "");
        assert_eq!(sanitize_profile_name(&"x".repeat(100)).chars().count(), 40);
    }

    #[test]
    fn profiles_save_list_load_delete() {
        let dir = temp_dir("profiles");
        assert!(list_profiles(&dir).is_empty());
        let mut p = Profile::default();
        p.fx.size = 1.5;
        assert_eq!(save_profile(&dir, "Zocken", &p).unwrap(), "Zocken");
        save_profile(&dir, "alpha", &p).unwrap();
        assert_eq!(list_profiles(&dir), vec!["alpha".to_owned(), "Zocken".to_owned()]);
        assert_eq!(find_profile(&dir, "Zocken"), Some(p));
        // Mitgelieferte Namen sind geschützt und lassen sich weder überschreiben noch löschen.
        assert!(save_profile(&dir, "Standard", &p).is_err());
        assert!(save_profile(&dir, "  ", &p).is_err());
        assert!(!delete_profile(&dir, "Standard"));
        assert!(find_profile(&dir, "Standard").is_some());
        assert!(delete_profile(&dir, "Zocken"));
        assert_eq!(find_profile(&dir, "Zocken"), None);
        assert_eq!(list_profiles(&dir), vec!["alpha".to_owned()]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
