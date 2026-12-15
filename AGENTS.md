# DownTube — project instructions

Project-specific information only. Global rules apply on top of this file
and are not repeated here. See [docs/INDEX.md](docs/INDEX.md) for the
documentation map.

## Stack

- Rust implementation in `rust/` (single crate, edition 2021): `main.rs`,
  `cli.rs`, `cleanup.rs`, `menu.rs`, `tui.rs`, `config.rs`, `payload.rs`, `update.rs`, plus
  `build.rs`. The Python wrapper was removed when distribution moved to Rust
  (issue #4).
- UI: ratatui + crossterm TUI by default, with a numbered-box fallback
  (`cli` + `menu`) when there is no TTY, with `--box`/`DOWNTUBE_UI=box`, or
  if TUI initialization fails.
- Downloads are delegated to the official `yt-dlp` binary, downloaded on
  first run to the cache directory and self-updated daily. yt-dlp is never
  committed to the repository.
- Lightweight helpers are used instead of full suites: `ffmpeg` from the
  acoustid audio-encode build (only `ffmpeg.exe`, no `ffprobe`), QuickJS-ng
  (`qjs.exe`) as the JS runtime for yt-dlp EJS, and `bgutil-pot`. On Windows
  they are embedded compressed in the release executable (extracted once to
  the cache directory) and auto-updated from their upstream latest releases
  at startup; on Arch they are system packages (`ffmpeg`, `quickjs-ng`,
  `bgutil-pot`). They are never committed to the repository; local
  development copies go in `rust/payload/` (gitignored) together with
  `*.version` stamp files for embedded builds.
- The PO Token plugin in `rust/plugins/yt-dlp-plugins/` is vendored Python
  that runs inside yt-dlp, loaded via `--plugin-dirs`. It is data required
  by yt-dlp, not application code; keep it tracked and embedded in the
  Windows release.

## Targeted systems

- Windows x86_64 (release executable built by GitHub Actions).
- Arch Linux x86_64 (`PKGBUILD`).

Other systems are unsupported. `docs/STATUS.md` records the verification
state per system; a system without a record is unverified.

## Issue tracking

This repository is issue-tracked: it is developed, released, and shared as a
project. Open an issue before changes, per the global workflow. Standard
labels: `bug`, `enhancement`, `documentation`.

## Commands

Tests and development (Windows MSVC is the rustup default on this machine;
run cargo from an x64 Native Tools prompt or after `vcvars64.bat` so
`cl.exe`/`link.exe` are on PATH):

```powershell
cargo test --manifest-path rust\Cargo.toml
cargo clippy --manifest-path rust\Cargo.toml --all-targets -- -D warnings
cargo build --release --manifest-path rust\Cargo.toml
```

Local development helpers go in `rust/payload/` (`ffmpeg.exe`, `qjs.exe`,
`bgutil-pot.exe` on Windows, or point `DOWNTUBE_BIN_DIR` at a directory
containing them). The plugin is resolved from `rust/plugins/` automatically.

Windows release build (mirrors CI; embeds helpers, plugin, and tool version
metadata):

```powershell
$env:DOWNTUBE_PAYLOAD_DIR = (Resolve-Path rust\payload).Path
cargo build --release --locked --manifest-path rust\Cargo.toml
```

Versions come from `DOWNTUBE_FFMPEG_VERSION`, `DOWNTUBE_QJS_VERSION`,
`DOWNTUBE_BGUTIL_VERSION` or from `ffmpeg.version`, `qjs.version`,
`bgutil-pot.version` in the payload directory. The build fails if a helper or
version is missing. This produces the single self-contained
`rust\target\release\downtube.exe`. Without `DOWNTUBE_PAYLOAD_DIR` a
development build does not embed helpers and resolves them from the dev
layout or system paths.

Windows release publishing: push a `v*` tag; `.github/workflows/build-windows.yml`
downloads the lightweight helpers (latest releases by default, or pinned
`workflow_dispatch` input tags for testing an older embedded version),
verifies asset digests, runs `cargo test`, builds the Rust executable with
MSVC and the embedded payload, and attaches `downtube.exe` to the GitHub
Release. The workflow extracts the release body from the matching
`CHANGELOG.md` section.

Embedded builds check upstream latest releases on every startup and replace
outdated ffmpeg/qjs/bgutil-pot files in the active payload directory with a
progress bar before the UI opens. Set `DOWNTUBE_SKIP_UPDATE_CHECK=1` to skip
the check (tests/offline smoke runs); network failures are ignored.

Arch Linux:

```bash
makepkg -si                          # builds Rust with cargo and installs
downtube                             # installed binary
```

## Project-specific rules

- The application is Rust-only; do not reintroduce a Python application
  implementation. The vendored yt-dlp PO Token plugin stays under
  `rust/plugins/yt-dlp-plugins/` and is loaded by yt-dlp, not imported by
  DownTube.
- Keep the Windows release asset a single self-contained executable with
  lightweight tools: minimal ffmpeg (no ffprobe), qjs (QuickJS-ng), and
  bgutil-pot, plus the vendored plugin, embedded and extracted on first run
  to the cache directory. Do not switch to first-run helper downloads.
- Keep the startup tool auto-update working for embedded builds: compare
  embedded/current versions against upstream latest tags, download newer
  releases with progress, and persist versions in `<payload>/.versions`.
  The release workflow must continue writing the `*.version` files and
  embedding the matching binaries.
- Keep the `--plugin-dirs` parent-directory behavior: yt-dlp iterates the
  children of the given path, so the wrapper passes the parent of
  `bgutil-ytdlp-pot-provider`. See `docs/PITFALLS.md`.
- Cache locations are deliberate: `~/.downtube` on Windows avoids the
  Microsoft Store redirection, and XDG cache on Linux. The embedded payload
  is extracted under `<cache>/payload-<version>`. Do not "normalize" these
  paths without a migration path for existing users.
- Destination folders come from `DOWNTUBE_MUSIC_DIR` / `DOWNTUBE_VIDEO_DIR`
  or the localized home folders; the app does not load any `.env` file
  (`.env.example` documents the variable names only).
- Keep the TUI and the numbered-box fallback working together; `--box` and
  `DOWNTUBE_UI=box` force the fallback.
- The revision beta for payload size reduction and tool auto-update is
  tracked in issue #11; merge to `main` only after Windows and Arch
  verification are recorded.
