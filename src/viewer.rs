//! File del computer aperti in Renvo (trascinati sulla finestra o passati all'avvio).
//!
//! Le pagine web, i testi e le immagini Servo li mostra da solo. Audio e video invece no:
//! per quelli Renvo scrive una piccola pagina con il lettore, come fanno Firefox e Chrome
//! quando apri un .mp3 o un .mp4, e la apre al posto del file.

use std::path::Path;

use url::Url;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Audio,
    Video,
    Pdf,
    /// Tutto il resto: lo apre Servo direttamente.
    Direct,
}

pub fn kind(path: &Path) -> Kind {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "mp3" | "flac" | "wav" | "ogg" | "oga" | "opus" | "m4a" | "aac" | "wma" | "aiff" | "aif" |
        "alac" | "ape" | "mka" | "wv" | "ac3" | "dts" | "amr" | "mid" | "midi" => Kind::Audio,
        "mp4" | "m4v" | "mkv" | "webm" | "mov" | "avi" | "wmv" | "flv" | "ogv" | "mpg" | "mpeg" |
        "ts" | "m2ts" | "mts" | "3gp" | "3g2" | "vob" | "divx" | "f4v" | "asf" => Kind::Video,
        "pdf" => Kind::Pdf,
        _ => Kind::Direct,
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Indirizzo da aprire per un file del computer.
pub fn url_for(path: &Path) -> Option<Url> {
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let path = strip_verbatim(&path);
    let file_url = Url::from_file_path(&path).ok()?;
    let kind = kind(&path);
    match kind {
        Kind::Direct => return Some(file_url),
        Kind::Pdf => return crate::internal::pdf_url(&path),
        _ => {},
    }
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file").to_owned();
    let tag = if kind == Kind::Audio { "audio" } else { "video" };
    let page = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title>\
         <meta name=\"color-scheme\" content=\"dark light\"><style>\
         html,body{{margin:0;height:100%;background:#111113;color:#e8e8ea;font:14px system-ui,sans-serif}}\
         body{{display:flex;flex-direction:column;align-items:center;justify-content:center;gap:16px}}\
         video{{max-width:100%;max-height:calc(100% - 64px);background:#000}}\
         audio{{width:min(640px,90vw)}}\
         p{{margin:0;color:#9a9aa2;max-width:90vw;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}}\
         </style></head><body><{tag} src=\"{src}\" controls autoplay></{tag}><p>{title}</p></body></html>",
        title = esc(&name),
        src = esc(file_url.as_str()),
    );
    let dir = std::env::temp_dir().join("renvo-lettore");
    std::fs::create_dir_all(&dir).ok()?;
    // Un nome per file: riaprire lo stesso file riusa la stessa pagina.
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in path.to_string_lossy().bytes() {
        hash = (hash ^ b as u64).wrapping_mul(0x100000001b3);
    }
    let page_path = dir.join(format!("{hash:016x}.html"));
    std::fs::write(&page_path, page).ok()?;
    Url::from_file_path(page_path).ok()
}

/// `\\?\C:\…` (da canonicalize su Windows) non diventa un indirizzo file:// valido.
fn strip_verbatim(path: &Path) -> std::path::PathBuf {
    let s = path.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => std::path::PathBuf::from(rest),
        Some(rest) => std::path::PathBuf::from(format!(r"\\{}", &rest[4..])),
        None => path.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tipi() {
        assert_eq!(kind(Path::new("a.FLAC")), Kind::Audio);
        assert_eq!(kind(Path::new("b.mkv")), Kind::Video);
        assert_eq!(kind(Path::new("c.html")), Kind::Direct);
        assert_eq!(strip_verbatim(Path::new(r"\\?\C:\x\y.mp3")), Path::new(r"C:\x\y.mp3"));
    }
}
