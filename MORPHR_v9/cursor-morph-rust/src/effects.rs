//! Nachbearbeitung des gemorphten Cursor-Bildes: Größe, Schatten, Bewegungsunschärfe.
//! Reine CPU-Logik ohne Abhängigkeiten (läuft im Overlay-Thread und in der Vorschau).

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
            glow: false,
            glow_mode: GlowColor::Accent,
            glow_radius: GLOW_RADIUS_DEFAULT,
            glow_intensity: 0.6,
            glow_color: GLOW_ACCENT,
        }
    }
}

impl Fx {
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
        self.glow_radius = self.glow_radius.clamp(GLOW_RADIUS_MIN, GLOW_RADIUS_MAX);
        self.glow_intensity = self.glow_intensity.clamp(GLOW_INTENSITY_MIN, 1.0);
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
}

impl Default for Xf {
    fn default() -> Self {
        Self { rot: 0.0, stretch: 0.0, dir: 0.0, scale: 1.0 }
    }
}

impl Xf {
    /// Wahr, wenn sich das Bild sichtbar vom anderen unterscheidet.
    pub fn differs(&self, other: &Xf) -> bool {
        (self.rot - other.rot).abs() > 0.0015
            || (self.stretch - other.stretch).abs() > 0.002
            || (self.scale - other.scale).abs() > 0.0015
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
        Xf { rot: self.rot, stretch: self.stretch, dir: self.dir, scale: 1.0 + self.pulse }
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
    const EMPTY: Region = (0, 0, 0, 0);
    if base.len() != BASE_W * BASE_H * 4 || out.len() != OUT_W * OUT_H * 4 {
        return EMPTY;
    }
    let fx = fx.clamped();
    let scale = fx.size * xf.scale.clamp(0.5, 1.5);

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

    let texel = |x: i32, y: i32| -> [f32; 4] {
        if x < 0 || y < 0 || x >= BASE_W as i32 || y >= BASE_H as i32 {
            return [0.0; 4];
        }
        let i = (y as usize * BASE_W + x as usize) * 4;
        let a = base[i + 3] as f32 / 255.0;
        [
            base[i] as f32 / 255.0 * a,
            base[i + 1] as f32 / 255.0 * a,
            base[i + 2] as f32 / 255.0 * a,
            a,
        ]
    };

    // 1) Sprite (verformt).
    let mut sprite = vec![[0.0f32; 4]; rw * rh];
    for ly in 0..rh {
        for lx in 0..rw {
            sprite[ly * rw + lx] = if identity {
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
                let mut px = [0.0f32; 4];
                for c in 0..4 {
                    px[c] = t00[c] * (1.0 - fu) * (1.0 - fv)
                        + t10[c] * fu * (1.0 - fv)
                        + t01[c] * (1.0 - fu) * fv
                        + t11[c] * fu * fv;
                }
                px
            };
        }
    }

    // 2) Bewegungsunschärfe: abgeschwächte Kopien entlang des Weges hinter dem Cursor.
    let mut result = sprite.clone();
    if blur_on {
        let n = ((trail_len / 2.0).ceil() as usize).clamp(3, 24);
        let mut acc = vec![[0.0f32; 4]; rw * rh];
        let mut wsum = 0.0f32;
        for step in 1..=n {
            let t = step as f32 / n as f32;
            let w = 1.0 - 0.8 * t;
            let ox = (-trail.0 * t).round() as i32;
            let oy = (-trail.1 * t).round() as i32;
            wsum += w;
            for ly in 0..rh as i32 {
                let sy = ly - oy;
                if sy < 0 || sy >= rh as i32 {
                    continue;
                }
                for lx in 0..rw as i32 {
                    let sx = lx - ox;
                    if sx < 0 || sx >= rw as i32 {
                        continue;
                    }
                    let s = sprite[sy as usize * rw + sx as usize];
                    if s[3] == 0.0 {
                        continue;
                    }
                    let d = &mut acc[ly as usize * rw + lx as usize];
                    for c in 0..4 {
                        d[c] += s[c] * w;
                    }
                }
            }
        }
        for i in 0..rw * rh {
            let s = sprite[i];
            let kk = 0.85 / wsum;
            for c in 0..4 {
                result[i][c] = s[c] + acc[i][c] * kk * (1.0 - s[3]);
            }
        }
    }

    // 2b) Schein: weichgezeichnete Silhouette (inklusive Bewegungsunschärfe), unabhängig vom Schatten.
    //     Der Aufwand hängt nur von der Größe des Bereichs ab, nicht vom Radius.
    let glow_alpha: Option<Vec<f32>> = if glow_on {
        let mut a: Vec<f32> = result.iter().map(|p| p[3]).collect();
        box_blur(&mut a, rw, rh, glow_r);
        box_blur(&mut a, rw, rh, glow_r);
        Some(a)
    } else {
        None
    };

    // 3) Schatten unter allem.
    if fx.shadow && fx.shadow_opacity > 0.0 {
        let mut alpha: Vec<f32> = result.iter().map(|p| p[3]).collect();
        box_blur(&mut alpha, rw, rh, blur_r);
        box_blur(&mut alpha, rw, rh, blur_r);
        for ly in 0..rh as i32 {
            let sy = ly - sdy;
            if sy < 0 || sy >= rh as i32 {
                continue;
            }
            for lx in 0..rw as i32 {
                let sx = lx - sdx;
                if sx < 0 || sx >= rw as i32 {
                    continue;
                }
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
    if let Some(ga) = &glow_alpha {
        let gc = glow_rgb(&fx, base, (minx, miny, maxx, maxy));
        for (p, &g) in result.iter_mut().zip(ga.iter()) {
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
        for lx in 0..rw {
            let p = result[ly * rw + lx];
            let i = ((ry0 + ly) * OUT_W + rx0 + lx) * 4;
            if p[3] <= 0.002 {
                out[i..i + 4].fill(0);
                continue;
            }
            for c in 0..3 {
                out[i + c] = (p[c] / p[3] * 255.0).round().clamp(0.0, 255.0) as u8;
            }
            out[i + 3] = (p[3] * 255.0).round().clamp(0.0, 255.0) as u8;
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
}

/// Aktive Klick-Wellen. Eine Welle bleibt am Ort des Klicks, auch wenn die Maus weiterwandert;
/// `draw` rechnet sie dafür relativ zur aktuellen Mausposition um.
#[derive(Default, Debug)]
pub struct Ripples {
    items: Vec<Ripple>,
}

impl Ripples {
    pub fn spawn(&mut self, x: i32, y: i32, right: bool) {
        if self.items.len() >= MAX_RIPPLES {
            self.items.remove(0);
        }
        self.items.push(Ripple { x, y, age: 0.0, right });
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
            let color = if r.right { RIPPLE_RIGHT } else { RIPPLE_LEFT };
            let cx = (OUT_W / 2) as f32 + (r.x - cursor.0) as f32;
            let cy = (OUT_H / 2) as f32 + (r.y - cursor.1) as f32;
            // Hauptring und ein zweiter, kleinerer, leicht verzögerter Ring.
            for (delay, scale, strength) in [(0.0f32, 1.0f32, 1.0f32), (0.18, 0.62, 0.55)] {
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
                        let cover = (thickness * 0.5 + 0.5 - (d - radius).abs()).clamp(0.0, 1.0);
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
            glow: true,
            glow_mode: GlowColor::Cursor,
            glow_radius: GLOW_RADIUS_MAX,
            glow_intensity: 1.0,
            glow_color: [255, 0, 128],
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
        let xf = Xf { rot: 0.5, stretch: 0.2, dir: 0.7, scale: 0.9 };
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
}
