# Rust implementation and distribution

Status: the Rust wrapper and TUI are the only DownTube implementation on
`main` (the pilot issue #2 and TUI issue #5 are complete; the Python wrapper
and PyInstaller build were removed in the Rust distribution migration,
issue #4). Windows builds are verified; Arch Linux verification of the
updated `PKGBUILD` is the remaining item recorded in `docs/STATUS.md`.

## Layout

A single Rust crate in `rust/`:

- `src/main.rs` — entry point and TUI/box selection.
- `src/cli.rs` — `App` backend, lazy runtime init, downloads, height
  listing, piped yt-dlp streaming, box-menu loop.
- `src/menu.rs` — numbered Unicode-box fallback presentation.
- `src/tui.rs` — ratatui + crossterm compact centered panel and worker
  thread state machine.
- `src/config.rs` — binary/plugin resolution, yt-dlp download/update,
  bgutil-pot lifecycle, destination folders, argument builders.
- `src/payload.rs` — extraction of the embedded Windows payload.
- `build.rs` — optional build-time compression/embedding of helpers and the
  vendored plugin.
- `plugins/yt-dlp-plugins/` — vendored Python PO Token plugin executed by
  yt-dlp via `--plugin-dirs` (not application code).

`yt-dlp`, `ffmpeg`, `ffprobe`, `deno`, and `bgutil-pot` stay external
processes. See `docs/ARCHITECTURE.md` for the complete module/runtime map.

## Build

Development machine: Windows with VS 2022 Build Tools and MSVC as the
rustup default; run cargo from an x64 Native Tools prompt or after
`vcvars64.bat`. The GNU toolchain also works when a MinGW `gcc` is on PATH
(needed by `cc`-based dependencies such as `ring`).

```powershell
cargo test --manifest-path rust\Cargo.toml
cargo clippy --manifest-path rust\Cargo.toml --all-targets -- -D warnings
cargo build --release --manifest-path rust\Cargo.toml
```

Local helpers live in `rust/payload/` (gitignored) or are pointed to by
`DOWNTUBE_BIN_DIR`; the plugin resolves from `rust/plugins/`.

Windows release build mirroring CI (single self-contained executable):

```powershell
$env:DOWNTUBE_PAYLOAD_DIR = (Resolve-Path rust\payload).Path
cargo build --release --locked --manifest-path rust\Cargo.toml
```

`build.rs` zlib-compresses `ffmpeg.exe`, `ffprobe.exe`, `bgutil-pot.exe`,
`deno.exe` (from `DOWNTUBE_PAYLOAD_DIR`) and the vendored plugin files into
`OUT_DIR`; the resulting `rust\target\release\downtube.exe` embeds them.
On first run `payload.rs` extracts everything to
`<cache>/payload-<version>` (`~/.downtube/payload-1.2.0` on Windows) and
writes a `.ready` marker; later runs reuse it. Without
`DOWNTUBE_PAYLOAD_DIR` no helpers are embedded and development builds resolve
them from the dev layout/system as before.

On Arch Linux `PKGBUILD` runs `cargo build --release --locked`, installs
`/usr/bin/downtube`, copies the vendored plugin to
`/usr/share/downtube/yt-dlp-plugins/`, and relies on system `ffmpeg`,
`deno`, and `bgutil-pot`.

GitHub Actions `.github/workflows/build-windows.yml` runs on `v*` tags or
manual dispatch: downloads the helpers into `rust/payload/`, runs
`cargo test --locked`, builds the release executable with MSVC and the
embedded payload, uploads `downtube.exe` as an artifact, and on tags attaches
it to the GitHub Release using the matching `CHANGELOG.md` section as body.

## TUI

The TUI sits on the same backend as the box fallback:

- Screens: main menu, link input (typing and paste), resolution list,
  message, and post-download final menu. Arrow keys or `k`/`j` navigate,
  Enter confirms, Esc goes back. Ctrl+C exits from anywhere, except on busy
  screens (height fetching, downloading), where it cancels; a second Ctrl+C
  force-quits.
- Downloads and height fetching run on a worker thread while the panel
  stays up: yt-dlp output is piped, decoded lossily, and shown as a spinner
  / progress bar with a short status (plus the last `ERROR:` line on
  failure), never as a raw log dump. Backend console prints are suppressed
  while the TUI owns the terminal; a panic hook restores the terminal.
- The compact panel is centered, 64 columns wide on large terminals, height
  sized to the screen, in brand red `#bf0000`. Titles render inside the
  panel below the border; display text is sanitized to ASCII/Latin-1 with
  unsupported runs collapsed to `?`; the gauge keeps a 2-column margin.
- Fallback: without a TTY on stdin/stdout, with `--box`, with
  `DOWNTUBE_UI=box`, or if TUI initialization fails, the numbered-box menu
  runs instead.

Known gaps: no mouse support; a height fetch already in flight still
finishes its metadata call before a cancel takes effect (the result is then
discarded); the TUI does not resize/center the Windows console window like
the old Python app did (cosmetic).

## Measured results

- `cargo test`: 31 passed on Windows MSVC, including TUI state/`TestBackend`
  render regressions, cp1252/lossy streaming regression (issue #10), argument
  builders, localized folder resolution, and payload decompression.
- `cargo clippy --all-targets -- -D warnings`: clean.
- Windows embedded release executable: 145,512,960 bytes (single file),
  compared with the previous PyInstaller asset at 150,954,545 bytes. An
  isolated-profile smoke (`--box`, stdin `0`) exited 0 and extracted
  `payload-1.2.0` with all helpers and plugin files.
- Earlier pilot parity battery (Windows, preserved in history): identical
  yt-dlp arguments/downloads vs. the former Python wrapper, 1080p with PO
  Token, no orphaned bgutil server on exit.

## Issue #4 checklist

- [x] Windows payload strategy decided and implemented: single
  self-contained executable with helpers and vendored plugin embedded
  (extracted on first run to the cache directory).
- [x] Windows release build wired for Rust with MSVC in GitHub Actions;
  `workflow_dispatch` run 49437243813 on `main` passed tests, embedded
  release build, and artifact upload (tag publishing still depends on the
  matching CHANGELOG section).
- [x] `PKGBUILD` switched to `cargo build --release --locked`, Python
  runtime dependency removed, vendored plugin installed from the repo.
- [x] Python implementation, launcher, and PyInstaller workflow removed.
- [ ] Arch Linux verification (build, menu, music/video downloads, PO Token
  1080p) recorded in `docs/STATUS.md` — pending a Linux machine or CI job.
