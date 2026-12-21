# Componenti di terze parti

Renvo è distribuito con licenza **Mozilla Public License 2.0** (file `LICENSE`). Include o usa i
componenti seguenti, ciascuno con la propria licenza. I testi completi sono nella cartella
`licenses/` e, per le librerie Rust, nei rispettivi pacchetti su crates.io.

| Componente | Uso in Renvo | Licenza |
|---|---|---|
| [Servo](https://servo.org) 0.9 (motore web, nato in Mozilla Research) | motore di rendering | MPL-2.0 |
| `keyutils.rs` da servoshell | conversione dei tasti | MPL-2.0 |
| [SpiderMonkey](https://spidermonkey.dev) (tramite mozjs) | JavaScript | MPL-2.0 |
| [ANGLE](https://chromium.googlesource.com/angle/angle) (tramite mozangle) | OpenGL su Windows | BSD-3-Clause |
| [adblock-rust](https://github.com/brave/adblock-rust) di Brave | motore dei filtri | MPL-2.0 |
| [egui](https://github.com/emilk/egui), winit, glow | interfaccia | MIT / Apache-2.0 |
| rustls, aws-lc-rs, ureq, serde, image, sha2 e le altre dipendenze in `Cargo.lock` | varie | MIT / Apache-2.0 / ISC / BSD |
| [Inter](https://rsms.me/inter/) | carattere dell'interfaccia | SIL OFL 1.1 (`licenses/OFL-Inter.txt`) |
| [JetBrains Mono](https://www.jetbrains.com/lp/mono/) | carattere monospaziato | SIL OFL 1.1 (`licenses/OFL-JetBrainsMono.txt`) |
| [Lucide](https://lucide.dev) | icone | ISC (`licenses/ISC-Lucide.txt`) |
| [EasyList ed EasyPrivacy](https://easylist.to) | liste di filtri incluse | GPL-3.0 o CC BY-SA 3.0 (a scelta) |
| [uBlock Origin – filtri privacy](https://github.com/uBlockOrigin/uAssets) | lista di filtri inclusa | GPL-3.0 (`licenses/GPL-3.0.txt`) |
| [Fanboy's Social Blocking List](https://easylist.to) | lista di filtri inclusa (Scudi › social) | GPL-3.0 o CC BY-SA 3.0 (a scelta) |
| [EasyList Cookie List](https://easylist.to) | lista di filtri inclusa (Scudi › banner dei cookie) | CC BY 3.0 |
| `servo-paint-api` 0.9.0 (cartella `patches/`) | copia con una modifica: rendering software | MPL-2.0 |
| `servo-script` 0.9.0 (cartella `patches/`) | copia con una modifica: SVG in linea | MPL-2.0 |
| [resvg](https://github.com/linebender/resvg) | icone SVG dei siti | Apache-2.0 / MIT |
| [Inno Setup](https://jrsoftware.org/isinfo.php) | crea l'installer | licenza di Inno Setup |

Le liste di filtri sono file di dati distribuiti senza modifiche accanto al programma (aggregazione):
la loro licenza vale per le liste, non per il codice di Renvo. Le versioni aggiornate vengono
scaricate dalle fonti originali indicate sopra.

Per avere l'elenco completo e aggiornato delle dipendenze Rust con la loro licenza:
`cargo install cargo-about` e poi `cargo about generate`, oppure `cargo tree`.

## Marchi

I nomi dei motori di ricerca (DuckDuckGo, Startpage, Brave Search, Ecosia, Google) sono marchi dei
rispettivi proprietari e sono usati solo per indicare il servizio scelto. Renvo non include i loro
loghi né alcuna icona di siti: nelle impostazioni e nella pagina iniziale mostra l'icona (favicon)
che ciascun sito pubblica per essere riconosciuto nei browser, scaricata dal sito stesso, come fanno
tutti i browser. Finché l'icona non arriva, o se il sito non la pubblica, mostra l'iniziale del nome.

"Firefox" e "Mozilla" sono marchi di Mozilla Foundation; "Brave" è un marchio di Brave Software;
"GitHub" è un marchio di GitHub, Inc. Sono citati solo per indicare l'origine dei componenti o
come riferimento. Renvo non è affiliato a queste aziende né approvato da loro.
