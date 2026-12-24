//! Impostazioni di Renvo, organizzate come `about:preferences` di Firefox: Generale,
//! Pagina iniziale, Ricerca, Privacy e sicurezza, con la ricerca fra le impostazioni,
//! gli elenchi di eccezioni e la finestra per eliminare i dati di navigazione.
//! Qui sta anche la configurazione del primo avvio, che usa le stesse sezioni.

use crate::i18n::{tr, trf};
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Id, Layout, Margin, RichText, Sense,
    Stroke, StrokeKind, Ui, pos2, vec2,
};

use crate::app::{Browser, ExceptionList};
use crate::settings::{
    Density, FingerprintMode, HomeMode, HttpsMode, LogoSize, NewTabMode, PERMISSIONS, ProtectionLevel,
    SearchEngine, Settings,
};
use crate::theme::{self, Accent, Palette, ThemeMode, ic};
use crate::ui::{
    choice_row, fmt_count, icon_button, medium, mono, primary_button, secondary_button,
    settings_differ, small_button,
};

/// Sezioni, nell'ordine della barra laterale.
const SECTIONS: [(&str, char); 6] = [
    ("Generale", ic::SETTINGS),
    ("Personalizzazione", ic::PALETTE),
    ("Pagina iniziale", ic::HOME),
    ("Ricerca", ic::SEARCH),
    ("Privacy e sicurezza", ic::SHIELD),
    ("Informazioni su Renvo", ic::GLOBE),
];
pub const SECTION_APPEARANCE: usize = 1;
pub const SECTION_PRIVACY: usize = 4;
pub const SECTION_ABOUT: usize = 5;

/// Voci trovabili con "Trova nelle impostazioni": testo e sezione.
const INDEX: &[(&str, usize)] = &[
    ("Lingua language italiano inglese english", 0),
    ("Riapri finestre e schede precedenti", 0),
    ("Avvio", 0),
    ("Aggiornamenti automatici", 0),
    ("Sospendi le schede inattive", 0),
    ("Memoria schede prestazioni", 0),
    ("Accelerazione hardware scheda video GPU", 0),
    ("Video audio riproduzione", 0),
    ("Apri le nuove schede accanto", 0),
    ("Chiudi Renvo con l'ultima scheda", 0),
    ("Tema dei siti web automatico chiaro scuro", 0),
    ("Tema dell'app Grafite Carta Inchiostro Nero Ardesia Sabbia", 1),
    ("Colore d'accento ruota dei colori personalizzato", 1),
    ("Densità barra degli strumenti compatta", 1),
    ("Pulsante pagina iniziale", 1),
    ("Nascondi https www barra degli indirizzi", 1),
    ("Riduci le animazioni", 1),
    ("Zoom predefinito", 1),
    ("Logo della pagina iniziale grande", 1),
    ("Widget orologio data siti più visitati note", 1),
    ("Contenuti della pagina iniziale ricerca scorciatoie riepilogo protezioni", 1),
    ("Pagina iniziale e nuove finestre", 2),
    ("Nuove schede", 2),
    ("Motore di ricerca predefinito", 3),
    ("Suggerimenti di ricerca mentre scrivi", 3),
    ("Suggerisci cronologia schede aperte", 3),
    ("Protezione antitracciamento avanzata tracker pubblicità", 4),
    ("Eccezioni protezione", 4),
    ("Blocca JavaScript script", 4),
    ("Fingerprinting impronta rigoroso", 4),
    ("Pulsanti e riquadri dei social", 4),
    ("Banner dei cookie", 4),
    ("Dimentica i siti alla chiusura", 4),
    ("Parametri di tracciamento nei link", 4),
    ("Global Privacy Control non vendere né condividere i miei dati", 4),
    ("Cookie e dati dei siti web", 4),
    ("Elimina dati cache", 4),
    ("Cronologia", 4),
    ("Permessi posizione fotocamera microfono notifiche", 4),
    ("Blocca finestre pop-up", 4),
    ("Modalità solo HTTPS sicurezza", 4),
    ("Versione Servo motore licenze", 5),
    ("Configurazione iniziale", 5),
];

// ---------------------------------------------------------------------------------------------
// Controlli

/// Casella di spunta come in Firefox: quadrato 18px, pieno nell'accento quando attiva.
fn checkbox(ui: &mut Ui, p: &Palette, value: &mut bool, label: &str) -> bool {
    let galley = ui.painter().layout(label.to_owned(), FontId::proportional(14.0), p.text, ui.available_width() - 32.0);
    let height = galley.size().y.max(20.0) + 8.0;
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let boxr = egui::Rect::from_min_size(pos2(rect.left(), rect.top() + 5.0), vec2(18.0, 18.0));
    if *value {
        ui.painter().rect_filled(boxr, 4, p.accent);
        let a = pos2(boxr.left() + 4.5, boxr.center().y);
        let b = pos2(boxr.left() + 7.5, boxr.bottom() - 5.0);
        let c = pos2(boxr.right() - 4.0, boxr.top() + 5.0);
        let stroke = Stroke::new(2.0_f32, p.on_accent);
        ui.painter().line_segment([a, b], stroke);
        ui.painter().line_segment([b, c], stroke);
    } else {
        ui.painter().rect_filled(boxr, 4, p.raised);
        ui.painter().rect_stroke(boxr, 4, Stroke::new(1.0_f32, if response.hovered() { p.text2 } else { p.muted }), StrokeKind::Inside);
    }
    ui.painter().galley(pos2(rect.left() + 28.0, rect.top() + 4.0), galley, p.text);
    if response.clicked() {
        *value = !*value;
        return true;
    }
    false
}

/// Pulsante di opzione rotondo con etichetta e nota facoltativa.
fn radio(ui: &mut Ui, p: &Palette, selected: bool, label: &str, note: &str) -> bool {
    let width = ui.available_width();
    let height = if note.is_empty() { 28.0 } else { 44.0 };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let center = pos2(rect.left() + 9.0, rect.top() + 14.0);
    ui.painter().circle_stroke(center, 8.0, Stroke::new(1.5_f32, if selected { p.accent } else if response.hovered() { p.text2 } else { p.muted }));
    if selected {
        ui.painter().circle_filled(center, 4.0, p.accent);
    }
    ui.painter().text(pos2(rect.left() + 28.0, rect.top() + 14.0), Align2::LEFT_CENTER, label, FontId::proportional(14.0), p.text);
    if !note.is_empty() {
        ui.painter().text(pos2(rect.left() + 28.0, rect.top() + 33.0), Align2::LEFT_CENTER, note, FontId::proportional(12.0), p.muted);
    }
    response.clicked()
}

/// Titolo di gruppo con spazio sopra più ampio di quello sotto, per separare i gruppi.
fn group(ui: &mut Ui, p: &Palette, title: &str) {
    ui.add_space(24.0);
    ui.label(RichText::new(title).font(medium(16.0)).color(p.text));
    ui.add_space(8.0);
}

fn note(ui: &mut Ui, p: &Palette, text: &str) {
    ui.label(RichText::new(text).color(p.text2).size(13.0));
    ui.add_space(4.0);
}

/// Riga con testo a sinistra e un pulsante "…" a destra (Gestisci eccezioni, Impostazioni).
fn row_with_button(ui: &mut Ui, p: &Palette, text: &str, button: &str) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.set_min_height(32.0);
        ui.label(RichText::new(text).color(p.text2).size(13.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            clicked = small_button(ui, p, button, false).clicked();
        });
    });
    clicked
}

fn combo<T: PartialEq + Copy>(ui: &mut Ui, id: &str, value: &mut T, options: &[(T, &str)], width: f32) {
    let current = options.iter().find(|(v, _)| v == value).map(|(_, l)| *l).unwrap_or("");
    egui::ComboBox::from_id_salt(id)
        .selected_text(current)
        .width(width)
        .show_ui(ui, |ui| {
            for (option, label) in options {
                ui.selectable_value(value, *option, *label);
            }
        });
}

// ---------------------------------------------------------------------------------------------
// Sezioni

/// Anteprima di Renvo in miniatura nei colori di un tema: barra delle schede, barra degli
/// indirizzi con lo scudo nell'accento, righe di testo.
fn mini_browser(ui: &Ui, rect: egui::Rect, t: &Palette, rounding: CornerRadius) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(rect, rounding, t.bg);
    let strip = egui::Rect::from_min_size(rect.min, vec2(rect.width(), 18.0));
    painter.rect_filled(strip, CornerRadius { nw: rounding.nw, ne: rounding.ne, sw: 0, se: 0 }, t.deep);
    let tab = egui::Rect::from_min_size(pos2(rect.left() + 8.0, rect.top() + 4.0), vec2(rect.width() * 0.38, 14.0));
    painter.rect_filled(tab, CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 }, t.bg);
    let bar = egui::Rect::from_min_size(pos2(rect.left() + 8.0, strip.bottom() + 6.0), vec2(rect.width() - 16.0, 12.0));
    painter.rect_filled(bar, 4, t.raised);
    painter.circle_filled(pos2(bar.right() - 8.0, bar.center().y), 3.0, t.accent);
    for k in 0..3 {
        let y = bar.bottom() + 10.0 + k as f32 * 8.0;
        let w = (rect.width() - 16.0) * (0.85 - k as f32 * 0.22);
        painter.rect_filled(egui::Rect::from_min_size(pos2(rect.left() + 8.0, y), vec2(w, 4.0)), 2, t.hairline.gamma_multiply(2.0));
    }
}

fn theme_cards(ui: &mut Ui, p: &Palette, s: &mut Settings, system_dark: bool) {
    let card = vec2(128.0, 100.0);
    let per_row = ((ui.available_width() + 12.0) / (card.x + 12.0)).floor().max(1.0) as usize;
    for row in ThemeMode::ALL.chunks(per_row) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for &mode in row {
                let (rect, resp) = ui.allocate_exact_size(card, Sense::click());
                let selected = s.theme == mode;
                let preview_rect = egui::Rect::from_min_size(rect.min, vec2(card.x, 72.0));
                if mode == ThemeMode::System {
                    // metà Carta e metà Grafite, come la scheda "Automatico" di Firefox
                    let half = preview_rect.width() / 2.0;
                    let lr = egui::Rect::from_min_size(preview_rect.min, vec2(half, preview_rect.height()));
                    let dr = egui::Rect::from_min_max(pos2(preview_rect.left() + half, preview_rect.top()), preview_rect.max);
                    let mut lui = ui.new_child(egui::UiBuilder::new().max_rect(lr));
                    lui.set_clip_rect(lr.intersect(ui.clip_rect()));
                    mini_browser(&lui, preview_rect, &Palette::new(ThemeMode::Light, s.accent), CornerRadius::same(10));
                    let mut dui = ui.new_child(egui::UiBuilder::new().max_rect(dr));
                    dui.set_clip_rect(dr.intersect(ui.clip_rect()));
                    mini_browser(&dui, preview_rect, &Palette::new(ThemeMode::Dark, s.accent), CornerRadius::same(10));
                } else {
                    mini_browser(ui, preview_rect, &Palette::new(mode, s.accent), CornerRadius::same(10));
                }
                let t = crate::ui::fade(ui.ctx(), ("theme-card", mode as u8), selected || resp.hovered(), 0.14);
                let ring = if selected { p.accent } else { p.hairline.lerp_to_gamma(p.text2, t * 0.5) };
                ui.painter().rect_stroke(preview_rect, 10, Stroke::new(if selected { 2.0_f32 } else { 1.0_f32 }, ring), StrokeKind::Outside);
                let label = if mode == ThemeMode::System {
                    trf("Automatico · {}", &[("", &if system_dark { tr("scuro") } else { tr("chiaro") })])
                } else {
                    mode.label().to_owned()
                };
                ui.painter().text(pos2(rect.left() + 2.0, rect.bottom() - 12.0), Align2::LEFT_CENTER, label, FontId::proportional(13.0), if selected { p.text } else { p.text2 });
                if resp.clicked() {
                    s.theme = mode;
                }
            }
        });
        ui.add_space(8.0);
    }
}

/// Ruota dei colori: la tinta gira attorno al centro, la saturazione cresce verso il bordo.
/// Sotto, la luminosità. Restituisce true se il colore è cambiato.
fn color_wheel(ui: &mut Ui, p: &Palette, accent: &mut Accent) -> bool {
    let id = Id::new("wheel-hsv");
    // l'HSV si conserva fra un fotogramma e l'altro: col nero la tinta non va persa
    let stored: Option<(f32, f32, f32, [u8; 3])> = ui.ctx().data(|d| d.get_temp(id));
    let (mut h, mut sat, mut v) = match stored {
        Some((h, s, v, rgb)) if rgb == accent.0 => (h, s, v),
        _ => theme::rgb_to_hsv(accent.raw()),
    };
    let mut changed = false;
    let size = 176.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click_and_drag());
    let c = rect.center();
    let r = size / 2.0 - 2.0;
    let mut mesh = egui::Mesh::default();
    let rings = 18;
    let segs = 96;
    mesh.colored_vertex(c, theme::hsv_to_rgb(0.0, 0.0, v));
    for ring in 1..=rings {
        let rr = r * ring as f32 / rings as f32;
        let ss = ring as f32 / rings as f32;
        for seg in 0..segs {
            let a = seg as f32 / segs as f32 * std::f32::consts::TAU;
            mesh.colored_vertex(c + vec2(a.cos(), a.sin()) * rr, theme::hsv_to_rgb(a.to_degrees(), ss, v));
        }
    }
    let idx = |ring: u32, seg: u32| -> u32 { 1 + (ring - 1) * segs + seg % segs };
    for seg in 0..segs {
        mesh.add_triangle(0, idx(1, seg), idx(1, seg + 1));
    }
    for ring in 1..rings {
        for seg in 0..segs {
            let (a, b2, c2, d) = (idx(ring, seg), idx(ring, seg + 1), idx(ring + 1, seg), idx(ring + 1, seg + 1));
            mesh.add_triangle(a, c2, d);
            mesh.add_triangle(a, d, b2);
        }
    }
    ui.painter().add(mesh);
    ui.painter().circle_stroke(c, r, Stroke::new(1.0_f32, p.hairline));
    if (resp.dragged() || resp.clicked()) && let Some(pos) = resp.interact_pointer_pos() {
        let d = pos - c;
        h = d.y.atan2(d.x).to_degrees().rem_euclid(360.0);
        sat = (d.length() / r).min(1.0);
        changed = true;
    }
    let marker = c + vec2(h.to_radians().cos(), h.to_radians().sin()) * sat * r;
    let current = theme::hsv_to_rgb(h, sat, v);
    ui.painter().circle_filled(marker, 8.0, current);
    ui.painter().circle_stroke(marker, 8.0, Stroke::new(2.0_f32, Color32::WHITE));
    ui.painter().circle_stroke(marker, 9.5, Stroke::new(1.0_f32, Color32::from_black_alpha(90)));

    // luminosità
    ui.add_space(12.0);
    let (bar, bresp) = ui.allocate_exact_size(vec2(size, 14.0), Sense::click_and_drag());
    let mut grad = egui::Mesh::default();
    let steps = 24;
    for k in 0..=steps {
        let t = k as f32 / steps as f32;
        let x = bar.left() + bar.width() * t;
        let col = theme::hsv_to_rgb(h, sat, t);
        grad.colored_vertex(pos2(x, bar.top()), col);
        grad.colored_vertex(pos2(x, bar.bottom()), col);
        if k > 0 {
            let i = k as u32 * 2;
            grad.add_triangle(i - 2, i - 1, i);
            grad.add_triangle(i - 1, i + 1, i);
        }
    }
    ui.painter().add(grad);
    ui.painter().rect_stroke(bar, 7, Stroke::new(1.0_f32, p.hairline), StrokeKind::Outside);
    if (bresp.dragged() || bresp.clicked()) && let Some(pos) = bresp.interact_pointer_pos() {
        v = ((pos.x - bar.left()) / bar.width()).clamp(0.05, 1.0);
        changed = true;
    }
    let kx = bar.left() + bar.width() * v;
    ui.painter().circle_filled(pos2(kx, bar.center().y), 9.0, theme::hsv_to_rgb(h, sat, v));
    ui.painter().circle_stroke(pos2(kx, bar.center().y), 9.0, Stroke::new(2.0_f32, Color32::WHITE));

    if changed {
        let rgb = theme::hsv_to_rgb(h, sat, v);
        *accent = Accent([rgb.r(), rgb.g(), rgb.b()]);
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, (h, sat, v, accent.0)));
    changed
}

/// Campioni pronti, il campione "ruota" e, aperta, la ruota con codice esadecimale e anteprima.
fn accent_picker(ui: &mut Ui, p: &Palette, s: &mut Settings, system_dark: bool) {
    let open_id = Id::new("accent-wheel-open");
    let mut open = ui.ctx().data(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
    let custom = !Accent::PRESETS.iter().any(|(a, _)| *a == s.accent);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for (accent, name) in Accent::PRESETS {
            let (rect, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
            let selected = s.accent == accent;
            let t = crate::ui::fade(ui.ctx(), ("swatch", accent.0), selected || resp.hovered(), 0.14);
            ui.painter().circle_filled(rect.center(), 11.0 + t * 1.0, accent.color(p.mode));
            if selected {
                ui.painter().circle_stroke(rect.center(), 15.0, Stroke::new(2.0_f32, accent.color(p.mode)));
            }
            if resp.clicked() {
                s.accent = accent;
            }
            resp.on_hover_text(tr(name));
        }
        // la ruota: un anello con tutte le tinte
        let (rect, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
        let c = rect.center();
        let mut mesh = egui::Mesh::default();
        let segs = 36;
        for k in 0..=segs {
            let a = k as f32 / segs as f32 * std::f32::consts::TAU;
            let col = theme::hsv_to_rgb(a.to_degrees(), 0.65, 0.95);
            mesh.colored_vertex(c + vec2(a.cos(), a.sin()) * 12.0, col);
            mesh.colored_vertex(c + vec2(a.cos(), a.sin()) * 6.0, col);
            if k > 0 {
                let i = k as u32 * 2;
                mesh.add_triangle(i - 2, i - 1, i);
                mesh.add_triangle(i - 1, i + 1, i);
            }
        }
        ui.painter().add(mesh);
        if custom {
            ui.painter().circle_filled(c, 5.0, s.accent.color(p.mode));
            ui.painter().circle_stroke(c, 15.0, Stroke::new(2.0_f32, s.accent.color(p.mode)));
        } else if open || resp.hovered() {
            ui.painter().circle_stroke(c, 15.0, Stroke::new(1.0_f32, p.text2));
        }
        if resp.clicked() {
            open = !open;
        }
        resp.on_hover_text(tr("Colore personalizzato"));
    });
    let ot = crate::ui::fade(ui.ctx(), "accent-wheel-anim", open, 0.18);
    if open || ot > 0.01 {
        ui.add_space(12.0);
        ui.scope(|ui| {
            ui.set_opacity(ot);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 24.0;
                ui.vertical(|ui| {
                    color_wheel(ui, p, &mut s.accent);
                });
                ui.vertical(|ui| {
                    ui.label(RichText::new(tr("Codice")).color(p.text2).size(13.0));
                    let hex_id = Id::new("accent-hex");
                    let mut hex = ui.ctx().data(|d| d.get_temp::<(String, [u8; 3])>(hex_id))
                        .filter(|(_, rgb)| *rgb == s.accent.0)
                        .map(|(h, _)| h)
                        .unwrap_or_else(|| s.accent.hex());
                    let r = ui.add(egui::TextEdit::singleline(&mut hex).font(mono(13.0)).desired_width(112.0));
                    if r.changed() && let Some(a) = Accent::from_hex(&hex) {
                        s.accent = a;
                    }
                    ui.ctx().data_mut(|d| d.insert_temp(hex_id, (hex, s.accent.0)));
                    ui.add_space(16.0);
                    ui.label(RichText::new(tr("Anteprima")).color(p.text2).size(13.0));
                    ui.add_space(4.0);
                    let preview = Palette::new(s.theme.resolve(system_dark), s.accent);
                    let (rect, _) = ui.allocate_exact_size(vec2(220.0, 116.0), Sense::hover());
                    accent_preview(ui, rect, &preview);
                    ui.add_space(8.0);
                    let warn = theme::contrast(preview.accent, preview.bg) < 3.0;
                    if warn {
                        ui.label(RichText::new(tr("Poco contrasto con lo sfondo: scegli un colore più deciso")).color(p.muted).size(12.0));
                    }
                });
            });
        });
    }
    ui.ctx().data_mut(|d| d.insert_temp(open_id, open));
}

/// Il momento del colore: la barra degli indirizzi con lo scudo e il contatore, un
/// interruttore acceso e il pulsante principale, nei colori scelti.
fn accent_preview(ui: &Ui, rect: egui::Rect, t: &Palette) {
    let painter = ui.painter();
    painter.rect_filled(rect, 12, t.bg);
    painter.rect_stroke(rect, 12, Stroke::new(1.0_f32, t.hairline), StrokeKind::Inside);
    let bar = egui::Rect::from_min_size(rect.min + vec2(12.0, 12.0), vec2(rect.width() - 24.0, 28.0));
    painter.rect_filled(bar, 8, t.raised);
    painter.text(pos2(bar.left() + 14.0, bar.center().y), Align2::CENTER_CENTER, ic::LOCK, FontId::new(12.0, theme::icons()), t.muted);
    painter.text(pos2(bar.left() + 28.0, bar.center().y), Align2::LEFT_CENTER, "repubblica.it", FontId::proportional(12.0), t.text2);
    painter.text(pos2(bar.right() - 34.0, bar.center().y), Align2::CENTER_CENTER, ic::SHIELD_CHECK, FontId::new(13.0, theme::icons()), t.accent);
    painter.text(pos2(bar.right() - 24.0, bar.center().y), Align2::LEFT_CENTER, "12", mono(11.0), t.text2);
    // interruttore acceso
    let tg = egui::Rect::from_min_size(pos2(rect.left() + 12.0, bar.bottom() + 16.0), vec2(36.0, 20.0));
    painter.rect_filled(tg, 10, t.accent);
    painter.circle_filled(pos2(tg.right() - 10.0, tg.center().y), 7.0, t.on_accent);
    painter.text(pos2(tg.right() + 10.0, tg.center().y), Align2::LEFT_CENTER, tr("Protezione attiva"), FontId::proportional(12.0), t.text);
    // pulsante principale
    let btn = egui::Rect::from_min_size(pos2(rect.left() + 12.0, tg.bottom() + 12.0), vec2(96.0, 24.0));
    painter.rect_filled(btn, 6, t.accent);
    painter.text(btn.center(), Align2::CENTER_CENTER, tr("Inizia"), medium(12.0), t.on_accent);
}

/// Controllo a segmenti, come le scelte rapide di Firefox.
fn segments<T: PartialEq + Copy>(ui: &mut Ui, p: &Palette, value: &mut T, options: &[(T, &str)], width: f32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (i, (option, label)) in options.iter().enumerate() {
            let selected = *value == *option;
            let (rect, resp) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
            let t = crate::ui::fade(ui.ctx(), (ui.id(), "seg", i), selected, 0.14);
            let h = crate::ui::fade(ui.ctx(), (ui.id(), "seg-h", i), resp.hovered(), 0.1);
            ui.painter().rect_filled(rect, 8, p.hover.gamma_multiply(h).lerp_to_gamma(p.raised, t));
            ui.painter().rect_stroke(rect, 8, Stroke::new(1.0_f32, p.hairline.lerp_to_gamma(p.accent, t)), StrokeKind::Inside);
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, *label, FontId::proportional(13.0), p.text2.lerp_to_gamma(p.text, t));
            if resp.clicked() {
                *value = *option;
            }
        }
    });
}

/// Lingue con il loro nome scritto nella lingua stessa: chi non legge quella attuale trova
/// comunque la propria.
fn language_choice(ui: &mut Ui, p: &Palette, s: &mut Settings) {
    let mut lang = s.lang();
    let options: Vec<(crate::i18n::Lang, &str)> = crate::i18n::Lang::ALL.iter().map(|l| (*l, l.native_name())).collect();
    segments(ui, p, &mut lang, &options, 112.0);
    if Some(lang) != s.language {
        s.language = Some(lang);
    }
}

fn sleep_choice(ui: &mut Ui, p: &Palette, s: &mut Settings) {
    segments(ui, p, &mut s.sleep_tabs_after_min, &[(5, "5 min"), (15, "15 min"), (30, "30 min"), (60, tr("1 ora")), (0, tr("Mai"))], 72.0);
}

fn general_section(ui: &mut Ui, p: &Palette, s: &mut Settings) {
    group(ui, p, tr("Lingua"));
    language_choice(ui, p, s);
    ui.add_space(4.0);
    note(ui, p, tr("Menu e impostazioni cambiano subito. Ai siti la lingua preferita arriva dal prossimo avvio"));

    group(ui, p, tr("Avvio"));
    checkbox(ui, p, &mut s.restore_session, tr("Riapri finestre e schede precedenti"));

    group(ui, p, tr("Aggiornamenti di Renvo"));
    note(ui, p, &trf("Versione {}", &[("", &crate::update::CURRENT)]));
    checkbox(ui, p, &mut s.auto_update, tr("Installa automaticamente gli aggiornamenti (consigliato)"));
    let was_beta = s.beta_updates;
    checkbox(ui, p, &mut s.beta_updates, tr("Ricevi le versioni beta"));
    if s.beta_updates != was_beta {
        crate::update::set_beta(s.beta_updates);
        crate::update::check_now();
    }
    if s.beta_updates {
        ui.label(RichText::new(tr("Le beta arrivano prima ma possono avere difetti. Spegnendo l'opzione resti sulla beta installata fino alla prossima versione stabile")).color(p.muted).size(12.0));
    }
    ui.label(RichText::new(tr("Renvo chiede a GitHub se c'è una versione nuova all'avvio e ogni 30 minuti; GitHub vede solo l'indirizzo IP e la versione. Disattivato, nessuna richiesta parte")).color(p.muted).size(12.0));

    group(ui, p, tr("Schede"));
    checkbox(ui, p, &mut s.open_tabs_next, tr("Apri le nuove schede accanto a quella attuale"));
    checkbox(ui, p, &mut s.switch_to_new_tabs, tr("Passa subito alle schede aperte dai link"));
    checkbox(ui, p, &mut s.close_window_with_last_tab, tr("Chiudi Renvo quando chiudi l'ultima scheda"));
    ui.add_space(8.0);
    note(ui, p, tr("Sospendi le schede in background inattive da più di"));
    sleep_choice(ui, p, s);
    ui.add_space(4.0);
    ui.label(RichText::new(tr("Una scheda sospesa libera tutta la memoria del motore e si ricarica quando la riapri")).color(p.muted).size(12.0));

    group(ui, p, tr("Prestazioni"));
    checkbox(ui, p, &mut s.hardware_acceleration, tr("Usa l'accelerazione hardware quando disponibile"));
    ui.label(RichText::new(tr("Le pagine vengono disegnate dalla scheda video. Disattivala solo se vedi pagine nere, sfarfallii o colori sbagliati: Renvo userà il processore. Vale dal prossimo avvio")).color(p.muted).size(12.0));
}

fn appearance_section(ui: &mut Ui, p: &Palette, s: &mut Settings, system_dark: bool, logo: Option<&egui::TextureHandle>) {
    group(ui, p, tr("Tema dell'app"));
    theme_cards(ui, p, s, system_dark);

    group(ui, p, tr("Colore d'accento"));
    note(ui, p, tr("Colora lo scudo, la selezione e i pulsanti principali. Le superfici restano neutre"));
    ui.add_space(4.0);
    accent_picker(ui, p, s, system_dark);

    group(ui, p, tr("Barra degli strumenti"));
    note(ui, p, tr("Densità"));
    segments(ui, p, &mut s.density, &[(Density::Compatta, tr("Compatta")), (Density::Normale, tr("Normale")), (Density::Ampia, tr("Ampia"))], 96.0);
    ui.add_space(8.0);
    checkbox(ui, p, &mut s.show_home_button, tr("Mostra il pulsante Pagina iniziale"));
    checkbox(ui, p, &mut s.trim_urls, tr("Nascondi https:// e www. nella barra degli indirizzi"));
    checkbox(ui, p, &mut s.show_zoom_badge, tr("Mostra il livello di zoom nella barra degli indirizzi"));

    group(ui, p, tr("Animazioni"));
    checkbox(ui, p, &mut s.reduce_motion, tr("Riduci le animazioni dell'interfaccia"));

    group(ui, p, "Zoom");
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Zoom predefinito")).color(p.text2).size(13.0));
        ui.add_space(8.0);
        let mut percent = (s.default_zoom * 100.0).round() as i32;
        let options: Vec<(i32, String)> = [50, 67, 80, 90, 100, 110, 120, 133, 150, 170, 200]
            .iter()
            .map(|v| (*v, format!("{v}%")))
            .collect();
        let refs: Vec<(i32, &str)> = options.iter().map(|(v, l)| (*v, l.as_str())).collect();
        combo(ui, "zoom", &mut percent, &refs, 96.0);
        s.default_zoom = percent as f32 / 100.0;
    });

    group(ui, p, tr("Pagina iniziale"));
    note(ui, p, tr("Logo"));
    segments(ui, p, &mut s.ntp_logo, &[(LogoSize::Nascosto, tr("Nascosto")), (LogoSize::Piccolo, tr("Piccolo")), (LogoSize::Medio, tr("Medio")), (LogoSize::Grande, tr("Grande"))], 88.0);
    if let Some(logo) = logo && s.ntp_logo != LogoSize::Nascosto {
        ui.add_space(8.0);
        let side = s.ntp_logo.points() * 0.5;
        ui.add(egui::Image::new(logo).fit_to_exact_size(vec2(side, side)));
    }
    ui.add_space(12.0);
    note(ui, p, tr("Widget sotto la barra di ricerca"));
    checkbox(ui, p, &mut s.ntp_clock, tr("Orologio e data"));
    checkbox(ui, p, &mut s.ntp_top_sites, tr("Siti più visitati, dalla cronologia"));
    checkbox(ui, p, &mut s.ntp_notes, tr("Nota veloce, salvata solo su questo PC"));
    checkbox(ui, p, &mut s.ntp_shortcuts, tr("Scorciatoie da tastiera"));
    checkbox(ui, p, &mut s.ntp_stats, tr("Riepilogo protezioni: tracker, pop-up e link ripuliti finora"));
}

fn home_section(ui: &mut Ui, p: &Palette, s: &mut Settings) {
    group(ui, p, tr("Nuove finestre e schede"));
    note(ui, p, tr("Scegli cosa vedere all'apertura della pagina iniziale, di nuove finestre e di nuove schede"));
    ui.add_space(8.0);
    egui::Grid::new("home-grid").num_columns(2).spacing([24.0, 12.0]).show(ui, |ui| {
        ui.label(RichText::new(tr("Pagina iniziale e nuove finestre")).color(p.text).size(14.0));
        combo(ui, "home-mode", &mut s.home_mode, &[
            (HomeMode::Renvo, tr("Pagina iniziale di Renvo (predefinita)")),
            (HomeMode::Personalizzata, tr("Indirizzo personalizzato")),
            (HomeMode::Vuota, tr("Pagina vuota")),
        ], 280.0);
        ui.end_row();
        if s.home_mode == HomeMode::Personalizzata {
            ui.label("");
            ui.add(egui::TextEdit::singleline(&mut s.home_page).hint_text(tr("Incolla un indirizzo")).desired_width(280.0));
            ui.end_row();
        }
        ui.label(RichText::new(tr("Nuove schede")).color(p.text).size(14.0));
        combo(ui, "newtab-mode", &mut s.new_tab_mode, &[
            (NewTabMode::Renvo, tr("Pagina iniziale di Renvo (predefinita)")),
            (NewTabMode::Vuota, tr("Pagina vuota")),
        ], 280.0);
        ui.end_row();
    });
    ui.add_space(8.0);
    if small_button(ui, p, tr("Ripristina predefiniti"), false).clicked() {
        let d = Settings::default();
        s.home_mode = d.home_mode;
        s.home_page = d.home_page;
        s.new_tab_mode = d.new_tab_mode;
        s.ntp_search = d.ntp_search;
        s.ntp_shortcuts = d.ntp_shortcuts;
        s.ntp_stats = d.ntp_stats;
        s.ntp_logo = d.ntp_logo;
        s.ntp_clock = d.ntp_clock;
        s.ntp_top_sites = d.ntp_top_sites;
    }
    ui.add_space(12.0);
    note(ui, p, tr("Logo, barra di ricerca e widget della pagina iniziale sono in Personalizzazione"));
}

fn search_section(ui: &mut Ui, p: &Palette, s: &mut Settings) {
    group(ui, p, tr("Motore di ricerca predefinito"));
    note(ui, p, tr("Questo è il motore di ricerca predefinito usato nella barra degli indirizzi e nella pagina iniziale"));
    ui.add_space(4.0);
    ui.add_space(4.0);
    // Icona di ogni motore: non è inclusa in Renvo, la consegna il sito del motore (come fa
    // ogni browser con le favicon). Finché non arriva, o se non arriva, resta l'iniziale.
    for engine in SearchEngine::ALL {
        let selected = s.search == engine;
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
        let t = crate::ui::fade(ui.ctx(), ("engine-hover", engine.label()), resp.hovered() || selected, 0.1);
        if t > 0.0 {
            ui.painter().rect_filled(rect, 10, if selected { p.raised } else { p.hover.gamma_multiply(t) });
        }
        if selected {
            ui.painter().rect_stroke(rect, 10, Stroke::new(1.0_f32, p.accent.gamma_multiply(0.7)), egui::StrokeKind::Inside);
        }
        let tile = egui::Rect::from_center_size(pos2(rect.left() + 30.0, rect.center().y), vec2(32.0, 32.0));
        ui.painter().rect_filled(tile, 8, p.card);
        ui.painter().rect_stroke(tile, 8, Stroke::new(1.0_f32, p.hairline), egui::StrokeKind::Inside);
        if let Some(tex) = crate::icons::get(ui.ctx(), engine.host(), true) {
            let r = egui::Rect::from_center_size(tile.center(), vec2(20.0, 20.0));
            ui.painter().image(tex.id(), r, egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        } else {
            let letter = engine.label().chars().next().unwrap_or('?').to_string();
            ui.painter().text(tile.center(), Align2::CENTER_CENTER, letter, medium(15.0), if selected { p.accent } else { p.text2 });
        }
        ui.painter().text(pos2(rect.left() + 58.0, rect.top() + 17.0), Align2::LEFT_CENTER, engine.label(), FontId::proportional(14.0), p.text);
        let g = ui.painter().layout(engine.note().to_owned(), FontId::proportional(12.0), p.muted, rect.width() - 72.0);
        ui.painter().with_clip_rect(rect).galley(pos2(rect.left() + 58.0, rect.top() + 28.0), g, p.muted);
        if resp.clicked() {
            s.search = engine;
        }
        ui.add_space(4.0);
    }
    ui.add_space(4.0);
    ui.label(RichText::new(tr("I nomi e le icone dei motori di ricerca sono marchi dei rispettivi proprietari. Le icone non sono incluse in Renvo: le scarica il browser dal sito di ciascun motore, come le icone di ogni sito che visiti")).color(p.muted).size(12.0));

    group(ui, p, tr("Suggerimenti di ricerca"));
    checkbox(ui, p, &mut s.search_suggestions, tr("Mostra i suggerimenti del motore di ricerca mentre scrivi"));
    let provider = match s.search {
        SearchEngine::Startpage => tr("DuckDuckGo, perché Startpage non offre suggerimenti pubblici"),
        other => other.label(),
    };
    ui.label(RichText::new(trf("Il testo scritto nella barra viene inviato a {provider}", &[("provider", &provider)])).color(p.muted).size(12.0));
    ui.add_space(4.0);
    checkbox(ui, p, &mut s.suggest_in_private, tr("Mostra i suggerimenti di ricerca anche nelle finestre anonime"));

    group(ui, p, tr("Barra degli indirizzi"));
    note(ui, p, tr("Quando scrivi nella barra degli indirizzi, suggerisci"));
    checkbox(ui, p, &mut s.suggest_history, tr("Pagine della cronologia"));
    checkbox(ui, p, &mut s.suggest_tabs, tr("Schede aperte"));
}

/// Riquadro di un livello di protezione, come le schede di Firefox; quello scelto si apre e
/// mostra cosa viene bloccato.
fn protection_card(ui: &mut Ui, p: &Palette, s: &mut Settings, level: ProtectionLevel) {
    let selected = s.protection == level;
    let frame = Frame::NONE
        .fill(if selected { p.raised } else { p.card })
        .stroke(Stroke::new(1.0_f32, if selected { p.accent } else { p.hairline }))
        .corner_radius(12)
        .inner_margin(Margin::same(16));
    let response = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        if radio(ui, p, selected, level.label(), level.note()) {
            s.protection = level;
        }
        if !selected {
            return;
        }
        ui.add_space(8.0);
        if level == ProtectionLevel::Personalizzata {
            ui.add_space(4.0);
            checkbox(ui, p, &mut s.custom_trackers, tr("Tracker e contenuti traccianti (EasyPrivacy, filtri privacy di uBlock Origin)"));
            checkbox(ui, p, &mut s.custom_ads, tr("Pubblicità (EasyList)"));
            checkbox(ui, p, &mut s.custom_third_party, tr("Frame e font caricati da altri domini"));
            checkbox(ui, p, &mut s.custom_fingerprinting, tr("Fingerprinter: presentati come Firefox, il profilo più diffuso"));
        } else {
            ui.label(RichText::new(tr("Renvo blocca:")).color(p.text2).size(13.0));
            ui.add_space(4.0);
            let mut items = vec![
                tr("Tracker e contenuti traccianti"),
                tr("Pubblicità e reti pubblicitarie"),
                tr("Pop-up aperti senza un tuo clic"),
                tr("Fingerprinter: Renvo si presenta come Firefox"),
            ];
            if level == ProtectionLevel::Restrittiva {
                items.push(tr("Frame e font caricati da altri domini"));
            }
            for item in items {
                ui.horizontal(|ui| {
                    ui.add_space(28.0);
                    let (r, _) = ui.allocate_exact_size(vec2(6.0, 18.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 2.5, p.text2);
                    ui.label(RichText::new(item).color(p.text).size(13.0));
                });
            }
        }
    });
    // Solo i riquadri chiusi sono cliccabili per intero: su quello aperto il clic deve
    // arrivare alle caselle che contiene (prima le copriva, e "Personalizzata" non si usava).
    if !selected && response.response.interact(Sense::click()).clicked() {
        s.protection = level;
    }
    ui.add_space(8.0);
}

fn privacy_section(b: &mut Browser, ui: &mut Ui, p: &Palette, s: &mut Settings) {
    group(ui, p, tr("Protezione antitracciamento avanzata"));
    note(ui, p, tr("I tracker ti seguono online per raccogliere informazioni sulle tue abitudini e i tuoi interessi. Renvo li blocca, insieme alle pubblicità, prima che la richiesta parta"));
    if row_with_button(ui, p, tr("Liste: EasyList, EasyPrivacy, filtri privacy di uBlock Origin"), tr("Gestisci eccezioni…")) {
        b.overlays.exceptions = Some(ExceptionList::Shield);
    }
    ui.add_space(8.0);
    for level in ProtectionLevel::ALL {
        protection_card(ui, p, s, level);
    }
    checkbox(ui, p, &mut s.strip_tracking_params, tr("Rimuovi dai link i parametri di tracciamento (utm, fbclid, gclid e simili)"));
    checkbox(ui, p, &mut s.cosmetic_filtering, tr("Nascondi gli spazi vuoti lasciati dalle pubblicità bloccate"));

    group(ui, p, tr("Scudi"));
    note(ui, p, tr("Protezioni in più, come gli Shields di Brave. Ognuna si può cambiare per un singolo sito dal lucchetto nella barra degli indirizzi"));
    ui.add_space(4.0);
    checkbox(ui, p, &mut s.block_scripts, tr("Blocca JavaScript su tutti i siti"));
    ui.label(RichText::new(tr("Pagine più leggere e senza tracciamento via script, ma molti siti smettono di funzionare. Puoi riattivarlo sito per sito")).color(p.muted).size(12.0));
    if !s.script_allowed_sites.is_empty() || !s.script_blocked_sites.is_empty() {
        ui.label(RichText::new(trf(
            "Eccezioni: JavaScript consentito su {}, bloccato su {}",
            &[("", &s.script_allowed_sites.len()), ("", &s.script_blocked_sites.len())],
        )).color(p.muted).size(12.0));
    }
    ui.add_space(8.0);
    note(ui, p, tr("Fingerprinting"));
    segments(ui, p, &mut s.fingerprint_mode, &[(FingerprintMode::Consenti, tr("Consenti")), (FingerprintMode::Standard, tr("Standard")), (FingerprintMode::Rigoroso, tr("Rigoroso"))], 96.0);
    ui.add_space(4.0);
    ui.label(RichText::new(match s.fingerprint_mode {
        FingerprintMode::Consenti => tr("I siti vedono Renvo per quello che è"),
        FingerprintMode::Standard => tr("Renvo si presenta come Firefox, il profilo più diffuso"),
        FingerprintMode::Rigoroso => tr("In più: valori hardware generici e piccole variazioni casuali nelle letture del canvas, diverse per ogni sito"),
    }).color(p.muted).size(12.0));
    ui.add_space(8.0);
    checkbox(ui, p, &mut s.block_social_embeds, tr("Blocca pulsanti e riquadri dei social (Facebook, X, LinkedIn e simili)"));
    checkbox(ui, p, &mut s.block_cookie_notices, tr("Nascondi i banner dei cookie (EasyList Cookie)"));
    checkbox(ui, p, &mut s.forget_sites_on_close, tr("Dimentica cookie e dati di un sito quando ne chiudi l'ultima scheda"));

    group(ui, p, tr("Preferenze privacy dei siti web"));
    checkbox(ui, p, &mut s.global_privacy_control, tr("Comunica ai siti web di non vendere né condividere i miei dati (Global Privacy Control)"));

    group(ui, p, tr("Cookie e dati dei siti web"));
    note(ui, p, &trf("Cookie, dati dei siti e cache sono salvati in {}", &[("", &crate::settings::profile_dir().display())]));
    ui.horizontal(|ui| {
        if small_button(ui, p, tr("Elimina dati…"), false).clicked() {
            b.overlays.clear_dialog = true;
        }
    });
    ui.add_space(4.0);
    checkbox(ui, p, &mut s.clear_on_exit, tr("Elimina cookie e dati dei siti web alla chiusura di Renvo"));

    group(ui, p, tr("Cronologia"));
    checkbox(ui, p, &mut s.remember_history, tr("Ricorda la cronologia di navigazione"));
    let count = b.history.entries.len();
    ui.label(RichText::new(trf("{} pagine. Resta solo su questo PC e serve ai suggerimenti della barra degli indirizzi. Le finestre anonime non la salvano", &[("", &fmt_count(count as u64))])).color(p.muted).size(12.0));
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if small_button(ui, p, tr("Cancella cronologia"), false).clicked() {
            b.clear_history();
        }
    });

    group(ui, p, tr("Permessi"));
    for (key, label) in PERMISSIONS {
        let label = tr(label);
        let glyph = match key {
            "location" => ic::GLOBE,
            "notifications" => ic::ALERT,
            _ => ic::WINDOW,
        };
        let mut clicked = false;
        ui.horizontal(|ui| {
            ui.set_min_height(32.0);
            ui.label(theme::icon(glyph, p.muted));
            ui.label(RichText::new(label).color(p.text).size(14.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                clicked = small_button(ui, p, tr("Impostazioni…"), false).clicked();
            });
        });
        if clicked {
            b.overlays.exceptions = Some(ExceptionList::Permission(key));
        }
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_width(ui.available_width() - 120.0);
            checkbox(ui, p, &mut s.block_popups, tr("Blocca finestre pop-up"));
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if small_button(ui, p, tr("Eccezioni…"), false).clicked() {
                b.overlays.exceptions = Some(ExceptionList::Popups);
            }
        });
    });

    group(ui, p, tr("Modalità solo HTTPS"));
    note(ui, p, tr("HTTPS offre una connessione sicura e cifrata fra Renvo e i siti. Se un sito non lo supporta puoi aprirlo in HTTP dal pannello delle protezioni"));
    for (mode, label) in [
        (HttpsMode::TutteLeFinestre, tr("Attiva la modalità solo HTTPS in tutte le finestre")),
        (HttpsMode::SoloAnonime, tr("Attiva la modalità solo HTTPS solo nelle finestre anonime")),
        (HttpsMode::Disattivata, tr("Non attivare la modalità solo HTTPS")),
    ] {
        if radio(ui, p, s.https_mode == mode, label, "") {
            s.https_mode = mode;
        }
    }
    if row_with_button(ui, p, "", tr("Gestisci eccezioni…")) {
        b.overlays.exceptions = Some(ExceptionList::Https);
    }
}

/// Versione installata, ultima disponibile, ultimo controllo e "Controlla aggiornamenti".
fn updates_panel(b: &mut Browser, ui: &mut Ui, p: &Palette) {
    use crate::update::Phase;
    group(ui, p, tr("Aggiornamenti"));
    let st = crate::update::status();
    let value_row = |ui: &mut Ui, label: &str, value: &str| {
        ui.horizontal(|ui| {
            ui.set_min_height(28.0);
            ui.label(RichText::new(label).color(p.text2).size(13.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(value).font(mono(13.0)).color(p.text));
            });
        });
    };
    value_row(ui, tr("Versione installata"), crate::update::CURRENT);
    value_row(ui, tr("Ultima versione disponibile"), st.latest.as_deref().unwrap_or("–"));
    let last = st.last_check.map(crate::ui::fmt_date_time).unwrap_or_else(|| tr("Mai controllato").to_owned());
    value_row(ui, tr("Ultimo controllo"), &last);
    ui.add_space(8.0);

    if !crate::update::enabled() {
        note(ui, p, tr("Gli aggiornamenti valgono per Renvo installato con il setup"));
        return;
    }
    let busy = matches!(st.phase, Phase::Checking | Phase::Downloading { .. });
    if busy {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
    }
    let (text, color) = match (&st.phase, &b.update_ready) {
        (_, Some(ready)) => (trf("Renvo {} è pronto: riavvia per installarlo", &[("", &ready.version)]), p.text),
        (Phase::Checking, _) => (tr("Controllo in corso…").to_owned(), p.muted),
        (Phase::Downloading { done, total: Some(total) }, _) if *total > 0 => {
            (trf("Download dell'aggiornamento… {}%", &[("", &(done * 100 / total))]), p.muted)
        },
        (Phase::Downloading { .. }, _) => (tr("Download dell'aggiornamento…").to_owned(), p.muted),
        (Phase::Failed(e), _) => (trf("Ultimo tentativo non riuscito: {}", &[("", e)]), p.negative),
        (Phase::Idle, None) if st.latest.as_deref().is_some_and(|v| !crate::update::is_newer(v, crate::update::CURRENT)) => {
            (tr("Renvo è aggiornato").to_owned(), p.text2)
        },
        (Phase::Idle, None) => (String::new(), p.muted),
    };
    ui.horizontal(|ui| {
        ui.set_min_height(32.0);
        ui.add(egui::Label::new(RichText::new(text).color(color).size(13.0)).wrap());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if b.update_ready.is_some() {
                if small_button(ui, p, tr("Riavvia e aggiorna"), true).clicked() {
                    b.overlays.update_confirm = true;
                }
            } else {
                ui.add_enabled_ui(!busy, |ui| {
                    if small_button(ui, p, tr("Controlla aggiornamenti"), false).clicked() {
                        crate::update::check_now();
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                    }
                });
            }
        });
    });
}

fn about_section(b: &mut Browser, ui: &mut Ui, p: &Palette) {
    ui.add_space(16.0);
    ui.horizontal(|ui| {
        if let Some(logo) = &b.logo {
            ui.add(egui::Image::new(logo).fit_to_exact_size(vec2(56.0, 56.0)));
        }
        ui.add_space(8.0);
        ui.vertical(|ui| {
            ui.label(RichText::new("Renvo").font(medium(22.0)).color(p.text));
            ui.label(RichText::new(trf("Versione {}", &[("", &env!("CARGO_PKG_VERSION"))])).font(mono(12.0)).color(p.muted));
        });
    });
    ui.add_space(12.0);
    note(ui, p, tr("Browser open source scritto in Rust. Motore web Servo 0.9, nato in Mozilla Research. Blocco dei contenuti con adblock-rust, il motore di filtri di Brave. Distribuito con licenza MPL 2.0"));
    ui.add_space(4.0);
    note(ui, p, tr("Nessuna telemetria: Renvo non raccoglie dati su di te né sul tuo uso del browser"));
    ui.add_space(8.0);
    let repo = format!("https://github.com/{}", crate::update::REPO);
    if ui.link(tr("Novità di questa versione")).clicked() {
        if let Ok(url) = url::Url::parse(&crate::internal::Page::WhatsNew.url()) {
            b.overlays.settings = false;
            b.new_tab(Some(url));
        }
    }
    ui.hyperlink_to(trf("Codice sorgente: github.com/{}", &[("", &crate::update::REPO)]), &repo);
    ui.hyperlink_to(tr("Informativa sulla privacy"), format!("{repo}/blob/main/PRIVACY.md"));
    ui.hyperlink_to(tr("Licenze di terze parti"), format!("{repo}/blob/main/THIRD-PARTY-NOTICES.md"));
    ui.hyperlink_to(tr("Segnala un problema di sicurezza"), format!("{repo}/blob/main/SECURITY.md"));

    updates_panel(b, ui, p);

    group(ui, p, tr("Dati e statistiche"));
    ui.label(RichText::new(trf("Dati e profilo: {}", &[("", &crate::settings::data_dir().display())])).font(mono(12.0)).color(p.muted));
    ui.add_space(8.0);
    let t = b.shared.shield.borrow().totals.clone();
    let rows = [
        (tr("Richieste bloccate"), t.blocked),
        (tr("Pop-up fermati"), t.popups),
        (tr("Parametri di tracciamento rimossi"), t.params),
        (tr("Connessioni portate su HTTPS"), t.upgrades),
    ];
    for (label, n) in rows {
        ui.horizontal(|ui| {
            ui.set_min_height(28.0);
            ui.label(RichText::new(label).color(p.text2).size(13.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(fmt_count(n)).font(mono(13.0)).color(p.text));
            });
        });
    }
}

// ---------------------------------------------------------------------------------------------
// Finestra delle impostazioni

pub fn settings_window(b: &mut Browser, ui: &mut Ui, p: &Palette) {
    let screen = ui.ctx().content_rect();
    let anim = crate::ui::fade(ui.ctx(), "anim-settings", true, 0.2);
    ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Middle, Id::new("dim-settings"))).rect_filled(screen, 0, Color32::from_black_alpha((140.0 * anim) as u8));
    let mut settings = b.settings().clone();
    let before = settings.clone();
    let mut close = false;
    let mut redo_onboarding = false;
    let size = vec2(900.0_f32.min(screen.width() - 48.0), 640.0_f32.min(screen.height() - 48.0));
    let system_dark = b.system_dark;

    egui::Area::new(Id::new("settings")).order(egui::Order::Foreground).fixed_pos(screen.center() + vec2(0.0, (1.0 - anim) * 12.0)).pivot(Align2::CENTER_CENTER).show(ui.ctx(), |ui| {
        ui.set_opacity(anim);
        Frame::NONE.fill(p.card).stroke(Stroke::new(1.0_f32, p.hairline)).corner_radius(16).shadow(ui.visuals().window_shadow).show(ui, |ui| {
            ui.set_min_size(size);
            ui.set_max_size(size);
            ui.horizontal_top(|ui| {
                // barra laterale, come in Firefox
                Frame::NONE.fill(p.bg).corner_radius(CornerRadius { nw: 16, sw: 16, ne: 0, se: 0 }).inner_margin(Margin::same(12)).show(ui, |ui| ui.vertical(|ui| {
                    ui.set_width(216.0);
                    ui.set_min_height(size.y - 24.0);
                    ui.add_space(8.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for (i, (name, glyph)) in SECTIONS.iter().enumerate() {
                        let name = &tr(name);
                        let selected = b.overlays.settings_section == i && b.overlays.settings_query.is_empty();
                        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
                        if selected {
                            ui.painter().rect_filled(r, 8, p.raised);
                            ui.painter().rect_filled(egui::Rect::from_min_size(pos2(r.left(), r.top() + 8.0), vec2(3.0, 20.0)), 2, p.accent);
                        } else if resp.hovered() {
                            ui.painter().rect_filled(r, 8, p.hover);
                        }
                        ui.painter().text(pos2(r.left() + 20.0, r.center().y), Align2::CENTER_CENTER, *glyph, FontId::new(16.0, theme::icons()), if selected { p.accent } else { p.muted });
                        ui.painter().text(pos2(r.left() + 40.0, r.center().y), Align2::LEFT_CENTER, *name, FontId::proportional(14.0), if selected { p.text } else { p.text2 });
                        if resp.clicked() {
                            b.overlays.settings_section = i;
                            b.overlays.settings_query.clear();
                        }
                    }
                }));

                Frame::NONE.inner_margin(Margin { left: 32, right: 24, top: 16, bottom: 16 }).show(ui, |ui| ui.vertical(|ui| {
                    let content_w = size.x - 240.0 - 56.0;
                    ui.set_width(content_w);
                    // in alto: titolo, ricerca nelle impostazioni, chiudi
                    ui.horizontal(|ui| {
                        let title = if b.overlays.settings_query.is_empty() { tr(SECTIONS[b.overlays.settings_section].0) } else { tr("Risultati della ricerca") };
                        ui.label(RichText::new(title).font(medium(22.0)).color(p.text));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(ui, p, ic::CLOSE, true, tr("Chiudi  Esc")).clicked() {
                                close = true;
                            }
                            ui.add(
                                egui::TextEdit::singleline(&mut b.overlays.settings_query)
                                    .hint_text(tr("Trova nelle impostazioni"))
                                    .desired_width(220.0),
                            );
                        });
                    });
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical().id_salt(("settings-scroll", b.overlays.settings_section)).max_height(size.y - 72.0).auto_shrink([false, false]).show(ui, |ui| {
                        ui.set_width(content_w - 12.0);
                        let query = b.overlays.settings_query.trim().to_lowercase();
                        if !query.is_empty() {
                            let hits: Vec<&(&str, usize)> = INDEX
                                .iter()
                                .filter(|(text, _)| text.to_lowercase().contains(&query) || tr(text).to_lowercase().contains(&query))
                                .collect();
                            ui.add_space(16.0);
                            if hits.is_empty() {
                                note(ui, p, tr("Nessun risultato nelle impostazioni"));
                            }
                            for (text, section) in hits {
                                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
                                if resp.hovered() {
                                    ui.painter().rect_filled(r, 8, p.hover);
                                }
                                ui.painter().text(pos2(r.left() + 12.0, r.top() + 14.0), Align2::LEFT_CENTER, tr(text), FontId::proportional(14.0), p.text);
                                ui.painter().text(pos2(r.left() + 12.0, r.top() + 32.0), Align2::LEFT_CENTER, tr(SECTIONS[*section].0), FontId::proportional(12.0), p.muted);
                                if resp.clicked() {
                                    b.overlays.settings_section = *section;
                                    b.overlays.settings_query.clear();
                                }
                            }
                            return;
                        }
                        match b.overlays.settings_section {
                            0 => general_section(ui, p, &mut settings),
                            1 => {
                                let logo = b.logo.clone();
                                appearance_section(ui, p, &mut settings, system_dark, logo.as_ref())
                            },
                            2 => home_section(ui, p, &mut settings),
                            3 => search_section(ui, p, &mut settings),
                            4 => privacy_section(b, ui, p, &mut settings),
                            _ => {
                                about_section(b, ui, p);
                                ui.add_space(16.0);
                                if secondary_button(ui, p, tr("Rifai la configurazione iniziale")).clicked() {
                                    redo_onboarding = true;
                                }
                            },
                        }
                        ui.add_space(24.0);
                    });
                }));
            });
        });
    });

    if b.overlays.exceptions.is_some() {
        exceptions_dialog(b, ui, p, &mut settings);
    } else if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        close = true;
    }
    if settings_differ(&before, &settings) {
        *b.shared.settings.borrow_mut() = settings;
        b.apply_settings_change(&before);
    }
    if redo_onboarding {
        b.overlays.onboarding = Some(0);
        close = true;
    }
    if close {
        b.overlays.settings = false;
        b.overlays.settings_query.clear();
    }
}

/// Elenco di eccezioni: siti, stato, rimozione. Come le finestre "Eccezioni" di Firefox.
fn exceptions_dialog(b: &mut Browser, ui: &mut Ui, p: &Palette, s: &mut Settings) {
    let Some(kind) = b.overlays.exceptions else { return };
    let screen = ui.ctx().content_rect();
    let mut close = false;
    let (title, description) = match kind {
        ExceptionList::Shield => (tr("Eccezioni: protezione antitracciamento"), tr("Su questi siti la protezione è disattivata. Si aggiungono dal pannello dello scudo nella barra degli indirizzi")),
        ExceptionList::Popups => (tr("Siti autorizzati: pop-up"), tr("Questi siti possono aprire finestre pop-up")),
        ExceptionList::Https => (tr("Eccezioni: modalità solo HTTPS"), tr("Questi siti vengono aperti in HTTP, senza cifratura")),
        ExceptionList::Permission(key) => (match key {
            "location" => tr("Impostazioni: posizione"),
            "camera" => tr("Impostazioni: fotocamera"),
            "microphone" => tr("Impostazioni: microfono"),
            _ => tr("Impostazioni: notifiche"),
        }, tr("Siti per cui hai già deciso. Le altre richieste ti verranno chieste di volta in volta")),
    };

    ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("dim-exc"))).rect_filled(screen, 0, Color32::from_black_alpha(90));
    egui::Area::new(Id::new("exceptions")).order(egui::Order::Tooltip).fixed_pos(screen.center()).pivot(Align2::CENTER_CENTER).show(ui.ctx(), |ui| {
        Frame::NONE.fill(p.card).stroke(Stroke::new(1.0_f32, p.hairline)).corner_radius(14).inner_margin(Margin::same(24)).shadow(ui.visuals().window_shadow).show(ui, |ui| {
            ui.set_width(520.0);
            ui.label(RichText::new(title).font(medium(17.0)).color(p.text));
            ui.add_space(4.0);
            note(ui, p, description);
            ui.add_space(12.0);

            // elenco
            let entries: Vec<(String, String)> = match kind {
                ExceptionList::Shield => s.shield_off_sites.iter().map(|h| (h.clone(), tr("Protezione disattivata").into())).collect(),
                ExceptionList::Popups => s.popup_sites.iter().map(|h| (h.clone(), tr("Consenti").into())).collect(),
                ExceptionList::Https => s.http_sites.iter().map(|h| (h.clone(), tr("Disattiva HTTPS").into())).collect(),
                ExceptionList::Permission(key) => s
                    .site_permissions
                    .iter()
                    .filter(|(k, _)| k.ends_with(&format!(" {key}")))
                    .map(|(k, v)| (k.trim_end_matches(&format!(" {key}")).to_owned(), if *v { tr("Consenti").into() } else { tr("Blocca").into() }))
                    .collect(),
            };
            let mut remove: Option<String> = None;
            Frame::NONE.fill(p.bg).stroke(Stroke::new(1.0_f32, p.hairline)).corner_radius(10).inner_margin(Margin::same(4)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height(200.0);
                // intestazione della tabella
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.label(RichText::new(tr("Sito web")).color(p.muted).size(12.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(96.0);
                        ui.label(RichText::new(tr("Stato")).color(p.muted).size(12.0));
                    });
                });
                egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                    if entries.is_empty() {
                        ui.add_space(16.0);
                        ui.vertical_centered(|ui| ui.label(RichText::new(tr("Nessun sito")).color(p.muted).size(13.0)));
                    }
                    for (site, state) in &entries {
                        ui.horizontal(|ui| {
                            ui.set_min_height(32.0);
                            ui.add_space(8.0);
                            ui.label(RichText::new(site).color(p.text).size(13.0));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if small_button(ui, p, tr("Rimuovi"), false).clicked() {
                                    remove = Some(site.clone());
                                }
                                ui.add_space(8.0);
                                ui.label(RichText::new(state).color(p.text2).size(13.0));
                            });
                        });
                    }
                });
            });
            if let ExceptionList::Permission(key) = kind {
                ui.add_space(12.0);
                let mut block = s.block_new_requests.contains(key);
                if checkbox(ui, p, &mut block, tr("Blocca le nuove richieste senza chiedere")) {
                    if block { s.block_new_requests.insert(key.to_owned()); } else { s.block_new_requests.remove(key); }
                }
            }
            ui.add_space(16.0);
            let mut clear_all = false;
            ui.horizontal(|ui| {
                if small_button(ui, p, tr("Rimuovi tutti i siti"), false).clicked() {
                    clear_all = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if small_button(ui, p, tr("Fatto"), true).clicked() {
                        close = true;
                    }
                });
            });
            let mut drop_site = |site: Option<&str>| match kind {
                ExceptionList::Shield => match site { Some(h) => { s.shield_off_sites.remove(h); }, None => s.shield_off_sites.clear() },
                ExceptionList::Popups => match site { Some(h) => { s.popup_sites.remove(h); }, None => s.popup_sites.clear() },
                ExceptionList::Https => match site { Some(h) => { s.http_sites.remove(h); }, None => s.http_sites.clear() },
                ExceptionList::Permission(key) => {
                    let suffix = format!(" {key}");
                    match site {
                        Some(h) => { s.site_permissions.remove(&format!("{h}{suffix}")); },
                        None => s.site_permissions.retain(|k, _| !k.ends_with(&suffix)),
                    }
                },
            };
            if let Some(site) = remove {
                drop_site(Some(&site));
            }
            if clear_all {
                drop_site(None);
            }
        });
    });
    if close || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        b.overlays.exceptions = None;
    }
}

/// "Elimina dati di navigazione", come la finestra di Firefox (Ctrl Maiusc Canc).
pub fn clear_data_dialog(b: &mut Browser, ui: &mut Ui, p: &Palette) {
    let screen = ui.ctx().content_rect();
    let anim = crate::ui::fade(ui.ctx(), "anim-clear", true, 0.2);
    ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Middle, Id::new("dim-clear"))).rect_filled(screen, 0, Color32::from_black_alpha((140.0 * anim) as u8));
    let id = Id::new("clear-choices");
    let (mut cookies, mut cache, mut history) = ui.ctx().data(|d| d.get_temp::<(bool, bool, bool)>(id)).unwrap_or((true, true, false));
    let mut close = false;
    let mut run = false;
    egui::Area::new(Id::new("clear-dialog")).order(egui::Order::Foreground).fixed_pos(screen.center() + vec2(0.0, (1.0 - anim) * 12.0)).pivot(Align2::CENTER_CENTER).show(ui.ctx(), |ui| {
        ui.set_opacity(anim);
        Frame::NONE.fill(p.card).stroke(Stroke::new(1.0_f32, p.hairline)).corner_radius(14).inner_margin(Margin::same(24)).shadow(ui.visuals().window_shadow).show(ui, |ui| {
            ui.set_width(440.0);
            ui.label(RichText::new(tr("Elimina dati di navigazione")).font(medium(17.0)).color(p.text));
            ui.add_space(4.0);
            note(ui, p, tr("Verrai disconnesso dai siti. L'operazione non si può annullare"));
            ui.add_space(12.0);
            checkbox(ui, p, &mut cookies, tr("Cookie e dati dei siti web"));
            checkbox(ui, p, &mut cache, tr("File temporanei e pagine nella cache"));
            checkbox(ui, p, &mut history, tr("Cronologia di navigazione"));
            ui.add_space(20.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if small_button(ui, p, tr("Elimina"), true).clicked() {
                        run = true;
                    }
                    if small_button(ui, p, tr("Annulla"), false).clicked() {
                        close = true;
                    }
                });
            });
        });
    });
    ui.ctx().data_mut(|d| d.insert_temp(id, (cookies, cache, history)));
    if run {
        b.clear_data(cookies, cache);
        if history {
            b.clear_history();
        }
        close = true;
    }
    if close || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        b.overlays.clear_dialog = false;
    }
}


// ---------------------------------------------------------------------------------------------
// Primo avvio

const ONBOARDING_STEPS: usize = 5;

pub fn onboarding(b: &mut Browser, ui: &mut Ui, p: &Palette) {
    let Some(step) = b.overlays.onboarding else { return };
    let screen = ui.ctx().content_rect();
    let anim = crate::ui::fade(ui.ctx(), "anim-onboarding", true, 0.2);
    ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Middle, Id::new("dim-onboarding"))).rect_filled(screen, 0, Color32::from_black_alpha((150.0 * anim) as u8));
    let mut settings = b.settings().clone();
    let before = settings.clone();
    let mut next = None;
    let mut finish = false;
    let width = 620.0_f32.min(screen.width() - 48.0);
    let system_dark = b.system_dark;

    egui::Area::new(Id::new("onboarding")).order(egui::Order::Foreground).fixed_pos(screen.center() + vec2(0.0, (1.0 - anim) * 12.0)).pivot(Align2::CENTER_CENTER).show(ui.ctx(), |ui| {
        ui.set_opacity(anim);
        Frame::NONE.fill(p.card).stroke(Stroke::new(1.0_f32, p.hairline)).corner_radius(20).inner_margin(Margin::same(32)).shadow(ui.visuals().window_shadow).show(ui, |ui| {
            ui.set_width(width - 64.0);
            if step > 0 {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(trf("{} di {}", &[("", &step), ("", &(ONBOARDING_STEPS - 1))])).font(mono(12.0)).color(p.muted));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(120.0, 4.0), Sense::hover());
                        let seg = (r.width() - 12.0) / 4.0;
                        for k in 0..4 {
                            let sr = egui::Rect::from_min_size(pos2(r.left() + k as f32 * (seg + 4.0), r.top()), vec2(seg, 4.0));
                            ui.painter().rect_filled(sr, 2, if k < step { p.accent } else { p.raised });
                        }
                    });
                });
                ui.add_space(12.0);
            }
            let max_h = (screen.height() - 260.0).max(240.0);
            match step {
                0 => {
                    ui.vertical_centered(|ui| {
                        ui.add_space(8.0);
                        if let Some(logo) = &b.logo {
                            ui.add(egui::Image::new(logo).fit_to_exact_size(vec2(72.0, 72.0)));
                        }
                        ui.add_space(20.0);
                        ui.label(RichText::new("Renvo").font(medium(28.0)).color(p.text));
                        ui.add_space(8.0);
                        ui.label(RichText::new(tr("Un browser leggero che blocca tracker, pubblicità e pop-up prima che si carichino")).color(p.text2).size(15.0));
                        ui.add_space(24.0);
                        ui.label(RichText::new(tr("Prima di iniziare puoi scegliere aspetto, motore di ricerca e livello di protezione. Si cambia tutto dopo, dalle impostazioni")).color(p.muted).size(13.0));
                        ui.add_space(28.0);
                        // Etichetta in entrambe le lingue: è la prima cosa da capire.
                        ui.label(RichText::new("Lingua · Language").color(p.text2).size(13.0));
                        ui.add_space(8.0);
                        let w = 112.0 * crate::i18n::Lang::ALL.len() as f32 + 4.0;
                        ui.allocate_ui_with_layout(vec2(w, 36.0), Layout::left_to_right(Align::Center), |ui| {
                            language_choice(ui, p, &mut settings);
                        });
                        ui.add_space(24.0);
                    });
                },
                1 => {
                    ui.label(RichText::new(tr("Aspetto")).font(medium(20.0)).color(p.text));
                    ui.add_space(4.0);
                    note(ui, p, tr("Sette temi, tutti neutri: il colore lo mette l'accento che scegli"));
                    ui.add_space(12.0);
                    theme_cards(ui, p, &mut settings, system_dark);
                    ui.add_space(20.0);
                    note(ui, p, tr("Colore d'accento"));
                    accent_picker(ui, p, &mut settings, system_dark);
                },
                2 => {
                    ui.label(RichText::new(tr("Motore di ricerca")).font(medium(20.0)).color(p.text));
                    ui.add_space(4.0);
                    note(ui, p, tr("Quello che usi dalla barra degli indirizzi e dalla pagina iniziale"));
                    ui.add_space(12.0);
                    for engine in SearchEngine::ALL {
                        if choice_row(ui, p, settings.search == engine, engine.label(), engine.note()).clicked() {
                            settings.search = engine;
                        }
                        ui.add_space(2.0);
                    }
                },
                3 => {
                    ui.label(RichText::new(tr("Protezione antitracciamento")).font(medium(20.0)).color(p.text));
                    ui.add_space(4.0);
                    note(ui, p, tr("Renvo blocca le richieste prima che partano, così le pagine pesano meno"));
                    ui.add_space(12.0);
                    egui::ScrollArea::vertical().max_height(max_h).show(ui, |ui| {
                        for level in ProtectionLevel::ALL {
                            protection_card(ui, p, &mut settings, level);
                        }
                        ui.add_space(8.0);
                        checkbox(ui, p, &mut settings.block_popups, tr("Blocca finestre pop-up"));
                        checkbox(ui, p, &mut settings.strip_tracking_params, tr("Rimuovi dai link i parametri di tracciamento"));
                        let mut https = settings.https_mode == HttpsMode::TutteLeFinestre;
                        if checkbox(ui, p, &mut https, tr("Modalità solo HTTPS in tutte le finestre")) {
                            settings.https_mode = if https { HttpsMode::TutteLeFinestre } else { HttpsMode::SoloAnonime };
                        }
                        checkbox(ui, p, &mut settings.global_privacy_control, tr("Comunica ai siti web di non vendere né condividere i miei dati"));
                    });
                },
                _ => {
                    ui.label(RichText::new(tr("Avvio e memoria")).font(medium(20.0)).color(p.text));
                    ui.add_space(4.0);
                    note(ui, p, tr("Meno schede attive, meno RAM occupata"));
                    ui.add_space(12.0);
                    checkbox(ui, p, &mut settings.restore_session, tr("Riapri finestre e schede precedenti"));
                    ui.add_space(12.0);
                    note(ui, p, tr("Sospendi le schede in background inattive da più di"));
                    sleep_choice(ui, p, &mut settings);
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr("Pagina iniziale")).color(p.text2).size(13.0));
                        ui.add_space(8.0);
                        combo(ui, "ob-home", &mut settings.home_mode, &[
                            (HomeMode::Renvo, tr("Pagina iniziale di Renvo")),
                            (HomeMode::Personalizzata, tr("Indirizzo personalizzato")),
                            (HomeMode::Vuota, tr("Pagina vuota")),
                        ], 240.0);
                    });
                    if settings.home_mode == HomeMode::Personalizzata {
                        ui.add_space(8.0);
                        ui.add(egui::TextEdit::singleline(&mut settings.home_page).hint_text(tr("Incolla un indirizzo")).desired_width(f32::INFINITY));
                    }
                },
            }
            ui.add_space(24.0);
            ui.horizontal(|ui| {
                if step == 0 {
                    if secondary_button(ui, p, tr("Usa le scelte consigliate")).clicked() {
                        finish = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if primary_button(ui, p, tr("Personalizza")).clicked() {
                            next = Some(1);
                        }
                    });
                } else {
                    if secondary_button(ui, p, tr("Indietro")).clicked() {
                        next = Some(step - 1);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if step + 1 >= ONBOARDING_STEPS {
                            if primary_button(ui, p, tr("Inizia a navigare")).clicked() {
                                finish = true;
                            }
                        } else if primary_button(ui, p, tr("Avanti")).clicked() {
                            next = Some(step + 1);
                        }
                    });
                }
            });
        });
    });

    if settings_differ(&before, &settings) {
        *b.shared.settings.borrow_mut() = settings;
        b.apply_settings_change(&before);
    }
    if finish {
        let before = b.settings().clone();
        {
            let mut s = b.shared.settings.borrow_mut();
            s.onboarded = true;
            s.language = Some(s.lang());
        }
        b.apply_settings_change(&before);
        b.overlays.onboarding = None;
        b.focus_location = true;
    } else if let Some(n) = next {
        b.overlays.onboarding = Some(n);
    }
}
