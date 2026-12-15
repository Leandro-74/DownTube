# Changelog

All notable changes to DownTube are documented in this file. The project uses Semantic Versioning.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.3.0] - 2026-12-15

### Added

- Startup auto-update for the tools embedded in the Windows executable (ffmpeg, QuickJS-ng, bgutil-pot): each run checks upstream latest releases before opening the UI, downloads newer assets with a progress bar, and persists versions in `<cache>/payload-<version>/.versions`; network failures are ignored and `DOWNTUBE_SKIP_UPDATE_CHECK=1` disables the check. Release workflow accepts pinned old tool tags via `workflow_dispatch` to test the update path.
- Embedded tool version metadata stamped at build time from `DOWNTUBE_*_VERSION` env vars or `*.version` files in the payload directory.

### Changed

- Windows executable reduced from ~145.5 MB to ~24.4 MB: replaced full gyan.dev ffmpeg + ffprobe and Deno with the acoustid minimal FFmpeg audio-encode build (only `ffmpeg.exe`, no ffprobe) and QuickJS-ng (`qjs.exe`, enabled via `--js-runtimes quickjs:<path>`).
- Arch `PKGBUILD` now depends on `quickjs-ng` (`/usr/bin/qjs`) instead of `deno`.
- Distribution migrated to the Rust implementation: the Windows release workflow now builds the Rust executable with MSVC and embeds the lightweight helpers and the vendored PO Token plugin as a single self-contained `downtube.exe`; helpers are extracted once to `~/.downtube/payload-<version>` on first run.
- Arch `PKGBUILD` now builds the Rust binary with `cargo build --release --locked`, drops the Python runtime dependency, and installs the vendored plugin from the repository.
- Vendored PO Token plugin moved to `rust/plugins/yt-dlp-plugins/` (still loaded by yt-dlp via `--plugin-dirs`).

### Fixed

- Arch `PKGBUILD` disables makepkg LTO (`options=('!lto')`); with the default `makepkg.conf` the link of the `ring` crate failed with undefined symbols.
- Video downloads prefer H.264 (`avc1`) at the chosen height. YouTube also serves VP9 and AV1 inside MP4, and the previous `ext=mp4` selector could pick VP9, producing files that played audio-only in the default Windows player; heights without H.264 (above 1080p) still fall back to other codecs.
- A failed or cancelled download no longer leaves intermediate files behind: the downloaded source stream (for example `.webm` when the MP3 conversion fails), partial `.part` files, and unmerged `.fNNN.*` video/audio streams created by the run are removed.

### Removed

- Python application wrapper (`main.py`, `cli.py`, `menu.py`, `console.py`, `config.py`), the Python `.exe` build via PyInstaller, and the Python launcher script.

## [1.2.0] - 2026-12-14

### Added

- Standard project structure: project `AGENTS.md`, `docs/` (`INDEX.md`, `ARCHITECTURE.md`, `STATUS.md`, `PITFALLS.md`), an English `README.md` with a Brazilian Portuguese counterpart, `.gitattributes`, and `.env.example`.
- Rust wrapper pilot in `rust/`, merged after passing the Windows parity battery (identical yt-dlp arguments, downloads, and PO Token behavior) and a manual maintainer test. Python remains the shipping release path until the distribution switch.
- TUI in the Rust wrapper (issues #5–#9, merged from `beta` to `main` on 2026-12-14): compact centered panel in brand red (`#bf0000`) instead of a full-screen fill, with downloads shown as an in-TUI progress bar/spinner instead of the raw yt-dlp log, plus link entry with AltGr support, cancel handling, and the numbered-box menu as fallback when the TUI cannot initialize.

### Fixed

- TUI streaming downloads on Windows failing with `[Errno 22] Invalid argument` and yt-dlp exit code 120 when video titles contain non-ASCII characters (issue #10).

## [1.1.1] - 2026-10-28

### Added

- Centered Unicode box interface, with the prompt inside the box and invalid-option warnings that no longer disappear when the screen redraws.
- Terminal window resized to 78×20 and centered on screen (Windows).

### Changed

- CLI reorganized into `menu.py` (presentation), `cli.py` (actions and main loop), `console.py` (window), and `main.py` (entry point).
- Redirected output (pipe/file) now uses UTF-8, avoiding errors with the box characters.

### Removed

- `downloaders.py`, replaced by `cli.py`.

## [1.1.0] - 2026-10-28

### Added

- yt-dlp is downloaded on first run and updates itself once a day (`-U`), without depending on a new DownTube release.
- PKGBUILD to install on Arch Linux via `makepkg`, with a `downtube` launcher in `/usr/bin`.
- Workflow that builds the `.exe` on Windows and attaches it to the release automatically.
- Complete README, MIT license, and executable icon.

### Changed

- yt-dlp is no longer an embedded library; it is now the official binary (executable from 150.7 MB down to 139.5 MB).
- Project with no Python dependencies (`requirements.txt` removed).
- PKGBUILD no longer depends on the `yt-dlp` package.

### Fixed

- HTTP 403 error on downloads (`--plugin-dirs` pointed at the wrong directory and the PO Token was not loaded).
- CI build breaking with gyan.dev down (alternative ffmpeg mirror).
- Release not published due to a missing write permission on the Actions token.

## [1.0.0] - 2026-07-05

### Added

- Music downloads in MP3 and video downloads with a resolution choice.
- Full playlist downloads, organized into numbered folders.
- Built-in PO Token via bgutil-pot, unlocking resolutions above 360p.
