//! Palette, tipografia e icone dell'interfaccia di Renvo.
//!
//! Superfici grafite neutre, un solo accento preso dal logo, Inter per l'interfaccia e
//! JetBrains Mono per i contatori. Le icone sono il set lucide caricato come font.

use crate::i18n::tr;
use std::sync::Arc;

use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId, RichText};
use serde::{Deserialize, Serialize};

/// Temi dell'app. Ogni tema è una rampa neutra diversa: le superfici restano grigie e il
/// colore lo porta solo l'accento.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    /// Segue il tema di Windows: Grafite o Carta.
    #[default]
    System,
    /// Grafite: grigio scuro neutro.
    Dark,
    /// Carta: chiaro neutro.
    Light,
    /// Inchiostro: scuro con una punta di blu notte.
    Ink,
    /// Nero: per schermi OLED, superfici quasi nere.
    Black,
    /// Ardesia: scuro più morbido, grigio medio.
    Slate,
    /// Sabbia: chiaro caldo, come carta non sbiancata.
    Sand,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 7] = [
        ThemeMode::System,
        ThemeMode::Dark,
        ThemeMode::Light,
        ThemeMode::Ink,
        ThemeMode::Black,
        ThemeMode::Slate,
        ThemeMode::Sand,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::System => tr("Automatico"),
            ThemeMode::Dark => tr("Grafite"),
            ThemeMode::Light => tr("Carta"),
            ThemeMode::Ink => tr("Inchiostro"),
            ThemeMode::Black => tr("Nero"),
            ThemeMode::Slate => tr("Ardesia"),
            ThemeMode::Sand => tr("Sabbia"),
        }
    }

    pub fn resolve(self, system_dark: bool) -> ThemeMode {
        match self {
            ThemeMode::System if system_dark => ThemeMode::Dark,
            ThemeMode::System => ThemeMode::Light,
            other => other,
        }
    }

    pub fn is_dark(self) -> bool {
        !matches!(self, ThemeMode::Light | ThemeMode::Sand)
    }
}

/// Colore d'accento: uno qualsiasi, scelto dai campioni o dalla ruota dei colori.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Accent(pub [u8; 3]);

impl Default for Accent {
    fn default() -> Self {
        Accent::SKY
    }
}

impl Accent {
    pub const SKY: Accent = Accent([0x6c, 0xc4, 0xee]);

    /// Campioni pronti: l'azzurro e il viola del logo, poi toni dello stesso peso.
    pub const PRESETS: [(Accent, &'static str); 10] = [
        (Accent([0x6c, 0xc4, 0xee]), "Cielo"),
        (Accent([0xa9, 0x95, 0xf2]), "Lavanda"),
        (Accent([0xef, 0x9a, 0xd0]), "Rosa"),
        (Accent([0xf2, 0x8b, 0x82]), "Corallo"),
        (Accent([0xf0, 0xb4, 0x5a]), "Ambra"),
        (Accent([0xd8, 0xd0, 0x6c]), "Lime"),
        (Accent([0x7f, 0xd1, 0x9b]), "Salvia"),
        (Accent([0x5c, 0xd0, 0xc0]), "Menta"),
        (Accent([0x8a, 0xa4, 0xf6]), "Pervinca"),
        (Accent([0xc8, 0xc8, 0xcc]), "Argento"),
    ];

    pub fn name(self) -> String {
        Accent::PRESETS
            .iter()
            .find(|(a, _)| *a == self)
            .map(|(_, n)| crate::i18n::tr(n).to_owned())
            .unwrap_or_else(|| self.hex())
    }

    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.0[0], self.0[1], self.0[2])
    }

    pub fn from_hex(text: &str) -> Option<Accent> {
        let t = text.trim().trim_start_matches('#');
        if t.len() != 6 {
            return None;
        }
        let v = u32::from_str_radix(t, 16).ok()?;
        Some(Accent([(v >> 16) as u8, (v >> 8) as u8, v as u8]))
    }

    pub fn raw(self) -> Color32 {
        Color32::from_rgb(self.0[0], self.0[1], self.0[2])
    }

    /// Accento adattato al tema: su sfondi chiari si scurisce finché il contrasto col bianco
    /// arriva a 4,5:1, così resta leggibile anche come testo.
    pub fn color(self, mode: ThemeMode) -> Color32 {
        let c = self.raw();
        if mode.resolve(true).is_dark() {
            return c;
        }
        let (h, s, mut v) = rgb_to_hsv(c);
        let mut out = c;
        for _ in 0..40 {
            if contrast(out, Color32::WHITE) >= 4.5 {
                break;
            }
            v *= 0.94;
            out = hsv_to_rgb(h, (s * 1.04).min(1.0), v);
        }
        out
    }
}

/// Luminanza relativa (WCAG).
pub fn luminance(c: Color32) -> f32 {
    let f = |x: u8| {
        let x = x as f32 / 255.0;
        if x <= 0.03928 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
}

pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Tinta in gradi 0..360, saturazione e valore 0..1.
pub fn rgb_to_hsv(c: Color32) -> (f32, f32, f32) {
    let (r, g, b) = (c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let s = if max == 0.0 { 0.0 } else { d / max };
    (h, s, max)
}

pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> Color32 {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let to = |x: f32| ((x + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(to(r), to(g), to(b))
}

/// Ruoli di colore. Tutte le superfici vengono da una sola rampa neutra.
#[derive(Clone, Copy)]
pub struct Palette {
    pub mode: ThemeMode,
    pub deep: Color32,
    pub bg: Color32,
    pub card: Color32,
    pub raised: Color32,
    pub hover: Color32,
    pub hairline: Color32,
    pub text: Color32,
    pub text2: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub positive: Color32,
    pub negative: Color32,
}

fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

impl Palette {
    pub fn new(mode: ThemeMode, accent: Accent) -> Self {
        let mode = mode.resolve(true);
        // deep, bg, card, raised, hover, text, text2, muted
        let ramp: [u32; 8] = match mode {
            ThemeMode::Ink => [0x0b0d12, 0x10131a, 0x151921, 0x1e232d, 0x191d26, 0xe8ebf1, 0x9da3b0, 0x7d8494],
            ThemeMode::Black => [0x000000, 0x060606, 0x0e0e0f, 0x1a1a1b, 0x141415, 0xeeeeee, 0xa0a0a5, 0x7c7c82],
            ThemeMode::Slate => [0x1f2022, 0x26272a, 0x2c2d30, 0x37383c, 0x323336, 0xf0f0f1, 0xb1b2b7, 0x8f9096],
            ThemeMode::Sand => [0xece7df, 0xf6f2ec, 0xfdfbf7, 0xefe9e0, 0xebe5dc, 0x231f1a, 0x5a5249, 0x7a7167],
            ThemeMode::Light => [0xeeeeef, 0xfafafa, 0xffffff, 0xf4f4f5, 0xf0f0f1, 0x171717, 0x525252, 0x737373],
            _ => [0x0f0f10, 0x141415, 0x19191b, 0x232325, 0x1d1d1f, 0xededed, 0xa1a1a6, 0x85858b],
        };
        let dark = mode.is_dark();
        let text = rgb(ramp[5]);
        let accent_color = accent.color(mode);
        // testo sull'accento: il più leggibile fra il nero della rampa e il bianco
        let ink = if dark { rgb(ramp[0]) } else { rgb(0x111111) };
        let on_accent = if contrast(accent_color, ink) >= contrast(accent_color, Color32::WHITE) { ink } else { Color32::WHITE };
        Palette {
            mode,
            deep: rgb(ramp[0]),
            bg: rgb(ramp[1]),
            card: rgb(ramp[2]),
            raised: rgb(ramp[3]),
            hover: rgb(ramp[4]),
            hairline: Color32::from_rgba_unmultiplied(text.r(), text.g(), text.b(), 20),
            text,
            text2: rgb(ramp[6]),
            muted: rgb(ramp[7]),
            accent: accent_color,
            on_accent,
            positive: if dark { rgb(0x4cc38a) } else { rgb(0x16a34a) },
            negative: if dark { rgb(0xe5484d) } else { rgb(0xdc2626) },
        }
    }

    /// Applica la palette agli stili predefiniti di egui (campi di testo, menu, finestre).
    pub fn apply(&self, ctx: &egui::Context) {
        crate::internal::set_palette(self);
        let mut visuals = if self.mode.is_dark() { egui::Visuals::dark() } else { egui::Visuals::light() };
        visuals.panel_fill = self.bg;
        visuals.window_fill = self.card;
        visuals.extreme_bg_color = self.raised;
        visuals.faint_bg_color = self.card;
        visuals.window_stroke = egui::Stroke::new(1.0_f32, self.hairline);
        visuals.window_corner_radius = egui::CornerRadius::same(14);
        visuals.menu_corner_radius = egui::CornerRadius::same(12);
        visuals.window_shadow = egui::Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(if self.mode.is_dark() { 90 } else { 16 }),
        };
        visuals.popup_shadow = visuals.window_shadow;
        visuals.selection.bg_fill = self.accent.gamma_multiply(0.35);
        visuals.selection.stroke = egui::Stroke::new(1.0_f32, self.accent);
        visuals.hyperlink_color = self.accent;
        visuals.text_cursor.stroke = egui::Stroke::new(1.5_f32, self.text);
        visuals.override_text_color = Some(self.text);

        let radius = egui::CornerRadius::same(8);
        for w in [
            &mut visuals.widgets.noninteractive,
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
            &mut visuals.widgets.open,
        ] {
            w.corner_radius = radius;
            w.expansion = 0.0;
        }
        visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, self.hairline);
        visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, self.text2);
        visuals.widgets.inactive.bg_fill = self.raised;
        visuals.widgets.inactive.weak_bg_fill = self.raised;
        visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, self.hairline);
        visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, self.text);
        visuals.widgets.hovered.bg_fill = self.hover;
        visuals.widgets.hovered.weak_bg_fill = self.hover;
        visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, self.hairline);
        visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, self.text);
        visuals.widgets.active.bg_fill = self.raised;
        visuals.widgets.active.weak_bg_fill = self.raised;
        visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, self.accent);
        visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, self.text);
        ctx.set_visuals(visuals);

        ctx.global_style_mut(|style| {
            style.spacing.item_spacing = egui::vec2(8.0, 8.0);
            style.spacing.button_padding = egui::vec2(12.0, 6.0);
            style.spacing.interact_size.y = 32.0;
            style.spacing.menu_margin = egui::Margin::same(8);
            style.interaction.selectable_labels = false;
            style.text_styles = [
                (egui::TextStyle::Small, FontId::new(12.0, FontFamily::Proportional)),
                (egui::TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
                (egui::TextStyle::Button, FontId::new(14.0, FontFamily::Proportional)),
                (egui::TextStyle::Heading, FontId::new(20.0, medium())),
                (egui::TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
            ]
            .into();
        });
    }
}

pub fn medium() -> FontFamily {
    FontFamily::Name("medium".into())
}

pub fn icons() -> FontFamily {
    FontFamily::Name("icons".into())
}

/// Icona lucide come testo, 16px, nel colore del ruolo indicato.
pub fn icon(glyph: char, color: Color32) -> RichText {
    RichText::new(glyph.to_string())
        .family(icons())
        .size(16.0)
        .color(color)
}

/// Codici del font lucide.
pub mod ic {
    pub const BACK: char = '\u{e048}';
    pub const FORWARD: char = '\u{e049}';
    pub const RELOAD: char = '\u{e149}';
    pub const CLOSE: char = '\u{e1b2}';
    pub const PLUS: char = '\u{e13d}';
    pub const SHIELD: char = '\u{e158}';
    pub const SHIELD_CHECK: char = '\u{e1ff}';
    pub const SHIELD_OFF: char = '\u{e15a}';
    pub const LOCK: char = '\u{e10b}';
    pub const LOCK_OPEN: char = '\u{e10c}';
    pub const SEARCH: char = '\u{e151}';
    pub const SETTINGS: char = '\u{e154}';
    pub const MENU: char = '\u{e0b7}';
    pub const HOME: char = '\u{e0f5}';
    pub const PRIVATE: char = '\u{e0bb}';
    pub const TRASH: char = '\u{e18e}';
    pub const WINDOW: char = '\u{e426}';
    pub const BAN: char = '\u{e051}';
    pub const GLOBE: char = '\u{e0e8}';
    pub const ALERT: char = '\u{e193}';
    pub const COPY: char = '\u{e09e}';
    pub const EXTERNAL: char = '\u{e0b9}';
    pub const MINIMIZE: char = '\u{e11c}';
    pub const MAXIMIZE: char = '\u{e167}';
    pub const RESTORE: char = '\u{e09e}';
    pub const HISTORY: char = '\u{e1f5}';
    pub const ARROW_UP_RIGHT: char = '\u{e04d}';
    pub const PIPETTE: char = '\u{e13b}';
    pub const RESET: char = '\u{e148}';
    pub const PALETTE: char = '\u{e1dd}';
    pub const TAB: char = '\u{e426}';
}

const INTER_REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
const INTER_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Inter-Medium.ttf");
const MONO: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf");
const LUCIDE: &[u8] = include_bytes!("../assets/fonts/lucide.ttf");

/// Inter per l'interfaccia, con i font di sistema come riserva per i titoli delle pagine
/// in alfabeti che Inter (sottoinsieme latino) non copre.
pub fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, data: FontData| {
        fonts.font_data.insert(name.to_owned(), Arc::new(data));
    };
    add("inter", FontData::from_static(INTER_REGULAR));
    add("inter-medium", FontData::from_static(INTER_MEDIUM));
    add("mono", FontData::from_static(MONO));
    add("lucide", FontData::from_static(LUCIDE));

    let mut fallbacks = Vec::new();
    #[cfg(target_os = "windows")]
    for (path, name) in [
        (r"C:\Windows\Fonts\segoeui.ttf", "segoe"),
        (r"C:\Windows\Fonts\msyh.ttc", "yahei"),
        (r"C:\Windows\Fonts\malgun.ttf", "malgun"),
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.to_owned(), Arc::new(FontData::from_owned(bytes)));
            fallbacks.push(name.to_owned());
        }
    }

    let defaults = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    let mut proportional = vec!["inter".to_owned()];
    proportional.extend(fallbacks.iter().cloned());
    proportional.extend(defaults.iter().cloned());

    let mut medium_family = vec!["inter-medium".to_owned()];
    medium_family.extend(proportional.iter().skip(1).cloned());

    let mut mono = vec!["mono".to_owned()];
    mono.extend(proportional.iter().cloned());

    fonts.families.insert(FontFamily::Proportional, proportional);
    fonts.families.insert(medium(), medium_family);
    fonts.families.insert(FontFamily::Monospace, mono);
    fonts.families.insert(icons(), vec!["lucide".to_owned()]);
    fonts
}
