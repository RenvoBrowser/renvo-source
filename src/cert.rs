//! Certificato del sito per la pagina renvo://certificato.
//!
//! Servo legge la catena dei certificati ma la passa solo agli strumenti di sviluppo, quindi
//! Renvo apre una sua connessione TLS al sito quando l'utente chiede di vedere il certificato.
//! La verifica usa i certificati di Windows, come le pagine; se fallisce la catena si mostra lo
//! stesso, insieme al motivo.

use std::io::Write;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, SignatureScheme};
use sha2::{Digest, Sha256};

pub struct Report {
    pub host: String,
    /// `Ok` se la catena è valida per Windows, altrimenti il motivo.
    pub verified: Result<(), String>,
    pub protocol: String,
    pub cipher: String,
    pub alpn: Option<String>,
    /// Dal certificato del sito alla radice.
    pub chain: Vec<Cert>,
}

pub struct Cert {
    pub subject: Name,
    pub issuer: Name,
    pub not_before: i64,
    pub not_after: i64,
    pub serial: String,
    pub signature: String,
    pub key: String,
    pub alt_names: Vec<String>,
    pub is_ca: bool,
    pub version: u32,
    pub sha256: String,
    pub sha1: String,
}

#[derive(Default)]
pub struct Name {
    pub common: Option<String>,
    pub org: Option<String>,
    pub unit: Option<String>,
    pub country: Option<String>,
    pub full: String,
}

impl Name {
    /// Il nome più leggibile: CN, altrimenti organizzazione, altrimenti il nome completo.
    pub fn display(&self) -> &str {
        self.common.as_deref().or(self.org.as_deref()).unwrap_or(&self.full)
    }
}

/// Indirizzo accettabile per la connessione: niente caratteri estranei a un host.
pub fn valid_host(host: &str) -> bool {
    !host.is_empty() &&
        host.len() <= 253 &&
        host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':' | '[' | ']'))
}

pub fn fetch(host: &str, port: u16) -> Result<Report, String> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let verifier = rustls_platform_verifier::Verifier::new(provider.clone()).map_err(|e| e.to_string())?;
    match handshake(host, port, provider.clone(), Arc::new(verifier)) {
        Ok(report) => Ok(report),
        Err(first) => {
            let reason = match first {
                Failure::Network(e) | Failure::Tls(e) => e,
            };
            // Verifica non superata (o connessione chiusa dal server dopo il rifiuto): si
            // rilegge la catena senza verificarla, solo per mostrarla insieme al motivo.
            match handshake(host, port, provider.clone(), Arc::new(ShowOnly(provider))) {
                Ok(mut report) => {
                    report.verified = Err(reason);
                    Ok(report)
                },
                Err(_) => Err(reason),
            }
        },
    }
}

enum Failure {
    Network(String),
    Tls(String),
}

fn handshake(host: &str, port: u16, provider: Arc<CryptoProvider>, verifier: Arc<dyn ServerCertVerifier>) -> Result<Report, Failure> {
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| Failure::Network(e.to_string()))?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    let name = ServerName::try_from(bare.to_owned()).map_err(|e| Failure::Network(e.to_string()))?;
    let mut conn = ClientConnection::new(Arc::new(config), name).map_err(|e| Failure::Network(e.to_string()))?;
    let addr = (bare, port)
        .to_socket_addrs()
        .map_err(|e| Failure::Network(e.to_string()))?
        .next()
        .ok_or_else(|| Failure::Network(format!("{host}: indirizzo non trovato")))?;
    let mut sock = TcpStream::connect_timeout(&addr, Duration::from_secs(8)).map_err(|e| Failure::Network(e.to_string()))?;
    let _ = sock.set_read_timeout(Some(Duration::from_secs(8)));
    let _ = sock.set_write_timeout(Some(Duration::from_secs(8)));
    while conn.is_handshaking() {
        if let Err(e) = conn.complete_io(&mut sock) {
            // gli errori di verifica arrivano come errori di I/O con dentro l'errore TLS
            let tls = e.get_ref().and_then(|inner| inner.downcast_ref::<rustls::Error>()).is_some();
            return Err(if tls { Failure::Tls(e.to_string()) } else { Failure::Network(e.to_string()) });
        }
    }
    conn.send_close_notify();
    let _ = conn.complete_io(&mut sock);
    let _ = sock.flush();

    let chain = conn.peer_certificates().unwrap_or_default().iter().filter_map(|der| parse(der)).collect();
    Ok(Report {
        host: host.to_owned(),
        verified: Ok(()),
        protocol: conn.protocol_version().map(|v| tls_name(&format!("{v:?}"))).unwrap_or_default(),
        cipher: conn.negotiated_cipher_suite().map(|s| format!("{:?}", s.suite())).unwrap_or_default(),
        alpn: conn.alpn_protocol().map(|a| String::from_utf8_lossy(a).into_owned()),
        chain,
    })
}

/// "TLSv1_3" → "TLS 1.3".
fn tls_name(debug: &str) -> String {
    debug.replace("TLSv", "TLS ").replace('_', ".")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":")
}

fn parse(der: &CertificateDer<'_>) -> Option<Cert> {
    use x509_parser::prelude::*;
    let (_, cert) = X509Certificate::from_der(der.as_ref()).ok()?;
    let name = |n: &X509Name| {
        let first = |it: &mut dyn Iterator<Item = &AttributeTypeAndValue>| it.next().and_then(|a| a.as_str().ok()).map(str::to_owned);
        Name {
            common: first(&mut n.iter_common_name()),
            org: first(&mut n.iter_organization()),
            unit: first(&mut n.iter_organizational_unit()),
            country: first(&mut n.iter_country()),
            full: n.to_string(),
        }
    };
    let registry = x509_parser::objects::oid_registry();
    let oid_name = |oid: &x509_parser::der_parser::oid::Oid| {
        x509_parser::objects::oid2sn(oid, registry).map(str::to_owned).unwrap_or_else(|_| oid.to_id_string())
    };
    let spki = cert.public_key();
    let key = match spki.parsed() {
        Ok(x509_parser::public_key::PublicKey::RSA(rsa)) => format!("RSA {} bit", rsa.key_size()),
        Ok(x509_parser::public_key::PublicKey::EC(ec)) => {
            let curve = spki
                .algorithm
                .parameters
                .as_ref()
                .and_then(|p| p.as_oid().ok())
                .map(|o| oid_name(&o))
                .unwrap_or_default();
            format!("ECDSA {} bit {curve}", ec.key_size()).trim().to_owned()
        },
        _ => oid_name(&spki.algorithm.algorithm),
    };
    let mut alt_names = Vec::new();
    if let Ok(Some(san)) = cert.subject_alternative_name() {
        for n in &san.value.general_names {
            match n {
                GeneralName::DNSName(d) => alt_names.push((*d).to_owned()),
                GeneralName::IPAddress(ip) => alt_names.push(match ip.len() {
                    4 => std::net::Ipv4Addr::new(ip[0], ip[1], ip[2], ip[3]).to_string(),
                    _ => hex(ip),
                }),
                _ => {},
            }
        }
    }
    let raw = der.as_ref();
    Some(Cert {
        subject: name(cert.subject()),
        issuer: name(cert.issuer()),
        not_before: cert.validity().not_before.timestamp(),
        not_after: cert.validity().not_after.timestamp(),
        serial: hex(cert.raw_serial()),
        signature: oid_name(&cert.signature_algorithm.algorithm),
        key,
        alt_names,
        is_ca: cert.is_ca(),
        version: cert.version().0 + 1,
        sha256: hex(&Sha256::digest(raw)),
        sha1: hex(&sha1::Sha1::digest(raw)),
    })
}

/// Verificatore che accetta tutto: serve solo a leggere una catena già rifiutata, per
/// mostrarla. La connessione non viene mai usata per altro.
#[derive(Debug)]
struct ShowOnly(Arc<CryptoProvider>);

impl ServerCertVerifier for ShowOnly {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}
