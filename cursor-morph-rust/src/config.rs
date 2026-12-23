//! Einstellungen (settings.ini) und Tastenkürzel-Tabelle.

use crate::apprules::{self, Rule};
use crate::comfort::IdleMode;
use crate::effects::{Ease, Fx, GlowColor, Physics, RippleColor, SparkColor, SparkStyle};
use crate::fullscreen::FullscreenMode;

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

/// Sparmodus für Akku, CPU und Arbeitsspeicher.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum EcoMode {
    /// Volle Leistung.
    #[default]
    Off,
    /// Sparmodus nur im Akkubetrieb (oder bei aktivem Windows-Energiesparmodus).
    Auto,
    /// Immer sparen.
    Always,
}

impl EcoMode {
    pub const ALL: [EcoMode; 3] = [EcoMode::Off, EcoMode::Auto, EcoMode::Always];

    pub fn index(self) -> u8 {
        match self {
            EcoMode::Off => 0,
            EcoMode::Auto => 1,
            EcoMode::Always => 2,
        }
    }

    /// Unbekannte Werte bedeuten „Aus“.
    pub fn from_index(index: u8) -> Self {
        match index {
            1 => EcoMode::Auto,
            2 => EcoMode::Always,
            _ => EcoMode::Off,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            EcoMode::Off => "Aus",
            EcoMode::Auto => "Automatisch (Akku)",
            EcoMode::Always => "Immer",
        }
    }

    /// Ist der Sparmodus jetzt wirksam? `on_battery`: Akkubetrieb bzw. Windows-Energiesparmodus.
    pub fn active(self, on_battery: bool) -> bool {
        match self {
            EcoMode::Off => false,
            EcoMode::Auto => on_battery,
            EcoMode::Always => true,
        }
    }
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
    /// Sparmodus (gehört nicht zu Profilen, gilt für das ganze Gerät).
    pub eco: EcoMode,
    /// Verhalten bei Vollbild-Programmen (gehört nicht zu Profilen, gilt für das ganze Gerät).
    pub fullscreen: FullscreenMode,
    /// Ladebildschirm anzeigen, solange die App etwas lädt (gilt für das ganze Gerät).
    pub loading_screen: bool,
    /// Weiche Animationen in der Oberfläche (aus = alles springt sofort).
    pub ui_animations: bool,
    /// Dauer-Animationen im offenen Fenster (pulsierendes „LIVE“, animierte Cursor-Vorschau).
    /// Aus (Standard) = das Fenster zeichnet im Ruhezustand kaum etwas und schont die Grafikkarte.
    pub ui_ambient: bool,
    /// Schneefall im Fensterhintergrund, Menge (Flocken) und Tempo (Faktor).
    pub snow: bool,
    pub snow_amount: f32,
    pub snow_speed: f32,
    /// Beim Start auf GitHub nach einer neueren Version suchen (nur die Versionsnummer wird abgefragt).
    pub update_check: bool,
    /// Letzte Version, für die Rundgang/Neuheiten gezeigt wurden (leer = noch nie).
    pub intro_seen: String,
    /// Erst nach so vielen Millisekunden wird der Ladebildschirm sichtbar (kurze Vorgänge flackern nicht).
    pub loading_delay_ms: f32,
    pub hotkeys_enabled: bool,
    pub hotkeys: [Hotkey; HOTKEY_COUNT],
    pub source: String,
    pub target: String,
    pub zip_path: String,
    pub loop_preview: bool,
    /// Pro-App-Regeln (Profil/Paket je Programm) sind eingeschaltet. Standard: aus.
    pub app_rules_enabled: bool,
    /// Die Regeln (gehören nicht zu Profilen, gelten für das ganze Gerät).
    pub app_rules: Vec<Rule>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            // Vorlage „Dev Recommended“: so startet MORPHR bei einer frischen Installation.
            fx: Fx::recommended(),
            physics: Physics::recommended(),
            duration: 0.16,
            anim_speed: 1.0,
            fps: 120,
            vsync: true,
            watchdog: true,
            eco: EcoMode::Off,
            fullscreen: FullscreenMode::default(),
            loading_screen: true,
            ui_animations: true,
            ui_ambient: false,
            snow: true,
            snow_amount: crate::snow::DEFAULT_AMOUNT,
            snow_speed: crate::snow::DEFAULT_SPEED,
            update_check: true,
            intro_seen: String::new(),
            loading_delay_ms: 150.0,
            hotkeys_enabled: true,
            hotkeys: default_hotkeys(),
            source: String::new(),
            target: String::new(),
            zip_path: String::new(),
            loop_preview: true,
            app_rules_enabled: false,
            app_rules: Vec::new(),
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
        add("ripple_color", self.fx.ripple_color.index().to_string());
        add(
            "ripple_left",
            format!("{},{},{}", self.fx.ripple_left[0], self.fx.ripple_left[1], self.fx.ripple_left[2]),
        );
        add(
            "ripple_right",
            format!("{},{},{}", self.fx.ripple_right[0], self.fx.ripple_right[1], self.fx.ripple_right[2]),
        );
        add("sparks", self.fx.sparks.to_string());
        add("spark_style", self.fx.spark_style.index().to_string());
        add("spark_color", self.fx.spark_color.index().to_string());
        add(
            "spark_custom",
            format!("{},{},{}", self.fx.spark_custom[0], self.fx.spark_custom[1], self.fx.spark_custom[2]),
        );
        add("spark_amount", self.fx.spark_amount.to_string());
        add("spark_ms", self.fx.spark_ms.to_string());
        add("spark_size", self.fx.spark_size.to_string());
        add("glow", self.fx.glow.to_string());
        add("glow_mode", self.fx.glow_mode.index().to_string());
        add("glow_radius", self.fx.glow_radius.to_string());
        add("glow_intensity", self.fx.glow_intensity.to_string());
        add(
            "glow_color",
            format!("{},{},{}", self.fx.glow_color[0], self.fx.glow_color[1], self.fx.glow_color[2]),
        );
        add("glow_follow_ms", self.fx.glow_follow_ms.to_string());
        add("ease", self.fx.ease.index().to_string());
        let cf = &self.fx.comfort;
        add("idle_mode", cf.idle.index().to_string());
        add("idle_delay", cf.idle_delay.to_string());
        add("idle_strength", cf.idle_strength.to_string());
        add("idle_speed", cf.idle_speed.to_string());
        add("shake", cf.shake.to_string());
        add("shake_scale", cf.shake_scale.to_string());
        add("shake_sensitivity", cf.shake_sensitivity.to_string());
        add("shake_hold_ms", cf.shake_hold_ms.to_string());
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
        add("eco_mode", self.eco.index().to_string());
        add("fullscreen_mode", self.fullscreen.index().to_string());
        add("loading_screen", self.loading_screen.to_string());
        add("ui_animations", self.ui_animations.to_string());
        add("ui_ambient", self.ui_ambient.to_string());
        add("snow", self.snow.to_string());
        add("snow_amount", self.snow_amount.to_string());
        add("snow_speed", self.snow_speed.to_string());
        add("update_check", self.update_check.to_string());
        add("intro_seen", self.intro_seen.clone());
        add("loading_delay_ms", self.loading_delay_ms.to_string());
        add("hotkeys_enabled", self.hotkeys_enabled.to_string());
        for (i, h) in self.hotkeys.iter().enumerate() {
            add(&format!("hotkey{i}"), format!("{},{}", h.mods, h.vk));
        }
        add("source", self.source.clone());
        add("target", self.target.clone());
        add("zip_path", self.zip_path.clone());
        add("loop_preview", self.loop_preview.to_string());
        add("app_rules_enabled", self.app_rules_enabled.to_string());
        for (i, rule) in self.app_rules.iter().take(apprules::MAX_RULES).enumerate() {
            add(&format!("app_rule{i}"), rule.to_line());
        }
        s
    }

    pub fn from_text(text: &str) -> Self {
        let mut c = Config::default();
        let mut rule_slots: Vec<(usize, Rule)> = Vec::new();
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
                "ripple_color" => {
                    if let Ok(index) = v.trim().parse::<u8>() {
                        c.fx.ripple_color = RippleColor::from_index(index);
                    }
                }
                "ripple_left" => {
                    if let Some(rgb) = parse_rgb(v) {
                        c.fx.ripple_left = rgb;
                    }
                }
                "ripple_right" => {
                    if let Some(rgb) = parse_rgb(v) {
                        c.fx.ripple_right = rgb;
                    }
                }
                "sparks" => c.fx.sparks = b().unwrap_or(c.fx.sparks),
                "spark_style" => {
                    if let Ok(index) = v.trim().parse::<u8>() {
                        c.fx.spark_style = SparkStyle::from_index(index);
                    }
                }
                "spark_color" => {
                    if let Ok(index) = v.trim().parse::<u8>() {
                        c.fx.spark_color = SparkColor::from_index(index);
                    }
                }
                "spark_custom" => {
                    if let Some(rgb) = parse_rgb(v) {
                        c.fx.spark_custom = rgb;
                    }
                }
                "spark_amount" => c.fx.spark_amount = f().unwrap_or(c.fx.spark_amount),
                "spark_ms" => c.fx.spark_ms = f().unwrap_or(c.fx.spark_ms),
                "spark_size" => c.fx.spark_size = f().unwrap_or(c.fx.spark_size),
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
                "glow_follow_ms" => c.fx.glow_follow_ms = f().unwrap_or(c.fx.glow_follow_ms),
                "ease" => {
                    if let Ok(index) = v.trim().parse::<u8>() {
                        c.fx.ease = Ease::from_index(index);
                    }
                }
                "idle_mode" => {
                    if let Ok(index) = v.trim().parse::<u8>() {
                        c.fx.comfort.idle = IdleMode::from_index(index);
                    }
                }
                "idle_delay" => c.fx.comfort.idle_delay = f().unwrap_or(c.fx.comfort.idle_delay),
                "idle_strength" => c.fx.comfort.idle_strength = f().unwrap_or(c.fx.comfort.idle_strength),
                "idle_speed" => c.fx.comfort.idle_speed = f().unwrap_or(c.fx.comfort.idle_speed),
                "shake" => c.fx.comfort.shake = b().unwrap_or(c.fx.comfort.shake),
                "shake_scale" => c.fx.comfort.shake_scale = f().unwrap_or(c.fx.comfort.shake_scale),
                "shake_sensitivity" => {
                    c.fx.comfort.shake_sensitivity = f().unwrap_or(c.fx.comfort.shake_sensitivity)
                }
                "shake_hold_ms" => c.fx.comfort.shake_hold_ms = f().unwrap_or(c.fx.comfort.shake_hold_ms),
                "loading_screen" => c.loading_screen = b().unwrap_or(c.loading_screen),
                "ui_animations" => c.ui_animations = b().unwrap_or(c.ui_animations),
                "ui_ambient" => c.ui_ambient = b().unwrap_or(c.ui_ambient),
                "snow" => c.snow = b().unwrap_or(c.snow),
                "snow_amount" => c.snow_amount = f().unwrap_or(c.snow_amount),
                "snow_speed" => c.snow_speed = f().unwrap_or(c.snow_speed),
                "update_check" => c.update_check = b().unwrap_or(c.update_check),
                "intro_seen" => c.intro_seen = v.trim().to_owned(),
                "loading_delay_ms" => c.loading_delay_ms = f().unwrap_or(c.loading_delay_ms),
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
                "fullscreen_mode" => {
                    if let Ok(index) = v.trim().parse::<u8>() {
                        c.fullscreen = FullscreenMode::from_index(index);
                    }
                }
                "eco_mode" => {
                    if let Ok(index) = v.trim().parse::<u8>() {
                        c.eco = EcoMode::from_index(index);
                    }
                }
                "hotkeys_enabled" => c.hotkeys_enabled = b().unwrap_or(c.hotkeys_enabled),
                "source" => c.source = v.to_owned(),
                "target" => c.target = v.to_owned(),
                "zip_path" => c.zip_path = v.to_owned(),
                "loop_preview" => c.loop_preview = b().unwrap_or(c.loop_preview),
                "app_rules_enabled" => c.app_rules_enabled = b().unwrap_or(c.app_rules_enabled),
                key if key.starts_with("app_rule") => {
                    if let Ok(i) = key["app_rule".len()..].parse::<usize>() {
                        if i < apprules::MAX_RULES {
                            if let Some(rule) = Rule::from_line(v) {
                                rule_slots.push((i, rule));
                            }
                        }
                    }
                }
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
        c.loading_delay_ms = c.loading_delay_ms.clamp(0.0, 1000.0);
        c.snow_amount = c.snow_amount.clamp(crate::snow::MIN_AMOUNT, crate::snow::MAX_AMOUNT);
        c.snow_speed = c.snow_speed.clamp(crate::snow::MIN_SPEED, crate::snow::MAX_SPEED);
        // Regeln in der Reihenfolge ihrer Nummern; ein Programm zählt nur einmal (die erste Regel).
        rule_slots.sort_by_key(|(index, _)| *index);
        for (_, rule) in rule_slots {
            if apprules::find_rule(&c.app_rules, &rule.exe).is_none() {
                c.app_rules.push(rule);
            }
        }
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
    key.starts_with("hotkey") || key.starts_with("app_rule") || key.starts_with("snow") || matches!(key, "source" | "target" | "zip_path" | "loop_preview" | "watchdog" | "eco_mode" | "fullscreen_mode" | "loading_screen" | "loading_delay_ms" | "ui_animations" | "ui_ambient" | "update_check" | "intro_seen")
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
    // „Standard“ ist die empfohlene Vorlage (Dev Recommended). Die übrigen Profile bauen weiter
    // auf der neutralen Grundlage auf, damit ihr Aussehen unverändert bleibt.
    let base = Profile::default();
    let neutral = Profile { fx: Fx::default(), physics: Physics::default(), ..base };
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
                    sparks: true,
                    ..neutral.fx
                },
                physics: PHYSICS_PRESETS[1].1,
                duration: 0.25,
                ..neutral
            },
        ),
        (
            "Präzision",
            Profile {
                fx: Fx { ripple: false, shadow: false, motion_blur: false, ..neutral.fx },
                physics: PHYSICS_PRESETS[3].1,
                duration: 0.08,
                ..neutral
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
                    ..neutral.fx
                },
                duration: 0.2,
                ..neutral
            },
        ),
        (
            "Minimal",
            Profile {
                fx: Fx { ripple: false, shadow: false, motion_blur: false, ..neutral.fx },
                physics: Physics { enabled: false, ..neutral.physics },
                ..neutral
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

/// Größte Datei, die beim Import gelesen wird (echte Profile sind ca. 1 kB groß).
pub const IMPORT_MAX_BYTES: u64 = 64 * 1024;

/// Text einer Exportdatei: zwei Kommentarzeilen (ohne „=“, werden beim Lesen ignoriert) und
/// danach genau der Profiltext. Die Datei ist also ein ganz normales Profil und lässt sich auch
/// von Hand in `%LOCALAPPDATA%\MORPHR\profiles\` legen.
pub fn export_text(name: &str, profile: &Profile) -> String {
    let name: String = name.chars().filter(|c| !c.is_control() && *c != '=').collect();
    format!(
        "# MORPHR-Profil: {}\n# erstellt mit MORPHR {}\n{}",
        name.trim(),
        env!("CARGO_PKG_VERSION"),
        profile.to_text()
    )
}

/// Liest eine Importdatei. Fehler, wenn keine einzige bekannte Einstellung darin steht.
/// Es zählen nur Profilwerte (Effekte, Physik, Komfort, Morph-Zeit, Tempo, Bildrate): Tastenkürzel,
/// Dateipfade und andere Geräteeinstellungen aus fremden Dateien werden nie übernommen. Werte
/// außerhalb der Grenzen werden begrenzt.
pub fn import_profile_text(text: &str) -> Result<Profile, String> {
    let text = text.trim_start_matches('\u{feff}');
    let known: Vec<String> = Profile::default()
        .to_text()
        .lines()
        .filter_map(|line| line.split_once('=').map(|(key, _)| key.trim().to_owned()))
        .collect();
    let found = text
        .lines()
        .filter_map(|line| line.split_once('='))
        .any(|(key, _)| known.iter().any(|k| k == key.trim()));
    if !found {
        return Err("Keine MORPHR-Einstellungen in der Datei gefunden.".to_owned());
    }
    Ok(Profile::from_text(text))
}

/// Ein freier Profilname: bei Kollision mit einem mitgelieferten oder vorhandenen Profil
/// wird „Name (2)“, „Name (3)“ … genommen.
pub fn unique_profile_name(dir: &std::path::Path, wanted: &str) -> Option<String> {
    let base: String = sanitize_profile_name(wanted).chars().take(34).collect();
    let base = base.trim().to_owned();
    if base.is_empty() {
        return None;
    }
    (1..=99u32)
        .map(|n| if n == 1 { base.clone() } else { format!("{base} ({n})") })
        .find(|name| {
            !is_builtin_profile(name)
                && profile_path(dir, name).is_some_and(|path| !path.exists())
        })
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
        assert_eq!(c.fx.size, Config::default().fx.size);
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
    fn spark_settings_roundtrip_in_config_and_old_files_still_load() {
        let mut c = Config::default();
        assert!(!c.fx.sparks, "Funken sind standardmäßig aus");
        c.fx.sparks = true;
        c.fx.spark_style = SparkStyle::Stars;
        c.fx.spark_color = SparkColor::Rainbow;
        c.fx.spark_custom = [12, 34, 56];
        c.fx.spark_amount = 0.85;
        c.fx.spark_ms = 900.0;
        c.fx.spark_size = 1.5;
        let back = Config::from_text(&c.to_text());
        assert_eq!(back.fx, c.fx);
        // Dateien aus der Zeit vor dem Funken-Schweif ändern nichts.
        let old = Config::from_text("size=1.5\nripple=false\n");
        assert_eq!(old.fx.sparks, Config::default().fx.sparks);
        assert_eq!(old.fx.spark_style, Config::default().fx.spark_style);
        // Unsinn wird begrenzt oder ignoriert.
        let bad = Config::from_text("spark_custom=1,2\nspark_style=abc\nspark_amount=7\nspark_ms=-5\nspark_size=nan\nspark_color=99\n");
        assert_eq!(bad.fx.spark_custom, Config::default().fx.spark_custom);
        assert_eq!(bad.fx.spark_style, Config::default().fx.spark_style);
        assert_eq!(bad.fx.spark_amount, 1.0);
        assert_eq!(bad.fx.spark_ms, crate::effects::SPARK_MS_MIN);
        assert_eq!(bad.fx.spark_size, Config::default().fx.spark_size);
        assert_eq!(bad.fx.spark_color, SparkColor::Accent);
    }

    #[test]
    fn playful_profile_has_sparks_and_precision_does_not() {
        let all = builtin_profiles();
        let sparks_of = |name: &str| all.iter().find(|(n, _)| *n == name).map(|(_, p)| p.fx.sparks);
        assert_eq!(sparks_of("Verspielt"), Some(true));
        assert_eq!(sparks_of("Präzision"), Some(false));
        assert_eq!(sparks_of("Standard"), Some(false));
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
        assert_eq!(bad.fx.glow_color, Config::default().fx.glow_color);
        assert_eq!(bad.fx.glow_mode, Config::default().fx.glow_mode);
        assert_eq!(bad.fx.glow_radius, Config::default().fx.glow_radius);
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
        for foreign in ["hotkey", "source", "target", "zip_path", "loop_preview", "watchdog", "app_rule"] {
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

    #[test]
    fn export_import_roundtrip_and_safety() {
        let mut p = Profile::default();
        p.fx.size = 2.0;
        p.fx.shadow = true;
        p.physics.tilt_invert = true;
        p.duration = 0.4;
        p.fps = 90;
        let text = export_text("Mein=Profil", &p);
        assert!(text.starts_with("# MORPHR-Profil: MeinProfil\n"));
        assert_eq!(import_profile_text(&text), Ok(p));
        // Datei mit BOM und Windows-Zeilenenden.
        let crlf = format!("\u{feff}{}", text.replace('\n', "\r\n"));
        assert_eq!(import_profile_text(&crlf), Ok(p));
        // Fremde Geräteeinstellungen werden ignoriert.
        let evil = format!("{text}zip_path=C:\\evil.zip\nhotkey0=1,65\nsource=X\nupdate_check=false\n");
        assert_eq!(import_profile_text(&evil), Ok(p));
        // Unsinn bleibt Unsinn: kein Profil, kein Absturz.
        assert!(import_profile_text("").is_err());
        assert!(import_profile_text("hallo welt\nnoch eine zeile").is_err());
        assert!(import_profile_text("zip_path=C:\\a.zip\nhotkey0=1,2").is_err());
        assert!(import_profile_text("\u{0}\u{1}===\n=\n").is_err());
        // Extremwerte werden begrenzt.
        let wild = import_profile_text("size=999\nfps=99999\nduration=-3\n").unwrap();
        assert_eq!(wild, wild.clamped());
        assert_eq!(wild.fps, 240);
    }

    #[test]
    fn unique_names_avoid_builtin_and_existing() {
        let dir = temp_dir("unique");
        assert_eq!(unique_profile_name(&dir, "Neu").as_deref(), Some("Neu"));
        assert_eq!(unique_profile_name(&dir, "Standard").as_deref(), Some("Standard (2)"));
        assert_eq!(unique_profile_name(&dir, "  ").as_deref(), None);
        let p = Profile::default();
        save_profile(&dir, "Neu", &p).unwrap();
        save_profile(&dir, "Neu (2)", &p).unwrap();
        assert_eq!(unique_profile_name(&dir, "Neu").as_deref(), Some("Neu (3)"));
        // Auch mit langem Namen bleibt das Ergebnis ein gültiger Profilname.
        let long = unique_profile_name(&dir, &"x".repeat(100)).unwrap();
        assert!(long.chars().count() <= 40 && sanitize_profile_name(&long) == long);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ease_and_glow_follow_roundtrip_and_clamp() {
        let mut c = Config::default();
        c.fx.ease = Ease::Gentle;
        c.fx.glow_follow_ms = 420.0;
        let back = Config::from_text(&c.to_text());
        assert_eq!(back.fx.ease, Ease::Gentle);
        assert_eq!(back.fx.glow_follow_ms, 420.0);
        let wild = Config::from_text("glow_follow_ms=99999\nease=77\n");
        assert_eq!(wild.fx.glow_follow_ms, crate::effects::GLOW_FOLLOW_MS_MAX);
        assert_eq!(wild.fx.ease, Ease::Swift);
        for ease in Ease::ALL {
            let mut c = Config::default();
            c.fx.ease = ease;
            assert_eq!(Config::from_text(&c.to_text()).fx.ease, ease);
        }
    }

    #[test]
    fn ripple_colors_roundtrip_default_and_garbage() {
        let d = Config::default();
        assert_eq!(d.fx.ripple_color, RippleColor::Classic);
        let mut c = Config::default();
        c.fx.ripple_color = RippleColor::Custom;
        c.fx.ripple_left = [1, 2, 3];
        c.fx.ripple_right = [200, 100, 50];
        assert_eq!(Config::from_text(&c.to_text()), c);
        // Profile enthalten die Wellenfarben, alte Dateien ohne die Schlüssel laden unverändert.
        let p = Profile::from_config(&c);
        assert_eq!(Profile::from_text(&p.to_text()).fx.ripple_left, [1, 2, 3]);
        let old = Config::from_text("ripple=true\nripple_radius=40\n");
        assert_eq!(old.fx.ripple_color, RippleColor::Classic);
        let bad = Config::from_text("ripple_color=99\nripple_left=1,2\nripple_right=300,0,0\n");
        assert_eq!(bad.fx.ripple_color, RippleColor::Classic);
        assert_eq!(bad.fx.ripple_left, d.fx.ripple_left);
        assert_eq!(bad.fx.ripple_right, d.fx.ripple_right);
    }

    #[test]
    fn app_rules_default_off_roundtrip_and_stay_out_of_profiles() {
        let c = Config::default();
        assert!(!c.app_rules_enabled && c.app_rules.is_empty());
        assert!(!Config::from_text("").app_rules_enabled);
        let mut c = Config::default();
        c.app_rules_enabled = true;
        c.app_rules = vec![
            Rule { exe: "game.exe".into(), profile: Some("Präzision".into()), pack: None },
            Rule { exe: "krita.exe".into(), profile: None, pack: Some("Neon (2)".into()) },
        ];
        assert_eq!(Config::from_text(&c.to_text()).app_rules, c.app_rules);
        assert!(Config::from_text(&c.to_text()).app_rules_enabled);
        // Ungültiges und Doppeltes: Müll wird ignoriert, nichts stürzt ab.
        let messy = "app_rules_enabled=vielleicht\napp_rule1=b.exe|X|\napp_rule0=a.exe||P\n\
                     app_rule2=B.EXE|Y|\napp_rule3=|nur|leer\napp_rule99=z.exe||\napp_ruleX=q.exe||\napp_rule5\n";
        let m = Config::from_text(messy);
        assert!(!m.app_rules_enabled);
        assert_eq!(
            m.app_rules.iter().map(|r| r.exe.as_str()).collect::<Vec<_>>(),
            vec!["a.exe", "b.exe"]
        );
        assert_eq!(m.app_rules[1].profile.as_deref(), Some("X"));
        // Nie in Profilen und damit auch nicht in Export/Import.
        let profile_text = Profile::from_config(&c).to_text();
        assert!(!profile_text.contains("app_rule"));
        assert!(import_profile_text("app_rules_enabled=true\napp_rule0=a.exe|P|Q").is_err());
    }

    #[test]
    fn update_check_default_on_roundtrip_and_stays_out_of_profiles() {
        let mut c = Config::default();
        assert!(c.update_check);
        c.update_check = false;
        assert!(!Config::from_text(&c.to_text()).update_check);
        assert!(Config::from_text("update_check=vielleicht").update_check);
        assert!(!Profile::default().to_text().contains("update_check"));
    }

    #[test]
    fn snow_default_on_can_be_switched_off_and_stays_out_of_profiles() {
        let c = Config::default();
        assert!(c.snow, "Schneefall ist standardmäßig an");
        assert_eq!((c.snow_amount, c.snow_speed), (60.0, 1.0));
        // Ausschalten wird gespeichert und beim Start wieder gelesen.
        let mut off = Config::default();
        off.snow = false;
        assert!(off.to_text().contains("snow=false"));
        assert!(!Config::from_text(&off.to_text()).snow);
        // Fehlt der Eintrag oder ist er kaputt, bleibt der Standard.
        assert!(Config::from_text("").snow);
        assert!(Config::from_text("snow=vielleicht").snow);
        // Menge und Tempo werden begrenzt, Unsinn wird ignoriert.
        let wild = Config::from_text("snow_amount=99999\nsnow_speed=-4\n");
        assert_eq!((wild.snow_amount, wild.snow_speed), (200.0, 0.3));
        let junk = Config::from_text("snow_amount=NaN\nsnow_speed=abc\n");
        assert_eq!((junk.snow_amount, junk.snow_speed), (60.0, 1.0));
        let low = Config::from_text("snow_amount=1\n");
        assert_eq!(low.snow_amount, 10.0);
        // Nie in Profilen und damit auch nicht in Export/Import.
        assert!(!Profile::default().to_text().contains("snow"));
        assert!(import_profile_text("snow=false\nsnow_amount=50").is_err());
    }

    #[test]
    fn ui_ambient_default_off_roundtrip_and_stays_out_of_profiles() {
        let mut c = Config::default();
        assert!(!c.ui_ambient);
        assert!(!Config::from_text("").ui_ambient);
        c.ui_ambient = true;
        assert!(Config::from_text(&c.to_text()).ui_ambient);
        assert!(!Config::from_text("ui_ambient=vielleicht").ui_ambient);
        assert!(!Profile::default().to_text().contains("ui_ambient"));
        assert!(import_profile_text("ui_ambient=true").is_err());
    }

    #[test]
    fn intro_seen_roundtrip_and_stays_out_of_profiles() {
        let mut c = Config::default();
        assert!(c.intro_seen.is_empty());
        c.intro_seen = "0.28.0".to_owned();
        assert_eq!(Config::from_text(&c.to_text()).intro_seen, "0.28.0");
        assert!(!Profile::default().to_text().contains("intro_seen"));
    }

    #[test]
    fn ui_animations_default_on_roundtrip_and_stay_out_of_profiles() {
        let mut c = Config::default();
        assert!(c.ui_animations);
        c.ui_animations = false;
        assert!(!Config::from_text(&c.to_text()).ui_animations);
        assert!(Config::from_text("ui_animations=vielleicht").ui_animations);
        assert!(!Profile::default().to_text().contains("ui_animations"));
    }

    #[test]
    fn eco_mode_roundtrip_and_activation() {
        let mut c = Config::default();
        assert_eq!(c.eco, EcoMode::Off);
        c.eco = EcoMode::Auto;
        assert_eq!(Config::from_text(&c.to_text()).eco, EcoMode::Auto);
        assert_eq!(Config::from_text("eco_mode=99\n").eco, EcoMode::Off);
        assert!(!EcoMode::Off.active(true));
        assert!(EcoMode::Auto.active(true) && !EcoMode::Auto.active(false));
        assert!(EcoMode::Always.active(false));
        // Profile enthalten den Sparmodus nicht.
        assert!(!Profile::default().to_text().contains("eco_mode"));
    }

    #[test]
    fn comfort_and_loading_settings_roundtrip_clamp_and_stay_in_profiles() {
        use crate::comfort::IdleMode;
        let mut c = Config::default();
        assert_eq!(c.fx.comfort.idle, IdleMode::Wiggle);
        assert!(!c.fx.comfort.shake && c.loading_screen);
        c.fx.comfort.idle = IdleMode::Breathe;
        c.fx.comfort.idle_delay = 7.5;
        c.fx.comfort.shake = false;
        c.fx.comfort.shake_scale = 4.5;
        c.loading_screen = false;
        c.loading_delay_ms = 300.0;
        let back = Config::from_text(&c.to_text());
        assert_eq!(back.fx.comfort, c.fx.comfort);
        assert!(!back.loading_screen);
        assert_eq!(back.loading_delay_ms, 300.0);
        // Ungültiges und Extremwerte.
        let bad = Config::from_text("idle_mode=abc\nidle_delay=nan\nshake_scale=1e9\nshake_hold_ms=-4\nloading_delay_ms=99999\nloading_screen=vielleicht\n");
        assert_eq!(bad.fx.comfort.idle, IdleMode::Wiggle);
        assert_eq!(bad.fx.comfort.idle_delay, 4.0);
        assert_eq!(bad.fx.comfort.shake_scale, crate::comfort::SHAKE_SCALE_MAX);
        assert_eq!(bad.fx.comfort.shake_hold_ms, crate::comfort::SHAKE_HOLD_MIN);
        assert_eq!(bad.loading_delay_ms, 1000.0);
        assert!(bad.loading_screen);
        // Komfort gehört zu Profilen, der Ladebildschirm nicht.
        let text = Profile::from_config(&c).to_text();
        assert!(text.contains("idle_mode=1") && text.contains("shake_scale=4.5"));
        assert!(!text.contains("loading_"));
        assert_eq!(Profile::from_text(&text).fx.comfort, c.fx.comfort);
    }

    #[test]
    fn fresh_install_defaults_match_dev_recommended() {
        let c = Config::default();
        assert_eq!(c.fx.size, 1.5);
        assert!(c.fx.shadow && c.fx.motion_blur && c.fx.ripple && c.fx.glow);
        assert!(!c.fx.sparks && !c.fx.comfort.shake);
        assert_eq!(c.fx.glow_mode, GlowColor::Cursor);
        assert_eq!(c.fx.ease, Ease::Gentle);
        assert_eq!(c.fx.comfort.idle, crate::comfort::IdleMode::Wiggle);
        assert_eq!(c.physics, crate::effects::PHYS_RECOMMENDED);
        assert_eq!((c.duration, c.anim_speed, c.fps, c.vsync), (0.16, 1.0, 120, true));
        // Alles liegt innerhalb der erlaubten Grenzen (nichts wird beim Laden verändert).
        assert_eq!(c.fx, c.fx.clamped());
        assert_eq!(c.physics, c.physics.clamped());
        // Das Standard-Profil ist die Vorlage, die übrigen Profile bleiben neutral.
        let all = builtin_profiles();
        let std_profile = all.iter().find(|(n, _)| *n == "Standard").unwrap().1;
        assert_eq!(std_profile, Profile::from_config(&c));
        let precision = all.iter().find(|(n, _)| *n == "Präzision").unwrap().1;
        assert_eq!(precision.fx.size, 1.0);
        assert!(!precision.fx.glow);
    }

    #[test]
    fn fullscreen_mode_default_roundtrip_and_not_in_profiles() {
        use crate::fullscreen::FullscreenMode;
        let c = Config::default();
        assert_eq!(c.fullscreen, FullscreenMode::Any, "sicherer Standard");
        // Alte Einstellungsdatei ohne den Schlüssel -> Standard.
        assert_eq!(Config::from_text("fps=90\n").fullscreen, FullscreenMode::Any);
        for mode in FullscreenMode::ALL {
            let c = Config { fullscreen: mode, ..Config::default() };
            assert_eq!(Config::from_text(&c.to_text()).fullscreen, mode);
        }
        assert_eq!(Config::from_text("fullscreen_mode=abc\n").fullscreen, FullscreenMode::Any);
        assert!(!Profile::default().to_text().contains("fullscreen_mode"));
    }
}
