//! Verwaltung der Ladevorgänge für den Ladebildschirm (reine Logik, ohne egui).
//!
//! Der Ladebildschirm darf einen Vorgang nie verlängern: es gibt keine Mindestanzeigedauer.
//! Er erscheint erst, wenn ein Vorgang länger als die eingestellte Verzögerung dauert (kurze
//! Vorgänge blitzen nicht auf) und verschwindet im selben Moment, in dem der Vorgang endet.
//! Vorgänge, die die Oberfläche blockieren werden (`immediate`), zeigen ihn sofort, weil das
//! Fenster währenddessen nicht mehr zeichnen kann.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Fortschritt, den ein Hintergrund-Thread melden kann (fertig / gesamt).
#[derive(Clone, Default)]
pub struct Progress {
    done: Arc<AtomicU32>,
    total: Arc<AtomicU32>,
}

impl Progress {
    pub fn new(total: usize) -> Self {
        let p = Self::default();
        p.total.store(total.min(u32::MAX as usize) as u32, Ordering::Relaxed);
        p
    }

    pub fn tick(&self) {
        self.done.fetch_add(1, Ordering::Relaxed);
    }

    /// 0–1, oder `None`, wenn die Gesamtzahl unbekannt ist.
    pub fn fraction(&self) -> Option<f32> {
        let total = self.total.load(Ordering::Relaxed);
        if total == 0 {
            return None;
        }
        Some((self.done.load(Ordering::Relaxed) as f32 / total as f32).clamp(0.0, 1.0))
    }
}

struct Task {
    id: u32,
    label: String,
    since: Instant,
    immediate: bool,
    progress: Option<Progress>,
}

/// Was der Ladebildschirm gerade zeigt.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadingView {
    pub label: String,
    /// 0–1 oder `None` (unbestimmt: es läuft nur ein Laufband).
    pub fraction: Option<f32>,
    /// Anzahl weiterer Vorgänge, die parallel laufen.
    pub others: usize,
    pub elapsed: f32,
}

#[derive(Default)]
pub struct Loading {
    tasks: Vec<Task>,
    next_id: u32,
}

impl Loading {
    /// Neuen Vorgang anmelden. `immediate`: sofort anzeigen (blockierende Arbeit folgt).
    pub fn begin(&mut self, label: impl Into<String>, immediate: bool) -> u32 {
        self.next_id = self.next_id.wrapping_add(1);
        let id = self.next_id;
        self.tasks.push(Task {
            id,
            label: label.into(),
            since: Instant::now(),
            immediate,
            progress: None,
        });
        id
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn set_label(&mut self, id: u32, label: impl Into<String>) {
        if let Some(task) = self.tasks.iter_mut().find(|t| t.id == id) {
            task.label = label.into();
        }
    }

    pub fn set_progress(&mut self, id: u32, progress: Progress) {
        if let Some(task) = self.tasks.iter_mut().find(|t| t.id == id) {
            task.progress = Some(progress);
        }
    }

    /// Vorgang beenden. Unbekannte Nummern werden ignoriert (doppeltes Beenden ist harmlos).
    pub fn end(&mut self, id: u32) {
        self.tasks.retain(|t| t.id != id);
    }

    pub fn is_busy(&self) -> bool {
        !self.tasks.is_empty()
    }

    /// Was jetzt angezeigt werden soll (`None` = nichts). `delay` ist die Wartezeit bis zur Anzeige.
    pub fn view(&self, now: Instant, delay: Duration) -> Option<LoadingView> {
        // Der zuletzt gestartete sichtbare Vorgang gibt die Beschriftung vor.
        let visible: Vec<&Task> = self
            .tasks
            .iter()
            .filter(|t| t.immediate || now.saturating_duration_since(t.since) >= delay)
            .collect();
        let main = visible.last()?;
        let oldest = self.tasks.iter().map(|t| t.since).min().unwrap_or(main.since);
        Some(LoadingView {
            label: main.label.clone(),
            fraction: main.progress.as_ref().and_then(Progress::fraction),
            others: self.tasks.len().saturating_sub(1),
            elapsed: now.saturating_duration_since(oldest).as_secs_f32(),
        })
    }

    /// Frühester Zeitpunkt, zu dem `view` etwas liefern könnte (für gezieltes Neuzeichnen).
    pub fn next_visible_in(&self, now: Instant, delay: Duration) -> Option<Duration> {
        self.tasks
            .iter()
            .filter(|t| !t.immediate)
            .map(|t| delay.saturating_sub(now.saturating_duration_since(t.since)))
            .filter(|d| !d.is_zero())
            .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_tasks_never_show_and_end_removes_at_once() {
        let mut l = Loading::default();
        let id = l.begin("ZIP", false);
        let now = Instant::now();
        assert!(l.is_busy());
        assert!(l.view(now, Duration::from_millis(150)).is_none(), "noch in der Karenzzeit");
        l.end(id);
        assert!(!l.is_busy());
        assert!(l.view(now + Duration::from_secs(5), Duration::ZERO).is_none(), "nach dem Ende sofort weg");
        l.end(id); // doppeltes Beenden ist harmlos
    }

    #[test]
    fn long_tasks_show_after_delay_and_immediate_shows_now() {
        let mut l = Loading::default();
        l.begin("Laden", false);
        let later = Instant::now() + Duration::from_millis(400);
        let v = l.view(later, Duration::from_millis(150)).unwrap();
        assert_eq!(v.label, "Laden");
        assert_eq!(v.fraction, None);
        assert_eq!(v.others, 0);
        let mut l = Loading::default();
        l.begin("Anwenden", true);
        assert!(l.view(Instant::now(), Duration::from_millis(900)).is_some());
        assert!(l.next_visible_in(Instant::now(), Duration::from_millis(900)).is_none());
    }

    #[test]
    fn progress_label_updates_and_multiple_tasks() {
        let mut l = Loading::default();
        let a = l.begin("A", true);
        let b = l.begin("B", true);
        let p = Progress::new(4);
        l.set_progress(b, p.clone());
        p.tick();
        p.tick();
        l.set_label(b, "B2");
        let v = l.view(Instant::now(), Duration::ZERO).unwrap();
        assert_eq!(v.label, "B2");
        assert_eq!(v.fraction, Some(0.5));
        assert_eq!(v.others, 1);
        l.end(b);
        assert_eq!(l.view(Instant::now(), Duration::ZERO).unwrap().label, "A");
        l.end(a);
        assert!(!l.is_busy());
    }

    #[test]
    fn progress_is_clamped_and_unknown_without_total() {
        let p = Progress::new(0);
        assert_eq!(p.fraction(), None);
        let p = Progress::new(2);
        for _ in 0..10 {
            p.tick();
        }
        assert_eq!(p.fraction(), Some(1.0));
    }

    #[test]
    fn next_visible_in_reports_remaining_wait() {
        let mut l = Loading::default();
        l.begin("x", false);
        let w = l.next_visible_in(Instant::now(), Duration::from_millis(200)).unwrap();
        assert!(w <= Duration::from_millis(200) && w > Duration::ZERO);
        assert!(l.next_visible_in(Instant::now() + Duration::from_secs(1), Duration::from_millis(200)).is_none());
    }
}
