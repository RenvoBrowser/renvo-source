//! Finestra, schede e ciclo degli eventi. Servo disegna la pagina in un contesto GL fuori
//! schermo; egui disegna la barra sopra e incolla la pagina nell'area del contenuto.

use crate::i18n::tr;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use dpi::PhysicalSize;
use egui_glow::{CallbackFn, EguiGlow};
use euclid::{Point2D, Rect, Scale, Size2D};
use keyboard_types::{Key, Modifiers, NamedKey};
use servo::{
    DevicePoint, EmbedderControl, InputEvent, LoadStatus, MouseButton as ServoMouseButton,
    MouseButtonAction, MouseButtonEvent, MouseLeftViewportEvent, MouseMoveEvent, Opts,
    PermissionRequest, Preferences, RenderingContext, Servo, ServoBuilder, Theme, UserContentManager,
    UserScript, WebView, WebViewId, WheelDelta, WheelEvent, WheelMode, WindowRenderingContext,
};
use url::Url;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::ModifiersState;
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::window::{Icon, Window, WindowId};

use crate::delegate::{self, Shared, UiEvent};
use crate::keyutils::{keyboard_event_from_winit, keyboard_modifiers_from_winit_modifiers};
use crate::privacy::{self, Shield, Totals};
use crate::settings::{self, Settings};
use crate::theme::{self, Palette};
use crate::ui;

/// User agent dell'ultima versione di Firefox, calcolata dalla data: Firefox esce ogni quattro
/// settimane (la 140 il 24 giugno 2025), con una versione di margine per i ritardi. Firefox è
/// molto diffuso, quindi poco identificativo, e i siti non lo trattano da browser superato
/// (con la 140 fissa Zalando mostrava "Il tuo browser non è più supportato").
/// `RENVO_UA_VERSION` serve per le prove.
fn common_user_agent() -> String {
    let version = std::env::var("RENVO_UA_VERSION")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or_else(latest_firefox);
    format!("Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:{version}.0) Gecko/20100101 Firefox/{version}.0")
}

fn latest_firefox() -> u32 {
    let released_140 = chrono::NaiveDate::from_ymd_opt(2025, 6, 24).unwrap();
    let days = (chrono::Local::now().date_naive() - released_140).num_days().max(0);
    140 + (days / 28).saturating_sub(1) as u32
}

const LINE_HEIGHT: f32 = 76.0;

/// Intervallo fra due frame quando una pagina anima (~120 Hz: il present della finestra
/// segue comunque il vsync dello schermo).
const FRAME: Duration = Duration::from_millis(8);

#[derive(Debug)]
pub enum AppEvent {
    Wake,
    EngineReady,
    /// Suggerimenti del motore di ricerca per il testo indicato.
    Suggestions(String, Vec<String>),
    /// Nuova versione scaricata e verificata.
    UpdateReady(crate::update::Ready),
}

#[derive(Clone)]
struct Waker(EventLoopProxy<AppEvent>);

impl servo::EventLoopWaker for Waker {
    fn clone_box(&self) -> Box<dyn servo::EventLoopWaker> {
        Box::new(self.clone())
    }
    fn wake(&self) {
        let _ = self.0.send_event(AppEvent::Wake);
    }
}

pub struct Args {
    pub private: bool,
    pub url: Option<String>,
}

pub struct Tab {
    /// Identità stabile per le animazioni.
    pub uid: u64,
    /// Quando la scheda è nata: la scheda si apre allargandosi.
    pub born: Instant,
    /// Ultimo indirizzo registrato nella cronologia.
    pub recorded: Option<Url>,
    pub webview: Option<WebView>,
    /// Ultimo indirizzo noto: serve per le schede sospese.
    pub url: Option<Url>,
    pub title: String,
    pub favicon: Option<egui::TextureHandle>,
    /// Sito a cui appartiene l'icona: cambiando sito l'icona vecchia sparisce.
    pub favicon_host: Option<String>,
    pub last_active: Instant,
    pub crashed: Option<String>,
}

impl Tab {
    fn empty() -> Tab {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Tab {
            uid: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            born: Instant::now(),
            recorded: None,
            webview: None,
            url: None,
            title: String::new(),
            favicon: None,
            favicon_host: None,
            last_active: Instant::now(),
            crashed: None,
        }
    }

    pub fn is_new_tab_page(&self) -> bool {
        self.webview.is_none() && self.url.is_none()
    }

    pub fn display_title(&self) -> String {
        if let Some(title) = self.webview.as_ref().and_then(|w| w.page_title()) &&
            !title.trim().is_empty()
        {
            return title;
        }
        if !self.title.trim().is_empty() {
            return self.title.clone();
        }
        match self.current_url() {
            Some(url) => privacy::display_domain(&url),
            None => tr("Nuova scheda").to_owned(),
        }
    }

    pub fn current_url(&self) -> Option<Url> {
        self.webview.as_ref().and_then(|w| w.url()).or_else(|| self.url.clone())
    }

    pub fn loading(&self) -> bool {
        self.webview
            .as_ref()
            .is_some_and(|w| matches!(w.load_status(), LoadStatus::Started | LoadStatus::HeadParsed))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ExceptionList {
    Shield,
    Popups,
    Https,
    Permission(&'static str),
}

/// Stato dei suggerimenti della barra degli indirizzi.
#[derive(Default)]
pub struct SuggestState {
    pub open: bool,
    /// Riga evidenziata con le frecce.
    pub selected: Option<usize>,
    /// Testo per cui sono arrivati i suggerimenti del motore.
    pub remote_query: String,
    pub remote: Vec<String>,
    /// Ultimo testo chiesto al motore.
    pub requested: String,
    /// Testo scritto davvero, senza il completamento in linea.
    pub typed: String,
}

/// Scheda appena chiusa che sfuma nella barra.
pub struct Ghost {
    pub rect: egui::Rect,
    pub title: String,
    pub since: Instant,
}

/// Pannelli e menu dell'interfaccia.
#[derive(Default)]
pub struct Overlays {
    pub shield: bool,
    pub menu: bool,
    pub settings: bool,
    pub settings_section: usize,
    pub onboarding: Option<usize>,
    pub clear_data_done: Option<Instant>,
    /// Finestra "Elimina dati di navigazione" (Ctrl Maiusc Canc).
    pub clear_dialog: bool,
    /// Conferma prima di chiudere Renvo per installare l'aggiornamento.
    pub update_confirm: bool,
    /// Elenco di eccezioni aperto sopra le impostazioni.
    pub exceptions: Option<ExceptionList>,
    pub settings_query: String,
    /// Pannello del lucchetto: connessione, JavaScript, permessi e dati del sito.
    pub site_info: bool,
}

pub struct Browser {
    pub servo: Servo,
    pub shared: Rc<Shared>,
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub location: String,
    pub location_dirty: bool,
    pub focus_location: bool,
    pub webview_focused: bool,
    pub clear_egui_focus: bool,
    pub content_rect: egui::Rect,
    /// Zone dove l'interfaccia copre la pagina: il mouse lì non va a Servo.
    pub blocking_rects: Vec<egui::Rect>,
    /// Script di Renvo attivi nel gestore dei contenuti utente.
    pub user_scripts: Vec<Rc<UserScript>>,
    pub modal: bool,
    pub overlays: Overlays,
    pub controls: Vec<(WebViewId, EmbedderControl)>,
    pub permissions: Vec<(WebViewId, PermissionRequest)>,
    pub popup_notice: Option<(WebViewId, Instant)>,
    pub fullscreen: bool,
    pub palette: Palette,
    pub palette_dirty: bool,
    pub engine_ready: bool,
    pub system_dark: bool,
    pub quit: bool,
    /// Aggiornamento pronto: si installa alla chiusura o con "Riavvia per aggiornare".
    pub update_ready: Option<crate::update::Ready>,
    /// L'utente ha chiesto di riavviare subito per aggiornare.
    pub update_relaunch: bool,
    pub update_notice_closed: bool,
    /// Porta il cursore nella barra degli indirizzi al prossimo disegno.
    pub focus_address: bool,
    pub logo: Option<egui::TextureHandle>,
    pub new_tab_query: String,
    pub history: crate::suggest::History,
    pub remote: Option<crate::suggest::Remote>,
    pub suggest: SuggestState,
    pub ghosts: Vec<Ghost>,
    /// Posizione e larghezza delle schede nell'ultimo fotogramma, per le chiusure animate.
    pub tab_rects: Vec<egui::Rect>,
    pub prompt_buffers: std::collections::HashMap<String, String>,
}

impl Browser {
    pub fn active_tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    pub fn active_webview(&self) -> Option<WebView> {
        self.tabs.get(self.active).and_then(|t| t.webview.clone())
    }

    pub fn settings(&self) -> std::cell::Ref<'_, Settings> {
        self.shared.settings.borrow()
    }

    pub fn tab_index(&self, id: WebViewId) -> Option<usize> {
        self.tabs
            .iter()
            .position(|t| t.webview.as_ref().is_some_and(|w| w.id() == id))
    }

    pub fn new_tab(&mut self, url: Option<Url>) {
        let mut tab = Tab::empty();
        if let Some(url) = url {
            tab.webview = Some(delegate::build_webview(&self.shared, &self.servo, url.clone()));
            tab.url = Some(url);
        }
        let at = if self.settings().open_tabs_next { self.active + 1 } else { self.tabs.len() };
        self.tabs.insert(at, tab);
        self.select_tab(at);
        if self.active_tab().is_new_tab_page() {
            self.focus_location = true;
        }
    }

    pub fn select_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        if let Some(old) = self.tabs.get(self.active).and_then(|t| t.webview.as_ref()) &&
            self.active != index
        {
            old.set_focused(false);
            old.hide();
        }
        self.active = index;
        let shared = self.shared.clone();
        let servo = self.servo.clone();
        let tab = &mut self.tabs[index];
        tab.last_active = Instant::now();
        // Una scheda sospesa si risveglia ricaricando il suo indirizzo.
        if tab.webview.is_none() &&
            let Some(url) = tab.url.clone()
        {
            tab.webview = Some(delegate::build_webview(&shared, &servo, url));
        }
        if let Some(webview) = &tab.webview {
            webview.show();
            webview.set_focused(true);
        }
        self.location_dirty = false;
        self.sync_location();
        self.overlays.shield = false;
        self.shared.window.request_redraw();
    }

    pub fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        if self.tabs.len() == 1 && self.settings().close_window_with_last_tab {
            self.quit = true;
            return;
        }
        if let Some(rect) = self.tab_rects.get(index).copied() &&
            !self.settings().reduce_motion
        {
            let title = self.tabs[index].display_title();
            self.ghosts.push(Ghost { rect, title, since: Instant::now() });
        }
        let tab = self.tabs.remove(index);
        if let Some(webview) = &tab.webview {
            self.shared.shield.borrow_mut().pages.remove(&webview.id());
            self.controls.retain(|(id, _)| *id != webview.id());
            self.permissions.retain(|(id, _)| *id != webview.id());
        }
        // "Dimentica il sito": chiusa l'ultima scheda di un sito, via cookie e archiviazione.
        if self.settings().forget_sites_on_close &&
            let Some(host) = tab.current_url().and_then(|u| u.host_str().map(str::to_owned))
        {
            let base = host.trim_start_matches("www.").to_owned();
            let still_open = self.tabs.iter().any(|t| {
                t.current_url()
                    .and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_owned()))
                    .is_some_and(|h| h == base)
            });
            if !still_open {
                self.clear_site(&host);
            }
        }
        drop(tab);
        if self.tabs.is_empty() {
            self.tabs.push(Tab::empty());
            self.active = 0;
            self.focus_location = true;
        } else if self.active > index || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1).min(self.tabs.len() - 1);
        }
        self.select_tab(self.active);
    }

    pub fn navigate(&mut self, input: &str) {
        let engine = self.settings().search;
        let Some(url) = settings::resolve_input(input, engine) else {
            return;
        };
        self.load_url(url);
    }

    pub fn load_url(&mut self, url: Url) {
        let shared = self.shared.clone();
        let servo = self.servo.clone();
        let tab = &mut self.tabs[self.active];
        tab.url = Some(url.clone());
        tab.crashed = None;
        // Navigazione precedente appesa a un server che non risponde: Servo ignorerebbe la
        // nuova, quindi la scheda riparte con un motore nuovo.
        if let Some(old) = &tab.webview && shared.is_stuck(old.id()) {
            shared.forget(old.id());
            tab.webview = None;
        }
        match &tab.webview {
            Some(webview) => webview.load(url),
            None => {
                let webview = delegate::build_webview(&shared, &servo, url);
                webview.show();
                webview.set_focused(true);
                tab.webview = Some(webview);
            },
        }
        self.location_dirty = false;
        self.webview_focused = true;
        self.clear_egui_focus = true;
        self.sync_location();
    }

    /// Pagina iniziale: quella di Renvo, un indirizzo scelto o una pagina vuota.
    pub fn go_home(&mut self) {
        let home = self.settings().home_url();
        match home {
            Some(home) => self.navigate(&home),
            None => {
                let tab = &mut self.tabs[self.active];
                if let Some(w) = tab.webview.take() {
                    self.shared.forget(w.id());
                }
                tab.url = None;
                tab.title.clear();
                tab.favicon = None;
                tab.favicon_host = None;
                self.location.clear();
                self.focus_location = true;
            },
        }
    }

    pub fn sync_location(&mut self) {
        if self.location_dirty {
            return;
        }
        self.location = match self.active_tab().current_url() {
            Some(url) if url.scheme() != "about" => url.to_string(),
            _ => String::new(),
        };
    }

    pub fn open_private_window(&self) {
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).arg("--private").spawn();
        }
    }

    pub fn open_new_window(&self) {
        if let Ok(exe) = std::env::current_exe() {
            let mut command = std::process::Command::new(exe);
            if self.shared.private {
                command.arg("--private");
            }
            let _ = command.spawn();
        }
    }

    pub fn palette_for(&self, settings: &Settings) -> Palette {
        Palette::new(settings.theme.resolve(self.system_dark), settings.accent)
    }

    fn page_theme(&self) -> Theme {
        match self.settings().theme.resolve(self.system_dark) {
            theme::ThemeMode::Light => Theme::Light,
            _ => Theme::Dark,
        }
    }

    pub fn system_theme_changed(&mut self, dark: bool) {
        self.system_dark = dark;
        let settings = self.settings().clone();
        self.palette = self.palette_for(&settings);
        self.palette_dirty = true;
        let theme = self.page_theme();
        for tab in &self.tabs {
            if let Some(webview) = &tab.webview {
                webview.notify_theme_change(theme);
            }
        }
    }

    /// Cancella cookie, archivi dei siti e cache.
    pub fn clear_browsing_data(&mut self) {
        self.clear_data(true, true);
    }

    pub fn clear_data(&mut self, cookies: bool, cache: bool) {
        if cookies {
            let manager = self.servo.site_data_manager();
            manager.clear_cookies(None);
            let sites = manager.site_data(servo::StorageType::all());
            let names: Vec<String> = sites.iter().map(|s| s.name()).collect();
            let refs: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
            manager.clear_site_data(&refs, servo::StorageType::all());
        }
        if cache {
            self.servo.network_manager().clear_cache();
        }
        self.overlays.clear_data_done = Some(Instant::now());
    }

    pub fn apply_settings_change(&mut self, before: &Settings) {
        let after = self.settings().clone();
        after.save();
        if after.theme != before.theme || after.accent != before.accent {
            self.palette = self.palette_for(&after);
            self.palette_dirty = true;
            let theme = self.page_theme();
            for tab in &self.tabs {
                if let Some(webview) = &tab.webview {
                    webview.notify_theme_change(theme);
                }
            }
        }
        if after.lang() != before.lang() {
            crate::i18n::set(after.lang());
            // il profilo anti-fingerprinting dichiara la lingua: va rigenerato
            self.install_user_content();
        }
        if privacy::Categories::from_settings(&after) != privacy::Categories::from_settings(before) {
            self.rebuild_engine();
        }
        if after.global_privacy_control != before.global_privacy_control ||
            after.script_rules_json() != before.script_rules_json() ||
            after.fingerprint_mode != before.fingerprint_mode ||
            after.shield != before.shield
        {
            self.install_user_content();
        }

        if after.reduces_fingerprinting() != before.reduces_fingerprinting() {
            let ua = if after.reduces_fingerprinting() {
                common_user_agent()
            } else {
                servo::UserAgentPlatform::default().to_user_agent_string()
            };
            self.servo
                .set_preference("user_agent", servo::PrefValue::Str(ua));
        }
    }

    pub fn rebuild_engine(&mut self) {
        self.engine_ready = false;
        let categories = privacy::Categories::from_settings(&self.settings());
        let engine = self.shared.shield.borrow().engine.clone();
        let proxy = PROXY.with(|p| p.borrow().clone());
        privacy::spawn_engine_build(engine, categories, move || {
            if let Some(proxy) = proxy {
                let _ = proxy.send_event(AppEvent::EngineReady);
            }
        });
    }

    /// Script inseriti da Renvo in ogni pagina. Il gestore resta lo stesso per tutta la
    /// sessione: cambiando gli script, anche le schede già aperte li ricevono al prossimo
    /// caricamento, senza perdere la cronologia.
    fn install_user_content(&mut self) {
        let existing = self.shared.user_content.borrow().clone();
        let manager = existing.unwrap_or_else(|| Rc::new(UserContentManager::new(&self.servo)));
        for old in self.user_scripts.drain(..) {
            manager.remove_script(old);
        }
        let settings = self.settings().clone();
        // Piccole funzioni che Servo non ha ancora e che i siti chiamano senza controllare.
        let mut sources = vec![privacy::COMPAT_SCRIPT.to_owned()];
        if settings.global_privacy_control {
            sources.push(privacy::GPC_SCRIPT.to_owned());
        }
        if settings.shield && (settings.block_scripts || !settings.script_blocked_sites.is_empty()) {
            sources.push(privacy::script_block_script(&settings.script_rules_json()));
        }
        if settings.shield && settings.fingerprint_mode == crate::settings::FingerprintMode::Rigoroso {
            sources.push(privacy::farble_script(privacy::session_seed()));
        }
        // Solo per le prove: script in più eseguito prima della pagina (RENVO_PROBE_PRELUDE).
        if let Ok(prelude) = std::env::var("RENVO_PROBE_PRELUDE") {
            sources.insert(0, prelude);
        }
        for source in sources {
            let script = Rc::new(UserScript::new(source, None));
            manager.add_script(script.clone());
            self.user_scripts.push(script);
        }
        *self.shared.user_content.borrow_mut() = Some(manager);
    }

    pub fn reload_active(&mut self) {
        if let Some(webview) = self.active_webview() {
            webview.reload();
        } else if let Some(url) = self.active_tab().url.clone() {
            self.load_url(url);
        }
    }

    /// Sospende le schede in background ferme da troppo tempo: liberano tutta la memoria
    /// del motore e si ricaricano quando vengono riaperte.
    fn sleep_idle_tabs(&mut self) {
        let minutes = self.settings().sleep_tabs_after_min;
        if minutes == 0 {
            return;
        }
        let limit = Duration::from_secs(minutes as u64 * 60);
        for (index, tab) in self.tabs.iter_mut().enumerate() {
            if index == self.active || tab.last_active.elapsed() < limit {
                continue;
            }
            if let Some(webview) = tab.webview.take() {
                tab.url = webview.url().or(tab.url.take());
                tab.title = webview.page_title().unwrap_or_default();
                self.shared.shield.borrow_mut().pages.remove(&webview.id());
            }
        }
    }

    /// Registra nella cronologia le pagine caricate e aggiorna i titoli.
    fn record_history(&mut self) {
        if self.shared.private || !self.settings().remember_history {
            return;
        }
        for tab in &mut self.tabs {
            let Some(webview) = &tab.webview else { continue };
            let Some(url) = webview.url() else { continue };
            let title = webview.page_title().unwrap_or_default();
            if tab.recorded.as_ref() != Some(&url) {
                if matches!(webview.load_status(), LoadStatus::Complete) {
                    self.history.visit(&url, &title);
                    tab.recorded = Some(url);
                }
            } else {
                self.history.set_title(&url, &title);
            }
        }
    }

    /// Cancella cookie e archiviazione di un sito (lucchetto, "Dimentica il sito").
    pub fn clear_site(&self, host: &str) {
        if host.is_empty() {
            return;
        }
        let base = host.trim_start_matches("www.");
        self.servo.site_data_manager().clear_site_data(&[host, base], servo::StorageType::all());
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
        crate::icons::forget_all();
    }

    /// Chiede i suggerimenti al motore, se l'utente li vuole.
    pub fn request_suggestions(&mut self, query: &str) {
        let (on, engine) = {
            let s = self.settings();
            (s.search_suggestions && (!self.shared.private || s.suggest_in_private), s.search)
        };
        let query = query.trim();
        if !on || query.is_empty() || query.contains("://") || self.suggest.requested == query {
            return;
        }
        self.suggest.requested = query.to_owned();
        if self.remote.is_none() {
            let proxy = PROXY.with(|p| p.borrow().clone());
            self.remote = Some(crate::suggest::Remote::spawn(move |q, list| {
                if let Some(proxy) = &proxy {
                    let _ = proxy.send_event(AppEvent::Suggestions(q, list));
                }
            }));
        }
        if let Some(remote) = &self.remote {
            remote.request(engine, query);
        }
    }

    fn process_events(&mut self, ctx: &egui::Context) {
        self.record_history();
        let scripts: Vec<(WebView, String)> = std::mem::take(&mut *self.shared.scripts.borrow_mut());
        for (webview, script) in scripts {
            webview.evaluate_javascript(script, |_| {});
        }
        let events: Vec<UiEvent> = std::mem::take(&mut *self.shared.events.borrow_mut());
        for event in events {
            match event {
                UiEvent::OpenTab(webview) => {
                    let mut tab = Tab::empty();
                    tab.url = webview.url();
                    let switch = self.settings().switch_to_new_tabs;
                    if !switch {
                        webview.hide();
                    }
                    tab.webview = Some(webview);
                    let at = if self.settings().open_tabs_next { self.active + 1 } else { self.tabs.len() };
                    self.tabs.insert(at, tab);
                    if switch {
                        self.select_tab(at);
                    } else if at <= self.active {
                        self.active += 1;
                    }
                },
                UiEvent::CloseTab(id) => {
                    if let Some(index) = self.tab_index(id) {
                        self.close_tab(index);
                    }
                },
                UiEvent::PopupBlocked(id) => self.popup_notice = Some((id, Instant::now())),
                UiEvent::Control(id, control) => self.controls.push((id, control)),
                UiEvent::HideControl(control_id) => {
                    self.controls.retain(|(_, c)| c.id() != control_id);
                },
                UiEvent::Permission(id, request) => self.permissions.push((id, request)),
                UiEvent::Fullscreen(on) => {
                    self.fullscreen = on;
                    self.shared.window.set_fullscreen(
                        on.then_some(winit::window::Fullscreen::Borderless(None)),
                    );
                },
                UiEvent::Crashed(id, reason) => {
                    if let Some(index) = self.tab_index(id) {
                        self.tabs[index].crashed = Some(reason);
                    }
                },
                UiEvent::Load(webview, url) => webview.load(url),
                UiEvent::Replace(id, url) => {
                    if let Some(index) = self.tab_index(id) {
                        self.shared.forget(id);
                        let webview = delegate::build_webview(&self.shared, &self.servo, url.clone());
                        if index == self.active {
                            webview.show();
                            webview.set_focused(true);
                        } else {
                            webview.hide();
                        }
                        let tab = &mut self.tabs[index];
                        tab.url = Some(url);
                        tab.webview = Some(webview);
                    }
                },
                UiEvent::FaviconChanged(id) => {
                    if let Some(index) = self.tab_index(id) {
                        let tab = &mut self.tabs[index];
                        tab.favicon_host = tab.current_url().and_then(|u| u.host_str().map(str::to_owned));
                        let image = tab.webview.as_ref().and_then(|w| w.favicon().map(|img| ui::favicon_image(&img)));
                        if let (Some(img), Some(host)) = (&image, &tab.favicon_host) &&
                            !self.shared.private
                        {
                            crate::icons::remember(ctx, host, img);
                        }
                        let tab = &mut self.tabs[index];
                        tab.favicon = image.map(|img| ctx.load_texture(format!("fav-{id:?}"), img, Default::default()));
                    }
                },
            }
        }
        // Icona di un altro sito (es. Google dopo essere tornati alla pagina iniziale): via.
        for tab in &mut self.tabs {
            if tab.favicon.is_some() {
                let host = tab.current_url().and_then(|u| u.host_str().map(str::to_owned));
                if host.is_none() || host != tab.favicon_host {
                    tab.favicon = None;
                    tab.favicon_host = None;
                }
            }
        }
        if let Some((_, at)) = self.popup_notice &&
            at.elapsed() > Duration::from_secs(6)
        {
            self.popup_notice = None;
        }
        self.sync_location();
        let title = match self.active_tab().display_title() {
            t if t == "Nuova scheda" => "Renvo".to_owned(),
            t => format!("{t} - Renvo"),
        };
        self.shared.window.set_title(&title);
    }
}

thread_local! {
    static PROXY: RefCell<Option<EventLoopProxy<AppEvent>>> = const { RefCell::new(None) };
}

struct Running {
    window: Rc<Window>,
    window_rc: Rc<WindowRenderingContext>,
    egui: EguiGlow,
    browser: Browser,
    mouse: Cell<Point2D<f32, servo::DevicePixel>>,
    modifiers: ModifiersState,
    pointer_was_in_content: bool,
    last_maintenance: Instant,
    /// Il cursore mostra una freccia di ridimensionamento sul bordo della finestra.
    edge_cursor: bool,
    /// Prova dei siti: dove salvare l'immagine della finestra al prossimo disegno.
    capture: Option<std::path::PathBuf>,
    /// `shutdown` già eseguito: dopo `event_loop.exit()` winit può passare ancora da
    /// `about_to_wait`, e un secondo giro lanciava un secondo installer.
    shut_down: bool,
}

pub struct App {
    proxy: EventLoopProxy<AppEvent>,
    args: Args,
    running: Option<Running>,
}

/// Vero se Windows mostra questa sessione tramite desktop remoto.
fn remote_session() -> bool {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetSystemMetrics(index: i32) -> i32;
        }
        const SM_REMOTESESSION: i32 = 0x1000;
        // SAFETY: funzione di sola lettura, senza puntatori.
        unsafe { GetSystemMetrics(SM_REMOTESESSION) != 0 }
    }
    #[cfg(not(target_os = "windows"))]
    false
}

impl App {
    pub fn new(event_loop: &EventLoop<AppEvent>, args: Args) -> App {
        let proxy = event_loop.create_proxy();
        PROXY.with(|p| *p.borrow_mut() = Some(proxy.clone()));
        App {
            proxy,
            args,
            running: None,
        }
    }

    fn init(&mut self, event_loop: &ActiveEventLoop) {
        let probing = crate::probe::init();
        let mut settings = Settings::load();
        crate::i18n::set(settings.lang());
        if probing {
            settings.onboarded = true;
        }
        let private = self.args.private;

        let icon = image::load_from_memory(include_bytes!("../assets/icon-256.png"))
            .ok()
            .and_then(|img| {
                let img = img.to_rgba8();
                let (w, h) = img.dimensions();
                Icon::from_rgba(img.into_raw(), w, h).ok()
            });
        let attributes = Window::default_attributes()
            .with_title(if private { tr("Renvo, finestra anonima") } else { "Renvo" })
            .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 820.0))
            .with_min_inner_size(winit::dpi::LogicalSize::new(560.0, 400.0))
            .with_window_icon(icon)
            .with_theme(match settings.theme {
                theme::ThemeMode::System => None,
                t if t.is_dark() => Some(winit::window::Theme::Dark),
                _ => Some(winit::window::Theme::Light),
            })
            // niente barra del titolo di Windows: la barra delle schede fa da barra del titolo
            .with_decorations(false)
            .with_visible(false);
        #[cfg(target_os = "windows")]
        let attributes = {
            use winit::platform::windows::WindowAttributesExtWindows;
            attributes.with_undecorated_shadow(true)
        };
        // Solo per le prove: RENVO_SCREEN=2 apre la finestra sullo schermo DISPLAY2.
        let attributes = match std::env::var("RENVO_SCREEN").ok().and_then(|n| {
            event_loop.available_monitors().find(|m| m.name().is_some_and(|name| name.ends_with(&format!("DISPLAY{n}"))))
        }) {
            Some(m) => {
                let p = m.position();
                attributes.with_position(winit::dpi::PhysicalPosition::new(p.x + 60, p.y + 40))
            },
            None => attributes,
        };
        let window = Rc::new(event_loop.create_window(attributes).expect("finestra"));
        let system_dark = window.theme().is_none_or(|t| t == winit::window::Theme::Dark);

        let display = event_loop.display_handle().expect("display handle");
        let handle = window.window_handle().expect("window handle");
        let size = window.inner_size();
        // Accelerazione hardware spenta: Direct3D usa WARP, il renderer software di Windows.
        // Se la scheda video non riesce a creare il contesto, si riprova in software.
        // In desktop remoto e nelle macchine virtuali che lo usano (Windows Sandbox) la scheda
        // video accetta il contesto ma la finestra resta bianca: anche lì si disegna in software.
        if !settings.hardware_acceleration || remote_session() {
            // SAFETY: siamo all'avvio, prima che partano i thread che leggono l'ambiente.
            unsafe { std::env::set_var("RENVO_SOFTWARE_RENDER", "1") };
        }
        let context = WindowRenderingContext::new(display, handle, size).or_else(|error| {
            log::warn!("contesto hardware non disponibile ({error:?}), uso il rendering software");
            // SAFETY: come sopra, nessun altro thread legge l'ambiente in questo momento.
            unsafe { std::env::set_var("RENVO_SOFTWARE_RENDER", "1") };
            WindowRenderingContext::new(display, handle, size)
        });
        let window_rc = Rc::new(context.expect("contesto di rendering"));
        window_rc.make_current().expect("contesto corrente");
        let offscreen = Rc::new(window_rc.offscreen_context(size));

        // Stylo legge mask-image solo con questa preferenza, che Servo non espone: senza, le
        // regole delle icone a maschera spariscono e mask-fix.js non le trova.
        stylo_static_prefs::set_pref!("layout.css.masking.enabled", true);
        // Funzioni CSS che Stylo (il motore di stile di Firefox, usato da Servo) sa già leggere
        // e applicare da solo, ma che Servo lascia spente. Senza, il foglio o la regola che le
        // usa viene scartato per intero: @scope faceva perdere a Zalando tutti i colori e le
        // misure, :has() e :nth-child(… of …) fanno sparire menu e schede su molti siti.
        // Le proprietà accese qui sotto Servo le legge e, se non le sa disegnare, le ignora:
        // il resto della regola resta valido.
        stylo_static_prefs::set_pref!("layout.css.at-scope.enabled", true);
        stylo_static_prefs::set_pref!("layout.css.has-selector.enabled", true);
        stylo_static_prefs::set_pref!("layout.css.nth-child-of.enabled", true);
        stylo_static_prefs::set_pref!("layout.css.starting-style-at-rules.enabled", true);
        stylo_static_prefs::set_pref!("layout.css.text-wrap-style.balance.enabled", true);
        stylo_static_prefs::set_pref!("layout.css.text-wrap-style.pretty.enabled", true);
        stylo_static_prefs::set_pref!("layout.css.scrollbar-styling.enabled", true);
        stylo_static_prefs::set_pref!("layout.css.overscroll-behavior.enabled", true);
        stylo_static_prefs::set_pref!("layout.css.scroll-behavior.enabled", true);
        stylo_static_prefs::set_pref!("layout.css.light-dark.images.enabled", true);
        stylo_static_prefs::set_pref!("layout.css.word-break.break-word.enabled", true);
        stylo_static_prefs::set_pref!("layout.css.hyphens.enabled", true);

        // Servo: preferenze orientate a privacy e leggerezza.
        let mut prefs = Preferences::default();
        if settings.reduces_fingerprinting() {
            prefs.user_agent = common_user_agent();
        }
        // Funzioni che Servo tiene spente come "sperimentali" ma che i siti di oggi danno per
        // scontate: senza, Next.js, React e simili si fermano con un errore (es.
        // "IntersectionObserver is not defined"). Stesso elenco usato da servoshell con
        // --enable-experimental-web-platform-features, tranne WebGPU/WebXR.
        prefs.dom_intersection_observer_enabled = true;
        prefs.dom_indexeddb_enabled = true;
        prefs.dom_fontface_enabled = true;
        prefs.dom_adoptedstylesheet_enabled = true;
        prefs.dom_offscreen_canvas_enabled = true;
        prefs.dom_cookiestore_enabled = true;
        prefs.dom_exec_command_enabled = true;
        prefs.dom_storage_manager_api_enabled = true;
        prefs.dom_visual_viewport_enabled = true;
        prefs.dom_permissions_enabled = true;
        // Web Animations resta spento: in Servo 0.9 `element.animate()` restituisce un oggetto
        // senza `finished` e le librerie si fermano con un errore. Al suo posto c'è una versione
        // minima (assets/js/animate-lite.js) che porta subito allo stato finale.
        prefs.dom_web_animations_enabled = false;
        // Lingua chiesta ai siti (Accept-Language e navigator.language): quella dell'interfaccia.
        // Servo la legge una volta, quindi un cambio vale dal prossimo avvio.
        prefs.intl_locale_override = settings.lang().code().to_owned();
        prefs.dom_composition_event_enabled = true;
        prefs.layout_css_aspect_ratio_enabled = true;
        prefs.layout_css_backdrop_filter_enabled = true;
        prefs.layout_css_columns_enabled = true;
        prefs.layout_css_container_queries_enabled = true;
        prefs.layout_css_font_variations_enabled = true;
        prefs.layout_css_webkit_text_fill_color_enabled = true;
        prefs.dom_webrtc_enabled = false;
        prefs.dom_notification_enabled = false;
        prefs.dom_geolocation_enabled = false;
        let mut opts = Opts::default();
        if private {
            opts.temporary_storage = true;
            opts.config_dir = None;
        } else {
            let dir = settings::profile_dir();
            // "Elimina cookie e dati dei siti alla chiusura": il profilo si svuota prima che
            // Servo lo apra, così niente resta a metà se la chiusura è stata brusca.
            if settings.clear_on_exit {
                let _ = std::fs::remove_dir_all(&dir);
            }
            let _ = std::fs::create_dir_all(&dir);
            opts.config_dir = Some(dir);
        }
        // Pagine interne: renvo://novita, renvo://whats-new…
        let mut protocols = servo::protocol_handler::ProtocolRegistry::default();
        let _ = protocols.register(crate::internal::SCHEME, crate::internal::RenvoProtocol);
        let servo = ServoBuilder::default()
            .protocol_registry(protocols)
            .opts(opts)
            .preferences(prefs)
            .event_loop_waker(Box::new(Waker(self.proxy.clone())))
            .build();
        servo.setup_logging();

        let shared = Rc::new(Shared {
            window: window.clone(),
            offscreen: offscreen.clone(),
            settings: RefCell::new(settings.clone()),
            shield: RefCell::new(Shield::new(if private { Totals::default() } else { Totals::load() })),
            events: RefCell::new(Vec::new()),
            last_gesture: Cell::new(None),
            user_content: RefCell::new(None),
            private,
            scripts: Rc::new(RefCell::new(Vec::new())),
            animating: RefCell::new(Default::default()),
            https_pending: RefCell::new(Default::default()),
            http_only: RefCell::new(Default::default()),
            load_started: RefCell::new(Default::default()),
        });

        offscreen.make_current().expect("contesto corrente");
        let mut egui = EguiGlow::new(event_loop, offscreen.glow_gl_api(), None, None, false);
        egui.egui_ctx.set_fonts(theme::fonts());
        egui.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let palette = Palette::new(settings.theme.resolve(system_dark), settings.accent);
        palette.apply(&egui.egui_ctx);

        let logo = image::load_from_memory(include_bytes!("../assets/logo-96.png"))
            .ok()
            .map(|img| {
                let img = img.to_rgba8();
                let size = [img.width() as usize, img.height() as usize];
                egui.egui_ctx.load_texture(
                    "logo",
                    egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()),
                    egui::TextureOptions::LINEAR,
                )
            });

        let mut browser = Browser {
            servo,
            shared,
            tabs: vec![Tab::empty()],
            active: 0,
            location: String::new(),
            location_dirty: false,
            focus_location: true,
            webview_focused: false,
            clear_egui_focus: false,
            content_rect: egui::Rect::NOTHING,
            blocking_rects: Vec::new(),
            user_scripts: Vec::new(),
            modal: false,
            overlays: Overlays {
                onboarding: (!settings.onboarded && !private).then_some(0),
                // RENVO_OPEN_SETTINGS=n apre le impostazioni sulla sezione n (per le prove)
                settings: std::env::var("RENVO_OPEN_SETTINGS").is_ok(),
                settings_section: std::env::var("RENVO_OPEN_SETTINGS").ok().and_then(|v| v.parse().ok()).unwrap_or(0),
                ..Default::default()
            },
            controls: Vec::new(),
            permissions: Vec::new(),
            popup_notice: None,
            fullscreen: false,
            palette,
            palette_dirty: false,
            engine_ready: false,
            system_dark,
            quit: false,
            update_ready: None,
            update_relaunch: false,
            update_notice_closed: false,
            focus_address: false,
            history: if private { Default::default() } else { crate::suggest::History::load() },
            remote: None,
            suggest: Default::default(),
            ghosts: Vec::new(),
            tab_rects: Vec::new(),
            logo,
            new_tab_query: String::new(),
            prompt_buffers: Default::default(),
        };
        browser.install_user_content();
        browser.rebuild_engine();

        // Prima scheda: indirizzo da riga di comando, sessione precedente o pagina iniziale.
        let start: Vec<Url> = if let Some(arg) = &self.args.url {
            settings::resolve_input(arg, settings.search).into_iter().collect()
        } else if settings.restore_session && !private {
            settings.session.iter().filter_map(|u| Url::parse(u).ok()).collect()
        } else if let Some(home) = settings.home_url() {
            settings::resolve_input(&home, settings.search).into_iter().collect()
        } else {
            Vec::new()
        };
        for (i, url) in start.into_iter().enumerate() {
            if i == 0 {
                browser.load_url(url);
            } else {
                browser.new_tab(Some(url));
            }
        }
        if browser.tabs.len() > 1 {
            browser.select_tab(0);
        }

        // Primo avvio dopo un aggiornamento: le novità in una scheda in primo piano. Chi
        // arriva da una versione senza questo campo (0.3.3 o prima) ha già fatto la
        // configurazione iniziale; un'installazione nuova no.
        if !private {
            let previous = settings.last_version.clone();
            let updated = match &previous {
                Some(v) => crate::update::is_newer(crate::update::CURRENT, v),
                None => settings.onboarded,
            };
            if updated {
                let mut address = crate::internal::Page::WhatsNew.url();
                if let Some(v) = &previous {
                    address.push_str(&format!("?da={v}"));
                }
                if let Ok(url) = Url::parse(&address) {
                    browser.new_tab(Some(url));
                    browser.focus_location = false;
                }
            }
            if previous.as_deref() != Some(crate::update::CURRENT) {
                let mut s = browser.shared.settings.borrow_mut();
                s.last_version = Some(crate::update::CURRENT.to_owned());
                s.save();
            }
        }

        // Aggiornamento delle liste di filtri, senza bloccare l'avvio.
        if !private {
            let proxy = self.proxy.clone();
            let engine = browser.shared.shield.borrow().engine.clone();
            let level = privacy::Categories::from_settings(&settings);
            std::thread::Builder::new()
                .name("renvo-lists".into())
                .spawn(move || {
                    std::thread::sleep(Duration::from_secs(20));
                    if privacy::refresh_lists() {
                        privacy::spawn_engine_build(engine, level, move || {
                            let _ = proxy.send_event(AppEvent::EngineReady);
                        });
                    }
                })
                .ok();
        }

        // Aggiornamenti automatici (solo per Renvo installato e se l'utente non li ha spenti).
        crate::update::set_beta(settings.beta_updates);
        if settings.auto_update {
            let proxy = self.proxy.clone();
            crate::update::spawn(move |ready| {
                let _ = proxy.send_event(AppEvent::UpdateReady(ready));
            });
        }

        window.set_visible(true);
        window.request_redraw();
        self.running = Some(Running {
            window,
            window_rc,
            egui,
            browser,
            mouse: Cell::new(Point2D::zero()),
            modifiers: ModifiersState::empty(),
            pointer_was_in_content: false,
            edge_cursor: false,
            last_maintenance: Instant::now(),
            capture: None,
            shut_down: false,
        });
    }
}

impl Running {
    fn scale(&self) -> f32 {
        self.window.scale_factor() as f32
    }

    /// Posizione del mouse relativa alla pagina, in pixel del dispositivo.
    fn webview_point(&self) -> Point2D<f32, servo::DevicePixel> {
        let origin = self.browser.content_rect.min;
        let s = self.scale();
        let m = self.mouse.get();
        Point2D::new(m.x - origin.x * s, m.y - origin.y * s)
    }

    fn pointer_in_content(&self) -> bool {
        if self.browser.modal || self.browser.active_webview().is_none() {
            return false;
        }
        let s = self.scale();
        let m = self.mouse.get();
        let p = egui::pos2(m.x / s, m.y / s);
        self.browser.content_rect.contains(p) &&
            !self.browser.blocking_rects.iter().any(|r| r.contains(p))
    }

    fn redraw(&mut self) {
        let Running { window, window_rc, egui, browser, .. } = self;
        let _ = browser.shared.offscreen.make_current();
        if browser.palette_dirty {
            browser.palette.apply(&egui.egui_ctx);
            browser.palette_dirty = false;
        }
        browser.process_events(&egui.egui_ctx);

        let offscreen = browser.shared.offscreen.clone();
        egui.run(window, |ui| {
            ui::draw(browser, ui);

            if let Some(webview) = browser.active_webview() &&
                browser.active_tab().crashed.is_none()
            {
                let rect = browser.content_rect;
                let ppp = ui.ctx().pixels_per_point();
                let size = PhysicalSize::new(
                    (rect.width() * ppp).round().max(1.0) as u32,
                    (rect.height() * ppp).round().max(1.0) as u32,
                );
                let current = webview.size();
                if current.width as u32 != size.width || current.height as u32 != size.height {
                    webview.resize(size);
                }
                webview.paint();
                if let Some(render_to_parent) = offscreen.render_to_parent_callback() {
                    ui.ctx().layer_painter(egui::LayerId::background()).add(egui::PaintCallback {
                        rect,
                        callback: Arc::new(CallbackFn::new(move |info, painter| {
                            let clip = info.viewport_in_pixels();
                            let target = Rect::new(
                                Point2D::new(clip.left_px, clip.from_bottom_px),
                                Size2D::new(clip.width_px, clip.height_px),
                            );
                            render_to_parent(painter.gl(), target)
                        })),
                    });
                }
            }
        });

        window_rc.prepare_for_rendering();
        egui.paint(window);
        // Prove dell'interfaccia: RENVO_SHOT_DIR/shot.req contiene il nome del file da salvare.
        if self.capture.is_none() &&
            let Some(dir) = std::env::var_os("RENVO_SHOT_DIR").map(std::path::PathBuf::from) &&
            let Ok(name) = std::fs::read_to_string(dir.join("shot.req"))
        {
            let _ = std::fs::remove_file(dir.join("shot.req"));
            self.capture = Some(dir.join(name.trim()));
        }
        if let Some(path) = self.capture.take() {
            let size = window.inner_size();
            let rect = euclid::default::Box2D::from_size(Size2D::new(size.width as i32, size.height as i32));
            let text = match window_rc.read_to_image(euclid::Box2D::from_untyped(&rect)) {
                Some(img) => match img.save(&path) {
                    Ok(()) => path.display().to_string(),
                    Err(e) => format!("errore salvataggio: {e}"),
                },
                None => "lettura della finestra fallita".to_owned(),
            };
            crate::probe::shot_done(text);
        }
        window_rc.present();

        // Animazioni (caricamento, avvisi) e pagine che si stanno caricando.
        if browser.tabs.iter().any(|t| t.loading()) ||
            browser.popup_notice.is_some() ||
            egui.egui_ctx.has_requested_repaint()
        {
            window.request_redraw();
        }
    }

    /// Scorciatoie del browser, valide anche quando la pagina ha il fuoco.
    fn shortcut(&mut self, event: &winit::event::KeyEvent) -> bool {
        let keyboard = keyboard_event_from_winit(event, self.modifiers);
        let mods = keyboard.event.modifiers;
        let key = keyboard.event.key.clone();
        let ctrl = mods.contains(Modifiers::CONTROL);
        let shift = mods.contains(Modifiers::SHIFT);
        let alt = mods.contains(Modifiers::ALT);
        let b = &mut self.browser;
        let character = match &key {
            Key::Character(c) => c.to_lowercase(),
            _ => String::new(),
        };
        match (&key, ctrl, shift, alt) {
            (_, true, false, false) if character == "t" => b.new_tab(None),
            (_, true, false, false) if character == "n" => b.open_new_window(),
            (_, true, true, false) if character == "q" => b.quit = true,
            (Key::Named(NamedKey::Delete), true, true, false) => b.overlays.clear_dialog = true,
            (Key::Named(NamedKey::F11), false, false, false) => {
                let on = b.shared.window.fullscreen().is_none();
                b.shared.window.set_fullscreen(on.then_some(winit::window::Fullscreen::Borderless(None)));
            },
            (Key::Named(NamedKey::Home), false, false, true) => b.go_home(),
            (_, true, false, false) if character == "w" => b.close_tab(b.active),
            (_, true, true, false) if character == "p" => b.open_private_window(),
            (_, true, false, false) if character == "l" => b.focus_location = true,
            (_, false, false, true) if character == "d" => b.focus_location = true,
            (_, true, false, false) if character == "r" => b.reload_active(),
            (Key::Named(NamedKey::F5), false, _, false) => b.reload_active(),
            (Key::Named(NamedKey::F6), false, false, false) => b.focus_location = true,
            (Key::Named(NamedKey::Tab), true, false, false) => {
                let next = (b.active + 1) % b.tabs.len();
                b.select_tab(next);
            },
            (Key::Named(NamedKey::Tab), true, true, false) => {
                let prev = (b.active + b.tabs.len() - 1) % b.tabs.len();
                b.select_tab(prev);
            },
            (Key::Named(NamedKey::ArrowLeft), false, false, true) => {
                if let Some(w) = b.active_webview() {
                    w.go_back(1);
                }
            },
            (Key::Named(NamedKey::ArrowRight), false, false, true) => {
                if let Some(w) = b.active_webview() {
                    w.go_forward(1);
                }
            },
            (Key::Named(NamedKey::Escape), false, false, false) if b.fullscreen => {
                if let Some(w) = b.active_webview() {
                    w.exit_fullscreen();
                }
            },
            (_, true, false, false) if character == "+" || character == "=" => zoom(b, 0.1),
            (_, true, false, false) if character == "-" => zoom(b, -0.1),
            (_, true, false, false) if character == "0" => {
                if let Some(w) = b.active_webview() {
                    w.set_page_zoom(1.0);
                }
            },
            (_, true, false, false) if character.len() == 1 && ("1".."9").contains(&character.as_str()) || character == "9" => {
                let n: usize = character.parse().unwrap_or(1);
                let index = if n == 9 { b.tabs.len() - 1 } else { n - 1 };
                b.select_tab(index.min(b.tabs.len() - 1));
            },
            _ => return false,
        }
        if b.focus_location {
            b.webview_focused = false;
        }
        self.window.request_redraw();
        true
    }

    fn on_window_event(&mut self, event_loop: &ActiveEventLoop, event: WindowEvent) {
        match &event {
            WindowEvent::RedrawRequested => {
                self.redraw();
                return;
            },
            WindowEvent::CloseRequested => {
                self.shutdown();
                event_loop.exit();
                return;
            },
            WindowEvent::Resized(size) => {
                self.window_rc.resize(*size);
                self.window.request_redraw();
            },
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                for tab in &self.browser.tabs {
                    if let Some(w) = &tab.webview {
                        w.set_hidpi_scale_factor(Scale::new(*scale_factor as f32));
                    }
                }
            },
            WindowEvent::ModifiersChanged(m) => self.modifiers = m.state(),
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse.set(Point2D::new(position.x as f32, position.y as f32));
            },
            WindowEvent::Focused(focused) => {
                if let Some(w) = self.browser.active_webview() {
                    w.set_focused(*focused && self.browser.webview_focused);
                }
            },
            // File trascinati sulla finestra: ognuno in una scheda nuova.
            WindowEvent::DroppedFile(path) => {
                if let Some(url) = crate::viewer::url_for(path) {
                    self.browser.new_tab(Some(url));
                    self.window.request_redraw();
                }
            },
            WindowEvent::ThemeChanged(t) => {
                self.browser.system_theme_changed(*t == winit::window::Theme::Dark);
                self.window.request_redraw();
            },
            _ => {},
        }

        // Bordi della finestra: ridimensionamento con la finestra senza cornice.
        {
            match &event {
                WindowEvent::CursorMoved { .. } => {
                    if let Some(dir) = self.resize_edge() {
                        self.window.set_cursor(winit::window::CursorIcon::from(dir));
                        self.edge_cursor = true;
                        return;
                    } else if self.edge_cursor {
                        self.edge_cursor = false;
                        self.window.set_cursor(winit::window::CursorIcon::Default);
                    }
                },
                WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                    if let Some(dir) = self.resize_edge() {
                        let _ = self.window.drag_resize_window(dir);
                        return;
                    }
                },
                _ => {},
            }
        }

        if let WindowEvent::KeyboardInput { event: key, .. } = &event &&
            key.state == ElementState::Pressed &&
            !self.browser.modal &&
            self.shortcut(key)
        {
            return;
        }

        let in_content = self.pointer_in_content();
        let to_webview = match &event {
            WindowEvent::KeyboardInput { .. } | WindowEvent::Ime(_) => {
                self.browser.webview_focused && !self.browser.modal
            },
            WindowEvent::MouseInput { .. } | WindowEvent::MouseWheel { .. } => in_content,
            WindowEvent::CursorMoved { .. } => in_content || self.pointer_was_in_content,
            _ => false,
        };

        // egui vede sempre i movimenti del mouse (hover, chiusura dei menu); il resto solo se
        // l'evento non è per la pagina.
        let egui_sees = !to_webview || matches!(event, WindowEvent::CursorMoved { .. });
        if egui_sees {
            let response = self.egui.on_window_event(&self.window, &event);
            if response.repaint {
                self.window.request_redraw();
            }
        }

        if !to_webview {
            if let WindowEvent::MouseInput { state: ElementState::Pressed, .. } = event {
                self.browser.webview_focused = false;
                if let Some(w) = self.browser.active_webview() {
                    w.set_focused(false);
                }
            }
            return;
        }
        let Some(webview) = self.browser.active_webview() else { return };
        let point = self.webview_point();

        match event {
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed {
                    self.browser.shared.last_gesture.set(Some(Instant::now()));
                }
                let keyboard = keyboard_event_from_winit(&event, self.modifiers);
                webview.notify_input_event(InputEvent::Keyboard(keyboard));
            },
            WindowEvent::CursorMoved { .. } => {
                if in_content {
                    self.pointer_was_in_content = true;
                    webview.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(point.into())));
                } else {
                    self.pointer_was_in_content = false;
                    webview.notify_input_event(InputEvent::MouseLeftViewport(
                        MouseLeftViewportEvent::default(),
                    ));
                }
            },
            WindowEvent::MouseInput { state, button, .. } => {
                let b = &mut self.browser;
                if state == ElementState::Pressed {
                    b.webview_focused = true;
                    b.clear_egui_focus = true;
                    b.overlays.shield = false;
                    b.overlays.menu = false;
                    webview.set_focused(true);
                } else {
                    b.shared.last_gesture.set(Some(Instant::now()));
                }
                match button {
                    MouseButton::Back if state == ElementState::Pressed => {
                        webview.go_back(1);
                        return;
                    },
                    MouseButton::Forward if state == ElementState::Pressed => {
                        webview.go_forward(1);
                        return;
                    },
                    _ => {},
                }
                let button = match button {
                    MouseButton::Left => ServoMouseButton::Primary,
                    MouseButton::Right => ServoMouseButton::Secondary,
                    MouseButton::Middle => ServoMouseButton::Auxiliary,
                    MouseButton::Back => ServoMouseButton::Back,
                    MouseButton::Forward => ServoMouseButton::Forward,
                    MouseButton::Other(v) => ServoMouseButton::Other(v),
                };
                let action = match state {
                    ElementState::Pressed => MouseButtonAction::Down,
                    ElementState::Released => MouseButtonAction::Up,
                };
                webview.notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
                    action,
                    button,
                    point.into(),
                )));
            },
            WindowEvent::MouseWheel { delta, .. } => {
                let (x, y) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => ((x * LINE_HEIGHT) as f64, (y * LINE_HEIGHT) as f64),
                    MouseScrollDelta::PixelDelta(d) => (d.x, d.y),
                };
                if self.modifiers.control_key() {
                    zoom(&self.browser, if y > 0.0 { 0.1 } else { -0.1 });
                    return;
                }
                webview.notify_input_event(InputEvent::Wheel(WheelEvent::new(
                    WheelDelta { x, y, z: 0.0, mode: WheelMode::DeltaPixel },
                    DevicePoint::new(point.x, point.y).into(),
                    keyboard_modifiers_from_winit_modifiers(self.modifiers),
                )));
            },
            WindowEvent::Ime(ime) => {
                use servo::{CompositionEvent, CompositionState, ImeEvent};
                let event = match ime {
                    winit::event::Ime::Enabled => ImeEvent::Composition(CompositionEvent {
                        state: CompositionState::Start,
                        data: String::new(),
                    }),
                    winit::event::Ime::Preedit(text, _) => ImeEvent::Composition(CompositionEvent {
                        state: CompositionState::Update,
                        data: text,
                    }),
                    winit::event::Ime::Commit(text) => ImeEvent::Composition(CompositionEvent {
                        state: CompositionState::End,
                        data: text,
                    }),
                    winit::event::Ime::Disabled => ImeEvent::Dismissed,
                };
                webview.notify_input_event(InputEvent::Ime(event));
            },
            _ => {},
        }
    }

    /// Prove dell'interfaccia: comandi in RENVO_SHOT_DIR/input.req, uno per riga
    /// (`move x y`, `click x y`, `rclick x y`, `wheel righe`, `text parole`, `key Enter`),
    /// passati alla finestra come eventi veri. Coordinate in pixel fisici.
    fn scripted_input(&mut self, event_loop: &ActiveEventLoop) {
        let Some(dir) = std::env::var_os("RENVO_SHOT_DIR").map(std::path::PathBuf::from) else { return };
        let req = dir.join("input.req");
        let Ok(text) = std::fs::read_to_string(&req) else { return };
        let _ = std::fs::remove_file(&req);
        // SAFETY: DeviceId::dummy serve proprio a creare eventi sintetici.
        let device_id = unsafe { winit::event::DeviceId::dummy() };
        for line in text.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            let num = |i: usize| parts.get(i).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
            match parts.first().copied() {
                Some(cmd @ ("move" | "click" | "rclick" | "mclick")) => {
                    let position = winit::dpi::PhysicalPosition::new(num(1), num(2));
                    self.on_window_event(event_loop, WindowEvent::CursorMoved { device_id, position });
                    let button = match cmd {
                        "rclick" => Some(MouseButton::Right),
                        "mclick" => Some(MouseButton::Middle),
                        "click" => Some(MouseButton::Left),
                        _ => None,
                    };
                    if let Some(button) = button {
                        for state in [ElementState::Pressed, ElementState::Released] {
                            self.on_window_event(event_loop, WindowEvent::MouseInput { device_id, state, button });
                        }
                    }
                },
                Some(cmd @ ("press" | "release")) => {
                    let position = winit::dpi::PhysicalPosition::new(num(1), num(2));
                    self.on_window_event(event_loop, WindowEvent::CursorMoved { device_id, position });
                    let state = if cmd == "press" { ElementState::Pressed } else { ElementState::Released };
                    self.on_window_event(event_loop, WindowEvent::MouseInput { device_id, state, button: MouseButton::Left });
                },
                Some("wheel") => {
                    let delta = MouseScrollDelta::LineDelta(0.0, num(1) as f32);
                    let phase = winit::event::TouchPhase::Moved;
                    self.on_window_event(event_loop, WindowEvent::MouseWheel { device_id, delta, phase });
                },
                Some("text") => {
                    let t = line.trim_start().strip_prefix("text").unwrap_or("").trim_start().to_owned();
                    self.egui.egui_winit.egui_input_mut().events.push(egui::Event::Text(t));
                },
                Some("key") => {
                    let key = match parts.get(1).copied() {
                        Some("Enter") => egui::Key::Enter,
                        Some("Escape") => egui::Key::Escape,
                        Some("Tab") => egui::Key::Tab,
                        Some("Down") => egui::Key::ArrowDown,
                        _ => continue,
                    };
                    for pressed in [true, false] {
                        self.egui.egui_winit.egui_input_mut().events.push(egui::Event::Key {
                            key,
                            physical_key: None,
                            pressed,
                            repeat: false,
                            modifiers: egui::Modifiers::NONE,
                        });
                    }
                },
                _ => {},
            }
        }
        self.window.request_redraw();
    }

    fn maintenance(&mut self) {
        if self.last_maintenance.elapsed() < Duration::from_secs(30) {
            return;
        }
        self.last_maintenance = Instant::now();
        self.browser.sleep_idle_tabs();
        if !self.browser.shared.private {
            self.browser.shared.shield.borrow().totals.save();
            self.browser.history.save();
        }
    }

    /// Bordo della finestra sotto il mouse, per ridimensionare una finestra senza cornice.
    fn resize_edge(&self) -> Option<winit::window::ResizeDirection> {
        use winit::window::ResizeDirection as R;
        if self.window.is_maximized() || self.window.fullscreen().is_some() {
            return None;
        }
        let size = self.window.inner_size();
        let (w, h) = (size.width as f32, size.height as f32);
        let m = self.mouse.get();
        let edge = 5.0 * self.scale();
        let corner = 12.0 * self.scale();
        let (left, right, top, bottom) = (m.x < edge, m.x > w - edge, m.y < edge, m.y > h - edge);
        let (near_left, near_right, near_top, near_bottom) = (m.x < corner, m.x > w - corner, m.y < corner, m.y > h - corner);
        Some(match () {
            _ if (top && near_left) || (left && near_top) => R::NorthWest,
            _ if (top && near_right) || (right && near_top) => R::NorthEast,
            _ if (bottom && near_left) || (left && near_bottom) => R::SouthWest,
            _ if (bottom && near_right) || (right && near_bottom) => R::SouthEast,
            _ if left => R::West,
            _ if right => R::East,
            _ if top => R::North,
            _ if bottom => R::South,
            _ => return None,
        })
    }

    fn shutdown(&mut self) {
        if std::mem::replace(&mut self.shut_down, true) {
            return;
        }
        if self.browser.update_relaunch || self.browser.settings().auto_update {
            if let Some(ready) = self.browser.update_ready.take() {
                crate::update::apply(&ready, self.browser.update_relaunch);
            }
        }
        if self.browser.settings().clear_on_exit {
            self.browser.clear_browsing_data();
        }
        let b = &self.browser;
        if b.shared.private {
            return;
        }
        b.shared.shield.borrow().totals.save();
        self.browser.history.save();
        let b = &self.browser;
        let session: Vec<String> = b
            .tabs
            .iter()
            .filter_map(|t| t.current_url())
            .filter(|u| matches!(u.scheme(), "http" | "https"))
            .map(|u| u.to_string())
            .collect();
        b.shared.settings.borrow_mut().session = session;
        b.shared.save_settings();
    }
}

fn zoom(browser: &Browser, delta: f32) {
    if let Some(w) = browser.active_webview() {
        let z = (w.page_zoom() + delta).clamp(0.3, 3.0);
        w.set_page_zoom(z);
    }
}

impl ApplicationHandler<AppEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_none() {
            self.init(event_loop);
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, event: AppEvent) {
        let Some(running) = &mut self.running else { return };
        match event {
            AppEvent::Wake => running.browser.servo.spin_event_loop(),
            AppEvent::EngineReady => {
                running.browser.engine_ready = true;
                running.window.request_redraw();
            },
            AppEvent::UpdateReady(ready) => {
                running.browser.update_ready = Some(ready);
                running.browser.update_notice_closed = false;
                running.window.request_redraw();
            },
            AppEvent::Suggestions(query, list) => {
                let s = &mut running.browser.suggest;
                s.remote_query = query;
                s.remote = list;
                running.window.request_redraw();
            },
        }
        if !running.browser.shared.events.borrow().is_empty() {
            running.window.request_redraw();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(running) = &mut self.running else { return };
        running.browser.servo.spin_event_loop();
        running.on_window_event(event_loop, event);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let mut idle = Duration::from_secs(30);
        if let Some(running) = &mut self.running {
            running.maintenance();
            if std::env::var_os("RENVO_SHOT_DIR").is_some() {
                running.scripted_input(event_loop);
                idle = Duration::from_millis(100);
            }
            if crate::probe::active() {
                running.browser.servo.spin_event_loop();
                match crate::probe::tick(running.browser.active_webview()) {
                    crate::probe::Action::Load(url) => running.browser.navigate(&url),
                    // Chiusura normale: Servo salva cookie e dati dei siti, così una prova può
                    // ripartire dal profilo lasciato dalla precedente (consenso, accessi).
                    crate::probe::Action::Quit => running.browser.quit = true,
                    crate::probe::Action::Capture(path) => running.capture = Some(path),
                    crate::probe::Action::None => {},
                }
                running.window.request_redraw();
                idle = Duration::from_millis(200);
            }
            if running.browser.quit {
                running.shutdown();
                event_loop.exit();
                return;
            }
        }
        // HTTPS che non risponde: dopo qualche secondo si torna all'HTTP.
        if let Some(running) = &mut self.running {
            let shared = running.browser.shared.clone();
            let expired: Vec<(WebViewId, String)> = shared
                .https_pending
                .borrow()
                .iter()
                .filter(|(_, (_, t))| t.elapsed() >= delegate::HTTPS_FALLBACK_AFTER)
                .map(|(id, (u, _))| (*id, u.host_str().unwrap_or_default().to_owned()))
                .collect();
            for (id, host) in expired {
                let webview = running.browser.tabs.iter().filter_map(|t| t.webview.clone()).find(|w| w.id() == id);
                match webview {
                    // Ha già iniziato a ricevere la pagina: HTTPS funziona, è solo lento.
                    Some(w) if w.url().is_some_and(|u| u.scheme() == "https" && u.host_str() == Some(host.as_str())) &&
                        !matches!(w.load_status(), LoadStatus::Started) => {
                        shared.https_pending.borrow_mut().remove(&id);
                    },
                    Some(w) => shared.https_fallback(&w),
                    None => {
                        shared.https_pending.borrow_mut().remove(&id);
                    },
                }
            }
            if !shared.events.borrow().is_empty() {
                running.window.request_redraw();
            }
            if !shared.https_pending.borrow().is_empty() {
                idle = idle.min(Duration::from_millis(250));
            }
        }

        // Una pagina che anima (requestAnimationFrame, transizioni CSS, GSAP...) va fatta
        // avanzare a ritmo di frame: Servo lo chiede con notify_animating_changed.
        if let Some(running) = &mut self.running {
            let active = running.browser.active_webview().map(|w| w.id());
            let animating = active.is_some_and(|id| running.browser.shared.animating.borrow().contains(&id));
            if animating {
                running.browser.servo.spin_event_loop();
                running.window.request_redraw();
                event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + FRAME));
                return;
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + idle));
    }
}
