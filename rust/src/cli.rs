//! Download actions, main loop, and UI backend shared by the TUI and the
//! numbered-box fallback. Initialization of yt-dlp/bgutil is lazy, a failed
//! metadata spawn is reported as a message, and EOF at any prompt exits
//! cleanly.

use std::collections::BTreeSet;
use std::io::{self, BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc};

use serde::Deserialize;

use crate::cleanup;
use crate::config::{ensure_ytdlp, start_bgutil, BgutilGuard, Config};
use crate::menu;

/// Which download a UI (box menu or TUI) wants to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadKind {
    Music,
    Playlist,
    Video(i64),
}

impl DownloadKind {
    pub fn args(&self, cfg: &Config) -> Vec<String> {
        match *self {
            DownloadKind::Music => cfg.args_music(),
            DownloadKind::Playlist => cfg.args_playlist(),
            DownloadKind::Video(height) => cfg.args_video(height),
        }
    }

    /// Destination root whose new intermediates are removed after a failed
    /// or cancelled run (issue #12).
    fn output_dir<'a>(&self, cfg: &'a Config) -> &'a std::path::Path {
        match *self {
            DownloadKind::Music | DownloadKind::Playlist => &cfg.music_dir,
            DownloadKind::Video(_) => &cfg.video_dir,
        }
    }

    /// MP3 targets: any downloaded source stream is an intermediate.
    fn is_audio(&self) -> bool {
        !matches!(self, DownloadKind::Video(_))
    }
}

/// Runs a download and, when it fails, removes the intermediate files the
/// run created in the destination folder (issue #12).
fn with_cleanup<F>(kind: DownloadKind, cfg: &Config, run: F) -> Result<(), String>
where
    F: FnOnce() -> Result<(), String>,
{
    let before = cleanup::snapshot(kind.output_dir(cfg));
    let result = run();
    if result.is_err() {
        cleanup::remove_leftovers(&before, kind.is_audio());
    }
    result
}

pub struct App {
    cfg: Config,
    runtime_ready: bool,
    _bgutil: Option<BgutilGuard>,
}

/// Top-level outcomes: normal exit, Ctrl+C/EOF exit, or a fatal error code
/// (yt-dlp could not be obtained at all).
pub enum Outcome {
    Ok,
    Eof,
    Fatal,
}

fn limpar_tela() {
    print!("\x1b[2J\x1b[H");
    let _ = io::stdout().flush();
}

#[derive(Debug, Deserialize)]
struct FormatInfo {
    #[serde(default)]
    vcodec: Option<String>,
    #[serde(default)]
    height: Option<serde_json::Value>,
}

/// Pure height extraction from a `yt-dlp -J` document: heights of formats
/// with a video codec, deduplicated and sorted. Returns `None` when the JSON
/// cannot be parsed.
fn parse_heights(json_text: &str) -> Option<Vec<i64>> {
    #[derive(Debug, Deserialize)]
    struct Info {
        #[serde(default)]
        formats: Vec<FormatInfo>,
    }
    let info: Info = serde_json::from_str(json_text).ok()?;
    let mut heights = BTreeSet::new();
    for format in &info.formats {
        let has_video = format.vcodec.as_deref() != Some("none");
        let height = format.height.as_ref().and_then(|v| {
            v.as_i64()
                .or_else(|| v.as_f64().map(|f| f as i64))
                .filter(|h| *h != 0)
        });
        if has_video {
            if let Some(h) = height {
                heights.insert(h);
            }
        }
    }
    Some(heights.into_iter().collect())
}

/// Decodes one raw output line lossily, stripping the trailing CR/LF.
///
/// yt-dlp on Windows writes piped output in the locale codepage (cp1252),
/// so accented characters arrive as single bytes such as `0xE1` — invalid
/// UTF-8. `BufRead::lines()` (which validates UTF-8) errors on those lines;
/// breaking out of the read loop then drops the reader, closes the pipe,
/// and yt-dlp's next write fails with `[Errno 22] Invalid argument` plus a
/// CPython shutdown-flush failure (exit code 120, issue #10).
fn lossy_line(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .rposition(|b| *b != b'\n' && *b != b'\r')
        .map(|i| i + 1)
        .unwrap_or(0);
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

/// Forwards lines from a child process output stream to `tx` until EOF,
/// decoding each line lossily (see [`lossy_line`]). A failed send (the TUI
/// receiver is gone, e.g. after a force-quit) does not stop the draining:
/// the child must never be left writing to a closed pipe.
fn forward_lossy_lines<R: BufRead>(reader: R, tx: mpsc::Sender<String>) {
    let mut reader = reader;
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) => break,
            Ok(_) => {
                let _ = tx.send(lossy_line(&buf));
            }
            Err(_) => break,
        }
    }
}

impl App {
    pub fn new() -> Self {
        App {
            cfg: Config::new(),
            runtime_ready: false,
            _bgutil: None,
        }
    }

    /// Lazy runtime initialization: ensures yt-dlp and starts bgutil-pot on
    /// the first download-related action.
    fn ensure_runtime(&mut self) -> Result<(), Outcome> {
        if self.runtime_ready {
            return Ok(());
        }
        if let Err(e) = ensure_ytdlp(&self.cfg) {
            if !self.cfg.quiet {
                eprintln!("[erro] Não foi possível baixar o yt-dlp: {e}");
            }
            return Err(Outcome::Fatal);
        }
        self._bgutil = start_bgutil(&self.cfg);
        self.runtime_ready = true;
        Ok(())
    }

    /// Box-menu execution: runs yt-dlp inheriting the terminal (raw log
    /// visible) and reports failures as messages instead of pausing for
    /// input. The TUI uses `run_download_streaming` instead.
    pub fn executar_status(&self, kind: DownloadKind, args: &[String]) -> Result<(), String> {
        with_cleanup(kind, &self.cfg, || {
            match Command::new(&self.cfg.ytdlp).args(args).status() {
                Ok(status) if status.success() => Ok(()),
                Ok(status) => Err(format!(
                    "O download falhou (yt-dlp retornou código {}).",
                    status.code().unwrap_or(-1)
                )),
                Err(e) => Err(format!("Erro ao executar o yt-dlp: {e}")),
            }
        })
    }

    fn executar(&self, kind: DownloadKind, args: &[String]) -> bool {
        match self.executar_status(kind, args) {
            Ok(()) => true,
            Err(msg) => {
                println!("\n{msg}");
                menu::pausar();
                false
            }
        }
    }

    /// String version of the lazy initialization, for UIs that drive the
    /// backend directly (the TUI). Caller is responsible for terminal
    /// suspension: initialization may print download progress.
    pub fn ensure_runtime_string(&mut self) -> Result<(), String> {
        match self.ensure_runtime() {
            Ok(()) => Ok(()),
            Err(Outcome::Fatal) => Err("Não foi possível baixar o yt-dlp.".to_string()),
            Err(_) => Err("Inicialização interrompida.".to_string()),
        }
    }

    /// Suppress backend console prints while the TUI owns the
    /// terminal (the TUI re-enables them on exit for the box fallback).
    pub fn set_quiet(&mut self, quiet: bool) {
        self.cfg.quiet = quiet;
    }

    /// Ensures the runtime and lists the available heights for a video link.
    pub fn fetch_heights(&mut self, link: &str) -> Result<Option<Vec<i64>>, String> {
        self.ensure_runtime_string()?;
        Ok(self.listar_alturas(link))
    }

    /// Runs one download with stdout/stderr piped, forwarding output lines
    /// (with `--progress --newline`, so progress arrives line by line) to
    /// `tx` instead of the terminal. The child pid is published in `pid`
    /// so the caller can cancel the download; `cancelled` is also checked
    /// after runtime initialization (which can take a while on first run)
    /// and right after spawning, closing the window where a cancel lands
    /// before any pid exists to kill.
    pub fn run_download_streaming(
        &mut self,
        kind: DownloadKind,
        link: &str,
        tx: mpsc::Sender<String>,
        pid: Arc<AtomicU32>,
        cancelled: Arc<AtomicBool>,
    ) -> Result<(), String> {
        self.ensure_runtime_string()?;
        if cancelled.load(Ordering::SeqCst) {
            return Err("Download cancelado.".to_string());
        }
        let mut args = kind.args(&self.cfg);
        args.push("--progress".to_string());
        args.push("--newline".to_string());
        args.push(link.to_string());
        with_cleanup(kind, &self.cfg, || {
            self.spawn_streaming(&args, tx, pid, cancelled)
        })
    }

    fn spawn_streaming(
        &self,
        args: &[String],
        tx: mpsc::Sender<String>,
        pid: Arc<AtomicU32>,
        cancelled: Arc<AtomicBool>,
    ) -> Result<(), String> {
        let mut child = Command::new(&self.cfg.ytdlp)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Erro ao executar o yt-dlp: {e}"))?;
        pid.store(child.id(), Ordering::SeqCst);
        if cancelled.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            pid.store(0, Ordering::SeqCst);
            return Err("Download cancelado.".to_string());
        }
        let stderr_tx = tx.clone();
        let stderr_reader = child.stderr.take().map(|stderr| {
            std::thread::spawn(move || {
                forward_lossy_lines(BufReader::new(stderr), stderr_tx);
            })
        });
        if let Some(stdout) = child.stdout.take() {
            forward_lossy_lines(BufReader::new(stdout), tx);
        }
        let status = child.wait();
        pid.store(0, Ordering::SeqCst);
        if let Some(reader) = stderr_reader {
            let _ = reader.join();
        }
        match status {
            Ok(status) if status.success() => Ok(()),
            Ok(status) => Err(format!(
                "O download falhou (yt-dlp retornou código {}).",
                status.code().unwrap_or(-1)
            )),
            Err(e) => Err(format!("Erro ao executar o yt-dlp: {e}")),
        }
    }

    /// True = download another, False = back to the main menu.
    fn menu_final(&self, tipo: &str) -> Result<bool, Outcome> {
        let mut aviso = "";
        loop {
            limpar_tela();
            let escolha = menu::perguntar(&menu::linhas_final(tipo, aviso), "Escolha uma opção: ")
                .ok_or(Outcome::Eof)?;
            match escolha.as_str() {
                "2" => return Ok(true),
                "1" | "0" | "" => return Ok(false),
                _ => aviso = "Opção inválida.",
            }
        }
    }

    fn baixar_em_loop(&mut self, tipo: &str, kind: DownloadKind) -> Result<(), Outcome> {
        loop {
            limpar_tela();
            let link =
                menu::perguntar(&menu::linhas_link(tipo), "Link: ").ok_or(Outcome::Eof)?;
            if link.is_empty() {
                return Ok(());
            }
            self.ensure_runtime()?;
            let mut args = kind.args(&self.cfg);
            args.push(link);
            if !self.executar(kind, &args) {
                continue;
            }
            if !self.menu_final(tipo)? {
                return Ok(());
            }
        }
    }

    fn acao_musica(&mut self) -> Result<(), Outcome> {
        self.baixar_em_loop("Música", DownloadKind::Music)
    }

    fn acao_playlist(&mut self) -> Result<(), Outcome> {
        self.baixar_em_loop("Playlist", DownloadKind::Playlist)
    }

    fn listar_alturas(&self, link: &str) -> Option<Vec<i64>> {
        let mut args = self.cfg.args_metadata();
        args.push(link.to_string());
        let output = Command::new(&self.cfg.ytdlp)
            .args(&args)
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        parse_heights(&text)
    }

    fn acao_video(&mut self) -> Result<(), Outcome> {
        loop {
            limpar_tela();
            let link =
                menu::perguntar(&menu::linhas_link("Vídeo"), "Link: ").ok_or(Outcome::Eof)?;
            if link.is_empty() {
                return Ok(());
            }
            self.ensure_runtime()?;
            let alturas = match self.listar_alturas(&link) {
                Some(a) => a,
                None => {
                    println!("\nNão foi possível obter as informações do vídeo.");
                    menu::pausar();
                    continue;
                }
            };
            if alturas.is_empty() {
                println!("Nenhuma resolução de vídeo encontrada!");
                menu::pausar();
                continue;
            }

            let mut aviso = String::new();
            let escolha = loop {
                limpar_tela();
                let resposta = menu::perguntar(
                    &menu::linhas_resolucao(&alturas, &aviso),
                    "Escolha uma opção: ",
                )
                .ok_or(Outcome::Eof)?;
                if resposta.is_empty() || resposta == "0" {
                    return Ok(());
                }
                match resposta.parse::<usize>() {
                    Ok(n) if (1..=alturas.len()).contains(&n) => break n,
                    _ => aviso = "Opção inválida.".to_string(),
                }
            };

            let altura = alturas[escolha - 1];
            limpar_tela();
            println!("Baixando em {altura}p...\n");
            let kind = DownloadKind::Video(altura);
            let mut args = kind.args(&self.cfg);
            args.push(link);
            if !self.executar(kind, &args) {
                continue;
            }
            if !self.menu_final("Vídeo")? {
                return Ok(());
            }
        }
    }

    pub fn run(&mut self) -> Outcome {
        let mut aviso = String::new();
        loop {
            limpar_tela();
            let escolha =
                match menu::perguntar(&menu::linhas_principal(&aviso), "Escolha uma opção: ") {
                    Some(e) => e,
                    None => return Outcome::Eof,
                };
            aviso.clear();
            if escolha == "0" {
                return Outcome::Ok;
            }
            let result = match escolha.as_str() {
                "1" => self.acao_musica(),
                "2" => self.acao_playlist(),
                "3" => self.acao_video(),
                _ => {
                    aviso = "Opção inválida.".to_string();
                    continue;
                }
            };
            if let Err(outcome) = result {
                return outcome;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_heights_dedups_sorts_and_filters() {
        let json = r#"{"formats":[
            {"vcodec":"avc1","height":720},
            {"vcodec":"avc1","height":1080},
            {"vcodec":"avc1","height":720},
            {"vcodec":"none","height":2160},
            {"vcodec":"avc1"},
            {"height":360}
        ]}"#;
        assert_eq!(parse_heights(json), Some(vec![360, 720, 1080]));
    }

    #[test]
    fn parse_heights_rejects_garbage() {
        assert_eq!(parse_heights("not json"), None);
    }

    #[test]
    fn lossy_line_decodes_cp1252_and_strips_crlf() {
        // Valid UTF-8 text passes through untouched.
        assert_eq!(
            lossy_line("triste, louca ou má\r\n".as_bytes()),
            "triste, louca ou má"
        );
        // cp1252 byte 0xE1 (á) is invalid UTF-8: replaced, not an error.
        assert_eq!(
            lossy_line(b"triste, louca ou m\xE1.webm\r\n"),
            "triste, louca ou m\u{FFFD}.webm"
        );
        assert_eq!(lossy_line(b"\r\n"), "");
        assert_eq!(lossy_line(b""), "");
    }

    #[test]
    fn forward_lossy_lines_drains_past_invalid_utf8() {
        // Regression test for issue #10: lines after the invalid-UTF-8 one
        // must still be forwarded (before, the loop broke and closed the
        // pipe, failing yt-dlp with Errno 22 / exit 120).
        let input: &[u8] = b"one\ntriste, louca ou m\xE1.webm\nthree-no-newline";
        let (tx, rx) = mpsc::channel();
        forward_lossy_lines(std::io::Cursor::new(input), tx);
        let got: Vec<String> = rx.iter().collect();
        assert_eq!(
            got,
            vec![
                "one".to_string(),
                "triste, louca ou m\u{FFFD}.webm".to_string(),
                "three-no-newline".to_string(),
            ]
        );
    }
}
