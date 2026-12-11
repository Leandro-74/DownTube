# Status

Last updated: 2026-12-11

## Current state

- Version 1.1.1. The application is a Python standard-library CLI wrapper
  around the official yt-dlp binary (downloaded on first run, self-updated
  daily), with a vendored Python PO Token plugin and the Rust `bgutil-pot`
  server.
- The standard project structure was adopted in issue #1: project
  `AGENTS.md`, `docs/` (`INDEX.md`, `ARCHITECTURE.md`, this file,
  `PITFALLS.md`), an English `README.md` with a `README.pt-BR.md`
  counterpart, an English `CHANGELOG.md`, `.gitattributes`, and
  `.env.example`. Runtime code was not changed by the adoption.
- The Rust wrapper pilot (issue #2) will be developed only on the `beta`
  branch, created from `main` after the adoption push. It merges into
  `main` only when complete against the criteria in issue #2. Startup quick
  wins in Python are tracked separately as issue #3.

## Verification

| System | Commit | Checks run | Result |
|---|---|---|---|
| Windows (session host) | `da4e4f5` (runtime code unchanged by the adoption) | `python --version` (3.11.9); `python -m py_compile` on the five wrapper modules; `git diff --check`; `git check-ignore` probe for the root clone rule vs. the vendored plugin path | Pass |
| Arch Linux | — | — | Unverified: no record exists yet |

There is no automated test suite. The closest verification is byte-compiling
the wrapper modules, which proves syntax only. The Windows release build runs
in GitHub Actions on tags; no Arch build has been recorded.

## Work in progress

- None on `main`. The Rust pilot (issue #2) is scheduled for the `beta`
  branch once it is created from the pushed `main`.

## Next steps

- Issue #3 (pending decision): remove fixed startup sleeps and blocking
  import-time initialization in Python.
- Issue #2 (pending decision): pilot a Rust wrapper that keeps yt-dlp
  external, on the `beta` branch only, with measured go/no-go criteria.
- Record an Arch Linux verification after the next packaged build.

## Blockers and gaps

- No automated tests exist; verification is compile-only until a suite is
  added.
- Arch Linux is targeted by `PKGBUILD` but has no verification record.
- `PKGBUILD` checksums are all `SKIP` and the plugin source follows
  `releases/latest`, so Arch builds are not reproducible yet.
- The local PyInstaller spec is git-ignored and can drift from the CI build
  command (see `PITFALLS.md`).
- `src/downtube/EXEMPLO/` is untracked and belongs to another project; it
  needs an explicit decision (move out or ignore), recorded here when made.
- Windows payload strategy for a future Rust build is undecided (issue #2).
