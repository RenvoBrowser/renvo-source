//! Protezione della privacy: blocco di tracker e pubblicità (motore `adblock` di Brave con
//! EasyList, EasyPrivacy e i filtri privacy di uBlock Origin), pulizia dei parametri di
//! tracciamento negli indirizzi, passaggio a HTTPS e statistiche per pagina.

use std::collections::{BTreeMap, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime};

use adblock::Engine;
use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use serde::{Deserialize, Serialize};
use servo::WebViewId;
use url::Url;

use crate::settings::{self, Settings};

const EASYLIST: &[u8] = include_bytes!("../assets/filters/easylist.txt.gz");
const EASYPRIVACY: &[u8] = include_bytes!("../assets/filters/easyprivacy.txt.gz");
const UBO_PRIVACY: &[u8] = include_bytes!("../assets/filters/ubo-privacy.txt.gz");
const FANBOY_SOCIAL: &[u8] = include_bytes!("../assets/filters/fanboy-social.txt.gz");
const EASYLIST_COOKIE: &[u8] = include_bytes!("../assets/filters/easylist-cookie.txt.gz");

/// Le liste, con l'indirizzo da cui aggiornarle.
const LISTS: [(&str, &[u8], &str); 5] = [
    ("fanboy-social", FANBOY_SOCIAL, "https://easylist.to/easylist/fanboy-social.txt"),
    ("easylist-cookie", EASYLIST_COOKIE, "https://secure.fanboy.co.nz/fanboy-cookiemonster.txt"),
    ("easylist", EASYLIST, "https://easylist.to/easylist/easylist.txt"),
    ("easyprivacy", EASYPRIVACY, "https://easylist.to/easylist/easyprivacy.txt"),
    (
        "ubo-privacy",
        UBO_PRIVACY,
        "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/privacy.txt",
    ),
];

const LIST_MAX_AGE: Duration = Duration::from_secs(4 * 24 * 3600);

/// Motore condiviso: costruito in un thread a parte, sostituibile a caldo.
pub type SharedEngine = Arc<RwLock<Option<Arc<Engine>>>>;

fn lists_dir() -> PathBuf {
    settings::cache_dir().join("lists")
}

fn list_text(name: &str, embedded: &[u8]) -> String {
    // Una copia scaricata più recente vince su quella inclusa nel programma.
    if let Ok(text) = std::fs::read_to_string(lists_dir().join(format!("{name}.txt"))) &&
        text.len() > 1024
    {
        return text;
    }
    let mut text = String::new();
    let _ = flate2::read::GzDecoder::new(embedded).read_to_string(&mut text);
    text
}

/// Categorie di blocco: decidono quali liste entrano nel motore.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Categories {
    pub trackers: bool,
    pub ads: bool,
    pub social: bool,
    pub cookie_notices: bool,
}

impl Categories {
    pub fn from_settings(settings: &Settings) -> Categories {
        Categories {
            trackers: settings.blocks_trackers(),
            ads: settings.blocks_ads(),
            social: settings.block_social_embeds,
            cookie_notices: settings.block_cookie_notices,
        }
    }

    fn key(self) -> String {
        format!(
            "t{}a{}s{}c{}",
            self.trackers as u8, self.ads as u8, self.social as u8, self.cookie_notices as u8
        )
    }

    fn lists(self) -> Vec<&'static str> {
        let mut lists = Vec::new();
        if self.ads {
            lists.push("easylist");
        }
        if self.trackers {
            lists.extend(["easyprivacy", "ubo-privacy"]);
        }
        if self.social {
            lists.push("fanboy-social");
        }
        if self.cookie_notices {
            lists.push("easylist-cookie");
        }
        lists
    }
}

/// Costruisce il motore per il livello scelto. Usa una copia serializzata in cache quando
/// le liste non sono cambiate: si passa da circa un secondo a qualche decina di millisecondi.
pub fn build_engine(categories: Categories) -> Engine {
    let names = categories.lists();
    let texts: Vec<String> = LISTS
        .iter()
        .filter(|(name, ..)| names.contains(name))
        .map(|(name, embedded, _)| list_text(name, embedded))
        .collect();

    let mut hasher = DefaultHasher::new();
    env!("CARGO_PKG_VERSION").hash(&mut hasher);
    for text in &texts {
        text.hash(&mut hasher);
    }
    let cache = settings::cache_dir().join(format!(
        "adblock-{}-{:016x}.dat",
        categories.key(),
        hasher.finish()
    ));

    if let Ok(bytes) = std::fs::read(&cache) {
        let mut engine = Engine::default();
        if engine.deserialize(&bytes).is_ok() {
            return engine;
        }
    }

    let mut filter_set = FilterSet::new(false);
    for text in texts {
        filter_set.add_filter_list(text, ParseOptions::default());
    }
    let engine = Engine::new_with_filter_set(filter_set);

    // Le vecchie cache dello stesso livello non servono più.
    if let Ok(entries) = std::fs::read_dir(settings::cache_dir()) {
        let prefix = format!("adblock-{}-", categories.key());
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with(&prefix) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    let _ = std::fs::create_dir_all(settings::cache_dir());
    let _ = std::fs::write(&cache, engine.serialize());
    engine
}

/// Avvia la costruzione del motore in background e chiama `done` quando è pronto.
pub fn spawn_engine_build(shared: SharedEngine, categories: Categories, done: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .name("renvo-adblock".into())
        .spawn(move || {
            let engine = build_engine(categories);
            if let Ok(mut slot) = shared.write() {
                *slot = Some(Arc::new(engine));
            }
            done();
        })
        .ok();
}

/// Scarica le liste se sono più vecchie di qualche giorno. Restituisce true se qualcosa è
/// cambiato e il motore va ricostruito.
pub fn refresh_lists() -> bool {
    let dir = lists_dir();
    let _ = std::fs::create_dir_all(&dir);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .user_agent("Renvo")
        .build()
        .into();
    let mut changed = false;
    for (name, _, url) in LISTS {
        let path = dir.join(format!("{name}.txt"));
        let fresh = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age < LIST_MAX_AGE);
        if fresh {
            continue;
        }
        let Ok(mut response) = agent.get(url).call() else {
            continue;
        };
        let Ok(text) = response.body_mut().read_to_string() else {
            continue;
        };
        // Una lista vera inizia con l'intestazione o con commenti "!".
        if text.len() > 1024 && (text.starts_with('[') || text.starts_with('!')) {
            let old = std::fs::read_to_string(&path).unwrap_or_default();
            if old != text && std::fs::write(&path, &text).is_ok() {
                changed = true;
            }
        }
    }
    changed
}

/// Cosa è successo su una pagina: alimenta il pannello dello scudo.
#[derive(Default, Clone)]
pub struct PageStats {
    pub host: String,
    pub blocked: u32,
    pub by_domain: BTreeMap<String, u32>,
    pub popups_blocked: u32,
    pub params_removed: u32,
    pub upgraded_to_https: bool,
    pub scripts_blocked: u32,
}

impl PageStats {
    /// Domini bloccati, dal più frequente.
    pub fn ranked(&self) -> Vec<(String, u32)> {
        let mut list: Vec<_> = self.by_domain.iter().map(|(d, n)| (d.clone(), *n)).collect();
        list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        list
    }
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Totals {
    pub blocked: u64,
    pub popups: u64,
    pub params: u64,
    pub upgrades: u64,
}

fn totals_path() -> PathBuf {
    settings::data_dir().join("stats.json")
}

impl Totals {
    pub fn load() -> Totals {
        std::fs::read_to_string(totals_path())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Ok(text) = serde_json::to_string(self) {
            let _ = std::fs::create_dir_all(settings::data_dir());
            let _ = std::fs::write(totals_path(), text);
        }
    }
}

pub struct Shield {
    pub engine: SharedEngine,
    pub pages: HashMap<WebViewId, PageStats>,
    pub totals: Totals,
    /// Schede nate da un pop-up, da controllare alla prima navigazione: valore = pagina che
    /// le ha aperte.
    pub pending_popups: HashMap<WebViewId, String>,
}

impl Shield {
    pub fn new(totals: Totals) -> Shield {
        Shield {
            engine: Arc::new(RwLock::new(None)),
            pages: HashMap::new(),
            totals,
            pending_popups: HashMap::new(),
        }
    }

    pub fn engine(&self) -> Option<Arc<Engine>> {
        self.engine.read().ok().and_then(|e| e.clone())
    }

    pub fn page(&mut self, id: WebViewId) -> &mut PageStats {
        self.pages.entry(id).or_default()
    }

    /// Una nuova navigazione principale azzera i contatori della pagina.
    pub fn begin_page(&mut self, id: WebViewId, url: &Url) {
        let host = url.host_str().unwrap_or_default().to_owned();
        let page = self.page(id);
        let upgraded = page.upgraded_to_https && page.host == host;
        let params = if page.host == host { page.params_removed } else { 0 };
        *page = PageStats {
            host,
            upgraded_to_https: upgraded,
            params_removed: params,
            ..Default::default()
        };
    }

    /// Decide se bloccare una richiesta secondaria della pagina.
    pub fn should_block(
        &self,
        settings: &Settings,
        url: &Url,
        source: &Url,
        request_type: &str,
    ) -> bool {
        let source_host = source.host_str().unwrap_or_default();
        if !settings.shield_on_for(source_host) {
            return false;
        }
        if !matches!(url.scheme(), "http" | "https" | "ws" | "wss") {
            return false;
        }

        if settings.blocks_third_party() &&
            matches!(request_type, "subdocument" | "font") &&
            !same_site(url, source)
        {
            return true;
        }

        let Some(engine) = self.engine() else {
            return false;
        };
        let Ok(request) = Request::new(url.as_str(), source.as_str(), request_type, "GET") else {
            return false;
        };
        engine.check_network_request(&request).should_block()
    }

    /// Un pop-up va chiuso se la sua destinazione è nelle liste come pop-up pubblicitario.
    pub fn popup_is_ad(&self, url: &Url, opener: &str) -> bool {
        let Some(engine) = self.engine() else {
            return false;
        };
        Request::new(url.as_str(), opener, "popup", "GET")
            .map(|r| engine.check_network_request(&r).should_block())
            .unwrap_or(false)
    }

    pub fn record_script_block(&mut self, id: WebViewId) {
        self.page(id).scripts_blocked += 1;
        self.totals.blocked += 1;
    }

    pub fn record_block(&mut self, id: WebViewId, url: &Url) {
        let domain = display_domain(url);
        let page = self.page(id);
        page.blocked += 1;
        *page.by_domain.entry(domain).or_default() += 1;
        self.totals.blocked += 1;
    }
}

/// Dominio leggibile: host senza "www.".
pub fn display_domain(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default();
    host.strip_prefix("www.").unwrap_or(host).to_owned()
}

/// Approssimazione del "sito" (ultimi due livelli del dominio, tre per i domini tipo co.uk).
pub fn site_of(host: &str) -> String {
    let parts: Vec<&str> = host.split('.').collect();
    if parts.len() <= 2 || host.parse::<std::net::IpAddr>().is_ok() {
        return host.to_owned();
    }
    let second = parts[parts.len() - 2];
    let take = if second.len() <= 3 && ["co", "com", "org", "net", "gov", "ac", "edu"].contains(&second) {
        3
    } else {
        2
    };
    parts[parts.len().saturating_sub(take)..].join(".")
}

fn same_site(a: &Url, b: &Url) -> bool {
    site_of(a.host_str().unwrap_or_default()) == site_of(b.host_str().unwrap_or_default())
}

/// Tipo di richiesta nel vocabolario delle liste, a partire dalla destinazione Fetch.
pub fn request_type(destination_debug: &str) -> &'static str {
    match destination_debug {
        "Document" => "document",
        "IFrame" | "Frame" => "subdocument",
        "Script" | "Worker" | "SharedWorker" | "ServiceWorker" | "AudioWorklet" |
        "PaintWorklet" | "Xslt" => "script",
        "Image" => "image",
        "Style" => "stylesheet",
        "Font" => "font",
        "Audio" | "Video" | "Track" => "media",
        "Object" | "Embed" => "object",
        "Report" => "ping",
        _ => "xmlhttprequest",
    }
}

/// Parametri usati solo per seguire chi clicca un link.
const TRACKING_PARAMS: &[&str] = &[
    "fbclid", "gclid", "gclsrc", "dclid", "gbraid", "wbraid", "msclkid", "mc_cid", "mc_eid",
    "igshid", "igsh", "yclid", "twclid", "ttclid", "li_fat_id", "epik", "_hsenc", "_hsmi",
    "__hssc", "__hstc", "__hsfp", "hsCtaTracking", "mkt_tok", "oly_anon_id", "oly_enc_id",
    "vero_id", "vero_conv", "s_cid", "srsltid", "_openstat", "wickedid", "rb_clickid",
    "ga_source", "ga_medium", "ga_campaign", "ga_term", "ga_content", "_ga", "_gl", "spm",
    "scm", "pvid", "algo_pvid", "algo_expid", "sc_cid", "cmpid", "zanpid", "trk", "trkCampaign",
];

fn is_tracking_param(host: &str, name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("utm_") || lower.starts_with("pk_") || lower.starts_with("mtm_") {
        return true;
    }
    if TRACKING_PARAMS.iter().any(|p| p.eq_ignore_ascii_case(name)) {
        return true;
    }
    // "si" e "feature" sono tracciamento solo su alcuni servizi di condivisione.
    let site = site_of(host);
    match lower.as_str() {
        "si" => matches!(site.as_str(), "youtube.com" | "youtu.be" | "spotify.com"),
        "feature" => site == "youtu.be",
        "ref_src" | "ref_url" | "s" | "t" => matches!(site.as_str(), "twitter.com" | "x.com"),
        "tag" | "ref" | "psc" | "pd_rd_r" | "pd_rd_w" | "pd_rd_wg" | "pf_rd_p" | "pf_rd_r" |
        "content-id" | "linkcode" | "linkid" => site.starts_with("amazon."),
        _ => false,
    }
}

/// Restituisce l'indirizzo ripulito, oppure `None` se non c'era niente da togliere.
pub fn strip_tracking(url: &Url) -> Option<(Url, u32)> {
    url.query()?;
    let host = url.host_str().unwrap_or_default().to_owned();
    let pairs: Vec<(String, String)> = url
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    let kept: Vec<&(String, String)> =
        pairs.iter().filter(|(k, _)| !is_tracking_param(&host, k)).collect();
    let removed = (pairs.len() - kept.len()) as u32;
    if removed == 0 {
        return None;
    }
    let mut clean = url.clone();
    if kept.is_empty() {
        clean.set_query(None);
    } else {
        clean.query_pairs_mut().clear().extend_pairs(kept.iter().map(|(k, v)| (k, v)));
    }
    Some((clean, removed))
}

/// Script eseguito in ogni pagina quando è attivo Global Privacy Control.
/// Compatibilità: funzioni mancanti in Servo 0.9 che fanno fallire script interi.
/// - `document.fonts.check`: la home di Google la chiama all'avvio.
pub const COMPAT_SCRIPT: &str = concat!(
    "try{var f=document.fonts;if(f&&typeof f.check!=='function'){Object.getPrototypeOf(f).check=function(){return true};}}catch(e){}",
    // requestIdleCallback: Servo non ce l'ha ancora; molte app (Twitch, React) lo usano.
    "try{if(typeof window.requestIdleCallback!=='function'){window.requestIdleCallback=function(cb,o){var s=Date.now();",
    "return setTimeout(function(){cb({didTimeout:false,timeRemaining:function(){return Math.max(0,50-(Date.now()-s))}})},1)};",
    "window.cancelIdleCallback=function(id){clearTimeout(id)}}}catch(e){}",
    // Ricerca Google: la barra fissa a sinistra (AI Mode, impostazioni) copre i risultati,
    // perché Servo non applica lo spostamento che Google calcola per i browser maggiori.
    // Se c'è una barra fissa stretta sul bordo sinistro, il contenuto si sposta della sua larghezza.
    "(function(){if(!/(^|\\.)google\\.[a-z.]+$/.test(location.hostname)||location.pathname.indexOf('/search')!==0)return;",
    "function fix(){var b=document.body;if(!b)return;var w=0,all=b.querySelectorAll('div');",
    "for(var i=0;i<all.length&&i<4000;i++){var e=all[i];var c=getComputedStyle(e);if(c.position!=='fixed')continue;",
    "var r=e.getBoundingClientRect();if(r.left<=1&&r.width>=32&&r.width<=96&&r.height>innerHeight*0.6)w=Math.max(w,r.width)}",
    "var id='renvo-google-rail',st=document.getElementById(id);if(!w){if(st)st.remove();return}",
    "if(!st){st=document.createElement('style');st.id=id;document.head.appendChild(st)}",
    "var px=Math.ceil(w)+'px';st.textContent='#cnt,#appbar,#top_nav,#searchform,#botstuff,#footcnt,#fbar{margin-left:'+px+'!important;width:calc(100% - '+px+')!important;min-width:0!important;box-sizing:border-box!important}'}",
    "addEventListener('load',function(){fix();setTimeout(fix,800);setTimeout(fix,2500)});addEventListener('resize',fix)})();",
    // element.animate() minimo, al posto delle Web Animations incomplete di Servo.
    include_str!("../assets/js/animate-lite.js"),
    // document.fonts.ready che non si risolve mai.
    include_str!("../assets/js/fonts-ready.js"),
    // SVG in linea: colore del testo, variabili CSS e xlink:href passati alla copia che Servo disegna.
    include_str!("../assets/js/svg-fix.js"),
    // Icone con mask-image, che Servo non disegna.
    include_str!("../assets/js/mask-fix.js"),
    // MediaSource e SourceBuffer (YouTube e gli altri lettori a pezzi), sui metodi renvoMse*.
    include_str!("../assets/js/mse.js"),
);

pub const GPC_SCRIPT: &str = "try{Object.defineProperty(Navigator.prototype,'globalPrivacyControl',{get:function(){return true},configurable:true,enumerable:true});}catch(e){}";

/// Blocco di JavaScript come lo scudo di Brave. Lo script, inserito da Renvo prima di quelli
/// della pagina, aggiunge in <head> una regola CSP `script-src 'none'` appena l'elemento esiste:
/// gli script in linea e quelli esterni non partono. Le richieste di script esterni vengono
/// fermate anche dalla rete (`load_web_resource`), quindi il blocco regge anche se la pagina
/// non ha <head>. `rules` è l'elenco JSON {all, allow, block, off}.
pub fn script_block_script(rules: &str) -> String {
    format!(
        "(function(){{var R={rules};var h=location.hostname;if(!h)return;function m(l){{for(var i=0;i<l.length;i++){{if(h===l[i]||h.endsWith('.'+l[i]))return true}}return false}}if(m(R.off))return;var on=R.all?!m(R.allow):m(R.block);if(!on)return;var done=false;function put(){{if(done)return true;var hd=document.head;if(!hd)return false;var e=document.createElement('meta');e.httpEquiv='Content-Security-Policy';e.content=\"script-src 'none'; worker-src 'none'\";hd.insertBefore(e,hd.firstChild);done=true;return true}}if(put())return;var o=new MutationObserver(function(){{if(put())o.disconnect()}});o.observe(document,{{childList:true,subtree:true}});}})();"
    )
}

/// Seme casuale della sessione per le variazioni anti-fingerprinting.
pub fn session_seed() -> u32 {
    use std::sync::OnceLock;
    static SEED: OnceLock<u32> = OnceLock::new();
    *SEED.get_or_init(|| {
        let mut h = DefaultHasher::new();
        SystemTime::now().hash(&mut h);
        std::process::id().hash(&mut h);
        h.finish() as u32
    })
}

/// Protezione rigorosa dal fingerprinting, sul modello del "farbling" di Brave: valori
/// hardware generici e minime variazioni nelle letture di canvas, diverse per sito e sessione,
/// così due siti non possono confrontare la stessa impronta. Non cambia nulla di visibile.
pub fn farble_script(seed: u32) -> String {
    // Le lingue dichiarate sono quelle scelte nell'interfaccia, come in un browser normale.
    let code = crate::i18n::current().code();
    let short = code.split('-').next().unwrap_or(code);
    let langs = format!("['{code}','{short}']");
    format!(
        "(function(){{try{{var s={seed};var h=location.hostname;for(var i=0;i<h.length;i++){{s=(s*31+h.charCodeAt(i))>>>0}}function r(){{s^=s<<13;s>>>=0;s^=s>>>17;s^=s<<5;s>>>=0;return s}}function def(o,k,v){{try{{Object.defineProperty(o,k,{{get:function(){{return v}},configurable:true}})}}catch(e){{}}}}def(Navigator.prototype,'hardwareConcurrency',4);def(Navigator.prototype,'deviceMemory',8);def(Navigator.prototype,'plugins',[]);def(Navigator.prototype,'languages',{langs});var P=CanvasRenderingContext2D&&CanvasRenderingContext2D.prototype;if(P&&P.getImageData){{var g=P.getImageData;P.getImageData=function(){{var d=g.apply(this,arguments);for(var i=0;i<d.data.length;i+=4096){{d.data[i]=d.data[i]^(r()&1)}}return d}}}}var C=HTMLCanvasElement.prototype;if(C.toDataURL){{var t=C.toDataURL;C.toDataURL=function(){{try{{var c=this.getContext('2d');if(c&&this.width&&this.height){{var x=r()%this.width,y=r()%this.height;var p=g.call(c,x,y,1,1);p.data[0]=p.data[0]^1;c.putImageData(p,x,y)}}}}catch(e){{}}return t.apply(this,arguments)}}}}}}catch(e){{}}}})();"
    )
}

/// Raccoglie classi e id presenti nella pagina, per i filtri cosmetici generici.
pub const COLLECT_CLASSES_SCRIPT: &str = "(function(){var c=new Set(),i=new Set();var all=document.querySelectorAll('[class],[id]');for(var k=0;k<all.length&&k<20000;k++){var e=all[k];if(e.id)i.add(e.id);if(e.classList)for(var j=0;j<e.classList.length;j++)c.add(e.classList[j]);}return JSON.stringify({c:Array.from(c).slice(0,8000),i:Array.from(i).slice(0,8000)});})()";

/// Script che aggiunge un foglio di stile che nasconde i selettori dati.
pub fn hide_selectors_script(selectors: &[String], tag: &str) -> Option<String> {
    if selectors.is_empty() {
        return None;
    }
    let mut css = String::with_capacity(selectors.len() * 32);
    for selector in selectors {
        // Una regola per selettore: un selettore non valido non annulla gli altri.
        css.push_str(selector);
        css.push_str("{display:none!important}\n");
    }
    let css = serde_json::to_string(&css).ok()?;
    let tag = serde_json::to_string(tag).ok()?;
    Some(format!(
        "(function(){{var s=document.createElement('style');s.setAttribute('data-renvo',{tag});s.textContent={css};(document.head||document.documentElement).appendChild(s);}})()"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_utm_and_fbclid() {
        let url = Url::parse("https://example.com/a?utm_source=x&id=3&fbclid=abc").unwrap();
        let (clean, n) = strip_tracking(&url).unwrap();
        assert_eq!(clean.as_str(), "https://example.com/a?id=3");
        assert_eq!(n, 2);
    }

    #[test]
    fn keeps_clean_urls() {
        let url = Url::parse("https://example.com/a?q=rust").unwrap();
        assert!(strip_tracking(&url).is_none());
    }

    #[test]
    fn youtube_si_only_on_youtube() {
        let yt = Url::parse("https://youtu.be/abc?si=xyz").unwrap();
        assert!(strip_tracking(&yt).is_some());
        let other = Url::parse("https://example.com/?si=1").unwrap();
        assert!(strip_tracking(&other).is_none());
    }

    #[test]
    fn engine_blocks_known_tracker() {
        let engine = build_engine(Categories { trackers: true, ads: true, social: false, cookie_notices: false });
        let req = Request::new(
            "https://www.google-analytics.com/analytics.js",
            "https://example.com/",
            "script",
            "GET",
        )
        .unwrap();
        assert!(engine.check_network_request(&req).should_block());
        let ok = Request::new("https://example.com/app.js", "https://example.com/", "script", "GET").unwrap();
        assert!(!engine.check_network_request(&ok).should_block());
    }
}
