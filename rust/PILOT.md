# Rust wrapper pilot and TUI

Status: **pilot complete and merged to `main`** on 2026-12-11 (issue #2),
after the Windows parity battery below and a manual test by the maintainer.
The TUI prototype (issue #5) was developed on `beta` and **merged to `main`**
on 2026-12-14. Switching the release distribution to this wrapper is tracked
separately as issue #4.

## Scope

A wrapper-only experiment. The Rust binary mirrors the Python app in
`src/downtube/` (module split, menu texts, cache locations, destination
folders, and yt-dlp argument sets) while `yt-dlp`, `ffmpeg`, `ffprobe`,
`deno`, and `bgutil-pot` stay external processes. The vendored Python PO
Token plugin is untouched: it runs inside yt-dlp and is loaded via
`--plugin-dirs`, with the same parent-directory behavior as Python.

Dependencies are deliberately minimal and blocking: `serde`, `serde_json`,
`ureq`, and `libc` on Unix (for `SIGTERM` to the bgutil server).

## Deliberate deviations from the Python version

These come from the startup quick-wins list (issue #3) and are intentional:

- **Lazy initialization.** Nothing runs at startup. yt-dlp download/update
  and the bgutil-pot server start on the first download-related action, so
  the menu opens immediately. The cost is deferred, not removed: the first
  action pays for the bgutil readiness poll and possibly the daily
  `yt-dlp -U` check (same as Python today, just later).
- **bgutil readiness is polled** on `http://127.0.0.1:4416/ping` (5 s bound)
  instead of a fixed 0.5 s sleep, and an already-responding server is
  reused instead of spawning a second copy.
- **The update stamp is only touched after a successful `-U` run**, so a
  failed update retries on the next run instead of waiting a day.
- **Screen clearing uses ANSI** (`ESC[2J ESC[H`) instead of spawning a
  shell process per redraw.
- **EOF at any prompt exits cleanly**, and a failed metadata spawn is
  reported as "could not obtain video information" instead of raising.
- **Server shutdown uses a Drop guard**: SIGTERM (Unix) or kill (Windows),
  3 s grace, then hard kill — mirroring the Python `atexit` cleanup.

Known gaps (phase 3): the Windows console resize/centering from
`console.py` is skipped, and the menu box has no terminal-size centering
padding. Both are cosmetic.

## Build

This development machine now has the VS 2022 Build Tools C++ workload and
the MSVC toolchain is the rustup default, so local builds use MSVC. Run
cargo from the "x64 Native Tools Command Prompt for VS 2022" (or after
`vcvars64.bat`) so `cl.exe`/`link.exe` are on PATH:

```powershell
cargo test --manifest-path rust\Cargo.toml
cargo build --release --manifest-path rust\Cargo.toml
```

The GNU toolchain (used previously, when no MSVC linker was installed)
also works, provided a MinGW `gcc` is on PATH: the rustup `gnu` toolchain
alone does not put a plain `gcc.exe` there, and `cc`-based dependencies
(`ring`) fail with "gcc.exe não encontrado" otherwise:

```powershell
cargo +stable-x86_64-pc-windows-gnu test --manifest-path rust\Cargo.toml
```

On Arch Linux a plain `cargo build --release` applies. A future release
build on GitHub Actions would use the MSVC target; none is wired up yet.

## Results (Windows, 2026-12-11)

Measured on this machine; Arch Linux remains unverified.

| Check | Result |
|---|---|
| Unit tests (`cargo test`) | 7 passed (argument parity, height parsing, localized folders, menu rendering) |
| `cargo clippy --all-targets` | clean |
| Release binary size | 2.23 MiB, stripped + LTO (vs. 139.2 MiB PyInstaller `.exe`) |
| Startup to menu and exit (stdin `0`, 5 runs, median) | Rust **0.009 s**; Python source **0.651 s**; PyInstaller `.exe` **6.265 s** — note the Rust figure defers yt-dlp/bgutil initialization to the first action |
| Height listing parity (Big Buck Bunny trailer, CC, 33 s) | Python and Rust both `[144, 360, 720, 1080]`, 2 runs each |
| Music download parity (same video) | Identical filename and size (795,023 bytes); ffprobe confirms MP3, 33.07 s, both wrappers |
| Video download via Rust menu (1080p) | `h264 1920x1080` + AAC in MP4, 33.07 s (13.4 MB) |
| PO Token evidence (`--simulate --verbose`, equivalent args) | `bgutil:http-0.8.1 (external)` available and preferred; selected `137+258` (mp4+m4a) |
| bgutil orphan check | Port 4416 free after every run (heights, music, video, simulate) |

## TUI (issue #5, merged to `main`)

The TUI (`rust/src/tui.rs`, ratatui + crossterm; initially full-screen,
a compact centered panel since issue #6) sits on top of the same backend
(`fetch_heights` / `run_download_streaming` in `cli.rs`):

- Screens: main menu, link input (typing and paste), resolution list,
  message, and post-download final menu. Arrow keys or `k`/`j` navigate,
  Enter confirms, Esc goes back. Ctrl+C exits from anywhere, except on
  the busy screens (height fetching, downloading), where it cancels the
  operation; pressed again, it force-quits.
- Downloads and height fetching run on a worker thread while the panel
  stays up: yt-dlp output is piped back line by line and shown only as a
  spinner / progress bar with a short status (plus the last `ERROR:` line
  on failure), never as a raw log dump. Ctrl+C during a download kills
  yt-dlp. Backend console prints are suppressed (`quiet`) while the TUI
  owns the terminal. A panic hook restores the terminal.
- Fallback: without a TTY on stdin/stdout, with `--box`, with
  `DOWNTUBE_UI=box`, or if TUI initialization fails, the numbered-box menu
  runs instead.
- The state machine is unit-tested without a terminal (30 tests
  suite-wide passing, including TUI transitions and `TestBackend`
  render regressions); interactive behavior was spot-checked by the
  maintainer from Arch Linux screenshots (issues #6–#8) and passed the
  interactive Windows manual retest on 2026-12-14 before the merge.

Known gaps: no mouse support; a height fetch already in flight still
finishes its metadata call before a cancel takes effect (the result
is then discarded). (The loading indicator, in-TUI progress, and
fetch-cancel gaps from the initial structure were closed by issues
#6 and #9 below.)

Manual-test fix (2026-12-11): PT-BR AltGr characters (`/`, `?`) were being
swallowed because AltGr arrives as Ctrl+Alt and the text-input guard
rejected any Ctrl/Alt chord, mangling typed/pasted URLs (`https://youtu.be/…`
arrived at yt-dlp with `/` and `?` stripped). The guard now accepts
Ctrl+Alt (AltGr) while still rejecting Ctrl-alone and Alt-alone chords,
with regression tests. The link screen also gained instructions, a visible
bordered field with placeholder, horizontal scrolling for long links, and
the error screen now echoes the failed link.

Layout/progress redesign (2026-12-11, issue #6): the panel no longer
fills the terminal. It is a compact box centered on screen (64 columns
wide on large terminals, height sized to the current screen, full-size
only on small terminals) in brand red `#bf0000` (borders, title,
selection, link field, spinner, and progress gauge). Downloads and
height fetching no longer suspend to the normal screen: the worker
thread above drives a spinner while fetching heights and a status +
percent gauge (`--progress --newline` parsed from piped yt-dlp output)
while downloading. The numbered-box fallback keeps inheriting the
terminal, raw log included. Verified on Arch Linux with a pty-driven
run (200x50 terminal): panel centered at the expected coordinates with
the brand RGB sequence, a full lowest-resolution download reaching the
final menu with no raw yt-dlp lines in the stream, the downloaded file
probed at 634.6 s (then deleted), and no orphaned bgutil server.
Follow-up fix (issue #7, from maintainer screenshots): the progress
screen duplicated "Baixando…" (status line plus spinner line), media
titles with glyphs outside the terminal font rendered as tofu
rectangles, and the gauge touched both panel borders. The status is
now a single spinner-prefixed line, the spinner uses plain ASCII
frames, display text is sanitized to printable ASCII/Latin-1 with
unsupported runs collapsed to one `?`, and the progress content is
inset 2 columns from the borders. Regression tests render the
progress screen into a ratatui `TestBackend` and assert one status
occurrence and the gauge margin. A second follow-up (issue #8) moved
the screen titles off the panel's top border line into their own row
inside the panel (all screens; the link field dropped its block
title), with a render test asserting the title row sits below the
border row. Pre-merge review (issue #9): Ctrl+C during runtime
initialization (before a download child exists to kill) is now honored
via a shared cancel flag checked before spawning, Ctrl+C on the
loading screen cancels the fetch instead of exiting the app, a second
Ctrl+C force-quits, and the gauge label is white bold on brand red.

Windows manual-retest fix (2026-12-13, issue #10): downloading a video
whose title contains non-ASCII characters (e.g. "triste, louca ou má")
failed in the TUI with `Unable to download video: [Errno 22] Invalid
argument` and yt-dlp exit code 120. With stdout piped, yt-dlp writes
cp1252 bytes on Windows (`á` = `0xE1`, invalid UTF-8);
`BufReader::lines()` errored on the `[download] Destination:` line, the
read loop broke and dropped the reader (closing the pipe), and yt-dlp's
next write failed with Errno 22 — the 120 is CPython's shutdown-flush
failure on the same broken pipe. Streaming now reads raw bytes
(`read_until(b'\n')`) and decodes lossily, draining to EOF even if the
receiver is gone; regression tests cover decoding past the bad line
(30 tests passing, MSVC). A harness against the same video confirms the
download itself now completes (100%); with the helpers populated in
`src/downtube` (gitignored, as CI does), mp3 conversion was verified
end-to-end (exit 0; ffprobe: mp3, 288.0 s) via the harness and box mode.
The interactive TUI retest on Windows passed on 2026-12-14 after rebuilding
`rust/target/release/downtube-rs.exe`, closing issue #10.

## Go / no-go criteria (issue #2)

- [x] Cold startup to menu under 100 ms target on Windows (9 ms median to
      menu + exit via pipe; a TTY session also skips Python's 0.25 s console
      sleeps entirely because this pilot has no spacer sleeps).
- [x] Wrapper binary in single-digit MB stripped (2.23 MiB).
- [x] Same-video download unchanged vs. Python (identical MP3 name/size;
      Rust 1080p MP4 verified by ffprobe).
- [x] PO Token unlocks 1080p on Windows; no orphaned bgutil on exit;
      `--plugin-dirs` resolution works in the development layout.
- [x] Manual test by the maintainer on Windows (2026-12-11): all menu
      functions working. This, with the battery above, closed the pilot.

Moved to the distribution issue (#4), which must pass before the Python
implementation is removed:

- [ ] Arch Linux verification (build, menu, PO Token 1080p) — pending a
      Linux machine or CI job.
- [ ] Windows payload strategy decided (embed helpers vs. download on
      first run) and release build wired (MSVC in CI).

The Python implementation remains the shipping release path until issue #4
is complete.
