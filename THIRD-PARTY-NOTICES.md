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
| [Inno Setup](https://jrsoftware.org/isinfo.php) | crea l'installer | licenza di Inno Setup |

Le liste di filtri sono file di dati distribuiti senza modifiche accanto al programma (aggregazione):
la loro licenza vale per le liste, non per il codice di Renvo. Le versioni aggiornate vengono
scaricate dalle fonti originali indicate sopra.

Per avere l'elenco completo e aggiornato delle dipendenze Rust con la loro licenza:
`cargo install cargo-about` e poi `cargo about generate`, oppure `cargo tree`.

## Marchi

"Firefox" e "Mozilla" sono marchi di Mozilla Foundation; "Brave" è un marchio di Brave Software;
"GitHub" è un marchio di GitHub, Inc. Sono citati solo per indicare l'origine dei componenti o
come riferimento. Renvo non è affiliato a queste aziende né approvato da loro.
