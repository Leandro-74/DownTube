//! Terminal presentation, mirroring `src/downtube/menu.py` (Python v1.1.1):
//! same Unicode box (72 columns), same texts, same ANSI prompt positioning.
//! The only differences are the removed horizontal/vertical centering
//! padding (no terminal-size crate in the pilot) and EOF handling: reading
//! past end-of-input returns `None` instead of raising `EOFError`.

use std::io::{self, Write};

pub const WIDTH: usize = 72;
const ESC: &str = "\x1b";

fn linha(texto: &str) -> String {
    let content = format!(" {texto}");
    let len = content.chars().count();
    let pad = WIDTH.saturating_sub(len);
    format!("║{content}{}║", " ".repeat(pad))
}

fn topo() -> String {
    format!("╔{}╗", "═".repeat(WIDTH))
}

fn sep() -> String {
    format!("╠{}╣", "═".repeat(WIDTH))
}

fn fundo() -> String {
    format!("╚{}╝", "═".repeat(WIDTH))
}

pub fn linhas_principal(aviso: &str) -> Vec<String> {
    let mut linhas = vec![
        "DownTube".to_string(),
        "Vídeos, músicas e playlists do YouTube".to_string(),
        sep(),
        "1. Baixar música".to_string(),
        "2. Baixar playlist".to_string(),
        "3. Baixar vídeo".to_string(),
        "0. Sair".to_string(),
    ];
    if !aviso.is_empty() {
        linhas.push(sep());
        linhas.push(aviso.to_string());
    }
    linhas
}

pub fn linhas_link(tipo: &str) -> Vec<String> {
    vec![
        format!("DownTube - Baixar {tipo}"),
        sep(),
        "Cole o link abaixo e pressione Enter.".to_string(),
        "Deixe vazio para voltar.".to_string(),
    ]
}

pub fn linhas_resolucao(alturas: &[i64], aviso: &str) -> Vec<String> {
    let mut linhas = vec!["DownTube - Escolher resolução".to_string(), sep()];
    for (i, altura) in alturas.iter().enumerate() {
        linhas.push(format!("{}. {}p", i + 1, altura));
    }
    linhas.push(sep());
    linhas.push("0. Cancelar".to_string());
    if !aviso.is_empty() {
        linhas.push(aviso.to_string());
    }
    linhas
}

pub fn linhas_final(tipo: &str, aviso: &str) -> Vec<String> {
    let mut linhas = vec![
        format!("DownTube - Baixar {tipo}"),
        sep(),
        "Download concluído!".to_string(),
        sep(),
        "1. Voltar ao menu".to_string(),
        "2. Baixar outro".to_string(),
    ];
    if !aviso.is_empty() {
        linhas.push(sep());
        linhas.push(aviso.to_string());
    }
    linhas
}

fn abrir_caixa(linhas: &[String], prompt: &str) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{}", topo());
    for linha in linhas {
        if linha.starts_with('╠') {
            let _ = writeln!(out, "{linha}");
        } else {
            let _ = writeln!(out, "{}", crate::menu::linha(linha));
        }
    }
    let _ = writeln!(out, "{}", sep());
    let texto = format!(" {prompt}");
    let len = texto.chars().count();
    let pad = WIDTH.saturating_sub(len).max(1);
    let _ = writeln!(out, "║{texto}{}║", " ".repeat(pad));
    let _ = writeln!(out, "{}", fundo());
    let col = 2 + len;
    let _ = write!(out, "{ESC}[2A{ESC}[{col}G");
    let _ = out.flush();
}

fn fechar_caixa() {
    let mut out = io::stdout().lock();
    let _ = write!(out, "{ESC}[1B");
    let _ = out.flush();
}

fn read_line() -> Option<String> {
    let mut buf = String::new();
    match io::stdin().read_line(&mut buf) {
        Ok(0) => None,
        Ok(_) => Some(buf.trim().to_string()),
        Err(_) => None,
    }
}

/// Draws the box, reads the answer typed inside it, and returns it trimmed.
/// `None` means end-of-input (EOF), mirroring Python's `EOFError`.
pub fn perguntar(linhas: &[String], prompt: &str) -> Option<String> {
    abrir_caixa(linhas, prompt);
    let valor = read_line();
    fechar_caixa();
    valor
}

/// Waits for the user to read a message before clearing the screen.
pub fn pausar() {
    print!("\nPressione ENTER para continuar...");
    let _ = io::stdout().flush();
    let _ = read_line();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linha_pads_to_width() {
        let rendered = linha("abc");
        assert_eq!(rendered.chars().count(), WIDTH + 2);
        assert!(rendered.starts_with('║'));
        assert!(rendered.ends_with('║'));
    }

    #[test]
    fn principal_menu_texts_match_python() {
        let linhas = linhas_principal("Opção inválida.");
        assert_eq!(linhas[0], "DownTube");
        assert_eq!(linhas[3], "1. Baixar música");
        assert_eq!(linhas[6], "0. Sair");
        assert_eq!(linhas[linhas.len() - 1], "Opção inválida.");
    }
}
