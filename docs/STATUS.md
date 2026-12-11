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
  (issue #5). Startup quick wins for the Python implementation remain
  tracked as issue #3.
- The standard project structure from issue #1 is in place: project
  `AGENTS.md`, `docs/` (`INDEX.md`, `ARCHITECTURE.md`, this file,
  `PITFALLS.md`), an English `README.md` with a `README.pt-BR.md`
  counterpart, an English `CHANGELOG.md`, `.gitattributes`, and
  `.env.example`.

## Verification

| System | Commit | Checks run | Result |
|---|---|---|---|
| Windows (session host) | `b3c1e55` (Python runtime code) | `python -m py_compile` on the five wrapper modules; `git diff --check` | Pass (syntax only; no test suite exists) |
| Windows (session host) | `97d7c3d`, merged in `4860c1f` (Rust pilot) | `cargo test` (GNU toolchain): 7 passed; `cargo clippy` clean; parity battery vs. Python (heights, music MP3, 1080p video, PO Token, no orphan bgutil); manual maintainer test of all menu functions | Pass |
| Arch Linux | — | — | Unverified: no record exists yet |

The Windows release build of the Python app runs in GitHub Actions on tags.
No Rust release build or Arch build has been recorded yet.

## Work in progress

- None on `main`. On `beta`, the initial TUI structure (issue #5) is
  committed and awaiting manual testing by the maintainer; corrections
  follow the test verdict.

## Next steps

- Issue #5: prototype the full-screen TUI on `beta` (ratatui candidate),
  keeping the numbered-box menu as fallback.
- Issue #4: switch release builds to the Rust wrapper (payload decision,
  MSVC CI build, Arch package, Linux verification), then remove Python.
- Issue #3: apply the startup quick wins to the Python implementation if
  it is kept until issue #4 lands.
- Record an Arch Linux verification after the next packaged build.

## Blockers and gaps

- No automated test suite exists for the Python app; the Rust pilot has
  unit tests only (no end-to-end harness in CI yet).
- Arch Linux is targeted by `PKGBUILD` but has no verification record.
- `PKGBUILD` checksums are all `SKIP` and the plugin source follows
  `releases/latest`, so Arch builds are not reproducible yet.
- The local PyInstaller spec is git-ignored and can drift from the CI build
  command (see `PITFALLS.md`).
- Windows payload strategy for the Rust distribution is undecided
  (issue #4).
- The Rust pilot skips the Windows console resize (`console.py` parity)
  and menu centering padding; see `rust/PILOT.md`.
