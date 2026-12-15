//! Komfortfunktionen des Cursors: Idle-Verhalten (atmen / wackeln, wenn die Maus still steht)
//! und „Schütteln zum Wiederfinden“ (Cursor wird kurz gross, wenn man die Maus hin und her reisst).
//!
//! Reine Logik ohne Windows-Aufrufe und ohne Zeitquelle: der Aufrufer gibt Position und
//! Zeitschritt vor. Dadurch ist alles deterministisch testbar. Der Rechenaufwand pro Bild ist
//! winzig (ein paar Vergleiche); gezeichnet wird nur, wenn sich das Ergebnis sichtbar ändert.

use std::f32::consts::TAU;

pub const IDLE_DELAY_MIN: f32 = 1.0;
pub const IDLE_DELAY_MAX: f32 = 30.0;
pub const IDLE_STRENGTH_MIN: f32 = 0.05;
pub const IDLE_SPEED_MIN: f32 = 0.3;
pub const IDLE_SPEED_MAX: f32 = 3.0;
pub const SHAKE_SCALE_MIN: f32 = 1.5;
pub const SHAKE_SCALE_MAX: f32 = 6.0;
pub const SHAKE_SENS_MIN: f32 = 0.1;
pub const SHAKE_HOLD_MIN: f32 = 200.0;
pub const SHAKE_HOLD_MAX: f32 = 3000.0;

/// Was der Cursor tut, wenn die Maus still steht.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IdleMode {
    Off,
    /// Langsames, leichtes Grösser- und Kleinerwerden.
    Breathe,
    /// Kurzes Wackeln (Drehen um den Hotspot), danach wieder Ruhe, in Abständen wiederholt.
    Wiggle,
}

impl IdleMode {
    pub fn index(self) -> u8 {
        match self {
            IdleMode::Off => 0,
            IdleMode::Breathe => 1,
            IdleMode::Wiggle => 2,
        }
    }

    /// Unbekannte Werte schalten das Idle-Verhalten aus.
    pub fn from_index(index: u8) -> Self {
        match index {
            1 => IdleMode::Breathe,
            2 => IdleMode::Wiggle,
            _ => IdleMode::Off,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            IdleMode::Off => "Aus",
            IdleMode::Breathe => "Atmen",
            IdleMode::Wiggle => "Wackeln",
        }
    }
}

/// Einstellungen der Komfortfunktionen (Teil von `Fx`, daher auch in Profilen).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Comfort {
    pub idle: IdleMode,
    /// Sekunden Stillstand, bis das Idle-Verhalten beginnt.
    pub idle_delay: f32,
    /// Stärke (0.05–1): beim Atmen die Grössenänderung, beim Wackeln der Drehwinkel.
    pub idle_strength: f32,
    /// Tempo-Faktor (0.3–3).
    pub idle_speed: f32,
    /// Schütteln zum Wiederfinden.
    pub shake: bool,
    /// Faktor, auf den der Cursor beim Schütteln wächst.
    pub shake_scale: f32,
    /// Empfindlichkeit (0.1–1): höher = schon kleineres Schütteln reicht.
    pub shake_sensitivity: f32,
    /// Wie lange der Cursor nach dem Schütteln gross bleibt (ms).
    pub shake_hold_ms: f32,
}

impl Default for Comfort {
    fn default() -> Self {
        Self {
            idle: IdleMode::Breathe,
            idle_delay: 4.0,
            idle_strength: 0.5,
            idle_speed: 1.0,
            shake: true,
            shake_scale: 3.0,
            shake_sensitivity: 0.5,
            shake_hold_ms: 900.0,
        }
    }
}

impl Comfort {
    /// Empfohlene Startwerte für neue Installationen (Vorlage „Dev Recommended“).
    pub fn recommended() -> Self {
        Self {
            idle: IdleMode::Wiggle,
            idle_delay: 4.0,
            idle_strength: 0.55,
            idle_speed: 1.0,
            shake: false,
            shake_scale: 1.7,
            shake_sensitivity: 0.25,
            shake_hold_ms: 500.0,
        }
    }

    pub fn clamped(mut self) -> Self {
        self.idle_delay = self.idle_delay.clamp(IDLE_DELAY_MIN, IDLE_DELAY_MAX);
        self.idle_strength = self.idle_strength.clamp(IDLE_STRENGTH_MIN, 1.0);
        self.idle_speed = self.idle_speed.clamp(IDLE_SPEED_MIN, IDLE_SPEED_MAX);
        self.shake_scale = self.shake_scale.clamp(SHAKE_SCALE_MIN, SHAKE_SCALE_MAX);
        self.shake_sensitivity = self.shake_sensitivity.clamp(SHAKE_SENS_MIN, 1.0);
        self.shake_hold_ms = self.shake_hold_ms.clamp(SHAKE_HOLD_MIN, SHAKE_HOLD_MAX);
        self
    }
}

/// Ergebnis für ein Bild; wird mit der Physik-Verformung zusammengesetzt.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ComfortOut {
    /// Zusätzlicher Grössenfaktor durch Atmen (um 1.0).
    pub scale: f32,
    /// Zusätzliche Drehung in Bogenmass (Wackeln).
    pub rot: f32,
    /// Vergrösserung durch Schütteln (1.0 = keine).
    pub boost: f32,
}

impl Default for ComfortOut {
    fn default() -> Self {
        Self { scale: 1.0, rot: 0.0, boost: 1.0 }
    }
}

/// Erkennt Richtungswechsel einer Achse mit Hysterese (Spitzenerkennung).
#[derive(Clone, Copy, Default)]
struct Axis {
    dir: i8,
    extreme: f32,
}

impl Axis {
    /// Gibt wahr zurück, wenn die Bewegung um mindestens `travel` Pixel umgekehrt hat.
    fn feed(&mut self, p: f32, travel: f32) -> bool {
        if self.dir == 0 {
            self.dir = 1;
            self.extreme = p;
            return false;
        }
        let d = self.dir as f32;
        if (p - self.extreme) * d >= 0.0 {
            self.extreme = p; // weiter in dieselbe Richtung
            false
        } else if (self.extreme - p) * d >= travel {
            self.dir = -self.dir;
            self.extreme = p;
            true
        } else {
            false
        }
    }
}

const MAX_REVERSALS: usize = 8;
/// Innerhalb dieser Zeit müssen die Richtungswechsel liegen.
const SHAKE_WINDOW: f32 = 0.8;
/// Rückläufer, die weniger als so viele Pixel pro Sekunde schnell sind, zählen nicht (langsames Zittern).
const MIN_SPEED: f32 = 600.0;
/// Idle-Animation wird höchstens so oft neu berechnet (spart Zeichenarbeit).
const IDLE_STEP: f32 = 1.0 / 40.0;

#[derive(Clone, Copy, Default)]
pub struct ComfortState {
    clock: f32,
    last: Option<(f32, f32)>,
    /// Bezugspunkt für „hat sich bewegt“: erst ab 3 px Abstand gilt der Zeiger als bewegt
    /// (so zählt Sensor-Zittern von 1–2 px nicht, langsames Wandern aber schon).
    anchor: (f32, f32),
    still_for: f32,
    idle_amount: f32,
    idle_phase: f32,
    idle_accum: f32,
    idle_cache: (f32, f32),
    ax: Axis,
    ay: Axis,
    reversals: [f32; MAX_REVERSALS],
    n_rev: usize,
    shake_until: f32,
    boost: f32,
    started: bool,
}

impl ComfortState {
    pub fn reset(&mut self) {
        *self = ComfortState::default();
    }

    /// Wahr, solange das Ergebnis noch in Bewegung ist (also weiter gezeichnet werden muss).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn animating(&self, c: &Comfort) -> bool {
        (c.idle != IdleMode::Off && self.idle_amount > 0.001)
            || (c.shake && (self.boost - 1.0).abs() > 0.01)
            || self.clock < self.shake_until
    }

    /// Einen Schritt weiterrechnen.
    /// * `pos` – Mauszeiger in Bildschirmpixeln, * `dt` – Sekunden seit dem letzten Aufruf,
    /// * `pressed` – eine Maustaste ist gedrückt (zählt als Aktivität).
    pub fn step(&mut self, c: &Comfort, pos: (i32, i32), dt: f32, pressed: bool) -> ComfortOut {
        let dt = dt.clamp(0.0, 0.1);
        self.clock += dt;
        if !self.started {
            self.started = true;
            self.boost = 1.0;
            self.idle_cache = (1.0, 0.0);
        }
        let (px, py) = (pos.0 as f32, pos.1 as f32);
        let moved = match self.last {
            Some((lx, ly)) => (px - lx).hypot(py - ly),
            None => 0.0,
        };
        let first = self.last.is_none();
        self.last = Some((px, py));
        let drift = (px - self.anchor.0).hypot(py - self.anchor.1);
        let moved_far = first || drift >= 3.0;
        if moved_far {
            self.anchor = (px, py);
        }
        let active = moved_far || pressed;

        // ---------- Schütteln ----------
        if c.shake {
            let speed = if dt > 0.0 { moved / dt } else { 0.0 };
            // Weniger Empfindlichkeit = grössere Ausschläge nötig (40–160 px).
            let travel = 40.0 + (1.0 - c.shake_sensitivity) * 120.0;
            let rx = self.ax.feed(px, travel);
            let ry = self.ay.feed(py, travel);
            if (rx || ry) && speed >= MIN_SPEED * 0.5 {
                // Alte Einträge verwerfen, dann neuen eintragen.
                let clock = self.clock;
                let mut kept = 0;
                for i in 0..self.n_rev {
                    if clock - self.reversals[i] <= SHAKE_WINDOW {
                        self.reversals[kept] = self.reversals[i];
                        kept += 1;
                    }
                }
                self.n_rev = kept;
                if self.n_rev < MAX_REVERSALS {
                    self.reversals[self.n_rev] = clock;
                    self.n_rev += 1;
                }
                // Hohe Empfindlichkeit: 3 Wechsel reichen, niedrige: 5.
                let needed = if c.shake_sensitivity >= 0.7 { 3 } else if c.shake_sensitivity >= 0.35 { 4 } else { 5 };
                if self.n_rev >= needed {
                    self.shake_until = self.clock + c.shake_hold_ms / 1000.0;
                }
            }
        } else {
            self.n_rev = 0;
            self.shake_until = 0.0;
        }
        let want_boost = if c.shake && self.clock < self.shake_until { c.shake_scale } else { 1.0 };
        // Schnell gross (0.08 s), langsamer zurück (0.30 s).
        let tau = if want_boost > self.boost { 0.08 } else { 0.18 };
        let k = 1.0 - (-dt / tau).exp();
        self.boost += (want_boost - self.boost) * k;
        if (self.boost - want_boost).abs() < 0.01 {
            self.boost = want_boost;
        }

        // ---------- Idle ----------
        if active {
            self.still_for = 0.0;
        } else {
            self.still_for += dt;
        }
        let idle_on = c.idle != IdleMode::Off && self.still_for >= c.idle_delay;
        // Sanft einblenden (0.5 s), bei Bewegung schnell ausblenden (0.12 s).
        let target = if idle_on { 1.0 } else { 0.0 };
        let rate = if idle_on { dt / 0.5 } else { dt / 0.12 };
        if self.idle_amount < target {
            self.idle_amount = (self.idle_amount + rate).min(target);
        } else {
            self.idle_amount = (self.idle_amount - rate).max(target);
        }
        if self.idle_amount <= 0.0 {
            self.idle_phase = 0.0;
            self.idle_accum = 0.0;
            self.idle_cache = (1.0, 0.0);
        } else if c.idle != IdleMode::Off {
            self.idle_phase += dt * c.idle_speed;
            self.idle_accum += dt;
            if self.idle_accum >= IDLE_STEP {
                self.idle_accum = 0.0;
                self.idle_cache = idle_value(c, self.idle_phase, self.idle_amount);
            }
        }
        ComfortOut { scale: self.idle_cache.0, rot: self.idle_cache.1, boost: self.boost }
    }
}

/// Atmen / Wackeln bei Phase `phase` (in Sekunden bei Tempo 1) und Einblendung `amount`.
fn idle_value(c: &Comfort, phase: f32, amount: f32) -> (f32, f32) {
    match c.idle {
        IdleMode::Off => (1.0, 0.0),
        IdleMode::Breathe => {
            // Periode 3.4 s; Grössenänderung bis ca. ±9 % bei voller Stärke.
            let s = (phase * TAU / 3.4).sin();
            (1.0 + 0.09 * c.idle_strength * s * amount, 0.0)
        }
        IdleMode::Wiggle => {
            // Alle 3.5 s ein Wackeln von 0.7 s Dauer (3 Schwingungen, abklingend).
            let cycle = phase % 3.5;
            if cycle < 0.7 {
                let u = cycle / 0.7;
                let decay = (1.0 - u) * (1.0 - u);
                let angle = 0.40 * c.idle_strength * (u * 3.0 * TAU).sin() * decay * amount;
                (1.0, angle)
            } else {
                (1.0, 0.0)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(c: &Comfort, s: &mut ComfortState, seconds: f32, pos: impl Fn(f32) -> (i32, i32)) -> ComfortOut {
        let dt = 1.0 / 120.0;
        let mut t = 0.0;
        let mut out = ComfortOut::default();
        while t < seconds {
            out = s.step(c, pos(t), dt, false);
            t += dt;
        }
        out
    }

    #[test]
    fn defaults_are_valid_and_clamping_works() {
        let d = Comfort::default();
        assert_eq!(d, d.clamped());
        let w = Comfort { idle_delay: -5.0, idle_strength: 9.0, idle_speed: 0.0, shake_scale: 99.0, shake_sensitivity: -1.0, shake_hold_ms: 1.0, ..d }.clamped();
        assert_eq!(w.idle_delay, IDLE_DELAY_MIN);
        assert_eq!(w.idle_strength, 1.0);
        assert_eq!(w.idle_speed, IDLE_SPEED_MIN);
        assert_eq!(w.shake_scale, SHAKE_SCALE_MAX);
        assert_eq!(w.shake_sensitivity, SHAKE_SENS_MIN);
        assert_eq!(w.shake_hold_ms, SHAKE_HOLD_MIN);
        assert_eq!(IdleMode::from_index(1), IdleMode::Breathe);
        assert_eq!(IdleMode::from_index(2), IdleMode::Wiggle);
        assert_eq!(IdleMode::from_index(77), IdleMode::Off);
    }

    #[test]
    fn nothing_happens_while_moving_normally() {
        let c = Comfort::default();
        let mut s = ComfortState::default();
        let out = run(&c, &mut s, 6.0, |t| ((t * 100.0) as i32, 300));
        assert_eq!(out, ComfortOut::default());
        assert!(!s.animating(&c));
    }

    #[test]
    fn breathing_starts_after_delay_and_stops_on_move() {
        let c = Comfort { idle: IdleMode::Breathe, idle_delay: 2.0, idle_strength: 1.0, shake: false, ..Comfort::default() };
        let mut s = ComfortState::default();
        // Vor Ablauf der Wartezeit: unverändert.
        let out = run(&c, &mut s, 1.8, |_| (500, 500));
        assert_eq!(out.scale, 1.0);
        // Danach schwankt die Grösse um 1.0 herum, bleibt aber in ±10 %.
        let (mut lo, mut hi) = (10.0f32, 0.0f32);
        let dt = 1.0 / 120.0;
        for _ in 0..(6.0 / dt) as usize {
            let o = s.step(&c, (500, 500), dt, false);
            lo = lo.min(o.scale);
            hi = hi.max(o.scale);
        }
        assert!(hi > 1.05 && lo < 0.95, "lo={lo} hi={hi}");
        assert!(hi <= 1.10 && lo >= 0.90);
        // Bewegung beendet es innerhalb von etwa 0.2 s.
        let mut out = ComfortOut::default();
        for i in 0..30 {
            out = s.step(&c, (500 + 10 * (i + 1), 500), dt, false);
        }
        assert_eq!(out.scale, 1.0);
    }

    #[test]
    fn wiggle_rotates_only_in_bursts() {
        let c = Comfort { idle: IdleMode::Wiggle, idle_delay: 1.0, idle_strength: 1.0, shake: false, ..Comfort::default() };
        let mut s = ComfortState::default();
        run(&c, &mut s, 1.2, |_| (10, 10));
        let dt = 1.0 / 120.0;
        let mut max_angle = 0.0f32;
        let mut rest_frames = 0;
        for _ in 0..(8.0 / dt) as usize {
            let o = s.step(&c, (10, 10), dt, false);
            max_angle = max_angle.max(o.rot.abs());
            if o.rot == 0.0 {
                rest_frames += 1;
            }
            assert_eq!(o.scale, 1.0);
        }
        assert!(max_angle > 0.1 && max_angle <= 0.41, "max={max_angle}");
        assert!(rest_frames > 300, "es muss auch Ruhephasen geben");
    }

    #[test]
    fn idle_off_never_animates() {
        let c = Comfort { idle: IdleMode::Off, shake: false, ..Comfort::default() };
        let mut s = ComfortState::default();
        let out = run(&c, &mut s, 20.0, |_| (1, 1));
        assert_eq!(out, ComfortOut::default());
        assert!(!s.animating(&c));
    }

    #[test]
    fn shaking_grows_cursor_and_it_returns() {
        let c = Comfort { shake: true, shake_scale: 4.0, shake_hold_ms: 500.0, idle: IdleMode::Off, ..Comfort::default() };
        let mut s = ComfortState::default();
        // Schnelles Hin- und Herfahren: 150 px Ausschlag, 6 Hz.
        let shake_pos = |t: f32| (500 + ((t * 6.0 * TAU).sin() * 150.0) as i32, 400);
        let out = run(&c, &mut s, 0.8, shake_pos);
        assert!(out.boost > 3.0, "boost={}", out.boost);
        assert!(s.animating(&c));
        // Danach still: nach hold + Rückweg wieder 1.0.
        let out = run(&c, &mut s, 1.6, |_| (500, 400));
        assert_eq!(out.boost, 1.0);
        assert!(!s.animating(&c));
    }

    #[test]
    fn slow_wobble_and_normal_travel_do_not_trigger_shake() {
        let c = Comfort { shake: true, idle: IdleMode::Off, ..Comfort::default() };
        // Langsames Pendeln (0.5 Hz): zu langsam für Richtungswechsel im Zeitfenster.
        let mut s = ComfortState::default();
        let out = run(&c, &mut s, 6.0, |t| (500 + ((t * 0.5 * TAU).sin() * 200.0) as i32, 400));
        assert_eq!(out.boost, 1.0);
        // Kleine Zitterbewegung (±3 px) zählt nicht.
        let mut s = ComfortState::default();
        let out = run(&c, &mut s, 3.0, |t| (500 + ((t * 20.0 * TAU).sin() * 3.0) as i32, 400));
        assert_eq!(out.boost, 1.0);
        // Ein einzelner schneller Wisch hin und zurück ist noch kein Schütteln.
        let mut s = ComfortState::default();
        let out = run(&c, &mut s, 1.0, |t| (if t < 0.3 { 100 + (t * 1500.0) as i32 } else { 550 - ((t - 0.3) * 1500.0) as i32 }, 400));
        assert_eq!(out.boost, 1.0);
    }

    #[test]
    fn shake_disabled_does_nothing_and_sensitivity_matters() {
        let shake_pos = |t: f32| (500 + ((t * 6.0 * TAU).sin() * 60.0) as i32, 400);
        let off = Comfort { shake: false, idle: IdleMode::Off, ..Comfort::default() };
        let mut s = ComfortState::default();
        assert_eq!(run(&off, &mut s, 1.0, shake_pos).boost, 1.0);
        // 60 px Ausschlag (120 px von Spitze zu Spitze): mit hoher Empfindlichkeit erkannt, mit niedriger nicht.
        let high = Comfort { shake: true, shake_sensitivity: 1.0, idle: IdleMode::Off, ..Comfort::default() };
        let low = Comfort { shake_sensitivity: 0.1, ..high };
        let mut s1 = ComfortState::default();
        let mut s2 = ComfortState::default();
        assert!(run(&high, &mut s1, 0.8, shake_pos).boost > 2.0);
        assert_eq!(run(&low, &mut s2, 0.8, shake_pos).boost, 1.0);
    }

    #[test]
    fn huge_or_bad_dt_is_safe() {
        let c = Comfort::default();
        let mut s = ComfortState::default();
        for dt in [0.0, -1.0, 5.0, f32::MAX, 0.001] {
            let o = s.step(&c, (i32::MAX, i32::MIN), dt.max(0.0), true);
            assert!(o.scale.is_finite() && o.rot.is_finite() && o.boost.is_finite());
        }
    }
}
