//! DownTube — Rust TUI wrapper for yt-dlp.
//!
//! yt-dlp, ffmpeg, QuickJS (qjs), and bgutil-pot run as external processes.
//! On Windows release builds the lightweight helpers and the vendored PO
//! Token plugin are embedded in the executable and extracted on first run
//! (see `payload.rs`); development and Arch Linux builds resolve them from
//! the dev layout or system paths. Embedded builds check upstream releases
//! at startup and update outdated tools before the UI opens (`update.rs`).
//!
//! Interface selection: the compact TUI (`tui`) runs when stdin/stdout
//! are terminals; otherwise — or with `--box` / `DOWNTUBE_UI=box` — the
//! numbered-box menu (`cli` + `menu`) runs as fallback.

mod cleanup;
mod cli;
mod config;
mod menu;
mod payload;
mod tui;
mod update;

use std::io::IsTerminal;

use cli::{App, Outcome};

fn wants_box() -> bool {
    if std::env::args().skip(1).any(|a| a == "--box") {
        return true;
    }
    matches!(std::env::var("DOWNTUBE_UI").as_deref(), Ok("box"))
}

fn main() {
    if std::env::var("DOWNTUBE_BIN_DIR")
        .map(|v| v.is_empty())
        .unwrap_or(true)
    {
        let cache_dir = config::cache_dir();
        let _ = std::fs::create_dir_all(&cache_dir);
        if let Some(payload_dir) = payload::extract_if_needed(&cache_dir) {
            update::check_and_update(&payload_dir);
        }
    }
    let mut app = App::new();
    let outcome = if wants_box() || !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        app.run()
    } else {
        match tui::run(&mut app) {
            Ok(()) => Outcome::Ok,
            Err(_) => app.run(),
        }
    };
    match outcome {
        Outcome::Eof => {
            println!("\nSaindo...");
        }
        Outcome::Fatal => {
            std::process::exit(1);
        }
        Outcome::Ok => {}
    }
}
