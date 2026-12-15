//! DownTube — Rust TUI wrapper for yt-dlp.
//!
//! yt-dlp, ffmpeg, ffprobe, deno, and bgutil-pot run as external processes.
//! On Windows release builds the helpers and the vendored PO Token plugin
//! are embedded in the executable and extracted on first run (see
//! `payload.rs`); development and Arch Linux builds resolve them from the
//! dev layout or system paths.
//!
//! Interface selection: the compact TUI (`tui`) runs when stdin/stdout
//! are terminals; otherwise — or with `--box` / `DOWNTUBE_UI=box` — the
//! numbered-box menu (`cli` + `menu`) runs as fallback.

mod cli;
mod config;
mod menu;
mod payload;
mod tui;

use std::io::IsTerminal;

use cli::{App, Outcome};

fn wants_box() -> bool {
    if std::env::args().skip(1).any(|a| a == "--box") {
        return true;
    }
    matches!(std::env::var("DOWNTUBE_UI").as_deref(), Ok("box"))
}

fn main() {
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
