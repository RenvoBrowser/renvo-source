//! Suggerimenti della barra degli indirizzi: cronologia locale, schede aperte e suggerimenti
//! del motore di ricerca, come la barra di Firefox.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::settings::{self, SearchEngine};

/// Quante pagine tiene la cronologia: le meno visitate e più vecchie escono per prime.
const HISTORY_MAX: usize = 3000;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Visit {
    pub url: String,
    pub title: String,
    pub visits: u32,
    /// Secondi dal 1970.
    pub last: u64,
}

#[derive(Default, Serialize, Deserialize)]
pub struct History {
    pub entries: Vec<Visit>,
    #[serde(skip)]
    dirty: bool,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn history_path() -> PathBuf {
    settings::data_dir().join("history.json")
}

impl History {
    pub fn load() -> History {
        std::fs::read_to_string(history_path())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        let path = history_path();
        if let Ok(text) = serde_json::to_string(self) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(tmp, path);
            }
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.dirty = true;
        let _ = std::fs::remove_file(history_path());
    }

    pub fn visit(&mut self, url: &url::Url, title: &str) {
        if !matches!(url.scheme(), "http" | "https") {
            return;
        }
        let key = url.as_str();
        if let Some(entry) = self.entries.iter_mut().find(|e| e.url == key) {
            entry.visits += 1;
            entry.last = now();
            if !title.is_empty() {
                entry.title = title.to_owned();
            }
        } else {
            self.entries.push(Visit { url: key.to_owned(), title: title.to_owned(), visits: 1, last: now() });
            if self.entries.len() > HISTORY_MAX {
                let t = now();
                self.entries.sort_by(|a, b| score(b, t).total_cmp(&score(a, t)));
                self.entries.truncate(HISTORY_MAX * 9 / 10);
            }
        }
        self.dirty = true;
    }

    pub fn set_title(&mut self, url: &url::Url, title: &str) {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.url == url.as_str()) &&
            entry.title != title &&
            !title.is_empty()
        {
            entry.title = title.to_owned();
            self.dirty = true;
        }
    }

    /// Pagine che contengono tutte le parole scritte, nell'indirizzo o nel titolo, ordinate
    /// come la "frecency" di Firefox: visite pesate per quanto sono recenti.
    pub fn search(&self, query: &str, limit: usize) -> Vec<Visit> {
        let words: Vec<String> = query.to_lowercase().split_whitespace().map(str::to_owned).collect();
        if words.is_empty() {
            return Vec::new();
        }
        let t = now();
        let mut hits: Vec<(f32, &Visit)> = self
            .entries
            .iter()
            .filter(|e| {
                let hay = format!("{} {}", e.url.to_lowercase(), e.title.to_lowercase());
                words.iter().all(|w| hay.contains(w.as_str()))
            })
            .map(|e| {
                let mut s = score(e, t);
                // l'inizio del dominio che combacia vale di più
                let bare = strip_scheme(&e.url);
                if bare.starts_with(&words[0]) {
                    s *= 4.0;
                }
                (s, e)
            })
            .collect();
        hits.sort_by(|a, b| b.0.total_cmp(&a.0));
        hits.into_iter().take(limit).map(|(_, e)| e.clone()).collect()
    }

    /// Completamento in linea del dominio, come Firefox: "rep" → "repubblica.it/".
    pub fn complete_domain(&self, typed: &str) -> Option<String> {
        let typed = typed.to_lowercase();
        if typed.is_empty() || typed.contains(' ') || typed.contains('/') {
            return None;
        }
        let t = now();
        self.entries
            .iter()
            .filter_map(|e| {
                let host = url::Url::parse(&e.url).ok()?.host_str()?.to_owned();
                let host = host.strip_prefix("www.").unwrap_or(&host).to_owned();
                host.starts_with(&typed).then_some((score(e, t), host))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, h)| format!("{h}/"))
    }
}

fn score(e: &Visit, now: u64) -> f32 {
    let days = (now.saturating_sub(e.last)) as f32 / 86_400.0;
    let recency = if days < 4.0 { 1.0 } else if days < 14.0 { 0.7 } else if days < 31.0 { 0.5 } else if days < 90.0 { 0.3 } else { 0.1 };
    e.visits as f32 * recency
}

pub fn strip_scheme(url: &str) -> &str {
    let u = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")).unwrap_or(url);
    u.strip_prefix("www.").unwrap_or(u)
}

/// Lavoratore in background per i suggerimenti del motore: tiene solo l'ultima richiesta,
/// così mentre si scrive veloce parte una sola chiamata.
pub struct Remote {
    tx: Sender<(SearchEngine, String)>,
}

impl Remote {
    pub fn spawn(deliver: impl Fn(String, Vec<String>) + Send + 'static) -> Remote {
        let (tx, rx): (Sender<(SearchEngine, String)>, Receiver<(SearchEngine, String)>) = channel();
        std::thread::Builder::new()
            .name("renvo-suggest".into())
            .spawn(move || {
                let agent: ureq::Agent = ureq::Agent::config_builder()
                    .timeout_global(Some(Duration::from_secs(3)))
                    .build()
                    .into();
                while let Ok(mut job) = rx.recv() {
                    // breve attesa: se nel frattempo arriva altro testo, vale l'ultimo
                    std::thread::sleep(Duration::from_millis(90));
                    while let Ok(next) = rx.try_recv() {
                        job = next;
                    }
                    let (engine, query) = job;
                    let list = fetch(&agent, engine, &query).unwrap_or_default();
                    deliver(query, list);
                }
            })
            .expect("thread dei suggerimenti");
        Remote { tx }
    }

    pub fn request(&self, engine: SearchEngine, query: &str) {
        let _ = self.tx.send((engine, query.to_owned()));
    }
}

fn fetch(agent: &ureq::Agent, engine: SearchEngine, query: &str) -> Option<Vec<String>> {
    let body = agent
        .get(&engine.suggest_url(query))
        .header("Accept", "application/json")
        .call()
        .ok()?
        .body_mut()
        .read_to_string()
        .ok()?;
    let value: serde_json::Value = serde_json::from_str(&body).ok()?;
    let list = value.get(1)?.as_array()?;
    Some(
        list.iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .filter(|s| !s.eq_ignore_ascii_case(query))
            .take(6)
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_ranks_and_completes() {
        let mut h = History::default();
        let a = url::Url::parse("https://www.repubblica.it/cronaca/").unwrap();
        let b = url::Url::parse("https://rust-lang.org/").unwrap();
        h.visit(&a, "la Repubblica");
        h.visit(&a, "la Repubblica");
        h.visit(&b, "Rust");
        assert_eq!(h.search("rep", 5)[0].url, a.as_str());
        assert_eq!(h.search("rust lang", 5).len(), 1);
        assert_eq!(h.complete_domain("rep").as_deref(), Some("repubblica.it/"));
        assert_eq!(h.complete_domain("ru").as_deref(), Some("rust-lang.org/"));
        assert!(h.complete_domain("rep pub").is_none());
    }
}
