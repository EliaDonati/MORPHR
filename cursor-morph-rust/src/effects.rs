//! Nachbearbeitung des gemorphten Cursor-Bildes: Größe, Schatten, Bewegungsunschärfe.
//! Reine CPU-Logik ohne Abhängigkeiten (läuft im Overlay-Thread und in der Vorschau).

use crate::comfort::Comfort;

pub const BASE_W: usize = 192;
pub const BASE_H: usize = 192;
/// Größe der Overlay-Fläche. Der Hotspot liegt in der Mitte.
pub const OUT_W: usize = 384;
pub const OUT_H: usize = 384;

pub const SIZE_MIN: f32 = 0.5;
pub const SIZE_MAX: f32 = 3.0;

pub const RIPPLE_RADIUS_MIN: f32 = 20.0;
pub const RIPPLE_RADIUS_MAX: f32 = 90.0;
pub const RIPPLE_RADIUS_DEFAULT: f32 = 48.0;

pub const GLOW_RADIUS_MIN: f32 = 2.0;
pub const GLOW_RADIUS_MAX: f32 = 32.0;
pub const GLOW_RADIUS_DEFAULT: f32 = 10.0;
pub const GLOW_INTENSITY_MIN: f32 = 0.05;
/// Trägheit der Cursor-Farbe beim Schein (Zeitkonstante in ms; 0 = springt sofort).
pub const GLOW_FOLLOW_MS_MAX: f32 = 1000.0;
pub const GLOW_FOLLOW_MS_DEFAULT: f32 = 160.0;
/// Akzentfarbe der Oberfläche (gleich wie ACCENT in ui.rs und die Klick-Wellen).
pub const GLOW_ACCENT: [u8; 3] = [112, 120, 255];

/// Woher der Cursor-Schein seine Farbe nimmt.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GlowColor {
    /// Akzentfarbe von MORPHR.
    Accent,
    /// Hauptfarbe des gerade gezeigten Cursors (folgt auch dem Morph).
    Cursor,
    /// Frei gewählte Farbe (`Fx::glow_color`).
    Custom,
}

impl GlowColor {
    pub fn index(self) -> u8 {
        match self {
            GlowColor::Accent => 0,
            GlowColor::Cursor => 1,
            GlowColor::Custom => 2,
        }
    }

    /// Unbekannte Werte fallen auf die Akzentfarbe zurück.
    pub fn from_index(index: u8) -> Self {
        match index {
            1 => GlowColor::Cursor,
            2 => GlowColor::Custom,
            _ => GlowColor::Accent,
        }
    }
}

pub const SPARK_AMOUNT_MIN: f32 = 0.1;
pub const SPARK_MS_MIN: f32 = 200.0;
pub const SPARK_MS_MAX: f32 = 1500.0;
pub const SPARK_SIZE_MIN: f32 = 0.5;
pub const SPARK_SIZE_MAX: f32 = 2.0;

/// Form der Partikel im Funken-Schweif.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SparkStyle {
    /// Kleine, weich leuchtende Punkte.
    Dots,
    /// Vierzackige Sterne.
    Stars,
    /// Beides gemischt.
    Mixed,
}

impl SparkStyle {
    pub const ALL: [SparkStyle; 3] = [SparkStyle::Dots, SparkStyle::Stars, SparkStyle::Mixed];

    pub fn index(self) -> u8 {
        match self {
            SparkStyle::Dots => 0,
            SparkStyle::Stars => 1,
            SparkStyle::Mixed => 2,
        }
    }

    /// Unbekannte Werte fallen auf „Gemischt“ zurück.
    pub fn from_index(index: u8) -> Self {
        match index {
            0 => SparkStyle::Dots,
            1 => SparkStyle::Stars,
            _ => SparkStyle::Mixed,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            SparkStyle::Dots => "Funken",
            SparkStyle::Stars => "Sterne",
            SparkStyle::Mixed => "Gemischt",
        }
    }
}

/// Farbe der Partikel im Funken-Schweif.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SparkColor {
    /// Akzentfarbe von MORPHR.
    Accent,
    /// Hauptfarbe des gerade gezeigten Cursors.
    Cursor,
    /// Frei gewählte Farbe (`Fx::spark_custom`).
    Custom,
    /// Wandernde Regenbogenfarben.
    Rainbow,
}

impl SparkColor {
    pub const ALL: [SparkColor; 4] = [
        SparkColor::Accent,
        SparkColor::Cursor,
        SparkColor::Custom,
        SparkColor::Rainbow,
    ];

    pub fn index(self) -> u8 {
        match self {
            SparkColor::Accent => 0,
            SparkColor::Cursor => 1,
            SparkColor::Custom => 2,
            SparkColor::Rainbow => 3,
        }
    }

    /// Unbekannte Werte fallen auf die Akzentfarbe zurück.
    pub fn from_index(index: u8) -> Self {
        match index {
            1 => SparkColor::Cursor,
            2 => SparkColor::Custom,
            3 => SparkColor::Rainbow,
            _ => SparkColor::Accent,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            SparkColor::Accent => "Akzent",
            SparkColor::Cursor => "Cursorfarbe",
            SparkColor::Custom => "Eigene",
            SparkColor::Rainbow => "Regenbogen",
        }
    }
}

/// Farbe der Klick-Wellen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RippleColor {
    /// Wie bisher: Linksklick blau, Rechtsklick türkis.
    Classic,
    /// An den Cursor angepasst: Hauptfarbe des Cursors im Moment des Klicks (Rechtsklick in einer
    /// helleren bzw. dunkleren Variante, damit beide Tasten unterscheidbar bleiben).
    Cursor,
    /// Frei gewählte Farben für Links- und Rechtsklick (`Fx::ripple_left`, `Fx::ripple_right`).
    Custom,
}

impl RippleColor {
    pub const ALL: [RippleColor; 3] = [RippleColor::Classic, RippleColor::Cursor, RippleColor::Custom];

    pub fn index(self) -> u8 {
        match self {
            RippleColor::Classic => 0,
            RippleColor::Cursor => 1,
            RippleColor::Custom => 2,
        }
    }

    /// Unbekannte Werte fallen auf „Standard“ zurück.
    pub fn from_index(index: u8) -> Self {
        match index {
            1 => RippleColor::Cursor,
            2 => RippleColor::Custom,
            _ => RippleColor::Classic,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            RippleColor::Classic => "Standard",
            RippleColor::Cursor => "Cursorfarbe",
            RippleColor::Custom => "Eigene",
        }
    }
}

/// Sparsame Variante der Effekte (Sparmodus): Alle eingeschalteten Effekte bleiben an, sind aber
/// etwas schwächer und werden mit weniger Aufwand berechnet (`lite`). Nichts wird abgeschaltet.
pub fn eco_fx(fx: Fx) -> Fx {
    Fx {
        lite: true,
        blur_ms: fx.blur_ms * 0.6,
        shadow_blur: fx.shadow_blur * 0.6,
        shadow_opacity: fx.shadow_opacity * 0.9,
        glow_radius: (fx.glow_radius * 0.7).max(GLOW_RADIUS_MIN),
        glow_intensity: fx.glow_intensity * 0.85,
        ripple_radius: fx.ripple_radius * 0.8,
        ripple_ms: fx.ripple_ms * 0.7,
        ripple_opacity: fx.ripple_opacity * 0.85,
        spark_amount: fx.spark_amount * 0.6,
        spark_ms: fx.spark_ms * 0.7,
        ..fx
    }
    .clamped()
}

/// Sparsame Physik: gleiches Verhalten, aber schwächere Neigung, Dehnung und Einfedern.
pub fn eco_physics(ph: Physics) -> Physics {
    Physics {
        tilt: ph.tilt * 0.6,
        stretch: ph.stretch * 0.6,
        click_squash: ph.click_squash * 0.6,
        ..ph
    }
    .clamped()
}

/// Verlauf der Übergangsanimation (wie schnell sich die Form zwischen zwei Cursorn ändert).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ease {
    /// Langsamer Start und langsames Ende (klassisch).
    Smooth,
    /// Schneller Start, weiches Ende: der Cursor reagiert sofort und landet ruhig (Standard).
    Swift,
    /// Gleichmäßig.
    Linear,
    /// Sehr weicher Start und sehr weiches Ende.
    Gentle,
    /// Schießt kurz über das Ziel hinaus und federt zurück (Überschwingen).
    Overshoot,
    /// Verharrt kurz im alten Cursor, dann schnappt die Form schnell ins Ziel.
    Snap,
    /// Federt mit ein bis zwei Schwingungen ins Ziel.
    Spring,
}

/// Größter Wert, den eine Kurve annehmen darf (Überschwingen bis ca. 14 %).
pub const MAX_EASE: f32 = 1.2;

impl Default for Ease {
    fn default() -> Self {
        Ease::Swift
    }
}

impl Ease {
    pub const ALL: [Ease; 7] = [
        Ease::Swift,
        Ease::Smooth,
        Ease::Gentle,
        Ease::Linear,
        Ease::Overshoot,
        Ease::Snap,
        Ease::Spring,
    ];

    /// Wahr, wenn die Kurve kurzzeitig über 1 (das Ziel hinaus) geht.
    pub fn overshoots(self) -> bool {
        matches!(self, Ease::Overshoot | Ease::Spring)
    }

    pub fn index(self) -> u8 {
        match self {
            Ease::Smooth => 0,
            Ease::Swift => 1,
            Ease::Linear => 2,
            Ease::Gentle => 3,
            Ease::Overshoot => 4,
            Ease::Snap => 5,
            Ease::Spring => 6,
        }
    }

    /// Unbekannte Werte fallen auf den Standard (`Swift`) zurück.
    pub fn from_index(index: u8) -> Self {
        match index {
            0 => Ease::Smooth,
            2 => Ease::Linear,
            3 => Ease::Gentle,
            4 => Ease::Overshoot,
            5 => Ease::Snap,
            6 => Ease::Spring,
            _ => Ease::Swift,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Ease::Smooth => "Sanft",
            Ease::Swift => "Flott",
            Ease::Linear => "Linear",
            Ease::Gentle => "Sehr sanft",
            Ease::Overshoot => "Überschwingen",
            Ease::Snap => "Schnappen",
            Ease::Spring => "Federn",
        }
    }

    /// Bildet den linearen Fortschritt 0–1 auf den Verlauf ab (0 → 0, 1 → 1).
    /// Monoton, außer bei `Overshoot` und `Spring`: dort liegt der Wert kurz über 1 (höchstens `MAX_EASE`).
    pub fn apply(self, p: f32) -> f32 {
        let p = p.clamp(0.0, 1.0);
        match self {
            Ease::Linear => p,
            Ease::Smooth => p * p * (3.0 - 2.0 * p),
            Ease::Gentle => p * p * p * (p * (p * 6.0 - 15.0) + 10.0),
            Ease::Swift => {
                let q = 1.0 - p;
                let out_cubic = 1.0 - q * q * q;
                let smooth = p * p * (3.0 - 2.0 * p);
                0.5 * out_cubic + 0.5 * smooth
            }
            Ease::Overshoot => {
                // „Ease out back“: schneller Start, ca. 7 % über das Ziel, dann zurück.
                let c1 = 1.4f32;
                let c3 = c1 + 1.0;
                let q = p - 1.0;
                1.0 + c3 * q * q * q + c1 * q * q
            }
            Ease::Snap => {
                // Die ersten 30 % bleibt der alte Cursor stehen, dann schnappt die Form in
                // der Mitte (50 % der Zeit) mit steiler Flanke ins Ziel.
                let s = ((p - 0.3) / 0.5).clamp(0.0, 1.0);
                s * s * s * (s * (s * 6.0 - 15.0) + 10.0)
            }
            Ease::Spring => {
                // Gedämpfte Schwingung: erste Spitze ca. 13,5 %, zweite Delle ca. 2 %.
                1.0 - (-5.0 * p).exp() * (std::f32::consts::TAU * 1.25 * p).cos()
            }
        }
    }
}

/// Merkt sich die Farbe des Cursor-Scheins zwischen den Bildern, damit sie bei animierten
/// Cursorn und beim Morphen weich der Cursorfarbe folgt statt zu springen.
#[derive(Clone, Copy, Debug, Default)]
pub struct GlowTint {
    color: [f32; 3],
    target: [f32; 3],
    valid: bool,
}

impl GlowTint {
    /// Beim nächsten Bild wird die Zielfarbe sofort übernommen.
    pub fn reset(&mut self) {
        self.valid = false;
    }

    /// Wahr, solange die Farbe noch auf dem Weg zur Zielfarbe ist (dann muss weiter gezeichnet werden).
    pub fn settling(&self) -> bool {
        self.valid && self.color.iter().zip(self.target.iter()).any(|(a, b)| (a - b).abs() > 0.004)
    }

    fn follow(&mut self, target: [f32; 3], dt: f32, ms: f32) -> [f32; 3] {
        self.target = target;
        if !self.valid || ms <= 1.0 {
            self.color = target;
            self.valid = true;
            return self.color;
        }
        let k = 1.0 - (-dt.clamp(0.0, 0.25) / (ms / 1000.0)).exp();
        for c in 0..3 {
            self.color[c] += (target[c] - self.color[c]) * k;
        }
        if !self.settling() {
            self.color = target;
        }
        self.color
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Fx {
    pub size: f32,
    pub shadow: bool,
    pub shadow_opacity: f32,
    pub shadow_blur: f32,
    pub shadow_dx: f32,
    pub shadow_dy: f32,
    pub motion_blur: bool,
    /// "Belichtungszeit" der Unschärfe in Millisekunden.
    pub blur_ms: f32,
    /// Klick-Wellen: Ringe, die beim Klicken vom Mauszeiger ausgehen.
    pub ripple: bool,
    /// Größter Ringradius in Pixeln.
    pub ripple_radius: f32,
    /// Dauer einer Welle in Millisekunden.
    pub ripple_ms: f32,
    /// Deckkraft des Rings beim Start (0–1).
    pub ripple_opacity: f32,
    /// Farbquelle der Klick-Wellen.
    pub ripple_color: RippleColor,
    /// Farbe für Linksklick bei `RippleColor::Custom` (sRGB).
    pub ripple_left: [u8; 3],
    /// Farbe für Rechtsklick bei `RippleColor::Custom` (sRGB).
    pub ripple_right: [u8; 3],
    /// Funken-Schweif: kleine Funken oder Sterne, die der Cursor bei schneller Bewegung hinterlässt.
    pub sparks: bool,
    pub spark_style: SparkStyle,
    pub spark_color: SparkColor,
    /// Farbe für `SparkColor::Custom` (sRGB).
    pub spark_custom: [u8; 3],
    /// Dichte der Funken (0,1–1).
    pub spark_amount: f32,
    /// Lebensdauer eines Funkens in Millisekunden.
    pub spark_ms: f32,
    /// Größenfaktor der Funken.
    pub spark_size: f32,
    /// Cursor-Glühen: farbiger Schein um die Form des Cursors.
    pub glow: bool,
    /// Farbquelle des Scheins.
    pub glow_mode: GlowColor,
    /// Reichweite des Scheins in Pixeln (bei Cursorgröße 1×).
    pub glow_radius: f32,
    /// Stärke des Scheins (0–1).
    pub glow_intensity: f32,
    /// Farbe für `GlowColor::Custom` (sRGB).
    pub glow_color: [u8; 3],
    /// Wie träge die Scheinfarbe der Cursorfarbe folgt (ms; 0 = sofort).
    pub glow_follow_ms: f32,
    /// Verlauf der Übergangsanimation zwischen zwei Cursorn.
    pub ease: Ease,
    /// Komfortfunktionen: Idle-Verhalten und Schütteln zum Wiederfinden.
    pub comfort: Comfort,
    /// Sparsame Darstellung (Sparmodus): gleiche Effekte, aber weniger Rechenaufwand und etwas
    /// gröbere Qualität. Wird nicht gespeichert, sondern nur von `eco_fx` gesetzt.
    pub lite: bool,
}

impl Default for Fx {
    fn default() -> Self {
        Self {
            size: 1.0,
            shadow: false,
            shadow_opacity: 0.45,
            shadow_blur: 3.0,
            shadow_dx: 2.0,
            shadow_dy: 3.0,
            motion_blur: false,
            blur_ms: 30.0,
            ripple: true,
            ripple_radius: RIPPLE_RADIUS_DEFAULT,
            ripple_ms: 450.0,
            ripple_opacity: 0.6,
            ripple_color: RippleColor::Classic,
            ripple_left: RIPPLE_LEFT,
            ripple_right: RIPPLE_RIGHT,
            sparks: false,
            spark_style: SparkStyle::Mixed,
            spark_color: SparkColor::Accent,
            spark_custom: GLOW_ACCENT,
            spark_amount: 0.6,
            spark_ms: 650.0,
            spark_size: 1.0,
            glow: false,
            glow_mode: GlowColor::Accent,
            glow_radius: GLOW_RADIUS_DEFAULT,
            glow_intensity: 0.6,
            glow_color: GLOW_ACCENT,
            glow_follow_ms: GLOW_FOLLOW_MS_DEFAULT,
            ease: Ease::Swift,
            comfort: Comfort::default(),
            lite: false,
        }
    }
}

impl Fx {
    /// Empfohlene Startwerte für neue Installationen (Vorlage „Dev Recommended“).
    /// `Fx::default()` bleibt die neutrale Grundlage (alles dezent bzw. aus).
    pub fn recommended() -> Self {
        Self {
            size: 1.5,
            shadow: true,
            shadow_opacity: 0.75,
            shadow_blur: 3.0,
            shadow_dx: 4.0,
            shadow_dy: 4.5,
            motion_blur: true,
            blur_ms: 27.0,
            ripple: true,
            ripple_radius: 38.0,
            ripple_ms: 350.0,
            ripple_opacity: 0.55,
            ripple_color: RippleColor::Classic,
            ripple_left: RIPPLE_LEFT,
            ripple_right: RIPPLE_RIGHT,
            sparks: false,
            spark_style: SparkStyle::Mixed,
            spark_color: SparkColor::Cursor,
            spark_custom: GLOW_ACCENT,
            spark_amount: 0.6,
            spark_ms: 650.0,
            spark_size: 1.5,
            glow: true,
            glow_mode: GlowColor::Cursor,
            glow_radius: 11.0,
            glow_intensity: 0.45,
            glow_color: GLOW_ACCENT,
            glow_follow_ms: 0.0,
            ease: Ease::Gentle,
            comfort: Comfort::recommended(),
            lite: false,
        }
    }

    pub fn clamped(mut self) -> Self {
        self.size = self.size.clamp(SIZE_MIN, SIZE_MAX);
        self.shadow_opacity = self.shadow_opacity.clamp(0.0, 1.0);
        self.shadow_blur = self.shadow_blur.clamp(0.0, 12.0);
        self.shadow_dx = self.shadow_dx.clamp(-12.0, 12.0);
        self.shadow_dy = self.shadow_dy.clamp(-12.0, 12.0);
        self.blur_ms = self.blur_ms.clamp(5.0, 100.0);
        self.ripple_radius = self.ripple_radius.clamp(RIPPLE_RADIUS_MIN, RIPPLE_RADIUS_MAX);
        self.ripple_ms = self.ripple_ms.clamp(150.0, 1500.0);
        self.ripple_opacity = self.ripple_opacity.clamp(0.1, 1.0);
        self.spark_amount = self.spark_amount.clamp(SPARK_AMOUNT_MIN, 1.0);
        self.spark_ms = self.spark_ms.clamp(SPARK_MS_MIN, SPARK_MS_MAX);
        self.spark_size = self.spark_size.clamp(SPARK_SIZE_MIN, SPARK_SIZE_MAX);
        self.glow_radius = self.glow_radius.clamp(GLOW_RADIUS_MIN, GLOW_RADIUS_MAX);
        self.glow_intensity = self.glow_intensity.clamp(GLOW_INTENSITY_MIN, 1.0);
        self.glow_follow_ms = self.glow_follow_ms.clamp(0.0, GLOW_FOLLOW_MS_MAX);
        self.comfort = self.comfort.clamped();
        self
    }
}

/// Einstellbare Cursor-Physik (Feder-Dämpfer-Modell).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Physics {
    pub enabled: bool,
    /// Maximale Neigung in Grad bei schneller Seitwärtsbewegung.
    pub tilt: f32,
    /// Maximale Dehnung in Bewegungsrichtung (0.2 = 20 %).
    pub stretch: f32,
    /// Federhärte (höher = schnellere Rückkehr).
    pub stiffness: f32,
    /// Dämpfungsgrad (klein = wippt lange nach, 1 = kein Überschwingen).
    pub damping: f32,
    /// Einfedern beim Klicken (0.1 = 10 % kleiner).
    pub click_squash: f32,
    /// Empfindlichkeit: wie stark die Mausgeschwindigkeit wirkt (1 = Standard).
    pub sensitivity: f32,
    /// Mindestgeschwindigkeit in Pixeln pro Sekunde; darunter bleibt der Cursor ruhig.
    pub deadzone: f32,
    /// Anteil der senkrechten Bewegung an der Neigung (0 = nur seitwärts).
    pub vertical_tilt: f32,
    /// Wie schnell die Dehnrichtung der Bewegung folgt (klein = träge, 1 = sofort).
    pub dir_follow: f32,
    /// Klick-Feder: Geschwindigkeit als Faktor der Federhärte.
    pub click_speed: f32,
    /// Klick-Feder: Dämpfung (klein = wippt nach, 1 = kein Nachwippen).
    pub click_bounce: f32,
    /// Neigung in die Gegenrichtung.
    pub tilt_invert: bool,
}

/// Grundwerte der neuen Feineinstellungen (entsprechen dem früheren festen Verhalten).
const PHYS_BASE: Physics = Physics {
    enabled: true,
    tilt: 6.0,
    stretch: 0.08,
    stiffness: 260.0,
    damping: 0.55,
    click_squash: 0.05,
    sensitivity: 1.0,
    deadzone: 0.0,
    vertical_tilt: 0.4,
    dir_follow: 0.5,
    click_speed: 1.5,
    click_bounce: 0.5,
    tilt_invert: false,
};

/// Empfohlene Physik für neue Installationen (Vorlage „Dev Recommended“).
pub const PHYS_RECOMMENDED: Physics = Physics {
    enabled: true,
    tilt: 35.0,
    stretch: 0.13,
    stiffness: 435.0,
    damping: 0.64,
    click_squash: 0.18,
    sensitivity: 1.0,
    deadzone: 0.0,
    vertical_tilt: 1.0,
    dir_follow: 1.0,
    click_speed: 2.3,
    click_bounce: 0.65,
    tilt_invert: false,
};

impl Physics {
    pub fn recommended() -> Self {
        PHYS_RECOMMENDED
    }
}

impl Default for Physics {
    fn default() -> Self {
        PHYSICS_PRESETS[0].1
    }
}

pub const PHYSICS_PRESETS: [(&str, Physics); 4] = [
    ("Dezent", PHYS_BASE),
    (
        "Verspielt",
        Physics {
            tilt: 14.0,
            stretch: 0.18,
            stiffness: 180.0,
            damping: 0.32,
            click_squash: 0.12,
            sensitivity: 1.2,
            click_bounce: 0.35,
            ..PHYS_BASE
        },
    ),
    (
        "Gummi",
        Physics {
            tilt: 24.0,
            stretch: 0.35,
            stiffness: 120.0,
            damping: 0.18,
            click_squash: 0.2,
            sensitivity: 1.4,
            dir_follow: 0.35,
            click_speed: 1.0,
            click_bounce: 0.22,
            ..PHYS_BASE
        },
    ),
    (
        "Straff",
        Physics {
            tilt: 4.0,
            stretch: 0.05,
            stiffness: 480.0,
            damping: 0.8,
            click_squash: 0.03,
            deadzone: 60.0,
            dir_follow: 0.8,
            click_speed: 2.5,
            click_bounce: 0.8,
            ..PHYS_BASE
        },
    ),
];

impl Physics {
    pub fn clamped(mut self) -> Self {
        self.tilt = self.tilt.clamp(0.0, 35.0);
        self.stretch = self.stretch.clamp(0.0, 0.6);
        self.stiffness = self.stiffness.clamp(40.0, 600.0);
        self.damping = self.damping.clamp(0.05, 1.2);
        self.click_squash = self.click_squash.clamp(0.0, 0.3);
        self.sensitivity = self.sensitivity.clamp(0.2, 3.0);
        self.deadzone = self.deadzone.clamp(0.0, 800.0);
        self.vertical_tilt = self.vertical_tilt.clamp(0.0, 1.0);
        self.dir_follow = self.dir_follow.clamp(0.05, 1.0);
        self.click_speed = self.click_speed.clamp(0.5, 4.0);
        self.click_bounce = self.click_bounce.clamp(0.1, 1.2);
        self
    }
}

/// Geometrische Verformung des Cursors um den Hotspot.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Xf {
    pub rot: f32,
    pub stretch: f32,
    pub dir: f32,
    pub scale: f32,
    /// Zusätzliche Vergrösserung (Schütteln zum Wiederfinden); 1.0 = keine.
    pub boost: f32,
}

impl Default for Xf {
    fn default() -> Self {
        Self { rot: 0.0, stretch: 0.0, dir: 0.0, scale: 1.0, boost: 1.0 }
    }
}

impl Xf {
    /// Wahr, wenn sich das Bild sichtbar vom anderen unterscheidet.
    pub fn differs(&self, other: &Xf) -> bool {
        (self.rot - other.rot).abs() > 0.0015
            || (self.stretch - other.stretch).abs() > 0.002
            || (self.scale - other.scale).abs() > 0.0015
            || (self.boost - other.boost).abs() > 0.004
            || (self.stretch > 0.002 && (self.dir - other.dir).abs() > 0.02)
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct PhysState {
    rot: f32,
    rot_v: f32,
    stretch: f32,
    stretch_v: f32,
    pulse: f32,
    pulse_v: f32,
    dir: f32,
}

fn spring(x: &mut f32, v: &mut f32, target: f32, k: f32, c: f32, h: f32) {
    let a = k * (target - *x) - c * *v;
    *v += a * h;
    *x += *v * h;
}

impl PhysState {
    /// `velocity` in Pixeln pro Sekunde, `dt` in Sekunden.
    pub fn step(&mut self, p: &Physics, velocity: (f32, f32), pressed: bool, dt: f32) {
        let p = p.clamped();
        let dt = dt.clamp(0.0, 0.05);
        let speed = velocity.0.hypot(velocity.1);
        // Totzone und Empfindlichkeit wirken auf den Betrag der Geschwindigkeit.
        let eff_speed = (speed - p.deadzone).max(0.0) * p.sensitivity;
        let scale = if speed > 1e-3 { eff_speed / speed } else { 0.0 };
        let (vx, vy) = (velocity.0 * scale, velocity.1 * scale);
        let mut target_rot =
            ((vx - p.vertical_tilt * vy) / 3000.0).clamp(-1.0, 1.0) * p.tilt.to_radians();
        if p.tilt_invert {
            target_rot = -target_rot;
        }
        let target_stretch = (eff_speed / 3500.0).clamp(0.0, 1.0) * p.stretch;
        let target_pulse = if pressed { -p.click_squash } else { 0.0 };
        if speed > 80.0f32.max(p.deadzone) {
            let wanted = velocity.1.atan2(velocity.0);
            // Winkel kurz Richtung neuer Bewegungsrichtung ziehen (kürzester Weg).
            let mut d = wanted - self.dir;
            while d > std::f32::consts::PI {
                d -= 2.0 * std::f32::consts::PI;
            }
            while d < -std::f32::consts::PI {
                d += 2.0 * std::f32::consts::PI;
            }
            // Unabhängig von der Bildrate: `dir_follow` gilt pro 1/120 s.
            let follow = 1.0 - (1.0 - p.dir_follow).powf(dt * 120.0);
            self.dir += d * follow;
        }
        let k = p.stiffness;
        let c = 2.0 * p.damping * k.sqrt();
        let kc = k * p.click_speed;
        let cc = 2.0 * p.click_bounce * kc.sqrt();
        let n = ((dt / 0.004).ceil() as usize).clamp(1, 12);
        let h = dt / n as f32;
        for _ in 0..n {
            spring(&mut self.rot, &mut self.rot_v, target_rot, k, c, h);
            spring(&mut self.stretch, &mut self.stretch_v, target_stretch, k, c, h);
            spring(&mut self.pulse, &mut self.pulse_v, target_pulse, kc, cc, h);
        }
        self.stretch = self.stretch.max(-0.3);
    }

    pub fn transform(&self) -> Xf {
        Xf { rot: self.rot, stretch: self.stretch, dir: self.dir, scale: 1.0 + self.pulse, boost: 1.0 }
    }
}

const MAX_TRAIL: f32 = 96.0;

fn trail_vector(fx: &Fx, velocity: (f32, f32)) -> (f32, f32) {
    if !fx.motion_blur {
        return (0.0, 0.0);
    }
    let mut tx = velocity.0 * fx.blur_ms / 1000.0;
    let mut ty = velocity.1 * fx.blur_ms / 1000.0;
    let len = tx.hypot(ty);
    if len > MAX_TRAIL {
        tx *= MAX_TRAIL / len;
        ty *= MAX_TRAIL / len;
    }
    (tx, ty)
}

/// Wahr, wenn die Unschärfe bei dieser Geschwindigkeit sichtbar ist.
pub fn blur_visible(fx: &Fx, velocity: (f32, f32)) -> bool {
    let t = trail_vector(fx, velocity);
    t.0.hypot(t.1) >= 0.75
}

fn box_blur(buf: &mut [f32], w: usize, h: usize, r: usize) {
    if r == 0 || w == 0 || h == 0 {
        return;
    }
    let norm = 1.0 / (2 * r + 1) as f32;
    let mut prefix = vec![0.0f32; w.max(h) + 1];
    let mut line = vec![0.0f32; w.max(h)];
    for y in 0..h {
        for x in 0..w {
            prefix[x + 1] = prefix[x] + buf[y * w + x];
        }
        for x in 0..w {
            let hi = (x + r + 1).min(w);
            let lo = x.saturating_sub(r);
            buf[y * w + x] = (prefix[hi] - prefix[lo]) * norm;
        }
    }
    for x in 0..w {
        for y in 0..h {
            prefix[y + 1] = prefix[y] + buf[y * w + x];
        }
        for y in 0..h {
            let hi = (y + r + 1).min(h);
            let lo = y.saturating_sub(r);
            line[y] = (prefix[hi] - prefix[lo]) * norm;
        }
        for y in 0..h {
            buf[y * w + x] = line[y];
        }
    }
}

/// Weichzeichnet eine Alpha-Fläche. Große Radien rechnen auf halber Auflösung (ein weicher Schein/
/// Schatten sieht dabei gleich aus, kostet aber nur etwa ein Viertel).
fn blur_alpha(buf: &mut [f32], half: &mut Vec<f32>, w: usize, h: usize, r: usize, lite: bool) {
    if r == 0 || w == 0 || h == 0 {
        return;
    }
    // lite: ein breiter Durchgang statt zwei.
    let (radius, passes) = if lite { (r * 2, 1) } else { (r, 2) };
    if radius < 4 || w < 8 || h < 8 {
        for _ in 0..passes {
            box_blur(buf, w, h, radius);
        }
        return;
    }
    let hw = (w + 1) / 2;
    let hh = (h + 1) / 2;
    half.clear();
    half.resize(hw * hh, 0.0);
    for y in 0..hh {
        let y0 = y * 2;
        let y1 = (y0 + 1).min(h - 1);
        for x in 0..hw {
            let x0 = x * 2;
            let x1 = (x0 + 1).min(w - 1);
            half[y * hw + x] =
                (buf[y0 * w + x0] + buf[y0 * w + x1] + buf[y1 * w + x0] + buf[y1 * w + x1]) * 0.25;
        }
    }
    // Boxbreite 4r'+2 (halbe Auflösung) soll ≈ 2r+1 (volle Auflösung) entsprechen.
    let half_radius = (((2 * radius).saturating_sub(1)) as f32 / 4.0).round().max(1.0) as usize;
    for _ in 0..passes {
        box_blur(half, hw, hh, half_radius);
    }
    // Bilinear zurück auf volle Auflösung.
    for y in 0..h {
        let fy = ((y as f32 + 0.5) * 0.5 - 0.5).max(0.0);
        let y0 = (fy.floor() as usize).min(hh - 1);
        let y1 = (y0 + 1).min(hh - 1);
        let ty = fy - y0 as f32;
        for x in 0..w {
            let fx = ((x as f32 + 0.5) * 0.5 - 0.5).max(0.0);
            let x0 = (fx.floor() as usize).min(hw - 1);
            let x1 = (x0 + 1).min(hw - 1);
            let tx = fx - x0 as f32;
            let top = half[y0 * hw + x0] * (1.0 - tx) + half[y0 * hw + x1] * tx;
            let bottom = half[y1 * hw + x0] * (1.0 - tx) + half[y1 * hw + x1] * tx;
            buf[y * w + x] = top * (1.0 - ty) + bottom * ty;
        }
    }
}

pub type Region = (usize, usize, usize, usize);

pub fn region_union(a: Region, b: Region) -> Region {
    if a.2 <= a.0 || a.3 <= a.1 {
        return b;
    }
    if b.2 <= b.0 || b.3 <= b.1 {
        return a;
    }
    (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))
}

/// Setzt einen Bereich des Zielpuffers auf transparent.
pub fn clear_region(out: &mut [u8], r: Region) {
    if r.2 <= r.0 || r.3 <= r.1 {
        return;
    }
    for y in r.1..r.3.min(OUT_H) {
        let start = (y * OUT_W + r.0) * 4;
        let end = (y * OUT_W + r.2.min(OUT_W)) * 4;
        out[start..end].fill(0);
    }
}

/// Bequeme Variante: frischer Puffer.
#[cfg(test)]
pub fn compose(base: &[u8], fx: &Fx, velocity: (f32, f32)) -> Vec<u8> {
    compose_with(base, fx, velocity, &Xf::default())
}

pub fn compose_with(base: &[u8], fx: &Fx, velocity: (f32, f32), xf: &Xf) -> Vec<u8> {
    let mut out = vec![0u8; OUT_W * OUT_H * 4];
    compose_into(&mut out, base, fx, velocity, xf);
    out
}

/// Hauptfarbe des Cursors (0–1 je Kanal): Mittel der Füllpixel, also der Pixel, deren vier
/// Nachbarn ebenfalls deckend sind. So zählt ein dünner Rand (z. B. schwarzer Umriss) nicht mit.
/// `bounds` = (minx, miny, maxx, maxy) des sichtbaren Inhalts, beide Enden eingeschlossen.
fn dominant_color(base: &[u8], bounds: (usize, usize, usize, usize)) -> [f32; 3] {
    let (minx, miny, maxx, maxy) = bounds;
    let alpha = |x: usize, y: usize| base[(y * BASE_W + x) * 4 + 3];
    let mut core = ([0.0f64; 3], 0.0f64);
    let mut soft = ([0.0f64; 3], 0.0f64);
    for y in miny..=maxy.min(BASE_H - 1) {
        for x in minx..=maxx.min(BASE_W - 1) {
            let a = alpha(x, y);
            if a < 128 {
                continue;
            }
            let i = (y * BASE_W + x) * 4;
            let rgb = [base[i] as f64, base[i + 1] as f64, base[i + 2] as f64];
            let w = a as f64;
            for c in 0..3 {
                soft.0[c] += rgb[c] * w;
            }
            soft.1 += w;
            let interior = x > 0
                && y > 0
                && x + 1 < BASE_W
                && y + 1 < BASE_H
                && alpha(x - 1, y) >= 250
                && alpha(x + 1, y) >= 250
                && alpha(x, y - 1) >= 250
                && alpha(x, y + 1) >= 250
                && a >= 250;
            if interior {
                for c in 0..3 {
                    core.0[c] += rgb[c];
                }
                core.1 += 1.0;
            }
        }
    }
    let (sum, n) = if core.1 > 0.0 { core } else { soft };
    if n <= 0.0 {
        return [1.0, 1.0, 1.0];
    }
    [
        (sum[0] / n / 255.0) as f32,
        (sum[1] / n / 255.0) as f32,
        (sum[2] / n / 255.0) as f32,
    ]
}

/// Farbe des Cursor-Scheins als 0–1-Werte je Kanal.
fn glow_rgb(fx: &Fx, base: &[u8], bounds: (usize, usize, usize, usize)) -> [f32; 3] {
    let to_f = |c: [u8; 3]| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0];
    match fx.glow_mode {
        GlowColor::Accent => to_f(GLOW_ACCENT),
        GlowColor::Custom => to_f(fx.glow_color),
        GlowColor::Cursor => dominant_color(base, bounds),
    }
}

/// Schreibt das Overlay-Bild (nicht-vormultiplizierte RGBA) in `out` (OUT_W x OUT_H) und gibt den
/// beschriebenen Bereich zurück. Außerhalb dieses Bereichs wird `out` nicht verändert; der Aufrufer
/// löscht den vorherigen Bereich mit `clear_region`.
/// `velocity` ist die Mausgeschwindigkeit in Pixeln pro Sekunde.
pub fn compose_into(out: &mut [u8], base: &[u8], fx: &Fx, velocity: (f32, f32), xf: &Xf) -> Region {
    compose_into_tinted(out, base, fx, velocity, xf, &mut GlowTint::default(), 0.0)
}

/// Wie `compose_into`, aber die Scheinfarbe (Modus „Cursor“) folgt über `tint` weich der
/// Cursorfarbe. `dt` ist die Zeit seit dem letzten Bild in Sekunden.
/// Wiederverwendete Arbeitspuffer (pro Thread): vermeidet pro Bild mehrere große Speicheranforderungen.
#[derive(Default)]
struct Scratch {
    sprite: Vec<[f32; 4]>,
    acc: Vec<[f32; 4]>,
    tex: Vec<[f32; 4]>,
    glow: Vec<f32>,
    shadow: Vec<f32>,
    half: Vec<f32>,
}

thread_local! {
    static SCRATCH: std::cell::RefCell<Scratch> = std::cell::RefCell::new(Scratch::default());
}

pub fn compose_into_tinted(
    out: &mut [u8],
    base: &[u8],
    fx: &Fx,
    velocity: (f32, f32),
    xf: &Xf,
    tint: &mut GlowTint,
    dt: f32,
) -> Region {
    SCRATCH.with(|cell| match cell.try_borrow_mut() {
        Ok(mut scratch) => compose_impl(out, base, fx, velocity, xf, tint, dt, &mut scratch),
        Err(_) => compose_impl(out, base, fx, velocity, xf, tint, dt, &mut Scratch::default()),
    })
}

#[allow(clippy::too_many_arguments)]
fn compose_impl(
    out: &mut [u8],
    base: &[u8],
    fx: &Fx,
    velocity: (f32, f32),
    xf: &Xf,
    tint: &mut GlowTint,
    dt: f32,
    sc: &mut Scratch,
) -> Region {
    const EMPTY: Region = (0, 0, 0, 0);
    if base.len() != BASE_W * BASE_H * 4 || out.len() != OUT_W * OUT_H * 4 {
        return EMPTY;
    }
    let fx = fx.clamped();
    let mut scale = fx.size * xf.scale.clamp(0.5, 1.5);

    // Rahmen des sichtbaren Inhalts.
    let (mut minx, mut miny, mut maxx, mut maxy) = (BASE_W, BASE_H, 0usize, 0usize);
    let mut any = false;
    for y in 0..BASE_H {
        let row = &base[y * BASE_W * 4..(y + 1) * BASE_W * 4];
        for x in 0..BASE_W {
            if row[x * 4 + 3] != 0 {
                minx = minx.min(x);
                maxx = maxx.max(x);
                miny = miny.min(y);
                maxy = maxy.max(y);
                any = true;
            }
        }
    }
    if !any {
        return EMPTY;
    }
    // Schütteln zum Wiederfinden: zusätzliche Vergrösserung, aber nie über die Overlay-Fläche hinaus.
    if xf.boost > 1.001 {
        let c = (BASE_W / 2) as f32;
        let extent = (c - minx as f32)
            .max((maxx + 1) as f32 - c)
            .max(c - miny as f32)
            .max((maxy + 1) as f32 - c)
            .max(1.0);
        let cap = (OUT_W as f32 / 2.0 - 20.0) / extent;
        scale = (scale * xf.boost.clamp(1.0, 8.0)).min(cap.max(scale));
    }

    // Vorwärtsmatrix F = scale * S * R (Drehung um den Hotspot, dann Dehnung in Bewegungsrichtung).
    let (rs, rc) = xf.rot.sin_cos();
    let st = xf.stretch.clamp(-0.3, 0.8);
    let s_par = 1.0 + st;
    let s_perp = 1.0 / s_par.sqrt();
    let (ds, dc) = xf.dir.sin_cos();
    // S = s_perp*I + (s_par - s_perp) * d d^T
    let k = s_par - s_perp;
    let s00 = s_perp + k * dc * dc;
    let s01 = k * dc * ds;
    let s11 = s_perp + k * ds * ds;
    // R = [[rc,-rs],[rs,rc]]
    let f00 = scale * (s00 * rc + s01 * rs);
    let f01 = scale * (-s00 * rs + s01 * rc);
    let f10 = scale * (s01 * rc + s11 * rs);
    let f11 = scale * (-s01 * rs + s11 * rc);
    let det = f00 * f11 - f01 * f10;
    if det.abs() < 1e-6 {
        return EMPTY;
    }
    let i00 = f11 / det;
    let i01 = -f01 / det;
    let i10 = -f10 / det;
    let i11 = f00 / det;
    let identity = (f00 - 1.0).abs() < 0.001
        && (f11 - 1.0).abs() < 0.001
        && f01.abs() < 0.001
        && f10.abs() < 0.001;

    let trail = trail_vector(&fx, velocity);
    let trail_len = trail.0.hypot(trail.1);
    let blur_on = trail_len >= 0.75;
    let blur_r = if fx.shadow { (fx.shadow_blur * scale).round() as usize } else { 0 };
    let sdx = if fx.shadow { (fx.shadow_dx * scale).round() as i32 } else { 0 };
    let sdy = if fx.shadow { (fx.shadow_dy * scale).round() as i32 } else { 0 };
    // Schein: zwei Box-Weichzeichner mit Radius `glow_r` reichen insgesamt `2 * glow_r` weit.
    let glow_on = fx.glow && fx.glow_intensity > 0.0;
    let glow_r = if glow_on { ((fx.glow_radius * fx.size * 0.5).round() as usize).max(1) } else { 0 };
    if !glow_on {
        tint.reset();
    }
    let margin = (blur_r * 2) as i32
        + (glow_r * 2) as i32
        + sdx.abs().max(sdy.abs())
        + if blur_on { trail_len.ceil() as i32 + 1 } else { 0 }
        + 3;

    let cb = (BASE_W / 2) as f32;
    let co = (OUT_W / 2) as f32;
    // Zielrahmen aus den vier verformten Ecken.
    let corners = [
        (minx as f32 - cb, miny as f32 - cb),
        ((maxx + 1) as f32 - cb, miny as f32 - cb),
        (minx as f32 - cb, (maxy + 1) as f32 - cb),
        ((maxx + 1) as f32 - cb, (maxy + 1) as f32 - cb),
    ];
    let (mut x0f, mut y0f, mut x1f, mut y1f) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (cx, cy) in corners {
        let ox = co + f00 * cx + f01 * cy;
        let oy = co + f10 * cx + f11 * cy;
        x0f = x0f.min(ox);
        x1f = x1f.max(ox);
        y0f = y0f.min(oy);
        y1f = y1f.max(oy);
    }
    let rx0 = ((x0f.floor() as i32) - margin).max(0) as usize;
    let ry0 = ((y0f.floor() as i32) - margin).max(0) as usize;
    let rx1 = (((x1f.ceil() as i32) + margin).min(OUT_W as i32)).max(0) as usize;
    let ry1 = (((y1f.ceil() as i32) + margin).min(OUT_H as i32)).max(0) as usize;
    if rx1 <= rx0 || ry1 <= ry0 {
        return EMPTY;
    }
    let rw = rx1 - rx0;
    let rh = ry1 - ry0;

    // Vormultiplizierte Texel des sichtbaren Inhalts (mit 1 Pixel Rand) einmal vorbereiten.
    let tw = maxx - minx + 1 + 2;
    let th = maxy - miny + 1 + 2;
    sc.tex.clear();
    sc.tex.resize(tw * th, [0.0; 4]);
    for y in miny..=maxy {
        for x in minx..=maxx {
            let i = (y * BASE_W + x) * 4;
            let a = base[i + 3] as f32 * (1.0 / 255.0);
            let k = a * (1.0 / 255.0);
            sc.tex[(y - miny + 1) * tw + (x - minx + 1)] =
                [base[i] as f32 * k, base[i + 1] as f32 * k, base[i + 2] as f32 * k, a];
        }
    }
    let tex = &sc.tex;
    let texel = |x: i32, y: i32| -> [f32; 4] {
        let lx = x - minx as i32 + 1;
        let ly = y - miny as i32 + 1;
        if lx < 0 || ly < 0 || lx >= tw as i32 || ly >= th as i32 {
            return [0.0; 4];
        }
        tex[ly as usize * tw + lx as usize]
    };

    // Bereich des Sprites innerhalb des Zielrahmens (nur dort ist etwas zu zeichnen).
    let sbx0 = ((x0f.floor() as i32) - rx0 as i32 - 1).clamp(0, rw as i32) as usize;
    let sbx1 = ((x1f.ceil() as i32) - rx0 as i32 + 1).clamp(0, rw as i32) as usize;
    let sby0 = ((y0f.floor() as i32) - ry0 as i32 - 1).clamp(0, rh as i32) as usize;
    let sby1 = ((y1f.ceil() as i32) - ry0 as i32 + 1).clamp(0, rh as i32) as usize;

    // 1) Sprite (verformt).
    sc.sprite.clear();
    sc.sprite.resize(rw * rh, [0.0; 4]);
    {
        let sprite = &mut sc.sprite;
        for ly in sby0..sby1 {
            let row = &mut sprite[ly * rw..(ly + 1) * rw];
            for lx in sbx0..sbx1 {
                row[lx] = if identity {
                    texel(rx0 as i32 + lx as i32 - 96, ry0 as i32 + ly as i32 - 96)
                } else {
                    let px = (rx0 + lx) as f32 + 0.5 - co;
                    let py = (ry0 + ly) as f32 + 0.5 - co;
                    let u = cb + i00 * px + i01 * py - 0.5;
                    let v = cb + i10 * px + i11 * py - 0.5;
                    let xi = u.floor();
                    let yi = v.floor();
                    let fu = u - xi;
                    let fv = v - yi;
                    let (xi, yi) = (xi as i32, yi as i32);
                    let t00 = texel(xi, yi);
                    let t10 = texel(xi + 1, yi);
                    let t01 = texel(xi, yi + 1);
                    let t11 = texel(xi + 1, yi + 1);
                    let w00 = (1.0 - fu) * (1.0 - fv);
                    let w10 = fu * (1.0 - fv);
                    let w01 = (1.0 - fu) * fv;
                    let w11 = fu * fv;
                    let mut px = [0.0f32; 4];
                    for c in 0..4 {
                        px[c] = t00[c] * w00 + t10[c] * w10 + t01[c] * w01 + t11[c] * w11;
                    }
                    px
                };
            }
        }
    }

    // 2) Bewegungsunschärfe: abgeschwächte Kopien entlang des Weges hinter dem Cursor.
    //    Es werden nur die Zeilen/Spalten des Sprites bewegt (nicht der ganze Rahmen).
    if blur_on {
        let n = ((trail_len / 2.0).ceil() as usize).clamp(3, if fx.lite { 8 } else { 24 });
        sc.acc.clear();
        sc.acc.resize(rw * rh, [0.0; 4]);
        let mut wsum = 0.0f32;
        let (mut min_ox, mut max_ox, mut min_oy, mut max_oy) = (0i32, 0i32, 0i32, 0i32);
        for step in 1..=n {
            let t = step as f32 / n as f32;
            let w = 1.0 - 0.8 * t;
            let ox = (-trail.0 * t).round() as i32;
            let oy = (-trail.1 * t).round() as i32;
            min_ox = min_ox.min(ox);
            max_ox = max_ox.max(ox);
            min_oy = min_oy.min(oy);
            max_oy = max_oy.max(oy);
            wsum += w;
            let sx_start = (sbx0 as i32).max(-ox);
            let sx_end = (sbx1 as i32).min(rw as i32 - ox);
            if sx_end <= sx_start {
                continue;
            }
            for sy in sby0 as i32..sby1 as i32 {
                let ly = sy + oy;
                if ly < 0 || ly >= rh as i32 {
                    continue;
                }
                let src = &sc.sprite[sy as usize * rw + sx_start as usize..sy as usize * rw + sx_end as usize];
                let dst_start = ly as usize * rw + (sx_start + ox) as usize;
                let dst = &mut sc.acc[dst_start..dst_start + src.len()];
                for (d, s) in dst.iter_mut().zip(src.iter()) {
                    d[0] += s[0] * w;
                    d[1] += s[1] * w;
                    d[2] += s[2] * w;
                    d[3] += s[3] * w;
                }
            }
        }
        let kk = 0.85 / wsum;
        let bx0 = (sbx0 as i32 + min_ox).clamp(0, rw as i32) as usize;
        let bx1 = (sbx1 as i32 + max_ox).clamp(0, rw as i32) as usize;
        let by0 = (sby0 as i32 + min_oy).clamp(0, rh as i32) as usize;
        let by1 = (sby1 as i32 + max_oy).clamp(0, rh as i32) as usize;
        for ly in by0..by1 {
            let range = ly * rw + bx0..ly * rw + bx1;
            for (s, a) in sc.sprite[range.clone()].iter_mut().zip(sc.acc[range].iter()) {
                let f = kk * (1.0 - s[3]);
                s[0] += a[0] * f;
                s[1] += a[1] * f;
                s[2] += a[2] * f;
                s[3] += a[3] * f;
            }
        }
    }

    // 2b) Schein: weichgezeichnete Silhouette (inklusive Bewegungsunschärfe), unabhängig vom Schatten.
    //     Der Aufwand hängt nur von der Größe des Bereichs ab, nicht vom Radius.
    if glow_on {
        sc.glow.clear();
        sc.glow.extend(sc.sprite.iter().map(|p| p[3]));
        blur_alpha(&mut sc.glow, &mut sc.half, rw, rh, glow_r, fx.lite);
    }

    // 3) Schatten unter allem.
    if fx.shadow && fx.shadow_opacity > 0.0 {
        sc.shadow.clear();
        sc.shadow.extend(sc.sprite.iter().map(|p| p[3]));
        blur_alpha(&mut sc.shadow, &mut sc.half, rw, rh, blur_r, fx.lite);
        let alpha = &sc.shadow;
        let result = &mut sc.sprite;
        for ly in 0..rh as i32 {
            let sy = ly - sdy;
            if sy < 0 || sy >= rh as i32 {
                continue;
            }
            let lx_start = sdx.max(0);
            let lx_end = (rw as i32 + sdx).min(rw as i32);
            for lx in lx_start..lx_end {
                let sx = lx - sdx;
                let sa = (alpha[sy as usize * rw + sx as usize] * fx.shadow_opacity).min(1.0);
                if sa <= 0.0 {
                    continue;
                }
                let p = &mut result[ly as usize * rw + lx as usize];
                p[3] += sa * (1.0 - p[3]);
            }
        }
    }

    // 3b) Schein unter Cursor und Schatten legen.
    if glow_on {
        let target = glow_rgb(&fx, base, (minx, miny, maxx, maxy));
        let gc = if fx.glow_mode == GlowColor::Cursor {
            tint.follow(target, dt, fx.glow_follow_ms)
        } else {
            tint.reset();
            target
        };
        for (p, &g) in sc.sprite.iter_mut().zip(sc.glow.iter()) {
            if g <= 0.001 {
                continue;
            }
            // Die Silhouette ist nach dem Weichzeichnen dünn; verstärken und weich auslaufen lassen.
            let s = (g * 3.0).min(1.0);
            let a = s * s * (3.0 - 2.0 * s) * fx.glow_intensity;
            let add = a * (1.0 - p[3]);
            if add <= 0.0 {
                continue;
            }
            p[0] += gc[0] * add;
            p[1] += gc[1] * add;
            p[2] += gc[2] * add;
            p[3] += add;
        }
    }

    // 4) Zurück zu nicht-vormultiplizierten Bytes (jeder Pixel des Bereichs wird geschrieben).
    for ly in 0..rh {
        let src = &sc.sprite[ly * rw..(ly + 1) * rw];
        let dst = &mut out[((ry0 + ly) * OUT_W + rx0) * 4..((ry0 + ly) * OUT_W + rx0 + rw) * 4];
        for (p, d) in src.iter().zip(dst.chunks_exact_mut(4)) {
            if p[3] <= 0.002 {
                d.fill(0);
                continue;
            }
            let inv = 255.0 / p[3];
            d[0] = ((p[0] * inv).min(255.0) + 0.5) as u8;
            d[1] = ((p[1] * inv).min(255.0) + 0.5) as u8;
            d[2] = ((p[2] * inv).min(255.0) + 0.5) as u8;
            d[3] = ((p[3] * 255.0).min(255.0) + 0.5) as u8;
        }
    }
    (rx0, ry0, rx1, ry1)
}

// ---------------------------------------------------------------------------------------------
// Klick-Wellen
// ---------------------------------------------------------------------------------------------

/// Mehr gleichzeitige Wellen werden nicht gezeichnet (schnelles Klicken bleibt günstig).
const MAX_RIPPLES: usize = 6;
/// Farbe für die linke bzw. rechte Maustaste (entspricht ACCENT und MINT der Oberfläche).
const RIPPLE_LEFT: [u8; 3] = [112, 120, 255];
const RIPPLE_RIGHT: [u8; 3] = [64, 214, 168];

#[derive(Clone, Copy, Debug)]
struct Ripple {
    /// Bildschirmposition des Klicks.
    x: i32,
    y: i32,
    /// Sekunden seit dem Klick.
    age: f32,
    right: bool,
    /// Cursorfarbe im Moment des Klicks (nur für `RippleColor::Cursor`); die Welle behält sie,
    /// auch wenn der Cursor danach weitermorpht.
    tint: Option<[u8; 3]>,
}

/// Rechtsklick-Variante der Cursorfarbe: helle Farben werden abgedunkelt, dunkle aufgehellt.
fn right_click_shade(c: [u8; 3]) -> [u8; 3] {
    let lum = (0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32) / 255.0;
    let shade = |v: u8| -> u8 {
        let v = v as f32;
        let out = if lum > 0.5 { v * 0.6 } else { v + (255.0 - v) * 0.45 };
        out.round().clamp(0.0, 255.0) as u8
    };
    [shade(c[0]), shade(c[1]), shade(c[2])]
}

/// Farbe einer Welle. `tint` ist die beim Klick gemerkte Cursorfarbe (ohne sie: Akzentfarbe).
pub fn ripple_rgb(fx: &Fx, right: bool, tint: Option<[u8; 3]>) -> [u8; 3] {
    match fx.ripple_color {
        RippleColor::Classic => {
            if right { RIPPLE_RIGHT } else { RIPPLE_LEFT }
        }
        RippleColor::Custom => {
            if right { fx.ripple_right } else { fx.ripple_left }
        }
        RippleColor::Cursor => {
            let base = tint.unwrap_or(GLOW_ACCENT);
            if right { right_click_shade(base) } else { base }
        }
    }
}

/// Aktive Klick-Wellen. Eine Welle bleibt am Ort des Klicks, auch wenn die Maus weiterwandert;
/// `draw` rechnet sie dafür relativ zur aktuellen Mausposition um.
#[derive(Default, Debug)]
pub struct Ripples {
    items: Vec<Ripple>,
}

impl Ripples {
    #[cfg(test)]
    pub fn spawn(&mut self, x: i32, y: i32, right: bool) {
        self.spawn_tinted(x, y, right, None);
    }

    /// Wie `spawn`, merkt sich aber die Cursorfarbe dieses Moments (für `RippleColor::Cursor`).
    pub fn spawn_tinted(&mut self, x: i32, y: i32, right: bool, tint: Option<[u8; 3]>) {
        if self.items.len() >= MAX_RIPPLES {
            self.items.remove(0);
        }
        self.items.push(Ripple { x, y, age: 0.0, right, tint });
    }

    /// Lässt die Zeit vergehen und entfernt abgelaufene Wellen.
    pub fn step(&mut self, dt: f32, fx: &Fx) {
        let life = fx.clamped().ripple_ms / 1000.0;
        for r in &mut self.items {
            r.age += dt.clamp(0.0, 0.1);
        }
        self.items.retain(|r| r.age < life);
    }

    pub fn active(&self) -> bool {
        !self.items.is_empty()
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// Zeichnet alle Wellen *unter* den vorhandenen Inhalt von `out` (nicht-vormultipliziertes
    /// RGBA). `cursor` ist die aktuelle Mausposition (= Mitte des Overlays). Gibt den
    /// berührten Bereich zurück (leer, wenn nichts gezeichnet wurde).
    pub fn draw_under(&self, out: &mut [u8], fx: &Fx, cursor: (i32, i32)) -> Region {
        let none: Region = (0, 0, 0, 0);
        if self.items.is_empty() || out.len() != OUT_W * OUT_H * 4 {
            return none;
        }
        let fx = fx.clamped();
        let life = fx.ripple_ms / 1000.0;
        let mut touched = none;
        for r in &self.items {
            let p = (r.age / life).clamp(0.0, 1.0);
            let color = ripple_rgb(&fx, r.right, r.tint);
            let cx = (OUT_W / 2) as f32 + (r.x - cursor.0) as f32;
            let cy = (OUT_H / 2) as f32 + (r.y - cursor.1) as f32;
            // Hauptring und ein zweiter, kleinerer, leicht verzögerter Ring.
            for (delay, scale, strength) in [(0.0f32, 1.0f32, 1.0f32), (0.18, 0.62, 0.55)] {
                if fx.lite && delay > 0.0 {
                    continue; // Sparmodus: nur der Hauptring
                }
                let q = ((p - delay) / (1.0 - delay)).clamp(0.0, 1.0);
                if q <= 0.0 || q >= 1.0 {
                    continue;
                }
                let ease = 1.0 - (1.0 - q) * (1.0 - q) * (1.0 - q);
                let radius = 3.0 + (fx.ripple_radius * scale - 3.0) * ease;
                let thickness = 1.2 + 2.6 * (1.0 - q);
                let fade = (1.0 - q).powf(1.6);
                let alpha = fx.ripple_opacity * strength * fade;
                if alpha < 0.004 {
                    continue;
                }
                // Weicher Schein knapp innerhalb des Rings (Sparmodus: nur der Ring).
                let halo_width = if fx.lite { 0.0 } else { (radius * 0.5).min(12.0) };
                let reach = radius + thickness * 0.5 + 1.5;
                let x0 = ((cx - reach).floor().max(0.0)) as usize;
                let y0 = ((cy - reach).floor().max(0.0)) as usize;
                let x1 = (((cx + reach).ceil()).min(OUT_W as f32)).max(0.0) as usize;
                let y1 = (((cy + reach).ceil()).min(OUT_H as f32)).max(0.0) as usize;
                if x1 <= x0 || y1 <= y0 {
                    continue;
                }
                for y in y0..y1 {
                    for x in x0..x1 {
                        let dx = x as f32 + 0.5 - cx;
                        let dy = y as f32 + 0.5 - cy;
                        let d = (dx * dx + dy * dy).sqrt();
                        // Kantenglättung: voll innerhalb der halben Dicke, 1 px Auslauf.
                        let ring = (thickness * 0.5 + 0.5 - (d - radius).abs()).clamp(0.0, 1.0);
                        let halo = if d < radius && halo_width > 0.0 {
                            let k = 1.0 - (radius - d) / halo_width;
                            if k > 0.0 { k * k * 0.32 } else { 0.0 }
                        } else {
                            0.0
                        };
                        let cover = ring.max(halo);
                        if cover <= 0.0 {
                            continue;
                        }
                        let a_src = (cover * alpha).clamp(0.0, 1.0);
                        let i = (y * OUT_W + x) * 4;
                        let a_dst = out[i + 3] as f32 / 255.0;
                        // „dst over src“ für nicht-vormultipliziertes RGBA.
                        let a_out = a_dst + a_src * (1.0 - a_dst);
                        if a_out <= 0.0 {
                            continue;
                        }
                        for c in 0..3 {
                            let cd = out[i + c] as f32;
                            let cs = color[c] as f32;
                            let v = (cd * a_dst + cs * a_src * (1.0 - a_dst)) / a_out;
                            out[i + c] = v.round().clamp(0.0, 255.0) as u8;
                        }
                        out[i + 3] = (a_out * 255.0).round().clamp(0.0, 255.0) as u8;
                    }
                }
                touched = region_union(touched, (x0, y0, x1, y1));
            }
        }
        touched
    }
}

// ---------------------------------------------------------------------------------------------
// Funken-Schweif
// ---------------------------------------------------------------------------------------------

/// So viele Funken sind höchstens gleichzeitig sichtbar (Sparmodus: weniger).
const MAX_SPARKS: usize = 160;
const MAX_SPARKS_LITE: usize = 70;
/// Pro Bild entstehen höchstens so viele neue Funken (verhindert Schübe nach Hängern).
const MAX_SPARKS_PER_FRAME: usize = 8;
/// Unter dieser Mausgeschwindigkeit (Pixel pro Sekunde) entstehen keine Funken.
pub const SPARK_MIN_SPEED: f32 = 350.0;
/// Ab dieser Geschwindigkeit ist die Dichte voll ausgeschöpft.
const SPARK_FULL_SPEED: f32 = 1800.0;
/// Funken, die weiter als dieser Wert vom Bild entfernt sind, werden zum Rand hin ausgeblendet.
const SPARK_EDGE_FADE: f32 = 40.0;

fn smooth01(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Farbton (0–1), Sättigung und Helligkeit → sRGB.
fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let h6 = h.rem_euclid(1.0) * 6.0;
    let i = h6.floor();
    let f = h6 - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    let (r, g, b) = match (i as i32) % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    let to_u8 = |c: f32| (c * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
    [to_u8(r), to_u8(g), to_u8(b)]
}

/// Hauptfarbe des Cursors als sRGB (z. B. für Funken in „Cursorfarbe“). Leere Bilder ergeben
/// die Akzentfarbe.
pub fn cursor_color(base: &[u8]) -> [u8; 3] {
    if base.len() != BASE_W * BASE_H * 4 {
        return GLOW_ACCENT;
    }
    let (mut minx, mut miny, mut maxx, mut maxy) = (BASE_W, BASE_H, 0usize, 0usize);
    let mut any = false;
    for y in 0..BASE_H {
        for x in 0..BASE_W {
            if base[(y * BASE_W + x) * 4 + 3] != 0 {
                minx = minx.min(x);
                maxx = maxx.max(x);
                miny = miny.min(y);
                maxy = maxy.max(y);
                any = true;
            }
        }
    }
    if !any {
        return GLOW_ACCENT;
    }
    let c = dominant_color(base, (minx, miny, maxx, maxy));
    let to_u8 = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
    [to_u8(c[0]), to_u8(c[1]), to_u8(c[2])]
}

#[derive(Clone, Copy, Debug)]
struct Spark {
    /// Bildschirmposition in Pixeln (Bruchteile erlaubt).
    x: f32,
    y: f32,
    /// Geschwindigkeit in Pixeln pro Sekunde.
    vx: f32,
    vy: f32,
    /// Sekunden seit dem Entstehen und Gesamtlebensdauer.
    age: f32,
    life: f32,
    /// Radius in Pixeln beim Entstehen.
    size: f32,
    rot: f32,
    spin: f32,
    /// Phase des Funkelns.
    phase: f32,
    star: bool,
    color: [u8; 3],
}

/// Funken, die der Cursor bei schneller Bewegung hinterlässt. Sie entstehen entlang des
/// zurückgelegten Weges, treiben leicht auseinander und sinken, verblassen und bleiben dabei am
/// Ort (wie die Klick-Wellen rechnet `draw_under` sie relativ zur aktuellen Maus um). Die
/// Overlay-Fläche ist 384×384 groß: Funken, die weiter als etwa 190 Pixel wegtreiben, blenden
/// zum Rand hin aus, der Schweif hat also eine begrenzte Länge.
#[derive(Debug)]
pub struct Sparks {
    items: Vec<Spark>,
    last: Option<(f32, f32)>,
    /// Bruchteil eines noch nicht entstandenen Funkens.
    carry: f32,
    seed: u32,
    /// Laufzeit in Sekunden (für den wandernden Regenbogen).
    clock: f32,
}

impl Default for Sparks {
    fn default() -> Self {
        Self { items: Vec::new(), last: None, carry: 0.0, seed: 0x9E37_79B9, clock: 0.0 }
    }
}

impl Sparks {
    /// Zufallszahl in [0, 1) (xorshift32, deterministisch).
    fn rand(&mut self) -> f32 {
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.seed = x;
        (x >> 8) as f32 / 16_777_216.0
    }

    /// Wahr, wenn bei dieser Mausgeschwindigkeit neue Funken entstehen würden.
    pub fn would_spawn(velocity: (f32, f32)) -> bool {
        velocity.0.hypot(velocity.1) >= SPARK_MIN_SPEED
    }

    pub fn active(&self) -> bool {
        !self.items.is_empty()
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.last = None;
        self.carry = 0.0;
    }

    fn pick_color(&mut self, fx: &Fx, cursor_rgb: Option<[u8; 3]>) -> [u8; 3] {
        match fx.spark_color {
            SparkColor::Accent => GLOW_ACCENT,
            SparkColor::Custom => fx.spark_custom,
            SparkColor::Cursor => cursor_rgb.unwrap_or(GLOW_ACCENT),
            SparkColor::Rainbow => {
                let jitter = self.rand() * 0.08;
                hsv_to_rgb(self.clock * 0.4 + jitter, 0.65, 1.0)
            }
        }
    }

    /// Lässt `dt` Sekunden vergehen, bewegt und entfernt Funken und lässt bei schneller Bewegung
    /// neue entlang des Weges seit dem letzten Aufruf entstehen. `pos` ist die Mausposition,
    /// `velocity` die geglättete Mausgeschwindigkeit, `cursor_rgb` die Cursorfarbe (nur für
    /// `SparkColor::Cursor` nötig).
    pub fn step(
        &mut self,
        dt: f32,
        fx: &Fx,
        pos: (i32, i32),
        velocity: (f32, f32),
        cursor_rgb: Option<[u8; 3]>,
    ) {
        let fx = fx.clamped();
        let dt = dt.clamp(0.0, 0.1);
        self.clock += dt;

        // Bewegen und altern: sanftes Abbremsen und leichtes Sinken.
        let drag = (-2.2 * dt).exp();
        for s in &mut self.items {
            s.age += dt;
            s.vx *= drag;
            s.vy = s.vy * drag + 90.0 * dt;
            s.x += s.vx * dt;
            s.y += s.vy * dt;
            s.rot += s.spin * dt;
        }
        self.items.retain(|s| s.age < s.life);

        // Neue Funken entlang des zurückgelegten Weges.
        let (px, py) = (pos.0 as f32, pos.1 as f32);
        let previous = self.last.replace((px, py));
        let speed = velocity.0.hypot(velocity.1);
        let Some((lx, ly)) = previous else {
            return;
        };
        if speed < SPARK_MIN_SPEED {
            self.carry = 0.0;
            return;
        }
        let dist = (px - lx).hypot(py - ly);
        // Kein Weg (Maus steht) oder ein Sprung (z. B. Bildschirmwechsel): nichts erzeugen.
        if dist < 0.5 || dist > 600.0 {
            return;
        }
        let weight = smooth01((speed - SPARK_MIN_SPEED) / (SPARK_FULL_SPEED - SPARK_MIN_SPEED));
        self.carry += dist * fx.spark_amount * 0.09 * (0.25 + 0.75 * weight);
        let wanted = self.carry.floor();
        self.carry -= wanted;
        let cap = if fx.lite { MAX_SPARKS_LITE } else { MAX_SPARKS };
        let count = (wanted as usize)
            .min(MAX_SPARKS_PER_FRAME)
            .min(cap.saturating_sub(self.items.len()));
        let (dir_x, dir_y) = ((px - lx) / dist, (py - ly) / dist);
        for _ in 0..count {
            let t = self.rand();
            let x = lx + (px - lx) * t + (self.rand() - 0.5) * 6.0;
            let y = ly + (py - ly) * t + (self.rand() - 0.5) * 6.0;
            let angle = self.rand() * std::f32::consts::TAU;
            let burst = 25.0 + self.rand() * 70.0;
            let back = 20.0 + self.rand() * 60.0;
            let star = match fx.spark_style {
                SparkStyle::Dots => false,
                SparkStyle::Stars => true,
                SparkStyle::Mixed => self.rand() < 0.4,
            };
            let mut size = (1.4 + 1.8 * self.rand()) * fx.spark_size;
            if star {
                size *= 1.5;
            }
            let life = fx.spark_ms / 1000.0 * (0.6 + 0.4 * self.rand());
            let spin = (self.rand() - 0.5) * 4.0;
            let rot = self.rand() * std::f32::consts::TAU;
            let phase = self.rand() * std::f32::consts::TAU;
            let color = self.pick_color(&fx, cursor_rgb);
            self.items.push(Spark {
                x,
                y,
                vx: angle.cos() * burst - dir_x * back,
                vy: angle.sin() * burst - dir_y * back,
                age: 0.0,
                life: life.max(0.05),
                size,
                rot,
                spin,
                phase,
                star,
                color,
            });
        }
    }

    /// Zeichnet alle Funken *unter* den vorhandenen Inhalt von `out` (nicht-vormultipliziertes
    /// RGBA). `cursor` ist die aktuelle Mausposition (= Mitte des Overlays). Gibt den berührten
    /// Bereich zurück (leer, wenn nichts gezeichnet wurde).
    pub fn draw_under(&self, out: &mut [u8], fx: &Fx, cursor: (i32, i32)) -> Region {
        let none: Region = (0, 0, 0, 0);
        if self.items.is_empty() || out.len() != OUT_W * OUT_H * 4 {
            return none;
        }
        let fx = fx.clamped();
        let half_w = (OUT_W / 2) as f32;
        let half_h = (OUT_H / 2) as f32;
        let mut touched = none;
        for s in &self.items {
            let p = (s.age / s.life).clamp(0.0, 1.0);
            let cx = half_w + (s.x - cursor.0 as f32);
            let cy = half_h + (s.y - cursor.1 as f32);
            // Zum Rand der Overlay-Fläche hin ausblenden, damit nichts hart abgeschnitten wird.
            let margin = half_w - (cx - half_w).abs().max((cy - half_h).abs());
            let edge = smooth01(margin / SPARK_EDGE_FADE);
            if edge <= 0.0 {
                continue;
            }
            // Weich einblenden, dann ausklingen; leichtes Funkeln.
            let fade_in = (p / 0.08).min(1.0);
            let fade = fade_in * (1.0 - p).powf(1.3) * edge;
            let twinkle = 0.78 + 0.22 * (s.phase + s.age * 18.0).sin();
            let alpha = (fade * twinkle).clamp(0.0, 1.0);
            if alpha < 0.01 {
                continue;
            }
            let radius = (s.size * (1.0 - 0.45 * p)).max(0.8);
            let reach = radius * 2.4 + 1.0;
            let x0 = ((cx - reach).floor().max(0.0)) as usize;
            let y0 = ((cy - reach).floor().max(0.0)) as usize;
            let x1 = (((cx + reach).ceil()).min(OUT_W as f32)).max(0.0) as usize;
            let y1 = (((cy + reach).ceil()).min(OUT_H as f32)).max(0.0) as usize;
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            let (rot_sin, rot_cos) = s.rot.sin_cos();
            let arm = radius * 2.2;
            for y in y0..y1 {
                for x in x0..x1 {
                    let dx = x as f32 + 0.5 - cx;
                    let dy = y as f32 + 0.5 - cy;
                    let d = (dx * dx + dy * dy).sqrt();
                    if d >= reach {
                        continue;
                    }
                    // `cover`: Deckung 0–1, `hot`: wie weit die Mitte Richtung Weiß aufhellt.
                    let (cover, hot) = if s.star {
                        // Vierzackiger Stern (Astroide), um `rot` gedreht.
                        let u = (dx * rot_cos + dy * rot_sin).abs() / arm;
                        let v = (-dx * rot_sin + dy * rot_cos).abs() / arm;
                        let q = u.sqrt() + v.sqrt();
                        let body = ((1.0 - q) * 2.2).clamp(0.0, 1.0);
                        let glow = if fx.lite {
                            0.0
                        } else {
                            let g = (1.0 - d / (radius * 1.6)).max(0.0);
                            g * g * 0.5
                        };
                        (body.max(glow), (1.0 - q).clamp(0.0, 1.0) * 0.6)
                    } else {
                        let core = (radius - d + 0.5).clamp(0.0, 1.0);
                        let halo = if fx.lite {
                            0.0
                        } else {
                            let h = (1.0 - d / (radius * 2.4)).max(0.0);
                            h * h * 0.55
                        };
                        (core.max(halo), core * 0.65)
                    };
                    if cover <= 0.0 {
                        continue;
                    }
                    let a_src = (cover * alpha).clamp(0.0, 1.0);
                    let i = (y * OUT_W + x) * 4;
                    let a_dst = out[i + 3] as f32 / 255.0;
                    // „dst over src“ für nicht-vormultipliziertes RGBA.
                    let a_out = a_dst + a_src * (1.0 - a_dst);
                    if a_out <= 0.0 {
                        continue;
                    }
                    for c in 0..3 {
                        let base = s.color[c] as f32;
                        let cs = base + (255.0 - base) * hot;
                        let cd = out[i + c] as f32;
                        let v = (cd * a_dst + cs * a_src * (1.0 - a_dst)) / a_out;
                        out[i + c] = v.round().clamp(0.0, 255.0) as u8;
                    }
                    out[i + 3] = (a_out * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
            touched = region_union(touched, (x0, y0, x1, y1));
        }
        touched
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arrow() -> Vec<u8> {
        let mut b = vec![0u8; BASE_W * BASE_H * 4];
        for y in 0..24 {
            for x in 0..=(y / 2) {
                let i = ((96 + y) * BASE_W + 96 + x) * 4;
                b[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
        b
    }

    fn count(img: &[u8]) -> usize {
        img.chunks_exact(4).filter(|p| p[3] > 0).count()
    }

    #[test]
    fn identity_keeps_shape() {
        let b = arrow();
        let o = compose(&b, &Fx::default(), (0.0, 0.0));
        assert_eq!(count(&o), count(&b));
        // Hotspot (96,96) -> (192,192)
        assert_eq!(o[(192 * OUT_W + 192) * 4 + 3], 255);
    }

    #[test]
    fn scaling_grows() {
        let b = arrow();
        let mut fx = Fx::default();
        fx.size = 2.0;
        let o = compose(&b, &fx, (0.0, 0.0));
        let ratio = count(&o) as f32 / count(&b) as f32;
        assert!(ratio > 3.4 && ratio < 6.0, "ratio {ratio}");
        fx.size = 0.5;
        let o = compose(&b, &fx, (0.0, 0.0));
        assert!(count(&o) < count(&b));
    }

    #[test]
    fn shadow_adds_pixels_below_right() {
        let b = arrow();
        let mut fx = Fx::default();
        fx.shadow = true;
        let o = compose(&b, &fx, (0.0, 0.0));
        assert!(count(&o) > count(&b));
    }

    #[test]
    fn motion_blur_needs_speed() {
        let b = arrow();
        let mut fx = Fx::default();
        fx.motion_blur = true;
        let still = compose(&b, &fx, (0.0, 0.0));
        let fast = compose(&b, &fx, (1500.0, 0.0));
        assert_eq!(count(&still), count(&b));
        assert!(count(&fast) > count(&b));
        assert!(blur_visible(&fx, (1500.0, 0.0)));
        assert!(!blur_visible(&fx, (5.0, 0.0)));
    }

    #[test]
    fn all_effects_at_max_do_not_panic() {
        let b = arrow();
        let fx = Fx {
            size: SIZE_MAX,
            shadow: true,
            shadow_opacity: 1.0,
            shadow_blur: 12.0,
            shadow_dx: 12.0,
            shadow_dy: -12.0,
            motion_blur: true,
            blur_ms: 100.0,
            ripple: true,
            ripple_radius: RIPPLE_RADIUS_MAX,
            ripple_ms: 1500.0,
            ripple_opacity: 1.0,
            ripple_color: RippleColor::Custom,
            ripple_left: [255, 0, 128],
            ripple_right: [0, 255, 40],
            sparks: true,
            spark_style: SparkStyle::Mixed,
            spark_color: SparkColor::Rainbow,
            spark_custom: [255, 0, 128],
            spark_amount: 1.0,
            spark_ms: SPARK_MS_MAX,
            spark_size: SPARK_SIZE_MAX,
            glow: true,
            glow_mode: GlowColor::Cursor,
            glow_radius: GLOW_RADIUS_MAX,
            glow_intensity: 1.0,
            glow_color: [255, 0, 128],
            glow_follow_ms: GLOW_FOLLOW_MS_MAX,
            ease: Ease::Gentle,
            comfort: Comfort::default(),
            lite: false,
        };
        let o = compose(&b, &fx, (-9000.0, 4000.0));
        assert!(count(&o) > 0);
        let empty = compose(&vec![0u8; BASE_W * BASE_H * 4], &fx, (1.0, 1.0));
        assert_eq!(count(&empty), 0);
    }

    #[test]
    fn physics_follows_and_settles() {
        let p = Physics::default();
        let mut st = PhysState::default();
        for _ in 0..60 {
            st.step(&p, (2500.0, 0.0), false, 1.0 / 120.0);
        }
        let moving = st.transform();
        assert!(moving.rot > 0.02 && moving.stretch > 0.01, "{moving:?}");
        for _ in 0..600 {
            st.step(&p, (0.0, 0.0), false, 1.0 / 120.0);
        }
        let rest = st.transform();
        assert!(!rest.differs(&Xf::default()), "{rest:?}");
    }

    #[test]
    fn physics_is_stable_for_all_presets() {
        for (_, p) in PHYSICS_PRESETS {
            let mut st = PhysState::default();
            for i in 0..2000 {
                let v = if i % 200 < 100 { 9000.0 } else { -9000.0 };
                st.step(&p, (v, v * 0.3), i % 300 < 20, 1.0 / 60.0);
                let x = st.transform();
                assert!(x.rot.abs() < 1.0 && x.stretch.abs() < 1.0 && x.scale > 0.5 && x.scale < 1.5, "{x:?}");
            }
        }
    }

    #[test]
    fn physics_extreme_settings_stay_stable() {
        let extreme = Physics {
            enabled: true,
            tilt: 35.0,
            stretch: 0.6,
            stiffness: 600.0,
            damping: 0.05,
            click_squash: 0.3,
            sensitivity: 3.0,
            deadzone: 0.0,
            vertical_tilt: 1.0,
            dir_follow: 1.0,
            click_speed: 4.0,
            click_bounce: 0.1,
            tilt_invert: true,
        };
        for dt in [1.0 / 30.0, 1.0 / 144.0, 1.0 / 240.0] {
            let mut st = PhysState::default();
            for i in 0..3000 {
                let v = if i % 150 < 75 { 12000.0 } else { -12000.0 };
                st.step(&extreme, (v, -v * 0.5), i % 200 < 30, dt);
                let x = st.transform();
                assert!(x.rot.is_finite() && x.stretch.is_finite() && x.scale.is_finite(), "{x:?}");
                assert!(x.scale > 0.3 && x.scale < 1.7 && x.stretch > -0.5 && x.stretch < 1.5, "{x:?}");
            }
        }
    }

    #[test]
    fn deadzone_keeps_cursor_calm_and_invert_flips_tilt() {
        let calm = Physics { deadzone: 400.0, ..PHYS_BASE };
        let mut st = PhysState::default();
        for _ in 0..300 {
            st.step(&calm, (300.0, 0.0), false, 1.0 / 120.0);
        }
        let x = st.transform();
        assert!(x.rot.abs() < 1e-4 && x.stretch.abs() < 1e-4, "{x:?}");

        let normal = Physics { tilt: 20.0, ..PHYS_BASE };
        let inverted = Physics { tilt_invert: true, ..normal };
        let (mut a, mut b) = (PhysState::default(), PhysState::default());
        for _ in 0..300 {
            a.step(&normal, (2000.0, 0.0), false, 1.0 / 120.0);
            b.step(&inverted, (2000.0, 0.0), false, 1.0 / 120.0);
        }
        assert!(a.transform().rot > 0.05);
        assert!((a.transform().rot + b.transform().rot).abs() < 1e-3);
    }

    #[test]
    fn sensitivity_scales_reaction() {
        let low = Physics { sensitivity: 0.5, ..PHYS_BASE };
        let high = Physics { sensitivity: 2.0, ..PHYS_BASE };
        let (mut a, mut b) = (PhysState::default(), PhysState::default());
        for _ in 0..300 {
            a.step(&low, (1500.0, 0.0), false, 1.0 / 120.0);
            b.step(&high, (1500.0, 0.0), false, 1.0 / 120.0);
        }
        assert!(b.transform().stretch > a.transform().stretch * 2.0);
    }

    #[test]
    fn hotspot_stays_put_under_rotation() {
        let b = arrow();
        let xf = Xf { rot: 0.5, stretch: 0.2, dir: 0.7, scale: 0.9, ..Xf::default() };
        let o = compose_with(&b, &Fx::default(), (0.0, 0.0), &xf);
        // Spitze des Pfeils liegt im Hotspot-Pixel (192,192) bzw. direkt daneben.
        let near: u32 = (190..=194)
            .flat_map(|y| (190..=194).map(move |x| (x, y)))
            .map(|(x, y)| o[(y * OUT_W + x) * 4 + 3] as u32)
            .sum();
        assert!(near > 0);
        assert!(count(&o) > 0);
    }

    #[test]
    fn region_clear_and_reuse() {
        let b = arrow();
        let mut buf = vec![0u8; OUT_W * OUT_H * 4];
        let r1 = compose_into(&mut buf, &b, &Fx::default(), (0.0, 0.0), &Xf::default());
        let first = count(&buf);
        clear_region(&mut buf, r1);
        assert_eq!(count(&buf), 0);
        let xf = Xf { rot: 0.3, ..Xf::default() };
        let r2 = compose_into(&mut buf, &b, &Fx::default(), (0.0, 0.0), &xf);
        let u = region_union(r1, r2);
        assert!(u.2 >= r1.2 && u.2 >= r2.2);
        assert!(count(&buf) > 0 && first > 0);
    }

    #[test]
    fn ripple_draws_ring_and_expires() {
        let fx = Fx::default();
        let mut r = Ripples::default();
        assert!(!r.active());
        let mut buf = vec![0u8; OUT_W * OUT_H * 4];
        assert_eq!(r.draw_under(&mut buf, &fx, (500, 500)), (0, 0, 0, 0));
        r.spawn(500, 500, false);
        r.step(0.1, &fx);
        let region = r.draw_under(&mut buf, &fx, (500, 500));
        assert!(region.2 > region.0 && region.3 > region.1);
        assert!(count(&buf) > 0);
        // Mitte bleibt frei: nur ein Ring, keine gefüllte Scheibe.
        let mid = ((OUT_H / 2) * OUT_W + OUT_W / 2) * 4 + 3;
        assert_eq!(buf[mid], 0);
        // Einzelschritte sind auf 0,1 s begrenzt; nach ~0,5 s ist die Welle abgelaufen.
        for _ in 0..6 {
            r.step(0.1, &fx);
        }
        assert!(!r.active());
    }


    #[test]
    fn ripple_colors_follow_the_selected_mode() {
        let classic = Fx::default();
        assert_eq!(classic.ripple_color, RippleColor::Classic);
        assert_eq!(ripple_rgb(&classic, false, None), RIPPLE_LEFT);
        assert_eq!(ripple_rgb(&classic, true, Some([1, 2, 3])), RIPPLE_RIGHT);
        let custom = Fx {
            ripple_color: RippleColor::Custom,
            ripple_left: [10, 20, 30],
            ripple_right: [200, 100, 50],
            ..Fx::default()
        };
        assert_eq!(ripple_rgb(&custom, false, Some([1, 2, 3])), [10, 20, 30]);
        assert_eq!(ripple_rgb(&custom, true, None), [200, 100, 50]);
        let adaptive = Fx { ripple_color: RippleColor::Cursor, ..Fx::default() };
        assert_eq!(ripple_rgb(&adaptive, false, Some([200, 40, 40])), [200, 40, 40]);
        // Rechtsklick: helle Farbe wird dunkler, dunkle heller – und immer anders als links.
        let light = ripple_rgb(&adaptive, true, Some([240, 240, 240]));
        assert!(light[0] < 240 && light[1] < 240 && light[2] < 240);
        let dark = ripple_rgb(&adaptive, true, Some([20, 20, 60]));
        assert!(dark[0] > 20 && dark[2] > 60);
        // Ohne gemerkte Cursorfarbe: Akzentfarbe.
        assert_eq!(ripple_rgb(&adaptive, false, None), GLOW_ACCENT);
        for mode in RippleColor::ALL {
            assert_eq!(RippleColor::from_index(mode.index()), mode);
        }
        assert_eq!(RippleColor::from_index(200), RippleColor::Classic);
    }

    #[test]
    fn ripple_is_drawn_in_the_chosen_color() {
        let fx = Fx {
            ripple_color: RippleColor::Custom,
            ripple_left: [250, 10, 20],
            ripple_right: [10, 250, 20],
            ..Fx::default()
        };
        for (right, want) in [(false, [250u8, 10, 20]), (true, [10u8, 250, 20])] {
            let mut r = Ripples::default();
            r.spawn(500, 500, right);
            r.step(0.05, &fx);
            let mut buf = vec![0u8; OUT_W * OUT_H * 4];
            r.draw_under(&mut buf, &fx, (500, 500));
            // Das deckendste Pixel (Ring) hat auf leerem Grund genau die gewählte Farbe.
            let best = (0..OUT_W * OUT_H).max_by_key(|i| buf[i * 4 + 3]).unwrap();
            assert!(buf[best * 4 + 3] > 40);
            for c in 0..3 {
                assert!((buf[best * 4 + c] as i32 - want[c] as i32).abs() <= 1, "{:?}", &buf[best * 4..best * 4 + 4]);
            }
        }
        // Gemerkte Cursorfarbe bleibt, auch wenn sich der Modus-Wert danach nicht ändert.
        let adaptive = Fx { ripple_color: RippleColor::Cursor, ..Fx::default() };
        let mut r = Ripples::default();
        r.spawn_tinted(500, 500, false, Some([30, 200, 90]));
        r.step(0.05, &adaptive);
        let mut buf = vec![0u8; OUT_W * OUT_H * 4];
        r.draw_under(&mut buf, &adaptive, (500, 500));
        let best = (0..OUT_W * OUT_H).max_by_key(|i| buf[i * 4 + 3]).unwrap();
        assert!((buf[best * 4] as i32 - 30).abs() <= 1 && (buf[best * 4 + 1] as i32 - 200).abs() <= 1);
    }

    #[test]
    fn ripple_has_a_soft_inner_glow_weaker_than_the_ring() {
        let fx = Fx::default();
        let mut r = Ripples::default();
        r.spawn(500, 500, false);
        r.step(0.1, &fx);
        r.step(0.1, &fx);
        let mut buf = vec![0u8; OUT_W * OUT_H * 4];
        r.draw_under(&mut buf, &fx, (500, 500));
        let row = (OUT_H / 2) * OUT_W;
        let alpha_at = |dx: usize| buf[(row + OUT_W / 2 + dx) * 4 + 3];
        // Hauptring bei ca. 40 px; 4 px weiter innen nur der Schein.
        let ring = (38..=42).map(alpha_at).max().unwrap();
        let glow = alpha_at(36);
        assert!(glow > 0, "Schein fehlt");
        assert!(glow < ring, "Schein {glow} nicht schwächer als Ring {ring}");
        // Sparmodus: kein Schein.
        let lite = Fx { lite: true, ..Fx::default() };
        let mut buf2 = vec![0u8; OUT_W * OUT_H * 4];
        r.draw_under(&mut buf2, &lite, (500, 500));
        assert_eq!(buf2[(row + OUT_W / 2 + 36) * 4 + 3], 0);
    }

    #[test]
    fn ripple_stays_at_click_position_when_mouse_moves() {
        let fx = Fx::default();
        let mut r = Ripples::default();
        r.spawn(1000, 600, true);
        r.step(0.15, &fx);
        let mut a = vec![0u8; OUT_W * OUT_H * 4];
        let mut b = vec![0u8; OUT_W * OUT_H * 4];
        r.draw_under(&mut a, &fx, (1000, 600));
        r.draw_under(&mut b, &fx, (1030, 600));
        // 30 px nach rechts bewegt -> Welle liegt 30 px weiter links im Overlay.
        let centroid = |buf: &[u8]| {
            let (mut sx, mut n) = (0.0f64, 0.0f64);
            for y in 0..OUT_H {
                for x in 0..OUT_W {
                    let w = buf[(y * OUT_W + x) * 4 + 3] as f64;
                    sx += x as f64 * w;
                    n += w;
                }
            }
            sx / n
        };
        let shift = centroid(&a) - centroid(&b);
        assert!((shift - 30.0).abs() < 1.0, "shift = {shift}");
    }

    #[test]
    fn ripple_goes_under_cursor_pixels_and_stays_bounded() {
        let fx = Fx { ripple_radius: RIPPLE_RADIUS_MAX, ..Fx::default() };
        let mut r = Ripples::default();
        for i in 0..20 {
            r.spawn(i * 7, 0, i % 2 == 0);
        }
        assert!(r.items.len() <= MAX_RIPPLES);
        let mut buf = vec![0u8; OUT_W * OUT_H * 4];
        // Deckender Pixel bleibt unverändert, auch wenn eine Welle darüber läuft.
        let i = ((OUT_H / 2) * OUT_W + OUT_W / 2) * 4;
        buf[i..i + 4].copy_from_slice(&[10, 20, 30, 255]);
        r.step(0.1, &fx);
        r.draw_under(&mut buf, &fx, (0, 0));
        assert_eq!(&buf[i..i + 4], &[10, 20, 30, 255]);
        // Extreme Werte dürfen nicht abstürzen (Welle weit außerhalb des Overlays).
        let mut far = Ripples::default();
        far.spawn(-100000, 100000, false);
        far.step(0.2, &fx);
        assert_eq!(far.draw_under(&mut buf, &fx, (0, 0)), (0, 0, 0, 0));
    }

    #[test]
    fn fx_ripple_values_are_clamped() {
        let fx = Fx { ripple_radius: 999.0, ripple_ms: 1.0, ripple_opacity: 9.0, ..Fx::default() }.clamped();
        assert_eq!(fx.ripple_radius, RIPPLE_RADIUS_MAX);
        assert_eq!(fx.ripple_ms, 150.0);
        assert_eq!(fx.ripple_opacity, 1.0);
    }

    fn alpha_at(img: &[u8], x: usize, y: usize) -> u8 {
        img[(y * OUT_W + x) * 4 + 3]
    }

    fn rgb_at(img: &[u8], x: usize, y: usize) -> [u8; 3] {
        let i = (y * OUT_W + x) * 4;
        [img[i], img[i + 1], img[i + 2]]
    }

    fn near(a: [u8; 3], b: [u8; 3]) -> bool {
        (0..3).all(|c| (a[c] as i32 - b[c] as i32).abs() <= 2)
    }

    #[test]
    fn glow_is_off_by_default_and_adds_halo_when_on() {
        let b = arrow();
        let off = compose(&b, &Fx::default(), (0.0, 0.0));
        // Drei Pixel links neben der Pfeilkante (Zeile 8 beginnt bei x = 192).
        assert_eq!(alpha_at(&off, 189, 200), 0);
        let fx = Fx { glow: true, glow_radius: 10.0, glow_intensity: 0.6, ..Fx::default() };
        let on = compose(&b, &fx, (0.0, 0.0));
        assert!(alpha_at(&on, 189, 200) > 20, "alpha {}", alpha_at(&on, 189, 200));
        assert!(count(&on) > count(&off));
        // Der Cursor selbst bleibt unverändert deckend.
        assert_eq!(alpha_at(&on, 192, 192), 255);
    }

    #[test]
    fn glow_color_modes_pick_the_right_color() {
        let b = arrow();
        let base = Fx { glow: true, glow_radius: 10.0, glow_intensity: 1.0, ..Fx::default() };
        let accent = compose(&b, &Fx { glow_mode: GlowColor::Accent, ..base }, (0.0, 0.0));
        assert!(near(rgb_at(&accent, 189, 200), GLOW_ACCENT));
        let custom = compose(
            &b,
            &Fx { glow_mode: GlowColor::Custom, glow_color: [250, 10, 20], ..base },
            (0.0, 0.0),
        );
        assert!(near(rgb_at(&custom, 189, 200), [250, 10, 20]));
        // Der Testcursor ist weiß, also leuchtet er im Modus „Cursorfarbe“ weiß.
        let cursor = compose(&b, &Fx { glow_mode: GlowColor::Cursor, ..base }, (0.0, 0.0));
        assert!(near(rgb_at(&cursor, 189, 200), [255, 255, 255]));
    }

    #[test]
    fn glow_cursor_color_ignores_thin_outline() {
        // Roter Pfeil mit schwarzem Umriss: der Schein soll rot sein, nicht grau.
        let mut b = vec![0u8; BASE_W * BASE_H * 4];
        for y in 0..30usize {
            for x in 0..30usize {
                let i = ((90 + y) * BASE_W + 90 + x) * 4;
                let edge = x == 0 || y == 0 || x == 29 || y == 29;
                let px: [u8; 4] = if edge { [0, 0, 0, 255] } else { [220, 20, 30, 255] };
                b[i..i + 4].copy_from_slice(&px);
            }
        }
        let c = dominant_color(&b, (90, 90, 119, 119));
        assert!(c[0] > 0.8 && c[1] < 0.15 && c[2] < 0.2, "{c:?}");
    }

    #[test]
    fn glow_respects_size_and_stays_inside_buffer() {
        let b = arrow();
        let small = Fx { glow: true, glow_radius: 4.0, ..Fx::default() };
        let large = Fx { glow: true, glow_radius: GLOW_RADIUS_MAX, size: SIZE_MAX, ..Fx::default() };
        let a = compose(&b, &small, (0.0, 0.0));
        let c = compose(&b, &large, (0.0, 0.0));
        assert!(count(&c) > count(&a));
        assert_eq!(c.len(), OUT_W * OUT_H * 4);
    }

    #[test]
    fn glow_values_are_clamped_and_modes_roundtrip() {
        let fx = Fx { glow_radius: 999.0, glow_intensity: -3.0, ..Fx::default() }.clamped();
        assert_eq!(fx.glow_radius, GLOW_RADIUS_MAX);
        assert_eq!(fx.glow_intensity, GLOW_INTENSITY_MIN);
        for mode in [GlowColor::Accent, GlowColor::Cursor, GlowColor::Custom] {
            assert_eq!(GlowColor::from_index(mode.index()), mode);
        }
        assert_eq!(GlowColor::from_index(200), GlowColor::Accent);
    }

    #[test]
    fn ease_curves_are_monotonic_and_hit_endpoints() {
        for ease in Ease::ALL {
            assert!(ease.apply(0.0).abs() < 1e-6);
            assert!((ease.apply(1.0) - 1.0).abs() < 1e-6);
            let mut last = 0.0;
            for i in 0..=100 {
                let v = ease.apply(i as f32 / 100.0);
                assert!(v >= -1e-4 && v <= MAX_EASE, "{:?} außerhalb des Bereichs: {v}", ease);
                if !ease.overshoots() {
                    assert!(v + 1e-6 >= last, "{:?} nicht monoton", ease);
                    assert!(v <= 1.0 + 1e-6, "{:?} geht über 1", ease);
                }
                last = v;
            }
            assert_eq!(Ease::from_index(ease.index()), ease);
        }
        assert_eq!(Ease::from_index(99), Ease::Swift);
        assert!(Ease::Swift.apply(0.2) > Ease::Smooth.apply(0.2));
    }

    #[test]
    fn overshoot_curves_pass_the_target_and_snap_holds_then_jumps() {
        let peak = |e: Ease| (0..=1000).map(|i| e.apply(i as f32 / 1000.0)).fold(0.0f32, f32::max);
        assert!(peak(Ease::Overshoot) > 1.04 && peak(Ease::Overshoot) < 1.12, "{}", peak(Ease::Overshoot));
        assert!(peak(Ease::Spring) > 1.08 && peak(Ease::Spring) < 1.18, "{}", peak(Ease::Spring));
        assert!(Ease::Overshoot.overshoots() && Ease::Spring.overshoots());
        assert!(!Ease::Snap.overshoots() && !Ease::Smooth.overshoots());
        // Schnappen: anfangs unverändert, am Ende fertig, dazwischen steil.
        assert_eq!(Ease::Snap.apply(0.2), 0.0);
        assert_eq!(Ease::Snap.apply(0.9), 1.0);
        assert!(Ease::Snap.apply(0.55) - Ease::Snap.apply(0.45) > 0.3);
        // Namen sind eindeutig und die Indizes stabil (werden in settings.ini gespeichert).
        let mut names: Vec<&str> = Ease::ALL.iter().map(|e| e.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), Ease::ALL.len());
        assert_eq!(
            (Ease::Smooth.index(), Ease::Swift.index(), Ease::Linear.index(), Ease::Gentle.index()),
            (0, 1, 2, 3)
        );
    }

    #[test]
    fn glow_tint_follows_smoothly_and_snaps_when_instant() {
        let mut t = GlowTint::default();
        assert_eq!(t.follow([1.0, 0.0, 0.0], 0.016, 200.0), [1.0, 0.0, 0.0]); // erstes Bild springt
        let mid = t.follow([0.0, 0.0, 1.0], 0.016, 200.0);
        assert!(mid[0] < 1.0 && mid[0] > 0.0 && mid[2] > 0.0 && mid[2] < 1.0);
        assert!(t.settling());
        for _ in 0..400 {
            t.follow([0.0, 0.0, 1.0], 0.016, 200.0);
        }
        assert!(!t.settling());
        assert_eq!(t.follow([0.0, 1.0, 0.0], 0.016, 0.0), [0.0, 1.0, 0.0]);
    }

    #[test]
    fn eco_fx_keeps_effects_on_but_weaker_and_cheaper() {
        let fx = Fx { motion_blur: true, ripple: true, glow: true, glow_radius: 20.0, shadow: true, shadow_blur: 10.0, size: 1.5, ..Fx::default() };
        let eco = eco_fx(fx);
        assert!(eco.motion_blur && eco.ripple && eco.glow && eco.shadow, "nichts wird abgeschaltet");
        assert!(eco.lite && !fx.lite);
        assert_eq!(eco.size, 1.5);
        assert!(eco.glow_radius < fx.glow_radius && eco.shadow_blur < fx.shadow_blur);
        assert!(eco.blur_ms < fx.blur_ms && eco.ripple_ms < fx.ripple_ms);
        // Auch im Sparmodus entsteht ein sichtbarer Schein und Schatten.
        let o = compose(&arrow(), &eco, (0.0, 0.0));
        assert!(count(&o) > count(&compose(&arrow(), &Fx::default(), (0.0, 0.0))));
        let ph = eco_physics(Physics::default());
        assert!(ph.enabled && ph.tilt < Physics::default().tilt);
    }

    #[test]
    fn boost_enlarges_cursor_and_stays_inside_overlay() {
        let b = arrow();
        let fx = Fx::default();
        let normal = compose_with(&b, &fx, (0.0, 0.0), &Xf::default());
        let big = compose_with(&b, &fx, (0.0, 0.0), &Xf { boost: 3.0, ..Xf::default() });
        assert!(count(&big) > count(&normal) * 5, "3x Boost ergibt etwa 9x Fläche");
        // Absurd hoher Boost wird begrenzt und darf nicht abstürzen.
        let huge = compose_with(&b, &fx, (0.0, 0.0), &Xf { boost: 1000.0, ..Xf::default() });
        assert!(count(&huge) > 0);
        // Die Mitte (Hotspot) bleibt am Platz: oberste linke Ecke der Spitze bleibt gleich.
        let hot = |img: &[u8]| (0..OUT_H).flat_map(|y| (0..OUT_W).map(move |x| (x, y))).find(|&(x, y)| img[(y * OUT_W + x) * 4 + 3] > 0);
        let (hx, hy) = hot(&big).unwrap();
        let (nx, ny) = hot(&normal).unwrap();
        assert!(hx.abs_diff(nx) <= 2 && hy.abs_diff(ny) <= 2);
        assert!(Xf::default().differs(&Xf { boost: 1.5, ..Xf::default() }));
    }
    fn spark_fx() -> Fx {
        Fx { sparks: true, ..Fx::default() }
    }

    /// Bewegt die Maus mit `speed` Pixeln pro Sekunde nach rechts (120 Bilder pro Sekunde) und gibt
    /// die Funken sowie die letzte Mausposition zurück.
    fn run_sparks_rgb(
        fx: &Fx,
        speed: f32,
        frames: usize,
        rgb: Option<[u8; 3]>,
    ) -> (Sparks, (i32, i32)) {
        let mut sp = Sparks::default();
        let dt = 1.0 / 120.0;
        let mut x = 500.0f32;
        for _ in 0..frames {
            x += speed * dt;
            sp.step(dt, fx, (x as i32, 300), (speed, 0.0), rgb);
        }
        (sp, (x as i32, 300))
    }

    fn run_sparks(fx: &Fx, speed: f32, frames: usize) -> (Sparks, (i32, i32)) {
        run_sparks_rgb(fx, speed, frames, None)
    }

    #[test]
    fn sparks_need_speed() {
        let fx = spark_fx();
        let (slow, _) = run_sparks(&fx, SPARK_MIN_SPEED - 50.0, 240);
        assert!(!slow.active());
        let (fast, _) = run_sparks(&fx, 1500.0, 120);
        assert!(fast.active());
        assert!(Sparks::would_spawn((SPARK_MIN_SPEED + 1.0, 0.0)));
        assert!(!Sparks::would_spawn((0.0, SPARK_MIN_SPEED - 1.0)));
    }

    #[test]
    fn sparks_fade_out_when_the_mouse_stops() {
        let fx = spark_fx();
        let (mut sp, pos) = run_sparks(&fx, 1500.0, 120);
        assert!(sp.active());
        for _ in 0..240 {
            sp.step(1.0 / 120.0, &fx, pos, (0.0, 0.0), None);
        }
        assert!(!sp.active());
    }

    #[test]
    fn sparks_do_not_start_after_a_jump() {
        let fx = spark_fx();
        let mut sp = Sparks::default();
        sp.step(0.008, &fx, (0, 0), (2000.0, 0.0), None);
        sp.step(0.008, &fx, (1000, 0), (2000.0, 0.0), None);
        assert!(!sp.active());
    }

    #[test]
    fn sparks_are_capped() {
        let fx = Fx { spark_amount: 1.0, spark_ms: SPARK_MS_MAX, ..spark_fx() };
        let (sp, _) = run_sparks(&fx, 4000.0, 600);
        assert!(sp.items.len() <= MAX_SPARKS);
        assert!(sp.items.len() > 60);
        let lite = Fx { lite: true, ..fx };
        let (sp, _) = run_sparks(&lite, 4000.0, 600);
        assert!(sp.items.len() <= MAX_SPARKS_LITE);
    }

    #[test]
    fn sparks_draw_under_existing_pixels_and_inside_the_overlay() {
        let fx = spark_fx();
        let (sp, pos) = run_sparks(&fx, 1500.0, 120);
        let mut out = vec![0u8; OUT_W * OUT_H * 4];
        // Ein deckender Pixel in der Mitte (z. B. der Cursor) bleibt unverändert.
        let mid = ((OUT_H / 2) * OUT_W + OUT_W / 2) * 4;
        out[mid..mid + 4].copy_from_slice(&[10, 20, 30, 255]);
        let region = sp.draw_under(&mut out, &fx, pos);
        assert!(region.2 > region.0 && region.3 > region.1, "nichts gezeichnet");
        assert!(region.2 <= OUT_W && region.3 <= OUT_H);
        assert_eq!(&out[mid..mid + 4], &[10, 20, 30, 255]);
        assert!(count(&out) > 1);
    }

    #[test]
    fn sparks_far_from_the_cursor_are_not_drawn() {
        let fx = spark_fx();
        let (sp, pos) = run_sparks(&fx, 1500.0, 120);
        let mut out = vec![0u8; OUT_W * OUT_H * 4];
        let region = sp.draw_under(&mut out, &fx, (pos.0 + 5000, pos.1));
        assert_eq!(region, (0, 0, 0, 0));
        assert_eq!(count(&out), 0);
        // Falsche Puffergröße wird ignoriert.
        let mut small = vec![0u8; 16];
        assert_eq!(sp.draw_under(&mut small, &fx, pos), (0, 0, 0, 0));
    }

    #[test]
    fn sparks_follow_style_and_color_settings() {
        let dots = Fx { spark_style: SparkStyle::Dots, ..spark_fx() };
        let (sp, _) = run_sparks(&dots, 1500.0, 120);
        assert!(sp.active() && sp.items.iter().all(|s| !s.star));
        let stars = Fx { spark_style: SparkStyle::Stars, ..spark_fx() };
        let (sp, _) = run_sparks(&stars, 1500.0, 120);
        assert!(sp.active() && sp.items.iter().all(|s| s.star));

        let custom = Fx { spark_color: SparkColor::Custom, spark_custom: [1, 2, 3], ..spark_fx() };
        let (sp, _) = run_sparks(&custom, 1500.0, 120);
        assert!(sp.active() && sp.items.iter().all(|s| s.color == [1, 2, 3]));

        let accent = Fx { spark_color: SparkColor::Accent, ..spark_fx() };
        let (sp, _) = run_sparks(&accent, 1500.0, 120);
        assert!(sp.active() && sp.items.iter().all(|s| s.color == GLOW_ACCENT));

        let from_cursor = Fx { spark_color: SparkColor::Cursor, ..spark_fx() };
        let (sp, _) = run_sparks_rgb(&from_cursor, 1500.0, 120, Some([9, 8, 7]));
        assert!(sp.active() && sp.items.iter().all(|s| s.color == [9, 8, 7]));
        // Ohne bekannte Cursorfarbe: Akzentfarbe.
        let (sp, _) = run_sparks(&from_cursor, 1500.0, 120);
        assert!(sp.active() && sp.items.iter().all(|s| s.color == GLOW_ACCENT));

        let rainbow = Fx { spark_color: SparkColor::Rainbow, ..spark_fx() };
        let (sp, _) = run_sparks(&rainbow, 1500.0, 240);
        let first = sp.items[0].color;
        assert!(sp.items.iter().any(|s| s.color != first), "Regenbogen hat nur eine Farbe");
    }

    #[test]
    fn every_spark_style_and_color_draws_without_panic() {
        for style in SparkStyle::ALL {
            for color in SparkColor::ALL {
                for lite in [false, true] {
                    let fx = Fx {
                        spark_style: style,
                        spark_color: color,
                        spark_size: SPARK_SIZE_MAX,
                        spark_amount: 1.0,
                        lite,
                        ..spark_fx()
                    };
                    let (sp, pos) = run_sparks(&fx, 2500.0, 200);
                    let mut out = vec![0u8; OUT_W * OUT_H * 4];
                    sp.draw_under(&mut out, &fx, pos);
                }
            }
        }
    }

    #[test]
    fn sparks_clear_resets_everything() {
        let fx = spark_fx();
        let (mut sp, _) = run_sparks(&fx, 1500.0, 120);
        assert!(sp.active());
        sp.clear();
        assert!(!sp.active());
    }

    #[test]
    fn spark_settings_roundtrip_clamp_and_eco() {
        for style in SparkStyle::ALL {
            assert_eq!(SparkStyle::from_index(style.index()), style);
            assert!(!style.name().is_empty());
        }
        for color in SparkColor::ALL {
            assert_eq!(SparkColor::from_index(color.index()), color);
            assert!(!color.name().is_empty());
        }
        assert_eq!(SparkStyle::from_index(99), SparkStyle::Mixed);
        assert_eq!(SparkColor::from_index(99), SparkColor::Accent);
        let wild = Fx { spark_amount: 9.0, spark_ms: 1.0, spark_size: 50.0, ..Fx::default() }.clamped();
        assert_eq!(wild.spark_amount, 1.0);
        assert_eq!(wild.spark_ms, SPARK_MS_MIN);
        assert_eq!(wild.spark_size, SPARK_SIZE_MAX);
        let tiny = Fx { spark_amount: -1.0, spark_ms: 1e9, spark_size: 0.0, ..Fx::default() }.clamped();
        assert_eq!(tiny.spark_amount, SPARK_AMOUNT_MIN);
        assert_eq!(tiny.spark_ms, SPARK_MS_MAX);
        assert_eq!(tiny.spark_size, SPARK_SIZE_MIN);
        let eco = eco_fx(Fx { spark_amount: 1.0, spark_ms: 1000.0, ..spark_fx() });
        assert!(eco.spark_amount < 1.0 && eco.spark_ms < 1000.0 && eco.sparks);
    }

    #[test]
    fn hsv_and_cursor_color_helpers() {
        assert_eq!(hsv_to_rgb(0.0, 1.0, 1.0), [255, 0, 0]);
        assert_eq!(hsv_to_rgb(0.5, 1.0, 1.0), [0, 255, 255]);
        assert_eq!(hsv_to_rgb(0.25, 0.0, 1.0), [255, 255, 255]);
        // Weißer Pfeil: Hauptfarbe Weiß; leeres oder falsch großes Bild: Akzentfarbe.
        assert_eq!(cursor_color(&arrow()), [255, 255, 255]);
        assert_eq!(cursor_color(&vec![0u8; BASE_W * BASE_H * 4]), GLOW_ACCENT);
        assert_eq!(cursor_color(&[]), GLOW_ACCENT);
    }
}
