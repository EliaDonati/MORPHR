//! Vollbild-Erkennung (reine Logik, plattformunabhängig und getestet).
//!
//! MORPHR ersetzt die echten Windows-Cursor durch transparente und zeichnet den Zeiger in einem
//! eigenen Overlay-Fenster. Über einem *exklusiven* Vollbild (und über Hardware-Overlays wie
//! mancher Videowiedergabe) kann Windows dieses Fenster nicht anzeigen: Der Zeiger wäre
//! unsichtbar. Darum gibt MORPHR dort den echten Cursor zurück, solange das Vollbild aktiv ist.
//! Die Abfragen an Windows stehen in `main.rs`; hier steht nur die Entscheidung.

use std::time::{Duration, Instant};

/// `SHQueryUserNotificationState`: Vollbild-Anwendung läuft (auch ohne D3D).
pub const QUNS_BUSY: i32 = 2;
/// `SHQueryUserNotificationState`: exklusives Direct3D-Vollbild.
pub const QUNS_RUNNING_D3D_FULL_SCREEN: i32 = 3;

/// Wann soll MORPHR den echten Cursor zeigen?
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum FullscreenMode {
    /// Nie: der Morph-Cursor bleibt immer (kann im exklusiven Vollbild unsichtbar werden).
    Off,
    /// Nur bei exklusivem Direct3D-Vollbild.
    Exclusive,
    /// Bei jedem Vollbild-Programm (sicherste Wahl).
    #[default]
    Any,
}

impl FullscreenMode {
    pub const ALL: [FullscreenMode; 3] =
        [FullscreenMode::Any, FullscreenMode::Exclusive, FullscreenMode::Off];

    pub fn index(self) -> u8 {
        match self {
            FullscreenMode::Off => 0,
            FullscreenMode::Exclusive => 1,
            FullscreenMode::Any => 2,
        }
    }

    /// Unbekannte Werte ergeben die sichere Standardwahl „Any“.
    pub fn from_index(index: u8) -> Self {
        match index {
            0 => FullscreenMode::Off,
            1 => FullscreenMode::Exclusive,
            _ => FullscreenMode::Any,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            FullscreenMode::Off => "Nie",
            FullscreenMode::Exclusive => "Nur exklusives Vollbild",
            FullscreenMode::Any => "Bei jedem Vollbild",
        }
    }
}

/// Messwerte, die `main.rs` von Windows holt.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Probe {
    /// Ergebnis von `SHQueryUserNotificationState` (0 = unbekannt).
    pub notification_state: i32,
    /// Das aktive Fenster hat keinen Titelbalken und deckt den ganzen Monitor ab.
    pub foreground_fullscreen: bool,
}

/// Soll jetzt der echte Windows-Cursor gezeigt werden?
pub fn wants_real_cursor(mode: FullscreenMode, probe: &Probe) -> bool {
    let exclusive = probe.notification_state == QUNS_RUNNING_D3D_FULL_SCREEN;
    match mode {
        FullscreenMode::Off => false,
        FullscreenMode::Exclusive => exclusive,
        FullscreenMode::Any => {
            exclusive || probe.notification_state == QUNS_BUSY || probe.foreground_fullscreen
        }
    }
}

/// Dämpft Flackern: das Vollbild wirkt sofort, wird aber erst nach einer kurzen
/// Ruhezeit wieder verlassen (Alt+Tab, kurze Fensterwechsel, Spiel-Ladebildschirme).
#[derive(Default, Debug)]
pub struct Gate {
    held: bool,
    clear_since: Option<Instant>,
}

impl Gate {
    pub const RELEASE_AFTER: Duration = Duration::from_millis(600);

    /// `want`: Vollbild gerade erkannt. Gibt zurück, ob der echte Cursor jetzt gezeigt werden soll.
    pub fn update(&mut self, now: Instant, want: bool) -> bool {
        if want {
            self.held = true;
            self.clear_since = None;
        } else if self.held {
            match self.clear_since {
                None => self.clear_since = Some(now),
                Some(since) if now.saturating_duration_since(since) >= Self::RELEASE_AFTER => {
                    self.held = false;
                    self.clear_since = None;
                }
                Some(_) => {}
            }
        }
        self.held
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe(state: i32, fullscreen: bool) -> Probe {
        Probe { notification_state: state, foreground_fullscreen: fullscreen }
    }

    #[test]
    fn index_roundtrip_and_unknown_is_safe_default() {
        for mode in FullscreenMode::ALL {
            assert_eq!(FullscreenMode::from_index(mode.index()), mode);
        }
        assert_eq!(FullscreenMode::from_index(99), FullscreenMode::Any);
        assert_eq!(FullscreenMode::default(), FullscreenMode::Any);
    }

    #[test]
    fn off_never_exclusive_only_d3d_any_everything() {
        let d3d = probe(QUNS_RUNNING_D3D_FULL_SCREEN, false);
        let busy = probe(QUNS_BUSY, false);
        let borderless = probe(5, true);
        let desktop = probe(5, false);
        for p in [d3d, busy, borderless, desktop] {
            assert!(!wants_real_cursor(FullscreenMode::Off, &p));
        }
        assert!(wants_real_cursor(FullscreenMode::Exclusive, &d3d));
        assert!(!wants_real_cursor(FullscreenMode::Exclusive, &busy));
        assert!(!wants_real_cursor(FullscreenMode::Exclusive, &borderless));
        assert!(wants_real_cursor(FullscreenMode::Any, &d3d));
        assert!(wants_real_cursor(FullscreenMode::Any, &busy));
        assert!(wants_real_cursor(FullscreenMode::Any, &borderless));
        assert!(!wants_real_cursor(FullscreenMode::Any, &desktop));
        assert!(!wants_real_cursor(FullscreenMode::Any, &Probe::default()));
    }

    #[test]
    fn gate_holds_immediately_and_releases_only_after_quiet_time() {
        let mut gate = Gate::default();
        let t0 = Instant::now();
        assert!(!gate.update(t0, false));
        assert!(gate.update(t0, true));
        // Kurzes Aussetzen (z. B. Alt+Tab) löst noch nicht.
        assert!(gate.update(t0 + Duration::from_millis(100), false));
        assert!(gate.update(t0 + Duration::from_millis(500), false));
        // Kommt das Vollbild zurück, beginnt die Ruhezeit von vorn.
        assert!(gate.update(t0 + Duration::from_millis(550), true));
        assert!(gate.update(t0 + Duration::from_millis(600), false));
        assert!(gate.update(t0 + Duration::from_millis(1100), false));
        assert!(!gate.update(t0 + Duration::from_millis(1250), false));
        assert!(!gate.update(t0 + Duration::from_millis(1300), false));
    }

    #[test]
    fn gate_reset_clears() {
        let mut gate = Gate::default();
        let now = Instant::now();
        gate.update(now, true);
        gate.reset();
        assert!(!gate.update(now, false));
    }
}
