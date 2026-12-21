//! Pagine interne di Renvo, servite dal protocollo `renvo://` (come `about:` in Firefox).
//!
//! Ogni pagina ha un nome per lingua e tutti funzionano con qualsiasi lingua dell'interfaccia:
//! `renvo://novita` e `renvo://whats-new` aprono la stessa pagina, scritta nella lingua scelta.

use std::future::Future;
use std::pin::Pin;
use std::sync::{LazyLock, Mutex};

use http::HeaderValue;
use servo::protocol_handler::{
    DoneChannel, FetchContext, HttpStatus, ProtocolHandler, Request, ResourceFetchTiming, Response, ResponseBody,
};

use crate::i18n::{tr, trf, Lang};
use crate::theme::Palette;

pub const SCHEME: &str = "renvo";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    WhatsNew,
    Certificate,
    Pdf,
}

impl Page {
    /// Nomi della pagina, uno per lingua, nell'ordine di `Lang::ALL`.
    fn names(self) -> &'static [&'static str] {
        match self {
            Page::WhatsNew => &["novita", "whats-new"],
            Page::Certificate => &["certificato", "certificate"],
            Page::Pdf => &["pdf", "pdf"],
        }
    }

    fn from_name(name: &str) -> Option<Page> {
        let name = name.trim_end_matches('/').to_ascii_lowercase();
        [Page::WhatsNew, Page::Certificate, Page::Pdf].into_iter().find(|p| p.names().contains(&name.as_str()))
    }

    /// Indirizzo nella lingua dell'interfaccia.
    pub fn url(self) -> String {
        let i = Lang::ALL.iter().position(|l| *l == crate::i18n::current()).unwrap_or(0);
        let names = self.names();
        format!("{SCHEME}://{}", names.get(i).unwrap_or(&names[0]))
    }
}

/// Colori dell'interfaccia, così le pagine interne hanno lo stesso aspetto di Renvo.
#[derive(Clone)]
struct Colors {
    dark: bool,
    bg: String,
    card: String,
    raised: String,
    hairline: String,
    text: String,
    text2: String,
    muted: String,
    accent: String,
    positive: String,
    negative: String,
}

static COLORS: Mutex<Option<Colors>> = Mutex::new(None);

fn css(c: egui::Color32) -> String {
    if c.a() == 255 {
        format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
    } else {
        let u = c.to_srgba_unmultiplied();
        format!("rgba({},{},{},{:.3})", u[0], u[1], u[2], u[3] as f32 / 255.0)
    }
}

pub fn set_palette(p: &Palette) {
    let colors = Colors {
        dark: p.mode.is_dark(),
        bg: css(p.bg),
        card: css(p.card),
        raised: css(p.raised),
        hairline: css(p.hairline),
        text: css(p.text),
        text2: css(p.text2),
        muted: css(p.muted),
        accent: css(p.accent),
        positive: css(p.positive),
        negative: css(p.negative),
    };
    if let Ok(mut slot) = COLORS.lock() {
        *slot = Some(colors);
    }
}

#[derive(serde::Deserialize)]
struct Version {
    version: String,
    date: String,
    title: Localized,
    items: Vec<Item>,
}

#[derive(serde::Deserialize)]
struct Localized {
    it: String,
    en: String,
}

impl Localized {
    fn get(&self) -> &str {
        match crate::i18n::current() {
            Lang::It => &self.it,
            Lang::En => &self.en,
        }
    }
}

#[derive(serde::Deserialize)]
struct Item {
    kind: String,
    #[serde(flatten)]
    text: Localized,
}

static CHANGELOG: LazyLock<Vec<Version>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../assets/changelog.json")).expect("assets/changelog.json non valido"));

const LOGO: &[u8] = include_bytes!("../assets/icon-256.png");
const PDFJS: &[u8] = include_bytes!("../assets/pdfjs/pdf.min.js");
const PDFJS_WORKER: &[u8] = include_bytes!("../assets/pdfjs/pdf.worker.min.js");

/// Chiave casuale di questa sessione: solo gli indirizzi creati da Renvo la conoscono, così
/// una pagina web non può usare renvo://pdf per leggere i file del computer.
static PDF_KEY: LazyLock<String> = LazyLock::new(|| {
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::new();
    for i in 0..2u64 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(i);
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        h.write_u32(std::process::id());
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
});

/// Indirizzo del lettore PDF per un file del computer.
pub fn pdf_url(path: &std::path::Path) -> Option<url::Url> {
    let mut url = url::Url::parse(&format!("{SCHEME}://pdf")).ok()?;
    url.query_pairs_mut()
        .append_pair("k", &PDF_KEY)
        .append_pair("f", &path.to_string_lossy());
    Some(url)
}

pub struct RenvoProtocol;

impl ProtocolHandler for RenvoProtocol {
    fn load(
        &self,
        request: &mut Request,
        _done_chan: &mut DoneChannel,
        _context: &FetchContext,
    ) -> Pin<Box<dyn Future<Output = Response> + Send>> {
        let url = request.current_url();
        let parsed = url.as_url().clone();
        let timing = request.timing_type();
        let respond = move |body: Vec<u8>, mime: &'static str| {
            let mut response = Response::new(url, ResourceFetchTiming::new(timing));
            *response.body.lock() = ResponseBody::Done(body);
            response.headers.insert(http::header::CONTENT_TYPE, HeaderValue::from_static(mime));
            response.status = HttpStatus::default();
            response
        };
        if parsed.path() == "/logo.png" {
            return Box::pin(std::future::ready(respond(LOGO.to_vec(), "image/png")));
        }
        if parsed.host_str() == Some("pdf") {
            match parsed.path() {
                "/pdf.min.js" => return Box::pin(std::future::ready(respond(PDFJS.to_vec(), "text/javascript"))),
                "/pdf.worker.min.js" => {
                    return Box::pin(std::future::ready(respond(PDFJS_WORKER.to_vec(), "text/javascript")));
                },
                _ => {},
            }
        }
        let html = "text/html; charset=utf-8";
        let name = parsed.host_str().unwrap_or_else(|| parsed.path().trim_start_matches('/')).to_owned();
        let param = |keys: &[&str]| parsed.query_pairs().find(|(k, _)| keys.contains(&k.as_ref())).map(|(_, v)| v.into_owned());
        match Page::from_name(&name) {
            Some(Page::WhatsNew) => {
                let from = param(&["da", "from"])
                    // solo un numero di versione: il parametro arriva dall'indirizzo, cioè da chiunque
                    .filter(|v| !v.is_empty() && v.len() <= 16 && v.chars().all(|c| c.is_ascii_digit() || c == '.'));
                Box::pin(std::future::ready(respond(whats_new(from.as_deref()).into_bytes(), html)))
            },
            Some(Page::Certificate) => {
                let host = param(&["host"]).filter(|h| crate::cert::valid_host(h));
                let port = param(&["port"]).and_then(|p| p.parse::<u16>().ok()).unwrap_or(443);
                let Some(host) = host else {
                    return Box::pin(std::future::ready(respond(certificate_page(None, "").into_bytes(), html)));
                };
                // La connessione al sito avviene in un thread a parte: la rete di Servo non aspetta.
                let (tx, rx) = tokio::sync::oneshot::channel();
                let h = host.clone();
                let _ = std::thread::Builder::new().name("renvo-cert".into()).spawn(move || {
                    let _ = tx.send(crate::cert::fetch(&h, port));
                });
                Box::pin(async move {
                    let report = rx.await.unwrap_or_else(|_| Err(tr("Lettura del certificato interrotta").to_owned()));
                    respond(certificate_page(Some(report), &host).into_bytes(), html)
                })
            },
            Some(Page::Pdf) => {
                let key_ok = param(&["k"]).is_some_and(|k| k == *PDF_KEY);
                let file = param(&["f"]).filter(|f| f.to_ascii_lowercase().ends_with(".pdf"));
                let (true, Some(file)) = (key_ok, file) else {
                    return Box::pin(std::future::ready(respond(not_found(&name).into_bytes(), html)));
                };
                if parsed.path() == "/dati" {
                    let (tx, rx) = tokio::sync::oneshot::channel();
                    let f = file.clone();
                    let _ = std::thread::Builder::new().name("renvo-pdf".into()).spawn(move || {
                        let _ = tx.send(std::fs::read(&f));
                    });
                    return Box::pin(async move {
                        let data = rx.await.ok().and_then(|r| r.ok()).unwrap_or_default();
                        respond(data, "application/pdf")
                    });
                }
                Box::pin(std::future::ready(respond(pdf_page(&file, &parsed).into_bytes(), html)))
            },
            None => Box::pin(std::future::ready(respond(not_found(&name).into_bytes(), html))),
        }
    }

    fn is_secure(&self) -> bool {
        true
    }

    /// Il lettore PDF legge il file con fetch() dalla stessa origine renvo://. Le pagine web
    /// restano fuori: sarebbero richieste da un'altra origine, senza intestazioni CORS, e
    /// comunque senza la chiave della sessione.
    fn is_fetchable(&self) -> bool {
        true
    }
}

/// Lettore PDF: pdf.js (lo stesso di Firefox) disegna le pagine una sotto l'altra.
fn pdf_page(file: &str, url: &url::Url) -> String {
    let name = std::path::Path::new(file).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut data = url.clone();
    data.set_path("/dati");
    let error = tr("Impossibile aprire il PDF");
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title>\
         <style>html,body{{margin:0;background:#2a2a2e;color:#ddd;font:14px system-ui,sans-serif}}\
         #bar{{position:sticky;top:0;z-index:1;display:flex;gap:12px;align-items:center;padding:8px 16px;background:#1c1c1f;border-bottom:1px solid rgba(255,255,255,.08)}}\
         #bar span{{flex:1;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}}\
         #bar button{{background:#333338;color:#ddd;border:1px solid rgba(255,255,255,.1);border-radius:8px;padding:4px 10px;font:inherit;cursor:pointer}}\
         #pages{{display:flex;flex-direction:column;align-items:center;gap:12px;padding:16px}}\
         canvas{{background:#fff;box-shadow:0 1px 4px rgba(0,0,0,.4)}}#msg{{padding:24px}}</style>\
         <script src=\"renvo://pdf/pdf.min.js\"></script></head><body>\
         <div id=\"bar\"><span>{title}</span><b id=\"n\"></b><button id=\"out\">−</button><button id=\"in\">+</button></div>\
         <div id=\"msg\"></div><div id=\"pages\"></div><script>\
         var DATA={data},scale=1.4,doc=null;window.__st='start';\
         pdfjsLib.GlobalWorkerOptions.workerSrc='renvo://pdf/pdf.worker.min.js';\
         function draw(){{var box=document.getElementById('pages');box.textContent='';var chain=Promise.resolve();\
         for(let i=1;i<=doc.numPages;i++)chain=chain.then(function(){{return doc.getPage(i).then(function(p){{\
         var r=window.devicePixelRatio||1,vp=p.getViewport({{scale:scale*r}}),c=document.createElement('canvas');\
         c.width=vp.width;c.height=vp.height;c.style.width=(vp.width/r)+'px';c.style.height=(vp.height/r)+'px';box.appendChild(c);\
         return p.render({{canvasContext:c.getContext('2d'),viewport:vp}}).promise}})}});\
         return chain.then(function(){{window.__st='done '+doc.numPages}})}}\
         fetch(DATA).then(function(r){{return r.arrayBuffer()}}).then(function(b){{return pdfjsLib.getDocument({{data:new Uint8Array(b)}}).promise}})\
         .then(function(d){{doc=d;document.getElementById('n').textContent=d.numPages+' pag.';return draw()}})\
         .catch(function(e){{window.__st='ERR '+e;document.getElementById('msg').textContent={error}+': '+e}});\
         document.getElementById('in').onclick=function(){{scale=Math.min(4,scale*1.2);if(doc)draw()}};\
         document.getElementById('out').onclick=function(){{scale=Math.max(.4,scale/1.2);if(doc)draw()}};\
         </script></body></html>",
        title = esc(&name),
        data = serde_json::to_string(data.as_str()).unwrap_or_default(),
        error = serde_json::to_string(error).unwrap_or_default(),
    )
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn fmt_date(iso: &str) -> String {
    let mut parts = iso.split('-').map(|p| p.parse::<usize>().unwrap_or(0));
    let (y, m, d) = (parts.next().unwrap_or(0), parts.next().unwrap_or(1), parts.next().unwrap_or(1));
    let m = m.clamp(1, 12) - 1;
    match crate::i18n::current() {
        Lang::It => format!("{d} {} {y}", crate::ui::MESI[m]),
        Lang::En => format!("{} {d}, {y}", crate::ui::MONTHS_EN[m]),
    }
}

fn kind_label(kind: &str) -> (&'static str, &'static str) {
    match kind {
        "fix" => (tr("Corretto"), "fix"),
        "better" => (tr("Migliorato"), "better"),
        _ => (tr("Nuovo"), "new"),
    }
}

fn items_html(v: &Version) -> String {
    let mut out = String::from("<ul class=\"items\">");
    for item in &v.items {
        let (label, class) = kind_label(&item.kind);
        out.push_str(&format!(
            "<li><span class=\"kind {class}\"><i></i>{}</span><span class=\"text\">{}</span></li>",
            esc(label),
            esc(item.text.get())
        ));
    }
    out.push_str("</ul>");
    out
}

fn style() -> String {
    let c = COLORS.lock().ok().and_then(|c| c.clone()).unwrap_or(Colors {
        dark: true,
        bg: "#161617".into(),
        card: "#1e1e20".into(),
        raised: "#27272a".into(),
        hairline: "rgba(255,255,255,0.08)".into(),
        text: "#ededee".into(),
        text2: "#b4b4b8".into(),
        muted: "#86868c".into(),
        accent: "#5ec2f0".into(),
        positive: "#6cc58c".into(),
        negative: "#ef7b7b".into(),
    });
    format!(
        r#"
:root {{ color-scheme: {scheme}; }}
* {{ box-sizing: border-box; }}
html, body {{ margin: 0; background: {bg}; color: {text}; }}
body {{ font-family: "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif; font-size: 15px; line-height: 1.55; }}
main {{ max-width: 760px; margin: 0 auto; padding: 64px 32px 80px; }}
.mono {{ font-family: "Cascadia Mono", Consolas, monospace; }}
header {{ display: flex; align-items: center; gap: 24px; }}
header img {{ width: 72px; height: 72px; flex: none; }}
.eyebrow {{ color: {muted}; font-size: 13px; margin: 0 0 4px; }}
h1 {{ font-size: 40px; line-height: 1.15; font-weight: 500; margin: 0; letter-spacing: -0.5px; }}
.subtitle {{ color: {text2}; font-size: 18px; margin: 8px 0 0; }}
.meta {{ color: {muted}; font-size: 12px; margin: 32px 0 12px; display: flex; gap: 8px; flex-wrap: wrap; }}
.tag {{ color: {accent}; border: 1px solid {hairline}; background: {raised}; border-radius: 6px; padding: 0 8px; }}
.card {{ background: {card}; border: 1px solid {hairline}; border-radius: 16px; padding: 12px 24px; }}
.items {{ list-style: none; margin: 0; padding: 0; }}
.items li {{ display: flex; gap: 16px; padding: 12px 0; border-top: 1px solid {hairline}; }}
.items li:first-child {{ border-top: 0; }}
.kind {{ flex: none; width: 112px; color: {muted}; font-size: 13px; display: flex; align-items: center; gap: 8px; height: 23px; }}
.kind i {{ width: 6px; height: 6px; border-radius: 3px; background: {muted}; display: inline-block; }}
.kind.new i {{ background: {accent}; }}
.kind.fix i {{ background: {positive}; }}
.text {{ color: {text}; }}
h2 {{ font-size: 13px; font-weight: 500; color: {muted}; margin: 64px 0 8px; }}
.version {{ display: flex; gap: 32px; padding: 32px 0; border-top: 1px solid {hairline}; }}
.version .side {{ flex: none; width: 136px; }}
.version .num {{ font-size: 15px; color: {text}; }}
.version .date {{ font-size: 12px; color: {muted}; margin-top: 4px; }}
.version .side .tag {{ display: inline-block; margin-top: 8px; font-size: 12px; }}
.version .body {{ flex: 1; min-width: 0; }}
.version h3 {{ font-size: 17px; font-weight: 500; margin: 0 0 4px; }}
.version .items li {{ padding: 8px 0; border-top: 0; }}
.version .items .text {{ color: {text2}; }}
footer {{ margin-top: 48px; padding-top: 24px; border-top: 1px solid {hairline}; color: {muted}; font-size: 13px; display: flex; justify-content: space-between; gap: 16px; flex-wrap: wrap; }}
.cert-title {{ font-size: 32px; word-break: break-all; }}
.status {{ display: flex; align-items: center; gap: 8px; margin-top: 24px; color: {text}; }}
.status i {{ width: 8px; height: 8px; border-radius: 4px; background: {positive}; flex: none; }}
.status.bad i {{ background: {negative}; }}
.status.bad {{ color: {negative}; }}
.status + .meta {{ margin-top: 8px; margin-bottom: 24px; }}
.cert {{ margin-top: 16px; padding: 20px 24px; }}
.cert .role {{ color: {muted}; font-size: 12px; margin: 0; }}
.cert h3 {{ font-size: 17px; font-weight: 500; margin: 4px 0 12px; word-break: break-all; }}
.row {{ display: flex; align-items: baseline; gap: 16px; padding: 8px 0; border-top: 1px solid {hairline}; }}
.row .k {{ flex: none; width: 168px; color: {muted}; font-size: 13px; }}
.row .v {{ flex: 1; min-width: 0; color: {text}; }}
.row .v.small {{ font-size: 12px; color: {text2}; line-height: 1.7; }}
.row .v.wrap {{ word-break: break-all; }}
.row .sub {{ color: {muted}; font-size: 13px; }}
.row .warn {{ color: {negative}; font-size: 13px; }}
a {{ color: {accent}; text-decoration: none; }}
a:hover {{ text-decoration: underline; }}
"#,
        scheme = if c.dark { "dark" } else { "light" },
        bg = c.bg,
        card = c.card,
        raised = c.raised,
        hairline = c.hairline,
        text = c.text,
        text2 = c.text2,
        muted = c.muted,
        accent = c.accent,
        positive = c.positive,
        negative = c.negative,
    )
}

fn page(title: &str, body: &str) -> String {
    format!(
        "<!DOCTYPE html><html lang=\"{lang}\"><head><meta charset=\"utf-8\"><title>{title}</title>\
         <link rel=\"icon\" href=\"renvo://novita/logo.png\"><style>{style}</style></head><body><main>{body}</main></body></html>",
        lang = crate::i18n::current().code(),
        title = esc(title),
        style = style(),
    )
}

/// Novità: in alto la versione in uso, sotto tutte le precedenti. Con `?da=0.3.2` (aperta dopo
/// un aggiornamento) le versioni saltate sono segnate come nuove.
fn whats_new(from: Option<&str>) -> String {
    let current = crate::update::CURRENT;
    let list = &*CHANGELOG;
    let head = list.iter().find(|v| v.version == current).or(list.first());
    let mut body = String::new();
    if let Some(v) = head {
        let mut meta = vec![format!("<span>{}</span>", esc(&fmt_date(&v.date)))];
        if let Some(from) = from.filter(|f| crate::update::is_newer(&v.version, f)) {
            meta.push(format!("<span class=\"tag\">{}</span>", esc(&trf("Aggiornato dalla {}", &[("", &from)]))));
        } else if v.version == current {
            meta.push(format!("<span class=\"tag\">{}</span>", esc(tr("Versione in uso"))));
        }
        body.push_str(&format!(
            "<header><img src=\"renvo://novita/logo.png\" alt=\"\"><div><p class=\"eyebrow\">{eyebrow}</p>\
             <h1>Renvo <span class=\"mono\">{ver}</span></h1><p class=\"subtitle\">{title}</p></div></header>\
             <div class=\"meta mono\">{meta}</div><div class=\"card\">{items}</div>",
            eyebrow = esc(tr("Novità di Renvo")),
            ver = esc(&v.version),
            title = esc(v.title.get()),
            meta = meta.join(""),
            items = items_html(v),
        ));
    }
    let older: Vec<&Version> = list.iter().filter(|v| head.is_none_or(|h| h.version != v.version)).collect();
    if !older.is_empty() {
        body.push_str(&format!("<h2>{}</h2>", esc(tr("Versioni precedenti"))));
        for v in older {
            let fresh = from.is_some_and(|f| crate::update::is_newer(&v.version, f) && !crate::update::is_newer(&v.version, current));
            let tag = if fresh { format!("<span class=\"tag mono\">{}</span>", esc(tr("Nuova per te"))) } else { String::new() };
            body.push_str(&format!(
                "<section class=\"version\"><div class=\"side\"><div class=\"num mono\">{ver}</div><div class=\"date mono\">{date}</div>{tag}</div>\
                 <div class=\"body\"><h3>{title}</h3>{items}</div></section>",
                ver = esc(&v.version),
                date = esc(&fmt_date(&v.date)),
                title = esc(v.title.get()),
                items = items_html(v),
            ));
        }
    }
    let repo = format!("https://github.com/{}/releases", crate::update::REPO);
    body.push_str(&format!(
        "<footer><span>{}</span><a href=\"{repo}\">{}</a></footer>",
        esc(tr("Renvo è open source, con licenza MPL 2.0")),
        esc(tr("Tutte le release su GitHub")),
    ));
    page(tr("Novità di Renvo"), &body)
}

fn date_only(unix: i64) -> String {
    use chrono::{Datelike, TimeZone};
    let Some(t) = chrono::Local.timestamp_opt(unix, 0).single() else { return String::new() };
    let m = t.month0() as usize;
    match crate::i18n::current() {
        Lang::It => format!("{} {} {}", t.day(), crate::ui::MESI[m], t.year()),
        Lang::En => format!("{} {}, {}", crate::ui::MONTHS_EN[m], t.day(), t.year()),
    }
}

fn row(key: &str, value: &str, class: &str) -> String {
    format!("<div class=\"row\"><div class=\"k\">{}</div><div class=\"v {class}\">{value}</div></div>", esc(key))
}

fn name_rows(label: &str, n: &crate::cert::Name) -> String {
    let mut parts = Vec::new();
    for (k, v) in [
        (tr("Nome comune"), &n.common),
        (tr("Organizzazione"), &n.org),
        (tr("Unità"), &n.unit),
        (tr("Paese"), &n.country),
    ] {
        if let Some(v) = v {
            parts.push(format!("<span class=\"sub\">{}</span> {}", esc(k), esc(v)));
        }
    }
    if parts.is_empty() {
        parts.push(esc(&n.full));
    }
    row(label, &parts.join("<br>"), "")
}

/// Certificato del sito, sul modello di about:certificate di Firefox: stato della verifica,
/// connessione e ogni certificato della catena con date, nomi, chiave e impronte.
fn certificate_page(report: Option<Result<crate::cert::Report, String>>, host: &str) -> String {
    let title = trf("Certificato di {}", &[("", &host)]);
    let mut body = format!(
        "<p class=\"eyebrow\">{}</p><h1 class=\"cert-title\">{}</h1>",
        esc(tr("Certificato del sito")),
        esc(if host.is_empty() { tr("Nessun sito indicato") } else { host }),
    );
    let report = match report {
        None => {
            body.push_str(&format!("<p class=\"subtitle\">{}</p>", esc(tr("Apri il certificato dal lucchetto nella barra degli indirizzi"))));
            return page(tr("Certificato del sito"), &body);
        },
        Some(Err(e)) => {
            body.push_str(&format!(
                "<div class=\"status bad\"><i></i><span>{}</span></div>",
                esc(&trf("Impossibile leggere il certificato: {}", &[("", &e)]))
            ));
            return page(&title, &body);
        },
        Some(Ok(r)) => r,
    };
    let (class, text) = match &report.verified {
        Ok(()) => ("ok", tr("Certificato valido e riconosciuto da Windows").to_owned()),
        Err(e) => ("bad", trf("Certificato non valido: {}", &[("", e)])),
    };
    let mut conn = vec![report.protocol.clone(), report.cipher.clone()];
    if let Some(alpn) = &report.alpn {
        conn.push(alpn.clone());
    }
    conn.retain(|c| !c.is_empty());
    body.push_str(&format!(
        "<div class=\"status {class}\"><i></i><span>{}</span></div><div class=\"meta mono\">{}</div>",
        esc(&text),
        esc(&conn.join("  ·  ")),
    ));
    let now = chrono::Local::now().timestamp();
    let last = report.chain.len().saturating_sub(1);
    for (i, c) in report.chain.iter().enumerate() {
        let role = if i == 0 {
            tr("Certificato del sito")
        } else if i == last && c.is_ca && c.subject.full == c.issuer.full {
            tr("Radice")
        } else {
            tr("Intermedio")
        };
        let days = (c.not_after - now) / 86_400;
        let expiry = if c.not_after < now {
            format!("<span class=\"warn\">{}</span>", esc(tr("Scaduto")))
        } else if c.not_before > now {
            format!("<span class=\"warn\">{}</span>", esc(tr("Non ancora valido")))
        } else {
            format!("<span class=\"sub\">{}</span>", esc(&trf("scade tra {} giorni", &[("", &days)])))
        };
        let mut rows = String::new();
        rows.push_str(&name_rows(tr("Rilasciato a"), &c.subject));
        rows.push_str(&name_rows(tr("Rilasciato da"), &c.issuer));
        rows.push_str(&row(
            tr("Validità"),
            &format!(
                "{} <br>{}",
                esc(&trf("dal {} al {}", &[("", &date_only(c.not_before)), ("", &date_only(c.not_after))])),
                expiry
            ),
            "",
        ));
        if !c.alt_names.is_empty() {
            let names: Vec<String> = c.alt_names.iter().map(|n| esc(n)).collect();
            rows.push_str(&row(tr("Nomi alternativi"), &names.join("<br>"), "mono small"));
        }
        rows.push_str(&row(tr("Chiave pubblica"), &esc(&c.key), ""));
        rows.push_str(&row(tr("Algoritmo di firma"), &esc(&c.signature), "mono small"));
        rows.push_str(&row(tr("Versione"), &c.version.to_string(), "mono small"));
        rows.push_str(&row(tr("Numero di serie"), &esc(&c.serial), "mono small wrap"));
        rows.push_str(&row("SHA-256", &esc(&c.sha256), "mono small wrap"));
        rows.push_str(&row("SHA-1", &esc(&c.sha1), "mono small wrap"));
        body.push_str(&format!(
            "<section class=\"card cert\"><p class=\"role mono\">{}</p><h3>{}</h3>{rows}</section>",
            esc(role),
            esc(c.subject.display()),
        ));
    }
    page(&title, &body)
}

fn not_found(name: &str) -> String {
    let body = format!(
        "<p class=\"eyebrow mono\">renvo://{}</p><h1>{}</h1><p class=\"subtitle\">{}</p>\
         <p class=\"meta mono\"><a href=\"{}\">{}</a></p>",
        esc(name),
        esc(tr("Pagina interna non trovata")),
        esc(tr("Questo indirizzo non corrisponde a nessuna pagina di Renvo")),
        Page::WhatsNew.url(),
        esc(tr("Novità di Renvo")),
    );
    page(tr("Pagina interna non trovata"), &body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nomi_in_tutte_le_lingue() {
        assert_eq!(Page::from_name("novita"), Some(Page::WhatsNew));
        assert_eq!(Page::from_name("whats-new"), Some(Page::WhatsNew));
        assert_eq!(Page::from_name("Whats-New/"), Some(Page::WhatsNew));
        assert_eq!(Page::from_name("certificato"), Some(Page::Certificate));
        assert_eq!(Page::from_name("certificate"), Some(Page::Certificate));
        assert_eq!(Page::from_name("boh"), None);
    }

    #[test]
    fn changelog_valido_e_aggiornato() {
        assert!(!CHANGELOG.is_empty());
        assert_eq!(CHANGELOG[0].version, crate::update::CURRENT, "manca la versione corrente in assets/changelog.json");
        for v in CHANGELOG.iter() {
            assert!(!v.items.is_empty());
            for i in &v.items {
                assert!(matches!(i.kind.as_str(), "new" | "better" | "fix"), "tipo sconosciuto: {}", i.kind);
                assert!(!i.text.it.is_empty() && !i.text.en.is_empty());
            }
        }
    }
}
