# Patch alle dipendenze

`servo-paint-api` è una copia della versione 0.9.0 pubblicata su crates.io
(licenza MPL-2.0, © The Servo Project Developers). L'unica modifica è in
`rendering_context.rs`, in `WindowRenderingContext::new_with_optional_refresh_driver`:
con la variabile d'ambiente `RENVO_SOFTWARE_RENDER` il contesto usa l'adattatore
software (WARP su Windows) invece della scheda video. Renvo la imposta all'avvio
quando l'opzione "Usa l'accelerazione hardware" è spenta.

`servo-script` è una copia della versione 0.9.0 pubblicata su crates.io (licenza MPL-2.0,
© The Servo Project Developers). Le modifiche sono solo in `dom/svg/svgsvgelement.rs`, nella
copia del sottoalbero che Servo disegna per ogni `<svg>` in linea:

- `strip_xmlns_attributes`: un attributo `xmlns` scritto esplicitamente nella pagina finiva
  serializzato due volte, l'XML non era valido e l'icona non veniva disegnata (logo di Reddit,
  testata de Il Post, molte icone);
- `process_single_use_element`: accetta anche `xlink:href` oltre a `href`.

Il resto (colore del testo per `currentColor`, variabili CSS) lo passa lo script
`assets/js/svg-fix.js`, che Renvo inserisce in ogni pagina.
