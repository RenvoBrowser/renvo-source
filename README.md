# Renvo

Browser leggero per Windows scritto in Rust, sul motore **Servo** (nato in Mozilla Research), con
blocco di tracker, pubblicità e pop-up integrato e un'interfaccia che riprende le abitudini di Firefox.

- Blocco tracker e pubblicità con le liste EasyList, EasyPrivacy e uBlock Origin (motore adblock-rust di Brave)
- Scudi come in Brave: blocco di JavaScript (per tutti i siti o sito per sito), protezione dal fingerprinting standard o rigorosa, pulsanti social, banner dei cookie, "dimentica il sito" alla chiusura
- Pulizia dei parametri di tracciamento, Global Privacy Control, HTTPS automatico con ritorno a HTTP se il sito non lo supporta
- Pannello del lucchetto con connessione, JavaScript, pop-up, permessi ed eliminazione dei dati del sito
- Pagina iniziale con logo, ricerca e widget (orologio, siti più visitati con la loro icona, nota veloce, riepilogo protezioni)
- Correzioni di compatibilità sopra Servo 0.9: icone SVG in linea (colore, `xmlns`, `xlink:href`), icone disegnate con `mask-image`, `document.fonts.ready`, `element.animate()`, `requestIdleCallback`
- Accelerazione hardware attivabile o disattivabile (rendering software WARP)
- Finestra anonima, temi e colore d'accento, suggerimenti nella barra degli indirizzi
- Interfaccia in italiano e in inglese, scelta al primo avvio e modificabile in Impostazioni › Generale
- Nessuna telemetria
- Aggiornamenti automatici dalle release di questo repository (si possono spegnere)

## Installazione

Scarica `RenvoSetup-<versione>.exe` dall'[ultima release](https://github.com/RenvoBrowser/renvo/releases/latest)
e avvialo. Si installa per il tuo utente, senza permessi di amministratore, e si disinstalla da
Impostazioni di Windows › App.

L'installer non ha ancora una firma digitale, perciò Windows SmartScreen può mostrare
"Windows ha protetto il PC": scegli *Ulteriori informazioni › Esegui comunque*. Puoi verificare
il file confrontando la sua impronta SHA-256 con quella in `latest.json`, nella stessa release.

## Limiti noti

- **Video e audio**: Servo 0.9 compilato senza backend multimediale non riproduce audio né video.
  YouTube, Twitch e simili si aprono e si navigano, ma il lettore non parte: servono le Media
  Source Extensions, che Servo non ha ancora.
- **Aspetto delle pagine**: Servo è ancora in sviluppo. Renvo corregge i difetti più visibili
  (vedi `assets/js/` e `patches/`), ma alcune pagine possono comparire diverse da Chrome o
  Firefox, per esempio animazioni che arrivano subito allo stato finale.
- **Contenuti protetti (DRM)**: Netflix, Disney+, Spotify Premium e simili richiedono Widevine,
  un modulo chiuso di Google concesso solo su licenza. Un browser open source come Renvo non può
  includerlo.

## Compilare

Servono Rust stabile, Visual Studio 2022/2026 con gli strumenti C++ e `libclang.dll`
(per esempio dal pacchetto pip `libclang`) nella cartella `tools/`.

```powershell
cargo build --release          # target\release\renvo.exe
.\installer\release.ps1        # build + installer + pubblicazione della release su GitHub
```

Variabili utili per le prove: `RENVO_HOME=<cartella>` usa un profilo separato;
`RENVO_PROBE=<lista.txt>` e `RENVO_PROBE_OUT=<cartella>` aprono i siti della lista uno a uno e
scrivono un rapporto con tempi, errori della console e screenshot; `RENVO_NO_UPDATE=1` spegne
gli aggiornamenti; `RENVO_UPDATE_MANIFEST=<url>` prova l'aggiornamento con un manifesto locale.

## Tradurre Renvo

Le frasi dell'interfaccia sono scritte in italiano nel codice, dentro `tr("…")` e `trf("…")`.
Ogni lingua è un file in `locales/` che associa la frase italiana alla traduzione: per aggiungerne
una si copia `locales/en.json`, si traducono i valori e si aggiunge la lingua a `Lang` in
`src/i18n.rs`. `cargo test` segnala le frasi del codice ancora senza traduzione e i segnaposto
(`{}`, `{host}`) che non corrispondono.

## Note legali

- **Licenza**: [Mozilla Public License 2.0](LICENSE). Componenti di terze parti e relative
  licenze: [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
- **Privacy**: [PRIVACY.md](PRIVACY.md) (GDPR e Codice privacy italiano). Renvo non raccoglie
  dati personali; le uniche richieste che fa da sé sono il controllo degli aggiornamenti, le liste
  di filtri e i suggerimenti di ricerca, tutte descritte e disattivabili.
- **Software gratuito e senza garanzia**: Renvo è un progetto open source distribuito
  gratuitamente, "così com'è", senza garanzie (sezioni 6 e 7 della MPL-2.0), nei limiti
  consentiti dalla legge. Non essendo messo a disposizione nell'ambito di un'attività commerciale,
  non rientra nel Regolamento (UE) 2024/2847 (Cyber Resilience Act, considerando 18) né nella
  Direttiva (UE) 2019/882 (European Accessibility Act). Le vulnerabilità si segnalano comunque
  come indicato in [SECURITY.md](SECURITY.md).
- **Marchi**: Renvo non è affiliato a Mozilla, Brave o GitHub; i loro nomi sono usati solo come
  riferimento.
