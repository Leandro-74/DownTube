# Status

Last updated: 2026-12-15

## Current state

- Version 1.3.0 released on 2026-12-15 (tag `v1.3.0`, GitHub Release with
  the Rust `downtube.exe`); `beta` was fast-forwarded into `main` and issues
  #4 and #11 are closed. The application is Rust-only (`rust/`, single crate): TUI by default with
  the numbered-box fallback, lazy yt-dlp/bgutil initialization, bgutil
  readiness polling on `/ping`, and update stamp touched only after a
  successful `-U`.
- Windows distribution migrated to lightweight tools (issue #11):
  acoustid minimal FFmpeg audio-encode build (only `ffmpeg.exe`; no
  `ffprobe`), QuickJS-ng `qjs.exe` instead of Deno, and `bgutil-pot`. The
  embedded release executable is about **24.4 MB** vs 145,512,960 bytes
  before (about 83% smaller). The vendored PO Token plugin stays embedded
  under `rust/plugins/yt-dlp-plugins/`.
- Startup tool auto-update implemented for embedded builds: before the UI
  opens, each execution checks upstream latest release tags for ffmpeg
  (`acoustid/ffmpeg-build`), qjs (`quickjs-ng/quickjs`), and bgutil-pot
  (`jim60105/bgutil-ytdlp-pot-provider-rs`), downloads newer assets with a
  progress bar, and records versions in `<cache>/payload-<version>/.versions`.
  `workflow_dispatch` accepts pinned old tool tags to test the update path;
  `DOWNTUBE_SKIP_UPDATE_CHECK=1` disables the check for smoke tests/offline.
- Arch Linux distribution: `PKGBUILD` builds the Rust binary with
  `cargo build --release --locked` and `options=('!lto')` (issue #14),
  depends on `ffmpeg` and `quickjs-ng` (`/usr/bin/qjs`) instead of `deno`,
  and installs the vendored plugin and `bgutil-pot`. Verified on Arch under
  WSL2 (see below).
- The Python wrapper was removed in issue #4. Release v1.2.0 still carries
  the old Python-built asset; v1.3.0 is the first Rust release, and the
  `PKGBUILD` (`pkgver=1.3.0`) now downloads the `v1.3.0` tag tarball.
- Fixed in 1.3.0:
  - Issue #12: a failed or cancelled download removes the intermediates it
    created (source `.webm`/`.m4a` when MP3 conversion fails, `.part`,
    unmerged `.fNNN.*` streams) via a destination-folder snapshot
    (`rust/src/cleanup.rs`).
  - Issue #13: the video selector prefers H.264 (`avc1`), because YouTube
    also serves VP9/AV1 inside MP4 and VP9 played audio-only in the default
    Windows player. Above 1080p (no H.264) downloads can still be VP9/AV1.
  - Issue #14: makepkg's default LTO broke the link of the `ring` crate.
- Builds without an embedded payload and without system ffmpeg still fail at
  post-processing ("ffmpeg not found"); Windows release builds must use
  `DOWNTUBE_PAYLOAD_DIR`.

## Verification

| System | Commit | Checks run | Result |
|---|---|---|---|
| Windows (session host + GitHub Actions) | `bb1c39e` (`main`, tag `v1.3.0`) | Local: `cargo test --locked` 41 passed, clippy clean after the version bump. CI run 49542445923 (tag push) passed: latest tools, tests, embedded build, CHANGELOG section, Release asset. Published `downtube.exe` (24,431,616 bytes) downloaded with `gh release download` and run from an isolated profile: extracted `payload-1.3.0` with ffmpeg `v8.1.2-1`, qjs `v0.18.0`, bgutil `v0.8.1`; box-mode 1080p download selected 137+140 and merged the MP4 | Pass |
| Arch Linux (WSL2, kernel 6.6.87.2, after `pacman -Syu`; rust 1.100.1, quickjs-ng 0.18.0, ffmpeg 8.1.2) | `1760788` (beta) | `cargo test --locked` 41 passed; `cargo clippy --all-targets -- -D warnings` clean; `makepkg -sif` with the repository `PKGBUILD` and a local `git archive` tarball of the beta tree (default `makepkg.conf`; failed before the issue #14 fix) installed `downtube 1.2.0-1` (depends `ffmpeg quickjs-ng`; `/usr/bin/downtube`, `/usr/bin/bgutil-pot`, plugin under `/usr/share/downtube`), replacing the old 1.1.0 Python package; isolated-profile box-mode runs of the installed binary: music MP3 (4,932,333 bytes), 1080p video via formats 137+140 (`ffprobe`: h264 1920x1080 + aac), failure with a helpers dir lacking ffmpeg removed the `.webm` (music folder empty), no orphan `bgutil-pot` afterwards | Pass for the paths tested (box mode; TUI not exercised on this run) |
| Windows (session host) | `f9b4045` (beta, issue #13) | `cargo test --locked` 41 passed; clippy clean; embedded release build `downtube.exe` 24,425,472 bytes; isolated-profile box-mode 1080p download selected formats 137+140 and produced an MP4 containing `avc1` + `mp4a`, no `vp09`/`av01` | Pass |
| Windows (session host) | `57305fe` (beta, issue #12) | `cargo test --locked` 40 passed; clippy clean; dev build with empty `DOWNTUBE_BIN_DIR` reproduced "ffmpeg not found" and the `.webm` was removed; embedded release build (helpers from latest releases, SHA-256 verified: ffmpeg `v8.1.2-1`, qjs `v0.18.0`, bgutil `v0.8.1`) copied alone to an isolated profile without ffmpeg on PATH extracted `payload-1.2.0` and produced the MP3 with no leftover `.webm` | Pass |
| Windows (session host + GitHub Actions) | `9667bd9` (beta, issue #11) | Local: 36 tests; clippy clean; embedded build 24,410,624 bytes; isolated extraction; forced-old-version build auto-updated ffmpeg/qjs/bgutil to latest; music MP3 and 144p MP4 merge without ffprobe. CI `workflow_dispatch` runs 49441777756 (latest tools) and 49442354285 (pinned old qjs/bgutil, auto-updated at startup) passed | Pass |
| Windows (session host + GitHub Actions) | `646fd97` (Rust-only migration, issue #4) | `cargo test` 31 passed; clippy clean; release build with old helpers; CI run 49437243813 passed | Pass (superseded by issue #11 on beta) |
| Windows (session host) | `5d3c265` (TUI, issues #5 and #10) | 30 tests; clippy clean; maintainer interactive TUI manual test (menu, link entry, resolution, post-download, non-ASCII title, Ctrl+C, no orphan bgutil) | Pass |
| Arch Linux | `47201e2` / `1a76bed` / `95e228d` / `c7ef8ed` (TUI issues #6–#9) | `cargo test` (22–28 passed); clippy clean; release build; pty smokes (panel layout, full download, non-TTY box fallback, Ctrl+C cancel) | Pass for the paths tested |

## Work in progress

- Nothing in progress; `main` and `beta` point to the same commit.
- Hardening of helper resolution (refuse directories without ffmpeg, check
  before downloading, optional embedding on Arch) was discussed but not
  started; it needs its own issue.

## Next steps

- Install the 1.3.0 package from the `PKGBUILD` (tag tarball) on the
  maintainer's native Arch machine and check the interactive TUI there.
- Open an issue for the helper-resolution hardening if still wanted.
- CI warns that `actions/checkout@v4`, `actions/upload-artifact@v4`, and
  `softprops/action-gh-release@v2` target the deprecated Node.js 20 runtime;
  bump them when newer majors are available.

## Blockers and gaps

- `PKGBUILD` still uses `SKIP` checksums and builds with crates fetched from
  crates.io (not an offline/reproducible build yet).
- Windows embedded payload extraction requires ~50 MiB under
  `~/.downtube/payload-<version>` on first run; old `payload-*` directories
  are cleaned up best-effort.
- The lightweight acoustid FFmpeg build only covers DownTube's current uses
  (MP3 extraction, stream-copy MP4 merge); it has no video decoders or
  encoders, so re-encoding (for example VP9/AV1 above 1080p to H.264) is not
  possible with it.
- The TUI has no mouse support, and a height fetch already in flight
  finishes its metadata call before a cancel takes effect (the result is
  discarded).
