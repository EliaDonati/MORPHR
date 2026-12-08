//! Oberfläche von MORPHR (egui).
//!
//! Gestaltung: ruhige, flache Flächen statt Rahmen und Trennlinien. Einstellungen stehen in
//! Gruppen (`group`); jede Zeile hat links eine kurze Beschriftung und rechts den Regler.
//! Längere Erklärungen stecken in Tooltips (Maus über die Beschriftung halten).

use super::*;
use crate::config::{hotkey_label, key_name, key_options, HOTKEY_NAMES, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN};
use crate::effects::GlowColor;
use eframe::egui::{Color32, RichText};

const ACCENT: Color32 = Color32::from_rgb(112, 120, 255);
const MINT: Color32 = Color32::from_rgb(64, 214, 168);
const DANGER: Color32 = Color32::from_rgb(214, 84, 98);
const AMBER: Color32 = Color32::from_rgb(232, 176, 72);
const TEXT: Color32 = Color32::from_rgb(228, 231, 244);
const TEXT_DIM: Color32 = Color32::from_rgb(170, 177, 202);
const MUTED: Color32 = Color32::from_rgb(120, 127, 154);
const BG: Color32 = Color32::from_rgb(12, 14, 22);
const SURFACE: Color32 = Color32::from_rgb(20, 23, 34);
const SURFACE_HI: Color32 = Color32::from_rgb(32, 37, 55);
const SURFACE_HOVER: Color32 = Color32::from_rgb(42, 48, 70);
const STAGE: Color32 = Color32::from_rgb(15, 17, 26);

/// Breite der Beschriftungsspalte in Einstellungszeilen.
const LABEL_W: f32 = 168.0;

// ---------------------------------------------------------------------------------------------
// Farb- und Textwerkzeuge
// ---------------------------------------------------------------------------------------------

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let channel = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(channel(a.r(), b.r()), channel(a.g(), b.g()), channel(a.b(), b.b()))
}

fn brighten(c: Color32, amount: u8) -> Color32 {
    Color32::from_rgb(
        c.r().saturating_add(amount),
        c.g().saturating_add(amount),
        c.b().saturating_add(amount),
    )
}

/// Breite eines Textes in Pixeln (für Chips, Tabs und Buttons, die sich dem Text anpassen).
fn text_width(ui: &egui::Ui, text: &str, size: f32) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), egui::FontId::proportional(size), TEXT)
        .size()
        .x
}

// ---------------------------------------------------------------------------------------------
// Bausteine
// ---------------------------------------------------------------------------------------------

/// Flache, abgerundete Fläche, die eine zusammengehörige Gruppe von Einstellungen trägt.
fn group<R>(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(SURFACE)
        .corner_radius(14.0)
        .inner_margin(16.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui)
        })
        .inner
}

fn title(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(16.0).strong().color(TEXT));
}

fn field_label(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).small().color(TEXT_DIM));
}

fn hint(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).small().color(MUTED));
}

fn badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.16))
        .corner_radius(10.0)
        .inner_margin(5.0)
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().strong().color(color));
        });
}

fn tile(ui: &mut egui::Ui, label: &str, value: String, color: Color32) {
    egui::Frame::new()
        .fill(STAGE)
        .corner_radius(12.0)
        .inner_margin(12.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(label).small().color(MUTED));
            ui.label(RichText::new(value).size(21.0).strong().color(color));
        });
}

/// Schalter mit Beschriftung links und Schiebeschalter rechts. Gibt `true` zurück, wenn der
/// Wert geändert wurde.
fn paint_switch(
    ui: &mut egui::Ui,
    value: &mut bool,
    label: &str,
    tip: &str,
    size: f32,
    color: Color32,
) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.0), egui::Sense::click());
    let mut changed = false;
    if response.clicked() {
        *value = !*value;
        changed = true;
    }
    let t = ui.ctx().animate_bool(response.id, *value);
    let painter = ui.painter();
    painter.text(
        rect.left_center(),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(size),
        color,
    );
    let track = egui::Rect::from_center_size(
        rect.right_center() - egui::vec2(19.0, 0.0),
        egui::vec2(38.0, 22.0),
    );
    painter.rect_filled(track, 11.0, mix(Color32::from_rgb(52, 58, 82), ACCENT, t));
    let knob = egui::pos2(track.left() + 11.0 + (track.width() - 22.0) * t, track.center().y);
    painter.circle_filled(knob, 8.0, Color32::WHITE);
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if !tip.is_empty() {
        response.on_hover_text(tip);
    }
    changed
}

/// Hauptschalter einer Gruppe (große Beschriftung).
fn switch_row(ui: &mut egui::Ui, value: &mut bool, label: &str, tip: &str) -> bool {
    paint_switch(ui, value, label, tip, 16.0, TEXT)
}

/// Nebenschalter innerhalb einer Gruppe (kleinere Beschriftung).
fn option_row(ui: &mut egui::Ui, value: &mut bool, label: &str, tip: &str) -> bool {
    paint_switch(ui, value, label, tip, 15.0, TEXT_DIM)
}

/// Kleine Auswahlfläche (Vorlagen, Modifikatortasten, Farbquellen).
fn chip(ui: &mut egui::Ui, text: &str, selected: bool) -> egui::Response {
    let width = text_width(ui, text, 14.0) + 24.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 28.0), egui::Sense::click());
    let (fill, color) = if selected {
        (ACCENT.gamma_multiply(0.24), Color32::from_rgb(196, 200, 255))
    } else if response.hovered() {
        (SURFACE_HOVER, TEXT)
    } else {
        (SURFACE_HI, TEXT_DIM)
    };
    ui.painter().rect_filled(rect, 14.0, fill);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(14.0),
        color,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Vorgaben für einen Zahlenwert als Chips; der passende Wert ist hervorgehoben.
fn preset_chips(ui: &mut egui::Ui, current: &mut f32, presets: &[(String, f32)], tolerance: f32) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (label, value) in presets {
            if chip(ui, label, (*current - *value).abs() < tolerance).clicked() {
                *current = *value;
            }
        }
    });
}

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Primary,
    Success,
    Danger,
    Quiet,
}

fn paint_button(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    text: &str,
    look: Look,
    enabled: bool,
) -> egui::Response {
    let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let (mut fill, fg) = match look {
        Look::Primary => (ACCENT, Color32::WHITE),
        Look::Success => (Color32::from_rgb(36, 160, 128), Color32::WHITE),
        Look::Danger => (Color32::from_rgb(196, 72, 88), Color32::WHITE),
        Look::Quiet => (SURFACE_HI, TEXT),
    };
    let fg = if enabled {
        fg
    } else {
        fill = SURFACE_HI;
        MUTED
    };
    if enabled && response.hovered() {
        fill = brighten(fill, 14);
    }
    ui.painter().rect_filled(rect, 12.0, fill);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(15.0),
        fg,
    );
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Button über die volle Breite.
fn action(ui: &mut egui::Ui, text: &str, look: Look, height: f32) -> egui::Response {
    let width = ui.available_width();
    paint_button(ui, egui::vec2(width, height), text, look, true)
}

/// Kleiner Button, so breit wie sein Text.
fn small_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let width = text_width(ui, text, 15.0) + 28.0;
    paint_button(ui, egui::vec2(width, 32.0), text, Look::Quiet, true)
}

/// Beschriftung einer Einstellungszeile (feste Breite, damit alle Regler untereinander stehen).
fn setting_label(ui: &mut egui::Ui, text: &str, tip: &str) {
    ui.allocate_ui_with_layout(
        egui::vec2(LABEL_W, 24.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let response = ui.label(RichText::new(text).color(TEXT_DIM));
            if !tip.is_empty() {
                response.on_hover_text(tip);
            }
        },
    );
}

/// Einstellungszeile: Beschriftung links, Regler rechts. `tip` erscheint beim Darüberfahren.
fn slider_f32(
    ui: &mut egui::Ui,
    label: &str,
    tip: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: f64,
    suffix: &str,
    decimals: usize,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        setting_label(ui, label, tip);
        ui.spacing_mut().slider_width = (ui.available_width() - 76.0).max(90.0);
        changed = ui
            .add(
                egui::Slider::new(value, range)
                    .step_by(step)
                    .suffix(suffix)
                    .fixed_decimals(decimals)
                    .trailing_fill(true),
            )
            .changed();
    });
    changed
}

fn sparkline(ui: &mut egui::Ui, values: &std::collections::VecDeque<f32>, budget_ms: f32) {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), 120.0),
        egui::Sense::hover(),
    );
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 12.0, STAGE);
    let top = rect.top() + 10.0;
    let bottom = rect.bottom() - 10.0;
    let max = values.iter().cloned().fold(budget_ms.max(1.0), f32::max) * 1.15;
    let y_of = |ms: f32| bottom - (ms / max).clamp(0.0, 1.0) * (bottom - top);
    // Linie für das Frame-Budget
    let budget_y = y_of(budget_ms);
    painter.line_segment(
        [
            egui::pos2(rect.left() + 8.0, budget_y),
            egui::pos2(rect.right() - 8.0, budget_y),
        ],
        egui::Stroke::new(1.0, AMBER.gamma_multiply(0.5)),
    );
    painter.text(
        egui::pos2(rect.right() - 10.0, budget_y - 2.0),
        egui::Align2::RIGHT_BOTTOM,
        format!("Budget {budget_ms:.1} ms"),
        egui::FontId::proportional(11.0),
        AMBER,
    );
    if values.len() >= 2 {
        let step = (rect.width() - 20.0) / (values.len() - 1) as f32;
        let points: Vec<egui::Pos2> = values
            .iter()
            .enumerate()
            .map(|(i, ms)| egui::pos2(rect.left() + 10.0 + i as f32 * step, y_of(*ms)))
            .collect();
        for pair in points.windows(2) {
            painter.line_segment([pair[0], pair[1]], egui::Stroke::new(2.0, ACCENT));
        }
    }
}

impl eframe::App for CursorApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        #[cfg(windows)]
        crate::try_set_window_icons();
        #[cfg(windows)]
        if self.live_enabled
            && self
                .background
                .as_ref()
                .is_some_and(|background| !background.live_active.load(Ordering::Relaxed))
        {
            // The overlay thread gave up (no frames). Return the original cursors.
            self.stop_live();
            self.status = "Live-Morph wurde beendet, weil das Overlay kein Bild zeichnen konnte. Die Windows-Cursor sind wieder aktiv. Details: %LOCALAPPDATA%\\MORPHR\\morphr.log".to_owned();
        }
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG;
        visuals.window_fill = Color32::from_rgb(20, 24, 39);
        visuals.extreme_bg_color = Color32::from_rgb(10, 12, 19);
        visuals.selection.bg_fill = Color32::from_rgb(96, 104, 240);
        let rounding = egui::CornerRadius::from(8.0_f32);
        for widget in [
            &mut visuals.widgets.noninteractive,
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
            &mut visuals.widgets.open,
        ] {
            widget.corner_radius = rounding;
        }
        visuals.widgets.inactive.bg_fill = SURFACE_HI;
        visuals.widgets.inactive.weak_bg_fill = SURFACE_HI;
        visuals.widgets.inactive.bg_stroke = egui::Stroke::NONE;
        visuals.widgets.hovered.bg_fill = SURFACE_HOVER;
        visuals.widgets.hovered.weak_bg_fill = SURFACE_HOVER;
        visuals.widgets.hovered.bg_stroke = egui::Stroke::NONE;
        visuals.widgets.active.bg_fill = Color32::from_rgb(96, 104, 240);
        visuals.widgets.active.weak_bg_fill = Color32::from_rgb(96, 104, 240);
        ctx.set_visuals(visuals);
        #[cfg(windows)]
        if ctx.input(|i| i.viewport().close_requested()) && self.live_enabled {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            // Give back everything only the window needs while it is hidden.
            self.texture = None;
            self.texture_dirty = true;
            self.preview_key = None;
            self.source_frame = DecodedFrame::default();
            self.source_next_frame = DecodedFrame::default();
            self.target_frame = DecodedFrame::default();
            self.target_next_frame = DecodedFrame::default();
            self.status =
                "MORPHR läuft im Hintergrund. Starte MORPHR erneut oder nutze das Tray-Symbol, um das Fenster zu öffnen."
                    .to_owned();
        }
        if self.process_memory.is_none()
            || self.last_memory_poll.elapsed() >= Duration::from_secs(1)
        {
            self.process_memory = read_process_memory();
            self.last_memory_poll = Instant::now();
        }
        self.update_perf();
        self.maybe_save_config();
        if !self.profiles_loaded {
            self.reload_profiles();
        } else if self.last_active_check.elapsed() >= Duration::from_secs(1) {
            // Markierung „aktives Profil“ aktuell halten (UI und Tray-Menü).
            self.refresh_active_profile();
            self.sync_watchdog();
        }
        self.shared.live_on.store(self.live_enabled, Ordering::Relaxed);
        if self.playing_since.is_none() {
            let wait = if self.tab == Tab::Performance {
                Duration::from_millis(250)
            } else {
                Duration::from_secs(1)
            };
            ctx.request_repaint_after(wait);
        }
        if self.asset_loader.is_some() {
            ctx.request_repaint_after(Duration::from_millis(8));
        }
        self.poll_asset_preload();

        // Befehle aus dem Tray-Menü, bevor die Einstellungen für dieses Bild gelesen werden.
        self.handle_tray_commands(&ctx);

        // Werte an den Overlay-Thread weitergeben.
        self.anim_speed = self.anim_speed.clamp(0.1, 4.0);
        self.shared
            .anim_speed_milli
            .store((self.anim_speed * 1000.0) as u32, Ordering::Relaxed);
        if let Some(background) = &self.background {
            background
                .live_fps
                .store(self.live_fps.clamp(30, 240), Ordering::Relaxed);
            self.shared.vsync.store(self.vsync, Ordering::Relaxed);
            background.live_duration_ms.store(
                (self.duration.clamp(0.03, 5.0) * 1000.0) as u32,
                Ordering::Relaxed,
            );
        }

        {
            let style = ui.style_mut();
            style.spacing.item_spacing = egui::vec2(14.0, 9.0);
            style.spacing.button_padding = egui::vec2(12.0, 6.0);
            style
                .text_styles
                .insert(egui::TextStyle::Body, egui::FontId::proportional(14.5));
            style
                .text_styles
                .insert(egui::TextStyle::Button, egui::FontId::proportional(14.5));
            style
                .text_styles
                .insert(egui::TextStyle::Small, egui::FontId::proportional(12.0));
        }

        let mut fx = self.shared.fx.lock().map(|guard| *guard).unwrap_or_default();
        let fx_before = fx;
        let mut physics = self.shared.physics.lock().map(|guard| *guard).unwrap_or_default();
        let physics_before = physics;

        let page = egui::Frame::new().fill(BG).inner_margin(20.0);
        egui::CentralPanel::default().frame(page).show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if !self.live_enabled {
                        self.ensure_pair_loaded();
                        self.render(&ctx);
                    }
                    self.draw_header(ui);
                    ui.add_space(10.0);
                    if ui.available_width() >= 900.0 {
                        ui.columns(2, |columns| {
                            self.draw_left(&mut columns[0], &fx);
                            self.draw_right(&mut columns[1], &mut fx, &mut physics);
                        });
                    } else {
                        self.draw_left(ui, &fx);
                        self.draw_right(ui, &mut fx, &mut physics);
                    }
                    ui.add_space(4.0);
                });
        });

        if fx != fx_before {
            if let Ok(mut guard) = self.shared.fx.lock() {
                *guard = fx.clamped();
            }
        }
        if physics != physics_before {
            if let Ok(mut guard) = self.shared.physics.lock() {
                *guard = physics.clamped();
            }
        }
        if self.want_open_zip {
            self.want_open_zip = false;
            self.open_zip(&ctx);
        }
    }
}

impl CursorApp {
    fn draw_header(&mut self, ui: &mut egui::Ui) {
        let paused = self.shared.paused.load(Ordering::Relaxed);
        let fps = self.shared.perf_fps_x10.load(Ordering::Relaxed) as f32 / 10.0;
        ui.horizontal(|ui| {
            let (logo, _) = ui.allocate_exact_size(egui::vec2(40.0, 28.0), egui::Sense::hover());
            let painter = ui.painter_at(logo);
            painter.circle_filled(logo.left_center() + egui::vec2(12.0, 0.0), 11.0, ACCENT);
            painter.circle_filled(
                logo.right_center() - egui::vec2(12.0, 0.0),
                11.0,
                MINT.gamma_multiply(0.85),
            );
            ui.label(RichText::new("MORPHR").size(24.0).strong().color(TEXT));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (label, color) = if self.live_enabled && paused {
                    ("PAUSIERT", AMBER)
                } else if self.live_enabled {
                    ("LIVE", MINT)
                } else {
                    ("BEREIT", MUTED)
                };
                badge(ui, label, color);
                if self.live_enabled && !paused {
                    ui.label(
                        RichText::new(format!("{:.0} FPS  ·  CPU {:.1} %", fps, self.cpu_percent))
                            .small()
                            .color(MUTED),
                    );
                }
            });
        });
    }

    fn draw_left(&mut self, ui: &mut egui::Ui, _fx: &Fx) {
        // ---- Bühne: große Vorschau des Übergangs
        let stage_width = ui.available_width();
        let stage_height = (stage_width * 0.66).clamp(230.0, 400.0);
        let (stage, _) =
            ui.allocate_exact_size(egui::vec2(stage_width, stage_height), egui::Sense::hover());
        let painter = ui.painter_at(stage);
        painter.rect_filled(stage, 16.0, STAGE);
        if let Some(texture) = &self.texture {
            let side = (stage_height - 64.0).max(60.0);
            let image_rect = egui::Rect::from_center_size(stage.center(), egui::vec2(side, side));
            // Ausschnitt um den Hotspot (Mitte der 384-px-Fläche), leicht nach rechts unten versetzt.
            let total = OUT_W as f32;
            let c = total * 0.5;
            let uv = egui::Rect::from_min_max(
                egui::pos2((c - 70.0) / total, (c - 70.0) / total),
                egui::pos2((c + 122.0) / total, (c + 122.0) / total),
            );
            painter.image(texture.id(), image_rect, uv, Color32::WHITE);
        } else {
            painter.text(
                stage.center(),
                egui::Align2::CENTER_CENTER,
                "Wähle ein Cursor-Paket,\num die Vorschau zu sehen",
                egui::FontId::proportional(15.0),
                MUTED,
            );
        }
        if !self.entries.is_empty()
            && self.source < self.entries.len()
            && self.target < self.entries.len()
        {
            let (from, to) = if self.reverse {
                (self.target, self.source)
            } else {
                (self.source, self.target)
            };
            painter.text(
                stage.left_top() + egui::vec2(16.0, 14.0),
                egui::Align2::LEFT_TOP,
                format!("VON  {}", self.entries[from].name),
                egui::FontId::proportional(12.5),
                MUTED,
            );
            painter.text(
                stage.right_top() + egui::vec2(-16.0, 14.0),
                egui::Align2::RIGHT_TOP,
                format!("NACH  {}", self.entries[to].name),
                egui::FontId::proportional(12.5),
                TEXT_DIM,
            );
            let track = egui::Rect::from_min_size(
                stage.left_bottom() + egui::vec2(16.0, -16.0),
                egui::vec2(stage_width - 32.0, 3.0),
            );
            painter.rect_filled(track, 1.5, Color32::from_rgb(34, 38, 56));
            let filled = egui::Rect::from_min_size(
                track.min,
                egui::vec2(track.width() * self.last_progress.clamp(0.0, 1.0), track.height()),
            );
            painter.rect_filled(filled, 1.5, ACCENT);
        }

        // ---- Übergang wählen
        let mut swap = false;
        let mut play = false;
        group(ui, |ui| {
            if self.entries.is_empty() {
                ui.label(
                    RichText::new("Importiere dein ZIP mit den ANI-Cursors, um loszulegen.")
                        .color(TEXT),
                );
                if action(ui, "Cursor-ZIP auswählen", Look::Primary, 42.0).clicked() {
                    self.want_open_zip = true;
                }
                return;
            }
            title(ui, "Übergang");
            ui.columns(2, |columns| {
                field_label(&mut columns[0], "Von");
                let width = columns[0].available_width();
                egui::ComboBox::from_id_salt("source-cursor")
                    .selected_text(&self.entries[self.source].name)
                    .width(width)
                    .show_ui(&mut columns[0], |ui| {
                        for (index, entry) in self.entries.iter().enumerate() {
                            ui.selectable_value(&mut self.source, index, &entry.name);
                        }
                    });
                field_label(&mut columns[1], "Nach");
                let width = columns[1].available_width();
                egui::ComboBox::from_id_salt("target-cursor")
                    .selected_text(&self.entries[self.target].name)
                    .width(width)
                    .show_ui(&mut columns[1], |ui| {
                        for (index, entry) in self.entries.iter().enumerate() {
                            ui.selectable_value(&mut self.target, index, &entry.name);
                        }
                    });
            });
            option_row(ui, &mut self.loop_preview, "Vorschau im Kreis abspielen", "");
            ui.columns(2, |columns| {
                swap = action(&mut columns[0], "⇄  Tauschen", Look::Quiet, 42.0).clicked();
                play = action(&mut columns[1], "Übergang abspielen", Look::Primary, 42.0).clicked();
            });
        });
        if swap {
            std::mem::swap(&mut self.source, &mut self.target);
        }
        if play {
            self.loop_at = None;
            self.play();
        }

        // ---- Desktop
        group(ui, |ui| {
            title(ui, "Auf dem Desktop");
            let paused = self.shared.paused.load(Ordering::Relaxed);
            if self.live_enabled {
                if action(ui, "Live-Morph stoppen", Look::Danger, 42.0).clicked() {
                    self.stop_live();
                }
                let label = if paused { "Fortsetzen" } else { "Pausieren (echter Cursor)" };
                if action(ui, label, Look::Quiet, 36.0).clicked() {
                    self.shared.paused.fetch_xor(true, Ordering::Relaxed);
                }
            } else if action(ui, "Live-Morph starten", Look::Success, 42.0).clicked() {
                self.apply_windows_cursors();
            }
            if action(ui, "Original-Cursor wiederherstellen", Look::Quiet, 36.0).clicked() {
                self.restore_windows_cursors();
            }
            if !self.status.is_empty() {
                hint(ui, &self.status);
            }
        });
    }

    fn tab_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (tab, label) in [
                (Tab::Cursor, "Cursor"),
                (Tab::Effects, "Effekte"),
                (Tab::Physics, "Physik"),
                (Tab::Profiles, "Profile"),
                (Tab::Hotkeys, "Tastenkürzel"),
                (Tab::System, "System"),
                (Tab::Performance, "Leistung"),
            ] {
                let width = text_width(ui, label, 15.0) + 22.0;
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(width, 34.0), egui::Sense::click());
                let active = self.tab == tab;
                if response.clicked() {
                    self.tab = tab;
                }
                let color = if active {
                    TEXT
                } else if response.hovered() {
                    TEXT_DIM
                } else {
                    MUTED
                };
                let painter = ui.painter();
                painter.text(
                    rect.center() - egui::vec2(0.0, 2.0),
                    egui::Align2::CENTER_CENTER,
                    label,
                    egui::FontId::proportional(15.0),
                    color,
                );
                if active {
                    let bar = egui::Rect::from_min_max(
                        egui::pos2(rect.left() + 10.0, rect.bottom() - 4.0),
                        egui::pos2(rect.right() - 10.0, rect.bottom() - 2.0),
                    );
                    painter.rect_filled(bar, 1.0, ACCENT);
                }
                response.on_hover_cursor(egui::CursorIcon::PointingHand);
            }
        });
    }

    fn draw_right(&mut self, ui: &mut egui::Ui, fx: &mut Fx, physics: &mut Physics) {
        self.tab_bar(ui);
        match self.tab {
            Tab::Cursor => self.tab_cursor(ui, fx),
            Tab::Effects => self.tab_effects(ui, fx),
            Tab::Physics => self.tab_physics(ui, physics),
            Tab::Profiles => self.tab_profiles(ui, fx, physics),
            Tab::Hotkeys => self.tab_hotkeys(ui),
            Tab::System => self.tab_system(ui, fx, physics),
            Tab::Performance => self.tab_performance(ui),
        }
    }

    fn tab_cursor(&mut self, ui: &mut egui::Ui, fx: &mut Fx) {
        group(ui, |ui| {
            title(ui, "Cursorgröße");
            slider_f32(
                ui,
                "Größe im Live-Morph",
                "Skaliert den gemorphten Cursor um den Hotspot. Die Windows-Cursorgröße bleibt unverändert.",
                &mut fx.size,
                crate::effects::SIZE_MIN..=crate::effects::SIZE_MAX,
                0.05,
                " ×",
                2,
            );
            let presets: Vec<(String, f32)> = [0.75f32, 1.0, 1.5, 2.0, 3.0]
                .iter()
                .map(|value| (format!("{value}×"), *value))
                .collect();
            preset_chips(ui, &mut fx.size, &presets, 0.01);
        });

        group(ui, |ui| {
            title(ui, "Morph-Zeit");
            slider_f32(
                ui,
                "Dauer des Übergangs",
                "Wie lange das Überblenden von einem Cursor zum nächsten dauert.",
                &mut self.duration,
                0.03..=3.0,
                0.01,
                " s",
                2,
            );
            let presets: Vec<(String, f32)> =
                [("Schnell", 0.08f32), ("Weich", 0.16), ("Fließend", 0.4), ("Langsam", 1.0)]
                    .iter()
                    .map(|(label, value)| ((*label).to_owned(), *value))
                    .collect();
            preset_chips(ui, &mut self.duration, &presets, 0.005);
        });

        group(ui, |ui| {
            title(ui, "Cursor-Animationen (.ani)");
            slider_f32(
                ui,
                "Tempo",
                "1× entspricht der in der .ani-Datei gespeicherten Bildrate.",
                &mut self.anim_speed,
                0.1..=4.0,
                0.05,
                " ×",
                2,
            );
            let presets: Vec<(String, f32)> = [0.5f32, 1.0, 1.5, 2.0]
                .iter()
                .map(|value| (format!("{value}×"), *value))
                .collect();
            preset_chips(ui, &mut self.anim_speed, &presets, 0.01);
        });

        group(ui, |ui| {
            title(ui, "Bildrate des Overlays");
            switch_row(
                ui,
                &mut self.vsync,
                "V-Sync (Bildrate = Monitor)",
                "Das Overlay wird genau so oft gezeichnet, wie der Monitor unter dem Mauszeiger Bilder anzeigt (z. B. 120 FPS nur bei 120 Hz). Spart Rechenzeit, weil keine Bilder entstehen, die nie angezeigt werden.",
            );
            if self.vsync {
                let hz = self.shared.display_hz.load(Ordering::Relaxed);
                if hz > 0 {
                    hint(ui, &format!("Erkannt: {hz} Hz → Overlay läuft mit {} FPS.", vsync_fps(hz)));
                } else {
                    hint(ui, "Bildwiederholrate noch nicht erkannt (startet mit Live-Morph); bis dahin 60 FPS.");
                }
            } else {
                ui.horizontal(|ui| {
                    setting_label(ui, "Bildrate", "Feste Anzahl Bilder pro Sekunde, unabhängig vom Monitor.");
                    ui.spacing_mut().slider_width = (ui.available_width() - 76.0).max(90.0);
                    ui.add(
                        egui::Slider::new(&mut self.live_fps, 30..=240)
                            .step_by(10.0)
                            .suffix(" FPS")
                            .trailing_fill(true),
                    );
                });
            }
        });
    }

    fn tab_effects(&mut self, ui: &mut egui::Ui, fx: &mut Fx) {
        group(ui, |ui| {
            switch_row(ui, &mut fx.shadow, "Schatten", "Schatten unter dem Cursor.");
            if fx.shadow {
                slider_f32(ui, "Deckkraft", "", &mut fx.shadow_opacity, 0.0..=1.0, 0.05, "", 2);
                slider_f32(ui, "Weichzeichnung", "", &mut fx.shadow_blur, 0.0..=12.0, 0.5, " px", 1);
                slider_f32(ui, "Versatz horizontal", "", &mut fx.shadow_dx, -12.0..=12.0, 0.5, " px", 1);
                slider_f32(ui, "Versatz vertikal", "", &mut fx.shadow_dy, -12.0..=12.0, 0.5, " px", 1);
            }
        });

        group(ui, |ui| {
            switch_row(ui, &mut fx.glow, "Cursor-Glühen", "Farbiger Schein um die Form des Cursors.");
            if fx.glow {
                field_label(ui, "Farbe");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for (mode, label) in [
                        (GlowColor::Accent, "Akzentfarbe"),
                        (GlowColor::Cursor, "Cursorfarbe"),
                        (GlowColor::Custom, "Eigene Farbe"),
                    ] {
                        if chip(ui, label, fx.glow_mode == mode).clicked() {
                            fx.glow_mode = mode;
                        }
                    }
                    if fx.glow_mode == GlowColor::Custom {
                        ui.color_edit_button_srgb(&mut fx.glow_color);
                    }
                });
                slider_f32(
                    ui,
                    "Reichweite",
                    "Wie weit der Schein reicht (bei Cursorgröße 1×). Er wächst mit der Cursorgröße.",
                    &mut fx.glow_radius,
                    crate::effects::GLOW_RADIUS_MIN..=crate::effects::GLOW_RADIUS_MAX,
                    1.0,
                    " px",
                    0,
                );
                slider_f32(
                    ui,
                    "Stärke",
                    "Deckkraft des Scheins direkt am Cursor.",
                    &mut fx.glow_intensity,
                    crate::effects::GLOW_INTENSITY_MIN..=1.0,
                    0.05,
                    "",
                    2,
                );
                hint(
                    ui,
                    "Der Schein folgt der Cursorform, auch während des Morphs. Die Cursorfarbe ist die Hauptfarbe der Füllung ohne Umriss.",
                );
            }
        });

        group(ui, |ui| {
            switch_row(
                ui,
                &mut fx.motion_blur,
                "Bewegungsunschärfe",
                "Schweif bei schneller Mausbewegung.",
            );
            if fx.motion_blur {
                slider_f32(
                    ui,
                    "Stärke",
                    "Belichtungszeit der Unschärfe.",
                    &mut fx.blur_ms,
                    5.0..=100.0,
                    1.0,
                    " ms",
                    0,
                );
                hint(ui, "In der Vorschau wird eine Mausbewegung simuliert.");
            }
        });

        group(ui, |ui| {
            switch_row(ui, &mut fx.ripple, "Klick-Wellen", "Ringe, die beim Klicken vom Mauszeiger ausgehen.");
            if fx.ripple {
                slider_f32(
                    ui,
                    "Größe",
                    "",
                    &mut fx.ripple_radius,
                    crate::effects::RIPPLE_RADIUS_MIN..=crate::effects::RIPPLE_RADIUS_MAX,
                    1.0,
                    " px",
                    0,
                );
                slider_f32(ui, "Dauer", "", &mut fx.ripple_ms, 150.0..=1500.0, 10.0, " ms", 0);
                slider_f32(ui, "Deckkraft", "", &mut fx.ripple_opacity, 0.1..=1.0, 0.05, "", 2);
                hint(
                    ui,
                    "Linksklick blau, Rechtsklick türkis. Die Wellen bleiben am Ort des Klicks, auch wenn die Maus weiterwandert, und liegen unter dem Cursor. Sie erscheinen nur auf dem Desktop (Live-Morph), nicht in der Vorschau.",
                );
            }
        });

        if small_button(ui, "Effekte zurücksetzen").clicked() {
            let size = fx.size;
            *fx = Fx::default();
            fx.size = size;
        }
    }

    fn tab_profiles(&mut self, ui: &mut egui::Ui, fx: &mut Fx, physics: &mut Physics) {
        let active = self.active_profile_name();
        let entries = self.profiles.clone();
        let mut apply: Option<(String, Profile)> = None;
        let mut delete: Option<String> = None;
        group(ui, |ui| {
            title(ui, "Profile");
            hint(
                ui,
                "Ein Profil merkt sich Effekte, Klick-Wellen, Cursor-Glühen, Physik, Morph-Zeit, Animationstempo und Bildrate – nicht Tastenkürzel oder Cursor-Auswahl. Im Tray-Menü (Rechtsklick auf das MORPHR-Symbol) schaltest du Profile direkt um.",
            );
            ui.add_space(2.0);
            for (name, profile, builtin) in &entries {
                ui.horizontal(|ui| {
                    let is_active = active.as_deref() == Some(name.as_str());
                    let color = if is_active { MINT } else { TEXT };
                    ui.label(RichText::new(name).size(15.5).color(color));
                    if is_active {
                        badge(ui, "AKTIV", MINT);
                    }
                    if *builtin {
                        ui.label(RichText::new("mitgeliefert").small().color(MUTED));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !*builtin && small_button(ui, "Löschen").clicked() {
                            delete = Some(name.clone());
                        }
                        if small_button(ui, "Anwenden").clicked() {
                            apply = Some((name.clone(), *profile));
                        }
                    });
                });
            }
        });
        if let Some((name, profile)) = apply {
            self.apply_profile(&profile);
            // Die lokalen Kopien dieses Bildes angleichen, damit sie nichts zurückschreiben.
            *fx = profile.fx.clamped();
            *physics = profile.physics.clamped();
            self.profile_message = format!("Profil „{name}“ angewendet.");
        }
        if let Some(name) = delete {
            self.delete_profile(&name);
        }

        let mut save = false;
        group(ui, |ui| {
            title(ui, "Aktuelle Einstellungen speichern");
            ui.horizontal(|ui| {
                let width = (ui.available_width() - 110.0).max(120.0);
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.profile_name_input)
                        .hint_text("Name des Profils")
                        .char_limit(40)
                        .desired_width(width),
                );
                let name_ok =
                    !crate::config::sanitize_profile_name(&self.profile_name_input).is_empty();
                let enter = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let clicked =
                    paint_button(ui, egui::vec2(96.0, 32.0), "Speichern", Look::Primary, name_ok)
                        .clicked();
                if (clicked || enter) && name_ok {
                    save = true;
                }
            });
            if !self.profile_message.is_empty() {
                hint(ui, &self.profile_message.clone());
            }
            hint(
                ui,
                "Gleicher Name überschreibt ein eigenes Profil. Die mitgelieferten Profile bleiben unverändert.",
            );
        });
        if save {
            let profile = Profile {
                fx: *fx,
                physics: *physics,
                duration: self.duration,
                anim_speed: self.anim_speed,
                fps: self.live_fps,
                vsync: self.vsync,
            }
            .clamped();
            let name = self.profile_name_input.clone();
            self.save_profile_as(&name, &profile);
        }
    }

    fn tab_physics(&mut self, ui: &mut egui::Ui, p: &mut Physics) {
        group(ui, |ui| {
            switch_row(ui, &mut p.enabled, "Cursor-Physik", "Der Cursor reagiert auf Bewegung und Klicks.");
            hint(
                ui,
                "Der Hotspot bleibt exakt unter der Maus. Das Bild neigt sich, dehnt sich in Bewegungsrichtung und federt beim Klick ein.",
            );
        });
        if !p.enabled {
            return;
        }

        group(ui, |ui| {
            title(ui, "Vorlagen");
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (name, preset) in crate::effects::PHYSICS_PRESETS {
                    let active = (p.tilt - preset.tilt).abs() < 0.01
                        && (p.stretch - preset.stretch).abs() < 0.001
                        && (p.stiffness - preset.stiffness).abs() < 0.5
                        && (p.damping - preset.damping).abs() < 0.005
                        && (p.click_squash - preset.click_squash).abs() < 0.001;
                    if chip(ui, name, active).clicked() {
                        *p = preset;
                    }
                }
            });
        });

        group(ui, |ui| {
            title(ui, "Feinabstimmung");
            slider_f32(ui, "Neigung", "Neigung bei Seitwärtsbewegung.", &mut p.tilt, 0.0..=35.0, 0.5, " °", 1);
            slider_f32(ui, "Dehnung", "Dehnung in Bewegungsrichtung.", &mut p.stretch, 0.0..=0.6, 0.01, "", 2);
            slider_f32(ui, "Federhärte", "Rückstellkraft der Feder.", &mut p.stiffness, 40.0..=600.0, 5.0, "", 0);
            slider_f32(ui, "Dämpfung", "Niedrig = der Cursor wippt nach.", &mut p.damping, 0.05..=1.2, 0.01, "", 2);
            slider_f32(ui, "Einfedern beim Klick", "", &mut p.click_squash, 0.0..=0.3, 0.01, "", 2);
        });

        group(ui, |ui| {
            title(ui, "Bewegung");
            slider_f32(
                ui,
                "Empfindlichkeit",
                "Wie stark die Mausgeschwindigkeit wirkt.",
                &mut p.sensitivity,
                0.2..=3.0,
                0.05,
                " ×",
                2,
            );
            slider_f32(
                ui,
                "Totzone",
                "Unterhalb dieser Geschwindigkeit bleibt der Cursor ruhig.",
                &mut p.deadzone,
                0.0..=800.0,
                10.0,
                " px/s",
                0,
            );
            slider_f32(
                ui,
                "Neigung senkrecht",
                "Anteil der senkrechten Bewegung an der Neigung.",
                &mut p.vertical_tilt,
                0.0..=1.0,
                0.05,
                "",
                2,
            );
            slider_f32(
                ui,
                "Richtungsfolge",
                "Wie schnell die Dehnung der Bewegungsrichtung folgt (niedrig = träge).",
                &mut p.dir_follow,
                0.05..=1.0,
                0.05,
                "",
                2,
            );
            option_row(ui, &mut p.tilt_invert, "Neigung umkehren", "");
        });

        group(ui, |ui| {
            title(ui, "Klick-Feder");
            slider_f32(
                ui,
                "Geschwindigkeit",
                "Faktor der Federhärte.",
                &mut p.click_speed,
                0.5..=4.0,
                0.1,
                " ×",
                1,
            );
            slider_f32(
                ui,
                "Dämpfung",
                "Niedrig = der Cursor wippt nach.",
                &mut p.click_bounce,
                0.1..=1.2,
                0.05,
                "",
                2,
            );
            ui.add_space(2.0);
            if small_button(ui, "Auf Vorlage „Dezent“ zurücksetzen").clicked() {
                *p = crate::effects::PHYSICS_PRESETS[0].1;
            }
            hint(ui, "Die Vorschau links simuliert Bewegung und Klicks, solange dieser Tab offen ist.");
        });
    }

    fn tab_hotkeys(&mut self, ui: &mut egui::Ui) {
        let (mut keys, mut enabled) = self
            .shared
            .hotkeys
            .lock()
            .map(|guard| *guard)
            .unwrap_or((default_hotkeys(), true));
        let before = (keys, enabled);
        let failed = self.shared.hotkey_failed.load(Ordering::Relaxed);
        let options = key_options();

        group(ui, |ui| {
            switch_row(
                ui,
                &mut enabled,
                "Globale Tastenkürzel",
                "Funktionieren überall in Windows, solange MORPHR läuft (auch im Hintergrund).",
            );
            hint(ui, "Funktionieren überall in Windows, solange MORPHR läuft (auch im Hintergrund).");
        });

        group(ui, |ui| {
            for index in 0..HOTKEY_COUNT {
                if index > 0 {
                    ui.add_space(6.0);
                }
                ui.add_enabled_ui(enabled, |ui| {
                    ui.label(RichText::new(HOTKEY_NAMES[index]).color(TEXT));
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for (bit, name) in [
                            (MOD_CONTROL, "Strg"),
                            (MOD_ALT, "Alt"),
                            (MOD_SHIFT, "Umschalt"),
                            (MOD_WIN, "Win"),
                        ] {
                            let on = keys[index].mods & bit != 0;
                            if chip(ui, name, on).clicked() {
                                keys[index].mods ^= bit;
                            }
                        }
                        egui::ComboBox::from_id_salt(("hotkey", index))
                            .selected_text(key_name(keys[index].vk))
                            .show_ui(ui, |ui| {
                                for (name, code) in &options {
                                    ui.selectable_value(&mut keys[index].vk, *code, name.as_str());
                                }
                            });
                    });
                    if enabled && failed & (1 << index) != 0 {
                        ui.label(
                            RichText::new(format!(
                                "{} ist bereits belegt oder ungültig.",
                                hotkey_label(&keys[index])
                            ))
                            .small()
                            .color(DANGER),
                        );
                    }
                });
            }
            ui.add_space(4.0);
            if small_button(ui, "Standard wiederherstellen").clicked() {
                keys = default_hotkeys();
                enabled = true;
            }
        });

        if (keys, enabled) != before {
            if let Ok(mut guard) = self.shared.hotkeys.lock() {
                *guard = (keys, enabled);
            }
            self.shared.hotkey_gen.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn tab_system(&mut self, ui: &mut egui::Ui, fx: &mut Fx, physics: &mut Physics) {
        group(ui, |ui| {
            let mut autostart = self.autostart;
            if switch_row(ui, &mut autostart, "Mit Windows starten", "Live-Morph startet beim Anmelden im Hintergrund.") {
                if set_autostart(autostart) {
                    self.autostart = autostart;
                    self.status = if autostart {
                        "Autostart aktiviert: MORPHR startet beim Anmelden im Hintergrund.".to_owned()
                    } else {
                        "Autostart deaktiviert.".to_owned()
                    };
                } else {
                    self.status = "Der Autostart-Eintrag konnte nicht geändert werden.".to_owned();
                }
            }
            hint(
                ui,
                "Beim Start ohne Fenster wird das zuletzt verwendete Cursor-Paket geladen und Live-Morph aktiviert. Das Tray-Symbol öffnet das Fenster.",
            );
        });

        group(ui, |ui| {
            title(ui, "Absturzschutz");
            if switch_row(
                ui,
                &mut self.watchdog_enabled,
                "Wächter-Prozess",
                "Ein winziger Hilfsprozess gibt dir den Mauszeiger zurück, falls MORPHR abstürzt oder beendet wird, ohne die Cursor freizugeben.",
            ) {
                self.sync_watchdog();
            }
            hint(
                ui,
                "Läuft nur, solange Live-Morph aktiv ist. Zusätzlich holt MORPHR beim nächsten Start liegengebliebene Cursor automatisch zurück.",
            );
        });

        group(ui, |ui| {
            title(ui, "Cursor-Paket");
            if self.zip_text.is_empty() {
                hint(ui, "Noch kein ZIP gewählt.");
            } else {
                hint(ui, &self.zip_text);
            }
            if small_button(ui, "Anderes Cursor-ZIP wählen …").clicked() {
                self.want_open_zip = true;
            }
        });

        group(ui, |ui| {
            title(ui, "Anzeige über Systemfenstern");
            if self.shared.desktop_blocked.load(Ordering::Relaxed) {
                ui.label(
                    RichText::new("Sicherer Desktop aktiv (UAC / Sperrbildschirm): Overlay pausiert, der echte Cursor wird gezeigt.")
                        .small()
                        .color(AMBER),
                );
            }
            if self.shared.uiaccess.load(Ordering::Relaxed) {
                ui.label(
                    RichText::new("UIAccess aktiv: Das Overlay liegt auch über Task-Manager und anderen Systemfenstern.")
                        .small()
                        .color(MINT),
                );
            } else {
                ui.label(
                    RichText::new("UIAccess nicht aktiv: Fenster der Windows-Systemebene (z. B. Task-Manager) können über dem Overlay liegen.")
                        .small()
                        .color(AMBER),
                );
                hint(
                    ui,
                    "Lösung: im Projektordner einmal  .\\uiaccess\\install-uiaccess.ps1  ausführen (siehe UIACCESS.md); danach startest du MORPHR ganz normal über die Windows-Suche. UAC-Abfragen laufen auf dem sicheren Desktop; dort pausiert MORPHR automatisch und zeigt den echten Cursor.",
                );
            }
        });

        group(ui, |ui| {
            title(ui, "Dateien");
            hint(ui, "Einstellungen und Log: %LOCALAPPDATA%\\MORPHR\\ (settings.ini, morphr.log)");
            if small_button(ui, "Alle Einstellungen zurücksetzen").clicked() {
                let keep = self.current_config();
                let mut fresh = Config::default();
                fresh.zip_path = keep.zip_path;
                fresh.source = keep.source;
                fresh.target = keep.target;
                self.apply_config(&fresh);
                *fx = fresh.fx;
                *physics = fresh.physics;
            }
            hint(ui, "MORPHR 0.2");
        });
    }

    fn tab_performance(&mut self, ui: &mut egui::Ui) {
        let fps = self.shared.perf_fps_x10.load(Ordering::Relaxed) as f32 / 10.0;
        let render_ms = self.shared.perf_render_us.load(Ordering::Relaxed) as f32 / 1000.0;
        let target_fps = if self.vsync {
            vsync_fps(self.shared.display_hz.load(Ordering::Relaxed)) as f32
        } else {
            self.live_fps.clamp(30, 240) as f32
        };
        let budget_ms = 1000.0 / target_fps;
        let load = render_ms / budget_ms * 100.0;
        group(ui, |ui| {
            title(ui, "Echtzeit-Messwerte");
            if !self.live_enabled {
                hint(ui, "Overlay-Werte erscheinen, sobald Live-Morph läuft.");
            }
            let load_color = if load > 80.0 {
                DANGER
            } else if load > 50.0 {
                AMBER
            } else {
                MINT
            };
            ui.columns(3, |columns| {
                tile(&mut columns[0], "Overlay-Takt", format!("{fps:.0} FPS"), TEXT);
                tile(&mut columns[1], "Renderzeit", format!("{render_ms:.2} ms"), TEXT);
                tile(&mut columns[2], "Frame-Budget", format!("{load:.0} %"), load_color);
            });
            let (working_set, private_bytes) = self.process_memory.unwrap_or((0, 0));
            let mib = |bytes: usize| bytes as f64 / (1024.0 * 1024.0);
            ui.columns(3, |columns| {
                tile(&mut columns[0], "CPU (gesamt)", format!("{:.1} %", self.cpu_percent), TEXT);
                tile(&mut columns[1], "RAM (Working Set)", format!("{:.0} MiB", mib(working_set)), TEXT);
                tile(&mut columns[2], "RAM (privat)", format!("{:.0} MiB", mib(private_bytes)), TEXT);
            });
        });
        group(ui, |ui| {
            title(ui, "Renderzeit pro Frame (letzte Sekunden)");
            sparkline(ui, &self.perf_hist, budget_ms);
            hint(
                ui,
                "Renderzeit = Morph + Effekte + Zeichnen eines Overlay-Bildes. Liegt sie über dem Budget, sinkt die Bildrate.",
            );
            if !self.assets.is_empty() {
                hint(
                    ui,
                    &format!("Cursorpuffer: {:.2} MiB", self.cursor_data_bytes() as f32 / (1024.0 * 1024.0)),
                );
            }
        });
    }
}
