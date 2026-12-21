//! L'interfaccia di Renvo, disegnata con egui.
//!
//! Cromo silenzioso su superfici grafite; il colore va solo dove c'è un dato: il contatore
//! dello scudo nella barra degli indirizzi e la classifica dei domini bloccati nel pannello.


use crate::i18n::{tr, trf};
use egui::{
    Align, Align2, Color32, FontId, Frame, Id, Layout, Margin, Pos2, Rect, Response, RichText,
    Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use servo::{
    ContextMenuAction, ContextMenuItem, EmbedderControl, Image, PermissionFeature, PixelFormat,
    SelectElementOptionOrOptgroup, SimpleDialog,
};

use crate::app::Browser;
use crate::privacy::PageStats;
use crate::settings::Settings;
use crate::theme::{self, Palette, ic, icon};


pub fn favicon_image(image: &Image) -> egui::ColorImage {
    let size = [image.width as usize, image.height as usize];
    let data = image.data();
    match image.format {
        PixelFormat::K8 => egui::ColorImage::from_gray(size, data),
        PixelFormat::KA8 => {
            let rgba: Vec<u8> = data.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect();
            egui::ColorImage::from_rgba_unmultiplied(size, &rgba)
        },
        PixelFormat::RGB8 => egui::ColorImage::from_rgb(size, data),
        PixelFormat::RGBA8 => egui::ColorImage::from_rgba_unmultiplied(size, data),
        PixelFormat::BGRA8 => {
            let rgba: Vec<u8> = data.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
            egui::ColorImage::from_rgba_unmultiplied(size, &rgba)
        },
    }
}

pub(crate) fn mono(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Monospace)
}

pub(crate) fn medium(size: f32) -> FontId {
    FontId::new(size, theme::medium())
}

/// Numero con separatore delle migliaia all'italiana.
pub fn fmt_count(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

/// Durata di un'animazione, zero se l'utente ha chiesto di ridurle.
pub(crate) fn dur(ctx: &egui::Context, secs: f32) -> f32 {
    if ctx.data(|d| d.get_temp::<bool>(Id::new("reduce-motion"))).unwrap_or(false) { 0.0 } else { secs }
}

/// Una sola curva per tutta l'interfaccia: parte svelta e si posa.
pub(crate) fn ease(t: f32) -> f32 {
    egui::emath::easing::cubic_out(t.clamp(0.0, 1.0))
}

/// Valore 0..1 che segue `on` in modo morbido.
pub(crate) fn fade(ctx: &egui::Context, id: impl std::hash::Hash, on: bool, secs: f32) -> f32 {
    ctx.animate_bool_with_time_and_easing(Id::new(id), on, dur(ctx, secs), egui::emath::easing::cubic_out)
}

/// Avanzamento 0..1 da un istante, già con la curva; chiede un altro fotogramma finché serve.
pub(crate) fn since(ctx: &egui::Context, start: std::time::Instant, secs: f32) -> f32 {
    let d = dur(ctx, secs);
    if d <= 0.0 {
        return 1.0;
    }
    let t = start.elapsed().as_secs_f32() / d;
    if t < 1.0 {
        ctx.request_repaint();
    }
    ease(t)
}

/// Pulsante con sola icona, 32×32; lo sfondo compare con una breve dissolvenza.
pub(crate) fn icon_button(ui: &mut Ui, p: &Palette, glyph: char, enabled: bool, hint: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(32.0, 32.0), if enabled { Sense::click() } else { Sense::hover() });
    let t = fade(ui.ctx(), response.id.with("hover"), enabled && response.hovered(), 0.12);
    if t > 0.0 {
        ui.painter().rect_filled(rect, 8, p.hover.gamma_multiply(t));
    }
    let color = if !enabled { p.muted.gamma_multiply(0.5) } else { p.text2.lerp_to_gamma(p.text, t) };
    // pressione: l'icona si stringe appena
    let size = if response.is_pointer_button_down_on() { 15.0 } else { 16.0 };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, glyph, FontId::new(size, theme::icons()), color);
    if enabled { response.on_hover_text(hint) } else { response }
}

/// Riga cliccabile con icona ed etichetta, per menu.
pub(crate) fn menu_row(ui: &mut Ui, p: &Palette, glyph: char, label: &str, keys: Option<&str>) -> Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    let t = fade(ui.ctx(), response.id.with("hover"), response.hovered(), 0.1);
    if t > 0.0 {
        ui.painter().rect_filled(rect, 6, p.raised.gamma_multiply(t));
    }
    let painter = ui.painter().clone();
    painter.text(pos2(rect.left() + 18.0, rect.center().y), Align2::CENTER_CENTER, glyph, FontId::new(16.0, theme::icons()), p.text2.lerp_to_gamma(p.text, t));
    // Scorciatoia a destra come tasti singoli; l'etichetta si ferma prima, così non si
    // sovrappongono mai, qualunque sia la larghezza del menu.
    let mut label_right = rect.right() - 10.0;
    if let Some(keys) = keys {
        let mut x = rect.right() - 10.0;
        for key in keys.split(' ').rev() {
            let g = painter.layout_no_wrap(key.to_owned(), mono(11.0), p.muted);
            let w = g.size().x + 10.0;
            let cap = Rect::from_min_size(pos2(x - w, rect.center().y - 10.0), vec2(w, 20.0));
            painter.rect_stroke(cap, 4, Stroke::new(1.0_f32, p.hairline), StrokeKind::Inside);
            painter.galley(pos2(cap.left() + 5.0, cap.center().y - g.size().y / 2.0), g, p.muted);
            x = cap.left() - 4.0;
        }
        label_right = x - 8.0;
    }
    let clip = Rect::from_min_max(pos2(rect.left() + 36.0, rect.top()), pos2(label_right, rect.bottom()));
    painter.with_clip_rect(clip).text(pos2(clip.left(), rect.center().y), Align2::LEFT_CENTER, label, FontId::proportional(14.0), p.text);
    response
}

pub(crate) fn toggle(ui: &mut Ui, p: &Palette, on: &mut bool) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(36.0, 20.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = fade(ui.ctx(), response.id, *on, 0.16);
    ui.painter().rect_filled(rect, 10, p.raised.lerp_to_gamma(p.accent, t));
    ui.painter().rect_stroke(rect, 10, Stroke::new(1.0_f32, p.hairline), StrokeKind::Inside);
    let x = egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, t);
    ui.painter().circle_filled(pos2(x, rect.center().y), 7.0, p.text2.lerp_to_gamma(p.on_accent, t));
    response
}

/// Riga a scelta singola con nota.
pub(crate) fn choice_row(ui: &mut Ui, p: &Palette, selected: bool, title: &str, note: &str) -> Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 52.0), Sense::click());
    let fill = if selected { p.raised } else if response.hovered() { p.hover } else { Color32::TRANSPARENT };
    ui.painter().rect_filled(rect, 10, fill);
    if selected {
        ui.painter().rect_stroke(rect, 10, Stroke::new(1.0_f32, p.accent), StrokeKind::Inside);
    }
    let dot = pos2(rect.left() + 20.0, rect.center().y);
    ui.painter().circle_stroke(dot, 7.0, Stroke::new(1.5_f32, if selected { p.accent } else { p.muted }));
    if selected {
        ui.painter().circle_filled(dot, 3.5, p.accent);
    }
    ui.painter().text(pos2(rect.left() + 40.0, rect.top() + 17.0), Align2::LEFT_CENTER, title, FontId::proportional(14.0), p.text);
    ui.painter().text(pos2(rect.left() + 40.0, rect.top() + 35.0), Align2::LEFT_CENTER, note, FontId::proportional(12.0), p.muted);
    response
}

pub(crate) fn primary_button(ui: &mut Ui, p: &Palette, label: &str) -> Response {
    let galley = ui.painter().layout_no_wrap(label.to_owned(), medium(14.0), p.on_accent);
    let size = vec2(galley.size().x + 40.0, 40.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = if response.hovered() { p.accent.gamma_multiply(0.9) } else { p.accent };
    ui.painter().rect_filled(rect, 10, fill);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, p.on_accent);
    response
}

pub(crate) fn secondary_button(ui: &mut Ui, p: &Palette, label: &str) -> Response {
    let galley = ui.painter().layout_no_wrap(label.to_owned(), FontId::proportional(14.0), p.text);
    let size = vec2(galley.size().x + 32.0, 40.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    ui.painter().rect_filled(rect, 10, if response.hovered() { p.hover } else { p.raised });
    ui.painter().rect_stroke(rect, 10, Stroke::new(1.0_f32, p.hairline), StrokeKind::Inside);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, p.text);
    response
}

pub(crate) fn small_button(ui: &mut Ui, p: &Palette, label: &str, primary: bool) -> Response {
    let color = if primary { p.on_accent } else { p.text };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), FontId::proportional(13.0), color);
    let size = vec2(galley.size().x + 24.0, 28.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = match (primary, response.hovered()) {
        (true, false) => p.accent,
        (true, true) => p.accent.gamma_multiply(0.9),
        (false, false) => p.raised,
        (false, true) => p.hover,
    };
    ui.painter().rect_filled(rect, 8, fill);
    if !primary {
        ui.painter().rect_stroke(rect, 8, Stroke::new(1.0_f32, p.hairline), StrokeKind::Inside);
    }
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
    response
}

pub(crate) fn keycap(ui: &mut Ui, p: &Palette, text: &str) {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), mono(11.0), p.text2);
    let (rect, _) = ui.allocate_exact_size(vec2(galley.size().x + 10.0, 20.0), Sense::hover());
    ui.painter().rect_filled(rect, 4, p.raised);
    ui.painter().rect_stroke(rect, 4, Stroke::new(1.0_f32, p.hairline), StrokeKind::Inside);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, p.text2);
}

/// Disegna l'intera interfaccia per un fotogramma.
pub fn draw(b: &mut Browser, ui: &mut Ui) {
    let p = b.palette;
    let reduce = b.settings().reduce_motion;
    ui.ctx().data_mut(|d| d.insert_temp(Id::new("reduce-motion"), reduce));
    b.blocking_rects.clear();
    b.modal = b.overlays.onboarding.is_some() ||
        b.overlays.settings ||
        b.overlays.clear_dialog ||
        b.overlays.update_confirm ||
        has_dialog(b);

    // Le dissolvenze dei pannelli si aggiornano a ogni fotogramma, anche a pannello chiuso,
    // così riaprendolo l'animazione riparte da zero.
    let ctx = ui.ctx().clone();
    // Pannelli a comparsa: restano disegnati finché la dissolvenza d'uscita non finisce.
    let menu_anim = fade(&ctx, "anim-menu", b.overlays.menu, 0.18);
    let shield_anim = fade(&ctx, "anim-shield", b.overlays.shield, 0.18);
    let site_anim = fade(&ctx, "anim-site-info", b.overlays.site_info, 0.18);
    fade(&ctx, "anim-settings", b.overlays.settings, 0.2);
    fade(&ctx, "anim-clear", b.overlays.clear_dialog, 0.2);
    fade(&ctx, "anim-update-confirm", b.overlays.update_confirm, 0.2);
    fade(&ctx, "anim-onboarding", b.overlays.onboarding.is_some(), 0.24);

    if b.clear_egui_focus {
        ui.ctx().memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        b.clear_egui_focus = false;
        b.suggest.open = false;
    }

    // Controlli che Renvo non gestisce: lasciandoli cadere Servo riceve la risposta predefinita.
    b.controls.retain(|(_, c)| {
        matches!(
            c,
            EmbedderControl::SelectElement(_) |
                EmbedderControl::ContextMenu(_) |
                EmbedderControl::SimpleDialog(_) |
                EmbedderControl::Tooltip(_)
        )
    });

    if !b.fullscreen {
        tab_strip(b, ui, &p);
        toolbar(b, ui, &p);
        permission_bar(b, ui, &p);
    }

    let content = egui::CentralPanel::no_frame().show_inside(ui, |ui| ui.max_rect()).inner;
    b.content_rect = content;

    let tab = b.active_tab();
    if let Some(reason) = tab.crashed.clone() {
        crash_page(b, ui, &p, content, &reason);
    } else if tab.webview.is_none() {
        new_tab_page(b, ui, &p, content);
    }

    suggestions(b, ui, &p);
    popup_notice(b, ui, &p);
    update_notice(b, ui, &p);
    if shield_anim > 0.0 {
        shield_panel(b, ui, &p);
    }
    if site_anim > 0.0 {
        site_info_panel(b, ui, &p);
    }
    if menu_anim > 0.0 {
        main_menu(b, ui, &p);
    }
    page_controls(b, ui, &p);
    if b.overlays.settings {
        crate::prefs::settings_window(b, ui, &p);
    }
    if b.overlays.clear_dialog {
        crate::prefs::clear_data_dialog(b, ui, &p);
    }
    if b.overlays.update_confirm {
        update_confirm(b, ui, &p);
    }
    if b.overlays.onboarding.is_some() {
        crate::prefs::onboarding(b, ui, &p);
    }

    // Finestra non massimizzata: un filo sul bordo, al posto della cornice di Windows.
    let window = &b.shared.window;
    if !window.is_maximized() && window.fullscreen().is_none() {
        let r = ui.ctx().content_rect();
        ui.ctx()
            .layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::new("window-edge")))
            .rect_stroke(r, 0, Stroke::new(1.0_f32, p.hairline), StrokeKind::Inside);
    }
}

fn has_dialog(b: &Browser) -> bool {
    let active = b.active_webview().map(|w| w.id());
    b.controls
        .iter()
        .any(|(id, c)| Some(*id) == active && matches!(c, EmbedderControl::SimpleDialog(_)))
}

/// Comandi della finestra disegnati a tratto da 1px, allineati ai pixel come quelli di Windows.
fn window_controls(b: &mut Browser, ui: &mut Ui, p: &Palette, strip: Rect) -> f32 {
    let window = b.shared.window.clone();
    let maximized = window.is_maximized();
    let w = 46.0;
    let mut x = strip.right() - w * 3.0;
    let ppp = ui.ctx().pixels_per_point();
    // mezzo pixel fisico: una linea da 1px cade esattamente su una riga di pixel
    let snap = |v: f32| (v * ppp).floor() / ppp + 0.5 / ppp;
    for kind in 0..3 {
        let rect = Rect::from_min_size(pos2(x, strip.top()), vec2(w, strip.height()));
        x += w;
        let resp = ui.interact(rect, Id::new(("window-control", kind)), Sense::click());
        let t = fade(ui.ctx(), ("window-control-hover", kind), resp.hovered(), 0.1);
        let (fill, ink) = if kind == 2 {
            (Color32::from_rgb(0xc4, 0x2b, 0x1c), p.text2.lerp_to_gamma(Color32::WHITE, t))
        } else {
            (p.raised, p.text2.lerp_to_gamma(p.text, t))
        };
        if t > 0.0 {
            ui.painter().rect_filled(rect, 0, fill.gamma_multiply(t));
        }
        let c = rect.center();
        let (cx, cy) = (snap(c.x), snap(c.y));
        let stroke = Stroke::new(1.0 / ppp, ink);
        let painter = ui.painter();
        let s = 5.0;
        match kind {
            0 => {
                painter.line_segment([pos2(cx - s, cy), pos2(cx + s, cy)], stroke);
            },
            1 if maximized => {
                painter.rect_stroke(Rect::from_min_max(pos2(cx - s, cy - s + 2.0), pos2(cx + s - 2.0, cy + s)), 1, stroke, StrokeKind::Middle);
                painter.line_segment([pos2(cx - s + 2.0, cy - s), pos2(cx + s, cy - s)], stroke);
                painter.line_segment([pos2(cx + s, cy - s), pos2(cx + s, cy + s - 2.0)], stroke);
            },
            1 => {
                painter.rect_stroke(Rect::from_min_max(pos2(cx - s, cy - s), pos2(cx + s, cy + s)), 1, stroke, StrokeKind::Middle);
            },
            _ => {
                painter.line_segment([pos2(cx - s, cy - s), pos2(cx + s, cy + s)], stroke);
                painter.line_segment([pos2(cx + s, cy - s), pos2(cx - s, cy + s)], stroke);
            },
        }
        if resp.clicked() {
            match kind {
                0 => window.set_minimized(true),
                1 => window.set_maximized(!maximized),
                _ => b.quit = true,
            }
        }
        let hint = match kind {
            0 => tr("Riduci a icona"),
            1 if maximized => tr("Ripristina"),
            1 => tr("Ingrandisci"),
            _ => tr("Chiudi"),
        };
        resp.on_hover_text(hint);
    }
    w * 3.0
}

fn tab_strip(b: &mut Browser, ui: &mut Ui, p: &Palette) {
    let (strip_h, _) = b.settings().density.heights();
    let frame = Frame::NONE.fill(p.deep);
    egui::Panel::top("tabs").exact_size(strip_h).frame(frame).show_separator_line(false).show_inside(ui, |ui| {
        let strip = ui.max_rect();
        let ctx = ui.ctx().clone();

        // Lo sfondo della barra fa da barra del titolo: trascina, doppio clic ingrandisce.
        let bg = ui.interact(strip, Id::new("titlebar"), Sense::click_and_drag());
        if bg.drag_started() {
            let _ = b.shared.window.drag_window();
        }
        if bg.double_clicked() {
            let w = &b.shared.window;
            w.set_maximized(!w.is_maximized());
        }

        let controls_w = window_controls(b, ui, p, strip);
        let private = b.shared.private;
        let private_w = if private { 104.0 } else { 0.0 };
        let left = strip.left() + 8.0;
        let right_limit = strip.right() - controls_w - private_w - 8.0 - 40.0;
        let tab_h = (strip_h - 8.0).max(24.0);
        let top = strip.top() + (strip_h - tab_h) / 2.0 + 1.0;
        let n = b.tabs.len().max(1) as f32;
        let gap = 4.0;
        let target_w = ((right_limit - left) / n - gap).clamp(40.0, 220.0);

        // posizioni di arrivo, poi animate
        let mut rects = Vec::with_capacity(b.tabs.len());
        for (i, tab) in b.tabs.iter().enumerate() {
            let born = since(&ctx, tab.born, 0.2);
            let x = ctx.animate_value_with_time(Id::new(("tab-x", tab.uid)), left + i as f32 * (target_w + gap), dur(&ctx, 0.18));
            let w = ctx.animate_value_with_time(Id::new(("tab-w", tab.uid)), target_w, dur(&ctx, 0.18)) * born;
            rects.push(Rect::from_min_size(pos2(x, top), vec2(w.max(1.0), tab_h)));
        }

        // scheda trascinata per riordinare: segue il mouse
        let dragging: Option<(usize, f32)> = ctx.data(|d| d.get_temp(Id::new("tab-drag")));
        if let Some((i, grab)) = dragging &&
            i < rects.len() &&
            let Some(pointer) = ctx.pointer_interact_pos()
        {
            let x = (pointer.x - grab).clamp(left, (right_limit - rects[i].width()).max(left));
            rects[i] = Rect::from_min_size(pos2(x, top), rects[i].size());
        }

        // evidenziazione della scheda attiva: scivola da una scheda all'altra
        if let Some(active) = rects.get(b.active).copied() {
            let ax = ctx.animate_value_with_time(Id::new("active-x"), active.left(), dur(&ctx, 0.18));
            let aw = ctx.animate_value_with_time(Id::new("active-w"), active.width(), dur(&ctx, 0.18));
            let r = Rect::from_min_size(pos2(ax, top), vec2(aw, tab_h));
            ui.painter().rect_filled(r, 8, p.bg);
            ui.painter().rect_stroke(r, 8, Stroke::new(1.0_f32, p.hairline), StrokeKind::Inside);
        }

        // schede appena chiuse: sfumano dove erano
        let ghost_d = dur(&ctx, 0.16).max(0.001);
        b.ghosts.retain(|g| g.since.elapsed().as_secs_f32() < ghost_d);
        for g in &b.ghosts {
            let t = since(&ctx, g.since, 0.16);
            let r = g.rect.shrink2(vec2(g.rect.width() * 0.1 * t, 0.0));
            ui.painter().rect_filled(r, 8, p.hover.gamma_multiply(1.0 - t));
            ui.painter()
                .with_clip_rect(r.shrink(8.0))
                .text(pos2(r.left() + 32.0, r.center().y), Align2::LEFT_CENTER, &g.title, FontId::proportional(13.0), p.text2.gamma_multiply(1.0 - t));
        }

        let mut select = None;
        let mut close = None;
        let mut reorder: Option<(usize, usize)> = None;
        for (i, tab) in b.tabs.iter().enumerate() {
            let rect = rects[i];
            let active = i == b.active;
            let response = ui.interact(rect, Id::new(("tab", tab.uid)), Sense::click_and_drag());
            // Il mouse sopra la scheda, X compresa. `response.hovered()` qui non va: quando il
            // mouse è sulla X, la X copre la scheda, la scheda risulta "non sotto il mouse", la X
            // sparisce al fotogramma dopo e ricompare a quello dopo ancora; il clic finiva alla
            // scheda, che veniva selezionata invece che chiusa.
            let hovered = ui.rect_contains_pointer(rect) && ctx.dragged_id().is_none_or(|id| id == response.id);
            let born = since(&ctx, tab.born, 0.2);
            let ht = fade(&ctx, ("tab-hover", tab.uid), hovered && !active, 0.12);
            if ht > 0.0 {
                ui.painter().rect_filled(rect, 8, p.hover.gamma_multiply(ht));
            }
            let clip = rect.intersect(strip);
            let painter = ui.painter().with_clip_rect(clip);
            let alpha = born;
            let compact = rect.width() < 64.0;
            let icon_center = if compact { rect.center() } else { pos2(rect.left() + 18.0, rect.center().y) };
            if tab.loading() {
                // arco che gira: la pagina si sta caricando davvero
                let t = ctx.input(|i| i.time) as f32;
                let start = t * 5.0;
                let pts: Vec<Pos2> = (0..=20)
                    .map(|k| {
                        let a = start + k as f32 / 20.0 * 4.2;
                        icon_center + vec2(a.cos(), a.sin()) * 6.0
                    })
                    .collect();
                painter.add(egui::Shape::line(pts, Stroke::new(1.5_f32, p.accent.gamma_multiply(alpha))));
                ctx.request_repaint();
            } else if let Some(fav) = &tab.favicon {
                let r = Rect::from_center_size(icon_center, vec2(16.0, 16.0));
                painter.image(fav.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE.gamma_multiply(alpha));
            } else {
                let glyph = if tab.is_new_tab_page() { ic::SEARCH } else { ic::GLOBE };
                painter.text(icon_center, Align2::CENTER_CENTER, glyph, FontId::new(14.0, theme::icons()), p.muted.gamma_multiply(alpha));
            }
            let show_close = !compact && (active || hovered);
            if !compact {
                let text_right = rect.right() - if show_close { 32.0 } else { 10.0 };
                let title = tab.display_title();
                let color = if active { p.text } else { p.text2 }.gamma_multiply(alpha);
                let galley = ui.painter().layout_no_wrap(title, FontId::proportional(13.0), color);
                let tclip = Rect::from_min_max(pos2(rect.left() + 32.0, rect.top()), pos2(text_right, rect.bottom())).intersect(clip);
                let tp = ui.painter().with_clip_rect(tclip);
                let overflow = galley.size().x > tclip.width();
                tp.galley(pos2(tclip.left(), rect.center().y - galley.size().y / 2.0), galley, color);
                // il titolo lungo sfuma invece di essere tagliato di netto
                if overflow {
                    let fr = Rect::from_min_max(pos2(tclip.right() - 20.0, rect.top() + 2.0), pos2(tclip.right(), rect.bottom() - 2.0));
                    let base = if active { p.bg } else { p.deep.lerp_to_gamma(p.hover, ht) };
                    let mut mesh = egui::Mesh::default();
                    mesh.colored_vertex(fr.left_top(), Color32::TRANSPARENT);
                    mesh.colored_vertex(fr.right_top(), base);
                    mesh.colored_vertex(fr.right_bottom(), base);
                    mesh.colored_vertex(fr.left_bottom(), Color32::TRANSPARENT);
                    mesh.add_triangle(0, 1, 2);
                    mesh.add_triangle(0, 2, 3);
                    ui.painter().add(mesh);
                }
            }
            if show_close {
                let cr = Rect::from_center_size(pos2(rect.right() - 16.0, rect.center().y), vec2(20.0, 20.0));
                // Anche "trascinabile": così un pixel di movimento durante il clic non viene
                // preso dalla scheda come inizio di un trascinamento, che annullava la chiusura.
                let close_resp = ui.interact(cr, Id::new(("tab-close", tab.uid)), Sense::click_and_drag());
                let ct = fade(&ctx, ("tab-close-hover", tab.uid), close_resp.hovered(), 0.1);
                if ct > 0.0 {
                    ui.painter().rect_filled(cr, 4, p.raised.gamma_multiply(ct));
                }
                ui.painter().text(cr.center(), Align2::CENTER_CENTER, ic::CLOSE, FontId::new(14.0, theme::icons()), p.muted.lerp_to_gamma(p.text, ct));
                let released_inside = close_resp.drag_stopped() &&
                    close_resp.interact_pointer_pos().is_some_and(|pos| cr.expand(4.0).contains(pos));
                if close_resp.clicked() || released_inside {
                    close = Some(i);
                }
            }
            if response.drag_started() &&
                let Some(pos) = response.interact_pointer_pos()
            {
                ctx.data_mut(|d| d.insert_temp(Id::new("tab-drag"), (i, pos.x - rect.left())));
                select = Some(i);
            }
            if response.dragged() {
                // scambio quando il centro passa oltre quello della vicina
                let c = rect.center().x;
                if i + 1 < rects.len() && c > rects[i + 1].center().x {
                    reorder = Some((i, i + 1));
                } else if i > 0 && c < rects[i - 1].center().x {
                    reorder = Some((i, i - 1));
                }
            }
            if response.drag_stopped() {
                ctx.data_mut(|d| d.remove::<(usize, f32)>(Id::new("tab-drag")));
            }
            if response.clicked() && close.is_none() {
                select = Some(i);
            }
            if response.middle_clicked() {
                close = Some(i);
            }
            if !response.dragged() {
                response.on_hover_text(tab.display_title());
            }
        }
        b.tab_rects = rects.clone();

        // nuova scheda subito dopo l'ultima
        let after = rects.last().map(|r| r.right()).unwrap_or(left) + 4.0;
        let plus = Rect::from_min_size(pos2(after.min(right_limit + 4.0), strip.center().y - 16.0), vec2(32.0, 32.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(plus));
        if icon_button(&mut child, p, ic::PLUS, true, tr("Nuova scheda  Ctrl T")).clicked() {
            select = None;
            b.new_tab(None);
        }
        if private {
            let x = strip.right() - controls_w - 12.0;
            ui.painter().text(pos2(x, strip.center().y), Align2::RIGHT_CENTER, tr("Anonima"), FontId::proportional(13.0), p.text2);
            ui.painter().text(pos2(x - 64.0, strip.center().y), Align2::CENTER_CENTER, ic::PRIVATE, FontId::new(16.0, theme::icons()), p.text2);
        }

        if let Some((from, to)) = reorder {
            b.tabs.swap(from, to);
            if b.active == from {
                b.active = to;
            } else if b.active == to {
                b.active = from;
            }
            ctx.data_mut(|d| {
                if let Some((_, grab)) = d.get_temp::<(usize, f32)>(Id::new("tab-drag")) {
                    d.insert_temp(Id::new("tab-drag"), (to, grab));
                }
            });
        } else if let Some(i) = close {
            b.close_tab(i);
        } else if let Some(i) = select &&
            i != b.active
        {
            b.select_tab(i);
        }
    });
}

fn toolbar(b: &mut Browser, ui: &mut Ui, p: &Palette) {
    let (_, bar_h) = b.settings().density.heights();
    let show_home = b.settings().show_home_button;
    let pad = ((bar_h - 32.0) / 2.0) as i8;
    let frame = Frame::NONE.fill(p.bg).inner_margin(Margin::symmetric(8, pad));
    let response = egui::Panel::top("toolbar").exact_size(bar_h).frame(frame).show_separator_line(false).show_inside(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let webview = b.active_webview();
            let can_back = webview.as_ref().is_some_and(|w| w.can_go_back());
            let can_fwd = webview.as_ref().is_some_and(|w| w.can_go_forward());
            if icon_button(ui, p, ic::BACK, can_back, tr("Indietro  Alt ←")).clicked() &&
                let Some(w) = &webview
            {
                w.go_back(1);
            }
            if icon_button(ui, p, ic::FORWARD, can_fwd, tr("Avanti  Alt →")).clicked() &&
                let Some(w) = &webview
            {
                w.go_forward(1);
            }
            let has_page = !b.active_tab().is_new_tab_page();
            if icon_button(ui, p, ic::RELOAD, has_page, tr("Ricarica  Ctrl R")).clicked() {
                b.reload_active();
            }
            if show_home && icon_button(ui, p, ic::HOME, true, tr("Pagina iniziale  Alt Home")).clicked() {
                b.go_home();
            }
            ui.add_space(4.0);

            let menu_w = 36.0;
            let field_w = ui.available_width() - menu_w;
            address_field(b, ui, p, field_w);

            let menu = icon_button(ui, p, ic::MENU, true, tr("Menu"));
            if menu.clicked() {
                b.overlays.menu = !b.overlays.menu;
                b.overlays.shield = false;
            }
            ui.ctx().data_mut(|d| d.insert_temp(Id::new("menu-anchor"), menu.rect));
        });
    });
    let rect = response.response.rect;
    ui.painter().line_segment([pos2(rect.left(), rect.bottom() - 0.5), pos2(rect.right(), rect.bottom() - 0.5)], Stroke::new(1.0_f32, p.hairline));

    // Barra di caricamento: segnala uno stato reale e sfuma quando la pagina è pronta.
    let loading = b.active_tab().loading();
    let lt = fade(ui.ctx(), "loading-bar", loading, 0.3);
    if lt > 0.0 {
        let t = ui.ctx().input(|i| i.time) as f32;
        let w = rect.width() * 0.3;
        let x = rect.left() + ease((t * 0.7).fract()) * (rect.width() + w) - w;
        let bar = Rect::from_min_max(pos2(x.max(rect.left()), rect.bottom() - 2.0), pos2((x + w).min(rect.right()), rect.bottom()));
        ui.painter().rect_filled(bar, 1, p.accent.gamma_multiply(lt));
        ui.ctx().request_repaint();
    }
}

/// Indirizzo da mostrare a campo non attivo: senza "https://" e "www.", come Firefox.
fn trimmed(location: &str) -> String {
    let t = if location.starts_with("http://") { location } else { crate::suggest::strip_scheme(location) };
    t.strip_suffix('/').filter(|r| !r.contains('/')).unwrap_or(t).to_owned()
}

fn address_field(b: &mut Browser, ui: &mut Ui, p: &Palette, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 32.0), Sense::hover());
    let id = Id::new("location");
    let ctx = ui.ctx().clone();
    let focused = ctx.memory(|m| m.has_focus(id));
    let ft = fade(&ctx, "location-focus", focused, 0.14);
    ui.painter().rect_filled(rect, 8, p.raised.lerp_to_gamma(p.card, ft));
    ui.painter().rect_stroke(rect, 8, Stroke::new(1.0_f32, p.hairline.lerp_to_gamma(p.accent.gamma_multiply(0.7), ft)), StrokeKind::Inside);
    ctx.data_mut(|d| d.insert_temp(Id::new("location-rect"), rect));

    // icona di sinistra: lucchetto, lucchetto aperto o lente
    let url = b.active_tab().current_url();
    let (glyph, color, hint) = match url.as_ref().map(|u| u.scheme()) {
        _ if focused => (ic::SEARCH, p.muted, tr("Cerca o scrivi un indirizzo")),
        Some("https") => (ic::LOCK, p.muted, tr("Connessione cifrata")),
        Some("http") => (ic::LOCK_OPEN, p.negative, tr("Connessione non cifrata")),
        _ => (ic::SEARCH, p.muted, tr("Cerca o scrivi un indirizzo")),
    };
    let left = Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), vec2(26.0, 26.0));
    let web_page = url.as_ref().is_some_and(|u| matches!(u.scheme(), "http" | "https"));
    // Il lucchetto apre le informazioni sul sito, come in Firefox.
    let lock = ui.interact(left, Id::new("lock-hint"), if web_page { Sense::click_and_drag() } else { Sense::hover() });
    let lt = fade(&ctx, "lock-hover", web_page && (lock.hovered() || b.overlays.site_info), 0.1);
    if lt > 0.0 {
        ui.painter().rect_filled(left, 6, p.hover.gamma_multiply(lt));
    }
    ui.painter().text(left.center(), Align2::CENTER_CENTER, glyph, FontId::new(14.0, theme::icons()), color.lerp_to_gamma(p.text, lt * 0.5));
    if web_page && (lock.clicked() || (lock.drag_stopped() && lock.hovered())) {
        b.overlays.site_info = !b.overlays.site_info;
        b.overlays.shield = false;
        b.overlays.menu = false;
    }
    ctx.data_mut(|d| d.insert_temp(Id::new("lock-anchor"), left));
    lock.on_hover_text(if web_page { trf("{hint}: informazioni sul sito", &[("hint", &hint)]) } else { hint.to_owned() });

    // Scudo con contatore: il segno distintivo di Renvo. Il numero sale contando.
    let host = url.as_ref().and_then(|u| u.host_str()).unwrap_or_default().to_owned();
    let is_web = url.as_ref().is_some_and(|u| matches!(u.scheme(), "http" | "https"));
    let mut right_w = 0.0;
    if is_web {
        let shield_w = 56.0;
        right_w += shield_w + 2.0;
        let shield_on = b.settings().shield_on_for(&host);
        let blocked = b
            .active_webview()
            .and_then(|w| b.shared.shield.borrow().pages.get(&w.id()).map(|s| s.blocked))
            .unwrap_or(0);
        let uid = b.active_tab().uid;
        let shown = ctx.animate_value_with_time(Id::new(("shield-count", uid)), blocked as f32, dur(&ctx, 0.4)).round() as u64;
        let chip = Rect::from_min_size(pos2(rect.right() - shield_w - 2.0, rect.top() + 3.0), vec2(shield_w, 26.0));
        let resp = ui.interact(chip, Id::new("shield-chip"), Sense::click_and_drag());
        let ht = fade(&ctx, "shield-chip-hover", resp.hovered() || b.overlays.shield, 0.12);
        if ht > 0.0 {
            ui.painter().rect_filled(chip, 6, p.hover.gamma_multiply(ht));
        }
        let (g, gc) = if shield_on { (ic::SHIELD_CHECK, p.accent) } else { (ic::SHIELD_OFF, p.muted) };
        ui.painter().text(pos2(chip.left() + 16.0, chip.center().y), Align2::CENTER_CENTER, g, FontId::new(15.0, theme::icons()), gc);
        let count = if shield_on { shown.min(999).to_string() } else { "off".into() };
        ui.painter().text(pos2(chip.left() + 30.0, chip.center().y), Align2::LEFT_CENTER, count, mono(12.0), if shield_on { p.text2 } else { p.muted });
        if resp.clicked() || (resp.drag_stopped() && resp.hovered()) {
            b.overlays.shield = !b.overlays.shield;
            b.overlays.menu = false;
            b.overlays.site_info = false;
        }
        let tip = if shield_on {
            trf("Protezione attiva: {blocked} richieste bloccate su questa pagina", &[("blocked", &blocked)])
        } else {
            tr("Protezione spenta su questo sito").to_owned()
        };
        ctx.data_mut(|d| d.insert_temp(Id::new("shield-anchor"), chip));
        resp.on_hover_text(tip);
    }

    // zoom diverso dal predefinito: un piccolo indicatore che lo ripristina con un clic
    let show_zoom = b.settings().show_zoom_badge;
    let default_zoom = b.settings().default_zoom;
    if show_zoom && let Some(w) = b.active_webview() {
        let zoom = (w.page_zoom() * 100.0).round() as i32;
        if zoom != (default_zoom * 100.0).round() as i32 {
            let text = format!("{zoom}%");
            let gw = ui.painter().layout_no_wrap(text.clone(), mono(11.0), p.text2).size().x + 16.0;
            let r = Rect::from_min_size(pos2(rect.right() - right_w - gw - 4.0, rect.top() + 5.0), vec2(gw, 22.0));
            right_w += gw + 4.0;
            let resp = ui.interact(r, Id::new("zoom-badge"), Sense::click());
            ui.painter().rect_filled(r, 6, if resp.hovered() { p.hover } else { p.card });
            ui.painter().rect_stroke(r, 6, Stroke::new(1.0_f32, p.hairline), StrokeKind::Inside);
            ui.painter().text(r.center(), Align2::CENTER_CENTER, text, mono(11.0), p.text2);
            if resp.clicked() {
                w.set_page_zoom(default_zoom);
            }
            resp.on_hover_text(tr("Ripristina lo zoom predefinito  Ctrl 0"));
        }
    }

    // Frecce per i suggerimenti, prese prima che il campo le usi per spostare il cursore.
    let rows = if focused && b.suggest.open { suggestion_rows(b).len() } else { 0 };
    if rows > 0 {
        let (down, up) = ctx.input_mut(|i| {
            (i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown), i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp))
        });
        if down {
            b.suggest.selected = Some(b.suggest.selected.map_or(0, |s| (s + 1) % rows));
        }
        if up {
            b.suggest.selected = Some(b.suggest.selected.map_or(rows - 1, |s| (s + rows - 1) % rows));
        }
    }

    let text_rect = Rect::from_min_max(pos2(rect.left() + 34.0, rect.top()), pos2(rect.right() - right_w - 8.0, rect.bottom()));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(text_rect).layout(Layout::left_to_right(Align::Center)));
    let trim = b.settings().trim_urls && !focused && !b.location_dirty;
    let hint = trf("Cerca con {} o scrivi un indirizzo", &[("", &b.settings().search.label())]);
    let mut shown = if trim { trimmed(&b.location) } else { String::new() };
    let buffer = if trim { &mut shown } else { &mut b.location };
    let edit = egui::TextEdit::singleline(buffer)
        .id(id)
        .frame(Frame::NONE)
        .hint_text(RichText::new(hint).color(p.muted))
        .font(FontId::proportional(14.0))
        .text_color(if focused { p.text } else { p.text2 })
        .desired_width(text_rect.width())
        .vertical_align(Align::Center);
    let response = child.add(edit);
    if response.changed() {
        b.location_dirty = true;
        b.suggest.open = true;
        b.suggest.selected = None;
        // completamento in linea del dominio, solo scrivendo in avanti
        let typed = b.location.clone();
        let forward = typed.len() > b.suggest.typed.len() && typed.starts_with(&b.suggest.typed);
        b.suggest.typed = typed.clone();
        if forward &&
            let Some(done) = b.history.complete_domain(&typed) &&
            done.len() > typed.len() &&
            done.starts_with(&typed.to_lowercase())
        {
            let tail = done[typed.len()..].to_owned();
            b.location = format!("{typed}{tail}");
            if let Some(mut state) = egui::TextEdit::load_state(&ctx, id) {
                state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(typed.chars().count()),
                    egui::text::CCursor::new(b.location.chars().count()),
                )));
                state.store(&ctx, id);
            }
        }
        let q = b.suggest.typed.clone();
        b.request_suggestions(&q);
    }
    // sulla pagina nuova scheda il campo principale è quello al centro, se è mostrato
    if (b.focus_location && b.overlays.onboarding.is_none() && !b.active_tab().is_new_tab_page()) || b.focus_address {
        response.request_focus();
        b.focus_location = false;
        b.focus_address = false;
    }
    if response.gained_focus() {
        b.webview_focused = false;
        if !b.suggest.open {
            b.suggest.typed = b.location.clone();
        }
        if let Some(mut state) = egui::TextEdit::load_state(&ctx, id) {
            let len = b.location.chars().count();
            // testo passato dalla pagina nuova scheda: cursore in fondo, non tutto selezionato
            let from = if b.suggest.open { len } else { 0 };
            state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(from),
                egui::text::CCursor::new(len),
            )));
            state.store(&ctx, id);
        }
    }
    if response.lost_focus() {
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            let rows = suggestion_rows(b);
            let chosen = b.suggest.selected.and_then(|i| rows.get(i).cloned());
            b.suggest.open = false;
            b.location_dirty = false;
            match chosen {
                Some(row) => run_row(b, row),
                None => {
                    let input = b.location.clone();
                    b.navigate(&input);
                },
            }
        } else if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            b.suggest.open = false;
            b.location_dirty = false;
            b.sync_location();
        } else {
            // il clic su un suggerimento arriva dopo: si chiude solo se il mouse è altrove
            let over = ctx.data(|d| d.get_temp::<Rect>(Id::new("suggest-rect")));
            let pointer = ctx.pointer_interact_pos();
            if !over.zip(pointer).is_some_and(|(r, p)| r.contains(p)) {
                b.suggest.open = false;
            }
        }
    }
}

/// Una riga dei suggerimenti.
#[derive(Clone)]
enum Row {
    Search(String),
    Go(String),
    Tab(usize, String, String),
    Visit(String, String),
    Suggest(String),
}

fn suggestion_rows(b: &Browser) -> Vec<Row> {
    let query = b.suggest.typed.trim().to_owned();
    if query.is_empty() {
        return Vec::new();
    }
    let s = b.settings();
    let mut rows = Vec::new();
    let looks_url = !query.contains(' ') && (query.contains("://") || query.contains('.') || query.starts_with("localhost"));
    // prima riga: quello che succede premendo Invio
    if looks_url {
        rows.push(Row::Go(b.location.trim().to_owned()));
    } else {
        rows.push(Row::Search(query.clone()));
    }
    let lower = query.to_lowercase();
    let mut seen: Vec<String> = Vec::new();
    if s.suggest_tabs {
        for (i, tab) in b.tabs.iter().enumerate() {
            if i == b.active || rows.len() >= 4 {
                continue;
            }
            let Some(url) = tab.current_url() else { continue };
            let title = tab.display_title();
            if url.as_str().to_lowercase().contains(&lower) || title.to_lowercase().contains(&lower) {
                seen.push(url.to_string());
                rows.push(Row::Tab(i, title, url.to_string()));
            }
        }
    }
    if s.suggest_history && !b.shared.private {
        for v in b.history.search(&query, 6) {
            if seen.contains(&v.url) || rows.len() >= 8 {
                continue;
            }
            seen.push(v.url.clone());
            rows.push(Row::Visit(v.title, v.url));
        }
    }
    if b.suggest.remote_query.trim() == query {
        for sug in b.suggest.remote.iter().take(5) {
            rows.push(Row::Suggest(sug.clone()));
        }
    }
    rows
}

fn run_row(b: &mut Browser, row: Row) {
    let engine = b.settings().search;
    b.suggest.open = false;
    b.location_dirty = false;
    match row {
        Row::Search(q) | Row::Suggest(q) => {
            if let Ok(url) = url::Url::parse(&engine.search_url(&q)) {
                b.load_url(url);
            }
        },
        Row::Go(text) => b.navigate(&text),
        Row::Tab(i, ..) => b.select_tab(i),
        Row::Visit(_, url) => {
            if let Ok(url) = url::Url::parse(&url) {
                b.load_url(url);
            }
        },
    }
    b.webview_focused = true;
    b.clear_egui_focus = true;
}

/// Tendina dei suggerimenti sotto la barra degli indirizzi.
fn suggestions(b: &mut Browser, ui: &mut Ui, p: &Palette) {
    let ctx = ui.ctx().clone();
    let t = fade(&ctx, "anim-suggest", b.suggest.open, 0.14);
    let rows = suggestion_rows(b);
    if !b.suggest.open || rows.is_empty() || b.modal {
        ctx.data_mut(|d| d.remove::<Rect>(Id::new("suggest-rect")));
        return;
    }
    let Some(anchor) = ctx.data(|d| d.get_temp::<Rect>(Id::new("location-rect"))) else { return };
    let engine = b.settings().search.label();
    let mut chosen = None;
    let pos = pos2(anchor.left() - 4.0, anchor.bottom() + 4.0 - (1.0 - t) * 6.0);
    let area = egui::Area::new(Id::new("suggest")).order(egui::Order::Foreground).fixed_pos(pos).show(&ctx, |ui| {
        ui.set_opacity(t);
        Frame::NONE
            .fill(p.card)
            .stroke(Stroke::new(1.0_f32, p.hairline))
            .corner_radius(12)
            .inner_margin(Margin::same(4))
            .shadow(ui.visuals().popup_shadow)
            .show(ui, |ui| {
                ui.set_width(anchor.width());
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut last_kind = 0;
                for (i, row) in rows.iter().enumerate() {
                    let kind = match row {
                        Row::Search(_) | Row::Go(_) => 0,
                        Row::Tab(..) => 1,
                        Row::Visit(..) => 2,
                        Row::Suggest(_) => 3,
                    };
                    if i > 0 && kind != last_kind {
                        ui.add_space(4.0);
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
                        ui.painter().line_segment([pos2(r.left() + 12.0, r.center().y), pos2(r.right() - 12.0, r.center().y)], Stroke::new(1.0_f32, p.hairline));
                        ui.add_space(4.0);
                    }
                    last_kind = kind;
                    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
                    let selected = b.suggest.selected == Some(i);
                    let ht = fade(&ctx, ("suggest-hover", i), resp.hovered() || selected, 0.08);
                    if ht > 0.0 {
                        ui.painter().rect_filled(rect, 8, p.raised.gamma_multiply(ht));
                    }
                    if selected {
                        ui.painter().rect_filled(Rect::from_min_size(pos2(rect.left(), rect.top() + 10.0), vec2(2.0, 16.0)), 1, p.accent);
                    }
                    let (glyph, main, note) = match row {
                        Row::Search(q) => (ic::SEARCH, q.clone(), trf("Cerca con {engine}", &[("engine", &engine)])),
                        Row::Suggest(q) => (ic::SEARCH, q.clone(), String::new()),
                        Row::Go(u) => (ic::ARROW_UP_RIGHT, u.clone(), tr("Vai all'indirizzo").to_owned()),
                        Row::Tab(_, title, url) => (ic::TAB, title.clone(), trf("Passa alla scheda  ·  {}", &[("", &crate::suggest::strip_scheme(url).trim_end_matches('/'))])),
                        Row::Visit(title, url) => {
                            let bare = crate::suggest::strip_scheme(url).trim_end_matches('/').to_owned();
                            (ic::HISTORY, if title.is_empty() { bare.clone() } else { title.clone() }, bare)
                        },
                    };
                    ui.painter().text(pos2(rect.left() + 20.0, rect.center().y), Align2::CENTER_CENTER, glyph, FontId::new(15.0, theme::icons()), p.muted.lerp_to_gamma(p.text2, ht));
                    let clip = Rect::from_min_max(pos2(rect.left() + 40.0, rect.top()), pos2(rect.right() - 12.0, rect.bottom()));
                    let painter = ui.painter().with_clip_rect(clip);
                    let g = painter.layout_no_wrap(main, FontId::proportional(14.0), p.text);
                    let main_w = g.size().x;
                    painter.galley(pos2(clip.left(), rect.center().y - g.size().y / 2.0), g, p.text);
                    if !note.is_empty() {
                        painter.text(pos2(clip.left() + main_w + 12.0, rect.center().y), Align2::LEFT_CENTER, note, FontId::proportional(12.0), p.muted);
                    }
                    if resp.clicked() {
                        chosen = Some(row.clone());
                    }
                }
            });
    });
    let rect = area.response.rect;
    ctx.data_mut(|d| d.insert_temp(Id::new("suggest-rect"), rect));
    b.blocking_rects.push(rect);
    if let Some(row) = chosen {
        run_row(b, row);
    }
}

fn permission_bar(b: &mut Browser, ui: &mut Ui, p: &Palette) {
    let Some(active) = b.active_webview().map(|w| w.id()) else { return };
    let Some(index) = b.permissions.iter().position(|(id, _)| *id == active) else { return };
    let host = b.active_tab().current_url().map(|u| crate::privacy::display_domain(&u)).unwrap_or_default();
    let what = match b.permissions[index].1.feature() {
        PermissionFeature::Notifications | PermissionFeature::Push => tr("inviarti notifiche"),
        PermissionFeature::Camera => tr("usare la fotocamera"),
        PermissionFeature::Microphone => tr("usare il microfono"),
        PermissionFeature::Geolocation => tr("conoscere la tua posizione"),
        PermissionFeature::Bluetooth => tr("usare il Bluetooth"),
        PermissionFeature::Midi => tr("usare dispositivi MIDI"),
        PermissionFeature::PersistentStorage => tr("conservare dati in modo permanente"),
        PermissionFeature::ScreenWakeLock(_) => tr("tenere acceso lo schermo"),
        _ => tr("accedere a una funzione del dispositivo"),
    };
    let mut decision = None;
    let frame = Frame::NONE.fill(p.card).inner_margin(Margin::symmetric(16, 8));
    let r = egui::Panel::top("permission").exact_size(44.0).frame(frame).show_separator_line(false).show_inside(ui, |ui| {
        ui.horizontal_centered(|ui| {
            ui.label(icon(ic::ALERT, p.text2));
            ui.label(RichText::new(trf("{host} vuole {what}", &[("host", &host), ("what", &what)])).color(p.text).size(14.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if small_button(ui, p, tr("Consenti"), true).clicked() {
                    decision = Some(true);
                }
                if small_button(ui, p, tr("Blocca"), false).clicked() {
                    decision = Some(false);
                }
            });
        });
    });
    let rect = r.response.rect;
    ui.painter().line_segment([pos2(rect.left(), rect.bottom() - 0.5), pos2(rect.right(), rect.bottom() - 0.5)], Stroke::new(1.0_f32, p.hairline));
    if let Some(allow) = decision {
        let (_, request) = b.permissions.remove(index);
        if allow { request.allow() } else { request.deny() }
    }
}

/// Giorni e mesi in italiano per il widget dell'orologio.
const GIORNI: [&str; 7] = ["lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato", "domenica"];
pub(crate) const MESI: [&str; 12] = [
    "gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre",
    "novembre", "dicembre",
];

const DAYS_EN: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
pub(crate) const MONTHS_EN: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November",
    "December",
];

/// Data e ora brevi nella lingua dell'interfaccia: "Oggi, 13:28" o "21 dicembre 2026, 13:28".
pub(crate) fn fmt_date_time(unix: i64) -> String {
    use chrono::{Datelike, TimeZone, Timelike};
    let Some(t) = chrono::Local.timestamp_opt(unix, 0).single() else { return String::new() };
    let now = chrono::Local::now();
    let time = format!("{:02}:{:02}", t.hour(), t.minute());
    if t.date_naive() == now.date_naive() {
        return trf("Oggi, {}", &[("", &time)]);
    }
    let mo = t.month0() as usize;
    match crate::i18n::current() {
        crate::i18n::Lang::It => format!("{} {} {}, {time}", t.day(), MESI[mo], t.year()),
        crate::i18n::Lang::En => format!("{} {}, {}, {time}", MONTHS_EN[mo], t.day(), t.year()),
    }
}

/// Siti più visitati, uno per dominio, dalla cronologia locale.
fn top_sites(b: &Browser, max: usize) -> Vec<(String, String)> {
    let mut list: Vec<&crate::suggest::Visit> = b.history.entries.iter().collect();
    list.sort_by(|a, b| b.visits.cmp(&a.visits).then(b.last.cmp(&a.last)));
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for visit in list {
        let Ok(url) = url::Url::parse(&visit.url) else { continue };
        if !matches!(url.scheme(), "http" | "https") {
            continue;
        }
        let domain = crate::privacy::display_domain(&url);
        if domain.is_empty() || !seen.insert(domain.clone()) {
            continue;
        }
        let origin = format!("{}://{}/", url.scheme(), url.host_str().unwrap_or_default());
        out.push((domain, origin));
        if out.len() == max {
            break;
        }
    }
    out
}

fn new_tab_page(b: &mut Browser, ui: &mut Ui, p: &Palette, rect: Rect) {
    ui.painter().rect_filled(rect, 0, p.bg);
    let s = b.settings().clone();
    if s.new_tab_mode == crate::settings::NewTabMode::Vuota {
        if b.focus_location && !b.modal {
            b.focus_location = false;
            b.focus_address = true;
            ui.ctx().request_repaint();
        }
        return;
    }
    let enter = since(ui.ctx(), b.active_tab().born, 0.36);
    let rise = (1.0 - enter) * 16.0;

    // Orologio e data, in alto a sinistra, discreti.
    if s.ntp_clock {
        let now = chrono::Local::now();
        use chrono::{Datelike, Timelike};
        let time = format!("{:02}:{:02}", now.hour(), now.minute());
        let wd = now.weekday().num_days_from_monday() as usize;
        let mo = now.month0() as usize;
        let date = match crate::i18n::current() {
            crate::i18n::Lang::It => format!("{} {} {}", GIORNI[wd], now.day(), MESI[mo]),
            crate::i18n::Lang::En => format!("{}, {} {}", DAYS_EN[wd], MONTHS_EN[mo], now.day()),
        };
        let origin = pos2(rect.left() + 32.0, rect.top() + 28.0 + rise * 0.5);
        let painter = ui.painter().clone().with_layer_id(ui.layer_id());
        let alpha = enter;
        painter.text(origin, Align2::LEFT_TOP, time, mono(30.0), p.text.gamma_multiply(alpha));
        painter.text(origin + vec2(2.0, 42.0), Align2::LEFT_TOP, date, FontId::proportional(13.0), p.muted.gamma_multiply(alpha));
        // si aggiorna al cambio del minuto, senza ridisegnare di continuo
        let secs_left = 60 - now.second() as u64;
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(secs_left.max(1)));
    }

    let width = 640.0_f32.min(rect.width() - 64.0);
    let logo_side = s.ntp_logo.points();
    let top = rect.top() + (rect.height() * if logo_side > 90.0 { 0.16 } else { 0.24 }).max(40.0) + rise;
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(Rect::from_min_size(pos2(rect.center().x - width / 2.0, top), vec2(width, rect.bottom() - top)))
            .layout(Layout::top_down(Align::Center)),
    );
    let ui = &mut child;
    ui.set_opacity(enter);

    if logo_side > 0.0 && let Some(logo) = &b.logo {
        ui.add(egui::Image::new(logo).fit_to_exact_size(vec2(logo_side, logo_side)));
        ui.add_space(if logo_side > 90.0 { 32.0 } else { 24.0 });
    }

    // La barra di ricerca c'è sempre, con ogni tema: è il cuore della pagina.
    let (field, _) = ui.allocate_exact_size(vec2(width, 52.0), Sense::hover());
    let id = Id::new("newtab-search");
    let focused = ui.ctx().memory(|m| m.has_focus(id));
    let hover = ui.rect_contains_pointer(field);
    let lift = fade(ui.ctx(), "ntp-search-hover", hover || focused, 0.12);
    ui.painter().rect_filled(field, 14, p.raised.lerp_to_gamma(p.hover, lift * 0.6));
    let border = if focused { p.accent.gamma_multiply(0.8) } else { p.hairline.lerp_to_gamma(p.muted, lift * 0.35) };
    ui.painter().rect_stroke(field, 14, Stroke::new(1.0_f32, border), StrokeKind::Inside);
    ui.painter().text(pos2(field.left() + 24.0, field.center().y), Align2::CENTER_CENTER, ic::SEARCH, FontId::new(17.0, theme::icons()), p.muted);
    let engine = s.search;
    let inner = Rect::from_min_max(pos2(field.left() + 48.0, field.top()), pos2(field.right() - 16.0, field.bottom()));
    let mut field_ui = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(Layout::left_to_right(Align::Center)));
    let resp = field_ui.add(
        egui::TextEdit::singleline(&mut b.new_tab_query)
            .id(id)
            .frame(Frame::NONE)
            .font(FontId::proportional(16.0))
            .text_color(p.text)
            .hint_text(RichText::new(trf("Cerca con {} o scrivi un indirizzo", &[("", &engine.label())])).color(p.muted))
            .desired_width(inner.width())
            .vertical_align(Align::Center),
    );
    if b.focus_location && b.overlays.onboarding.is_none() && !b.modal {
        resp.request_focus();
        b.focus_location = false;
    }
    if resp.gained_focus() {
        b.webview_focused = false;
    }
    // Come in Firefox: appena scrivi, il testo passa alla barra degli indirizzi, dove
    // compaiono i suggerimenti.
    if resp.changed() && !b.new_tab_query.is_empty() {
        let q = std::mem::take(&mut b.new_tab_query);
        b.location = q.clone();
        b.location_dirty = true;
        b.suggest.typed = q.clone();
        b.suggest.open = true;
        b.suggest.selected = None;
        b.focus_address = true;
        b.request_suggestions(&q);
        ui.ctx().request_repaint();
    }
    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        let q = std::mem::take(&mut b.new_tab_query);
        b.navigate(&q);
    }

    if s.ntp_shortcuts {
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.x = 6.0;
            let hints: [(&str, &str); 3] = [("Ctrl L", tr("indirizzo")), ("Ctrl T", tr("nuova scheda")), (tr("Ctrl Maiusc P"), tr("finestra anonima"))];
            let total: f32 = 316.0;
            ui.add_space(((width - total) / 2.0).max(0.0));
            for (keys, label) in hints {
                keycap(ui, p, keys);
                ui.label(RichText::new(label).color(p.muted).size(12.0));
                ui.add_space(8.0);
            }
        });
    }

    // Siti più visitati: l'icona del sito (salvata alla visita o chiesta al sito), altrimenti l'iniziale.
    if s.ntp_top_sites && !b.shared.private {
        let sites = top_sites(b, 8);
        if !sites.is_empty() {
            ui.add_space(40.0);
            let tile = 76.0;
            let cols = sites.len().min(((width + 8.0) / (tile + 8.0)) as usize).max(1);
            let row_w = cols as f32 * tile + (cols as f32 - 1.0) * 8.0;
            let (row, _) = ui.allocate_exact_size(vec2(width, 84.0), Sense::hover());
            let left = row.center().x - row_w / 2.0;
            for (i, (domain, origin)) in sites.iter().take(cols).enumerate() {
                let r = Rect::from_min_size(pos2(left + i as f32 * (tile + 8.0), row.top()), vec2(tile, 84.0));
                let resp = ui.interact(r, Id::new(("top-site", i)), Sense::click());
                let t = fade(ui.ctx(), ("top-site-hover", i), resp.hovered(), 0.1);
                if t > 0.0 {
                    ui.painter().rect_filled(r, 12, p.hover.gamma_multiply(t));
                }
                let disc = Rect::from_center_size(pos2(r.center().x, r.top() + 28.0), vec2(40.0, 40.0));
                ui.painter().rect_filled(disc, 10, p.raised);
                ui.painter().rect_stroke(disc, 10, Stroke::new(1.0_f32, p.hairline), StrokeKind::Inside);
                let host = url::Url::parse(origin).ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default();
                if let Some(tex) = crate::icons::get(ui.ctx(), &host, true) {
                    let r = Rect::from_center_size(disc.center(), vec2(24.0, 24.0));
                    ui.painter().image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                } else {
                    let letter = domain.chars().next().unwrap_or('?').to_uppercase().to_string();
                    ui.painter().text(disc.center(), Align2::CENTER_CENTER, letter, medium(17.0), p.text2);
                }
                let base = domain.split('.').next().unwrap_or(domain);
                let name = if base.chars().count() > 10 {
                    format!("{}…", base.chars().take(9).collect::<String>())
                } else {
                    base.to_owned()
                };
                let g = ui.painter().layout_no_wrap(name, FontId::proportional(12.0), p.text2);
                let clip = Rect::from_min_size(pos2(r.left() + 4.0, r.top() + 56.0), vec2(tile - 8.0, 20.0));
                let x = (r.center().x - g.size().x / 2.0).max(clip.left());
                ui.painter().with_clip_rect(clip).galley(pos2(x, clip.top()), g, p.text2);
                if resp.on_hover_text(domain.as_str()).clicked() {
                    b.navigate(origin);
                }
            }
        }
    }

    // Nota veloce: resta in settings.json, solo su questo PC.
    if s.ntp_notes {
        ui.add_space(32.0);
        let mut text = s.ntp_note_text.clone();
        let resp = Frame::NONE
            .fill(p.card)
            .stroke(Stroke::new(1.0_f32, p.hairline))
            .corner_radius(12)
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(width - 24.0);
                ui.add(
                    egui::TextEdit::multiline(&mut text)
                        .id(Id::new("ntp-note"))
                        .frame(Frame::NONE)
                        .desired_rows(3)
                        .desired_width(width - 24.0)
                        .text_color(p.text)
                        .hint_text(RichText::new(tr("Scrivi una nota")).color(p.muted)),
                )
            })
            .inner;
        if resp.changed() {
            b.shared.settings.borrow_mut().ntp_note_text = text;
        }
        if resp.lost_focus() {
            b.settings().save();
        }
    }

    // Il momento della pagina: quanto Renvo ha fermato finora, con dati reali.
    if s.ntp_stats {
        ui.add_space(48.0);
        let totals = {
            let shield = b.shared.shield.borrow();
            (shield.totals.blocked, shield.totals.popups, shield.totals.params, shield.totals.upgrades)
        };
        let (row, _) = ui.allocate_exact_size(vec2(width, 72.0), Sense::hover());
        let cols = [
            (fmt_count(totals.0), tr("richieste di tracker e pubblicità bloccate"), true),
            (fmt_count(totals.1), tr("pop-up fermati"), false),
            (fmt_count(totals.2 + totals.3), tr("link ripuliti o portati su HTTPS"), false),
        ];
        let col_w = width / 3.0;
        for (i, (value, label, lead)) in cols.iter().enumerate() {
            let x = row.left() + col_w * i as f32;
            if i > 0 {
                ui.painter().line_segment([pos2(x, row.top() + 4.0), pos2(x, row.bottom() - 4.0)], Stroke::new(1.0_f32, p.hairline));
            }
            let cx = x + col_w / 2.0;
            ui.painter().text(pos2(cx, row.top() + 20.0), Align2::CENTER_CENTER, value, mono(28.0), if *lead { p.accent } else { p.text });
            let g = ui.painter().layout(label.to_string(), FontId::proportional(12.0), p.muted, col_w - 24.0);
            let pos = pos2(cx - g.size().x / 2.0, row.top() + 42.0);
            ui.painter().galley(pos, g, p.muted);
        }
    }
    if b.shared.private {
        ui.add_space(40.0);
        ui.label(RichText::new(tr("Finestra anonima: cookie e dati dei siti spariscono quando la chiudi")).color(p.text2).size(13.0));
    }
}

fn crash_page(b: &mut Browser, ui: &mut Ui, p: &Palette, rect: Rect, reason: &str) {
    ui.painter().rect_filled(rect, 0, p.bg);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(48.0)).layout(Layout::top_down(Align::Center)));
    child.add_space(rect.height() * 0.25);
    child.label(RichText::new(tr("Questa pagina si è interrotta")).font(medium(20.0)).color(p.text));
    child.add_space(8.0);
    child.label(RichText::new(reason).color(p.muted).size(12.0));
    child.add_space(24.0);
    if primary_button(&mut child, p, tr("Ricarica")).clicked() {
        b.tabs[b.active].crashed = None;
        b.reload_active();
    }
}

/// Avviso "aggiornamento pronto", in basso a destra come in Firefox.
fn update_notice(b: &mut Browser, ui: &mut Ui, p: &Palette) {
    if b.update_notice_closed || b.modal {
        return;
    }
    let Some(ready) = b.update_ready.clone() else { return };
    let pos = pos2(b.content_rect.right() - 16.0, b.content_rect.bottom() - 16.0);
    let mut restart = false;
    let mut close = false;
    let area = egui::Area::new(Id::new("update-notice")).order(egui::Order::Foreground).fixed_pos(pos).pivot(Align2::RIGHT_BOTTOM).show(ui.ctx(), |ui| {
        Frame::NONE.fill(p.card).stroke(Stroke::new(1.0_f32, p.hairline)).corner_radius(12).inner_margin(Margin::symmetric(12, 8))
            .shadow(ui.visuals().popup_shadow)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(icon(ic::RELOAD, p.text2));
                    ui.label(RichText::new(trf("Renvo {} è pronto", &[("", &ready.version)])).color(p.text).size(13.0));
                    ui.add_space(8.0);
                    if small_button(ui, p, tr("Riavvia per aggiornare"), true).clicked() {
                        restart = true;
                    }
                    if icon_button(ui, p, ic::CLOSE, true, tr("Più tardi: si installa alla chiusura")).clicked() {
                        close = true;
                    }
                });
            });
    });
    b.blocking_rects.push(area.response.rect);
    if restart {
        b.overlays.update_confirm = true;
    } else if close {
        b.update_notice_closed = true;
    }
}

/// Conferma di "Riavvia per aggiornare": dice cosa succede alle schede e cosa si perde prima
/// che Renvo si chiuda. Dopo la conferma l'installer mostra la sua finestra di avanzamento.
fn update_confirm(b: &mut Browser, ui: &mut Ui, p: &Palette) {
    let Some(ready) = b.update_ready.clone() else {
        b.overlays.update_confirm = false;
        return;
    };
    let screen = ui.ctx().content_rect();
    let anim = fade(ui.ctx(), "anim-update-confirm", true, 0.2);
    ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Middle, Id::new("dim-update"))).rect_filled(screen, 0, Color32::from_black_alpha((140.0 * anim) as u8));
    let restore = b.settings().restore_session;
    let risks = [
        if restore {
            tr("Finestre e schede si riaprono dove le hai lasciate, ma le pagine si ricaricano")
        } else {
            tr("Le schede aperte non si riaprono: «Riapri finestre e schede precedenti» è spento")
        },
        tr("Il testo scritto nei moduli e non ancora inviato va perso"),
        tr("Audio, video e caricamenti in corso si interrompono"),
        // Le finestre anonime sono processi a parte, ma l'installer chiude anche quelle.
        tr("Se hai finestre anonime aperte, si chiudono e i loro dati vengono cancellati"),
        tr("Non spegnere il PC finché l'installazione non finisce: di solito meno di un minuto"),
    ];

    let mut cancel = ui.input(|i| i.key_pressed(egui::Key::Escape));
    let mut go = false;
    egui::Area::new(Id::new("update-confirm")).order(egui::Order::Foreground).fixed_pos(screen.center() + vec2(0.0, (1.0 - anim) * 12.0)).pivot(Align2::CENTER_CENTER).show(ui.ctx(), |ui| {
        ui.set_opacity(anim);
        Frame::NONE.fill(p.card).stroke(Stroke::new(1.0_f32, p.hairline)).corner_radius(14).inner_margin(Margin::same(24)).shadow(ui.visuals().window_shadow).show(ui, |ui| {
            ui.set_width(460.0);
            ui.label(RichText::new(trf("Riavviare Renvo per installare la versione {}?", &[("", &ready.version)])).font(medium(17.0)).color(p.text));
            ui.add_space(4.0);
            ui.label(RichText::new(trf("Renvo si chiude, l'installer aggiorna i file e poi lo riapre. Ora usi la {}", &[("", &crate::update::CURRENT)])).color(p.muted).size(13.0));
            ui.add_space(16.0);
            for risk in &risks {
                ui.horizontal_top(|ui| {
                    ui.add_space(4.0);
                    let (dot, _) = ui.allocate_exact_size(vec2(12.0, 20.0), Sense::hover());
                    ui.painter().circle_filled(pos2(dot.left() + 2.0, dot.center().y), 2.0, p.muted);
                    ui.add(egui::Label::new(RichText::new(*risk).color(p.text2).size(13.0)).wrap());
                });
                ui.add_space(4.0);
            }
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if small_button(ui, p, tr("Riavvia e aggiorna"), true).clicked() {
                        go = true;
                    }
                    if small_button(ui, p, tr("Annulla"), false).clicked() {
                        cancel = true;
                    }
                });
            });
        });
    });
    if go {
        b.overlays.update_confirm = false;
        b.update_relaunch = true;
        b.quit = true;
    } else if cancel {
        b.overlays.update_confirm = false;
    }
}

fn popup_notice(b: &mut Browser, ui: &mut Ui, p: &Palette) {
    let Some((id, _)) = b.popup_notice else { return };
    if b.active_webview().map(|w| w.id()) != Some(id) {
        return;
    }
    let host = b.active_tab().current_url().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default();
    let count = b.shared.shield.borrow().pages.get(&id).map(|s| s.popups_blocked).unwrap_or(1);
    let pos = pos2(b.content_rect.right() - 16.0, b.content_rect.top() + 12.0);
    let mut allow = false;
    let mut close = false;
    let area = egui::Area::new(Id::new("popup-notice")).order(egui::Order::Foreground).fixed_pos(pos).pivot(Align2::RIGHT_TOP).show(ui.ctx(), |ui| {
        Frame::NONE.fill(p.card).stroke(Stroke::new(1.0_f32, p.hairline)).corner_radius(12).inner_margin(Margin::symmetric(12, 8))
            .shadow(ui.visuals().popup_shadow)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(icon(ic::BAN, p.text2));
                    let text = if count == 1 { tr("Pop-up bloccato").to_owned() } else { trf("{count} pop-up bloccati", &[("count", &count)]) };
                    ui.label(RichText::new(text).color(p.text).size(13.0));
                    ui.add_space(8.0);
                    if small_button(ui, p, tr("Consenti su questo sito"), false).clicked() {
                        allow = true;
                    }
                    if icon_button(ui, p, ic::CLOSE, true, tr("Chiudi")).clicked() {
                        close = true;
                    }
                });
            });
    });
    b.blocking_rects.push(area.response.rect);
    if allow {
        let before = b.settings().clone();
        b.shared.settings.borrow_mut().popup_sites.insert(host);
        b.apply_settings_change(&before);
        b.popup_notice = None;
        b.reload_active();
    } else if close {
        b.popup_notice = None;
    }
}

fn shield_panel(b: &mut Browser, ui: &mut Ui, p: &Palette) {
    let Some(anchor) = ui.ctx().data(|d| d.get_temp::<Rect>(Id::new("shield-anchor"))) else { return };
    let Some(webview) = b.active_webview() else { return };
    let url = webview.url();
    let host = url.as_ref().and_then(|u| u.host_str()).unwrap_or_default().to_owned();
    let stats: PageStats = b.shared.shield.borrow().pages.get(&webview.id()).cloned().unwrap_or_default();
    let mut settings = b.settings().clone();
    let before = settings.clone();
    let mut reload = false;
    let mut open_settings = false;

    let anim = fade(ui.ctx(), "anim-shield", b.overlays.shield, 0.18);
    let open = b.overlays.shield;
    let pos = pos2(anchor.right() + 2.0, anchor.bottom() + 8.0 - (1.0 - anim) * 8.0);
    let area = egui::Area::new(Id::new("shield-panel")).order(egui::Order::Foreground).interactable(open).fixed_pos(pos).pivot(Align2::RIGHT_TOP).show(ui.ctx(), |ui| {
        ui.set_opacity(anim);
        Frame::NONE.fill(p.card).stroke(Stroke::new(1.0_f32, p.hairline)).corner_radius(14).inner_margin(Margin::same(16))
            .shadow(ui.visuals().popup_shadow)
            .show(ui, |ui| {
                ui.set_width(320.0);
                ui.spacing_mut().item_spacing.y = 4.0;
                // intestazione: sito e interruttore
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(crate::privacy::display_domain(url.as_ref().unwrap_or(&url::Url::parse("about:blank").unwrap()))).font(medium(15.0)).color(p.text));
                        let on = settings.shield_on_for(&host);
                        ui.label(RichText::new(if on { tr("Le protezioni sono attive per questo sito") } else { tr("Le protezioni sono disattivate per questo sito") }).color(p.muted).size(12.0));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let mut on = !settings.shield_off_sites.contains(&host);
                        if toggle(ui, p, &mut on).changed() {
                            if on { settings.shield_off_sites.remove(&host); } else { settings.shield_off_sites.insert(host.clone()); }
                            reload = true;
                        }
                    });
                });
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(12.0);

                // il dato principale
                ui.horizontal(|ui| {
                    ui.label(RichText::new(fmt_count(stats.blocked as u64)).font(mono(32.0)).color(if settings.shield_on_for(&host) { p.accent } else { p.muted }));
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.add_space(6.0);
                        ui.label(RichText::new(tr("richieste bloccate")).color(p.text2).size(13.0));
                        ui.label(RichText::new(tr("su questa pagina")).color(p.muted).size(12.0));
                    });
                });
                ui.add_space(12.0);

                // classifica dei domini con barre sottili
                let ranked = stats.ranked();
                if ranked.is_empty() {
                    let text = if !b.engine_ready && settings.shield { tr("Caricamento delle liste di filtri") } else { tr("Nessun tracker trovato finora") };
                    ui.label(RichText::new(text).color(p.muted).size(12.0));
                } else {
                    let max = ranked[0].1.max(1) as f32;
                    for (i, (domain, n)) in ranked.iter().take(6).enumerate() {
                        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
                        ui.painter().text(pos2(row.left(), row.top() + 9.0), Align2::LEFT_CENTER, domain, FontId::proportional(13.0), p.text2);
                        ui.painter().text(pos2(row.right(), row.top() + 9.0), Align2::RIGHT_CENTER, n.to_string(), mono(12.0), p.muted);
                        let track = Rect::from_min_size(pos2(row.left(), row.bottom() - 6.0), vec2(row.width(), 3.0));
                        ui.painter().rect_filled(track, 2, p.raised);
                        let fill = Rect::from_min_size(track.min, vec2(track.width() * (*n as f32 / max), 3.0));
                        ui.painter().rect_filled(fill, 2, if i == 0 { p.accent } else { p.muted.gamma_multiply(0.7) });
                    }
                    if ranked.len() > 6 {
                        ui.label(RichText::new(trf("e altri {} domini", &[("", &(ranked.len() - 6))])).color(p.muted).size(12.0));
                    }
                }
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);

                // righe secondarie
                let mut line = |ui: &mut Ui, label: &str, value: String| {
                    ui.horizontal(|ui| {
                        ui.set_min_height(24.0);
                        ui.label(RichText::new(label).color(p.text2).size(13.0));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(value).font(mono(12.0)).color(p.muted));
                        });
                    });
                };
                if stats.scripts_blocked > 0 {
                    line(ui, tr("Script bloccati (JavaScript spento)"), stats.scripts_blocked.to_string());
                }
                line(ui, tr("Pop-up bloccati"), stats.popups_blocked.to_string());
                line(ui, tr("Parametri di tracciamento rimossi"), stats.params_removed.to_string());
                line(ui, tr("Connessione"), if url.as_ref().is_some_and(|u| u.scheme() == "https") {
                    if stats.upgraded_to_https { tr("portata su HTTPS").into() } else { "HTTPS".into() }
                } else { tr("HTTP, non cifrata").into() });
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    ui.set_min_height(28.0);
                    ui.label(RichText::new(tr("Consenti pop-up su questo sito")).color(p.text2).size(13.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let mut allowed = settings.popup_sites.contains(&host);
                        if toggle(ui, p, &mut allowed).changed() {
                            if allowed { settings.popup_sites.insert(host.clone()); } else { settings.popup_sites.remove(&host); }
                        }
                    });
                });
                if stats.upgraded_to_https {
                    ui.horizontal(|ui| {
                        ui.set_min_height(28.0);
                        ui.label(RichText::new(tr("Il sito non funziona in HTTPS?")).color(p.text2).size(13.0));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if small_button(ui, p, tr("Apri in HTTP"), false).clicked() {
                                settings.http_sites.insert(host.clone());
                                if let Some(mut u) = url.clone() {
                                    let _ = u.set_scheme("http");
                                    webview.load(u);
                                }
                            }
                        });
                    });
                }
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.set_min_height(28.0);
                    let total = b.shared.shield.borrow().totals.blocked;
                    ui.label(RichText::new(trf("{} bloccate in totale", &[("", &fmt_count(total))])).font(mono(11.0)).color(p.muted));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if small_button(ui, p, tr("Impostazioni protezione"), false).clicked() {
                            open_settings = true;
                        }
                    });
                });
            });
    });
    if open {
        b.blocking_rects.push(area.response.rect);
    }
    if ui.input(|i| i.pointer.any_pressed()) && !area.response.rect.contains(ui.input(|i| i.pointer.interact_pos().unwrap_or_default())) && !anchor.contains(ui.input(|i| i.pointer.interact_pos().unwrap_or_default())) {
        b.overlays.shield = false;
    }
    if open_settings {
        b.overlays.shield = false;
        b.overlays.settings = true;
        b.overlays.settings_section = crate::prefs::SECTION_PRIVACY;
    }
    if settings_differ(&before, &settings) {
        *b.shared.settings.borrow_mut() = settings;
        b.apply_settings_change(&before);
        if reload {
            webview.reload();
        }
    }
}

/// Pannello del lucchetto: sicurezza della connessione, JavaScript, permessi e dati del sito.
fn site_info_panel(b: &mut Browser, ui: &mut Ui, p: &Palette) {
    let Some(anchor) = ui.ctx().data(|d| d.get_temp::<Rect>(Id::new("lock-anchor"))) else { return };
    let Some(webview) = b.active_webview() else {
        b.overlays.site_info = false;
        return;
    };
    let Some(url) = webview.url() else { return };
    let host = url.host_str().unwrap_or_default().to_owned();
    let secure = url.scheme() == "https";
    let upgraded = b.shared.shield.borrow().pages.get(&webview.id()).is_some_and(|s| s.upgraded_to_https);
    let mut settings = b.settings().clone();
    let before = settings.clone();
    let mut reload = false;
    let mut cleared = false;
    let mut open_privacy = false;
    let mut open_cert = false;

    let anim = fade(ui.ctx(), "anim-site-info", b.overlays.site_info, 0.18);
    let open = b.overlays.site_info;
    let pos = pos2(anchor.left() - 6.0, anchor.bottom() + 10.0 - (1.0 - anim) * 8.0);
    let area = egui::Area::new(Id::new("site-info")).order(egui::Order::Foreground).interactable(open).fixed_pos(pos).show(ui.ctx(), |ui| {
        ui.set_opacity(anim);
        Frame::NONE.fill(p.card).stroke(Stroke::new(1.0_f32, p.hairline)).corner_radius(14).inner_margin(Margin::same(16))
            .shadow(ui.visuals().popup_shadow)
            .show(ui, |ui| {
                ui.set_width(340.0);
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.label(RichText::new(crate::privacy::display_domain(&url)).font(medium(15.0)).color(p.text));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let (g, c) = if secure { (ic::LOCK, p.text2) } else { (ic::LOCK_OPEN, p.negative) };
                    ui.label(icon(g, c));
                    ui.vertical(|ui| {
                        let title = if secure { tr("Connessione sicura") } else { tr("Connessione non sicura") };
                        ui.label(RichText::new(title).color(p.text).size(13.0));
                        let note = match (secure, upgraded) {
                            (true, true) => tr("Renvo ha portato il sito su HTTPS: i dati sono cifrati"),
                            (true, false) => tr("I dati scambiati con il sito sono cifrati (HTTPS)"),
                            _ => tr("Il sito non usa HTTPS: non inserire password o dati di pagamento"),
                        };
                        ui.label(RichText::new(note).color(p.muted).size(12.0));
                        if secure {
                            ui.add_space(4.0);
                            if small_button(ui, p, tr("Mostra certificato"), false).clicked() {
                                open_cert = true;
                            }
                        }
                    });
                });
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);

                let setting_row = |ui: &mut Ui, label: &str, on: &mut bool| -> bool {
                    let mut changed = false;
                    ui.horizontal(|ui| {
                        ui.set_min_height(30.0);
                        ui.label(RichText::new(label).color(p.text2).size(13.0));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            changed = toggle(ui, p, on).changed();
                        });
                    });
                    changed
                };
                let mut js = !settings.scripts_blocked_for(&host);
                if setting_row(ui, "JavaScript", &mut js) {
                    let base = host.trim_start_matches("www.").to_owned();
                    if js {
                        settings.script_blocked_sites.remove(&base);
                        settings.script_blocked_sites.remove(&host);
                        if settings.block_scripts { settings.script_allowed_sites.insert(base); }
                    } else {
                        settings.script_allowed_sites.remove(&base);
                        settings.script_allowed_sites.remove(&host);
                        if !settings.block_scripts { settings.script_blocked_sites.insert(base); }
                    }
                    reload = true;
                }
                let mut popups = settings.popup_sites.contains(&host);
                if setting_row(ui, "Pop-up", &mut popups) {
                    if popups { settings.popup_sites.insert(host.clone()); } else { settings.popup_sites.remove(&host); }
                }
                // permessi già decisi per questo sito
                for (key, label) in crate::settings::PERMISSIONS {
                    let label = tr(label);
                    let k = format!("{host} {key}");
                    if let Some(allowed) = settings.site_permissions.get(&k).copied() {
                        let mut on = allowed;
                        if setting_row(ui, label, &mut on) {
                            settings.site_permissions.insert(k, on);
                        }
                    }
                }
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if small_button(ui, p, tr("Elimina cookie e dati del sito"), false).clicked() {
                        cleared = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if small_button(ui, p, "Privacy", false).clicked() {
                            open_privacy = true;
                        }
                    });
                });
            });
    });
    if open {
        b.blocking_rects.push(area.response.rect);
    }
    let pointer = ui.input(|i| i.pointer.interact_pos().unwrap_or_default());
    if ui.input(|i| i.pointer.any_pressed()) && !area.response.rect.contains(pointer) && !anchor.contains(pointer) {
        b.overlays.site_info = false;
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        b.overlays.site_info = false;
    }
    if cleared {
        b.clear_site(&host);
        b.overlays.site_info = false;
        webview.reload();
    }
    if open_cert {
        b.overlays.site_info = false;
        let port = url.port().map(|p| format!("&port={p}")).unwrap_or_default();
        let address = format!("{}?host={host}{port}", crate::internal::Page::Certificate.url());
        if let Ok(cert_url) = url::Url::parse(&address) {
            b.new_tab(Some(cert_url));
            b.focus_location = false;
        }
    }
    if open_privacy {
        b.overlays.site_info = false;
        b.overlays.settings = true;
        b.overlays.settings_section = crate::prefs::SECTION_PRIVACY;
    }
    if settings_differ(&before, &settings) {
        *b.shared.settings.borrow_mut() = settings;
        b.apply_settings_change(&before);
        if reload {
            webview.reload();
        }
    }
}

pub(crate) fn settings_differ(a: &Settings, b: &Settings) -> bool {
    serde_json::to_string(a).ok() != serde_json::to_string(b).ok()
}

/// Menu dell'applicazione, ordinato come quello di Firefox.
fn main_menu(b: &mut Browser, ui: &mut Ui, p: &Palette) {
    let Some(anchor) = ui.ctx().data(|d| d.get_temp::<Rect>(Id::new("menu-anchor"))) else { return };
    let mut close = false;
    let sep = |ui: &mut Ui| {
        ui.add_space(4.0);
        ui.separator();
        ui.add_space(4.0);
    };
    let anim = fade(ui.ctx(), "anim-menu", b.overlays.menu, 0.18);
    let open = b.overlays.menu;
    let area = egui::Area::new(Id::new("main-menu")).order(egui::Order::Foreground).interactable(open).fixed_pos(pos2(anchor.right(), anchor.bottom() + 8.0 - (1.0 - anim) * 8.0)).pivot(Align2::RIGHT_TOP).show(ui.ctx(), |ui| {
        ui.set_opacity(anim);
        Frame::NONE.fill(p.card).stroke(Stroke::new(1.0_f32, p.hairline)).corner_radius(12).inner_margin(Margin::same(6))
            .shadow(ui.visuals().popup_shadow)
            .show(ui, |ui| {
                ui.set_width(352.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                if menu_row(ui, p, ic::PLUS, tr("Nuova scheda"), Some("Ctrl T")).clicked() {
                    b.new_tab(None);
                    close = true;
                }
                if menu_row(ui, p, ic::WINDOW, tr("Nuova finestra"), Some("Ctrl N")).clicked() {
                    b.open_new_window();
                    close = true;
                }
                if menu_row(ui, p, ic::PRIVATE, tr("Nuova finestra anonima"), Some(tr("Ctrl Maiusc P"))).clicked() {
                    b.open_private_window();
                    close = true;
                }
                sep(ui);
                if let Some(w) = b.active_webview() {
                    let zoom = (w.page_zoom() * 100.0).round() as i32;
                    ui.horizontal(|ui| {
                        ui.set_min_height(32.0);
                        ui.add_space(10.0);
                        ui.label(RichText::new("Zoom").color(p.text).size(14.0));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(ui, p, ic::PLUS, true, tr("Ingrandisci  Ctrl +")).clicked() {
                                w.set_page_zoom((w.page_zoom() + 0.1).min(3.0));
                            }
                            // come in Firefox, il valore riporta al 100%
                            let label = ui.add(egui::Label::new(RichText::new(format!("{zoom}%")).font(mono(12.0)).color(p.text2)).sense(Sense::click()));
                            if label.on_hover_text(tr("Ripristina  Ctrl 0")).clicked() {
                                w.set_page_zoom(1.0);
                            }
                            if icon_button(ui, p, '\u{e11c}', true, tr("Riduci  Ctrl -")).clicked() {
                                w.set_page_zoom((w.page_zoom() - 0.1).max(0.3));
                            }
                        });
                    });
                    sep(ui);
                }
                if menu_row(ui, p, ic::HOME, tr("Pagina iniziale"), Some("Alt Home")).clicked() {
                    b.go_home();
                    close = true;
                }
                if menu_row(ui, p, ic::SHIELD, tr("Protezioni"), None).clicked() {
                    b.overlays.settings = true;
                    b.overlays.settings_section = crate::prefs::SECTION_PRIVACY;
                    close = true;
                }
                if menu_row(ui, p, ic::TRASH, tr("Elimina dati…"), Some(tr("Ctrl Maiusc Canc"))).clicked() {
                    b.overlays.clear_dialog = true;
                    close = true;
                }
                sep(ui);
                if menu_row(ui, p, ic::SETTINGS, tr("Impostazioni"), None).clicked() {
                    b.overlays.settings = true;
                    b.overlays.settings_section = 0;
                    close = true;
                }
                if menu_row(ui, p, ic::GLOBE, tr("Informazioni su Renvo"), None).clicked() {
                    b.overlays.settings = true;
                    b.overlays.settings_section = crate::prefs::SECTION_ABOUT;
                    close = true;
                }
                sep(ui);
                if menu_row(ui, p, ic::CLOSE, tr("Esci"), Some(tr("Ctrl Maiusc Q"))).clicked() {
                    b.quit = true;
                    close = true;
                }
            });
    });
    if open {
        b.blocking_rects.push(area.response.rect);
    }
    let pointer = ui.input(|i| i.pointer.interact_pos().unwrap_or_default());
    if close || (ui.input(|i| i.pointer.any_pressed()) && !area.response.rect.contains(pointer) && !anchor.contains(pointer)) {
        b.overlays.menu = false;
    }
}

/// Converte un rettangolo della pagina (pixel del dispositivo) in punti dell'interfaccia.
fn page_rect(b: &Browser, ui: &Ui, r: servo::DeviceIntRect) -> Rect {
    let ppp = ui.ctx().pixels_per_point();
    let o = b.content_rect.min;
    Rect::from_min_max(
        pos2(o.x + r.min.x as f32 / ppp, o.y + r.min.y as f32 / ppp),
        pos2(o.x + r.max.x as f32 / ppp, o.y + r.max.y as f32 / ppp),
    )
}

enum ControlAction {
    Select(usize, usize),
    Dismiss(usize),
    Menu(usize, ContextMenuAction),
    MenuCustom(usize, ContextMenuAction, Option<url::Url>),
    Confirm(usize),
}

fn page_controls(b: &mut Browser, ui: &mut Ui, p: &Palette) {
    let Some(active) = b.active_webview().map(|w| w.id()) else { return };
    let mut actions = Vec::new();
    let pointer = ui.input(|i| i.pointer.interact_pos().unwrap_or_default());
    let pressed = ui.input(|i| i.pointer.any_pressed());
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));

    for index in 0..b.controls.len() {
        if b.controls[index].0 != active {
            continue;
        }
        match &b.controls[index].1 {
            EmbedderControl::SelectElement(select) => {
                let anchor = page_rect(b, ui, select.position());
                let selected = select.selected_options();
                let area = egui::Area::new(Id::new(("select", index))).order(egui::Order::Foreground).fixed_pos(anchor.left_bottom() + vec2(0.0, 4.0)).show(ui.ctx(), |ui| {
                    Frame::NONE.fill(p.card).stroke(Stroke::new(1.0_f32, p.hairline)).corner_radius(10).inner_margin(Margin::same(4)).shadow(ui.visuals().popup_shadow).show(ui, |ui| {
                        ui.set_min_width(anchor.width().max(160.0));
                        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                            let mut row = |ui: &mut Ui, id: usize, label: &str, disabled: bool, indent: f32| {
                                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), if disabled { Sense::hover() } else { Sense::click() });
                                if selected.contains(&id) {
                                    ui.painter().rect_filled(r, 6, p.raised);
                                } else if resp.hovered() {
                                    ui.painter().rect_filled(r, 6, p.hover);
                                }
                                ui.painter().text(pos2(r.left() + 10.0 + indent, r.center().y), Align2::LEFT_CENTER, label, FontId::proportional(13.0), if disabled { p.muted } else { p.text });
                                if resp.clicked() {
                                    actions.push(ControlAction::Select(index, id));
                                }
                            };
                            for item in select.options() {
                                match item {
                                    SelectElementOptionOrOptgroup::Option(o) => row(ui, o.id, &o.label, o.is_disabled, 0.0),
                                    SelectElementOptionOrOptgroup::Optgroup { label, options } => {
                                        ui.label(RichText::new(label).color(p.muted).size(12.0));
                                        for o in options {
                                            row(ui, o.id, &o.label, o.is_disabled, 12.0);
                                        }
                                    },
                                }
                            }
                        });
                    });
                });
                b.blocking_rects.push(area.response.rect);
                if escape || (pressed && !area.response.rect.contains(pointer) && !anchor.contains(pointer)) {
                    actions.push(ControlAction::Dismiss(index));
                }
            },
            EmbedderControl::ContextMenu(menu) => {
                let anchor = page_rect(b, ui, menu.position());
                let info = menu.element_info().clone();
                let area = egui::Area::new(Id::new(("ctx", index))).order(egui::Order::Foreground).fixed_pos(anchor.min).show(ui.ctx(), |ui| {
                    Frame::NONE.fill(p.card).stroke(Stroke::new(1.0_f32, p.hairline)).corner_radius(10).inner_margin(Margin::same(4)).shadow(ui.visuals().popup_shadow).show(ui, |ui| {
                        ui.set_width(220.0);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        for item in menu.items() {
                            match item {
                                ContextMenuItem::Separator => {
                                    ui.add_space(2.0);
                                    ui.separator();
                                    ui.add_space(2.0);
                                },
                                ContextMenuItem::Item { label, action, enabled } => {
                                    let label = italian_menu_label(*action, label);
                                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), if *enabled { Sense::click() } else { Sense::hover() });
                                    if resp.hovered() && *enabled {
                                        ui.painter().rect_filled(r, 6, p.raised);
                                    }
                                    ui.painter().text(pos2(r.left() + 10.0, r.center().y), Align2::LEFT_CENTER, label, FontId::proportional(13.0), if *enabled { p.text } else { p.muted });
                                    if resp.clicked() {
                                        let target = match action {
                                            ContextMenuAction::OpenLinkInNewWebView => info.link_url.clone(),
                                            ContextMenuAction::OpenImageInNewView => info.image_url.clone(),
                                            _ => None,
                                        };
                                        if target.is_some() {
                                            actions.push(ControlAction::MenuCustom(index, *action, target));
                                        } else {
                                            actions.push(ControlAction::Menu(index, *action));
                                        }
                                    }
                                },
                            }
                        }
                    });
                });
                b.blocking_rects.push(area.response.rect);
                if escape || (pressed && !area.response.rect.contains(pointer)) {
                    actions.push(ControlAction::Dismiss(index));
                }
            },
            EmbedderControl::SimpleDialog(dialog) => {
                let host = b.active_tab().current_url().map(|u| crate::privacy::display_domain(&u)).unwrap_or_default();
                let message = dialog.message().to_owned();
                let control_id = format!("{:?}", b.controls[index].1.id());
                let is_prompt = matches!(dialog, SimpleDialog::Prompt(_));
                let is_alert = matches!(dialog, SimpleDialog::Alert(_));
                if is_prompt && !b.prompt_buffers.contains_key(&control_id) {
                    if let SimpleDialog::Prompt(pd) = dialog {
                        b.prompt_buffers.insert(control_id.clone(), pd.current_value().to_owned());
                    }
                }
                dim(ui, b.content_rect);
                let center = b.content_rect.center_top() + vec2(0.0, 96.0);
                egui::Area::new(Id::new(("dialog", index))).order(egui::Order::Foreground).fixed_pos(center).pivot(Align2::CENTER_TOP).show(ui.ctx(), |ui| {
                    Frame::NONE.fill(p.card).stroke(Stroke::new(1.0_f32, p.hairline)).corner_radius(14).inner_margin(Margin::same(20)).shadow(ui.visuals().window_shadow).show(ui, |ui| {
                        ui.set_width(420.0);
                        // L'intestazione dice chiaramente che il messaggio viene dalla pagina.
                        ui.label(RichText::new(trf("{host} dice", &[("host", &host)])).color(p.muted).size(12.0));
                        ui.add_space(8.0);
                        egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                            ui.label(RichText::new(&message).color(p.text).size(14.0));
                        });
                        if is_prompt && let Some(buffer) = b.prompt_buffers.get_mut(&control_id) {
                            ui.add_space(12.0);
                            ui.add(egui::TextEdit::singleline(buffer).desired_width(f32::INFINITY));
                        }
                        ui.add_space(16.0);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if small_button(ui, p, "OK", true).clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                actions.push(ControlAction::Confirm(index));
                            }
                            if !is_alert && (small_button(ui, p, tr("Annulla"), false).clicked() || escape) {
                                actions.push(ControlAction::Dismiss(index));
                            }
                        });
                    });
                });
            },
            EmbedderControl::Tooltip(tip) => {
                if !b.modal && pointer != Pos2::ZERO {
                    egui::Area::new(Id::new("page-tooltip")).order(egui::Order::Tooltip).fixed_pos(pointer + vec2(12.0, 18.0)).interactable(false).show(ui.ctx(), |ui| {
                        Frame::NONE.fill(p.raised).stroke(Stroke::new(1.0_f32, p.hairline)).corner_radius(6).inner_margin(Margin::symmetric(8, 4)).show(ui, |ui| {
                            ui.set_max_width(360.0);
                            ui.label(RichText::new(&tip.text).color(p.text).size(12.0));
                        });
                    });
                }
            },
            _ => {},
        }
    }

    // Le azioni consumano i controlli: si applicano dal fondo per non spostare gli indici.
    actions.sort_by_key(|a| std::cmp::Reverse(match a {
        ControlAction::Select(i, _) | ControlAction::Dismiss(i) | ControlAction::Menu(i, _) |
        ControlAction::MenuCustom(i, _, _) | ControlAction::Confirm(i) => *i,
    }));
    let mut done = std::collections::HashSet::new();
    for action in actions {
        let index = match &action {
            ControlAction::Select(i, _) | ControlAction::Dismiss(i) | ControlAction::Menu(i, _) |
            ControlAction::MenuCustom(i, _, _) | ControlAction::Confirm(i) => *i,
        };
        if !done.insert(index) || index >= b.controls.len() {
            continue;
        }
        let (_, control) = b.controls.remove(index);
        let control_id = format!("{:?}", control.id());
        match (action, control) {
            (ControlAction::Select(_, id), EmbedderControl::SelectElement(mut s)) => {
                s.select(vec![id]);
                s.submit();
            },
            (ControlAction::Menu(_, a), EmbedderControl::ContextMenu(m)) => m.select(a),
            (ControlAction::MenuCustom(_, _, Some(url)), EmbedderControl::ContextMenu(m)) => {
                m.dismiss();
                b.new_tab(Some(url));
            },
            (ControlAction::Confirm(_), EmbedderControl::SimpleDialog(d)) => {
                let value = b.prompt_buffers.remove(&control_id);
                match d {
                    SimpleDialog::Prompt(mut pd) => {
                        if let Some(v) = value {
                            pd.set_current_value(&v);
                        }
                        pd.confirm();
                    },
                    other => other.confirm(),
                }
            },
            (ControlAction::Dismiss(_), EmbedderControl::SimpleDialog(d)) => {
                b.prompt_buffers.remove(&control_id);
                d.dismiss();
            },
            (ControlAction::Dismiss(_), EmbedderControl::ContextMenu(m)) => m.dismiss(),
            (_, other) => drop(other),
        }
    }
}

fn italian_menu_label(action: ContextMenuAction, fallback: &str) -> String {
    match action {
        ContextMenuAction::GoBack => tr("Indietro"),
        ContextMenuAction::GoForward => tr("Avanti"),
        ContextMenuAction::Reload => tr("Ricarica"),
        ContextMenuAction::CopyLink => tr("Copia indirizzo del link"),
        ContextMenuAction::OpenLinkInNewWebView => tr("Apri link in una nuova scheda"),
        ContextMenuAction::CopyImageLink => tr("Copia indirizzo dell'immagine"),
        ContextMenuAction::OpenImageInNewView => tr("Apri immagine in una nuova scheda"),
        ContextMenuAction::Cut => tr("Taglia"),
        ContextMenuAction::Copy => tr("Copia"),
        ContextMenuAction::Paste => tr("Incolla"),
        ContextMenuAction::SelectAll => tr("Seleziona tutto"),
        #[allow(unreachable_patterns)]
        _ => return fallback.to_owned(),
    }
    .to_owned()
}

pub(crate) fn dim(ui: &Ui, rect: Rect) {
    ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Middle, Id::new("dim"))).rect_filled(rect, 0, Color32::from_black_alpha(140));
}

