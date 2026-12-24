//! Impostazioni persistenti di Renvo, salvate come JSON nella cartella dei dati.
//! L'organizzazione segue quella delle impostazioni di Firefox.

use crate::i18n::tr;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::theme::{Accent, ThemeMode};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SearchEngine {
    #[default]
    DuckDuckGo,
    Startpage,
    Brave,
    Ecosia,
    Google,
}

impl SearchEngine {
    pub const ALL: [SearchEngine; 5] = [
        SearchEngine::DuckDuckGo,
        SearchEngine::Startpage,
        SearchEngine::Brave,
        SearchEngine::Ecosia,
        SearchEngine::Google,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SearchEngine::DuckDuckGo => "DuckDuckGo",
            SearchEngine::Startpage => "Startpage",
            SearchEngine::Brave => "Brave Search",
            SearchEngine::Ecosia => "Ecosia",
            SearchEngine::Google => "Google",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            SearchEngine::DuckDuckGo => tr("Nessun profilo, nessuna cronologia delle ricerche"),
            SearchEngine::Startpage => tr("Risultati di Google senza tracciamento"),
            SearchEngine::Brave => tr("Indice indipendente"),
            SearchEngine::Ecosia => tr("I ricavi finanziano la piantumazione di alberi"),
            SearchEngine::Google => tr("Risultati completi, con profilazione"),
        }
    }

    /// Indirizzo dei suggerimenti in formato OpenSearch: `["testo", ["sugg1", ...]]`.
    pub fn suggest_url(self, query: &str) -> String {
        let q = url::form_urlencoded::byte_serialize(query.as_bytes()).collect::<String>();
        match self {
            SearchEngine::DuckDuckGo | SearchEngine::Startpage => format!("https://duckduckgo.com/ac/?q={q}&type=list"),
            SearchEngine::Brave => format!("https://search.brave.com/api/suggest?q={q}"),
            SearchEngine::Ecosia => format!("https://ac.ecosia.org/autocomplete?q={q}&type=list"),
            SearchEngine::Google => format!("https://suggestqueries.google.com/complete/search?client=firefox&q={q}"),
        }
    }

    /// Sito del motore, da cui si prende la sua icona.
    pub fn host(self) -> &'static str {
        match self {
            SearchEngine::DuckDuckGo => "duckduckgo.com",
            SearchEngine::Startpage => "www.startpage.com",
            SearchEngine::Brave => "search.brave.com",
            SearchEngine::Ecosia => "www.ecosia.org",
            SearchEngine::Google => "www.google.com",
        }
    }

    pub fn search_url(self, query: &str) -> String {
        let q = url::form_urlencoded::byte_serialize(query.as_bytes()).collect::<String>();
        match self {
            SearchEngine::DuckDuckGo => format!("https://duckduckgo.com/?q={q}"),
            SearchEngine::Startpage => format!("https://www.startpage.com/do/search?q={q}"),
            SearchEngine::Brave => format!("https://search.brave.com/search?q={q}"),
            SearchEngine::Ecosia => format!("https://www.ecosia.org/search?q={q}"),
            SearchEngine::Google => format!("https://www.google.com/search?q={q}"),
        }
    }
}

/// Dimensione del logo nella pagina iniziale.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LogoSize {
    Nascosto,
    Piccolo,
    Medio,
    #[default]
    Grande,
}

impl LogoSize {
    pub fn points(self) -> f32 {
        match self {
            LogoSize::Nascosto => 0.0,
            LogoSize::Piccolo => 56.0,
            LogoSize::Medio => 84.0,
            LogoSize::Grande => 112.0,
        }
    }
}

/// Protezione dal fingerprinting, come negli Shields di Brave.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FingerprintMode {
    /// Nessuna modifica.
    Consenti,
    /// Renvo si presenta come Firefox, il profilo più diffuso.
    #[default]
    Standard,
    /// In più: valori hardware generici e piccole variazioni casuali nelle letture di
    /// canvas e audio, diverse per ogni sito e sessione (come il "farbling" di Brave).
    Rigoroso,
}

/// Protezione antitracciamento avanzata, come in Firefox.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ProtectionLevel {
    #[default]
    Normale,
    Restrittiva,
    Personalizzata,
}

impl ProtectionLevel {
    pub const ALL: [ProtectionLevel; 3] = [
        ProtectionLevel::Normale,
        ProtectionLevel::Restrittiva,
        ProtectionLevel::Personalizzata,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ProtectionLevel::Normale => tr("Normale"),
            ProtectionLevel::Restrittiva => tr("Restrittiva"),
            ProtectionLevel::Personalizzata => tr("Personalizzata"),
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            ProtectionLevel::Normale => tr("Equilibrio fra protezione e prestazioni. Le pagine si caricano normalmente"),
            ProtectionLevel::Restrittiva => tr("Protezione più efficace, ma alcuni siti o contenuti potrebbero non funzionare"),
            ProtectionLevel::Personalizzata => tr("Scegli quali elementi traccianti e script bloccare"),
        }
    }
}

/// Modalità solo HTTPS, come in Firefox.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum HttpsMode {
    #[default]
    TutteLeFinestre,
    SoloAnonime,
    Disattivata,
}

/// Cosa mostrare all'avvio e nelle nuove finestre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum HomeMode {
    #[default]
    Renvo,
    Personalizzata,
    Vuota,
}

/// Cosa mostrare nelle nuove schede.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum NewTabMode {
    #[default]
    Renvo,
    Vuota,
}

/// Densità della barra degli strumenti, come in Firefox.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Density {
    Compatta,
    #[default]
    Normale,
    Ampia,
}

impl Density {
    /// Altezza della barra delle schede e della barra degli strumenti.
    pub fn heights(self) -> (f32, f32) {
        match self {
            Density::Compatta => (36.0, 40.0),
            Density::Normale => (40.0, 48.0),
            Density::Ampia => (44.0, 56.0),
        }
    }
}

/// Permessi che i siti possono chiedere, con il nome usato nelle impostazioni.
pub const PERMISSIONS: [(&str, &str); 4] = [
    ("location", "Posizione"),
    ("camera", "Fotocamera"),
    ("microphone", "Microfono"),
    ("notifications", "Notifiche"),
];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// False finché l'utente non completa la configurazione iniziale.
    pub onboarded: bool,
    /// Lingua dell'interfaccia; `None` finché l'utente non sceglie: vale quella di Windows.
    pub language: Option<crate::i18n::Lang>,
    /// Versione dell'ultimo avvio: se cambia, Renvo è stato aggiornato e apre le novità.
    pub last_version: Option<String>,

    // Generale
    pub restore_session: bool,
    pub theme: ThemeMode,
    pub accent: Accent,
    pub default_zoom: f32,
    pub density: Density,
    pub reduce_motion: bool,
    pub show_home_button: bool,
    pub show_zoom_badge: bool,
    pub trim_urls: bool,
    pub open_tabs_next: bool,
    pub switch_to_new_tabs: bool,
    pub close_window_with_last_tab: bool,
    /// Sospende le schede in background inattive da più di N minuti (0 = mai).
    pub sleep_tabs_after_min: u32,

    /// Scarica e installa da solo le nuove versioni (alla chiusura di Renvo).
    pub auto_update: bool,
    /// Riceve anche le versioni beta (pre-release su GitHub), per chi le prova.
    pub beta_updates: bool,

    // Personalizzazione della pagina iniziale
    pub ntp_logo: LogoSize,
    pub ntp_clock: bool,
    pub ntp_top_sites: bool,
    pub ntp_notes: bool,
    pub ntp_note_text: String,

    // Prestazioni
    /// Pagine disegnate dalla scheda video (predefinito) o dal processore (WARP).
    pub hardware_acceleration: bool,

    // Pagina iniziale
    pub home_mode: HomeMode,
    pub home_page: String,
    pub new_tab_mode: NewTabMode,
    pub ntp_search: bool,
    pub ntp_shortcuts: bool,
    pub ntp_stats: bool,

    // Ricerca
    pub search: SearchEngine,
    pub search_suggestions: bool,
    pub suggest_in_private: bool,
    pub suggest_history: bool,
    pub suggest_tabs: bool,
    pub remember_history: bool,

    // Privacy e sicurezza
    pub shield: bool,
    pub protection: ProtectionLevel,
    pub custom_trackers: bool,
    pub custom_ads: bool,
    pub custom_third_party: bool,
    pub custom_fingerprinting: bool,
    pub strip_tracking_params: bool,
    pub cosmetic_filtering: bool,
    /// Blocca JavaScript su tutti i siti (salvo eccezioni), come lo scudo di Brave.
    pub block_scripts: bool,
    /// Siti con JavaScript consentito quando il blocco è attivo.
    pub script_allowed_sites: BTreeSet<String>,
    /// Siti con JavaScript bloccato anche quando il blocco generale è spento.
    pub script_blocked_sites: BTreeSet<String>,
    pub fingerprint_mode: FingerprintMode,
    /// Pulsanti e riquadri di Facebook, X, LinkedIn e simili (lista Fanboy Social).
    pub block_social_embeds: bool,
    /// Banner dei cookie (EasyList Cookie List).
    pub block_cookie_notices: bool,
    /// Dimentica cookie e dati di un sito quando se ne chiude l'ultima scheda.
    pub forget_sites_on_close: bool,
    pub global_privacy_control: bool,
    pub clear_on_exit: bool,
    pub block_popups: bool,
    pub https_mode: HttpsMode,
    /// Permessi per cui le nuove richieste vengono bloccate senza chiedere.
    pub block_new_requests: BTreeSet<String>,
    /// Decisioni ricordate: chiave "host permesso", valore consentito.
    pub site_permissions: BTreeMap<String, bool>,

    // Eccezioni
    pub shield_off_sites: BTreeSet<String>,
    pub popup_sites: BTreeSet<String>,
    pub http_sites: BTreeSet<String>,

    pub session: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            onboarded: false,
            language: None,
            last_version: None,
            restore_session: false,
            theme: ThemeMode::Dark,
            accent: Accent::SKY,
            default_zoom: 1.0,
            density: Density::Normale,
            reduce_motion: false,
            show_home_button: false,
            show_zoom_badge: true,
            trim_urls: true,
            open_tabs_next: true,
            switch_to_new_tabs: true,
            close_window_with_last_tab: false,
            sleep_tabs_after_min: 15,
            auto_update: true,
            beta_updates: false,
            ntp_logo: LogoSize::Grande,
            ntp_clock: true,
            ntp_top_sites: true,
            ntp_notes: false,
            ntp_note_text: String::new(),
            hardware_acceleration: true,
            home_mode: HomeMode::Renvo,
            home_page: String::new(),
            new_tab_mode: NewTabMode::Renvo,
            ntp_search: true,
            ntp_shortcuts: true,
            ntp_stats: true,
            search: SearchEngine::DuckDuckGo,
            search_suggestions: true,
            suggest_in_private: false,
            suggest_history: true,
            suggest_tabs: true,
            remember_history: true,
            shield: true,
            protection: ProtectionLevel::Normale,
            custom_trackers: true,
            custom_ads: true,
            custom_third_party: false,
            custom_fingerprinting: true,
            strip_tracking_params: true,
            cosmetic_filtering: true,
            block_scripts: false,
            script_allowed_sites: BTreeSet::new(),
            script_blocked_sites: BTreeSet::new(),
            fingerprint_mode: FingerprintMode::Standard,
            block_social_embeds: false,
            block_cookie_notices: false,
            forget_sites_on_close: false,
            global_privacy_control: true,
            clear_on_exit: false,
            block_popups: true,
            https_mode: HttpsMode::TutteLeFinestre,
            block_new_requests: BTreeSet::new(),
            site_permissions: BTreeMap::new(),
            shield_off_sites: BTreeSet::new(),
            popup_sites: BTreeSet::new(),
            http_sites: BTreeSet::new(),
            session: Vec::new(),
        }
    }
}

/// Cartelle usate da Renvo. `RENVO_HOME` permette un profilo separato (test, portabile).
pub fn data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("RENVO_HOME") {
        return PathBuf::from(dir);
    }
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Renvo")
}

pub fn profile_dir() -> PathBuf {
    data_dir().join("profile")
}

pub fn cache_dir() -> PathBuf {
    data_dir().join("cache")
}

fn settings_path() -> PathBuf {
    data_dir().join("settings.json")
}

impl Settings {
    /// Carica le impostazioni campo per campo: un valore non più valido (per esempio di una
    /// versione precedente) torna al predefinito senza far perdere tutto il resto.
    pub fn load() -> Settings {
        let Some(serde_json::Value::Object(saved)) = std::fs::read_to_string(settings_path())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
        else {
            return Settings::default();
        };
        let mut merged = serde_json::to_value(Settings::default()).unwrap_or_default();
        for (key, value) in saved {
            let Some(map) = merged.as_object_mut() else { break };
            let previous = map.insert(key.clone(), value);
            if serde_json::from_value::<Settings>(merged.clone()).is_err() {
                let map = merged.as_object_mut().unwrap();
                match previous {
                    Some(v) => map.insert(key, v),
                    None => map.remove(&key),
                };
            }
        }
        serde_json::from_value(merged).unwrap_or_default()
    }

    pub fn save(&self) {
        let path = settings_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(tmp, path);
            }
        }
    }

    pub fn shield_on_for(&self, host: &str) -> bool {
        self.shield && !self.shield_off_sites.contains(host)
    }

    pub fn popups_allowed_for(&self, host: &str) -> bool {
        !self.block_popups || self.popup_sites.contains(host)
    }

    pub fn blocks_trackers(&self) -> bool {
        self.protection != ProtectionLevel::Personalizzata || self.custom_trackers
    }

    pub fn blocks_ads(&self) -> bool {
        self.protection != ProtectionLevel::Personalizzata || self.custom_ads
    }

    pub fn blocks_third_party(&self) -> bool {
        match self.protection {
            ProtectionLevel::Normale => false,
            ProtectionLevel::Restrittiva => true,
            ProtectionLevel::Personalizzata => self.custom_third_party,
        }
    }

    pub fn reduces_fingerprinting(&self) -> bool {
        self.fingerprint_mode != FingerprintMode::Consenti &&
            (self.protection != ProtectionLevel::Personalizzata || self.custom_fingerprinting)
    }

    /// Regole del blocco di JavaScript per lo script iniettato nelle pagine.
    pub fn script_rules_json(&self) -> String {
        serde_json::json!({
            "all": self.shield && self.block_scripts,
            "allow": self.script_allowed_sites,
            "block": if self.shield { self.script_blocked_sites.iter().cloned().collect::<Vec<_>>() } else { Vec::new() },
            "off": self.shield_off_sites,
        })
        .to_string()
    }

    /// JavaScript bloccato su questo sito?
    pub fn scripts_blocked_for(&self, host: &str) -> bool {
        if !self.shield_on_for(host) {
            return false;
        }
        let matches = |set: &BTreeSet<String>| set.iter().any(|h| host == h || host.ends_with(&format!(".{h}")));
        if self.block_scripts { !matches(&self.script_allowed_sites) } else { matches(&self.script_blocked_sites) }
    }

    pub fn https_upgrade(&self, private: bool) -> bool {
        match self.https_mode {
            HttpsMode::TutteLeFinestre => true,
            HttpsMode::SoloAnonime => private,
            HttpsMode::Disattivata => false,
        }
    }

    pub fn home_url(&self) -> Option<String> {
        let home = self.home_page.trim();
        (self.home_mode == HomeMode::Personalizzata && !home.is_empty()).then(|| home.to_owned())
    }

    pub fn site_permission(&self, host: &str, permission: &str) -> Option<bool> {
        self.site_permissions.get(&format!("{host} {permission}")).copied()
    }
}

/// Trasforma ciò che è stato scritto nella barra in un URL: indirizzo o ricerca.
pub fn resolve_input(input: &str, engine: SearchEngine) -> Option<url::Url> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }
    let looks_like_url = !input.contains(' ') &&
        (input.contains("://") ||
            input.starts_with("localhost") ||
            input
                .split(['/', '?', '#'])
                .next()
                .is_some_and(|host| host.contains('.') && !host.ends_with('.')));
    if looks_like_url {
        if input.contains("://") {
            if let Ok(url) = url::Url::parse(input) {
                return Some(url);
            }
        } else {
            let scheme = if is_local_host(input.split(['/', ':']).next().unwrap_or("")) {
                "http"
            } else {
                "https"
            };
            if let Ok(url) = url::Url::parse(&format!("{scheme}://{input}")) {
                return Some(url);
            }
        }
    }
    url::Url::parse(&engine.search_url(input)).ok()
}

/// Host della rete locale, che non vanno forzati in HTTPS.
pub fn is_local_host(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if host == "localhost" || host.ends_with(".local") || host.ends_with(".lan") ||
        host.ends_with(".home.arpa") || host.ends_with(".internal")
    {
        return true;
    }
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip)) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        Ok(std::net::IpAddr::V6(ip)) => ip.is_loopback() || (ip.segments()[0] & 0xfe00) == 0xfc00,
        Err(_) => !host.contains('.'),
    }
}

impl Settings {
    /// Lingua in uso: quella scelta, altrimenti quella di Windows.
    pub fn lang(&self) -> crate::i18n::Lang {
        self.language.unwrap_or_else(crate::i18n::Lang::from_system)
    }
}
