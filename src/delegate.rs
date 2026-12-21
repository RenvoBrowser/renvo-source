//! Il ponte con Servo: stato condiviso fra motore e interfaccia, e le decisioni di privacy
//! prese per ogni richiesta, ogni pop-up e ogni caricamento di pagina.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use euclid::Scale;
use servo::{
    Cursor, EmbedderControl, EmbedderControlId, JSValue, LoadStatus, OffscreenRenderingContext,
    PermissionRequest, RenderingContext, Servo, UserContentManager, WebResourceLoad,
    WebResourceResponse, WebView, WebViewBuilder, WebViewDelegate, WebViewId,
};
use url::Url;
use winit::window::{CursorIcon, Window};

use crate::privacy::{self, Shield};
use crate::settings::{self, Settings};

/// Quanto dura un "gesto dell'utente" (clic o tasto) ai fini dei pop-up.
const GESTURE_WINDOW: Duration = Duration::from_millis(1500);

pub enum UiEvent {
    OpenTab(WebView),
    CloseTab(WebViewId),
    PopupBlocked(WebViewId),
    Control(WebViewId, EmbedderControl),
    HideControl(EmbedderControlId),
    Permission(WebViewId, PermissionRequest),
    Fullscreen(bool),
    Crashed(WebViewId, String),
    FaviconChanged(WebViewId),
    /// Navigazione rimandata: non si chiama Servo dall'interno dei suoi callback.
    Load(WebView, Url),
    /// Come Load, ma con un motore nuovo per la scheda: serve quando la navigazione in corso
    /// è appesa a una connessione che non risponde e Servo ignorerebbe la nuova.
    Replace(WebViewId, Url),
}

/// Script da eseguire nel ciclo principale, fuori dai callback di Servo.
pub type ScriptQueue = Rc<RefCell<Vec<(WebView, String)>>>;

pub struct Shared {
    pub window: Rc<Window>,
    pub offscreen: Rc<OffscreenRenderingContext>,
    pub settings: RefCell<Settings>,
    pub shield: RefCell<Shield>,
    pub events: RefCell<Vec<UiEvent>>,
    pub last_gesture: Cell<Option<Instant>>,
    pub user_content: RefCell<Option<Rc<UserContentManager>>>,
    pub private: bool,
    pub scripts: ScriptQueue,
    /// Schede che stanno animando: finché ce n'è una, il ciclo principale gira a ritmo di frame.
    pub animating: RefCell<std::collections::HashSet<WebViewId>>,
    /// Pagine portate su HTTPS in attesa di sapere se HTTPS risponde: indirizzo HTTP
    /// originale e momento del tentativo. Se HTTPS fallisce si torna all'HTTP (come Firefox).
    pub https_pending: RefCell<std::collections::HashMap<WebViewId, (Url, Instant)>>,
    /// Siti che in questa sessione hanno risposto solo in HTTP: niente più tentativi HTTPS.
    pub http_only: RefCell<std::collections::HashSet<String>>,
    /// Navigazioni partite e non ancora arrivate alla prima risposta.
    pub load_started: RefCell<std::collections::HashMap<WebViewId, Instant>>,
}

/// Oltre questo tempo senza risposta una navigazione si considera appesa.
pub const STUCK_AFTER: Duration = Duration::from_millis(1500);

/// Quanto aspettare la risposta HTTPS prima di tornare all'HTTP.
pub const HTTPS_FALLBACK_AFTER: Duration = Duration::from_secs(3);

/// Titoli delle pagine di errore interne di Servo (rete e certificato).
fn is_servo_error_page(webview: &WebView) -> bool {
    matches!(
        webview.page_title().as_deref(),
        Some("Error loading page") | Some("Certificate error")
    )
}

impl Shared {
    /// Torna all'HTTP per una pagina il cui tentativo HTTPS è fallito o non risponde.
    pub fn https_fallback(&self, webview: &WebView) {
        let Some((http, _)) = self.https_pending.borrow_mut().remove(&webview.id()) else {
            return;
        };
        // Si ricorda il dominio senza "www.", così vale anche per i sottodomini.
        let host = http.host_str().unwrap_or_default().trim_start_matches("www.").to_owned();
        crate::probe::event(format!("https fallito, torno a {http}"));
        self.http_only.borrow_mut().insert(host);
        {
            let mut shield = self.shield.borrow_mut();
            let page = shield.page(webview.id());
            page.upgraded_to_https = false;
        }
        self.push(UiEvent::Replace(webview.id(), http));
    }

    /// La scheda aspetta da troppo una risposta che non arriva.
    pub fn is_stuck(&self, id: WebViewId) -> bool {
        self.load_started.borrow().get(&id).is_some_and(|t| t.elapsed() >= STUCK_AFTER)
    }

    /// Dimentica lo stato legato a una scheda chiusa o sostituita.
    pub fn forget(&self, id: WebViewId) {
        self.load_started.borrow_mut().remove(&id);
        self.animating.borrow_mut().remove(&id);
        self.https_pending.borrow_mut().remove(&id);
    }

    fn push(&self, event: UiEvent) {
        self.events.borrow_mut().push(event);
        self.window.request_redraw();
    }

    fn recent_gesture(&self) -> bool {
        self.last_gesture
            .get()
            .is_some_and(|t| t.elapsed() < GESTURE_WINDOW)
    }

    pub fn save_settings(&self) {
        self.settings.borrow().save();
    }
}

/// Crea una scheda con tutte le impostazioni di Renvo applicate.
pub fn build_webview(shared: &Rc<Shared>, servo: &Servo, url: Url) -> WebView {
    let rendering_context: Rc<dyn RenderingContext> = shared.offscreen.clone();
    let mut builder = WebViewBuilder::new(servo, rendering_context)
        .url(url)
        .hidpi_scale_factor(Scale::new(shared.window.scale_factor() as f32))
        .delegate(shared.clone());
    if let Some(ucm) = shared.user_content.borrow().clone() {
        builder = builder.user_content_manager(ucm);
    }
    let webview = builder.build();
    let zoom = shared.settings.borrow().default_zoom;
    if (zoom - 1.0).abs() > 0.01 {
        webview.set_page_zoom(zoom);
    }
    webview
}

/// Nome del permesso nelle impostazioni (vedi `settings::PERMISSIONS`).
pub fn permission_key(feature: servo::PermissionFeature) -> Option<&'static str> {
    use servo::PermissionFeature as F;
    Some(match feature {
        F::Geolocation => "location",
        F::Camera => "camera",
        F::Microphone => "microphone",
        F::Notifications | F::Push => "notifications",
        _ => return None,
    })
}

fn cursor_icon(cursor: Cursor) -> Option<CursorIcon> {
    Some(match cursor {
        Cursor::None => return None,
        Cursor::Default => CursorIcon::Default,
        Cursor::Pointer => CursorIcon::Pointer,
        Cursor::ContextMenu => CursorIcon::ContextMenu,
        Cursor::Help => CursorIcon::Help,
        Cursor::Progress => CursorIcon::Progress,
        Cursor::Wait => CursorIcon::Wait,
        Cursor::Cell => CursorIcon::Cell,
        Cursor::Crosshair => CursorIcon::Crosshair,
        Cursor::Text => CursorIcon::Text,
        Cursor::VerticalText => CursorIcon::VerticalText,
        Cursor::Alias => CursorIcon::Alias,
        Cursor::Copy => CursorIcon::Copy,
        Cursor::Move => CursorIcon::Move,
        Cursor::NoDrop => CursorIcon::NoDrop,
        Cursor::NotAllowed => CursorIcon::NotAllowed,
        Cursor::Grab => CursorIcon::Grab,
        Cursor::Grabbing => CursorIcon::Grabbing,
        Cursor::EResize => CursorIcon::EResize,
        Cursor::NResize => CursorIcon::NResize,
        Cursor::NeResize => CursorIcon::NeResize,
        Cursor::NwResize => CursorIcon::NwResize,
        Cursor::SResize => CursorIcon::SResize,
        Cursor::SeResize => CursorIcon::SeResize,
        Cursor::SwResize => CursorIcon::SwResize,
        Cursor::WResize => CursorIcon::WResize,
        Cursor::EwResize => CursorIcon::EwResize,
        Cursor::NsResize => CursorIcon::NsResize,
        Cursor::NeswResize => CursorIcon::NeswResize,
        Cursor::NwseResize => CursorIcon::NwseResize,
        Cursor::ColResize => CursorIcon::ColResize,
        Cursor::RowResize => CursorIcon::RowResize,
        Cursor::AllScroll => CursorIcon::AllScroll,
        Cursor::ZoomIn => CursorIcon::ZoomIn,
        Cursor::ZoomOut => CursorIcon::ZoomOut,
    })
}

impl Shared {
    /// Nasconde gli elementi pubblicitari con i filtri cosmetici delle liste.
    fn apply_cosmetics(&self, webview: &WebView, status: LoadStatus) {
        let settings = self.settings.borrow();
        if !settings.cosmetic_filtering || !settings.blocks_ads() {
            return;
        }
        let Some(url) = webview.url() else { return };
        if !matches!(url.scheme(), "http" | "https") ||
            !settings.shield_on_for(url.host_str().unwrap_or_default())
        {
            return;
        }
        drop(settings);
        let Some(engine) = self.shield.borrow().engine() else {
            return;
        };
        let resources = engine.url_cosmetic_resources(url.as_str());
        match status {
            LoadStatus::HeadParsed => {
                let selectors: Vec<String> = resources.hide_selectors.into_iter().collect();
                if let Some(script) = privacy::hide_selectors_script(&selectors, "specific") {
                    self.scripts.borrow_mut().push((webview.clone(), script));
                    self.window.request_redraw();
                }
            },
            LoadStatus::Complete => {
                if resources.generichide {
                    return;
                }
                let exceptions = resources.exceptions;
                let target = webview.clone();
                let queue = self.scripts.clone();
                let window = self.window.clone();
                webview.evaluate_javascript(privacy::COLLECT_CLASSES_SCRIPT, move |result| {
                    let Ok(JSValue::String(json)) = result else { return };
                    #[derive(serde::Deserialize)]
                    struct Found {
                        c: Vec<String>,
                        i: Vec<String>,
                    }
                    let Ok(found) = serde_json::from_str::<Found>(&json) else { return };
                    let selectors = engine.hidden_class_id_selectors(found.c, found.i, &exceptions);
                    if let Some(script) = privacy::hide_selectors_script(&selectors, "generic") {
                        queue.borrow_mut().push((target, script));
                        window.request_redraw();
                    }
                });
            },
            _ => {},
        }
    }
}

impl WebViewDelegate for Shared {
    fn notify_new_frame_ready(&self, _: WebView) {
        self.window.request_redraw();
    }

    fn notify_animating_changed(&self, webview: WebView, animating: bool) {
        let mut set = self.animating.borrow_mut();
        if animating {
            set.insert(webview.id());
        } else {
            set.remove(&webview.id());
        }
        drop(set);
        self.window.request_redraw();
    }

    fn notify_url_changed(&self, _: WebView, _: Url) {
        self.window.request_redraw();
    }

    fn notify_page_title_changed(&self, _: WebView, _: Option<String>) {
        self.window.request_redraw();
    }

    fn notify_status_text_changed(&self, _: WebView, _: Option<String>) {
        self.window.request_redraw();
    }

    fn notify_history_changed(&self, _: WebView, _: Vec<Url>, _: usize) {
        self.window.request_redraw();
    }

    fn notify_favicon_changed(&self, webview: WebView) {
        self.push(UiEvent::FaviconChanged(webview.id()));
    }

    fn notify_load_status_changed(&self, webview: WebView, status: LoadStatus) {
        crate::probe::status(status);
        if status == LoadStatus::Started {
            self.load_started.borrow_mut().insert(webview.id(), Instant::now());
        } else {
            self.load_started.borrow_mut().remove(&webview.id());
        }
        let pending_host = self
            .https_pending
            .borrow()
            .get(&webview.id())
            .map(|(u, _)| u.host_str().unwrap_or_default().to_owned());
        if let Some(pending_host) = pending_host {
            // Solo la pagina HTTPS di quel sito conta, non quella che c'era prima.
            let https = webview
                .url()
                .is_some_and(|u| u.scheme() == "https" && u.host_str() == Some(pending_host.as_str()));
            if https && is_servo_error_page(&webview) {
                self.https_fallback(&webview);
            } else if https && status != LoadStatus::Started {
                // HTTPS ha risposto con una pagina vera.
                self.https_pending.borrow_mut().remove(&webview.id());
            }
        }
        self.apply_cosmetics(&webview, status);
        self.window.request_redraw();
    }

    fn notify_cursor_changed(&self, _: WebView, cursor: Cursor) {
        match cursor_icon(cursor) {
            Some(icon) => {
                self.window.set_cursor_visible(true);
                self.window.set_cursor(icon);
            },
            None => self.window.set_cursor_visible(false),
        }
    }

    fn notify_closed(&self, webview: WebView) {
        self.push(UiEvent::CloseTab(webview.id()));
    }

    fn notify_crashed(&self, webview: WebView, reason: String, _: Option<String>) {
        crate::probe::event(format!("CRASH {reason}"));
        self.push(UiEvent::Crashed(webview.id(), reason));
    }

    fn notify_fullscreen_state_changed(&self, _: WebView, fullscreen: bool) {
        self.push(UiEvent::Fullscreen(fullscreen));
    }

    fn request_create_new(&self, parent: WebView, request: servo::CreateNewWebViewRequest) {
        let opener = parent.url();
        let host = opener
            .as_ref()
            .and_then(|u| u.host_str())
            .unwrap_or_default()
            .to_owned();
        let settings = self.settings.borrow();
        let site_allowed = settings.popups_allowed_for(&host);
        let shield_on = settings.shield_on_for(&host);
        drop(settings);

        // Senza un clic o un tasto recente, un pop-up è quasi sempre pubblicità.
        if !site_allowed && !self.recent_gesture() {
            let mut shield = self.shield.borrow_mut();
            shield.page(parent.id()).popups_blocked += 1;
            shield.totals.popups += 1;
            drop(shield);
            self.push(UiEvent::PopupBlocked(parent.id()));
            return;
        }

        let rendering_context: Rc<dyn RenderingContext> = self.offscreen.clone();
        let mut builder = request
            .builder(rendering_context)
            .delegate(parent.delegate())
            .hidpi_scale_factor(Scale::new(self.window.scale_factor() as f32));
        if let Some(ucm) = self.user_content.borrow().clone() {
            builder = builder.user_content_manager(ucm);
        }
        let webview = builder.build();

        // Anche un pop-up aperto con un clic viene chiuso se punta a una rete pubblicitaria.
        if shield_on && !site_allowed {
            self.shield.borrow_mut().pending_popups.insert(
                webview.id(),
                opener.map(|u| u.to_string()).unwrap_or_default(),
            );
        }
        self.push(UiEvent::OpenTab(webview));
    }

    fn load_web_resource(&self, webview: WebView, load: WebResourceLoad) {
        let request = load.request();
        let url = request.url.as_url().clone();
        let is_main = request.is_for_main_frame;
        let is_get = request.method.as_str() == "GET";

        if is_main {
            crate::probe::event(format!(
                "main {} {}{}",
                request.method.as_str(),
                url,
                if request.is_redirect { " (redirect)" } else { "" }
            ));
            // Pop-up partito da un clic: controllo della destinazione.
            let opener = self.shield.borrow_mut().pending_popups.remove(&webview.id());
            if let Some(opener) = opener &&
                self.shield.borrow().popup_is_ad(&url, &opener)
            {
                {
                    let mut shield = self.shield.borrow_mut();
                    shield.totals.popups += 1;
                }
                load.intercept(WebResourceResponse::new(url)).cancel();
                self.push(UiEvent::CloseTab(webview.id()));
                return;
            }

            let settings = self.settings.borrow();
            let host = url.host_str().unwrap_or_default().to_owned();

            // HTTP → HTTPS per gli indirizzi pubblici.
            if is_get &&
                settings.https_upgrade(self.private) &&
                url.scheme() == "http" &&
                !settings::is_local_host(&host) &&
                !settings.http_sites.contains(&host) &&
                !self
                    .http_only
                    .borrow()
                    .iter()
                    .any(|h| host == *h || host.ends_with(&format!(".{h}")))
            {
                let mut secure = url.clone();
                if secure.set_scheme("https").is_ok() {
                    if secure.port() == Some(80) {
                        let _ = secure.set_port(None);
                    }
                    drop(settings);
                    {
                        let mut shield = self.shield.borrow_mut();
                        let page = shield.page(webview.id());
                        page.host = host;
                        page.upgraded_to_https = true;
                        shield.totals.upgrades += 1;
                    }
                    crate::probe::event(format!("upgrade https -> {secure}"));
                    self.https_pending
                        .borrow_mut()
                        .insert(webview.id(), (url.clone(), Instant::now()));
                    load.intercept(WebResourceResponse::new(url)).cancel();
                    self.push(UiEvent::Load(webview, secure));
                    return;
                }
            }

            // Parametri di tracciamento nell'indirizzo.
            if is_get && settings.strip_tracking_params && settings.shield_on_for(&host) {
                if let Some((clean, removed)) = privacy::strip_tracking(&url) {
                    drop(settings);
                    {
                        let mut shield = self.shield.borrow_mut();
                        let page = shield.page(webview.id());
                        page.host = host;
                        page.params_removed += removed;
                        shield.totals.params += removed as u64;
                    }
                    crate::probe::event(format!("strip params -> {clean}"));
                    load.intercept(WebResourceResponse::new(url)).cancel();
                    self.push(UiEvent::Load(webview, clean));
                    return;
                }
            }
            drop(settings);

            if !request.is_redirect {
                self.shield.borrow_mut().begin_page(webview.id(), &url);
            }
            return;
        }

        // Richieste secondarie: tracker e pubblicità.
        let Some(source) = webview.url() else { return };
        // JavaScript bloccato per il sito della pagina (scudo, come in Brave).
        let is_script = matches!(
            format!("{:?}", request.destination).as_str(),
            "Script" | "Worker" | "SharedWorker" | "ServiceWorker" | "AudioWorklet" | "PaintWorklet"
        );
        if is_script &&
            self.settings
                .borrow()
                .scripts_blocked_for(source.host_str().unwrap_or_default())
        {
            self.shield.borrow_mut().record_script_block(webview.id());
            load.intercept(WebResourceResponse::new(url)).cancel();
            return;
        }
        let request_type = privacy::request_type(&format!("{:?}", request.destination));
        let block = {
            let settings = self.settings.borrow();
            self.shield
                .borrow()
                .should_block(&settings, &url, &source, request_type)
        };
        if block {
            crate::probe::blocked(url.as_str());
            self.shield.borrow_mut().record_block(webview.id(), &url);
            load.intercept(WebResourceResponse::new(url)).cancel();
            self.window.request_redraw();
        }
    }

    fn show_console_message(&self, _: WebView, level: servo::ConsoleLogLevel, message: String) {
        crate::probe::console(&format!("{level:?}"), &message);
    }

    fn show_embedder_control(&self, webview: WebView, control: EmbedderControl) {
        self.push(UiEvent::Control(webview.id(), control));
    }

    fn hide_embedder_control(&self, _: WebView, id: EmbedderControlId) {
        self.push(UiEvent::HideControl(id));
    }

    fn request_permission(&self, webview: WebView, request: PermissionRequest) {
        let Some(key) = permission_key(request.feature()) else {
            // Funzioni che Renvo non espone nelle impostazioni: si chiede ogni volta.
            self.push(UiEvent::Permission(webview.id(), request));
            return;
        };
        let host = webview
            .url()
            .and_then(|u| u.host_str().map(str::to_owned))
            .unwrap_or_default();
        let settings = self.settings.borrow();
        match settings.site_permission(&host, key) {
            Some(true) => request.allow(),
            Some(false) => request.deny(),
            None if settings.block_new_requests.contains(key) => request.deny(),
            None => {
                drop(settings);
                self.push(UiEvent::Permission(webview.id(), request));
            },
        }
    }
}
