# DownTube — project instructions

Project-specific information only. Global rules apply on top of this file
and are not repeated here. See [docs/INDEX.md](docs/INDEX.md) for the
documentation map.

## Stack

- Rust implementation in `rust/` (single crate, edition 2021): `main.rs`,
  `cli.rs`, `menu.rs`, `tui.rs`, `config.rs`, `payload.rs`, plus `build.rs`.
  The Python wrapper was removed when distribution moved to Rust (issue #4).
- UI: ratatui + crossterm TUI by default, with a numbered-box fallback
  (`cli` + `menu`) when there is no TTY, with `--box`/`DOWNTUBE_UI=box`, or
  if TUI initialization fails.
- Downloads are delegated to the official `yt-dlp` binary, downloaded on
  first run to the cache directory and self-updated daily. yt-dlp is never
  committed to the repository.
- `ffmpeg`, `ffprobe`, `deno`, and `bgutil-pot` are external helpers:
  embedded in the Windows release executable (extracted once to the cache
  directory) and system packages on Arch Linux. They are never committed to
  the repository; local development copies go in `rust/payload/`
  (gitignored).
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

Local development helpers go in `rust/payload/` (or point
`DOWNTUBE_BIN_DIR` at a directory containing them). The plugin is resolved
from `rust/plugins/` automatically.

Windows release build (mirrors CI; embeds helpers and plugin):

```powershell
$env:DOWNTUBE_PAYLOAD_DIR = (Resolve-Path rust\payload).Path
cargo build --release --locked --manifest-path rust\Cargo.toml
```

This produces the single self-contained `rust\target\release\downtube.exe`.
Without `DOWNTUBE_PAYLOAD_DIR` a development build does not embed helpers
and resolves them from the dev layout or system paths.

Windows release publishing: push a `v*` tag; `.github/workflows/build-windows.yml`
downloads the helpers, runs `cargo test`, builds the Rust executable with
MSVC and the embedded payload, and attaches `downtube.exe` to the GitHub
Release. The workflow extracts the release body from the matching
`CHANGELOG.md` section.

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
- Keep the Windows release asset a single self-contained executable:
  ffmpeg, ffprobe, deno, bgutil-pot, and the vendored plugin are embedded
  and extracted on first run to the cache directory. Do not switch to
  first-run helper downloads.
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
