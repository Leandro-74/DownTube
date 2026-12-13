# Status

Last updated: 2026-12-11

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

Windows-source compilation of the new code was not verified in this
session: `cargo check --target x86_64-pc-windows-msvc` fails on the Arch
host before reaching this crate (`cc-rs` cannot find `lib.exe`).

## Work in progress

- On `beta`: the TUI prototype (issue #5), now with the compact panel and
  in-TUI progress (issue #6), awaiting the maintainer's visual/manual
  test (including on Windows) before it can merge to `main`.

## Next steps

- Issue #5: maintainer manual test of the TUI on Windows; merge `beta`
  into `main` once the prototype criteria pass.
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
- Cancelling a height fetch with Ctrl+C exits the app instead of
  interrupting only the fetch (downloads cancel cleanly).
