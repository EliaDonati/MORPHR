//! Oberfläche von MORPHR (egui).
//!
//! Gestaltung: ruhige, flache Flächen statt Rahmen und Trennlinien. Einstellungen stehen in
//! Gruppen (`group`); jede Zeile hat links eine kurze Beschriftung und rechts den Regler.
//! Längere Erklärungen stecken in Tooltips (Maus über die Beschriftung halten).

use super::*;
use crate::config::{hotkey_label, key_name, key_options, HOTKEY_NAMES, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN};
use crate::comfort::{
    Comfort, IdleMode, IDLE_DELAY_MAX, IDLE_DELAY_MIN, IDLE_SPEED_MAX, IDLE_SPEED_MIN, IDLE_STRENGTH_MIN,
    SHAKE_HOLD_MAX, SHAKE_HOLD_MIN, SHAKE_SCALE_MAX, SHAKE_SCALE_MIN, SHAKE_SENS_MIN,
};
use crate::effects::{GlowColor, RippleColor, SparkColor, SparkStyle};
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

/// Schalter für alle Oberflächen-Animationen (wird jedes Bild aus der Einstellung gesetzt).
static UI_ANIMATIONS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

fn animations_on() -> bool {
    UI_ANIMATIONS.load(Ordering::Relaxed)
}

/// Dauer-Animationen (pulsierendes „LIVE“ u. Ä.) sind erlaubt und das Fenster ist im Vordergrund.
/// Jedes Bild einer Dauer-Animation zeichnet das ganze Fenster neu und kostet Grafikkarte.
static UI_AMBIENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn ambient_on() -> bool {
    animations_on() && UI_AMBIENT.load(Ordering::Relaxed)
}

/// Dauer einer Animation in Sekunden; 0, wenn Animationen ausgeschaltet sind.
fn dur(seconds: f32) -> f32 {
    if animations_on() {
        seconds
    } else {
        0.0
    }
}

/// Schnell starten, weich auslaufen.
fn ease_out_cubic(t: f32) -> f32 {
    let q = 1.0 - t.clamp(0.0, 1.0);
    1.0 - q * q * q
}

/// Wie `ease_out_cubic`, schießt aber kurz über 1 hinaus und federt zurück.
fn ease_out_back(t: f32) -> f32 {
    let q = t.clamp(0.0, 1.0) - 1.0;
    let c1 = 1.70158;
    1.0 + (c1 + 1.0) * q * q * q + c1 * q * q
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
// Einstellungssuche: Sprung zu einer Einstellung und Hervorhebung
// ---------------------------------------------------------------------------------------------
//
// Beim Zeichnen eines Tabs merken `title` und `switch_row`, in welcher Gruppe die folgenden
// Einstellungen stehen. Wurde eine Einstellung über die Suche geöffnet (`SearchFocus`), hebt der
// Baustein mit passendem Tab, passender Gruppe und passender Beschriftung sich hervor und scrollt
// ins Bild. Die Regeln für „Gruppe“ sind dieselben wie beim Erzeugen des Index
// (`settingsearch.rs`): jede Überschrift beginnt eine Gruppe; in Tabs ganz ohne Überschrift
// (Effekte) beginnt jeder Hauptschalter eine.

/// Die per Suche geöffnete Einstellung (kurz hervorgehoben).
#[derive(Clone)]
struct SearchFocus {
    tab: String,
    section: String,
    label: String,
    group: bool,
    /// `ctx.input(|i| i.time)` beim Öffnen.
    since: f64,
}

/// So lange bleibt die Hervorhebung sichtbar (Sekunden).
const SEARCH_HIGHLIGHT_SECS: f64 = 2.4;

fn search_id(name: &'static str) -> egui::Id {
    egui::Id::new(("settings_search", name))
}

/// Beginnt das Zeichnen eines Tabs: Tab merken, Gruppe zurücksetzen.
fn search_begin_tab(ctx: &egui::Context, tab_key: &str) {
    ctx.data_mut(|d| {
        d.insert_temp(search_id("tab"), tab_key.to_owned());
        d.insert_temp(search_id("section"), String::new());
        d.insert_temp(search_id("has_title"), false);
    });
}

fn search_note_title(ctx: &egui::Context, text: &str) {
    ctx.data_mut(|d| {
        d.insert_temp(search_id("section"), text.to_owned());
        d.insert_temp(search_id("has_title"), true);
    });
}

fn search_note_main_switch(ctx: &egui::Context, label: &str) {
    ctx.data_mut(|d| {
        if !d.get_temp::<bool>(search_id("has_title")).unwrap_or(false) {
            d.insert_temp(search_id("section"), label.to_owned());
        }
    });
}

/// Hebt den Baustein hervor, wenn er die per Suche geöffnete Einstellung ist.
/// `group`: `true` bei Überschriften (`title`), dort zählt die Gruppe nicht.
fn search_highlight(ui: &mut egui::Ui, label: &str, group: bool, rect: egui::Rect) {
    let ctx = ui.ctx().clone();
    let Some(focus) = ctx.data(|d| d.get_temp::<SearchFocus>(search_id("focus"))) else {
        return;
    };
    if focus.label != label || focus.group != group {
        return;
    }
    let (tab, section) = ctx.data(|d| {
        (
            d.get_temp::<String>(search_id("tab")).unwrap_or_default(),
            d.get_temp::<String>(search_id("section")).unwrap_or_default(),
        )
    });
    if focus.tab != tab || (!group && focus.section != section) {
        return;
    }
    let now = ctx.input(|i| i.time);
    let age = (now - focus.since).max(0.0);
    if age > SEARCH_HIGHLIGHT_SECS {
        return;
    }
    // Während der Tab einblendet verschiebt sich das Layout noch: kurz mitscrollen.
    if age < 0.45 {
        ui.scroll_to_rect(rect.expand(24.0), Some(egui::Align::Center));
    }
    let fade = (1.0 - ((age - 1.5) / (SEARCH_HIGHLIGHT_SECS - 1.5)).clamp(0.0, 1.0)) as f32;
    let pulse = if animations_on() { 0.65 + 0.35 * ((age * 7.0).sin() as f32) } else { 1.0 };
    let area = rect.expand2(egui::vec2(8.0, 3.0));
    ui.painter().rect_filled(area, 9.0, ACCENT.gamma_multiply(0.14 * fade));
    ui.painter().rect_stroke(
        area,
        9.0,
        egui::Stroke::new(1.6, ACCENT.gamma_multiply(pulse * fade)),
        egui::StrokeKind::Outside,
    );
    ctx.request_repaint();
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
    let response = ui.label(RichText::new(text).size(16.0).strong().color(TEXT));
    search_highlight(ui, text, true, response.rect);
    search_note_title(ui.ctx(), text);
}

fn field_label(ui: &mut egui::Ui, text: &str) {
    let response = ui.label(RichText::new(text).small().color(TEXT_DIM));
    search_highlight(ui, text, false, response.rect);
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

/// Wie `badge`, mit einem pulsierenden Punkt davor (z. B. für „LIVE“).
fn badge_pulse(ui: &mut egui::Ui, text: &str, color: Color32, pulse: bool) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.16))
        .corner_radius(10.0)
        .inner_margin(5.0)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                if pulse {
                    let (dot, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                    ui.painter().circle_filled(dot.center(), 3.0, color);
                    if ambient_on() {
                        // Ein Ring läuft nach außen und blendet aus (alle ~0,7 s).
                        let time = ui.ctx().input(|i| i.time) as f32;
                        let k = (time * 1.4).fract();
                        ui.painter().circle_stroke(
                            dot.center(),
                            3.0 + 5.0 * ease_out_cubic(k),
                            egui::Stroke::new(1.5, color.gamma_multiply(1.0 - k)),
                        );
                        ui.ctx().request_repaint_after(Duration::from_millis(33));
                    }
                }
                ui.label(RichText::new(text).small().strong().color(color));
            });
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
    search_highlight(ui, label, false, rect);
    let mut changed = false;
    if response.clicked() {
        *value = !*value;
        changed = true;
    }
    let ctx = ui.ctx().clone();
    let t = ctx.animate_bool_with_time(response.id, *value, dur(0.24));
    let hover = ctx.animate_bool_with_time(response.id.with("hover"), response.hovered(), dur(0.14));
    let down = ctx.animate_bool_with_time(
        response.id.with("down"),
        response.is_pointer_button_down_on(),
        dur(0.08),
    );
    // Der Knopf federt über das Ende hinaus (beim Ausschalten über den linken Rand).
    let travel = if !animations_on() {
        t
    } else if *value {
        ease_out_back(t)
    } else {
        1.0 - ease_out_back(1.0 - t)
    };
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
    let knob_center = egui::pos2(track.left() + 11.0 + (track.width() - 22.0) * travel, track.center().y);
    if hover > 0.01 {
        painter.circle_filled(knob_center, 8.0 + 5.0 * hover, ACCENT.gamma_multiply(0.20 * hover));
    }
    // Der Knopf streckt sich unterwegs und wird beim Drücken etwas flacher.
    let moving = (t * (1.0 - t) * 4.0).clamp(0.0, 1.0);
    let knob_size = egui::vec2(16.0 + 6.0 * moving + 2.0 * down, 16.0 - 1.5 * moving - 1.0 * down);
    painter.rect_filled(
        egui::Rect::from_center_size(knob_center, knob_size),
        knob_size.y / 2.0,
        Color32::WHITE,
    );
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if !tip.is_empty() {
        response.on_hover_text(tip);
    }
    changed
}

/// Hauptschalter einer Gruppe (große Beschriftung).
fn switch_row(ui: &mut egui::Ui, value: &mut bool, label: &str, tip: &str) -> bool {
    let changed = paint_switch(ui, value, label, tip, 16.0, TEXT);
    // Wie `title` leitet ein Hauptschalter eine Gruppe ein, wenn der Tab keine Überschriften hat.
    search_note_main_switch(ui.ctx(), label);
    changed
}

/// Nebenschalter innerhalb einer Gruppe (kleinere Beschriftung).
fn option_row(ui: &mut egui::Ui, value: &mut bool, label: &str, tip: &str) -> bool {
    paint_switch(ui, value, label, tip, 15.0, TEXT_DIM)
}

/// Kleine Auswahlfläche (Vorlagen, Modifikatortasten, Farbquellen).
fn chip(ui: &mut egui::Ui, text: &str, selected: bool) -> egui::Response {
    let width = text_width(ui, text, 14.0) + 24.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 28.0), egui::Sense::click());
    let ctx = ui.ctx().clone();
    let hover = ctx.animate_bool_with_time(response.id.with("hover"), response.hovered(), dur(0.12));
    let sel = ctx.animate_bool_with_time(response.id.with("sel"), selected, dur(0.2));
    let press = ctx.animate_bool_with_time(
        response.id.with("down"),
        response.is_pointer_button_down_on(),
        dur(0.08),
    );
    let shape = rect.shrink(1.5 * press);
    ui.painter().rect_filled(shape, 14.0, mix(SURFACE_HI, SURFACE_HOVER, hover));
    ui.painter().rect_filled(shape, 14.0, ACCENT.gamma_multiply(0.24 * sel));
    let color = mix(mix(TEXT_DIM, TEXT, hover), Color32::from_rgb(196, 200, 255), sel);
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
    search_highlight(ui, text, false, rect);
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
    let ctx = ui.ctx().clone();
    let hover = ctx.animate_bool_with_time(
        response.id.with("hover"),
        enabled && response.hovered(),
        dur(0.14),
    );
    let press = ctx.animate_bool_with_time(
        response.id.with("down"),
        enabled && response.is_pointer_button_down_on(),
        dur(0.08),
    );
    fill = mix(fill, brighten(fill, 16), hover);
    fill = mix(fill, Color32::BLACK, 0.14 * press);
    let shape = rect.shrink(1.5 * press);
    ui.painter().rect_filled(shape, 12.0, fill);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(15.0),
        fg,
    );
    // Klick-Rückmeldung: kurzes Aufblitzen und ein Ring, der von der Klickstelle nach außen läuft.
    if enabled {
        let ink = response.id.with("ink");
        let now = ctx.input(|i| i.time);
        if response.clicked() && animations_on() {
            let at = response.interact_pointer_pos().unwrap_or(rect.center());
            ctx.data_mut(|d| d.insert_temp(ink, (at.x, at.y, now)));
        }
        if let Some((px, py, started)) = ctx.data(|d| d.get_temp::<(f32, f32, f64)>(ink)) {
            let k = ((now - started) / 0.5) as f32;
            if (0.0..1.0).contains(&k) {
                let painter = ui.painter_at(rect);
                let fade = 1.0 - k;
                painter.rect_filled(
                    rect,
                    12.0,
                    Color32::from_white_alpha((fade * fade * 40.0).round() as u8),
                );
                painter.circle_stroke(
                    egui::pos2(px, py),
                    ease_out_cubic(k) * rect.width().max(rect.height()) * 0.9,
                    egui::Stroke::new(0.5 + 1.5 * fade, Color32::from_white_alpha((fade * 90.0).round() as u8)),
                );
                ctx.request_repaint();
            }
        }
    }
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Kürzt Text mit „…“, bis er in `max_width` passt.
fn fit_text(ui: &egui::Ui, text: &str, size: f32, max_width: f32) -> String {
    if text_width(ui, text, size) <= max_width {
        return text.to_owned();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while chars.len() > 1 {
        chars.pop();
        let candidate: String = chars.iter().collect::<String>() + "…";
        if text_width(ui, &candidate, size) <= max_width {
            return candidate;
        }
    }
    "…".to_owned()
}

/// Kleines Ordner-Symbol (zwei abgerundete Rechtecke: Reiter und Körper).
fn paint_folder_icon(painter: &egui::Painter, rect: egui::Rect) {
    let tab = egui::Rect::from_min_size(rect.min + egui::vec2(0.0, 1.0), egui::vec2(rect.width() * 0.42, 6.0));
    let body = egui::Rect::from_min_max(rect.min + egui::vec2(0.0, 5.0), rect.max);
    painter.rect_filled(tab, 2.0, ACCENT);
    painter.rect_filled(body, 3.0, ACCENT);
}

/// Kachel eines Cursor-Pakets mit Vorschau (Zeiger und Hand).
/// Gibt zurück: (Kachel angeklickt, „Entfernen“ angeklickt, Maus über der Kachel, „In Ordner“ angeklickt).
fn pack_tile(
    ui: &mut egui::Ui,
    pack: &crate::packs::PackInfo,
    thumbs: Option<&Vec<PackThumbTex>>,
    active: bool,
    remove_armed: bool,
) -> (bool, bool, bool, bool) {
    let size = egui::vec2(150.0, 134.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let remove_rect = egui::Rect::from_min_size(
        egui::pos2(rect.right() - 74.0, rect.bottom() - 28.0),
        egui::vec2(68.0, 22.0),
    );
    let remove = (!active).then(|| ui.interact(remove_rect, response.id.with("remove"), egui::Sense::click()));
    let move_rect = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 6.0, rect.bottom() - 28.0),
        egui::vec2(66.0, 22.0),
    );
    let mover = (!active).then(|| ui.interact(move_rect, response.id.with("move"), egui::Sense::click()));
    let ctx = ui.ctx().clone();
    let hover = ctx.animate_bool_with_time(response.id.with("hover"), response.hovered(), dur(0.12));
    let sel = ctx.animate_bool_with_time(response.id.with("sel"), active, dur(0.2));
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 12.0, ACCENT.gamma_multiply(0.7 * sel));
    painter.rect_filled(rect.shrink(1.5 * sel), 12.0, mix(SURFACE_HI, SURFACE_HOVER, hover));
    painter.rect_filled(rect.shrink(1.5 * sel), 12.0, ACCENT.gamma_multiply(0.12 * sel));
    // Vorschaubilder (Zeiger und Hand), bei Bedarf mit Platzhalter.
    let centers = [
        egui::pos2(rect.left() + rect.width() * 0.3, rect.top() + 42.0),
        egui::pos2(rect.left() + rect.width() * 0.7, rect.top() + 42.0),
    ];
    match thumbs {
        Some(list) if !list.is_empty() => {
            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            let single = [egui::pos2(rect.center().x, rect.top() + 42.0)];
            let spots: &[egui::Pos2] = if list.len() == 1 { &single } else { &centers };
            // `zip` kürzt auf die zwei Plätze: die Kachel zeigt nur Zeiger und Hand,
            // alle Cursor zeigt die Vorschau oberhalb der Kacheln.
            for (thumb, center) in list.iter().zip(spots.iter()) {
                let shown = thumb.texture.size_vec2() * 0.75;
                painter.image(thumb.texture.id(), egui::Rect::from_center_size(*center, shown), uv, Color32::WHITE);
            }
        }
        Some(_) => {
            painter.text(
                egui::pos2(rect.center().x, rect.top() + 42.0),
                egui::Align2::CENTER_CENTER,
                "keine Vorschau",
                egui::FontId::proportional(12.0),
                MUTED,
            );
        }
        None => {
            painter.text(
                egui::pos2(rect.center().x, rect.top() + 42.0),
                egui::Align2::CENTER_CENTER,
                "…",
                egui::FontId::proportional(18.0),
                MUTED,
            );
        }
    }
    let name = fit_text(ui, &pack.name, 14.5, rect.width() - 20.0);
    painter.text(
        egui::pos2(rect.center().x, rect.top() + 88.0),
        egui::Align2::CENTER_CENTER,
        name,
        egui::FontId::proportional(14.5),
        if active { TEXT } else { TEXT_DIM },
    );
    painter.text(
        egui::pos2(rect.left() + 12.0, rect.bottom() - 17.0),
        egui::Align2::LEFT_CENTER,
        format!("{:.1} MB", pack.size as f32 / 1_048_576.0),
        egui::FontId::proportional(12.0),
        MUTED,
    );
    if active {
        painter.text(
            egui::pos2(rect.right() - 12.0, rect.bottom() - 17.0),
            egui::Align2::RIGHT_CENTER,
            "AKTIV",
            egui::FontId::proportional(12.0),
            MINT,
        );
    }
    let hovered = response.hovered()
        || remove.as_ref().is_some_and(|r| r.hovered())
        || mover.as_ref().is_some_and(|r| r.hovered());
    let mut move_clicked = false;
    if let Some(mover) = mover {
        if response.hovered() || mover.hovered() || remove.as_ref().is_some_and(|r| r.hovered()) {
            let hot = mover.hovered();
            painter.rect_filled(move_rect, 8.0, if hot { ACCENT.gamma_multiply(0.35) } else { SURFACE.gamma_multiply(0.9) });
            painter.text(
                move_rect.center(),
                egui::Align2::CENTER_CENTER,
                "In Ordner",
                egui::FontId::proportional(12.0),
                if hot { TEXT } else { TEXT_DIM },
            );
        }
        move_clicked = mover.clicked();
    }
    let mut remove_clicked = false;
    if let Some(remove) = remove {
        // Nur beim Darüberfahren (oder wenn die Rückfrage offen ist) sichtbar.
        if response.hovered() || remove.hovered() || remove_armed {
            let hot = remove.hovered() || remove_armed;
            painter.rect_filled(
                remove_rect,
                8.0,
                if hot { DANGER.gamma_multiply(0.35) } else { SURFACE.gamma_multiply(0.9) },
            );
            painter.text(
                remove_rect.center(),
                egui::Align2::CENTER_CENTER,
                if remove_armed { "Sicher?" } else { "Entfernen" },
                egui::FontId::proportional(12.0),
                if hot { TEXT } else { TEXT_DIM },
            );
        }
        remove_clicked = remove.clicked();
    }
    let clicked = response.clicked() && !remove_clicked && !move_clicked;
    if !active {
        let _ = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    (clicked, remove_clicked, hovered, move_clicked)
}

/// Eine Zeile der Download-Liste: ein Paket mit allen Qualitäten.
struct OnlineRow {
    group: crate::packdl::PackGroup,
    /// Die gewählte Fassung (Qualität).
    chosen: crate::packdl::OnlinePack,
    /// Schlüssel für die gemerkte Qualität (Name in Kleinbuchstaben).
    key: String,
    strip: PreviewStrip,
    /// Ordnername für die Karte (nur in der Ansicht „Alle“).
    folder: Option<String>,
}

/// Was die Vorschau neben einem Online-Paket gerade zeigt.
enum PreviewStrip {
    /// Fertige Bilder (aus der Bibliothek oder aus dem kleinen Vorschau-Download).
    Thumbs(Vec<PackThumbTex>),
    Loading,
    /// Vorschau nicht möglich; der Grund erscheint beim Darüberfahren.
    Failed(String),
    /// Noch nicht geladen, weil die Datei groß ist: Adresse und Größe, Laden auf Klick.
    Ask(String, Option<u64>),
}

/// Zeichnet die Vorschau neben einem Online-Paket (bis zu drei Cursor). Gibt die Adresse zurück,
/// wenn der Nutzer „Vorschau“ angeklickt hat.
fn online_preview_strip(ui: &mut egui::Ui, strip: &PreviewStrip) -> Option<String> {
    const CELL: f32 = 40.0;
    const GAP: f32 = 4.0;
    const SHOWN: usize = 3;
    let width = SHOWN as f32 * CELL + (SHOWN as f32 - 1.0) * GAP;
    let size = egui::vec2(width, CELL + 4.0);
    match strip {
        PreviewStrip::Ask(url, bytes) => {
            let label = match bytes {
                Some(b) => format!("Vorschau ({:.0} MB)", *b as f32 / 1_048_576.0),
                None => "Vorschau".to_owned(),
            };
            let clicked = paint_button(ui, size, &label, Look::Quiet, true)
                .on_hover_text("Lädt kurz eine Datei, um die Cursor zu zeigen. Sie wird danach gleich wieder gelöscht.")
                .clicked();
            clicked.then(|| url.clone())
        }
        _ => {
            let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
            let painter = ui.painter_at(rect);
            match strip {
                PreviewStrip::Thumbs(list) => {
                    let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                    for (i, thumb) in list.iter().take(SHOWN).enumerate() {
                        let cell = egui::Rect::from_min_size(
                            egui::pos2(rect.left() + i as f32 * (CELL + GAP), rect.top() + 2.0),
                            egui::vec2(CELL, CELL),
                        );
                        painter.rect_filled(cell, 8.0, STAGE);
                        let tex = thumb.texture.size_vec2();
                        let scale = ((CELL - 8.0) / tex.x.max(1.0)).min((CELL - 8.0) / tex.y.max(1.0)).min(1.0);
                        painter.image(
                            thumb.texture.id(),
                            egui::Rect::from_center_size(cell.center(), tex * scale),
                            uv,
                            Color32::WHITE,
                        );
                    }
                    if list.len() > SHOWN {
                        let names: Vec<&str> = list.iter().map(|t| t.label.as_str()).filter(|l| !l.is_empty()).collect();
                        let _ = response.on_hover_text(format!("{} Cursor: {}", list.len(), names.join(", ")));
                    }
                }
                PreviewStrip::Loading => {
                    painter.rect_filled(rect, 8.0, STAGE);
                    painter.text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "lädt …",
                        egui::FontId::proportional(12.0),
                        TEXT_DIM,
                    );
                }
                PreviewStrip::Failed(reason) => {
                    painter.rect_filled(rect, 8.0, STAGE);
                    painter.text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "keine Vorschau",
                        egui::FontId::proportional(11.5),
                        TEXT_DIM,
                    );
                    let _ = response.on_hover_text(reason);
                }
                PreviewStrip::Ask(..) => {}
            }
            None
        }
    }
}

const PREVIEW_CELL: f32 = 92.0;
const PREVIEW_GAP: f32 = 8.0;
const PREVIEW_IMG: f32 = 56.0;
/// So viele Reihen hat der Vorschau-Kasten mindestens (17 Cursor passen bei normaler Breite hinein).
const PREVIEW_MIN_ROWS: usize = 3;
const PREVIEW_MAX_ROWS: usize = 8;

/// Wie viele Vorschau-Kacheln nebeneinander in `width` Pixel passen.
fn pack_preview_columns(width: f32) -> usize {
    (((width + PREVIEW_GAP) / (PREVIEW_CELL + PREVIEW_GAP)).floor().max(1.0)) as usize
}

/// Feste Höhe des Vorschau-Kastens für `count` Cursor bei der Breite `width`.
fn pack_preview_height(width: f32, count: usize) -> f32 {
    let rows = count
        .div_ceil(pack_preview_columns(width))
        .clamp(PREVIEW_MIN_ROWS, PREVIEW_MAX_ROWS);
    rows as f32 * (PREVIEW_CELL + PREVIEW_GAP) - PREVIEW_GAP
}

/// Vorschau aller Cursor eines Pakets als Raster (Bild mit Name darunter) in einem Kasten fester
/// Höhe. Der Kasten ist immer da: Ohne Auswahl (`shown` = falsch), beim Laden und ohne Vorschau
/// steht ein Hinweis darin. Würde der Platz je nach Zustand wechseln, schöbe die Vorschau die
/// Paket-Kacheln unter der Maus weg und verschwände sofort wieder.
/// `thumbs`: `None` = wird noch geladen, leer = keine Vorschau möglich.
/// `anim`: Animationen und Sekunden seit dem Darüberfahren; ohne sie stehen die Cursor still.
/// Zwischen zwei Bildern wird weich übergeblendet, damit die Bewegung mit der vollen Bildrate
/// des Bildschirms läuft. Rückgabe: ob sich etwas bewegt.
fn pack_preview_grid(
    ui: &mut egui::Ui,
    thumbs: Option<&Vec<PackThumbTex>>,
    anim: Option<(&[PackAnimTex], f32)>,
    shown: bool,
    height: f32,
) -> bool {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let list = match thumbs {
        Some(list) if !list.is_empty() => list,
        other => {
            let text = if !shown {
                "Wähle ein Cursor-Paket, um seine Cursor zu sehen."
            } else if other.is_none() {
                "Vorschau wird geladen …"
            } else {
                "Für dieses Paket ist keine Vorschau möglich."
            };
            painter.rect_filled(rect, 10.0, STAGE);
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                text,
                egui::FontId::proportional(14.0),
                MUTED,
            );
            return false;
        }
    };
    let mut moving = false;
    let columns = pack_preview_columns(width);
    let rows = (((height + PREVIEW_GAP) / (PREVIEW_CELL + PREVIEW_GAP)).floor() as usize).max(1);
    let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    for (index, thumb) in list.iter().enumerate().take(columns * rows) {
        let (column, row) = (index % columns, index / columns);
        let origin = rect.min
            + egui::vec2(
                column as f32 * (PREVIEW_CELL + PREVIEW_GAP),
                row as f32 * (PREVIEW_CELL + PREVIEW_GAP),
            );
        let cell = egui::Rect::from_min_size(origin, egui::vec2(PREVIEW_CELL, PREVIEW_CELL));
        painter.rect_filled(cell, 10.0, STAGE);
        // Bild in einen IMG×IMG-Kasten einpassen (kleine Cursor bleiben klein, nie vergrößert).
        let mut texture = &thumb.texture;
        let mut fade = None;
        if let Some((cursors, time)) = anim {
            if let Some((frame, next)) = cursors.get(index).and_then(|cursor| cursor.at(time)) {
                texture = frame;
                moving |= next.is_some();
                fade = next.filter(|(next, _)| next.id() != frame.id());
            }
        }
        let size = texture.size_vec2();
        let scale = (PREVIEW_IMG / size.x.max(1.0)).min(PREVIEW_IMG / size.y.max(1.0)).min(1.0);
        let area = egui::Rect::from_center_size(
            egui::pos2(cell.center().x, cell.top() + 8.0 + PREVIEW_IMG * 0.5),
            size * scale,
        );
        match fade {
            Some((next, mix)) => {
                // Das alte Bild blendet aus, das neue wird dazugezählt (Alpha 0 = additiv): So
                // bleibt die Deckkraft beim Überblenden erhalten und nichts flackert.
                let new = (mix * 255.0).round() as u8;
                painter.image(texture.id(), area, uv, Color32::from_white_alpha(255 - new));
                painter.image(next.id(), area, uv, Color32::from_rgba_premultiplied(new, new, new, 0));
            }
            None => {
                painter.image(texture.id(), area, uv, Color32::WHITE);
            }
        }
        if !thumb.label.is_empty() {
            let text = fit_text(ui, &thumb.label, 11.5, PREVIEW_CELL - 10.0);
            painter.text(
                egui::pos2(cell.center().x, cell.bottom() - 11.0),
                egui::Align2::CENTER_CENTER,
                text,
                egui::FontId::proportional(11.5),
                TEXT_DIM,
            );
            let id = ui.id().with(("pack-preview-cell", index));
            let _ = ui.interact(cell, id, egui::Sense::hover()).on_hover_text(&thumb.label);
        }
    }
    moving
}

/// Button über die volle Breite.
fn action(ui: &mut egui::Ui, text: &str, look: Look, height: f32) -> egui::Response {
    let width = ui.available_width();
    paint_button(ui, egui::vec2(width, height), text, look, true)
}

/// Eine Trefferzeile der Einstellungssuche: Name, Pfad („Effekte › Schatten“) und Hilfetext.
/// Gibt `true` zurück, wenn sie angeklickt wurde.
fn search_result_row(ui: &mut egui::Ui, entry: &crate::settingsearch::Entry) -> bool {
    let width = ui.available_width();
    let height = if entry.tip.is_empty() { 50.0 } else { 70.0 };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    let hover = ui.ctx().animate_bool_with_time(response.id.with("hover"), response.hovered(), dur(0.12));
    let painter = ui.painter();
    painter.rect_filled(rect, 10.0, mix(SURFACE, SURFACE_HI, hover));
    let tab = crate::settingsearch::tab_title(entry.tab);
    let path = match (entry.group, entry.section.is_empty()) {
        (true, _) => format!("{tab} · Bereich"),
        (false, true) => tab.to_owned(),
        (false, false) => format!("{tab} › {}", entry.section),
    };
    painter.text(
        rect.left_top() + egui::vec2(14.0, 10.0),
        egui::Align2::LEFT_TOP,
        fit_text(ui, entry.label, 15.5, width - 28.0),
        egui::FontId::proportional(15.5),
        TEXT,
    );
    painter.text(
        rect.left_top() + egui::vec2(14.0, 31.0),
        egui::Align2::LEFT_TOP,
        fit_text(ui, &path, 12.5, width - 28.0),
        egui::FontId::proportional(12.5),
        ACCENT,
    );
    if !entry.tip.is_empty() {
        painter.text(
            rect.left_top() + egui::vec2(14.0, 49.0),
            egui::Align2::LEFT_TOP,
            fit_text(ui, entry.tip, 12.5, width - 28.0),
            egui::FontId::proportional(12.5),
            MUTED,
        );
    }
    ui.add_space(4.0);
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Kleiner Button, so breit wie sein Text.
fn small_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let width = text_width(ui, text, 15.0) + 28.0;
    paint_button(ui, egui::vec2(width, 32.0), text, Look::Quiet, true)
}

/// Beschriftung einer Einstellungszeile (feste Breite, damit alle Regler untereinander stehen).
fn setting_label(ui: &mut egui::Ui, text: &str, tip: &str) {
    let inner = ui.allocate_ui_with_layout(
        egui::vec2(LABEL_W, 24.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let response = ui.label(RichText::new(text).color(TEXT_DIM));
            if !tip.is_empty() {
                response.on_hover_text(tip);
            }
        },
    );
    // Die ganze Zeile (Beschriftung und Regler) hervorheben, nicht nur die Beschriftung.
    let label_rect = inner.response.rect;
    let row = egui::Rect::from_min_max(label_rect.min, egui::pos2(ui.max_rect().right(), label_rect.max.y));
    search_highlight(ui, text, false, row);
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
        // Hintergrund-Lader abholen und aufgeschobene Arbeit starten (nachdem der Ladebildschirm
        // im vorigen Bild gezeichnet wurde).
        self.poll_zip_load(&ctx);
        self.poll_pair_load(&ctx);
        self.poll_pack_thumbs(&ctx);
        self.poll_pack_add(&ctx);
        self.poll_pack_online(&ctx);
        self.poll_online_previews(&ctx);
        self.sync_app_rules(&ctx);
        self.run_deferred();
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
        // Nur setzen, wenn der Stil noch nicht unserer ist (nicht in jedem Bild neu aufbauen).
        if ctx.style_of(egui::Theme::Dark).visuals.panel_fill != BG {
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
            // Für beide Systemthemen setzen, damit ein Themenwechsel den Stil nicht verliert.
            ctx.set_visuals_of(egui::Theme::Light, visuals.clone());
            ctx.set_visuals_of(egui::Theme::Dark, visuals);
        }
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
            let eco = self.shared.eco_active.load(Ordering::Relaxed);
            let wait = if self.tab == Tab::Performance && !eco {
                Duration::from_millis(250)
            } else {
                Duration::from_secs(1)
            };
            ctx.request_repaint_after(wait);
        }
        if self.asset_loader.is_some() {
            ctx.request_repaint_after(Duration::from_millis(8));
        }
        if self.loading.is_busy() {
            // Nur während etwas lädt: Spinner flüssig halten und Ergebnisse sofort abholen.
            ctx.request_repaint_after(Duration::from_millis(16));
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
            self.shared.eco_mode.store(self.eco.index(), Ordering::Relaxed);
            self.shared
                .fullscreen_mode
                .store(self.fullscreen_mode.index(), Ordering::Relaxed);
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

        UI_ANIMATIONS.store(self.ui_animations, Ordering::Relaxed);
        // Im Hintergrund oder minimiert gibt es keine Dauer-Animationen.
        self.ui_attentive = ctx.input(|i| {
            i.viewport().focused.unwrap_or(true) && !i.viewport().minimized.unwrap_or(false)
        });
        UI_AMBIENT.store(self.ui_ambient && self.ui_attentive, Ordering::Relaxed);
        // Wie viele Fensterbilder pro Sekunde entstehen? (Anzeige im Leistung-Tab)
        self.ui_frames += 1;
        let frame_window = self.ui_frame_since.elapsed();
        if frame_window >= Duration::from_secs(1) {
            self.ui_fps = self.ui_frames as f32 / frame_window.as_secs_f32();
            self.ui_frames = 0;
            self.ui_frame_since = Instant::now();
        }
        let page = egui::Frame::new().fill(BG).inner_margin(20.0);
        egui::CentralPanel::default().frame(page).show(ui, |ui| {
            // Beim Start blendet die Oberfläche weich ein.
            let since_start = ctx.input(|i| i.time) as f32;
            if animations_on() && since_start < 0.5 {
                ui.set_opacity(ease_out_cubic(since_start / 0.4));
                ctx.request_repaint();
            }
            // Schneefall hinter dem Inhalt (Schalter: System → Schneefall).
            self.paint_snow(ui);
            // Breites Fenster: Kopf fest oben, links und rechts scrollen getrennt, damit die Vorschau
            // beim Scrollen der Einstellungen sichtbar bleibt. Schmales Fenster: alles in einer Spalte.
            if ui.available_width() >= 900.0 {
                self.draw_page_top(ui, &ctx);
                ui.columns(2, |columns| {
                    egui::ScrollArea::vertical()
                        .id_salt("scroll-left")
                        .auto_shrink([false, false])
                        .show(&mut columns[0], |ui| {
                            self.draw_left(ui, &fx);
                            ui.add_space(4.0);
                        });
                    egui::ScrollArea::vertical()
                        .id_salt("scroll-right")
                        .auto_shrink([false, false])
                        .show(&mut columns[1], |ui| {
                            self.draw_right(ui, &mut fx, &mut physics);
                            ui.add_space(4.0);
                        });
                });
            } else {
                egui::ScrollArea::vertical()
                    .id_salt("scroll-page")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.draw_page_top(ui, &ctx);
                        self.draw_left(ui, &fx);
                        self.draw_right(ui, &mut fx, &mut physics);
                        ui.add_space(4.0);
                    });
            }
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
        if self.want_add_packs {
            self.want_add_packs = false;
            self.add_packs(&ctx);
        }
        if self.want_import_profiles {
            self.want_import_profiles = false;
            self.import_profiles_dialog();
        }
        if self.want_export_all_profiles {
            self.want_export_all_profiles = false;
            self.export_all_profiles_dialog();
        }
        if let Some((name, profile)) = self.want_export_profile.take() {
            self.export_profile_dialog(&name, &profile);
        }
        self.draw_loading(&ctx);
        if self.deferred.is_some() {
            // Der Ladebildschirm ist jetzt gezeichnet: im nächsten Bild darf die Arbeit laufen.
            self.deferred_ready = true;
            ctx.request_repaint();
        }
    }
}

impl CursorApp {
    /// Aktueller Stand der Versionsprüfung (Kopie, damit die Sperre nicht beim Zeichnen gehalten wird).
    /// Oberer Teil der Seite: Update-Hinweis, Einführung und Kopfzeile.
    fn draw_page_top(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        // Die Übergangs-Vorschau wird nur berechnet, solange sie sichtbar ist.
        if !self.live_enabled && self.morph_stage_visible() {
            self.ensure_pair_loaded();
            if self.pair_loader.is_none() {
                self.render(ctx);
            }
        }
        self.draw_update_banner(ui);
        self.draw_intro(ui);
        self.draw_header(ui);
        ui.add_space(10.0);
    }

    fn update_snapshot(&self) -> crate::update::UpdateState {
        self.update
            .lock()
            .map(|state| state.clone())
            .unwrap_or(crate::update::UpdateState::Idle)
    }

    fn install_snapshot(&self) -> crate::update::InstallState {
        self.update_install
            .lock()
            .map(|state| state.clone())
            .unwrap_or(crate::update::InstallState::Idle)
    }

    /// Lädt das Setup der neuesten Version herunter und startet es (siehe `update::start_install`).
    fn begin_update(&mut self, ctx: &egui::Context) {
        if let crate::update::UpdateState::Available(info) = self.update_snapshot() {
            if let Some(asset) = info.asset.clone() {
                let repaint = ctx.clone();
                crate::update::start_install(&self.update_install, asset, &info.version, move || {
                    repaint.request_repaint()
                });
            }
        }
    }

    /// Meldung ganz oben: neue Version verfügbar / Download läuft / Setup gestartet / Fehler.
    fn tab_from_key(key: &str) -> Tab {
        match key {
            "packs" => Tab::Packs,
            "effects" => Tab::Effects,
            "physics" => Tab::Physics,
            "comfort" => Tab::Comfort,
            "profiles" => Tab::Profiles,
            "hotkeys" => Tab::Hotkeys,
            "apps" => Tab::Apps,
            "system" => Tab::System,
            "performance" => Tab::Performance,
            _ => Tab::Cursor,
        }
    }

    fn finish_intro(&mut self) {
        self.intro_seen = crate::APP_VERSION.to_owned();
        self.intro = crate::intro::Mode::Off;
    }

    /// Rundgang (erster Start) oder Neuheiten (nach Update) als Karte oben im Fenster.
    /// Schneefall im Hintergrund. Aus: es wird nichts gezeichnet und nichts angefordert.
    /// Bewegt sich nur, solange das Fenster im Vordergrund ist (sonst stehen die Flocken still,
    /// ohne neues Zeichnen). Dabei etwa 30 Bilder pro Sekunde.
    fn paint_snow(&mut self, ui: &egui::Ui) {
        if !self.snow_on {
            return;
        }
        let ctx = ui.ctx().clone();
        let count = self.snow_amount.round().max(0.0) as usize;
        if self.snow.len() != count {
            self.snow.set_count(count);
        }
        if self.ui_attentive {
            let dt = ctx.input(|i| i.stable_dt).clamp(0.0, 0.1);
            self.snow.update(dt, self.snow_speed);
            ctx.request_repaint_after(Duration::from_millis(33));
        }
        // Der Seitenrand (20 px) gehört mit zum Hintergrund.
        let rect = ui.max_rect().expand(20.0);
        let painter = ui.painter_at(rect);
        let third = std::f32::consts::FRAC_PI_3;
        for flake in self.snow.flakes() {
            let (nx, ny) = self.snow.position(flake);
            let pos = egui::pos2(rect.left() + nx * rect.width(), rect.top() + ny * rect.height());
            if !rect.expand(8.0).contains(pos) {
                continue;
            }
            let color = Color32::from_rgba_unmultiplied(232, 242, 255, (flake.alpha * 255.0) as u8);
            let r = flake.radius;
            if r < 2.4 {
                painter.circle_filled(pos, r, color);
                continue;
            }
            // Eiskristall: drei Achsen, bei großen Flocken mit kleinen Seitenästen.
            let stroke = egui::Stroke::new((r * 0.22).max(1.0), color);
            for k in 0..3 {
                let a = flake.angle + k as f32 * third;
                let d = egui::vec2(a.cos(), a.sin()) * r;
                painter.line_segment([pos - d, pos + d], stroke);
            }
            if r >= 4.2 {
                let thin = egui::Stroke::new(1.0, color);
                for k in 0..6 {
                    let a = flake.angle + k as f32 * third;
                    let base = pos + egui::vec2(a.cos(), a.sin()) * (r * 0.58);
                    for side in [-1.05f32, 1.05] {
                        let b = a + side;
                        painter.line_segment([base, base + egui::vec2(b.cos(), b.sin()) * (r * 0.32)], thin);
                    }
                }
            }
            painter.circle_filled(pos, r * 0.16, color);
        }
    }

    fn draw_intro(&mut self, ui: &mut egui::Ui) {
        let mode = self.intro.clone();
        match mode {
            crate::intro::Mode::Off => {}
            crate::intro::Mode::Tour(index) => {
                let total = crate::intro::TOUR.len();
                let index = index.min(total - 1);
                let step = &crate::intro::TOUR[index];
                let last = index + 1 == total;
                let mut next = false;
                let mut back = false;
                let mut skip = false;
                egui::Frame::new()
                    .fill(ACCENT.gamma_multiply(0.16))
                    .stroke(egui::Stroke::new(1.0, ACCENT.gamma_multiply(0.6)))
                    .corner_radius(12.0)
                    .inner_margin(14.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new(format!("Rundgang · Schritt {} von {}", index + 1, total))
                                .small()
                                .color(TEXT_DIM),
                        );
                        ui.label(RichText::new(step.title).strong().size(18.0).color(TEXT));
                        ui.add_space(2.0);
                        ui.label(RichText::new(step.text).color(TEXT));
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            let width = text_width(ui, "Zurück", 15.0) + 28.0;
                            if index > 0
                                && paint_button(ui, egui::vec2(width, 32.0), "Zurück", Look::Quiet, true).clicked()
                            {
                                back = true;
                            }
                            let label = if last { "Fertig" } else { "Weiter" };
                            let width = text_width(ui, label, 15.0) + 28.0;
                            let look = if last { Look::Success } else { Look::Primary };
                            if paint_button(ui, egui::vec2(width, 32.0), label, look, true).clicked() {
                                next = true;
                            }
                            if !last {
                                let width = text_width(ui, "Überspringen", 15.0) + 28.0;
                                if paint_button(ui, egui::vec2(width, 32.0), "Überspringen", Look::Quiet, true)
                                    .clicked()
                                {
                                    skip = true;
                                }
                            }
                        });
                    });
                ui.add_space(10.0);
                if skip {
                    self.finish_intro();
                } else if next {
                    if last {
                        self.finish_intro();
                    } else {
                        self.intro = crate::intro::Mode::Tour(index + 1);
                        if let Some(key) = crate::intro::TOUR[index + 1].tab {
                            self.tab = Self::tab_from_key(key);
                        }
                    }
                } else if back {
                    self.intro = crate::intro::Mode::Tour(index - 1);
                    if let Some(key) = crate::intro::TOUR[index - 1].tab {
                        self.tab = Self::tab_from_key(key);
                    }
                }
            }
            crate::intro::Mode::WhatsNew { since } => {
                let releases = crate::intro::releases_since(&since, crate::APP_VERSION);
                let mut done = false;
                let mut tour = false;
                egui::Frame::new()
                    .fill(MINT.gamma_multiply(0.14))
                    .stroke(egui::Stroke::new(1.0, MINT.gamma_multiply(0.55)))
                    .corner_radius(12.0)
                    .inner_margin(14.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new(format!("Neu in MORPHR v{}", crate::APP_VERSION))
                                .strong()
                                .size(18.0)
                                .color(TEXT),
                        );
                        if releases.is_empty() {
                            ui.label(RichText::new("Keine neuen Einträge.").color(TEXT_DIM));
                        }
                        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                            for release in &releases {
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(format!("v{} · {}", release.version, release.title))
                                        .strong()
                                        .color(MINT),
                                );
                                for item in release.items {
                                    ui.label(RichText::new(format!("•  {item}")).color(TEXT));
                                }
                            }
                        });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            let width = text_width(ui, "Verstanden", 15.0) + 28.0;
                            if paint_button(ui, egui::vec2(width, 32.0), "Verstanden", Look::Success, true).clicked() {
                                done = true;
                            }
                            let width = text_width(ui, "Rundgang starten", 15.0) + 28.0;
                            if paint_button(ui, egui::vec2(width, 32.0), "Rundgang starten", Look::Quiet, true)
                                .clicked()
                            {
                                tour = true;
                            }
                        });
                    });
                ui.add_space(10.0);
                if tour {
                    self.intro = crate::intro::Mode::Tour(0);
                    self.tab = Tab::Cursor;
                } else if done {
                    self.finish_intro();
                }
            }
        }
    }

    fn draw_update_banner(&mut self, ui: &mut egui::Ui) {
        let install = self.install_snapshot();
        let state = self.update_snapshot();
        // Setup läuft: Live-Morph beenden, damit die echten Cursor sicher zurück sind, bevor das
        // Setup MORPHR beendet.
        if matches!(install, crate::update::InstallState::Started) && !self.update_handled {
            self.update_handled = true;
            if self.live_enabled {
                // Nach dem Neustart direkt weitermorphen.
                crate::write_resume_marker();
            }
            self.stop_live();
        }
        if !matches!(install, crate::update::InstallState::Started) {
            self.update_handled = false;
        }

        let mut start = false;
        let mut dismiss = false;
        let mut open_page: Option<String> = None;
        let mut reset_failure = false;

        let (color, title_text, detail, progress): (Color32, String, Option<String>, Option<f32>) =
            match (&install, &state) {
                (crate::update::InstallState::Downloading { done, total }, _) => {
                    let mb = |b: u64| b as f32 / 1_048_576.0;
                    let (text, fraction) = match total {
                        Some(t) if *t > 0 => (
                            format!("{:.1} von {:.1} MB", mb(*done), mb(*t)),
                            Some((*done as f32 / *t as f32).clamp(0.0, 1.0)),
                        ),
                        _ => (format!("{:.1} MB", mb(*done)), None),
                    };
                    (ACCENT, "Update wird heruntergeladen …".to_owned(), Some(text), fraction.or(Some(0.0)))
                }
                (crate::update::InstallState::Started, _) => (
                    MINT,
                    "Update wird installiert …".to_owned(),
                    Some("Bestätige die Windows-Rückfrage. MORPHR schließt sich kurz und startet danach neu.".to_owned()),
                    None,
                ),
                (crate::update::InstallState::Failed(message), _) => {
                    (DANGER, "Update nicht möglich".to_owned(), Some(message.clone()), None)
                }
                (crate::update::InstallState::Idle, crate::update::UpdateState::Available(info))
                    if !self.update_dismissed =>
                {
                    (
                        AMBER,
                        format!("Neue Version v{} verfügbar (installiert: v{})", info.version, crate::APP_VERSION),
                        None,
                        None,
                    )
                }
                _ => return,
            };
        let can_install = matches!(&state, crate::update::UpdateState::Available(i) if i.asset.is_some());
        let page = match &state {
            crate::update::UpdateState::Available(i) => i.url.clone(),
            _ => crate::update::RELEASES_URL.to_owned(),
        };
        let downloading = matches!(install, crate::update::InstallState::Downloading { .. });
        let started = matches!(install, crate::update::InstallState::Started);
        let failed = matches!(install, crate::update::InstallState::Failed(_));

        egui::Frame::new()
            .fill(color.gamma_multiply(0.16))
            .stroke(egui::Stroke::new(1.0, color.gamma_multiply(0.55)))
            .corner_radius(12.0)
            .inner_margin(12.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&title_text).strong().color(TEXT));
                        if let Some(detail) = &detail {
                            ui.label(RichText::new(detail).small().color(TEXT_DIM));
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if downloading || started {
                            return;
                        }
                        if !failed {
                            let width = text_width(ui, "Später", 15.0) + 28.0;
                            if paint_button(ui, egui::vec2(width, 32.0), "Später", Look::Quiet, true).clicked() {
                                dismiss = true;
                            }
                        } else {
                            let width = text_width(ui, "Schließen", 15.0) + 28.0;
                            if paint_button(ui, egui::vec2(width, 32.0), "Schließen", Look::Quiet, true).clicked() {
                                reset_failure = true;
                            }
                        }
                        let (label, look) = if can_install {
                            (if failed { "Erneut versuchen" } else { "Jetzt aktualisieren" }, Look::Primary)
                        } else {
                            ("Neue Version ansehen", Look::Primary)
                        };
                        let width = text_width(ui, label, 15.0) + 28.0;
                        if paint_button(ui, egui::vec2(width, 32.0), label, look, true).clicked() {
                            if can_install {
                                start = true;
                            } else {
                                open_page = Some(page.clone());
                            }
                        }
                        if failed && can_install {
                            let width = text_width(ui, "Seite öffnen", 15.0) + 28.0;
                            if paint_button(ui, egui::vec2(width, 32.0), "Seite öffnen", Look::Quiet, true).clicked() {
                                open_page = Some(page.clone());
                            }
                        }
                    });
                });
                if let Some(fraction) = progress {
                    ui.add_space(6.0);
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 6.0),
                        egui::Sense::hover(),
                    );
                    ui.painter().rect_filled(rect, 3.0, SURFACE_HI);
                    let mut filled = rect;
                    filled.set_width(rect.width() * fraction.max(0.02));
                    ui.painter().rect_filled(filled, 3.0, color);
                }
            });
        ui.add_space(10.0);

        if start {
            let ctx = ui.ctx().clone();
            self.begin_update(&ctx);
        }
        if dismiss {
            self.update_dismissed = true;
        }
        if reset_failure {
            if let Ok(mut guard) = self.update_install.lock() {
                *guard = crate::update::InstallState::Idle;
            }
        }
        if let Some(url) = open_page {
            crate::update::open_url(&url);
        }
    }

    fn draw_header(&mut self, ui: &mut egui::Ui) {
        let paused = self.shared.paused.load(Ordering::Relaxed);
        let fps = self.shared.perf_fps_x10.load(Ordering::Relaxed) as f32 / 10.0;
        let update_state = self.update_snapshot();
        ui.horizontal(|ui| {
            let (logo, logo_response) =
                ui.allocate_exact_size(egui::vec2(40.0, 28.0), egui::Sense::hover());
            // Beim Start gleiten die zwei Kreise aus der Mitte auseinander; unter der Maus
            // rücken sie zusammen und wachsen (der Morph im Logo).
            let time = ui.ctx().input(|i| i.time) as f32;
            let intro = if animations_on() { ease_out_back(time / 0.9) } else { 1.0 };
            if animations_on() && time < 1.0 {
                ui.ctx().request_repaint();
            }
            let hover = ui.ctx().animate_bool_with_time(
                egui::Id::new("logo_hover"),
                logo_response.hovered(),
                dur(0.3),
            );
            let offset = 8.0 * intro * (1.0 - 0.7 * hover);
            let radius = 11.0 + 2.0 * hover;
            let painter = ui.painter();
            painter.circle_filled(logo.center() - egui::vec2(offset, 0.0), radius, ACCENT);
            painter.circle_filled(
                logo.center() + egui::vec2(offset, 0.0),
                radius,
                MINT.gamma_multiply(0.85),
            );
            ui.label(RichText::new("MORPHR").size(24.0).strong().color(TEXT));
            ui.label(RichText::new(format!("v{}", crate::APP_VERSION)).small().color(MUTED));
            if let crate::update::UpdateState::Available(info) = &update_state {
                // Klick springt zu den Details im Tab „System“.
                let response = chip(ui, &format!("Neu: v{}", info.version), true);
                if response
                    .on_hover_text("Eine neuere Version ist auf GitHub verfügbar. Klicken für Details.")
                    .clicked()
                {
                    self.tab = Tab::System;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (label, color) = if self.live_enabled && paused {
                    ("PAUSIERT", AMBER)
                } else if self.live_enabled {
                    ("LIVE", MINT)
                } else {
                    ("BEREIT", MUTED)
                };
                badge_pulse(ui, label, color, label == "LIVE");
                if self.live_enabled && self.shared.eco_active.load(Ordering::Relaxed) {
                    badge(ui, "SPARMODUS", AMBER);
                }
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

    /// Die Übergangs-Vorschau (Von → Nach) steht nur in den Tabs, in denen man ihre Wirkung
    /// braucht. Sonst zeigt die linke Seite die Cursor des Pakets.
    fn morph_stage_visible(&self) -> bool {
        matches!(self.tab, Tab::Effects | Tab::Physics)
    }

    /// Welches Paket die Vorschau zeigt: im Pakete-Tab das unter der Maus, sonst das aktive.
    /// Rückgabe: Pfad, Name und Hinweis („aktiv“ / „unter der Maus“).
    fn pack_preview_target(&self) -> Option<(PathBuf, String, Option<(&'static str, Color32)>)> {
        let listed = |path: &PathBuf| self.packs.iter().find(|pack| pack.path == *path);
        let hover = if self.tab == Tab::Packs {
            self.pack_hover.clone().filter(|path| listed(path).is_some())
        } else {
            None
        };
        let active = self.zip_path.clone().filter(|path| listed(path).is_some());
        let path = hover.clone().or_else(|| active.clone())?;
        let name = listed(&path).map(|pack| pack.name.clone()).unwrap_or_default();
        let note = if active.as_ref() == Some(&path) {
            Some(("aktiv", MINT))
        } else if hover.as_ref() == Some(&path) {
            Some(("unter der Maus", AMBER))
        } else {
            None
        };
        Some((path, name, note))
    }

    /// Vorschau oben links: alle Cursor des Pakets als Raster. Der Kasten hat immer dieselbe
    /// Höhe (sonst sprängen die Karten darunter, wenn man im Pakete-Tab das Paket wechselt).
    fn draw_pack_stage(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if !self.packs_loaded {
            self.reload_packs(&ctx);
        } else {
            self.start_pack_thumbs(&ctx);
        }
        let target = self.pack_preview_target();
        // Animiert wird nur, solange die Maus über einer Kachel ist.
        let hovered = target
            .as_ref()
            .map(|(path, _, _)| path)
            .filter(|path| self.tab == Tab::Packs && self.pack_hover.as_ref() == Some(*path));
        let anim_time = match hovered {
            Some(path) => Some(self.update_pack_anim(&ctx, path)),
            None => {
                if let Some(anim) = self.pack_anim.as_mut() {
                    anim.since = None;
                }
                None
            }
        };
        // Dasselbe Tempo wie beim Live-Morph.
        let speed = self.anim_speed.max(0.05);
        let most = self
            .packs
            .iter()
            .filter_map(|pack| self.pack_thumbs.get(&pack.path))
            .map(|list| list.len())
            .max()
            .unwrap_or(0);
        group(ui, |ui| {
            let height = pack_preview_height(ui.available_width(), most);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Vorschau").strong().color(TEXT));
                if let Some((_, name, note)) = &target {
                    ui.label(RichText::new(fit_text(ui, name, 15.0, 260.0)).color(TEXT_DIM));
                    if let Some((text, color)) = note {
                        ui.label(RichText::new(*text).small().color(*color));
                    }
                }
            });
            let thumbs = target.as_ref().and_then(|(path, _, _)| self.pack_thumbs.get(path));
            let anim = anim_time.and_then(|time| {
                self.pack_anim.as_ref().map(|anim| (anim.cursors.as_slice(), time * speed))
            });
            if pack_preview_grid(ui, thumbs, anim, target.is_some(), height) {
                // Sofort weiterzeichnen: Die Bildrate folgt dann dem Bildschirm (VSync).
                ctx.request_repaint();
            }
        });
    }

    fn draw_left(&mut self, ui: &mut egui::Ui, _fx: &Fx) {
        // ---- Vorschau oben links: die Cursor des Pakets. Nur in den Tabs Effekte und Physik bleibt
        // die Übergangs-Bühne, weil man dort die Wirkung der Einstellungen sehen muss.
        if !self.morph_stage_visible() {
            self.draw_pack_stage(ui);
        } else {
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
            let progress = self.last_progress.clamp(0.0, 1.0);
            let tint = mix(ACCENT, MINT, progress);
            painter.rect_filled(filled, 1.5, tint);
            if progress > 0.0 && progress < 1.0 && animations_on() {
                // Leuchtender Kopf an der Spitze, der am Anfang und Ende ausblendet.
                let strength = (progress * std::f32::consts::PI).sin();
                let head = egui::pos2(filled.right(), track.center().y);
                painter.circle_filled(head, 7.0, tint.gamma_multiply(0.22 * strength));
                painter.circle_filled(head, 3.5, Color32::WHITE.gamma_multiply(0.9 * strength));
            }
        }
        }

        // ---- Übergang wählen
        let mut swap = false;
        let mut play = false;
        if self.entries.is_empty() || self.morph_stage_visible() {
        group(ui, |ui| {
            if self.entries.is_empty() {
                ui.label(
                    RichText::new("Lade ein Cursor-Paket herunter oder importiere dein ZIP mit Cursors (.ani, .cur, .ico, .png), um loszulegen.")
                        .color(TEXT),
                );
                if action(ui, "Pakete herunterladen", Look::Primary, 42.0).clicked() {
                    self.tab = Tab::Packs;
                }
                if action(ui, "Cursor-ZIP auswählen", Look::Quiet, 42.0).clicked() {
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
        }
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
                self.request_deferred(Deferred::Apply);
            }
            if action(ui, "Original-Cursor wiederherstellen", Look::Quiet, 36.0).clicked() {
                self.request_deferred(Deferred::Restore);
            }
            if !self.status.is_empty() {
                hint(ui, &self.status);
            }
        });
    }

    fn tab_bar(&mut self, ui: &mut egui::Ui) {
        let tabs = [
            (Tab::Cursor, "Cursor"),
            (Tab::Packs, "Pakete"),
            (Tab::Effects, "Effekte"),
            (Tab::Physics, "Physik"),
            (Tab::Comfort, "Komfort"),
            (Tab::Profiles, "Profile"),
            (Tab::Apps, "Apps"),
            (Tab::Hotkeys, "Tastenkürzel"),
            (Tab::System, "System"),
            (Tab::Performance, "Leistung"),
        ];
        let ctx = ui.ctx().clone();
        let current = tabs.iter().position(|(tab, _)| *tab == self.tab).unwrap_or(0);
        let mut rects: Vec<egui::Rect> = Vec::with_capacity(tabs.len());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (index, (tab, label)) in tabs.iter().enumerate() {
                let width = text_width(ui, label, 15.0) + 22.0;
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(width, 34.0), egui::Sense::click());
                if response.clicked() && self.tab != *tab {
                    // Richtung und Zeitpunkt merken: steuern Unterstreichung und Einblenden.
                    // Wichtig: die Zeit VOR `data_mut` lesen. Ein `ctx.input(..)` innerhalb von
                    // `data_mut(..)` sperrt den egui-Kontext doppelt und friert das Fenster ein.
                    let switched_at = ctx.input(|i| i.time);
                    ctx.data_mut(|d| {
                        d.insert_temp(egui::Id::new("tab_moves_right"), index > current);
                        d.insert_temp(egui::Id::new("tab_switch_at"), switched_at);
                    });
                    self.tab = *tab;
                }
                let hover = ctx.animate_bool_with_time(response.id.with("hover"), response.hovered(), dur(0.12));
                let active = ctx.animate_bool_with_time(response.id.with("active"), self.tab == *tab, dur(0.2));
                let color = mix(mix(MUTED, TEXT_DIM, hover), TEXT, active);
                ui.painter().text(
                    rect.center() - egui::vec2(0.0, 2.0 - 1.5 * (1.0 - active)),
                    egui::Align2::CENTER_CENTER,
                    label,
                    egui::FontId::proportional(15.0),
                    color,
                );
                rects.push(rect);
                response.on_hover_cursor(egui::CursorIcon::PointingHand);
            }
        });
        // Die Unterstreichung gleitet zum neuen Tab und dehnt sich dabei: die vordere Kante
        // eilt voraus, die hintere folgt (wie ein Tropfen, passend zu MORPHR).
        if let Some(target) = rects.get(current) {
            let moves_right = ctx
                .data(|d| d.get_temp::<bool>(egui::Id::new("tab_moves_right")))
                .unwrap_or(true);
            let (slow, fast) = (dur(0.30), dur(0.15));
            let (time_left, time_right) = if moves_right { (slow, fast) } else { (fast, slow) };
            let left = ctx.animate_value_with_time(egui::Id::new("tab_underline_l"), target.left() + 10.0, time_left);
            let right = ctx.animate_value_with_time(egui::Id::new("tab_underline_r"), target.right() - 10.0, time_right);
            let bar = egui::Rect::from_min_max(
                egui::pos2(left, target.bottom() - 4.0),
                egui::pos2(right.max(left + 2.0), target.bottom() - 2.0),
            );
            ui.painter().rect_filled(bar, 1.0, ACCENT);
        }
    }

    fn draw_right(&mut self, ui: &mut egui::Ui, fx: &mut Fx, physics: &mut Physics) {
        let ctx = ui.ctx().clone();
        // Die Hervorhebung einer per Suche geöffneten Einstellung läuft nach einer Weile aus.
        let now = ctx.input(|i| i.time);
        let expired = ctx
            .data(|d| d.get_temp::<SearchFocus>(search_id("focus")))
            .is_some_and(|focus| now - focus.since > SEARCH_HIGHLIGHT_SECS);
        if expired {
            ctx.data_mut(|d| d.remove::<SearchFocus>(search_id("focus")));
        }
        self.settings_search_bar(ui);
        if !self.settings_search.trim().is_empty() {
            self.settings_search_results(ui);
            return;
        }
        self.tab_bar(ui);
        // Beim Tabwechsel blendet der Inhalt ein und gleitet leicht nach oben.
        let now = ui.ctx().input(|i| i.time);
        let appear = match ui.ctx().data(|d| d.get_temp::<f64>(egui::Id::new("tab_switch_at"))) {
            Some(at) if animations_on() => (((now - at) / 0.22) as f32).clamp(0.0, 1.0),
            _ => 1.0,
        };
        if appear < 1.0 {
            let eased = ease_out_cubic(appear);
            ui.ctx().request_repaint();
            ui.set_opacity(eased);
            ui.add_space((1.0 - eased) * 14.0);
        }
        search_begin_tab(&ctx, Self::tab_key(self.tab));
        match self.tab {
            Tab::Cursor => self.tab_cursor(ui, fx),
            Tab::Packs => self.tab_packs(ui),
            Tab::Effects => self.tab_effects(ui, fx),
            Tab::Physics => self.tab_physics(ui, physics),
            Tab::Comfort => self.tab_comfort(ui, fx),
            Tab::Profiles => self.tab_profiles(ui, fx, physics),
            Tab::Apps => self.tab_apps(ui),
            Tab::Hotkeys => self.tab_hotkeys(ui),
            Tab::System => self.tab_system(ui, fx, physics),
            Tab::Performance => self.tab_performance(ui),
        }
    }

    /// Gegenstück zu `tab_from_key`: Schlüssel eines Tabs (wie in `settingsearch::TAB_TITLES`).
    fn tab_key(tab: Tab) -> &'static str {
        match tab {
            Tab::Cursor => "cursor",
            Tab::Packs => "packs",
            Tab::Effects => "effects",
            Tab::Physics => "physics",
            Tab::Comfort => "comfort",
            Tab::Profiles => "profiles",
            Tab::Apps => "apps",
            Tab::Hotkeys => "hotkeys",
            Tab::System => "system",
            Tab::Performance => "performance",
        }
    }

    /// Suchfeld über den Tabs. Strg+F springt hinein, Esc oder × leert es, Enter öffnet den ersten Treffer.
    fn settings_search_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let field_id = egui::Id::new("settings_search_field");
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
            ctx.memory_mut(|m| m.request_focus(field_id));
        }
        let mut clear = false;
        let mut open_first = false;
        ui.horizontal(|ui| {
            let clear_width = if self.settings_search.is_empty() { 0.0 } else { 36.0 };
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.settings_search)
                    .id(field_id)
                    .hint_text("Einstellungen suchen …   (Strg+F)")
                    .char_limit(60)
                    .desired_width((ui.available_width() - clear_width - 8.0).max(80.0)),
            );
            // egui gibt den Fokus bei Esc selbst ab: darum auch `lost_focus` prüfen.
            if (response.has_focus() || response.lost_focus()) && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                clear = true;
            }
            if response.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
                open_first = true;
            }
            if !self.settings_search.is_empty()
                && paint_button(ui, egui::vec2(30.0, 28.0), "×", Look::Quiet, true)
                    .on_hover_text("Suche leeren")
                    .clicked()
            {
                clear = true;
            }
        });
        ui.add_space(8.0);
        if clear {
            self.settings_search.clear();
            self.settings_search_done.clear();
            self.settings_results = crate::settingsearch::Results::default();
            return;
        }
        // Treffer nur neu berechnen, wenn sich die Eingabe geändert hat.
        if self.settings_search != self.settings_search_done {
            self.settings_results = crate::settingsearch::search(&self.settings_search);
            self.settings_search_done = self.settings_search.clone();
        }
        if open_first {
            let first = self
                .settings_results
                .exact
                .first()
                .or_else(|| self.settings_results.similar.first())
                .copied();
            if let Some(entry) = first {
                self.open_settings_hit(&ctx, entry);
            }
        }
    }

    /// Trefferliste anstelle des Tab-Inhalts: erst genaue, dann ähnliche Treffer.
    fn settings_search_results(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let exact = self.settings_results.exact.clone();
        let similar = self.settings_results.similar.clone();
        let mut open: Option<&'static crate::settingsearch::Entry> = None;
        if exact.is_empty() && similar.is_empty() {
            group(ui, |ui| {
                title(ui, "Nichts gefunden");
                hint(
                    ui,
                    &format!(
                        "Zu „{}“ gibt es keine Einstellung. Versuche ein anderes Wort, zum Beispiel Größe, Schatten, Autostart, shadow oder battery.",
                        self.settings_search.trim()
                    ),
                );
            });
            return;
        }
        if !exact.is_empty() {
            let count = exact.len();
            hint(ui, &if count == 1 { "1 Treffer".to_owned() } else { format!("{count} Treffer") });
            ui.add_space(4.0);
            for entry in &exact {
                if search_result_row(ui, entry) {
                    open = Some(entry);
                }
            }
        }
        if !similar.is_empty() {
            ui.add_space(10.0);
            let heading = if exact.is_empty() {
                "Keine genaue Übereinstimmung. Meintest du vielleicht:"
            } else {
                "Ähnliche Einstellungen"
            };
            ui.label(RichText::new(heading).color(TEXT_DIM));
            ui.add_space(4.0);
            for entry in &similar {
                if search_result_row(ui, entry) {
                    open = Some(entry);
                }
            }
        }
        if let Some(entry) = open {
            self.open_settings_hit(&ctx, entry);
        }
    }

    /// Wechselt zum Tab der Einstellung, schließt die Suche und hebt die Einstellung hervor.
    fn open_settings_hit(&mut self, ctx: &egui::Context, entry: &'static crate::settingsearch::Entry) {
        let target = Self::tab_from_key(entry.tab);
        let position = |tab: Tab| {
            crate::settingsearch::TAB_TITLES.iter().position(|(key, _)| *key == Self::tab_key(tab)).unwrap_or(0)
        };
        let moves_right = position(target) > position(self.tab);
        // Die Zeit VOR `data_mut` lesen (ein `ctx.input` innerhalb von `data_mut` friert das Fenster ein).
        let now = ctx.input(|i| i.time);
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::new("tab_moves_right"), moves_right);
            d.insert_temp(egui::Id::new("tab_switch_at"), now);
            d.insert_temp(
                search_id("focus"),
                SearchFocus {
                    tab: entry.tab.to_owned(),
                    section: entry.section.to_owned(),
                    label: entry.label.to_owned(),
                    group: entry.group,
                    since: now,
                },
            );
        });
        self.tab = target;
        self.settings_search.clear();
        self.settings_search_done.clear();
        self.settings_results = crate::settingsearch::Results::default();
        ctx.request_repaint();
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
            field_label(ui, "Verlauf");
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for ease in crate::effects::Ease::ALL {
                    if chip(ui, ease.name(), fx.ease == ease).clicked() {
                        fx.ease = ease;
                    }
                }
            });
            hint(
                ui,
                "Flott: schneller Start, weiches Ende. Sanft: langsam–schnell–langsam. Sehr sanft: noch weicher. Linear: gleichmäßig. Überschwingen: geht kurz übers Ziel und federt zurück. Schnappen: bleibt kurz stehen, dann springt die Form ins Ziel. Federn: schwingt ein- bis zweimal nach.",
            );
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
                        (GlowColor::Cursor, "Cursorfarbe (laufend)"),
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
                if fx.glow_mode == GlowColor::Cursor {
                    slider_f32(
                        ui,
                        "Farbträgheit",
                        "Wie weich die Scheinfarbe der Cursorfarbe folgt, z. B. bei animierten Cursorn und beim Morphen. 0 = springt sofort, höher = gleitet langsam.",
                        &mut fx.glow_follow_ms,
                        0.0..=crate::effects::GLOW_FOLLOW_MS_MAX,
                        10.0,
                        " ms",
                        0,
                    );
                }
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
            switch_row(
                ui,
                &mut fx.sparks,
                "Funken-Schweif",
                "Kleine Funken oder Sterne, die der Cursor bei schneller Bewegung hinterlässt.",
            );
            if fx.sparks {
                field_label(ui, "Form");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for style in SparkStyle::ALL {
                        if chip(ui, style.name(), fx.spark_style == style).clicked() {
                            fx.spark_style = style;
                        }
                    }
                });
                field_label(ui, "Farbe");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for color in SparkColor::ALL {
                        if chip(ui, color.name(), fx.spark_color == color).clicked() {
                            fx.spark_color = color;
                        }
                    }
                    if fx.spark_color == SparkColor::Custom {
                        ui.color_edit_button_srgb(&mut fx.spark_custom);
                    }
                });
                slider_f32(
                    ui,
                    "Dichte",
                    "Wie viele Funken entstehen.",
                    &mut fx.spark_amount,
                    crate::effects::SPARK_AMOUNT_MIN..=1.0,
                    0.05,
                    "",
                    2,
                );
                slider_f32(
                    ui,
                    "Lebensdauer",
                    "Wie lange ein Funke sichtbar bleibt.",
                    &mut fx.spark_ms,
                    crate::effects::SPARK_MS_MIN..=crate::effects::SPARK_MS_MAX,
                    10.0,
                    " ms",
                    0,
                );
                slider_f32(
                    ui,
                    "Größe",
                    "",
                    &mut fx.spark_size,
                    crate::effects::SPARK_SIZE_MIN..=crate::effects::SPARK_SIZE_MAX,
                    0.05,
                    "×",
                    2,
                );
                hint(
                    ui,
                    "Funken entstehen ab etwa 350 Pixeln pro Sekunde und bleiben am Ort, während der Cursor weiterzieht; je schneller, desto mehr. Der Schweif ist auf rund 190 Pixel Länge begrenzt (Größe der Overlay-Fläche) und blendet zum Rand hin aus. Er erscheint nur auf dem Desktop (Live-Morph), nicht in der Vorschau.",
                );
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
                field_label(ui, "Farbe");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for color in RippleColor::ALL {
                        if chip(ui, color.name(), fx.ripple_color == color).clicked() {
                            fx.ripple_color = color;
                        }
                    }
                });
                if fx.ripple_color == RippleColor::Custom {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Linksklick").small().color(TEXT_DIM));
                        ui.color_edit_button_srgb(&mut fx.ripple_left);
                        ui.add_space(12.0);
                        ui.label(RichText::new("Rechtsklick").small().color(TEXT_DIM));
                        ui.color_edit_button_srgb(&mut fx.ripple_right);
                    });
                }
                let color_hint = match fx.ripple_color {
                    RippleColor::Classic => "Standard: Linksklick blau, Rechtsklick türkis.",
                    RippleColor::Cursor => "Die Wellen übernehmen die Hauptfarbe des Cursors im Moment des Klicks. Der Rechtsklick ist eine hellere bzw. dunklere Variante davon.",
                    RippleColor::Custom => "Eigene Farben für Links- und Rechtsklick.",
                };
                hint(ui, color_hint);
                hint(
                    ui,
                    "Die Wellen bleiben am Ort des Klicks, auch wenn die Maus weiterwandert, und liegen unter dem Cursor. Sie erscheinen nur auf dem Desktop (Live-Morph), nicht in der Vorschau.",
                );
            }
        });

        if small_button(ui, "Effekte zurücksetzen").clicked() {
            let size = fx.size;
            *fx = Fx::recommended();
            fx.size = size;
        }
    }

    fn tab_profiles(&mut self, ui: &mut egui::Ui, fx: &mut Fx, physics: &mut Physics) {
        let active = self.active_profile_name();
        let entries = self.profiles.clone();
        let mut apply: Option<(String, Profile)> = None;
        let mut delete: Option<String> = None;
        let mut export: Option<(String, Profile)> = None;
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
                        if small_button(ui, "Exportieren").clicked() {
                            export = Some((name.clone(), *profile));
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
        if export.is_some() {
            self.want_export_profile = export;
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

        group(ui, |ui| {
            title(ui, "Teilen: Export und Import");
            hint(
                ui,
                "Ein exportiertes Profil ist eine kleine .ini-Datei, die du verschicken kannst. Beim Import wird jede Datei als eigenes Profil gespeichert (bei gleichem Namen als „Name (2)“); vorhandene Profile werden nie überschrieben. Aus fremden Dateien werden nur Effekte, Physik, Komfort, Morph-Zeit, Tempo und Bildrate gelesen, nie Tastenkürzel oder Dateipfade.",
            );
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if small_button(ui, "Aktuelle Einstellungen exportieren …").clicked() {
                    let name = self
                        .active_profile_name()
                        .unwrap_or_else(|| "Meine Einstellungen".to_owned());
                    let profile = Profile {
                        fx: *fx,
                        physics: *physics,
                        duration: self.duration,
                        anim_speed: self.anim_speed,
                        fps: self.live_fps,
                        vsync: self.vsync,
                    }
                    .clamped();
                    self.want_export_profile = Some((name, profile));
                }
                if small_button(ui, "Profile importieren …").clicked() {
                    self.want_import_profiles = true;
                }
                if small_button(ui, "Alle eigenen exportieren …").clicked() {
                    self.want_export_all_profiles = true;
                }
            });
        });
    }

    fn tab_apps(&mut self, ui: &mut egui::Ui) {
        if !self.profiles_loaded {
            self.reload_profiles();
        }
        if !self.packs_loaded {
            self.reload_pack_list();
        }
        let profile_names: Vec<String> = self.profiles.iter().map(|(name, _, _)| name.clone()).collect();
        let pack_names: Vec<String> = self.packs.iter().map(|pack| pack.name.clone()).collect();
        let active_exe = self.app_rule_active.as_ref().map(|active| active.rule.exe.clone());
        let recent = self.app_recent.clone();
        let mut remove: Option<usize> = None;
        let mut add = false;
        let mut pick: Option<String> = None;

        group(ui, |ui| {
            title(ui, "Pro-App-Regeln");
            switch_row(
                ui,
                &mut self.app_rules_enabled,
                "Profil oder Paket je Programm wechseln",
                "Standardmäßig aus. Wirkt nur bei laufendem Live-Morph.",
            );
            hint(
                ui,
                "Ist ein Programm aus der Liste im Vordergrund (z. B. ein Spiel oder Zeichenprogramm), stellt MORPHR das gewählte Profil und/oder Cursor-Paket ein. Wechselst du zu einem anderen Programm, kommt alles wieder so zurück, wie es vorher war. Von Hand geänderte Werte bleiben dabei erhalten. MORPHR fragt das aktive Programm nur ab, solange diese Funktion an ist und Live-Morph läuft (etwa dreimal pro Sekunde).",
            );
            if self.app_rules_enabled && !self.live_enabled {
                hint(ui, "Wartet: Starte Live-Morph, dann greifen die Regeln.");
            }
            if !self.app_rules_message.is_empty() {
                hint(ui, &self.app_rules_message.clone());
            }
        });

        group(ui, |ui| {
            title(ui, "Regeln");
            if self.app_rules.is_empty() {
                hint(ui, "Noch keine Regeln. Füge unten ein Programm hinzu.");
            }
            for (index, rule) in self.app_rules.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&rule.exe).size(15.0).color(TEXT));
                    if active_exe.as_deref() == Some(rule.exe.as_str()) {
                        badge(ui, "AKTIV", MINT);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(RichText::new("Profil").color(TEXT_DIM));
                    let shown = match &rule.profile {
                        None => "– unverändert –".to_owned(),
                        Some(name) if profile_names.contains(name) => name.clone(),
                        Some(name) => format!("{name} (fehlt)"),
                    };
                    egui::ComboBox::from_id_salt(("rule-profile", index))
                        .selected_text(shown)
                        .width(150.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut rule.profile, None, "– unverändert –");
                            for name in &profile_names {
                                ui.selectable_value(&mut rule.profile, Some(name.clone()), name);
                            }
                        });
                    ui.label(RichText::new("Paket").color(TEXT_DIM));
                    let shown = match &rule.pack {
                        None => "– unverändert –".to_owned(),
                        Some(name) if pack_names.contains(name) => name.clone(),
                        Some(name) => format!("{name} (fehlt)"),
                    };
                    egui::ComboBox::from_id_salt(("rule-pack", index))
                        .selected_text(shown)
                        .width(150.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut rule.pack, None, "– unverändert –");
                            for name in &pack_names {
                                ui.selectable_value(&mut rule.pack, Some(name.clone()), name);
                            }
                        });
                    if small_button(ui, "Entfernen").clicked() {
                        remove = Some(index);
                    }
                });
                if !rule.does_something() {
                    hint(ui, "Wähle ein Profil und/oder ein Paket, sonst passiert bei dieser Regel nichts.");
                }
                ui.add_space(6.0);
            }
        });

        group(ui, |ui| {
            title(ui, "Programm hinzufügen");
            ui.horizontal(|ui| {
                let width = (ui.available_width() - 130.0).max(120.0);
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.app_rule_input)
                        .hint_text("z. B. krita.exe")
                        .char_limit(64)
                        .desired_width(width),
                );
                let ok = crate::apprules::normalize_exe(&self.app_rule_input).is_some();
                let enter = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let clicked =
                    paint_button(ui, egui::vec2(120.0, 32.0), "Hinzufügen", Look::Primary, ok).clicked();
                if (clicked || enter) && ok {
                    add = true;
                }
            });
            if recent.is_empty() {
                hint(
                    ui,
                    "Tipp: Wechsle kurz in das Programm und wieder zu MORPHR, dann erscheint es hier zum Anklicken.",
                );
            } else {
                hint(ui, "Zuletzt aktive Programme (anklicken zum Übernehmen):");
                ui.horizontal_wrapped(|ui| {
                    for exe in &recent {
                        if chip(ui, exe, false).clicked() {
                            pick = Some(exe.clone());
                        }
                    }
                });
            }
            hint(
                ui,
                "Der Name ist der Dateiname des Programms, den auch der Task-Manager zeigt. Manche Store-Apps erscheinen unter einem anderen Namen. Geschützte Programme (z. B. mit Anti-Cheat) lassen sich unter Umständen nicht erkennen.",
            );
        });

        if add {
            match crate::apprules::add_rule(&mut self.app_rules, &self.app_rule_input) {
                Ok(_) => {
                    self.app_rule_input.clear();
                    self.app_rules_message =
                        "Regel hinzugefügt. Wähle jetzt ein Profil und/oder Paket.".to_owned();
                }
                Err(message) => self.app_rules_message = message.to_owned(),
            }
        }
        if let Some(exe) = pick {
            self.app_rule_input = exe;
        }
        if let Some(index) = remove {
            if index < self.app_rules.len() {
                self.app_rules.remove(index);
            }
        }
    }

    fn tab_packs(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if !self.packs_loaded {
            self.reload_packs(&ctx);
        } else {
            self.start_pack_thumbs(&ctx);
        }
        let packs = self.packs.clone();
        let active = self.zip_path.clone();
        let busy = self.zip_loader.is_some() || self.pack_add.is_some();
        let mut switch_to: Option<PathBuf> = None;
        let mut remove: Option<PathBuf> = None;
        let mut add = false;
        // Die Vorschau der Cursor steht links (`draw_pack_stage`) und zeigt das Paket unter der Maus.
        // Welche Kachel die Maus trifft, wissen wir erst beim Zeichnen: Bei Änderung wird am Ende
        // neu gezeichnet (ein Bild Verzögerung, nicht sichtbar).
        let mut hovered_now: Option<PathBuf> = None;

        // Suchfeld: filtert die Pakete in deiner Bibliothek und die Liste zum Herunterladen.
        let mut clear_search = false;
        ui.horizontal(|ui| {
            let clear_width = if self.pack_search.is_empty() { 0.0 } else { 36.0 };
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.pack_search)
                    .hint_text("Pakete suchen …")
                    .char_limit(60)
                    .desired_width((ui.available_width() - clear_width - 8.0).max(80.0)),
            );
            if (response.has_focus() || response.lost_focus()) && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                clear_search = true;
            }
            if !self.pack_search.is_empty()
                && paint_button(ui, egui::vec2(30.0, 28.0), "×", Look::Quiet, true)
                    .on_hover_text("Suche leeren")
                    .clicked()
            {
                clear_search = true;
            }
        });
        if clear_search {
            self.pack_search.clear();
        }
        let query = self.pack_search.trim().to_owned();
        ui.add_space(8.0);
        // Mit Suchbegriff wird die ganze Bibliothek durchsucht, sonst nur der geöffnete Ordner.
        let searching_library = !query.is_empty();
        let current_folder = self.pack_folder.clone();
        let visible_packs: Vec<crate::packs::PackInfo> = packs
            .iter()
            .filter(|p| crate::packdl::matches_query(&p.name, &query))
            .filter(|p| searching_library || p.folder == current_folder)
            .cloned()
            .collect();
        let folder_rows: Vec<(String, usize)> = if searching_library || !current_folder.is_empty() {
            Vec::new()
        } else {
            self.pack_folders
                .iter()
                .map(|name| (name.clone(), packs.iter().filter(|p| &p.folder == name).count()))
                .collect()
        };
        let all_folders = self.pack_folders.clone();
        let moving = self.pack_moving.clone();
        let mut new_name = self.pack_new_folder.clone();
        let mut open_folder: Option<String> = None;
        let mut leave_folder = false;
        let mut make_folder = false;
        let mut delete_folder: Option<String> = None;
        let mut start_move: Option<PathBuf> = None;
        let mut move_to: Option<(PathBuf, String)> = None;
        let mut cancel_move = false;
        group(ui, |ui| {
            title(ui, "Cursor-Pakete");
            hint(
                ui,
                "Jedes Paket ist ein ZIP mit Cursors (.ani, .cur, .ico, .png). MORPHR speichert eine Kopie (die Originale kannst du löschen) und merkt sich das gewählte Paket auch für den Autostart. Ein Klick auf eine Kachel wechselt das Paket; läuft Live-Morph, wird es mit den neuen Cursorn automatisch neu angewendet. Fährst du mit der Maus über eine Kachel, zeigt die Vorschau links die Cursor dieses Pakets mit ihren Animationen.",
            );
            hint(
                ui,
                "Ordnen: Mit „In Ordner“ (erscheint beim Darüberfahren) verschiebst du ein Paket in einen Ordner. Das aktive Paket lässt sich erst nach einem Wechsel verschieben.",
            );
            ui.add_space(4.0);
            // Ordnerleiste: zurück aus einem Ordner bzw. neuen Ordner anlegen.
            if !current_folder.is_empty() && !searching_library {
                ui.horizontal(|ui| {
                    let width = text_width(ui, "Zurück", 15.0) + 28.0;
                    if paint_button(ui, egui::vec2(width, 30.0), "Zurück", Look::Quiet, true).clicked() {
                        leave_folder = true;
                    }
                    ui.label(RichText::new(format!("Bibliothek / {current_folder}")).color(TEXT_DIM));
                });
                ui.add_space(4.0);
            } else if !searching_library {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut new_name)
                            .hint_text("Neuer Ordner …")
                            .char_limit(40)
                            .desired_width(180.0),
                    );
                    let width = text_width(ui, "Ordner anlegen", 15.0) + 28.0;
                    if paint_button(ui, egui::vec2(width, 30.0), "Ordner anlegen", Look::Quiet, !new_name.trim().is_empty())
                        .clicked()
                    {
                        make_folder = true;
                    }
                });
                ui.add_space(4.0);
            } else {
                hint(ui, "Die Suche durchsucht alle Ordner deiner Bibliothek.");
            }
            // Verschieben: Zielordner wählen.
            if let Some(path) = &moving {
                let current = packs.iter().find(|p| &p.path == path).map(|p| (p.name.clone(), p.folder.clone()));
                egui::Frame::new()
                    .fill(ACCENT.gamma_multiply(0.14))
                    .stroke(egui::Stroke::new(1.0, ACCENT.gamma_multiply(0.5)))
                    .corner_radius(10.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let (name, at) = current.clone().unwrap_or_default();
                        ui.label(RichText::new(format!("„{name}“ verschieben nach:")).strong().color(TEXT));
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if chip(ui, "Hauptordner", at.is_empty()).clicked() && !at.is_empty() {
                                move_to = Some((path.clone(), String::new()));
                            }
                            for folder in &all_folders {
                                if chip(ui, folder, &at == folder).clicked() && &at != folder {
                                    move_to = Some((path.clone(), folder.clone()));
                                }
                            }
                            let width = text_width(ui, "Abbrechen", 14.0) + 24.0;
                            if paint_button(ui, egui::vec2(width, 28.0), "Abbrechen", Look::Quiet, true).clicked() {
                                cancel_move = true;
                            }
                        });
                        if all_folders.is_empty() {
                            hint(ui, "Lege zuerst oben im Hauptordner einen Ordner an.");
                        }
                    });
                ui.add_space(6.0);
            }
            for (name, count) in &folder_rows {
                egui::Frame::new()
                    .fill(SURFACE)
                    .corner_radius(10.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let (icon, _) = ui.allocate_exact_size(egui::vec2(26.0, 22.0), egui::Sense::hover());
                            paint_folder_icon(ui.painter(), icon);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(name).strong().color(TEXT));
                                ui.label(RichText::new(format!("{count} Paket(e)")).small().color(TEXT_DIM));
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let width = text_width(ui, "Öffnen", 15.0) + 28.0;
                                if paint_button(ui, egui::vec2(width, 32.0), "Öffnen", Look::Quiet, true).clicked() {
                                    open_folder = Some(name.clone());
                                }
                                if *count == 0 {
                                    let width = text_width(ui, "Löschen", 15.0) + 28.0;
                                    if paint_button(ui, egui::vec2(width, 32.0), "Löschen", Look::Quiet, true).clicked() {
                                        delete_folder = Some(name.clone());
                                    }
                                }
                            });
                        });
                    });
                ui.add_space(4.0);
            }
            if packs.is_empty() && folder_rows.is_empty() {
                hint(ui, "Noch keine Pakete gespeichert. Lade unten ein Paket herunter oder füge dein eigenes ZIP hinzu.");
            } else if visible_packs.is_empty() {
                if searching_library {
                    hint(ui, &format!("Keine deiner Pakete passen zu „{query}“."));
                } else if !current_folder.is_empty() {
                    hint(ui, "Dieser Ordner ist leer. Verschiebe Pakete mit „In Ordner“ hierher.");
                }
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(10.0, 10.0);
                    for pack in &visible_packs {
                        let is_active = active.as_deref() == Some(pack.path.as_path());
                        let armed = self.pack_remove_armed.as_deref() == Some(pack.path.as_path());
                        let (clicked, remove_clicked, hovered, move_clicked) =
                            pack_tile(ui, pack, self.pack_thumbs.get(&pack.path), is_active, armed);
                        if move_clicked {
                            start_move = Some(pack.path.clone());
                        }
                        if hovered {
                            hovered_now = Some(pack.path.clone());
                        }
                        if remove_clicked {
                            remove = Some(pack.path.clone());
                        } else if clicked && !is_active && !busy {
                            switch_to = Some(pack.path.clone());
                        }
                    }
                });
            }
            ui.add_space(6.0);
            if paint_button(ui, egui::vec2(190.0, 34.0), "Pakete hinzufügen …", Look::Primary, !busy)
                .clicked()
            {
                add = true;
            }
            if !self.pack_message.is_empty() {
                hint(ui, &self.pack_message.clone());
            }
        });

        if hovered_now != self.pack_hover {
            self.pack_hover = hovered_now;
            ctx.request_repaint();
        }
        self.pack_new_folder = new_name;
        if let Some(folder) = open_folder {
            self.pack_folder = folder;
            self.pack_moving = None;
        }
        if leave_folder {
            self.pack_folder.clear();
            self.pack_moving = None;
        }
        if make_folder {
            self.create_pack_folder();
        }
        if let Some(name) = delete_folder {
            self.delete_pack_folder(&name);
        }
        if let Some(path) = start_move {
            self.pack_moving = if self.pack_moving.as_ref() == Some(&path) { None } else { Some(path) };
        }
        if cancel_move {
            self.pack_moving = None;
        }
        if let Some((path, folder)) = move_to {
            self.move_pack_to(&path, &folder);
        }

        // Pakete zum Herunterladen (liegen auf GitHub im Ordner CursorPacks, nicht im Installer).
        self.load_pack_catalog(&ctx);
        let installed: Vec<String> = packs.iter().map(|p| p.name.clone()).collect();
        let filter = self.pack_filter.clone();
        let found: Vec<crate::packdl::CatalogEntry> = crate::packdl::catalog(&self.pack_listings)
            .into_iter()
            .filter(|e| crate::packdl::matches_query(&e.group.name, &query))
            .collect();
        // Filter: „Alle“, je ein Chip pro Ordner auf GitHub, dann die aus filters.txt.
        let dirs: Vec<crate::packdl::OnlineDir> =
            self.pack_listings.get("").map(|l| l.dirs.clone()).unwrap_or_default();
        let mut filters: Vec<(String, String)> = vec![(String::new(), format!("Alle ({})", found.len()))];
        for dir in &dirs {
            let count = found.iter().filter(|e| e.folder == dir.name).count();
            let text = if self.pack_listings.contains_key(&dir.name) {
                format!("{} ({count})", dir.display)
            } else {
                dir.display.clone()
            };
            filters.push((dir.name.clone(), text));
        }
        let tags = self.pack_listings.get("").map(|l| l.tags.clone()).unwrap_or_default();
        // Nur Filter zeigen, zu denen es wirklich ein Paket gibt.
        let names: std::collections::BTreeSet<&String> = crate::packdl::catalog(&self.pack_listings)
            .iter()
            .filter_map(|e| tags.get(&crate::packdl::tag_key(&e.group.name)))
            .flatten()
            .collect();
        for name in names {
            let key = format!("#{name}");
            let count = found.iter().filter(|e| crate::packdl::in_filter(e, &tags, &key)).count();
            filters.push((key, format!("{name} ({count})")));
        }
        let visible: Vec<crate::packdl::CatalogEntry> =
            found.into_iter().filter(|e| crate::packdl::in_filter(e, &tags, &filter)).collect();
        let groups: Vec<crate::packdl::PackGroup> = visible.iter().map(|e| e.group.clone()).collect();
        let wanted_quality = self.quality_pref;
        let missing = crate::packdl::missing(&groups, &installed, wanted_quality);
        // Vorschau noch nicht geladener Pakete im Hintergrund holen (immer nur eine zugleich).
        self.schedule_online_previews(&ctx, &groups, &installed);
        let rows: Vec<OnlineRow> = visible
            .iter()
            .map(|entry| {
                let group = &entry.group;
                let key = group.name.to_lowercase();
                let quality = self.pack_quality.get(&key).copied().unwrap_or(wanted_quality);
                let chosen = group.pick(quality).clone();
                let preview = group.preview_variant();
                // Schon installiert: die Vorschau kommt aus der Bibliothek, sonst aus dem Netz.
                let installed_thumbs = group
                    .variants
                    .iter()
                    .filter(|v| crate::packdl::is_installed(v, &installed))
                    .find_map(|v| {
                        let name = v.library_name();
                        self.packs
                            .iter()
                            .find(|p| p.name.eq_ignore_ascii_case(&name))
                            .and_then(|p| self.pack_thumbs.get(&p.path))
                    });
                let strip = match (installed_thumbs, self.online_previews.get(&preview.url)) {
                    (Some(list), _) if !list.is_empty() => PreviewStrip::Thumbs(list.clone()),
                    (_, Some(crate::OnlinePreview::Ready(list))) if !list.is_empty() => {
                        PreviewStrip::Thumbs(list.clone())
                    }
                    (_, Some(crate::OnlinePreview::Loading)) => PreviewStrip::Loading,
                    (_, Some(crate::OnlinePreview::Failed(message))) => PreviewStrip::Failed(message.clone()),
                    (_, Some(crate::OnlinePreview::Ready(_))) => PreviewStrip::Failed("Keine Cursor gefunden".to_owned()),
                    (_, None) => PreviewStrip::Ask(preview.url.clone(), preview.size),
                };
                // In der Ansicht „Alle“ zeigt jede Karte, aus welchem Ordner das Paket stammt.
                let folder = if filter.is_empty() && !entry.folder.is_empty() {
                    Some(crate::packdl::dir_display_name(&entry.folder))
                } else {
                    None
                };
                OnlineRow {
                    group: group.clone(),
                    chosen,
                    key,
                    strip,
                    folder,
                }
            })
            .collect();
        let downloading = self.pack_dl.as_ref().map(|d| {
            let done = d.done.load(Ordering::Relaxed);
            (d.name.clone(), done, d.total)
        });
        let searching = self.pack_listing.is_some();
        let failed = !self.pack_failed.is_empty();
        let mut download: Option<crate::packdl::OnlinePack> = None;
        let mut pick_quality: Option<(String, u32)> = None;
        let mut ask_preview: Option<String> = None;
        let mut pick_filter: Option<String> = None;
        let mut refresh = false;
        let mut install_all = false;
        group(ui, |ui| {
            title(ui, "Pakete herunterladen");
            hint(ui, "Von GitHub laden und danach oben mit einem Klick auf die Kachel verwenden.");
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                for (name, text) in &filters {
                    if chip(ui, text, *name == filter).clicked() {
                        pick_filter = Some(name.clone());
                    }
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let status = if searching {
                    "Pakete werden geladen …".to_owned()
                } else if failed {
                    "Nicht alles konnte geladen werden.".to_owned()
                } else if rows.len() == 1 {
                    "1 Paket".to_owned()
                } else {
                    format!("{} Pakete", rows.len())
                };
                ui.label(RichText::new(status).small().color(TEXT_DIM));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let width = text_width(ui, "Aktualisieren", 15.0) + 28.0;
                    if paint_button(ui, egui::vec2(width, 30.0), "Aktualisieren", Look::Quiet, !searching)
                        .on_hover_text("Liest die Ordner auf GitHub neu. Es werden keine Daten über dich gesendet.")
                        .clicked()
                    {
                        refresh = true;
                    }
                    if missing.len() >= 2 {
                        let label = format!("Alle installieren ({})", missing.len());
                        let width = text_width(ui, &label, 15.0) + 28.0;
                        if paint_button(ui, egui::vec2(width, 30.0), &label, Look::Primary, downloading.is_none())
                            .on_hover_text("Lädt alle angezeigten, noch fehlenden Pakete nacheinander in der zuletzt gewählten Qualität.")
                            .clicked()
                        {
                            install_all = true;
                        }
                    }
                });
            });
            ui.add_space(6.0);
            // Karten in zwei Spalten, in schmalen Fenstern in einer.
            let per_row = if ui.available_width() >= 540.0 { 2 } else { 1 };
            for chunk in rows.chunks(per_row) {
                // Karten einer Reihe gleich hoch: Platz für die Qualitätswahl, sobald eine sie hat.
                let any_choice = chunk.iter().any(|r| r.group.has_choice());
                ui.columns(per_row, |columns| {
                    for (ui, row) in columns.iter_mut().zip(chunk) {
                        let pack = &row.chosen;
                        let have = crate::packdl::is_installed(pack, &installed);
                        let this_busy =
                            downloading.as_ref().is_some_and(|(name, _, _)| *name == pack.library_name());
                        egui::Frame::new()
                            .fill(SURFACE)
                            .corner_radius(10.0)
                            .inner_margin(10.0)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.vertical_centered(|ui| {
                                    if let Some(url) = online_preview_strip(ui, &row.strip) {
                                        ask_preview = Some(url);
                                    }
                                    ui.add_space(4.0);
                                    ui.add(
                                        egui::Label::new(RichText::new(&row.group.name).strong().color(TEXT))
                                            .truncate(),
                                    );
                                    let mut info: Vec<String> = Vec::new();
                                    if let Some(folder) = &row.folder {
                                        info.push(folder.clone());
                                    }
                                    if let Some(size) = pack.size {
                                        info.push(format!("{:.1} MB", size as f32 / 1_048_576.0));
                                    }
                                    ui.add(
                                        egui::Label::new(RichText::new(info.join(" · ")).small().color(TEXT_DIM))
                                            .truncate(),
                                    );
                                });
                                if row.group.has_choice() {
                                    let options: Vec<(u32, String)> = row
                                        .group
                                        .variants
                                        .iter()
                                        .filter_map(|v| v.pixels.map(|p| (p, format!("{p} px"))))
                                        .collect();
                                    let used: f32 = options.iter().map(|(_, t)| text_width(ui, t, 14.0) + 28.0).sum();
                                    let indent = ((ui.available_width() - used + 4.0) / 2.0).max(0.0);
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        ui.add_space(indent);
                                        for (pixels, text) in &options {
                                            let quality = crate::packdl::quality_label(*pixels);
                                            if chip(ui, text, pack.pixels == Some(*pixels)).on_hover_text(quality).clicked() {
                                                pick_quality = Some((row.key.clone(), *pixels));
                                            }
                                        }
                                    });
                                } else if any_choice {
                                    ui.allocate_exact_size(egui::vec2(1.0, 28.0), egui::Sense::hover());
                                }
                                ui.add_space(4.0);
                                let size = egui::vec2(ui.available_width(), 32.0);
                                if this_busy {
                                    let (done, total) = downloading
                                        .as_ref()
                                        .map_or((0, None), |(_, done, total)| (*done, *total));
                                    let fraction = match total {
                                        Some(t) if t > 0 => (done as f32 / t as f32).clamp(0.0, 1.0),
                                        _ => 0.0,
                                    };
                                    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                                    ui.painter().rect_filled(rect, 8.0, SURFACE_HI);
                                    let mut filled = rect;
                                    filled.set_width(rect.width() * fraction.max(0.03));
                                    ui.painter().rect_filled(filled, 8.0, ACCENT.gamma_multiply(0.6));
                                    ui.painter().text(
                                        rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        format!("Lädt … {:.1} MB", done as f32 / 1_048_576.0),
                                        egui::FontId::proportional(13.0),
                                        TEXT,
                                    );
                                } else if have {
                                    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                                    ui.painter().text(
                                        rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        "✓ In deinen Paketen",
                                        egui::FontId::proportional(14.0),
                                        MINT,
                                    );
                                } else if paint_button(ui, size, "Herunterladen", Look::Primary, downloading.is_none())
                                    .clicked()
                                {
                                    download = Some(pack.clone());
                                }
                            });
                    }
                });
                ui.add_space(6.0);
            }
            if rows.is_empty() && !searching {
                if !query.is_empty() {
                    hint(ui, &format!("Keine Treffer für „{query}“. Probiere einen anderen Begriff oder den Filter „Alle“."));
                } else {
                    hint(ui, "Hier gibt es noch keine Pakete. Klicke auf „Aktualisieren“, um erneut zu suchen.");
                }
            }
        });
        if refresh {
            self.reset_pack_catalog();
            ctx.request_repaint();
        }
        if let Some(name) = pick_filter {
            self.pack_filter = name;
            ctx.request_repaint();
        }
        if let Some((key, pixels)) = pick_quality {
            self.pack_quality.insert(key, pixels);
            self.quality_pref = pixels;
        }
        if let Some(url) = ask_preview {
            self.online_preview_asked.insert(url);
            ctx.request_repaint();
        }
        if install_all {
            self.start_pack_batch(&ctx, missing.clone());
        }
        if let Some(pack) = download {
            if let Some(pixels) = pack.pixels {
                self.quality_pref = pixels;
            }
            self.start_pack_download(&ctx, pack);
        }
        if add {
            self.want_add_packs = true;
        }
        if let Some(path) = switch_to {
            self.pack_remove_armed = None;
            self.switch_pack(&ctx, path);
        }
        if let Some(path) = remove {
            if self.pack_remove_armed.as_deref() == Some(path.as_path()) {
                self.pack_remove_armed = None;
                self.remove_pack_file(&path);
            } else {
                self.pack_message = "Noch einmal auf „Sicher?“ klicken, um das Paket zu entfernen.".to_owned();
                self.pack_remove_armed = Some(path);
            }
        }
    }

    fn tab_comfort(&mut self, ui: &mut egui::Ui, fx: &mut Fx) {
        let c = &mut fx.comfort;
        group(ui, |ui| {
            title(ui, "Ruhezustand");
            hint(
                ui,
                "Bleibt die Maus ein paar Sekunden still, wird der Cursor lebendig. Sobald du die Maus bewegst, ist sofort wieder alles normal.",
            );
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for mode in [IdleMode::Off, IdleMode::Breathe, IdleMode::Wiggle] {
                    if chip(ui, mode.name(), c.idle == mode).clicked() {
                        c.idle = mode;
                    }
                }
            });
            match c.idle {
                IdleMode::Off => {}
                IdleMode::Breathe => hint(ui, "Der Cursor wird langsam ein wenig grösser und wieder kleiner."),
                IdleMode::Wiggle => hint(ui, "Der Cursor wackelt kurz und wiederholt das in Abständen."),
            }
            if c.idle != IdleMode::Off {
                slider_f32(
                    ui,
                    "Wartezeit",
                    "So lange muss die Maus still stehen, bis es beginnt.",
                    &mut c.idle_delay,
                    IDLE_DELAY_MIN..=IDLE_DELAY_MAX,
                    0.5,
                    " s",
                    1,
                );
                slider_f32(
                    ui,
                    "Stärke",
                    "Beim Atmen die Grössenänderung, beim Wackeln der Drehwinkel.",
                    &mut c.idle_strength,
                    IDLE_STRENGTH_MIN..=1.0,
                    0.05,
                    "",
                    2,
                );
                slider_f32(
                    ui,
                    "Tempo",
                    "Wie schnell geatmet bzw. gewackelt wird.",
                    &mut c.idle_speed,
                    IDLE_SPEED_MIN..=IDLE_SPEED_MAX,
                    0.1,
                    " ×",
                    1,
                );
            }
        });

        group(ui, |ui| {
            title(ui, "Schütteln zum Wiederfinden");
            switch_row(
                ui,
                &mut c.shake,
                "Cursor beim Schütteln vergrössern",
                "Fährst du die Maus schnell hin und her, wird der Cursor kurz gross, damit du ihn wiederfindest.",
            );
            if c.shake {
                slider_f32(
                    ui,
                    "Vergrösserung",
                    "Auf diese Grösse wächst der Cursor (zusätzlich zur eingestellten Cursorgrösse).",
                    &mut c.shake_scale,
                    SHAKE_SCALE_MIN..=SHAKE_SCALE_MAX,
                    0.1,
                    " ×",
                    1,
                );
                slider_f32(
                    ui,
                    "Empfindlichkeit",
                    "Höher: Schon kleine, schnelle Bewegungen lösen es aus. Niedriger: Es braucht ein kräftiges Schütteln.",
                    &mut c.shake_sensitivity,
                    SHAKE_SENS_MIN..=1.0,
                    0.05,
                    "",
                    2,
                );
                slider_f32(
                    ui,
                    "Haltedauer",
                    "So lange bleibt der Cursor nach dem Schütteln gross.",
                    &mut c.shake_hold_ms,
                    SHAKE_HOLD_MIN..=SHAKE_HOLD_MAX,
                    50.0,
                    " ms",
                    0,
                );
            }
        });

        group(ui, |ui| {
            hint(
                ui,
                "Die Vorschau zeigt das nicht; es wirkt auf dem Desktop bei laufendem Live-Morph. Im Sparmodus entfällt nur das Atmen und Wackeln im Ruhezustand.",
            );
            if small_button(ui, "Komfort auf Standard zurücksetzen").clicked() {
                *c = Comfort::recommended();
            }
        });
    }

    /// Ladebildschirm über dem ganzen Fenster, solange etwas lädt. Er verlängert nichts: keine
    /// Mindestdauer, er verschwindet im selben Bild, in dem der Vorgang endet.
    fn draw_loading(&mut self, ctx: &egui::Context) {
        let id = egui::Id::new("morphr_loading_fade");
        let now = Instant::now();
        let delay = Duration::from_millis(self.loading_delay_ms.clamp(0.0, 1000.0) as u64);
        let view = if self.loading_screen { self.loading.view(now, delay) } else { None };
        let Some(view) = view else {
            ctx.animate_bool_with_time(id, false, 0.0);
            if self.loading_screen {
                // Beim Warten auf die Karenzzeit zur rechten Zeit neu zeichnen.
                if let Some(wait) = self.loading.next_visible_in(now, delay) {
                    ctx.request_repaint_after(wait);
                }
            }
            return;
        };
        let fade = ctx.animate_bool_with_time(id, true, 0.12);
        let rect = ctx.content_rect();
        let time = ctx.input(|i| i.time) as f32;
        egui::Area::new(egui::Id::new("morphr_loading"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .interactable(true)
            .show(ctx, |ui| {
                // Fängt Klicks ab, damit während des Ladens nichts Halbfertiges bedient wird.
                let (area, _) = ui.allocate_exact_size(rect.size(), egui::Sense::click_and_drag());
                let painter = ui.painter_at(area);
                let alpha = |a: f32| (a * fade).round().clamp(0.0, 255.0) as u8;
                painter.rect_filled(area, 0.0, Color32::from_rgba_unmultiplied(12, 14, 22, alpha(240.0)));
                let center = area.center() - egui::vec2(0.0, 30.0);
                let radius = 24.0;
                painter.circle_stroke(
                    center,
                    radius,
                    egui::Stroke::new(3.0, Color32::from_rgba_unmultiplied(32, 37, 55, alpha(255.0))),
                );
                let start = time * std::f32::consts::TAU * 0.85;
                let sweep = 1.9 + 0.7 * (time * 2.1).sin();
                let points: Vec<egui::Pos2> = (0..=28)
                    .map(|i| {
                        let a = start + sweep * i as f32 / 28.0;
                        center + egui::vec2(a.cos(), a.sin()) * radius
                    })
                    .collect();
                painter.add(egui::Shape::line(
                    points,
                    egui::Stroke::new(3.5, Color32::from_rgba_unmultiplied(112, 120, 255, alpha(255.0))),
                ));
                let text_color = |c: Color32| Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha(255.0));
                painter.text(
                    center + egui::vec2(0.0, 52.0),
                    egui::Align2::CENTER_CENTER,
                    "MORPHR",
                    egui::FontId::proportional(20.0),
                    text_color(TEXT),
                );
                painter.text(
                    center + egui::vec2(0.0, 80.0),
                    egui::Align2::CENTER_CENTER,
                    &view.label,
                    egui::FontId::proportional(14.5),
                    text_color(TEXT_DIM),
                );
                // Fortschrittsbalken: bestimmt (mit Anteil) oder ein laufendes Segment.
                let bar = egui::Rect::from_center_size(center + egui::vec2(0.0, 104.0), egui::vec2(260.0, 4.0));
                painter.rect_filled(bar, 2.0, Color32::from_rgba_unmultiplied(32, 37, 55, alpha(255.0)));
                let fill_color = Color32::from_rgba_unmultiplied(112, 120, 255, alpha(255.0));
                match view.fraction {
                    Some(fraction) => {
                        let mut filled = bar;
                        filled.set_right(bar.left() + bar.width() * fraction.clamp(0.0, 1.0));
                        painter.rect_filled(filled, 2.0, fill_color);
                    }
                    None => {
                        let segment = bar.width() * 0.3;
                        let travel = bar.width() + segment;
                        let x = bar.left() - segment + (time * 0.9 % 1.0) * travel;
                        let seg = egui::Rect::from_min_max(
                            egui::pos2(x.max(bar.left()), bar.top()),
                            egui::pos2((x + segment).min(bar.right()), bar.bottom()),
                        );
                        if seg.width() > 0.0 {
                            painter.rect_filled(seg, 2.0, fill_color);
                        }
                    }
                }
                if view.others > 0 {
                    painter.text(
                        center + egui::vec2(0.0, 124.0),
                        egui::Align2::CENTER_CENTER,
                        format!("+ {} weitere Vorgänge", view.others),
                        egui::FontId::proportional(12.0),
                        text_color(MUTED),
                    );
                }
            });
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
            title(ui, "Oberfläche");
            switch_row(
                ui,
                &mut self.ui_animations,
                "Animationen",
                "Weiche Übergänge bei Schaltern, Tabs, Buttons und dem Logo. Aus: alles springt sofort (spart etwas Strom, wenn das Fenster offen ist).",
            );
            switch_row(
                ui,
                &mut self.ui_ambient,
                "Dauer-Animationen im Fenster",
                "Pulsierendes „LIVE“ und animierte Cursor in der Vorschau. Jedes Bild zeichnet das ganze Fenster neu und belastet die Grafikkarte. Aus (empfohlen): im Ruhezustand zeichnet das Fenster kaum etwas.",
            );
        });

        group(ui, |ui| {
            title(ui, "Schneefall");
            switch_row(
                ui,
                &mut self.snow_on,
                "Schneefall im Hintergrund",
                "Schneeflocken fallen hinter den Karten durchs Fenster. Sie bewegen sich nur, solange das Fenster im Vordergrund ist, und zeichnen es dabei etwa 30-mal pro Sekunde neu. Aus: kein Schnee und keine zusätzliche Last.",
            );
            if self.snow_on {
                slider_f32(
                    ui,
                    "Schneeflocken",
                    "Wie viele Flocken gleichzeitig zu sehen sind. Weniger Flocken sparen etwas Grafikkarte.",
                    &mut self.snow_amount,
                    10.0..=200.0,
                    1.0,
                    "",
                    0,
                );
                slider_f32(
                    ui,
                    "Schnee-Tempo",
                    "Wie schnell die Flocken fallen. Kleiner Wert: ruhiger Schnee.",
                    &mut self.snow_speed,
                    0.3..=2.5,
                    0.05,
                    "×",
                    2,
                );
            }
        });

        group(ui, |ui| {
            title(ui, "Ladebildschirm");
            switch_row(
                ui,
                &mut self.loading_screen,
                "Ladebildschirm anzeigen",
                "Zeigt einen Hinweis über dem Fenster, solange MORPHR etwas lädt (Cursor-Pack, Cursorformen, Anwenden). Er verlängert keinen Vorgang.",
            );
            if self.loading_screen {
                slider_f32(
                    ui,
                    "Anzeige ab",
                    "Erst wenn ein Vorgang so lange dauert, erscheint der Ladebildschirm. Kurze Vorgänge blitzen so nicht auf. Vorgänge, die das Fenster kurz einfrieren, zeigen ihn sofort.",
                    &mut self.loading_delay_ms,
                    0.0..=1000.0,
                    10.0,
                    " ms",
                    0,
                );
            }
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
            title(ui, "Vollbild-Programme");
            field_label(ui, "Wenn ein Spiel oder Video den ganzen Bildschirm belegt");
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for mode in FullscreenMode::ALL {
                    if chip(ui, mode.name(), self.fullscreen_mode == mode).clicked() {
                        self.fullscreen_mode = mode;
                    }
                }
            });
            if self.shared.fullscreen_hold.load(Ordering::Relaxed) {
                ui.label(
                    RichText::new("Vollbild erkannt: Overlay pausiert, der echte Cursor wird gezeigt.")
                        .small()
                        .color(AMBER),
                );
            }
            hint(
                ui,
                match self.fullscreen_mode {
                    FullscreenMode::Any => "Empfohlen. Sobald ein Programm den ganzen Bildschirm belegt, zeigt MORPHR den normalen Windows-Cursor und setzt danach von selbst fort. So kann der Zeiger nie verschwinden.",
                    FullscreenMode::Exclusive => "Nur bei exklusivem Direct3D-Vollbild (viele ältere Spiele). Bei Randlos-Vollbild und Videos bleibt der Morph-Cursor. Wird er dort unsichtbar, wähle „Bei jedem Vollbild“.",
                    FullscreenMode::Off => "Der Morph-Cursor bleibt immer. Windows kann Overlay-Fenster über einem exklusiven Vollbild nicht anzeigen, der Zeiger kann dort unsichtbar werden.",
                },
            );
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
                hint(
                    ui,
                    "Der Task-Manager und einige Systemfenster liegen in einer höheren Windows-Ebene und können über dem Overlay liegen. Das ist eine Einschränkung von Windows. UAC-Abfragen laufen auf dem sicheren Desktop; dort pausiert MORPHR automatisch und zeigt den echten Cursor.",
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
        });

        group(ui, |ui| {
            title(ui, "Über MORPHR");
            ui.label(RichText::new(format!("Version {}", crate::APP_VERSION)).color(TEXT));
            let state = self.update_snapshot();
            let mut page = crate::update::RELEASES_URL.to_owned();
            match &state {
                crate::update::UpdateState::Idle => hint(ui, "Noch nicht nach einer neueren Version gesucht."),
                crate::update::UpdateState::Checking => hint(ui, "Suche nach einer neueren Version …"),
                crate::update::UpdateState::UpToDate(info) => {
                    page = info.url.clone();
                    ui.label(
                        RichText::new(format!(
                            "Aktuell – die neueste Version auf GitHub ist v{}.",
                            info.version
                        ))
                        .small()
                        .color(MINT),
                    );
                }
                crate::update::UpdateState::Available(info) => {
                    page = info.url.clone();
                    ui.label(
                        RichText::new(format!(
                            "Neue Version verfügbar: v{} (installiert: v{})",
                            info.version,
                            crate::APP_VERSION
                        ))
                        .color(AMBER),
                    );
                }
                crate::update::UpdateState::Failed(message) => {
                    ui.label(
                        RichText::new(format!("Update-Prüfung nicht möglich: {message}"))
                            .small()
                            .color(DANGER),
                    );
                }
            }
            let checking = matches!(state, crate::update::UpdateState::Checking);
            let available = matches!(state, crate::update::UpdateState::Available(_));
            let mut check_now = false;
            let mut open_page = false;
            let mut install_now = false;
            let can_install = matches!(&state, crate::update::UpdateState::Available(i) if i.asset.is_some());
            let install_busy = matches!(
                self.install_snapshot(),
                crate::update::InstallState::Downloading { .. } | crate::update::InstallState::Started
            );
            ui.horizontal(|ui| {
                if can_install {
                    let label = if install_busy { "Wird installiert …" } else { "Jetzt aktualisieren" };
                    let width = text_width(ui, label, 15.0) + 28.0;
                    install_now = paint_button(ui, egui::vec2(width, 32.0), label, Look::Success, !install_busy).clicked();
                }
                let label = if checking { "Prüfe …" } else { "Jetzt prüfen" };
                let width = text_width(ui, label, 15.0) + 28.0;
                check_now = paint_button(ui, egui::vec2(width, 32.0), label, Look::Quiet, !checking).clicked();
                let label = if available { "Neue Version ansehen" } else { "Auf GitHub ansehen" };
                let width = text_width(ui, label, 15.0) + 28.0;
                let look = if available { Look::Primary } else { Look::Quiet };
                open_page = paint_button(ui, egui::vec2(width, 32.0), label, look, true).clicked();
            });
            if install_now {
                let ctx = ui.ctx().clone();
                self.begin_update(&ctx);
            }
            if check_now {
                let repaint = ui.ctx().clone();
                crate::update::start_check(&self.update, crate::APP_VERSION, 0, move || repaint.request_repaint());
            }
            if open_page {
                crate::update::open_url(&page);
            }
            switch_row(
                ui,
                &mut self.update_check,
                "Beim Start nach Updates suchen",
                "Fragt einmal pro Start die neueste Versionsnummer bei GitHub ab (api.github.com). Es werden keine Daten über dich oder dein System gesendet.",
            );
            let mut start_tour = false;
            let mut show_news = false;
            ui.horizontal(|ui| {
                let width = text_width(ui, "Rundgang ansehen", 15.0) + 28.0;
                start_tour = paint_button(ui, egui::vec2(width, 32.0), "Rundgang ansehen", Look::Quiet, true).clicked();
                let width = text_width(ui, "Neuheiten ansehen", 15.0) + 28.0;
                show_news = paint_button(ui, egui::vec2(width, 32.0), "Neuheiten ansehen", Look::Quiet, true).clicked();
            });
            if start_tour {
                self.intro = crate::intro::Mode::Tour(0);
                self.tab = Tab::Cursor;
            } else if show_news {
                self.intro = crate::intro::Mode::WhatsNew { since: "0.0.0".to_owned() };
            }
            hint(
                ui,
                "„Jetzt aktualisieren“ lädt das Setup der neuen Version von GitHub (Prüfsumme wird kontrolliert) und installiert es. Windows fragt dabei nach Administratorrechten. Einstellungen, Profile und Cursor bleiben erhalten.",
            );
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
        let target_fps = if self.shared.eco_active.load(Ordering::Relaxed) {
            target_fps.min(60.0)
        } else {
            target_fps
        };
        let budget_ms = 1000.0 / target_fps;
        let load = render_ms / budget_ms * 100.0;
        group(ui, |ui| {
            title(ui, "Sparmodus");
            field_label(ui, "Akku, CPU und Arbeitsspeicher sparen");
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for mode in crate::config::EcoMode::ALL {
                    if chip(ui, mode.name(), self.eco == mode).clicked() {
                        self.eco = mode;
                    }
                }
            });
            if self.shared.eco_active.load(Ordering::Relaxed) {
                hint(ui, "Sparmodus ist gerade aktiv.");
            } else if self.eco == crate::config::EcoMode::Auto {
                hint(ui, "Wird automatisch aktiv, sobald der PC im Akkubetrieb läuft oder der Windows-Energiesparmodus an ist.");
            }
            hint(
                ui,
                "Alle Effekte bleiben an, sind aber etwas schwächer und gröber berechnet (z. B. kleinerer Schein, kürzere Wellen, sanftere Physik, weniger Schritte bei der Bewegungsunschärfe). Zusätzlich: höchstens 60 Bilder pro Sekunde, im Stillstand deutlich seltener zeichnen, kein 1-ms-Systemtimer, freigegebene Zwischenbilder und ruhigere Fenster-Aktualisierung. Der Arbeitsspeicher sinkt nur wenig, weil das MORPHR-Fenster den größten Teil belegt.",
            );
        });
        group(ui, |ui| {
            title(ui, "Echtzeit-Messwerte");
            hint(
                ui,
                &format!(
                    "Das Fenster zeichnet gerade {:.0} Bilder pro Sekunde (im Ruhezustand sind es etwa 1). Je weniger, desto weniger Last für die Grafikkarte.",
                    self.ui_fps
                ),
            );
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
