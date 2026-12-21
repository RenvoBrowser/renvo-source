//! Lingua dell'interfaccia. Il testo nel codice è in italiano; `tr` lo restituisce tradotto
//! nella lingua scelta, leggendo `locales/<lingua>.json` (frase italiana → traduzione).
//! Una frase senza traduzione resta in italiano: l'interfaccia non si rompe mai.
//!
//! Per aggiungere una lingua: copiare `locales/en.json`, tradurre i valori, aggiungere la
//! voce a `Lang` qui sotto.

use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lang {
    #[default]
    #[serde(rename = "it")]
    It,
    #[serde(rename = "en")]
    En,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::It, Lang::En];

    /// Nome della lingua scritto in quella lingua, come nei selettori di tutti i browser.
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::It => "Italiano",
            Lang::En => "English",
        }
    }

    /// Codice BCP 47, per l'intestazione Accept-Language e `navigator.languages`.
    pub fn code(self) -> &'static str {
        match self {
            Lang::It => "it-IT",
            Lang::En => "en-US",
        }
    }

    /// Nome della lingua nell'installer (sezione [Languages] di installer/renvo.iss).
    pub fn inno(self) -> &'static str {
        match self {
            Lang::It => "it",
            Lang::En => "en",
        }
    }

    /// Lingua di Windows: italiano se l'utente usa l'italiano, inglese per tutto il resto.
    pub fn from_system() -> Lang {
        let locale = system_locale().to_lowercase();
        if locale.starts_with("it") { Lang::It } else { Lang::En }
    }
}

#[cfg(windows)]
fn system_locale() -> String {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultLocaleName(name: *mut u16, len: i32) -> i32;
    }
    let mut buf = [0u16; 85];
    // SAFETY: buffer valido della lunghezza dichiarata (LOCALE_NAME_MAX_LENGTH = 85).
    let n = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    if n <= 1 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..(n - 1) as usize])
}

#[cfg(not(windows))]
fn system_locale() -> String {
    std::env::var("LANG").unwrap_or_default()
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

pub fn current() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Lang::En,
        _ => Lang::It,
    }
}

static EN: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    // Le stringhe vivono per tutto il programma: la tabella si legge una volta e resta.
    let text: &'static str = include_str!("../locales/en.json");
    let map: HashMap<String, String> = serde_json::from_str(text).expect("locales/en.json non valido");
    map.into_iter()
        .map(|(k, v)| (&*Box::leak(k.into_boxed_str()), &*Box::leak(v.into_boxed_str())))
        .collect()
});

/// Frase nella lingua dell'interfaccia.
pub fn tr(it: &'static str) -> &'static str {
    match current() {
        Lang::It => it,
        Lang::En => EN.get(it).copied().unwrap_or(it),
    }
}

/// Come `tr`, poi riempie i segnaposto: `{}` in ordine, oppure `{nome}`.
pub fn trf(it: &'static str, args: &[(&str, &dyn std::fmt::Display)]) -> String {
    let mut out = tr(it).to_owned();
    for (name, value) in args {
        let value = value.to_string();
        if name.is_empty() {
            out = out.replacen("{}", &value, 1);
        } else {
            out = out.replace(&format!("{{{name}}}"), &value);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabella_valida_e_segnaposto_coerenti() {
        // Ogni traduzione deve avere gli stessi segnaposto dell'italiano.
        let re = |s: &str| {
            let mut v: Vec<String> = Vec::new();
            let mut rest = s;
            while let Some(i) = rest.find('{') {
                let Some(j) = rest[i..].find('}') else { break };
                v.push(rest[i..i + j + 1].to_owned());
                rest = &rest[i + j + 1..];
            }
            v.sort();
            v
        };
        for (it, en) in EN.iter() {
            assert_eq!(re(it), re(en), "segnaposto diversi in: {it}");
        }
    }

    #[test]
    fn senza_traduzione_resta_italiano() {
        set(Lang::En);
        assert_eq!(tr("Frase che non esiste"), "Frase che non esiste");
        assert_eq!(tr("Chiudi"), "Close");
        set(Lang::It);
        assert_eq!(tr("Chiudi"), "Chiudi");
    }

    /// Ogni frase passata a `tr` o `trf` nel codice ha la sua traduzione inglese.
    #[test]
    fn ogni_frase_ha_la_traduzione() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut missing = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            // qui ci sono le frasi finte dei test
            if entry.file_name() == "i18n.rs" {
                continue;
            }
            let code = std::fs::read_to_string(entry.path()).unwrap();
            for start in ["tr(\"", "trf(\""] {
                for (pos, _) in code.match_indices(start) {
                    // solo chiamate vere, non `xtr(` o `attr(`
                    let before = code[..pos].chars().last().unwrap_or(' ');
                    if before.is_alphanumeric() || before == '_' {
                        continue;
                    }
                    let rest = &code[pos + start.len()..];
                    let Some(end) = rest.find('"') else { continue };
                    let phrase = &rest[..end];
                    if !phrase.contains('\\') && !EN.contains_key(phrase) {
                        missing.push(format!("{}: {phrase}", entry.file_name().to_string_lossy()));
                    }
                }
            }
        }
        assert!(missing.is_empty(), "frasi senza traduzione in locales/en.json:\n{}", missing.join("\n"));
    }

}
