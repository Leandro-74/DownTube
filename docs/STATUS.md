# Status

Last updated: 2026-12-14

## Current state

- Version 1.1.1. The shipping application is the Python standard-library CLI
  wrapper around the official yt-dlp binary (downloaded on first run,
  self-updated daily), with a vendored Python PO Token plugin and the Rust
  `bgutil-pot` server.
- The Rust wrapper pilot (issue #2) is complete and merged to `main`. It
  lives in `rust/`, mirrors the Python behavior, and passed the Windows
  parity battery plus a manual test by the maintainer. Python remains the
  release path until the distribution switch (issue #4).
- The TUI prototype (issue #5) is complete and merged to `main` on
  2026-12-14, together with the issue #10 lossy-streaming fix. The TUI
  (`rust/src/tui.rs`) is a compact centered panel in brand red `#bf0000`
  (issue #6, commit `47201e2`): fixed 64-column width on large terminals,
  height sized to the current screen, and downloads shown in-TUI as a
  spinner / progress bar parsed from piped yt-dlp output instead of a raw
  log dump on a suspended screen. It covers the menu, link entry,
  resolution choice, post-download actions, and cancel handling, and keeps
  the numbered-box fallback (`--box`, `DOWNTUBE_UI=box`, no TTY, or TUI
  initialization failure).
- Startup quick wins for the Python implementation remain tracked as
  issue #3.

## Verification

| System | Commit | Checks run | Result |
|---|---|---|---|
| Windows (session host) | `b3c1e55` (Python runtime code) | `python -m py_compile` on the five wrapper modules; `git diff --check` | Pass (syntax only; no test suite exists) |
| Windows (session host) | `97d7c3d`, merged in `4860c1f` (Rust pilot) | `cargo test` (GNU toolchain): 7 passed; `cargo clippy` clean; parity battery vs. Python (heights, music MP3, 1080p video, PO Token, no orphan bgutil); manual maintainer test of all menu functions | Pass |
| Arch Linux | `47201e2` (TUI panel + in-TUI progress, issue #6) | `cargo test`: 22 passed; `cargo clippy` clean; release build; pty-driven TUI smoke on a 200x50 terminal (panel centered at the expected coordinates with the brand RGB sequence; full lowest-resolution video download reaching the final menu with no raw yt-dlp lines in the stream; downloaded file probed at 634.6 s, then deleted; no orphaned bgutil server) | Pass for the TUI paths tested; the full Windows parity battery was not rerun on Arch |
| Arch Linux | `1a76bed` (progress-screen fix, issue #7) | `cargo test`: 25 passed, including a `TestBackend` render regression test (single status occurrence, gauge margin); `cargo clippy` clean; release build; pty launch/exit smoke | Pass for the paths tested |
| Arch Linux | `95e228d` (titles inside the panel, issue #8) | `cargo test`: 26 passed, including a `TestBackend` render regression test (title row below the border row); `cargo clippy` clean; release build; pty smoke showing the title one row below the top border | Pass for the paths tested |
| Arch Linux | `c7ef8ed` (pre-merge review, issue #9) | `cargo test`: 28 passed (incl. heights-list scrolling on a small terminal, loading-screen cancel routing, gauge label style); `cargo clippy` clean; release build; pty smokes: launch/exit, non-TTY box fallback (pipe `0` exits 0), full download to the final menu, and Ctrl+C during height fetching showing "Busca cancelada." | Pass for the paths tested |
| Windows (session host) | `ab1d909` (beta, issue #10 fix: lossy streaming drain) | `cargo test` (MSVC toolchain): 30 passed, including cp1252/lossy regression tests; `cargo clippy --all-targets` clean; release build OK; streaming harness against the reported video (`triste, louca ou má`): download completes at 100%, previously failed with Errno 22 / exit 120; with the helpers populated in `src/downtube` (gitignored, as CI does), the same run converts to mp3 end-to-end (exit 0; ffprobe: mp3, 288.0 s) via the harness and box mode | Pass (automated + harness + box e2e) |
| Windows (session host) | `5d3c265` (TUI, issues #5 and #10; merged into `main`) | `cargo test` (MSVC): 30 passed; `cargo clippy --all-targets`: clean; release build OK (`rust/target/release/downtube-rs.exe`); maintainer interactive Windows manual retest of the rebuilt TUI (menu, link entry, resolution choice, post-download actions, download of the non-ASCII title `triste, louca ou má`, Ctrl+C cancel, no orphaned bgutil-pot and port 4416 free) | Pass |

Windows-source compilation of the new code was not verified in the Arch
sessions above (`cargo check --target x86_64-pc-windows-msvc` fails on the
Arch host before reaching this crate, `cc-rs` cannot find `lib.exe`); it
was verified natively on Windows on 2026-12-13 and 2026-12-14 (see the
MSVC rows above).

## Work in progress

- None. The `beta` TUI prototype (issue #5) and the issue #10 fix are
  merged into `main`; both issues are closed.

## Next steps

- Issue #4: switch release builds to the Rust wrapper (payload decision,
  MSVC CI build, Arch package, Linux verification), then remove Python.
- Issue #3: apply the startup quick wins to the Python implementation if
  it is kept until issue #4 lands.

## Blockers and gaps

- No automated test suite exists for the Python app; the Rust wrapper has
  unit tests only (no end-to-end harness in CI yet).
- Arch Linux has a partial verification record (TUI paths, issue #6) but
  no full parity-battery record yet.
- `PKGBUILD` checksums are all `SKIP` and the plugin source follows
  `releases/latest`, so Arch builds are not reproducible yet.
- The local PyInstaller spec is git-ignored and can drift from the CI build
  command (see `PITFALLS.md`).
- Windows payload strategy for the Rust distribution is undecided
  (issue #4).
- The Rust wrapper skips the Windows console resize (`console.py` parity)
  and menu centering padding; see `rust/PILOT.md`.
- The TUI has no mouse support, and a height fetch already in flight
  finishes its metadata call before a cancel takes effect (the result is
  discarded).
