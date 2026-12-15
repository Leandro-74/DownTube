# Status

Last updated: 2026-12-14

## Current state

- Version 1.2.0. The application is Rust-only (`rust/`, single crate): TUI
  by default with the numbered-box fallback, lazy yt-dlp/bgutil
  initialization, bgutil readiness polling on `/ping`, and update stamp
  touched only after a successful `-U`.
- The Python wrapper (`src/downtube/*.py`), the Python launcher, and the
  PyInstaller workflow were removed as part of the Rust distribution
  migration (issue #4). The only Python left is the vendored PO Token plugin
  under `rust/plugins/yt-dlp-plugins/`, which runs inside `yt-dlp` and is
  passed via `--plugin-dirs`.
- Windows distribution: `build-windows.yml` now runs `cargo test` and builds
  the MSVC Rust executable with the helpers (`ffmpeg`, `ffprobe`, `deno`,
  `bgutil-pot`) and the vendored plugin embedded compressed, producing a
  single self-contained `downtube.exe` (~145.5 MB); verified by a manual
  `workflow_dispatch` run on `main`. On first run the payload is extracted
  to `<cache>/payload-<version>` (`~/.downtube/payload-1.2.0`).
- Arch Linux distribution: `PKGBUILD` now builds the Rust binary with
  `cargo build --release --locked`, drops the Python runtime dependency, and
  installs the vendored plugin from the repository. **Arch build/runtime
  verification is still pending.**
- Published release v1.2.0 still carries the previous Python-built Windows
  asset; the next tagged release will ship the Rust executable once the
  workflow/Arch checks are complete.
- TUI prototype (issue #5) and the issue #10 lossy-streaming fix are merged
  into `main`; the box fallback remains available.
- Issue #3 (Python startup quick wins) was superseded by the Rust
  implementation and can be closed.

## Verification

| System | Commit | Checks run | Result |
|---|---|---|---|
| Windows (session host + GitHub Actions) | `646fd97` (Rust-only migration, issue #4) | Local: `cargo test` (MSVC) 31 passed, including payload extraction and cp1252/lossy regression tests; `cargo clippy --all-targets -- -D warnings` clean; release build with `DOWNTUBE_PAYLOAD_DIR=rust\payload` OK: `rust/target/release/downtube.exe` 145,512,960 bytes; isolated-profile smoke (`--box`, stdin `0`) exited 0 and extracted `payload-1.2.0` with all helpers and plugin files under `.downtube` (SHA-256 match against source payload/plugin). CI: `workflow_dispatch` run 49437243813 on `main` passed (tests, MSVC embedded release build, artifact upload) | Pass for Windows; Arch verification pending |
| Windows (session host) | `5d3c265` (TUI, issues #5 and #10) | `cargo test`: 30 passed; `cargo clippy`: clean; release build; maintainer interactive TUI manual test (menu, link entry, resolution, post-download, non-ASCII title, Ctrl+C, no orphan bgutil) | Pass |
| Arch Linux | `47201e2` / `1a76bed` / `95e228d` / `c7ef8ed` (TUI issues #6–#9) | `cargo test` (22–28 passed across commits); `cargo clippy` clean; release build; pty smokes (panel layout, full download to final menu, non-TTY box fallback, Ctrl+C cancel) | Pass for the paths tested; no full parity-battery record on Arch yet |

## Work in progress

- Rust distribution migration (issue #4) is complete in the repository on
  `main` for Windows; the remaining open item is Arch Linux verification of
  the updated `PKGBUILD` (build, menu, music/video downloads, PO Token
  1080p), to be recorded in this table.

## Next steps

- Verify the Arch Linux package built from Rust (`makepkg -si`, menu,
  music/video downloads, PO Token 1080p) and record the result here; then
  close issue #4.
- Cut the next release after Arch verification: bump `rust/Cargo.toml`,
  `PKGBUILD` `pkgver`, and the `CHANGELOG.md` section together; the Windows
  release asset will then be the single self-contained Rust `downtube.exe`.

## Blockers and gaps

- Arch Linux verification of the Rust distribution is pending.
- `PKGBUILD` still uses `SKIP` checksums for the bgutil-pot binary and builds
  with crates fetched from crates.io (not an offline/reproducible build yet).
- Windows embedded payload extraction requires ~351 MiB of free space under
  `~/.downtube/payload-<version>` on first run; old `payload-*` directories
  are cleaned up best-effort.
- The Rust TUI skips the old Windows console resize/centering cosmetics and
  the box fallback has no terminal-size centering padding.
- The TUI has no mouse support, and a height fetch already in flight
  finishes its metadata call before a cancel takes effect (the result is
  discarded).
