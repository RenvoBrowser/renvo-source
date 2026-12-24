//! Aggiornamenti automatici, come in Firefox: Renvo controlla all'avvio e poi ogni 30 minuti
//! se su GitHub c'è una versione nuova, scarica l'installer in background, ne verifica
//! l'impronta SHA-256 e lo esegue in modo silenzioso alla chiusura (o subito, con
//! "Riavvia per aggiornare").
//!
//! Il manifesto `latest.json` sta nell'ultima release:
//! `{"version":"0.3.0","setup":"https://.../RenvoSetup-0.3.0.exe","sha256":"...","notes":"..."}`
//!
//! Canale beta: le versioni come `0.4.0-beta.1` escono come pre-release su GitHub, che
//! `releases/latest` ignora. Chi attiva le beta legge invece l'elenco delle release
//! dall'API e prende la più recente fra stabili e beta.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};

pub const REPO: &str = "RenvoBrowser/renvo";
const CHECK_EVERY: Duration = Duration::from_secs(30 * 60);
const FIRST_CHECK_AFTER: Duration = Duration::from_secs(8);

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// Canale beta attivo (impostazione "Ricevi le versioni beta").
static BETA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_beta(on: bool) {
    BETA.store(on, std::sync::atomic::Ordering::Relaxed);
}

fn beta() -> bool {
    BETA.load(std::sync::atomic::Ordering::Relaxed)
}

fn manifest_url(agent: &ureq::Agent) -> Result<String, String> {
    // Solo per le prove dell'aggiornamento: un manifesto diverso da quello su GitHub.
    if let Ok(url) = std::env::var("RENVO_UPDATE_MANIFEST") {
        return Ok(url);
    }
    if beta() {
        return newest_with_prereleases(agent);
    }
    Ok(format!("https://github.com/{REPO}/releases/latest/download/latest.json"))
}

/// Per il canale beta: il `latest.json` della release più recente, pre-release comprese.
fn newest_with_prereleases(agent: &ureq::Agent) -> Result<String, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases?per_page=20");
    let mut resp = agent
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?;
    let text = resp.body_mut().read_to_string().map_err(|e| e.to_string())?;
    let releases: Vec<serde_json::Value> = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    releases
        .iter()
        .filter(|r| !r["draft"].as_bool().unwrap_or(false))
        .filter_map(|r| {
            let tag = r["tag_name"].as_str()?;
            let manifest = r["assets"].as_array()?.iter().find(|a| a["name"] == "latest.json")?;
            Some((tag, manifest["browser_download_url"].as_str()?))
        })
        .reduce(|best, cur| if is_newer(cur.0, best.0) { cur } else { best })
        .map(|(_, url)| url.to_owned())
        .ok_or_else(|| "nessuna release con latest.json".into())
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

/// Parte di una pre-release (`beta.2` → `Txt("beta")`, `Num(2)`): i numeri vengono prima
/// delle parole, come in semver.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Pre {
    Num(u64),
    Txt(String),
}

fn parse(v: &str) -> (Vec<u64>, Option<Vec<Pre>>) {
    let v = v.trim().trim_start_matches('v');
    let (core, pre) = match v.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (v, None),
    };
    let core = core.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    let pre = pre.map(|p| {
        p.split('.')
            .map(|x| x.parse().map(Pre::Num).unwrap_or_else(|_| Pre::Txt(x.to_owned())))
            .collect()
    });
    (core, pre)
}

/// `true` se `remote` è più recente di `local`. Confronto numerico x.y.z; a parità, la
/// versione stabile viene dopo le sue beta (0.4.0 > 0.4.0-beta.2 > 0.4.0-beta.1).
pub fn is_newer(remote: &str, local: &str) -> bool {
    use std::cmp::Ordering::*;
    let (rc, rp) = parse(remote);
    let (lc, lp) = parse(local);
    match rc.cmp(&lc) {
        Greater => true,
        Less => false,
        Equal => match (rp, lp) {
            (None, None) => false,
            (None, Some(_)) => true,
            (Some(_), None) => false,
            (Some(r), Some(l)) => r > l,
        },
    }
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

/// Stato degli aggiornamenti, letto da "Informazioni su Renvo". Data dell'ultimo controllo e
/// ultima versione vista restano salvate fra un avvio e l'altro.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Status {
    /// Ultimo controllo riuscito, in secondi Unix.
    pub last_check: Option<i64>,
    /// Ultima versione pubblicata su GitHub, all'ultimo controllo.
    pub latest: Option<String>,
    #[serde(skip)]
    pub phase: Phase,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Phase {
    #[default]
    Idle,
    Checking,
    Downloading { done: u64, total: Option<u64> },
    Failed(String),
}

static STATUS: std::sync::LazyLock<std::sync::Mutex<Status>> = std::sync::LazyLock::new(|| {
    let saved = std::fs::read_to_string(updates_dir().join("state.json")).ok();
    std::sync::Mutex::new(saved.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default())
});

/// Sveglia del thread di controllo: "Controlla aggiornamenti" non aspetta i 30 minuti.
static WAKE: (std::sync::Mutex<bool>, std::sync::Condvar) = (std::sync::Mutex::new(false), std::sync::Condvar::new());

pub fn status() -> Status {
    STATUS.lock().map(|s| s.clone()).unwrap_or_default()
}

fn set_phase(phase: Phase) {
    if let Ok(mut s) = STATUS.lock() {
        s.phase = phase;
    }
}

fn record_check(latest: &str) {
    if let Ok(mut s) = STATUS.lock() {
        s.last_check = Some(chrono::Local::now().timestamp());
        s.latest = Some(latest.to_owned());
        let _ = std::fs::create_dir_all(updates_dir());
        if let Ok(text) = serde_json::to_string(&*s) {
            let _ = std::fs::write(updates_dir().join("state.json"), text);
        }
    }
}

/// Chiede un controllo subito. Senza effetto se gli aggiornamenti sono disattivati.
pub fn check_now() {
    if let Ok(mut flag) = WAKE.0.lock() {
        *flag = true;
        WAKE.1.notify_all();
    }
}

fn wait_next_check() {
    let Ok(guard) = WAKE.0.lock() else {
        std::thread::sleep(CHECK_EVERY);
        return;
    };
    if let Ok((mut flag, _)) = WAKE.1.wait_timeout_while(guard, CHECK_EVERY, |woken| !*woken) {
        *flag = false;
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(600)))
        .user_agent(format!("Renvo/{CURRENT} (aggiornamenti)"))
        .build()
        .into()
}

fn fetch_manifest(agent: &ureq::Agent) -> Result<Manifest, String> {
    let mut resp = agent.get(manifest_url(agent)?).call().map_err(|e| e.to_string())?;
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
    // Una connessione che cade a metà non deve far aspettare il controllo successivo:
    // si riprova subito, fino a tre volte.
    let mut last_err = String::new();
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_secs(5));
        }
        match fetch_to(agent, &m.setup, &part) {
            Ok(()) => {
                last_err.clear();
                break;
            },
            Err(e) => {
                log::warn!("download dell'aggiornamento, tentativo {}: {e}", attempt + 1);
                let _ = std::fs::remove_file(&part);
                last_err = e;
            },
        }
    }
    if !last_err.is_empty() {
        return Err(last_err);
    }
    if sha256_file(&part).as_deref() != Some(expected.as_str()) {
        let _ = std::fs::remove_file(&part);
        return Err("impronta SHA-256 diversa: download scartato".into());
    }
    let _ = std::fs::remove_file(&target);
    std::fs::rename(&part, &target).map_err(|e| e.to_string())?;
    // Via gli installer delle versioni precedenti.
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            if e.path() != target && e.path().extension().is_none_or(|x| x != "log" && x != "json") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    Ok(target)
}

fn fetch_to(agent: &ureq::Agent, url: &str, part: &Path) -> Result<(), String> {
    let resp = agent.get(url).call().map_err(|e| e.to_string())?;
    let total = resp.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok());
    let mut reader = resp.into_body().into_with_config().limit(u64::MAX).reader();
    let mut out = std::fs::File::create(part).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 1 << 16];
    let mut done = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        done += n as u64;
        set_phase(Phase::Downloading { done, total });
    }
    out.flush().map_err(|e| e.to_string())?;
    if let Some(total) = total.filter(|t| done < *t) {
        return Err(format!("download interrotto: {done} byte su {total}"));
    }
    Ok(())
}

/// Controllo periodico in un thread: `on_ready` viene chiamato una volta per versione.
pub fn spawn(on_ready: impl Fn(Ready) + Send + 'static) {
    if !enabled() {
        return;
    }
    std::thread::Builder::new()
        .name("renvo-update".into())
        .spawn(move || {
            // Primo controllo poco dopo l'avvio, o subito se lo chiede l'utente.
            if let Ok(guard) = WAKE.0.lock() {
                if let Ok((mut flag, _)) = WAKE.1.wait_timeout_while(guard, FIRST_CHECK_AFTER, |woken| !*woken) {
                    *flag = false;
                }
            }
            let agent = agent();
            let mut announced = String::new();
            loop {
                set_phase(Phase::Checking);
                match fetch_manifest(&agent) {
                    Ok(m) => {
                        record_check(&m.version);
                        if !is_newer(&m.version, CURRENT) || m.version == announced {
                            set_phase(Phase::Idle);
                        } else {
                            set_phase(Phase::Downloading { done: 0, total: None });
                            match download(&agent, &m) {
                                Ok(setup) => {
                                    set_phase(Phase::Idle);
                                    announced = m.version.clone();
                                    on_ready(Ready { version: m.version, setup });
                                },
                                Err(e) => {
                                    log::warn!("aggiornamento {}: {e}", m.version);
                                    set_phase(Phase::Failed(e));
                                },
                            }
                        }
                    },
                    Err(e) => {
                        log::info!("controllo aggiornamenti: {e}");
                        set_phase(Phase::Failed(e));
                    },
                }
                wait_next_check();
            }
        })
        .ok();
}

/// Avvia l'installer. Con `relaunch` mostra l'avanzamento e riapre Renvo alla fine.
/// L'installer aspetta da solo che Renvo si chiuda (CloseApplications di Inno Setup).
pub fn apply(ready: &Ready, relaunch: bool) {
    // Una sola volta per processo, qualunque strada porti qui.
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let mut cmd = std::process::Command::new(&ready.setup);
    // Con "Riavvia e aggiorna" l'installer mostra la sua finestra di avanzamento con la
    // percentuale, così si vede che Renvo non si è chiuso e basta. L'aggiornamento automatico
    // alla chiusura resta invisibile: chi chiude il browser non si aspetta finestre.
    cmd.arg(if relaunch { "/SILENT" } else { "/VERYSILENT" });
    cmd.args(["/SUPPRESSMSGBOXES", "/NORESTART", "/SP-", "/NOCANCEL"]);
    cmd.arg(format!("/LANG={}", crate::i18n::current().inno()));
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

    #[test]
    fn beta_versions() {
        assert!(is_newer("0.4.0-beta.1", "0.3.5"));
        assert!(is_newer("0.4.0", "0.4.0-beta.2"));
        assert!(is_newer("0.4.0-beta.2", "0.4.0-beta.1"));
        assert!(is_newer("0.4.0-beta.10", "0.4.0-beta.9"));
        assert!(is_newer("0.4.0-rc.1", "0.4.0-beta.3"));
        assert!(!is_newer("0.4.0-beta.1", "0.4.0"));
        assert!(!is_newer("0.3.5", "0.4.0-beta.1"));
        assert!(is_newer("v0.4.0-beta.1", "0.3.5"));
    }
}
