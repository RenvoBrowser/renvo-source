# Patch alle dipendenze

`servo-paint-api` è una copia della versione 0.9.0 pubblicata su crates.io
(licenza MPL-2.0, © The Servo Project Developers). L'unica modifica è in
`rendering_context.rs`, in `WindowRenderingContext::new_with_optional_refresh_driver`:
con la variabile d'ambiente `RENVO_SOFTWARE_RENDER` il contesto usa l'adattatore
software (WARP su Windows) invece della scheda video. Renvo la imposta all'avvio
quando l'opzione "Usa l'accelerazione hardware" è spenta.
