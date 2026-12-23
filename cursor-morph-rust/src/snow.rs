//! Schneefall für den Fensterhintergrund (nur `std`, ohne egui).
//!
//! - Alle Positionen sind auf die Fenstergröße bezogen (0 bis 1), die Flocken passen sich also
//!   jeder Fenstergröße an. Die Oberfläche rechnet sie beim Zeichnen in Pixel um.
//! - Nahe Flocken sind größer, fallen schneller und sind deutlicher; ferne klein und zart.
//! - Keine Zufallsbibliothek: ein kleiner Zufallsgenerator mit festem Startwert, darum gleicher
//!   Ablauf bei jedem Start und gut testbar.

/// Anzahl der Flocken (Einstellung).
pub const MIN_AMOUNT: f32 = 10.0;
pub const MAX_AMOUNT: f32 = 200.0;
pub const DEFAULT_AMOUNT: f32 = 60.0;
/// Fallgeschwindigkeit als Faktor (1 = normal).
pub const MIN_SPEED: f32 = 0.3;
pub const MAX_SPEED: f32 = 2.5;
pub const DEFAULT_SPEED: f32 = 1.0;

/// Eine Schneeflocke. `x` und `y` sind Anteile der Fensterbreite und -höhe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flake {
    pub x: f32,
    pub y: f32,
    /// Radius in Pixeln.
    pub radius: f32,
    /// Fallgeschwindigkeit in Fensterhöhen pro Sekunde.
    pub fall: f32,
    /// Seitliches Schwingen in Fensterbreiten.
    pub sway: f32,
    pub sway_speed: f32,
    pub phase: f32,
    /// Drehung des Kristalls (Bogenmaß).
    pub angle: f32,
    pub spin: f32,
    /// Deckkraft von 0 bis 1.
    pub alpha: f32,
}

pub struct Snow {
    flakes: Vec<Flake>,
    rng: u32,
    time: f32,
}

impl Snow {
    pub fn new(count: usize) -> Self {
        let mut snow = Self { flakes: Vec::new(), rng: 0x9E37_79B9, time: 0.0 };
        snow.set_count(count);
        snow
    }

    pub fn len(&self) -> usize {
        self.flakes.len()
    }

    pub fn flakes(&self) -> &[Flake] {
        &self.flakes
    }

    /// Gleichverteilte Zahl von 0 (einschließlich) bis 1 (ausschließlich).
    fn next(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x >> 8) as f32 / 16_777_216.0
    }

    fn spawn(&mut self, y: f32) -> Flake {
        // Quadrat: viele kleine, ferne Flocken und wenige große, nahe.
        let near = self.next();
        let near = near * near;
        let spin_sign = if self.next() < 0.5 { -1.0 } else { 1.0 };
        Flake {
            x: self.next(),
            y,
            radius: 1.2 + near * 5.3,
            fall: 0.05 + 0.10 * near + 0.02 * self.next(),
            sway: 0.006 + 0.014 * self.next(),
            sway_speed: 0.4 + 0.8 * self.next(),
            phase: self.next() * std::f32::consts::TAU,
            angle: self.next() * std::f32::consts::TAU,
            spin: spin_sign * (0.3 + 0.9 * self.next()),
            alpha: (0.30 + 0.50 * near + 0.10 * self.next()).min(0.9),
        }
    }

    /// Passt die Zahl der Flocken an. Neue starten verteilt im Fenster, überzählige verschwinden.
    pub fn set_count(&mut self, count: usize) {
        let count = count.min(MAX_AMOUNT as usize);
        while self.flakes.len() < count {
            let y = self.next();
            let flake = self.spawn(y);
            self.flakes.push(flake);
        }
        self.flakes.truncate(count);
    }

    /// Bewegt alle Flocken um `dt` Sekunden. Unten verschwundene Flocken starten oben neu.
    pub fn update(&mut self, dt: f32, speed: f32) {
        let dt = if dt.is_finite() { dt.clamp(0.0, 0.25) } else { 0.0 };
        let speed = if speed.is_finite() { speed.clamp(MIN_SPEED, MAX_SPEED) } else { 1.0 };
        self.time += dt * speed;
        for i in 0..self.flakes.len() {
            let flake = &mut self.flakes[i];
            flake.y += flake.fall * speed * dt;
            flake.angle += flake.spin * speed * dt;
            if flake.y > 1.06 {
                let y = -0.06 - self.next() * 0.08;
                self.flakes[i] = self.spawn(y);
            }
        }
    }

    /// Aktuelle Lage einer Flocke als Anteil der Fensterbreite und -höhe (mit seitlichem Schwingen).
    pub fn position(&self, flake: &Flake) -> (f32, f32) {
        let sway = (self.time * flake.sway_speed + flake.phase).sin() * flake.sway;
        (flake.x + sway, flake.y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_follows_the_setting_and_is_limited() {
        let mut snow = Snow::new(60);
        assert_eq!(snow.len(), 60);
        snow.set_count(20);
        assert_eq!(snow.len(), 20);
        snow.set_count(100);
        assert_eq!(snow.len(), 100);
        snow.set_count(100_000);
        assert_eq!(snow.len(), MAX_AMOUNT as usize);
        snow.set_count(0);
        assert_eq!(snow.len(), 0);
        snow.update(0.016, 1.0); // ohne Flocken kein Absturz
    }

    #[test]
    fn same_start_gives_same_snow() {
        let (mut a, mut b) = (Snow::new(40), Snow::new(40));
        for _ in 0..200 {
            a.update(0.033, 1.0);
            b.update(0.033, 1.0);
        }
        assert_eq!(a.flakes(), b.flakes());
    }

    #[test]
    fn flakes_start_spread_out_and_stay_in_range_forever() {
        let mut snow = Snow::new(120);
        let first_rows: std::collections::HashSet<i32> =
            snow.flakes().iter().map(|f| (f.y * 10.0) as i32).collect();
        assert!(first_rows.len() >= 8, "Flocken sollen von Anfang an verteilt sein");
        // Zehn Minuten Fallzeit bei 30 Bildern pro Sekunde.
        for _ in 0..(600 * 30) {
            snow.update(1.0 / 30.0, 1.0);
        }
        for flake in snow.flakes() {
            let (x, y) = snow.position(flake);
            assert!(x.is_finite() && y.is_finite());
            assert!((-0.1..=1.1).contains(&x), "x = {x}");
            assert!((-0.2..=1.1).contains(&y), "y = {y}");
            assert!((1.0..=7.0).contains(&flake.radius));
            assert!((0.0..=0.9).contains(&flake.alpha));
        }
    }

    #[test]
    fn snow_falls_down_and_restarts_at_the_top() {
        let mut snow = Snow::new(1);
        let mut restarted = false;
        let mut last = snow.flakes()[0].y;
        for _ in 0..(120 * 30) {
            snow.update(1.0 / 30.0, 2.5);
            let y = snow.flakes()[0].y;
            if y < last {
                restarted = true;
                assert!(y < 0.0, "neue Flocke startet oberhalb des Fensters");
            }
            last = y;
        }
        assert!(restarted);
    }

    #[test]
    fn speed_and_pauses_behave() {
        let mut slow = Snow::new(30);
        let mut fast = Snow::new(30);
        let start: Vec<f32> = slow.flakes().iter().map(|f| f.y).collect();
        slow.update(0.1, 0.3);
        fast.update(0.1, 2.0);
        let moved = |snow: &Snow| -> f32 {
            snow.flakes().iter().zip(&start).map(|(f, y)| f.y - y).sum()
        };
        assert!(moved(&fast) > moved(&slow) * 3.0);
        // Zeit steht still: nichts bewegt sich.
        let before = Snow::new(30);
        let mut paused = Snow::new(30);
        paused.update(0.0, 1.0);
        assert_eq!(before.flakes(), paused.flakes());
        // Unsinnige Werte richten keinen Schaden an.
        paused.update(f32::NAN, f32::NAN);
        paused.update(-5.0, 1.0);
        paused.update(1e9, 1e9);
        assert!(paused.flakes().iter().all(|f| f.y.is_finite() && f.angle.is_finite()));
    }

    #[test]
    fn near_flakes_are_bigger_faster_and_clearer() {
        let snow = Snow::new(200);
        let (big, small): (Vec<&Flake>, Vec<&Flake>) =
            snow.flakes().iter().partition(|f| f.radius >= 4.0);
        assert!(!big.is_empty() && !small.is_empty());
        let mean = |list: &[&Flake], pick: fn(&Flake) -> f32| -> f32 {
            list.iter().map(|f| pick(f)).sum::<f32>() / list.len() as f32
        };
        assert!(mean(&big, |f| f.fall) > mean(&small, |f| f.fall));
        assert!(mean(&big, |f| f.alpha) > mean(&small, |f| f.alpha));
        assert!(small.len() > big.len(), "mehr kleine als große Flocken");
    }
}
