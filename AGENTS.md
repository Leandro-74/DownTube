# DownTube — project instructions

Project-specific information only. Global rules apply on top of this file
and are not repeated here. See [docs/INDEX.md](docs/INDEX.md) for the
documentation map.

## Stack

- Python 3.12, standard library only. Five flat modules in `src/downtube/`
  (`main.py`, `cli.py`, `menu.py`, `console.py`, `config.py`); there is no
  package and no third-party dependency.
- Downloads are delegated to the official `yt-dlp` binary, downloaded on
  first run to the cache directory and self-updated daily. yt-dlp is never
  committed to the repository.
- `ffmpeg`, `ffprobe`, `deno`, and `bgutil-pot` are external helpers: bundled
  into the Windows executable by CI, system packages on Arch Linux. They are
  never committed to the repository (see `.gitignore`).
- The PO Token plugin in `src/downtube/yt-dlp-plugins/` is vendored Python
  that runs inside yt-dlp, loaded via `--plugin-dirs`.
- A Rust wrapper lives in `rust/` (issue #2, merged pilot; TUI prototype
  issue #5 merged on 2026-12-14). It mirrors the Python behavior with the
  same external helpers and defaults to the TUI when a terminal is
  available. Python remains the shipping release path until the
  distribution switch (issue #4). See `rust/PILOT.md`.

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

There is no automated test suite. The closest verification is byte-compiling
the wrapper modules, plus a manual smoke run of the menu.

Windows (development and verification):

```powershell
cd src\downtube
python main.py
python -m py_compile main.py cli.py menu.py console.py config.py
```

Windows (release build): push a `v*` tag; `.github/workflows/build-windows.yml`
builds `downtube.exe` with PyInstaller and attaches it to the GitHub Release.
The workflow command is the source of truth for build flags (the local
`downtube.spec` is git-ignored; see `docs/PITFALLS.md`).

Arch Linux:

```bash
cd src/downtube && python3 main.py   # development
makepkg -si                          # install from the repository root
downtube                             # installed launcher
```

Rust wrapper (all systems; on this Windows machine the MSVC toolchain is
the rustup default now that the VS 2022 Build Tools C++ workload is
installed — run cargo from an x64 Native Tools prompt or after
`vcvars64.bat` so `cl.exe`/`link.exe` are on PATH. The GNU toolchain also
works when a MinGW `gcc` is on PATH):

```bash
cargo test --manifest-path rust/Cargo.toml
cargo build --release --manifest-path rust/Cargo.toml
```

## Project-specific rules

- The Rust wrapper pilot (issue #2) and the TUI prototype (issue #5) are
  merged into `main`. Keep the TUI (`rust/src/tui.rs`) and the numbered-box
  fallback (`--box`, `DOWNTUBE_UI=box`, no TTY, or TUI initialization
  failure) working together; see `rust/PILOT.md`.
- Keep the `--plugin-dirs` parent-directory behavior: yt-dlp iterates the
  children of the given path, so the wrapper passes the parent of
  `bgutil-ytdlp-pot-provider`. See `docs/PITFALLS.md`.
- Cache locations are deliberate: `~/.downtube` on Windows avoids the
  Microsoft Store Python redirection, and XDG cache on Linux. Do not
  "normalize" them without a migration path for existing users.
- Destination folders come from `DOWNTUBE_MUSIC_DIR` / `DOWNTUBE_VIDEO_DIR`
  or the localized home folders; the app does not load any `.env` file
  (`.env.example` documents the variable names only).
