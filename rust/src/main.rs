//! DownTube Rust pilot (beta branch, issue #2).
//!
//! A wrapper-only experiment: the menu, configuration, and yt-dlp argument
//! sets mirror the Python app in `src/downtube/`, while yt-dlp, ffmpeg,
//! deno, and bgutil-pot remain external processes exactly as today.
//! See `rust/PILOT.md` for scope, deviations, and measured results.

mod cli;
mod config;
mod menu;

use cli::{App, Outcome};

fn main() {
    let mut app = App::new();
    match app.run() {
        Outcome::Eof => {
            println!("\nSaindo...");
        }
        Outcome::Fatal => {
            std::process::exit(1);
        }
        Outcome::Ok => {}
    }
}
