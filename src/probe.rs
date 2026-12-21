//! Modalità di prova dei siti: `RENVO_PROBE=<file con un indirizzo per riga>` e
//! `RENVO_PROBE_OUT=<cartella>`. Renvo apre gli indirizzi uno alla volta nella stessa scheda,
//! aspetta il caricamento, misura la pagina con uno script, fa uno screenshot e scrive
//! `report.jsonl` con eventi di rete, blocchi, messaggi della console ed esito.
//! Finita la lista, Renvo si chiude da solo.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use servo::{JSValue, LoadStatus, WebView};

const LOAD_TIMEOUT: Duration = Duration::from_secs(30);
/// Attesa dopo il caricamento prima della misura (RENVO_PROBE_SETTLE, secondi).
fn settle() -> Duration {
    std::env::var("RENVO_PROBE_SETTLE")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .map(Duration::from_secs_f32)
        .unwrap_or(Duration::from_secs(3))
}

/// Conta i requestAnimationFrame: dice se le animazioni della pagina girano fluide.
const RAF_SCRIPT: &str = "window.__renvoRaf={n:0,t:performance.now()};(function f(){window.__renvoRaf.n++;requestAnimationFrame(f)})();";
const MEASURE_TIMEOUT: Duration = Duration::from_secs(10);

const MEASURE_SCRIPT: &str = r#"(function(){try{
var b=document.body, t=(b&&b.innerText)||'';
var vis=0; if(b){var r=b.getBoundingClientRect(); vis=Math.round(r.width)+'x'+Math.round(r.height);}
return JSON.stringify({title:document.title, ready:document.readyState, href:location.href,
 text:t.length, els:document.getElementsByTagName('*').length, imgs:document.images.length,
 scripts:document.scripts.length,
 fps: window.__renvoRaf ? Math.round(window.__renvoRaf.n*1000/(performance.now()-window.__renvoRaf.t)) : null,
 height:document.documentElement.scrollHeight, body:vis,
 snippet:t.replace(/\s+/g,' ').slice(0,240)});
}catch(e){return JSON.stringify({error:String(e)})}})()"#;

#[derive(PartialEq)]
enum Stage {
    Loading,
    Measuring,
}

struct Current {
    index: usize,
    url: String,
    started: Instant,
    complete_at: Option<Instant>,
    measure_started: Option<Instant>,
    raf_started: bool,
    stage: Stage,
    events: Vec<String>,
    console: Vec<String>,
    blocked: Vec<String>,
    measure: Option<String>,
    shot: Option<String>,
    statuses: Vec<String>,
}

struct Probe {
    queue: VecDeque<String>,
    out: PathBuf,
    next_index: usize,
    current: Option<Current>,
}

thread_local! {
    static PROBE: RefCell<Option<Probe>> = const { RefCell::new(None) };
}

/// Prepara la prova se `RENVO_PROBE` è impostata. Restituisce true se è attiva.
pub fn init() -> bool {
    let Ok(list) = std::env::var("RENVO_PROBE") else {
        return false;
    };
    let Ok(text) = std::fs::read_to_string(&list) else {
        return false;
    };
    let queue: VecDeque<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        // Un file del computer si apre come se fosse trascinato sulla finestra.
        .map(|l| match std::path::Path::new(l).is_file() {
            true => crate::viewer::url_for(std::path::Path::new(l)).map(|u| u.to_string()).unwrap_or_else(|| l.to_owned()),
            false => l.to_owned(),
        })
        .collect();
    let out = std::env::var("RENVO_PROBE_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("renvo-probe"));
    let _ = std::fs::create_dir_all(&out);
    let _ = std::fs::remove_file(out.join("report.jsonl"));
    PROBE.with(|p| {
        *p.borrow_mut() = Some(Probe {
            queue,
            out,
            next_index: 1,
            current: None,
        })
    });
    true
}

pub fn active() -> bool {
    PROBE.with(|p| p.borrow().is_some())
}

fn with_current(f: impl FnOnce(&mut Current, f32)) {
    PROBE.with(|p| {
        if let Ok(mut p) = p.try_borrow_mut() &&
            let Some(probe) = p.as_mut() &&
            let Some(cur) = probe.current.as_mut()
        {
            let t = cur.started.elapsed().as_secs_f32();
            f(cur, t);
        }
    });
}

/// Evento di rete o di navigazione (chiamato dal delegate).
pub fn event(text: impl Into<String>) {
    let text = text.into();
    with_current(|c, t| c.events.push(format!("{t:.2}s {text}")));
}

pub fn console(level: &str, text: &str) {
    let text: String = text.chars().take(400).collect();
    with_current(|c, t| c.console.push(format!("{t:.2}s [{level}] {text}")));
}

pub fn blocked(url: &str) {
    let url: String = url.chars().take(200).collect();
    with_current(|c, _| c.blocked.push(url));
}

pub fn status(status: LoadStatus) {
    with_current(|c, t| {
        c.statuses.push(format!("{t:.2}s {status:?}"));
        if status == LoadStatus::Complete && c.complete_at.is_none() {
            c.complete_at = Some(Instant::now());
        }
    });
}

pub enum Action {
    None,
    /// Salvare l'immagine della finestra al prossimo disegno.
    Capture(PathBuf),
    Load(String),
    Quit,
}

/// Da chiamare spesso nel ciclo principale. `webview` è la scheda attiva.
pub fn tick(webview: Option<WebView>) -> Action {
    // Prima fase: decide cosa fare senza tenere il prestito durante le chiamate a Servo.
    enum Step {
        Nothing,
        Start(String),
        Measure(WebView),
        Eval(&'static str),
        Finish,
        Quit,
    }
    let step = PROBE.with(|p| {
        let mut p = p.borrow_mut();
        let Some(probe) = p.as_mut() else { return Step::Nothing };
        match probe.current.as_mut() {
            None => match probe.queue.pop_front() {
                Some(url) => {
                    probe.current = Some(Current {
                        index: probe.next_index,
                        url: url.clone(),
                        started: Instant::now(),
                        complete_at: None,
                        measure_started: None,
                        raf_started: false,
                        stage: Stage::Loading,
                        events: Vec::new(),
                        console: Vec::new(),
                        blocked: Vec::new(),
                        measure: None,
                        shot: None,
                        statuses: Vec::new(),
                    });
                    probe.next_index += 1;
                    Step::Start(url)
                },
                None => Step::Quit,
            },
            Some(cur) => match cur.stage {
                Stage::Loading => {
                    let settled = cur.complete_at.is_some_and(|t| t.elapsed() >= settle());
                    if cur.complete_at.is_some() && !cur.raf_started {
                        cur.raf_started = true;
                        return Step::Eval(RAF_SCRIPT);
                    }
                    if (settled || cur.started.elapsed() >= LOAD_TIMEOUT) &&
                        let Some(w) = webview.clone()
                    {
                        cur.stage = Stage::Measuring;
                        cur.measure_started = Some(Instant::now());
                        Step::Measure(w)
                    } else if cur.started.elapsed() >= LOAD_TIMEOUT {
                        Step::Finish
                    } else {
                        Step::Nothing
                    }
                },
                Stage::Measuring => {
                    let timed_out = cur
                        .measure_started
                        .is_some_and(|t| t.elapsed() >= MEASURE_TIMEOUT);
                    if (cur.measure.is_some() && cur.shot.is_some()) || timed_out {
                        Step::Finish
                    } else {
                        Step::Nothing
                    }
                },
            },
        }
    });

    match step {
        Step::Nothing => Action::None,
        Step::Start(url) => Action::Load(url),
        Step::Eval(script) => {
            if let Some(w) = webview {
                w.evaluate_javascript(script, |_| {});
            }
            Action::None
        },
        Step::Quit => Action::Quit,
        Step::Measure(w) => {
            // RENVO_PROBE_JS: espressione in più, il risultato finisce in "extra".
            let script = match std::env::var("RENVO_PROBE_JS") {
                Ok(extra) => MEASURE_SCRIPT.replace(
                    "snippet:",
                    &format!("extra:(function(){{try{{return ({extra})}}catch(e){{return 'ERR '+e}}}})(), snippet:"),
                ),
                Err(_) => MEASURE_SCRIPT.to_owned(),
            };
            w.evaluate_javascript(script, |result| {
                let text = match result {
                    Ok(JSValue::String(s)) => s,
                    Ok(other) => format!("{{\"error\":\"valore inatteso {other:?}\"}}"),
                    Err(e) => format!("{{\"error\":{:?}}}", format!("{e:?}")),
                };
                with_current(|c, _| c.measure = Some(text));
            });
            let (out, index, url) = PROBE.with(|p| {
                let p = p.borrow();
                let probe = p.as_ref().unwrap();
                let c = probe.current.as_ref().unwrap();
                (probe.out.clone(), c.index, c.url.clone())
            });
            let host: String = url
                .replace("https://", "")
                .replace("http://", "")
                .chars()
                .map(|ch| if ch.is_ascii_alphanumeric() || ch == '.' { ch } else { '_' })
                .take(50)
                .collect();
            let file = out.join(format!("{index:02}-{host}.png"));
            Action::Capture(file)
        },
        Step::Finish => {
            let final_url = webview.as_ref().and_then(|w| w.url()).map(|u| u.to_string());
            let load_status = webview.as_ref().map(|w| format!("{:?}", w.load_status()));
            PROBE.with(|p| {
                let mut p = p.borrow_mut();
                let probe = p.as_mut().unwrap();
                let c = probe.current.take().unwrap();
                let measure: serde_json::Value = c
                    .measure
                    .as_deref()
                    .and_then(|m| serde_json::from_str(m).ok())
                    .unwrap_or(serde_json::Value::Null);
                let record = serde_json::json!({
                    "index": c.index,
                    "url": c.url,
                    "final_url": final_url,
                    "load_status": load_status,
                    "complete_after_s": c.complete_at.map(|t| (t - c.started).as_secs_f32()),
                    "statuses": c.statuses,
                    "measure": measure,
                    "measure_raw": if measure.is_null() { c.measure.clone() } else { None },
                    "screenshot": c.shot,
                    "events": c.events,
                    "blocked": c.blocked,
                    "console": c.console,
                });
                if let Ok(mut f) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(probe.out.join("report.jsonl"))
                {
                    let _ = writeln!(f, "{record}");
                }
            });
            Action::None
        },
    }
}

/// Esito dello screenshot preso dalla finestra.
pub fn shot_done(text: String) {
    with_current(|c, _| c.shot = Some(text));
}
