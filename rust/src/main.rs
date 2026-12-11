//! DownTube Rust pilot (beta branch, issues #2 and #5).
//!
//! A wrapper-only experiment: the menu, configuration, and yt-dlp argument
//! sets mirror the Python app in `src/downtube/`, while yt-dlp, ffmpeg,
//! deno, and bgutil-pot remain external processes exactly as today.
//! See `rust/PILOT.md` for scope, deviations, and measured results.
//!
//! Interface selection: the full-screen TUI (`tui`) runs when stdin/stdout
//! are terminals; otherwise — or with `--box` / `DOWNTUBE_UI=box` — the
//! numbered-box menu (`cli` + `menu`) runs as fallback.

mod cli;
mod config;
mod menu;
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
