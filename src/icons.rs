//! Icone dei siti (favicon) per i riquadri della pagina iniziale e i motori di ricerca.
//!
//! Le icone non sono incluse in Renvo: arrivano dai siti stessi. Quando visiti una pagina,
//! Servo consegna la sua icona e Renvo ne salva una copia piccola nel profilo
//! (`favicons/<host>.png`). Per un sito già in cronologia senza copia, o per un motore di
//! ricerca, Renvo la chiede una volta al sito (`/favicon.ico`, poi l'icona indicata nella
//! pagina). Nelle finestre anonime non si salva niente.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

const SIZE: u32 = 64;
const MAX_BYTES: u64 = 512 * 1024;

#[derive(Default)]
struct Store {
    /// Immagini pronte da trasformare in texture (dal disco o dalla rete).
    images: HashMap<String, egui::ColorImage>,
    textures: HashMap<String, egui::TextureHandle>,
    /// Host già cercati, con o senza risultato: non si ripete la richiesta.
    tried: HashSet<String>,
    /// Host chiesti in rete per cui non c'è icona.
    missing: HashSet<String>,
}

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(Default::default);

fn dir() -> PathBuf {
    crate::settings::data_dir().join("favicons")
}

fn key(host: &str) -> String {
    host.trim_end_matches('.').to_ascii_lowercase()
}

fn file_for(host: &str) -> PathBuf {
    let safe: String = key(host).chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect();
    dir().join(format!("{safe}.png"))
}

/// Icona di `host`, se c'è. Con `fetch` la chiede al sito quando non è ancora salvata.
pub fn get(ctx: &egui::Context, host: &str, fetch: bool) -> Option<egui::TextureHandle> {
    let k = key(host);
    if k.is_empty() {
        return None;
    }
    let mut store = STORE.lock().ok()?;
    if let Some(tex) = store.textures.get(&k) {
        return Some(tex.clone());
    }
    if let Some(img) = store.images.remove(&k) {
        let tex = ctx.load_texture(format!("site-icon-{k}"), img, egui::TextureOptions::LINEAR);
        store.textures.insert(k, tex.clone());
        return Some(tex);
    }
    if store.tried.insert(k.clone()) {
        if let Some(img) = std::fs::read(file_for(&k)).ok().and_then(|b| decode(&b, None)) {
            let tex = ctx.load_texture(format!("site-icon-{k}"), img, egui::TextureOptions::LINEAR);
            store.textures.insert(k, tex.clone());
            return Some(tex);
        }
        if fetch && std::env::var_os("RENVO_NO_ICON_FETCH").is_none() {
            let ctx = ctx.clone();
            let host = k.clone();
            std::thread::spawn(move || {
                let img = download(&host);
                if let Ok(mut store) = STORE.lock() {
                    match img {
                        Some(img) => {
                            save(&host, &img);
                            store.images.insert(host, img);
                        },
                        None => {
                            store.missing.insert(host);
                        },
                    }
                }
                ctx.request_repaint();
            });
        }
    }
    None
}

/// Salva l'icona che Servo ha consegnato per una pagina di `host` (finestre normali).
pub fn remember(ctx: &egui::Context, host: &str, image: &egui::ColorImage) {
    let k = key(host);
    if k.is_empty() {
        return;
    }
    let small = shrink(image);
    save(&k, &small);
    if let Ok(mut store) = STORE.lock() {
        let tex = ctx.load_texture(format!("site-icon-{k}"), small, egui::TextureOptions::LINEAR);
        store.textures.insert(k.clone(), tex);
        store.tried.insert(k.clone());
        store.missing.remove(&k);
        store.images.remove(&k);
    }
}

/// Cancella tutte le icone salvate (con la cronologia).
pub fn forget_all() {
    let _ = std::fs::remove_dir_all(dir());
    if let Ok(mut store) = STORE.lock() {
        *store = Store::default();
    }
}

fn save(host: &str, img: &egui::ColorImage) {
    let [w, h] = img.size;
    let raw: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
    let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, raw) else { return };
    let _ = std::fs::create_dir_all(dir());
    let _ = buf.save_with_format(file_for(host), image::ImageFormat::Png);
}

fn shrink(img: &egui::ColorImage) -> egui::ColorImage {
    let [w, h] = img.size;
    if w as u32 <= SIZE && h as u32 <= SIZE {
        return img.clone();
    }
    let raw: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
    match image::RgbaImage::from_raw(w as u32, h as u32, raw) {
        Some(buf) => to_color(image::DynamicImage::ImageRgba8(buf)),
        None => img.clone(),
    }
}

fn to_color(img: image::DynamicImage) -> egui::ColorImage {
    let img = if img.width() > SIZE || img.height() > SIZE {
        img.resize(SIZE, SIZE, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw())
}

/// PNG, ICO, JPEG, GIF, BMP o SVG.
fn decode(bytes: &[u8], content_type: Option<&str>) -> Option<egui::ColorImage> {
    let looks_svg = content_type.is_some_and(|t| t.contains("svg")) ||
        bytes.iter().take(512).collect::<Vec<_>>().windows(4).any(|w| w == [&b'<', &b's', &b'v', &b'g']);
    if looks_svg {
        return decode_svg(bytes);
    }
    let img = image::load_from_memory(bytes).ok()?;
    if img.width() == 0 || img.height() == 0 {
        return None;
    }
    Some(to_color(img))
}

fn decode_svg(bytes: &[u8]) -> Option<egui::ColorImage> {
    let tree = resvg::usvg::Tree::from_data(bytes, &resvg::usvg::Options::default()).ok()?;
    let size = tree.size();
    let scale = SIZE as f32 / size.width().max(size.height()).max(1.0);
    let w = (size.width() * scale).ceil().max(1.0) as u32;
    let h = (size.height() * scale).ceil().max(1.0) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    // tiny-skia lavora con alfa premoltiplicato
    Some(egui::ColorImage::from_rgba_premultiplied([w as usize, h as usize], pixmap.data()))
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(6)))
        .user_agent("Renvo")
        .build()
        .into()
}

fn fetch(agent: &ureq::Agent, url: &str) -> Option<(Vec<u8>, Option<String>)> {
    let resp = agent.get(url).call().ok()?;
    let ctype = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).map(str::to_owned);
    let mut bytes = Vec::new();
    resp.into_body().into_reader().take(MAX_BYTES).read_to_end(&mut bytes).ok()?;
    Some((bytes, ctype))
}

fn download(host: &str) -> Option<egui::ColorImage> {
    let agent = agent();
    let base = format!("https://{host}/");
    if let Some((bytes, ctype)) = fetch(&agent, &format!("{base}favicon.ico")) &&
        !ctype.as_deref().is_some_and(|t| t.contains("html")) &&
        let Some(img) = decode(&bytes, ctype.as_deref())
    {
        return Some(img);
    }
    // Icona indicata nella pagina: <link rel="icon" href="...">
    let (page, _) = fetch(&agent, &base)?;
    let html = String::from_utf8_lossy(&page);
    let base_url = url::Url::parse(&base).ok()?;
    for href in icon_links(&html) {
        let Ok(url) = base_url.join(&href) else { continue };
        if url.scheme() != "https" {
            continue;
        }
        if let Some((bytes, ctype)) = fetch(&agent, url.as_str()) &&
            let Some(img) = decode(&bytes, ctype.as_deref())
        {
            return Some(img);
        }
    }
    None
}

/// Indirizzi delle icone nei tag <link>, prima le più grandi (apple-touch-icon, sizes).
fn icon_links(html: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let mut found: Vec<(u32, String)> = Vec::new();
    let mut at = 0;
    while let Some(start) = lower[at..].find("<link") {
        let start = at + start;
        let Some(end) = lower[start..].find('>') else { break };
        let end = start + end;
        let tag_lower = &lower[start..end];
        let tag = &html[start..end];
        at = end;
        let Some(rel) = attr(tag_lower, tag_lower, "rel") else { continue };
        if !rel.split_ascii_whitespace().any(|r| r == "icon" || r == "apple-touch-icon") {
            continue;
        }
        let Some(href) = attr(tag_lower, tag, "href") else { continue };
        let size = attr(tag_lower, tag_lower, "sizes")
            .and_then(|s| s.split('x').next().and_then(|n| n.trim().parse::<u32>().ok()))
            .unwrap_or(if rel.contains("apple") { 180 } else { 32 });
        found.push((size, href.replace("&amp;", "&")));
    }
    // la più vicina a 64 px
    found.sort_by_key(|(s, _)| (*s as i64 - 64).abs());
    found.into_iter().map(|(_, h)| h).collect()
}

fn attr(lower: &str, original: &str, name: &str) -> Option<String> {
    let mut from = 0;
    while let Some(pos) = lower[from..].find(name) {
        let pos = from + pos;
        from = pos + name.len();
        let before_ok = pos == 0 || lower.as_bytes()[pos - 1].is_ascii_whitespace();
        let rest = lower[from..].trim_start();
        if !before_ok || !rest.starts_with('=') {
            continue;
        }
        let offset = lower.len() - rest.len() + 1;
        let value_lower = lower[offset..].trim_start();
        let value_start = lower.len() - value_lower.len();
        let (quote, skip) = match value_lower.chars().next() {
            Some(q @ ('"' | '\'')) => (Some(q), 1),
            _ => (None, 0),
        };
        let body = &original[value_start + skip..];
        let len = match quote {
            Some(q) => body.find(q)?,
            None => body.find(|c: char| c.is_ascii_whitespace() || c == '>').unwrap_or(body.len()),
        };
        return Some(body[..len].to_owned());
    }
    None
}
