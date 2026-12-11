//! Full-screen TUI (ratatui + crossterm).
//!
//! The state machine ([`UiState`]) is pure and testable: it turns key/paste
//! events into [`Effect`]s. The event loop executes effects, suspending the
//! terminal around backend calls (`fetch_heights` / `run_download`) that
//! may print progress to the normal screen.

use std::io::{self, Stdout};
use std::panic;

use crossterm::{
    cursor::Show,
    event::{
        self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEvent, KeyEventKind,
        KeyModifiers,
    },
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
    ExecutableCommand,
};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout, Position, Rect},
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap},
    Frame, Terminal,
};

use crate::cli::{App, DownloadKind};

type AppTerminal = Terminal<CrosstermBackend<Stdout>>;

const MAIN_ITEMS: [&str; 4] = ["Baixar música", "Baixar playlist", "Baixar vídeo", "Sair"];
const FINAL_ITEMS: [&str; 2] = ["Voltar ao menu", "Baixar outro"];
const NAV_HELP: &str = "↑/↓ navegar · Enter confirmar · Esc voltar · Ctrl+C sair";
const LINK_HELP: &str = "Enter confirmar · Esc voltar · Ctrl+C sair";
const MESSAGE_HELP: &str = "Enter continuar · Esc voltar · Ctrl+C sair";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LinkKind {
    Music,
    Playlist,
    Video,
}

impl LinkKind {
    pub(crate) fn title(self) -> &'static str {
        match self {
            LinkKind::Music => "Música",
            LinkKind::Playlist => "Playlist",
            LinkKind::Video => "Vídeo",
        }
    }

    pub(crate) fn to_download_kind(self, height: i64) -> DownloadKind {
        match self {
            LinkKind::Music => DownloadKind::Music,
            LinkKind::Playlist => DownloadKind::Playlist,
            LinkKind::Video => DownloadKind::Video(height),
        }
    }
}

impl From<DownloadKind> for LinkKind {
    fn from(kind: DownloadKind) -> Self {
        match kind {
            DownloadKind::Music => LinkKind::Music,
            DownloadKind::Playlist => LinkKind::Playlist,
            DownloadKind::Video(_) => LinkKind::Video,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // BackToMain is part of the message-action API for future screens.
pub(crate) enum MessageAction {
    BackToLink(LinkKind),
    BackToMain,
    ExitApp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Screen {
    Main {
        selected: usize,
    },
    Link {
        kind: LinkKind,
        input: String,
    },
    Heights {
        link: String,
        heights: Vec<i64>,
        selected: usize,
    },
    Message {
        text: String,
        action: MessageAction,
    },
    Final {
        kind: LinkKind,
        selected: usize,
    },
}

/// Work for the event loop; the pure state machine never touches the backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Effect {
    None,
    Exit,
    FetchHeights { link: String },
    Download { kind: DownloadKind, link: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UiState {
    pub(crate) screen: Screen,
}

impl Default for UiState {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether a character key should be treated as text input. Plain typing
/// (no modifiers, or Shift) is text. Ctrl-alone and Alt-alone chords are
/// commands and are rejected. Ctrl+Alt together is AltGr on Windows (used
/// by PT-BR layouts for characters such as `/` and `?`), so it is text.
fn is_text_input(modifiers: KeyModifiers) -> bool {
    let ctrl = modifiers.contains(KeyModifiers::CONTROL);
    let alt = modifiers.contains(KeyModifiers::ALT);
    !(ctrl ^ alt)
}

impl UiState {
    pub(crate) fn new() -> Self {
        UiState {
            screen: Screen::Main { selected: 0 },
        }
    }

    pub(crate) fn handle_key(&mut self, key: KeyEvent) -> Effect {
        // Ctrl+C exits from anywhere, before any screen-specific handling.
        let ctrl_c = matches!(key.code, KeyCode::Char(c) if c.eq_ignore_ascii_case(&'c'))
            && key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl_c {
            return Effect::Exit;
        }

        // Take the screen out so each arm can freely build its replacement.
        let current = std::mem::replace(&mut self.screen, Screen::Main { selected: 0 });
        match current {
            Screen::Main { selected } => {
                let mut selected = selected;
                match key.code {
                    KeyCode::Up | KeyCode::Char('k') => {
                        selected = selected.saturating_sub(1);
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        selected = (selected + 1).min(MAIN_ITEMS.len() - 1);
                    }
                    KeyCode::Enter => {
                        let (screen, effect) = match selected {
                            0 => (
                                Screen::Link {
                                    kind: LinkKind::Music,
                                    input: String::new(),
                                },
                                Effect::None,
                            ),
                            1 => (
                                Screen::Link {
                                    kind: LinkKind::Playlist,
                                    input: String::new(),
                                },
                                Effect::None,
                            ),
                            2 => (
                                Screen::Link {
                                    kind: LinkKind::Video,
                                    input: String::new(),
                                },
                                Effect::None,
                            ),
                            _ => (Screen::Main { selected }, Effect::Exit),
                        };
                        self.screen = screen;
                        return effect;
                    }
                    KeyCode::Char('q') | KeyCode::Esc => {
                        self.screen = Screen::Main { selected };
                        return Effect::Exit;
                    }
                    _ => {}
                }
                self.screen = Screen::Main { selected };
                Effect::None
            }
            Screen::Link { kind, input } => {
                let mut input = input;
                match key.code {
                    KeyCode::Esc => {
                        self.screen = Screen::Main { selected: 0 };
                        return Effect::None;
                    }
                    KeyCode::Enter if input.is_empty() => {
                        self.screen = Screen::Main { selected: 0 };
                        return Effect::None;
                    }
                    KeyCode::Enter => {
                        let link = input.clone();
                        self.screen = Screen::Link { kind, input };
                        return match kind {
                            LinkKind::Video => Effect::FetchHeights { link },
                            LinkKind::Music | LinkKind::Playlist => Effect::Download {
                                kind: kind.to_download_kind(0),
                                link,
                            },
                        };
                    }
                    KeyCode::Backspace => {
                        input.pop();
                    }
                    KeyCode::Char(c) if is_text_input(key.modifiers) => {
                        input.push(c);
                    }
                    _ => {}
                }
                self.screen = Screen::Link { kind, input };
                Effect::None
            }
            Screen::Heights {
                link,
                heights,
                selected,
            } => {
                let mut selected = selected;
                match key.code {
                    KeyCode::Up | KeyCode::Char('k') => {
                        selected = selected.saturating_sub(1);
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        if heights.is_empty() {
                            selected = 0;
                        } else {
                            selected = (selected + 1).min(heights.len() - 1);
                        }
                    }
                    KeyCode::Enter => {
                        if let Some(height) = heights.get(selected).copied() {
                            self.screen = Screen::Heights {
                                link: link.clone(),
                                heights,
                                selected,
                            };
                            return Effect::Download {
                                kind: LinkKind::Video.to_download_kind(height),
                                link,
                            };
                        }
                    }
                    KeyCode::Esc => {
                        self.screen = Screen::Main { selected: 0 };
                        return Effect::None;
                    }
                    _ => {}
                }
                self.screen = Screen::Heights {
                    link,
                    heights,
                    selected,
                };
                Effect::None
            }
            Screen::Message { text, action } => {
                match key.code {
                    KeyCode::Enter | KeyCode::Esc => match action {
                        MessageAction::BackToLink(kind) => {
                            self.screen = Screen::Link {
                                kind,
                                input: String::new(),
                            };
                            return Effect::None;
                        }
                        MessageAction::BackToMain => {
                            self.screen = Screen::Main { selected: 0 };
                            return Effect::None;
                        }
                        MessageAction::ExitApp => {
                            self.screen = Screen::Message { text, action };
                            return Effect::Exit;
                        }
                    },
                    _ => {}
                }
                self.screen = Screen::Message { text, action };
                Effect::None
            }
            Screen::Final { kind, selected } => {
                let mut selected = selected;
                match key.code {
                    KeyCode::Up | KeyCode::Char('k') => {
                        selected = selected.saturating_sub(1);
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        selected = (selected + 1).min(FINAL_ITEMS.len() - 1);
                    }
                    KeyCode::Enter => {
                        self.screen = match selected {
                            1 => Screen::Link {
                                kind,
                                input: String::new(),
                            },
                            _ => Screen::Main { selected: 0 },
                        };
                        return Effect::None;
                    }
                    KeyCode::Esc => {
                        self.screen = Screen::Main { selected: 0 };
                        return Effect::None;
                    }
                    _ => {}
                }
                self.screen = Screen::Final { kind, selected };
                Effect::None
            }
        }
    }

    /// Append pasted text to the link input (Link screen only), flattened
    /// to a single trimmed line.
    pub(crate) fn handle_paste(&mut self, text: &str) {
        if let Screen::Link { input, .. } = &mut self.screen {
            let cleaned: String = text
                .trim()
                .chars()
                .filter(|c| !c.is_control())
                .collect();
            input.push_str(&cleaned);
        }
    }
}

/// Best-effort terminal restore: normal screen, raw mode off, cursor shown.
fn restore_terminal() {
    let _ = disable_raw_mode();
    let mut stdout = io::stdout();
    let _ = stdout.execute(LeaveAlternateScreen);
    let _ = stdout.execute(DisableBracketedPaste);
    let _ = stdout.execute(Show);
}

fn install_panic_hook() {
    let previous_hook = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        restore_terminal();
        previous_hook(info);
    }));
}

/// Show the normal screen so backend output is visible. Best effort.
fn suspend_terminal(terminal: &mut AppTerminal) {
    let _ = terminal.show_cursor();
    let _ = disable_raw_mode();
    let mut stdout = io::stdout();
    let _ = stdout.execute(LeaveAlternateScreen);
    let _ = stdout.execute(DisableBracketedPaste);
}

/// Enter raw mode + alternate screen + bracketed paste with a fresh terminal.
fn enter_terminal() -> io::Result<AppTerminal> {
    enable_raw_mode()?;
    let result = (|| -> io::Result<AppTerminal> {
        let mut stdout = io::stdout();
        stdout.execute(EnterAlternateScreen)?;
        stdout.execute(EnableBracketedPaste)?;
        let mut terminal = Terminal::new(CrosstermBackend::new(stdout))?;
        terminal.clear()?;
        Ok(terminal)
    })();
    if result.is_err() {
        restore_terminal();
    }
    result
}

// Resume after suspension is the same sequence as entering: a fresh terminal.
fn resume_terminal() -> io::Result<AppTerminal> {
    enter_terminal()
}

/// Run the full-screen UI. `Err` is returned only when terminal
/// initialization (or re-initialization after suspension) fails, so the
/// caller can fall back to the box menu.
pub fn run(app: &mut App) -> Result<(), String> {
    install_panic_hook();
    let mut terminal = enter_terminal().map_err(|e| e.to_string())?;
    let mut state = UiState::new();
    let mut init_error: Option<String> = None;

    loop {
        if terminal.draw(|frame| draw(frame, &state)).is_err() {
            break;
        }
        let event = match event::read() {
            Ok(event) => event,
            Err(_) => break,
        };
        let effect = match event {
            Event::Key(key) if key.kind == KeyEventKind::Press => state.handle_key(key),
            Event::Paste(text) => {
                state.handle_paste(&text);
                Effect::None
            }
            _ => Effect::None,
        };
        match effect {
            Effect::None => {}
            Effect::Exit => break,
            Effect::FetchHeights { link } => {
                suspend_terminal(&mut terminal);
                let result = app.fetch_heights(&link);
                match resume_terminal() {
                    Ok(new_terminal) => {
                        terminal = new_terminal;
                        state.screen = match result {
                            Err(msg) => Screen::Message {
                                text: msg,
                                action: MessageAction::ExitApp,
                            },
                            Ok(None) => Screen::Message {
                                text: "Não foi possível obter as informações do vídeo.".to_string(),
                                action: MessageAction::BackToLink(LinkKind::Video),
                            },
                            Ok(Some(heights)) if heights.is_empty() => Screen::Message {
                                text: "Nenhuma resolução de vídeo encontrada!".to_string(),
                                action: MessageAction::BackToLink(LinkKind::Video),
                            },
                            Ok(Some(heights)) => Screen::Heights {
                                link,
                                heights,
                                selected: 0,
                            },
                        };
                    }
                    Err(e) => {
                        init_error = Some(e.to_string());
                        break;
                    }
                }
            }
            Effect::Download { kind, link } => {
                let link_kind = LinkKind::from(kind);
                suspend_terminal(&mut terminal);
                let result = app.run_download(kind, &link);
                match resume_terminal() {
                    Ok(new_terminal) => {
                        terminal = new_terminal;
                        state.screen = match result {
                            Ok(()) => Screen::Final {
                                kind: link_kind,
                                selected: 0,
                            },
                            Err(msg) => Screen::Message {
                                text: format!("{msg}\n\nLink: {link}"),
                                action: MessageAction::BackToLink(link_kind),
                            },
                        };
                    }
                    Err(e) => {
                        init_error = Some(e.to_string());
                        break;
                    }
                }
            }
        }
    }

    let _ = terminal.show_cursor();
    drop(terminal);
    restore_terminal();
    match init_error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

fn help_text(screen: &Screen) -> &'static str {
    match screen {
        Screen::Link { .. } => LINK_HELP,
        Screen::Message { .. } => MESSAGE_HELP,
        _ => NAV_HELP,
    }
}

fn render_list(frame: &mut Frame, area: Rect, items: Vec<ListItem<'static>>, selected: usize) {
    let list = List::new(items)
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
        .highlight_symbol("▸ ");
    let mut list_state = ListState::default();
    list_state.select(Some(selected));
    frame.render_stateful_widget(list, area, &mut list_state);
}

fn draw(frame: &mut Frame, state: &UiState) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(0), Constraint::Length(3)])
        .split(frame.area());
    let area = chunks[0];
    let footer_area = chunks[1];

    let title = match &state.screen {
        Screen::Link { kind, .. } => format!("DownTube - Baixar {}", kind.title()),
        Screen::Message { .. } => "DownTube - Aviso".to_string(),
        _ => "DownTube".to_string(),
    };
    let block = Block::default().borders(Borders::ALL).title(title);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    match &state.screen {
        Screen::Main { selected } => {
            let items: Vec<ListItem<'static>> =
                MAIN_ITEMS.iter().map(|item| ListItem::new(*item)).collect();
            render_list(frame, inner, items, *selected);
        }
        Screen::Heights {
            heights, selected, ..
        } => {
            let items: Vec<ListItem<'static>> = heights
                .iter()
                .map(|h| ListItem::new(format!("{h}p")))
                .collect();
            render_list(frame, inner, items, *selected);
        }
        Screen::Final { selected, .. } => {
            let items: Vec<ListItem<'static>> = FINAL_ITEMS
                .iter()
                .map(|item| ListItem::new(*item))
                .collect();
            render_list(frame, inner, items, *selected);
        }
        Screen::Link { input, .. } => {
            let rows = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(3),
                    Constraint::Length(3),
                    Constraint::Min(0),
                ])
                .split(inner);
            frame.render_widget(
                Paragraph::new(
                    "Cole o link abaixo e pressione Enter.\nDeixe vazio para voltar ao menu.",
                )
                .wrap(Wrap { trim: true }),
                rows[0],
            );
            let field_block = Block::default().borders(Borders::ALL).title("Link");
            let field_inner = field_block.inner(rows[1]);
            frame.render_widget(field_block, rows[1]);
            if field_inner.width > 0 && field_inner.height > 0 {
                let chars: Vec<char> = input.chars().collect();
                let avail = usize::from(field_inner.width).saturating_sub(1).max(1);
                let start = chars.len().saturating_sub(avail);
                let visible: String = chars[start..].iter().collect();
                if input.is_empty() {
                    frame.render_widget(
                        Paragraph::new("https://...")
                            .style(Style::default().fg(Color::DarkGray)),
                        field_inner,
                    );
                } else {
                    frame.render_widget(Paragraph::new(visible.as_str()), field_inner);
                }
                let offset = visible.chars().count() as u16;
                frame.set_cursor_position(Position {
                    x: field_inner.x.saturating_add(offset),
                    y: field_inner.y,
                });
            }
        }
        Screen::Message { text, .. } => {
            frame.render_widget(
                Paragraph::new(format!("{text}\n\nPressione Enter para continuar."))
                    .wrap(Wrap { trim: true }),
                inner,
            );
        }
    }

    let footer = Paragraph::new(help_text(&state.screen))
        .block(Block::default().borders(Borders::ALL).title("Ajuda"));
    frame.render_widget(footer, footer_area);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn ctrl_c() -> KeyEvent {
        KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)
    }

    fn at(screen: Screen) -> UiState {
        UiState { screen }
    }

    fn typed(state: &mut UiState, text: &str) {
        for c in text.chars() {
            assert_eq!(state.handle_key(key(KeyCode::Char(c))), Effect::None);
        }
    }

    #[test]
    fn link_kind_titles_and_download_kinds() {
        assert_eq!(LinkKind::Music.title(), "Música");
        assert_eq!(LinkKind::Playlist.title(), "Playlist");
        assert_eq!(LinkKind::Video.title(), "Vídeo");
        assert_eq!(LinkKind::Music.to_download_kind(999), DownloadKind::Music);
        assert_eq!(
            LinkKind::Playlist.to_download_kind(999),
            DownloadKind::Playlist
        );
        assert_eq!(
            LinkKind::Video.to_download_kind(720),
            DownloadKind::Video(720)
        );
        assert_eq!(LinkKind::from(DownloadKind::Music), LinkKind::Music);
        assert_eq!(LinkKind::from(DownloadKind::Playlist), LinkKind::Playlist);
        assert_eq!(LinkKind::from(DownloadKind::Video(42)), LinkKind::Video);
    }

    #[test]
    fn main_navigation_clamps_and_enter_opens_link() {
        let mut state = UiState::new();
        assert_eq!(state.screen, Screen::Main { selected: 0 });
        // Clamp at the top (no wrap).
        assert_eq!(state.handle_key(key(KeyCode::Up)), Effect::None);
        assert_eq!(state.screen, Screen::Main { selected: 0 });
        assert_eq!(state.handle_key(key(KeyCode::Down)), Effect::None);
        assert_eq!(state.handle_key(key(KeyCode::Char('j'))), Effect::None);
        assert_eq!(state.handle_key(key(KeyCode::Char('j'))), Effect::None);
        assert_eq!(state.screen, Screen::Main { selected: 3 });
        // Clamp at the bottom.
        assert_eq!(state.handle_key(key(KeyCode::Down)), Effect::None);
        assert_eq!(state.screen, Screen::Main { selected: 3 });
        assert_eq!(state.handle_key(key(KeyCode::Char('k'))), Effect::None);
        assert_eq!(state.screen, Screen::Main { selected: 2 });

        for (selected, kind) in [
            (0, LinkKind::Music),
            (1, LinkKind::Playlist),
            (2, LinkKind::Video),
        ] {
            let mut state = at(Screen::Main { selected });
            assert_eq!(state.handle_key(key(KeyCode::Enter)), Effect::None);
            assert_eq!(
                state.screen,
                Screen::Link {
                    kind,
                    input: String::new()
                }
            );
        }

        // "Sair" exits on Enter; 'q' and Esc exit too.
        let mut state = at(Screen::Main { selected: 3 });
        assert_eq!(state.handle_key(key(KeyCode::Enter)), Effect::Exit);
        for code in [KeyCode::Char('q'), KeyCode::Esc] {
            let mut state = UiState::new();
            assert_eq!(state.handle_key(key(code)), Effect::Exit);
        }
    }

    #[test]
    fn link_typing_backspace_and_enter_effects() {
        let mut state = at(Screen::Link {
            kind: LinkKind::Music,
            input: String::new(),
        });
        typed(&mut state, "ab");
        assert_eq!(
            state.screen,
            Screen::Link {
                kind: LinkKind::Music,
                input: "ab".to_string()
            }
        );
        assert_eq!(state.handle_key(key(KeyCode::Backspace)), Effect::None);
        assert_eq!(
            state.screen,
            Screen::Link {
                kind: LinkKind::Music,
                input: "a".to_string()
            }
        );
        assert_eq!(
            state.handle_key(key(KeyCode::Enter)),
            Effect::Download {
                kind: DownloadKind::Music,
                link: "a".to_string()
            }
        );

        let mut state = at(Screen::Link {
            kind: LinkKind::Playlist,
            input: String::new(),
        });
        typed(&mut state, "pl");
        assert_eq!(
            state.handle_key(key(KeyCode::Enter)),
            Effect::Download {
                kind: DownloadKind::Playlist,
                link: "pl".to_string()
            }
        );

        let mut state = at(Screen::Link {
            kind: LinkKind::Video,
            input: String::new(),
        });
        typed(&mut state, "v");
        assert_eq!(
            state.handle_key(key(KeyCode::Enter)),
            Effect::FetchHeights {
                link: "v".to_string()
            }
        );

        // Ctrl/Alt-modified characters do not append.
        let mut state = at(Screen::Link {
            kind: LinkKind::Music,
            input: "a".to_string(),
        });
        for modifiers in [KeyModifiers::CONTROL, KeyModifiers::ALT] {
            let event = KeyEvent::new(KeyCode::Char('x'), modifiers);
            assert_eq!(state.handle_key(event), Effect::None);
            assert_eq!(
                state.screen,
                Screen::Link {
                    kind: LinkKind::Music,
                    input: "a".to_string()
                }
            );
        }
    }

    #[test]
    fn link_accepts_altgr_characters_used_by_pt_br_layouts() {
        // Regression: on PT-BR keyboards, '/' and '?' arrive via AltGr,
        // which Windows reports as CONTROL|ALT together. Those characters
        // must be typed into the link instead of being swallowed (they
        // previously mangled pasted/typed URLs at exactly those positions).
        let mut state = at(Screen::Link {
            kind: LinkKind::Music,
            input: "https:".to_string(),
        });
        let altgr = KeyModifiers::CONTROL | KeyModifiers::ALT;
        for c in ['/', '/', '?', '='] {
            assert_eq!(
                state.handle_key(KeyEvent::new(KeyCode::Char(c), altgr)),
                Effect::None
            );
        }
        assert_eq!(
            state.handle_key(KeyEvent::new(KeyCode::Char('X'), KeyModifiers::SHIFT)),
            Effect::None
        );
        assert_eq!(
            state.screen,
            Screen::Link {
                kind: LinkKind::Music,
                input: "https://?=X".to_string()
            }
        );
        // Pasting a full URL keeps every punctuation character intact.
        state.handle_paste("youtu.be/abc?si=1");
        assert_eq!(
            state.screen,
            Screen::Link {
                kind: LinkKind::Music,
                input: "https://?=Xyoutu.be/abc?si=1".to_string()
            }
        );
    }

    #[test]
    fn link_empty_enter_and_esc_return_to_main() {
        let mut state = at(Screen::Link {
            kind: LinkKind::Video,
            input: String::new(),
        });
        assert_eq!(state.handle_key(key(KeyCode::Enter)), Effect::None);
        assert_eq!(state.screen, Screen::Main { selected: 0 });

        let mut state = at(Screen::Link {
            kind: LinkKind::Music,
            input: "x".to_string(),
        });
        assert_eq!(state.handle_key(key(KeyCode::Esc)), Effect::None);
        assert_eq!(state.screen, Screen::Main { selected: 0 });
    }

    #[test]
    fn paste_appends_trimmed_single_line_only_on_link() {
        let mut state = at(Screen::Link {
            kind: LinkKind::Music,
            input: "https://".to_string(),
        });
        state.handle_paste(" example.com\n");
        assert_eq!(
            state.screen,
            Screen::Link {
                kind: LinkKind::Music,
                input: "https://example.com".to_string(),
            }
        );
        state.handle_paste("a\nb\r\n");
        assert_eq!(
            state.screen,
            Screen::Link {
                kind: LinkKind::Music,
                input: "https://example.comab".to_string(),
            }
        );

        let mut state = UiState::new();
        state.handle_paste("ignored");
        assert_eq!(state.screen, Screen::Main { selected: 0 });
    }

    #[test]
    fn heights_selection_effect() {
        let heights = || Screen::Heights {
            link: "v".to_string(),
            heights: vec![360, 720, 1080],
            selected: 0,
        };
        let mut state = at(heights());
        assert_eq!(state.handle_key(key(KeyCode::Up)), Effect::None);
        assert_eq!(state.screen, heights());
        assert_eq!(state.handle_key(key(KeyCode::Down)), Effect::None);
        assert_eq!(state.handle_key(key(KeyCode::Char('j'))), Effect::None);
        assert_eq!(state.handle_key(key(KeyCode::Char('j'))), Effect::None);
        assert_eq!(
            state.screen,
            Screen::Heights {
                link: "v".to_string(),
                heights: vec![360, 720, 1080],
                selected: 2
            }
        );
        assert_eq!(state.handle_key(key(KeyCode::Char('k'))), Effect::None);
        assert_eq!(
            state.handle_key(key(KeyCode::Enter)),
            Effect::Download {
                kind: DownloadKind::Video(720),
                link: "v".to_string()
            }
        );

        let mut state = at(heights());
        assert_eq!(state.handle_key(key(KeyCode::Esc)), Effect::None);
        assert_eq!(state.screen, Screen::Main { selected: 0 });
    }

    #[test]
    fn final_defaults_and_both_choices() {
        // Default selection is 0 ("Voltar ao menu").
        let mut state = at(Screen::Final {
            kind: LinkKind::Video,
            selected: 0,
        });
        assert_eq!(state.handle_key(key(KeyCode::Enter)), Effect::None);
        assert_eq!(state.screen, Screen::Main { selected: 0 });

        // "Baixar outro" reopens the link screen for the same kind.
        let mut state = at(Screen::Final {
            kind: LinkKind::Video,
            selected: 0,
        });
        assert_eq!(state.handle_key(key(KeyCode::Down)), Effect::None);
        assert_eq!(
            state.screen,
            Screen::Final {
                kind: LinkKind::Video,
                selected: 1
            }
        );
        assert_eq!(state.handle_key(key(KeyCode::Down)), Effect::None);
        assert_eq!(
            state.screen,
            Screen::Final {
                kind: LinkKind::Video,
                selected: 1
            }
        );
        assert_eq!(state.handle_key(key(KeyCode::Enter)), Effect::None);
        assert_eq!(
            state.screen,
            Screen::Link {
                kind: LinkKind::Video,
                input: String::new()
            }
        );

        let mut state = at(Screen::Final {
            kind: LinkKind::Playlist,
            selected: 1,
        });
        assert_eq!(state.handle_key(key(KeyCode::Esc)), Effect::None);
        assert_eq!(state.screen, Screen::Main { selected: 0 });
    }

    #[test]
    fn message_actions() {
        for code in [KeyCode::Enter, KeyCode::Esc] {
            let mut state = at(Screen::Message {
                text: "t".to_string(),
                action: MessageAction::BackToLink(LinkKind::Playlist),
            });
            assert_eq!(state.handle_key(key(code)), Effect::None);
            assert_eq!(
                state.screen,
                Screen::Link {
                    kind: LinkKind::Playlist,
                    input: String::new()
                }
            );

            let mut state = at(Screen::Message {
                text: "t".to_string(),
                action: MessageAction::BackToMain,
            });
            assert_eq!(state.handle_key(key(code)), Effect::None);
            assert_eq!(state.screen, Screen::Main { selected: 0 });

            let mut state = at(Screen::Message {
                text: "t".to_string(),
                action: MessageAction::ExitApp,
            });
            assert_eq!(state.handle_key(key(code)), Effect::Exit);
        }
    }

    #[test]
    fn ctrl_c_exits_from_any_screen() {
        for screen in [
            Screen::Main { selected: 1 },
            Screen::Link {
                kind: LinkKind::Music,
                input: "x".to_string(),
            },
            Screen::Heights {
                link: "v".to_string(),
                heights: vec![720],
                selected: 0,
            },
            Screen::Message {
                text: "t".to_string(),
                action: MessageAction::BackToMain,
            },
            Screen::Final {
                kind: LinkKind::Music,
                selected: 1,
            },
        ] {
            let expected = screen.clone();
            let mut state = at(screen);
            assert_eq!(state.handle_key(ctrl_c()), Effect::Exit);
            assert_eq!(state.screen, expected);
        }
    }
}
