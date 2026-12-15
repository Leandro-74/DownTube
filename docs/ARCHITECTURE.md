# Architecture

This document describes the Python application as of v1.1.1 (commit
`b3c1e55`), plus the Rust wrapper pilot merged on 2026-12-11 (issue #2). The
startup optimization in Python (#3) is not yet implemented; the Rust wrapper
already applies those patterns (see the Rust section below). The Python
implementation remains the shipping release path until the distribution
switch (#4) is complete.

## Summary

DownTube is a small interactive CLI (≈570 lines of Python standard library,
no third-party dependencies) that delegates every download to the official
`yt-dlp` binary. The binary is downloaded on first run and self-updates daily,
so the wrapper never needs a new release to track extractor changes.

## Entry points

| Mode | Path | Notes |
|---|---|---|
| Development | `python3 main.py` inside `src/downtube/` | Flat modules; the working directory must be the script folder |
| Arch Linux | `/usr/bin/downtube` launcher → `python3 /usr/lib/downtube/main.py` | Installed by `PKGBUILD`; arguments are forwarded but currently unused |
| Windows | PyInstaller `downtube.exe` built by `.github/workflows/build-windows.yml` | `--onefile`, bundles `ffmpeg`, `ffprobe`, `deno`, and `bgutil-pot` |
| Rust wrapper (development) | `cargo build --release` in `rust/` → `downtube-rs` | Mirrors the Python behavior with a TUI by default; `--box` forces the numbered-box fallback. Not yet a release path (issue #4) |

The Python app has no CLI arguments or subcommands; interaction is a
numeric menu rendered in a Unicode box. The Rust wrapper defaults to the
TUI and accepts `--box` (or `DOWNTUBE_UI=box`) for the box menu.

## Module map

| Module | Responsibility | Depends on |
|---|---|---|
| `main.py` | Imports `cli.main` and calls it | `cli` |
| `cli.py` | Main loop, menu dispatch, download actions, height listing, Ctrl+C/EOF handling, redirected-output UTF-8 | `config`, `menu`, `console` |
| `menu.py` | Pure presentation: box drawing, padding, ANSI cursor moves, `input()` prompts | standard library only |
| `console.py` | Windows-only terminal window sizing/centering via Win32 calls; no-op elsewhere | standard library only |
| `config.py` | Binary discovery, `PATH` setup, yt-dlp download/update, bgutil-pot server lifecycle, destination folders, yt-dlp argument builders | standard library only |

Modules are flat files, not a package: there is no `__init__.py`, and imports
are plain (`import config`). The dependency graph is unidirectional
(`main → cli → config/menu/console`), but `config` is initialized at import
time, so importing `cli` performs the full application startup.

## Runtime flow

1. `config.py` executes at import time:
   - resolves the binary directory (`sys._MEIPASS` when frozen, `/usr/bin`
     when both `ffmpeg` and `bgutil-pot` exist there, otherwise the script
     folder) and prepends it to `PATH`;
   - starts `bgutil-pot server` on `127.0.0.1:4416` in the background, waits a
     fixed 0.5 s, and registers cleanup with `atexit`;
   - downloads the official yt-dlp binary on first run, or runs
     `yt-dlp -U` when the stamp file is older than 24 hours;
   - resolves the music and video destination folders.
2. `cli.main()` reconfigures redirected stdout to UTF-8, then `run()` resizes
   the Windows console and enters the menu loop.
3. Music and playlist actions run one yt-dlp process per link, inheriting the
   terminal so progress is shown live.
4. The video action runs yt-dlp twice: once with `-J` to collect the available
   heights, then once to download at the chosen height.
5. On exit, `atexit` terminates the bgutil-pot server (`terminate`, 3 s grace,
   then `kill`).

## External processes

| Process | Started by | Purpose |
|---|---|---|
| `yt-dlp` binary | wrapper (`subprocess.run`) | Extraction and download; inherited stdout for downloads, captured stdout for `-J` and `-U` |
| `bgutil-pot server` | wrapper (`subprocess.Popen`) | Local PO Token provider on `127.0.0.1:4416` for the vendored yt-dlp plugin |
| `deno` | yt-dlp | JavaScript challenge solving (EJS) for YouTube |
| `ffmpeg` / `ffprobe` | yt-dlp | Muxing and audio extraction; located via `--ffmpeg-location` and `PATH` |

The vendored PO Token plugin under
`src/downtube/yt-dlp-plugins/bgutil-ytdlp-pot-provider/` is Python, but it
runs inside yt-dlp. The wrapper only passes `--plugin-dirs`; it never imports
the plugin. The plugin prefers the HTTP server and falls back to invoking
`bgutil-pot` per request.

## Filesystem state and configuration

- yt-dlp binary and update stamp: `~/.downtube/` on Windows (kept out of
  AppData to avoid the Microsoft Store Python redirection), and
  `$XDG_CACHE_HOME/downtube/` or `~/.cache/downtube/` elsewhere.
- Destination folders: `DOWNTUBE_MUSIC_DIR` / `DOWNTUBE_VIDEO_DIR` environment
  variables win; otherwise the first existing localized folder (`Músicas` /
  `Music`, `Vídeos` / `Videos`) under the home directory, with the last name
  as fallback. The application reads the process environment; it does not
  load any `.env` file.
- No configuration file is read by the wrapper. The only persistent state it
  writes is the yt-dlp binary, its `.part` download temporary file, and the
  `ytdlp-atualizado` stamp.

## Invariants

- The menu box is 72 columns wide plus borders; prompt positioning relies on
  ANSI cursor movement and on terminal support for it.
- Choices are strings (`"0"`–`"3"`); height choices are 1-based indexes into a
  deduplicated, sorted list of format heights with a video codec.
- The plugin directory is expected at
  `<root>/bgutil-ytdlp-pot-provider/yt_dlp_plugins`, and `--plugin-dirs`
  receives `<root>` because yt-dlp iterates the children of the given path.
- Download subprocesses inherit stdout/stderr; only the metadata (`-J`) and
  update (`-U`) calls capture output.

## Rust wrapper (merged pilot)

`rust/` contains a Rust reimplementation of the wrapper only; yt-dlp and
the helpers stay external, exactly as in Python. The module split mirrors
Python (`config.rs`, `menu.rs`, `cli.rs`, `main.rs`) plus the TUI
(`tui.rs`, ratatui + crossterm) and produces the same cache locations,
destination folders, menu texts, and yt-dlp argument sets. The TUI runs
downloads and height fetching on worker threads, parses piped yt-dlp
output into an in-TUI spinner/progress bar, and falls back to the
numbered-box menu when there is no TTY or TUI initialization fails.
Intentional deviations from Python: lazy initialization instead of
import-time side effects, bgutil readiness polling on `/ping` instead of a
fixed sleep, the update stamp touched only after a successful `-U`, ANSI
screen clearing instead of a shell process per redraw, and a `Drop` guard
for server shutdown. Measured results and remaining gaps (no console
resize, no menu centering padding, no mouse support) are recorded in
`rust/PILOT.md`. Release distribution still uses Python until issue #4.

## Cross-cutting concerns

- **Platform paths:** binary discovery encodes three layouts (frozen,
  Arch system install, development folder). The Windows cache location is a
  deliberate workaround and must not be "normalized" without replacing it.
- **Encoding:** redirected output is forced to UTF-8 in `cli.main()`, but
  configuration messages print earlier, at import time.
- **Timeouts (Python):** only the self-update call has an explicit timeout
  (120 s). Metadata listing, downloads, and the first-run binary download
  have none.
- **Updates (Python):** the daily `-U` check touches the stamp file even
  after a failed or timed-out update, deferring the retry to the next day.
  The Rust wrapper touches the stamp only after success.
- **Errors:** handling is local and ad hoc (print, pause, retry from the
  menu). There are no custom exceptions, logging, or central retry policy,
  and there is no concurrency beyond the bgutil-pot server process.
- **Build drift:** the PyInstaller spec file is local-only and not used by
  CI; `PKGBUILD` checksums are all `SKIP` and the plugin source is unpinned.
  See [Pitfalls](PITFALLS.md).
