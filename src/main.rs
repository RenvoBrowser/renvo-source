//! Renvo: browser leggero in Rust basato su Servo, con blocco di tracker e pop-up.

// In release niente finestra di console.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod delegate;
mod cert;
mod i18n;
mod internal;
mod icons;
mod keyutils;
mod prefs;
mod probe;
mod privacy;
mod settings;
mod suggest;
mod theme;
mod update;
mod ui;
mod viewer;

use winit::event_loop::EventLoop;

fn main() {
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .ok();

    let mut args = app::Args { private: false, url: None };
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--private" | "-p" => args.private = true,
            // Un file del computer ("Apri con Renvo"): audio e video passano dal lettore.
            other if !other.starts_with('-') && std::path::Path::new(other).is_file() => {
                args.url = viewer::url_for(std::path::Path::new(other)).map(|u| u.to_string());
            },
            other if !other.starts_with('-') => args.url = Some(other.to_owned()),
            _ => {},
        }
    }

    let event_loop = EventLoop::<app::AppEvent>::with_user_event()
        .build()
        .expect("impossibile creare il ciclo degli eventi");
    let mut app = app::App::new(&event_loop, args);
    if let Err(error) = event_loop.run_app(&mut app) {
        eprintln!("Renvo si è chiuso con un errore: {error}");
    }
}
