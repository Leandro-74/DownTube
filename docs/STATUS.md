# Status

Last updated: 2026-12-13

## Current state

- Version 1.1.1. The shipping application is the Python standard-library CLI
  wrapper around the official yt-dlp binary (downloaded on first run,
  self-updated daily), with a vendored Python PO Token plugin and the Rust
  `bgutil-pot` server.
- The Rust wrapper pilot (issue #2) is complete and merged to `main`. It
  lives in `rust/`, mirrors the Python behavior, and passed the Windows
  parity battery plus a manual test by the maintainer. Python remains the
  release path until the distribution switch (issue #4).
- The `beta` branch is recreated from `main` for the TUI prototype
  (issue #5). The TUI (`rust/src/tui.rs`) is now a compact centered panel
  in brand red `#bf0000` (issue #6, commit `47201e2`): fixed 64-column
  width on large terminals, height sized to the current screen, and
  downloads shown in-TUI as a spinner / progress bar parsed from piped
  yt-dlp output instead of a raw log dump on a suspended screen.
- Startup quick wins for the Python implementation remain tracked as
  issue #3.

## Verification

| System | Commit | Checks run | Result |
|---|---|---|---|
| Windows (session host) | `b3c1e55` (Python runtime code) | `python -m py_compile` on the five wrapper modules; `git diff --check` | Pass (syntax only; no test suite exists) |
| Windows (session host) | `97d7c3d`, merged in `4860c1f` (Rust pilot) | `cargo test` (GNU toolchain): 7 passed; `cargo clippy` clean; parity battery vs. Python (heights, music MP3, 1080p video, PO Token, no orphan bgutil); manual maintainer test of all menu functions | Pass |
| Arch Linux | `47201e2` (TUI panel + in-TUI progress, issue #6) | `cargo test`: 22 passed; `cargo clippy` clean; release build; pty-driven TUI smoke on a 200x50 terminal (panel centered at the expected coordinates with the brand RGB sequence; full lowest-resolution video download reaching the final menu with no raw yt-dlp lines in the stream; downloaded file probed at 634.6 s, then deleted; no orphaned bgutil server) | Pass for the TUI paths tested; the full Windows parity battery was not rerun on Arch |
| Arch Linux | `1a76bed` (progress-screen fix, issue #7) | `cargo test`: 25 passed, including a `TestBackend` render regression test (single status occurrence, gauge margin); `cargo clippy` clean; release build; pty launch/exit smoke | Pass; maintainer screenshot recheck still pending |
| Arch Linux | `95e228d` (titles inside the panel, issue #8) | `cargo test`: 26 passed, including a `TestBackend` render regression test (title row below the border row); `cargo clippy` clean; release build; pty smoke showing the title one row below the top border | Pass; maintainer screenshot recheck still pending |
| Arch Linux | `c7ef8ed` (pre-merge review, issue #9) | `cargo test`: 28 passed (incl. heights-list scrolling on a small terminal, loading-screen cancel routing, gauge label style); `cargo clippy` clean; release build; pty smokes: launch/exit, non-TTY box fallback (pipe `0` exits 0), full download to the final menu, and Ctrl+C during height fetching showing "Busca cancelada." | Pass for the paths tested; Windows compile/manual retest still pending |
| Windows (session host) | `ab1d909` (beta, issue #10 fix: lossy streaming drain) | `cargo test` (MSVC toolchain): 30 passed, including cp1252/lossy regression tests; `cargo clippy --all-targets` clean; release build OK (alternate target dir — the running TUI binary locked the usual output); streaming harness against the reported video (`triste, louca ou má`): download completes at 100%, previously failed with Errno 22 / exit 120; with the helpers populated in `src/downtube` (gitignored, as CI does), the same run converts to mp3 end-to-end (exit 0; ffprobe: mp3, 288.0 s) via the harness and box mode | Pass (automated + harness + box e2e); interactive TUI retest on Windows still pending |

Windows-source compilation of the new code was not verified in the Arch
sessions above (`cargo check --target x86_64-pc-windows-msvc` fails on the
Arch host before reaching this crate, `cc-rs` cannot find `lib.exe`); it
was verified natively on Windows on 2026-12-13 (see the MSVC row above).

## Work in progress

- On `beta`: the TUI prototype (issue #5) with the compact panel,
  in-TUI progress, the polish from issues #6–#9, and the issue #10
  lossy-streaming fix is review-complete. Windows MSVC
  compile/test/clippy were verified on 2026-12-13; only the maintainer's
  interactive Windows manual retest remains before it can merge to
  `main`.

## Next steps

- Issue #5: maintainer's interactive Windows manual test of the TUI
  (compile/test already verified on Windows; the manual test is the one
  remaining criterion); merge `beta` into `main` once it passes, then
  close #5.
- Issue #4: switch release builds to the Rust wrapper (payload decision,
  MSVC CI build, Arch package, Linux verification), then remove Python.
- Issue #3: apply the startup quick wins to the Python implementation if
  it is kept until issue #4 lands.

## Blockers and gaps

- No automated test suite exists for the Python app; the Rust pilot has
  unit tests only (no end-to-end harness in CI yet).
- Arch Linux has a partial verification record (TUI paths, issue #6) but
  no full parity-battery record yet.
- `PKGBUILD` checksums are all `SKIP` and the plugin source follows
  `releases/latest`, so Arch builds are not reproducible yet.
- The local PyInstaller spec is git-ignored and can drift from the CI build
  command (see `PITFALLS.md`).
- Windows payload strategy for the Rust distribution is undecided
  (issue #4).
- The Rust pilot skips the Windows console resize (`console.py` parity)
  and menu centering padding; see `rust/PILOT.md`.
- A height fetch already in flight finishes its metadata call before
  a cancel takes effect (the result is discarded). The new Windows-only
  code paths (`taskkill` cancel, AltGr typing) still await a Windows
  retest.
