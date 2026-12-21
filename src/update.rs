//! Aggiornamenti automatici, come in Firefox: Renvo controlla all'avvio e poi ogni 30 minuti
//! se su GitHub c'è una versione nuova, scarica l'installer in background, ne verifica
//! l'impronta SHA-256 e lo esegue in modo silenzioso alla chiusura (o subito, con
//! "Riavvia per aggiornare").
//!
//! Il manifesto `latest.json` sta nell'ultima release:
//! `{"version":"0.3.0","setup":"https://.../RenvoSetup-0.3.0.exe","sha256":"...","notes":"..."}`

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};

pub const REPO: &str = "PACIOCS/renvo";
const CHECK_EVERY: Duration = Duration::from_secs(30 * 60);
const FIRST_CHECK_AFTER: Duration = Duration::from_secs(8);

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

fn manifest_url() -> String {
    // Solo per le prove dell'aggiornamento: un manifesto diverso da quello su GitHub.
    if let Ok(url) = std::env::var("RENVO_UPDATE_MANIFEST") {
        return url;
    }
    format!("https://github.com/{REPO}/releases/latest/download/latest.json")
}

#[derive(serde::Deserialize, Clone, Debug)]
pub struct Manifest {
    pub version: String,
    pub setup: String,
    pub sha256: String,
    #[serde(default)]
    pub notes: String,
}

/// Aggiornamento scaricato e verificato, pronto da installare.
#[derive(Clone, Debug)]
pub struct Ready {
    pub version: String,
    pub setup: PathBuf,
}

fn parse(v: &str) -> Vec<u64> {
    v.trim_start_matches('v')
        .split(['.', '-'])
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}

/// `true` se `remote` è più recente di `local` (confronto numerico x.y.z).
pub fn is_newer(remote: &str, local: &str) -> bool {
    parse(remote) > parse(local)
}

/// Gli aggiornamenti valgono solo per Renvo installato: non per le build di sviluppo
/// (eseguite da `target\`), le prove automatiche o chi li disattiva con RENVO_NO_UPDATE.
pub fn enabled() -> bool {
    if std::env::var_os("RENVO_NO_UPDATE").is_some() || crate::probe::active() {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    !exe.components().any(|c| c.as_os_str() == "target")
}

fn updates_dir() -> PathBuf {
    // Un profilo separato (RENVO_HOME) ha anche i suoi aggiornamenti: una copia di prova
    // non deve toccare l'installer già scaricato dal Renvo installato.
    if let Ok(home) = std::env::var("RENVO_HOME") {
        return PathBuf::from(home).join("updates");
    }
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Renvo")
        .join("updates")
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(600)))
        .user_agent(format!("Renvo/{CURRENT} (aggiornamenti)"))
        .build()
        .into()
}

fn fetch_manifest(agent: &ureq::Agent) -> Result<Manifest, String> {
    let mut resp = agent.get(manifest_url()).call().map_err(|e| e.to_string())?;
    let text = resp.body_mut().read_to_string().map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

fn sha256_file(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Some(format!("{:x}", hasher.finalize()))
}

fn download(agent: &ureq::Agent, m: &Manifest) -> Result<PathBuf, String> {
    let dir = updates_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let target = dir.join(format!("RenvoSetup-{}.exe", m.version));
    let expected = m.sha256.to_lowercase();
    // Già scaricato in un giro precedente.
    if sha256_file(&target).as_deref() == Some(expected.as_str()) {
        return Ok(target);
    }
    let part = dir.join(format!("RenvoSetup-{}.part", m.version));
    let resp = agent.get(&m.setup).call().map_err(|e| e.to_string())?;
    let mut reader = resp.into_body().into_reader();
    let mut out = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    std::io::copy(&mut reader, &mut out).map_err(|e| e.to_string())?;
    out.flush().map_err(|e| e.to_string())?;
    drop(out);
    if sha256_file(&part).as_deref() != Some(expected.as_str()) {
        let _ = std::fs::remove_file(&part);
        return Err("impronta SHA-256 diversa: download scartato".into());
    }
    let _ = std::fs::remove_file(&target);
    std::fs::rename(&part, &target).map_err(|e| e.to_string())?;
    // Via gli installer delle versioni precedenti.
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            if e.path() != target && e.path().extension().is_none_or(|x| x != "log") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    Ok(target)
}

/// Controllo periodico in un thread: `on_ready` viene chiamato una volta per versione.
pub fn spawn(on_ready: impl Fn(Ready) + Send + 'static) {
    if !enabled() {
        return;
    }
    std::thread::Builder::new()
        .name("renvo-update".into())
        .spawn(move || {
            std::thread::sleep(FIRST_CHECK_AFTER);
            let agent = agent();
            let mut announced = String::new();
            loop {
                match fetch_manifest(&agent) {
                    Ok(m) if is_newer(&m.version, CURRENT) && m.version != announced => {
                        match download(&agent, &m) {
                            Ok(setup) => {
                                announced = m.version.clone();
                                on_ready(Ready { version: m.version, setup });
                            },
                            Err(e) => log::warn!("aggiornamento {}: {e}", m.version),
                        }
                    },
                    Ok(_) => {},
                    Err(e) => log::info!("controllo aggiornamenti: {e}"),
                }
                std::thread::sleep(CHECK_EVERY);
            }
        })
        .ok();
}

/// Avvia l'installer in silenzio. Con `relaunch` l'installer riapre Renvo alla fine.
/// L'installer aspetta da solo che Renvo si chiuda (CloseApplications di Inno Setup).
pub fn apply(ready: &Ready, relaunch: bool) {
    // Una sola volta per processo, qualunque strada porti qui.
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let mut cmd = std::process::Command::new(&ready.setup);
    cmd.args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-", "/NOCANCEL"]);
    // Registro dell'installazione accanto all'installer: se qualcosa va storto si legge lì.
    cmd.arg(format!("/LOG={}", ready.setup.with_extension("log").display()));
    if relaunch {
        cmd.arg("/RELAUNCH");
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS: l'installer sopravvive alla chiusura di Renvo.
        cmd.creation_flags(0x0000_0008);
    }
    if let Err(e) = cmd.spawn() {
        log::warn!("avvio dell'installer fallito: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::is_newer;

    #[test]
    fn versions() {
        assert!(is_newer("0.3.0", "0.2.0"));
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.1.9", "0.2.0"));
    }
}
