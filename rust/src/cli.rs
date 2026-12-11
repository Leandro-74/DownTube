//! Actions and main loop, mirroring `src/downtube/cli.py` (Python v1.1.1).
//!
//! Differences: screen clearing uses an ANSI sequence instead of spawning a
//! shell (`os.system("cls"/"clear")`), initialization of yt-dlp/bgutil is
//! lazy, a failed metadata spawn is reported instead of raising, and EOF
//! from any prompt exits cleanly like the Python top-level handler.

use std::collections::BTreeSet;
use std::io::{self, Write};
use std::process::Command;

use serde::Deserialize;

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
}

pub struct App {
    cfg: Config,
    runtime_ready: bool,
    _bgutil: Option<BgutilGuard>,
}

/// Matches the Python top-level outcomes: normal exit, Ctrl+C/EOF exit, or a
/// fatal error code (yt-dlp could not be obtained at all).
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

/// Pure height extraction from a `yt-dlp -J` document, mirroring
/// `_listar_alturas`: heights of formats with a video codec, deduplicated
/// and sorted. Returns `None` when the JSON cannot be parsed.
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

impl App {
    pub fn new() -> Self {
        App {
            cfg: Config::new(),
            runtime_ready: false,
            _bgutil: None,
        }
    }

    /// Lazy equivalent of the Python import-time initialization.
    fn ensure_runtime(&mut self) -> Result<(), Outcome> {
        if self.runtime_ready {
            return Ok(());
        }
        if let Err(e) = ensure_ytdlp(&self.cfg) {
            eprintln!("[erro] Não foi possível baixar o yt-dlp: {e}");
            return Err(Outcome::Fatal);
        }
        self._bgutil = start_bgutil(&self.cfg);
        self.runtime_ready = true;
        Ok(())
    }

    /// UI-agnostic execution: runs yt-dlp inheriting the terminal and
    /// reports failures as messages instead of pausing for input. The box
    /// menu turns the message into print + pause; the TUI shows it on its
    /// own screen (with the terminal suspended while yt-dlp runs).
    pub fn executar_status(&self, args: &[String]) -> Result<(), String> {
        match Command::new(&self.cfg.ytdlp).args(args).status() {
            Ok(status) if status.success() => Ok(()),
            Ok(status) => Err(format!(
                "O download falhou (yt-dlp retornou código {}).",
                status.code().unwrap_or(-1)
            )),
            Err(e) => Err(format!("Erro ao executar o yt-dlp: {e}")),
        }
    }

    fn executar(&self, args: &[String]) -> bool {
        match self.executar_status(args) {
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

    /// Ensures the runtime (with the terminal suspended by the caller) and
    /// lists the available heights for a video link.
    pub fn fetch_heights(&mut self, link: &str) -> Result<Option<Vec<i64>>, String> {
        self.ensure_runtime_string()?;
        Ok(self.listar_alturas(link))
    }

    /// Ensures the runtime and runs one download inheriting the terminal.
    /// The caller must suspend any full-screen UI around this call.
    pub fn run_download(&mut self, kind: DownloadKind, link: &str) -> Result<(), String> {
        self.ensure_runtime_string()?;
        let mut args = kind.args(&self.cfg);
        args.push(link.to_string());
        self.executar_status(&args)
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

    fn baixar_em_loop<F>(&mut self, tipo: &str, montar_args: F) -> Result<(), Outcome>
    where
        F: Fn(&Config) -> Vec<String>,
    {
        loop {
            limpar_tela();
            let link =
                menu::perguntar(&menu::linhas_link(tipo), "Link: ").ok_or(Outcome::Eof)?;
            if link.is_empty() {
                return Ok(());
            }
            self.ensure_runtime()?;
            let mut args = montar_args(&self.cfg);
            args.push(link);
            if !self.executar(&args) {
                continue;
            }
            if !self.menu_final(tipo)? {
                return Ok(());
            }
        }
    }

    fn acao_musica(&mut self) -> Result<(), Outcome> {
        self.baixar_em_loop("Música", |cfg| cfg.args_music())
    }

    fn acao_playlist(&mut self) -> Result<(), Outcome> {
        self.baixar_em_loop("Playlist", |cfg| cfg.args_playlist())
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
            let mut args = self.cfg.args_video(altura);
            args.push(link);
            if !self.executar(&args) {
                continue;
            }
            if !self.menu_final("Vídeo")? {
                return Ok(());
            }
        }
    }

    pub fn run(&mut self) -> Outcome {
        // Note: the Python version also resizes/centers the Windows console
        // window (`console.py`). The pilot skips that cosmetics-only step;
        // it is scheduled for phase 3 (see rust/PILOT.md).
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
}
