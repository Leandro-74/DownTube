//! Compact TUI (ratatui + crossterm): a centered panel sized to the
//! content, in brand red, instead of filling the whole terminal.
//!
//! The state machine ([`UiState`]) is pure and testable: it turns key/paste
//! events into [`Effect`]s. The event loop executes effects on a worker
//! thread: height fetching and downloads run there with yt-dlp output
//! piped back line by line, so the panel stays up showing a spinner /
//! progress bar instead of dumping the raw yt-dlp log.

use std::io::{self, Stdout};
use std::panic;
#[cfg(windows)]
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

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
    text::{Line, Span},
    widgets::{Block, Borders, Gauge, List, ListItem, ListState, Paragraph, Wrap},
    Frame, Terminal,
};

use crate::cli::{App, DownloadKind};

type AppTerminal = Terminal<CrosstermBackend<Stdout>>;

const MAIN_ITEMS: [&str; 4] = ["Baixar música", "Baixar playlist", "Baixar vídeo", "Sair"];
const FINAL_ITEMS: [&str; 2] = ["Voltar ao menu", "Baixar outro"];
const NAV_HELP: &str = "↑/↓ navegar · Enter confirmar · Esc voltar · Ctrl+C sair";
const LINK_HELP: &str = "Enter confirmar · Esc voltar · Ctrl+C sair";
const MESSAGE_HELP: &str = "Enter continuar · Esc voltar · Ctrl+C sair";
const PROGRESS_HELP: &str = "Ctrl+C cancelar download";
const LOADING_HELP: &str = "Ctrl+C cancelar busca";
/// Brand red.
const BRAND: Color = Color::Rgb(0xbf, 0x00, 0x00);
/// Desired panel width; smaller terminals get the full width.
const PANEL_WIDTH: u16 = 64;
/// ASCII spinner: braille frames render as near-invisible dots in some
/// terminal fonts, plain ASCII renders everywhere.
const SPINNER_FRAMES: [&str; 4] = ["|", "/", "-", "\\"];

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
    /// Fetching video heights on the worker thread (spinner only).
    Loading {
        status: String,
        tick: u64,
    },
    /// Download in progress on the worker thread: short status derived
    /// from yt-dlp output lines, plus a percent when yt-dlp reports one.
    Progress {
        kind: LinkKind,
        link: String,
        status: String,
        percent: Option<u16>,
        tick: u64,
        last_error: Option<String>,
    },
}

/// Work for the event loop; the pure state machine never touches the backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Effect {
    None,
    Exit,
    FetchHeights { link: String },
    Download { kind: DownloadKind, link: String },
    /// Ctrl+C while a worker download is running: kill yt-dlp, keep waiting.
    CancelDownload,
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
        // Ctrl+C exits from anywhere, except during a worker download,
        // where it cancels yt-dlp instead of abandoning the worker.
        let ctrl_c = matches!(key.code, KeyCode::Char(c) if c.eq_ignore_ascii_case(&'c'))
            && key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl_c {
            return match self.screen {
                Screen::Progress { .. } | Screen::Loading { .. } => Effect::CancelDownload,
                _ => Effect::Exit,
            };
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
            // Busy screens ignore keys; the event loop polls them while the
            // worker runs (Ctrl+C is handled above as CancelDownload).
            Screen::Loading { .. } | Screen::Progress { .. } => {
                self.screen = current;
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

    /// Fold one raw yt-dlp output line into the Progress screen. Lines that
    /// carry no percent, status, or error are ignored (no log dump).
    pub(crate) fn apply_download_line(&mut self, line: &str) {
        if let Screen::Progress {
            status,
            percent,
            last_error,
            ..
        } = &mut self.screen
        {
            if let Some(p) = parse_percent(line) {
                *percent = Some(p);
            }
            if let Some(s) = status_from_line(line) {
                *status = sanitize_display(&s);
            }
            if let Some(e) = line.strip_prefix("ERROR:") {
                *last_error = Some(sanitize_display(e.trim()));
            }
        }
    }

    /// Advance the spinner on busy screens.
    pub(crate) fn tick(&mut self) {
        match &mut self.screen {
            Screen::Loading { tick, .. } | Screen::Progress { tick, .. } => *tick += 1,
            _ => {}
        }
    }
}

/// Extract the percent from a yt-dlp progress line such as
/// `[download]  45.3% of ~  10.00MiB at  1.23MiB/s ETA 00:05`.
fn parse_percent(line: &str) -> Option<u16> {
    let idx = line.find("% of")?;
    let token = line[..idx].split_whitespace().last()?;
    let value: f64 = token.parse().ok()?;
    Some(value.round().clamp(0.0, 100.0) as u16)
}

/// Short human status for the few yt-dlp lines worth showing; `None` for
/// everything else (webpage fetching, ffmpeg chatter, warnings, ...).
fn status_from_line(line: &str) -> Option<String> {
    if let Some(destination) = line
        .strip_prefix("[download] Destination:")
        .or_else(|| line.strip_prefix("[ExtractAudio] Destination:"))
    {
        let path = destination.trim();
        let name = path
            .rsplit(['/', '\\'])
            .next()
            .filter(|n| !n.is_empty())
            .unwrap_or(path);
        return Some(name.to_string());
    }
    if line.starts_with("[download] Downloading item") {
        return Some(line.trim_start_matches("[download] ").to_string());
    }
    if line.starts_with("[Merger]") {
        return Some("Mesclando áudio e vídeo…".to_string());
    }
    if line.contains("Convertor") || line.starts_with("[VideoConvertor]") {
        return Some("Convertendo vídeo…".to_string());
    }
    None
}

fn spinner_frame(tick: u64) -> &'static str {
    SPINNER_FRAMES[(tick % SPINNER_FRAMES.len() as u64) as usize]
}

/// Replace characters outside printable ASCII / Latin-1 (plus a few common
/// punctuation marks) with a single '?' per run. Media titles routinely
/// contain glyphs a given terminal font lacks, which render as tofu
/// rectangles; '?' keeps the line readable in every font.
fn sanitize_display(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut replaced = false;
    for c in text.chars() {
        let supported = (' '..='~').contains(&c)
            || ('\u{a0}'..='\u{ff}').contains(&c)
            || matches!(c, '…' | '—' | '–' | '·');
        if supported {
            out.push(c);
            replaced = false;
        } else if !replaced {
            out.push('?');
            replaced = true;
        }
    }
    out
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

enum WorkerResult {
    Heights {
        link: String,
        result: Result<Option<Vec<i64>>, String>,
    },
    Download(Result<(), String>),
}

struct BusyWorker {
    pid: Arc<AtomicU32>,
    /// Set on cancel; the download worker checks it before spawning.
    cancel_flag: Arc<AtomicBool>,
    /// Download output lines; `None` for height fetches (no line stream).
    lines: Option<mpsc::Receiver<String>>,
    done: mpsc::Receiver<(App, WorkerResult)>,
    cancelled: bool,
}

fn spawn_fetch(app: App, link: String) -> BusyWorker {
    let (done_tx, done) = mpsc::channel();
    std::thread::spawn(move || {
        let mut app = app;
        let result = app.fetch_heights(&link);
        let _ = done_tx.send((app, WorkerResult::Heights { link, result }));
    });
    BusyWorker {
        pid: Arc::new(AtomicU32::new(0)),
        cancel_flag: Arc::new(AtomicBool::new(false)),
        lines: None,
        done,
        cancelled: false,
    }
}

fn spawn_download(app: App, kind: DownloadKind, link: String) -> BusyWorker {
    let (line_tx, lines) = mpsc::channel();
    let (done_tx, done) = mpsc::channel();
    let pid = Arc::new(AtomicU32::new(0));
    let pid_for_worker = pid.clone();
    let cancel_flag = Arc::new(AtomicBool::new(false));
    let flag_for_worker = cancel_flag.clone();
    std::thread::spawn(move || {
        let mut app = app;
        let result =
            app.run_download_streaming(kind, &link, line_tx, pid_for_worker, flag_for_worker);
        let _ = done_tx.send((app, WorkerResult::Download(result)));
    });
    BusyWorker {
        pid,
        cancel_flag,
        lines: Some(lines),
        done,
        cancelled: false,
    }
}

fn kill_pid(pid: u32) {
    #[cfg(unix)]
    unsafe {
        libc::kill(pid as i32, libc::SIGTERM);
    }
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

/// Run the TUI. `Err` is returned only when terminal initialization
/// fails, so the caller can fall back to the box menu.
pub fn run(app: &mut App) -> Result<(), String> {
    install_panic_hook();
    app.set_quiet(true);
    let mut terminal = match enter_terminal() {
        Ok(t) => t,
        Err(e) => {
            app.set_quiet(false);
            return Err(e.to_string());
        }
    };
    // The App moves to the worker thread for fetch/download and comes
    // back through the done channel; a placeholder sits in `*app` meanwhile.
    let mut owned: Option<App> = Some(std::mem::replace(app, App::new()));
    let mut state = UiState::new();
    let mut worker: Option<BusyWorker> = None;

    loop {
        if terminal.draw(|frame| draw(frame, &state)).is_err() {
            break;
        }

        if let Some(busy) = &mut worker {
            // Poll briefly so the spinner animates and progress lines flow.
            if event::poll(Duration::from_millis(100)).unwrap_or(false) {
                if let Ok(Event::Key(key)) = event::read() {
                    if key.kind == KeyEventKind::Press
                        && state.handle_key(key) == Effect::CancelDownload
                    {
                        let pid = busy.pid.load(Ordering::SeqCst);
                        if pid > 0 {
                            kill_pid(pid);
                        }
                        if busy.cancelled {
                            // Second Ctrl+C: stop waiting and exit. The
                            // worker thread is detached and its late
                            // result is dropped with the process.
                            break;
                        }
                        busy.cancelled = true;
                        busy.cancel_flag.store(true, Ordering::SeqCst);
                        match &mut state.screen {
                            Screen::Progress { status, .. }
                            | Screen::Loading { status, .. } => {
                                *status = "Cancelando…".to_string();
                            }
                            _ => {}
                        }
                    }
                }
            }
            state.tick();
            if let Some(lines) = &busy.lines {
                while let Ok(line) = lines.try_recv() {
                    state.apply_download_line(&line);
                }
            }
            if let Ok((returned, result)) = busy.done.try_recv() {
                let cancelled = busy.cancelled;
                owned = Some(returned);
                worker = None;
                state.screen = match result {
                    WorkerResult::Heights { .. } if cancelled => Screen::Message {
                        text: "Busca cancelada.".to_string(),
                        action: MessageAction::BackToLink(LinkKind::Video),
                    },
                    WorkerResult::Heights { link, result } => match result {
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
                    },
                    WorkerResult::Download(result) => {
                        let (link_kind, link, last_error) = match &state.screen {
                            Screen::Progress {
                                kind,
                                link,
                                last_error,
                                ..
                            } => (*kind, link.clone(), last_error.clone()),
                            _ => (LinkKind::Music, String::new(), None),
                        };
                        match (result, cancelled) {
                            (Ok(()), _) => Screen::Final {
                                kind: link_kind,
                                selected: 0,
                            },
                            (Err(_), true) => Screen::Message {
                                text: "Download cancelado.".to_string(),
                                action: MessageAction::BackToLink(link_kind),
                            },
                            (Err(msg), false) => {
                                let detail = last_error
                                    .map(|e| format!("\n{e}"))
                                    .unwrap_or_default();
                                Screen::Message {
                                    text: format!("{msg}{detail}\n\nLink: {link}"),
                                    action: MessageAction::BackToLink(link_kind),
                                }
                            }
                        }
                    }
                };
            }
            continue;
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
            Effect::None | Effect::CancelDownload => {}
            Effect::Exit => break,
            Effect::FetchHeights { link } => {
                state.screen = Screen::Loading {
                    status: "Obtendo informações do vídeo…".to_string(),
                    tick: 0,
                };
                let taken = owned.take().expect("app is idle outside the worker");
                worker = Some(spawn_fetch(taken, link));
            }
            Effect::Download { kind, link } => {
                let link_kind = LinkKind::from(kind);
                state.screen = Screen::Progress {
                    kind: link_kind,
                    link: link.clone(),
                    status: "Baixando…".to_string(),
                    percent: None,
                    tick: 0,
                    last_error: None,
                };
                let taken = owned.take().expect("app is idle outside the worker");
                worker = Some(spawn_download(taken, kind, link));
            }
        }
    }

    let _ = terminal.show_cursor();
    drop(terminal);
    restore_terminal();
    if let Some(real) = owned.take() {
        *app = real;
    }
    app.set_quiet(false);
    Ok(())
}

fn help_text(screen: &Screen) -> &'static str {
    match screen {
        Screen::Link { .. } => LINK_HELP,
        Screen::Message { .. } => MESSAGE_HELP,
        Screen::Progress { .. } => PROGRESS_HELP,
        Screen::Loading { .. } => LOADING_HELP,
        _ => NAV_HELP,
    }
}

/// Center a `width`x`height` rect in `area`, clamped to the terminal.
fn centered_rect(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}

fn wrapped_lines(text: &str, width: u16) -> u16 {
    let width = width.max(1);
    text.lines()
        .map(|line| {
            let len = line.chars().count() as u16;
            len.div_ceil(width).max(1)
        })
        .sum()
}

/// Panel height per screen: content rows + borders + title row + help line.
fn panel_height(screen: &Screen, panel_width: u16) -> u16 {
    let inner_width = panel_width.saturating_sub(2).max(1);
    let content: u16 = match screen {
        Screen::Main { .. } => MAIN_ITEMS.len() as u16 + 1,
        Screen::Heights { heights, .. } => heights.len().max(1) as u16,
        Screen::Final { .. } => FINAL_ITEMS.len() as u16 + 1,
        Screen::Link { .. } => 6,
        Screen::Message { text, .. } => {
            let body = format!("{text}\n\nPressione Enter para continuar.");
            wrapped_lines(&body, inner_width).clamp(3, 12)
        }
        Screen::Loading { .. } => 3,
        Screen::Progress { .. } => 5,
    };
    content + 4
}

fn render_list(frame: &mut Frame, area: Rect, items: Vec<ListItem<'static>>, selected: usize) {
    let list = List::new(items)
        .highlight_style(
            Style::default()
                .fg(BRAND)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▸ ");
    let mut list_state = ListState::default();
    list_state.select(Some(selected));
    frame.render_stateful_widget(list, area, &mut list_state);
}

fn draw(frame: &mut Frame, state: &UiState) {
    let panel_width = PANEL_WIDTH.min(frame.area().width);
    let area = centered_rect(
        frame.area(),
        panel_width,
        panel_height(&state.screen, panel_width),
    );
    if area.width == 0 || area.height == 0 {
        return;
    }

    let title = match &state.screen {
        Screen::Link { kind, .. } => format!("DownTube - Baixar {}", kind.title()),
        Screen::Message { .. } => "DownTube - Aviso".to_string(),
        Screen::Progress { .. } => "DownTube - Baixando".to_string(),
        _ => "DownTube".to_string(),
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(BRAND));
    let inner_all = block.inner(area);
    frame.render_widget(block, area);
    // Title on its own row inside the panel, below the top border, so
    // the border line never runs through the title text.
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(1),
        ])
        .split(inner_all);
    let title_area = chunks[0];
    let inner = chunks[1];
    let footer_area = chunks[2];
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            format!(" {title}"),
            Style::default().fg(BRAND).add_modifier(Modifier::BOLD),
        ))),
        title_area,
    );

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
            // No block title here either: it would sit on the field's
            // border line. The instructions above already name the field.
            let field_block = Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(BRAND));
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
        Screen::Loading { status, tick } => {
            frame.render_widget(
                Paragraph::new(Line::from(vec![
                    Span::styled(
                        spinner_frame(*tick),
                        Style::default().fg(BRAND).add_modifier(Modifier::BOLD),
                    ),
                    Span::raw(" "),
                    Span::raw(status.as_str()),
                ])),
                inner,
            );
        }
        Screen::Progress {
            status,
            percent,
            tick,
            ..
        } => {
            // Inset by 2 columns so neither the status nor the gauge bar
            // touches the panel borders.
            let inset = Rect {
                x: inner.x.saturating_add(2),
                y: inner.y,
                width: inner.width.saturating_sub(4),
                height: inner.height,
            };
            let content = if inset.width > 0 { inset } else { inner };
            let rows = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(2),
                    Constraint::Length(1),
                    Constraint::Length(1),
                ])
                .split(content);
            // Single status line: spinner prefix + status (which already
            // reads "Baixando…" until yt-dlp reports a destination).
            frame.render_widget(
                Paragraph::new(Line::from(vec![
                    Span::styled(
                        spinner_frame(*tick),
                        Style::default().fg(BRAND).add_modifier(Modifier::BOLD),
                    ),
                    Span::raw(" "),
                    Span::raw(status.as_str()),
                ]))
                .wrap(Wrap { trim: true }),
                rows[0],
            );
            if let Some(p) = percent {
                frame.render_widget(
                    Gauge::default()
                        .gauge_style(Style::default().fg(BRAND).bg(Color::DarkGray))
                        .percent(*p)
                        // White on brand red: the default label style
                        // renders dark grey on red, hard to read.
                        .label(Span::styled(
                            format!("{p}%"),
                            Style::default()
                                .fg(Color::White)
                                .add_modifier(Modifier::BOLD),
                        )),
                    rows[2],
                );
            }
        }
    }

    let footer =
        Paragraph::new(help_text(&state.screen)).style(Style::default().fg(Color::DarkGray));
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

    #[test]
    fn parse_percent_reads_ytdlp_progress_lines() {
        assert_eq!(
            parse_percent("[download]  45.3% of ~  10.00MiB at  1.23MiB/s ETA 00:05"),
            Some(45)
        );
        assert_eq!(parse_percent("[download] 100% of 10.00MiB in 00:08"), Some(100));
        assert_eq!(parse_percent("[download] Destination: /tmp/x.mp4"), None);
        assert_eq!(parse_percent(""), None);
    }

    #[test]
    fn status_from_line_shows_only_meaningful_lines() {
        assert_eq!(
            status_from_line("[download] Destination: /home/u/Músicas/Song.mp3"),
            Some("Song.mp3".to_string())
        );
        assert_eq!(
            status_from_line(r"[download] Destination: C:\Users\u\Videos\Clip.mp4"),
            Some("Clip.mp4".to_string())
        );
        assert_eq!(
            status_from_line("[Merger] Merging formats into \"x.mp4\""),
            Some("Mesclando áudio e vídeo…".to_string())
        );
        assert_eq!(status_from_line("[info] abc: Downloading webpage"), None);
        assert_eq!(status_from_line("WARNING: something"), None);
    }

    #[test]
    fn progress_screen_applies_lines_and_ctrl_c_cancels() {
        let mut state = at(Screen::Progress {
            kind: LinkKind::Video,
            link: "v".to_string(),
            status: "Baixando…".to_string(),
            percent: None,
            tick: 0,
            last_error: None,
        });
        state.apply_download_line("[download] Destination: /tmp/Clip.mp4");
        state.apply_download_line("[download]  45.3% of ~  10.00MiB at  1.00MiB/s ETA 00:05");
        state.apply_download_line("[info] ignored noise");
        state.tick();
        assert_eq!(
            state.screen,
            Screen::Progress {
                kind: LinkKind::Video,
                link: "v".to_string(),
                status: "Clip.mp4".to_string(),
                percent: Some(45),
                tick: 1,
                last_error: None,
            }
        );
        state.apply_download_line("ERROR: Video unavailable");
        assert_eq!(state.handle_key(ctrl_c()), Effect::CancelDownload);
        assert_eq!(state.handle_key(key(KeyCode::Enter)), Effect::None);
    }

    #[test]
    fn spinner_frames_cycle() {
        assert_ne!(spinner_frame(0), spinner_frame(1));
        assert_eq!(spinner_frame(0), spinner_frame(SPINNER_FRAMES.len() as u64));
    }

    #[test]
    fn panel_is_centered_and_capped_on_large_terminals() {
        let area = Rect::new(0, 0, 200, 50);
        let rect = centered_rect(area, PANEL_WIDTH, 8);
        assert_eq!(rect.width, PANEL_WIDTH);
        assert_eq!(rect.x, (200 - PANEL_WIDTH) / 2);
        assert_eq!(rect.y, (50 - 8) / 2);
        // Small terminal: panel fills it instead of overflowing.
        let small = centered_rect(Rect::new(0, 0, 40, 10), PANEL_WIDTH, 8);
        assert_eq!((small.width, small.height), (40, 8));
        // Main-menu panel is compact, not full-screen.
        assert!(panel_height(&Screen::Main { selected: 0 }, PANEL_WIDTH) < 50);
    }

    #[test]
    fn sanitize_display_keeps_latin1_and_collapses_unsupported_runs() {
        assert_eq!(sanitize_display("Música.mp3"), "Música.mp3");
        assert_eq!(sanitize_display("Baixando…"), "Baixando…");
        // CJK / emoji / symbols a terminal font may lack become one '?'.
        assert_eq!(sanitize_display("♪「Lupin」x.mp3"), "?Lupin?x.mp3");
        assert_eq!(sanitize_display("a🎵🎵b"), "a?b");
    }

    #[test]
    fn spinner_frames_are_plain_ascii() {
        assert!(SPINNER_FRAMES.iter().all(|f| f.is_ascii()));
    }

    #[test]
    fn progress_draw_has_one_status_and_gauge_margin() {
        use ratatui::{backend::TestBackend, Terminal};

        let mut terminal = Terminal::new(TestBackend::new(64, 20)).unwrap();
        let state = at(Screen::Progress {
            kind: LinkKind::Music,
            link: "x".to_string(),
            status: "Baixando…".to_string(),
            percent: Some(100),
            tick: 0,
            last_error: None,
        });
        terminal.draw(|frame| draw(frame, &state)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        let mut lines: Vec<String> = Vec::new();
        for y in 0..20u16 {
            let mut line = String::new();
            for x in 0..64u16 {
                line.push_str(buffer[(x, y)].symbol());
            }
            lines.push(line);
        }
        let text = lines.join("\n");
        // Regression: the status text appeared twice (status + spinner
        // line). The title legitimately contains "Baixando" without the
        // ellipsis, so count the status string itself.
        assert_eq!(text.matches("Baixando…").count(), 1);
        // Regression: the gauge touched both borders. Its filled cells
        // must start >=2 columns after the left border (x=0) and end
        // >=2 columns before the right border (x=63).
        let gauge_line = lines.iter().find(|l| l.contains("100%")).unwrap();
        let first = gauge_line[..gauge_line.find('█').unwrap()].chars().count();
        let last = gauge_line[..gauge_line.rfind('█').unwrap()].chars().count();
        assert!(first >= 3, "gauge starts too close to border: {first}");
        assert!(last <= 60, "gauge ends too close to border: {last}");
        // Regression: the label rendered dark grey on red.
        let label_fg = (0..20u16)
            .flat_map(|y| (0..64u16).map(move |x| (x, y)))
            .find(|(x, y)| buffer[(*x, *y)].symbol() == "%")
            .map(|(x, y)| buffer[(x, y)].fg);
        assert_eq!(label_fg, Some(Color::White));
    }

    #[test]
    fn loading_ctrl_c_cancels_instead_of_exiting() {
        let mut state = at(Screen::Loading {
            status: "Obtendo informações do vídeo…".to_string(),
            tick: 0,
        });
        assert_eq!(state.handle_key(ctrl_c()), Effect::CancelDownload);
    }

    #[test]
    fn title_sits_inside_panel_below_the_border_line() {
        use ratatui::{backend::TestBackend, Terminal};

        let mut terminal = Terminal::new(TestBackend::new(64, 20)).unwrap();
        let state = at(Screen::Link {
            kind: LinkKind::Music,
            input: String::new(),
        });
        terminal.draw(|frame| draw(frame, &state)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        let row_text = |y: u16| {
            (0..64u16).map(|x| buffer[(x, y)].symbol().to_string()).collect::<String>()
        };
        let border_row = (0..20u16).find(|y| row_text(*y).contains('┌')).unwrap();
        let title_row = (0..20u16)
            .find(|y| row_text(*y).contains("DownTube - Baixar Música"))
            .expect("title rendered");
        // Regression: the title was drawn on the border row itself.
        assert_eq!(title_row, border_row + 1);
        assert!(!row_text(border_row).contains("DownTube"));
        // And it does not touch the left border either (border + space).
        let line = row_text(title_row);
        let d_col = line[..line.find('D').unwrap()].chars().count();
        let border_col = line[..line.find('│').unwrap()].chars().count();
        assert!(d_col >= border_col + 2, "title too close to left border: {d_col}");
    }

    #[test]
    fn heights_selection_stays_visible_on_small_terminal() {
        use ratatui::{backend::TestBackend, Terminal};

        let mut terminal = Terminal::new(TestBackend::new(64, 12)).unwrap();
        let heights = vec![144, 240, 360, 480, 720, 1080, 1440, 2160, 4320];
        let last = heights.len() - 1;
        let state = at(Screen::Heights {
            link: "v".to_string(),
            heights: heights.clone(),
            selected: last,
        });
        terminal.draw(|frame| draw(frame, &state)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        let text: String = (0..12u16)
            .flat_map(|y| (0..64u16).map(move |x| (y, x)))
            .map(|(y, x)| buffer[(x, y)].symbol().to_string())
            .collect();
        assert!(
            text.contains("4320p"),
            "selected height not visible:\n{text}"
        );
    }
}
