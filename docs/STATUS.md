# Status

Last updated: 2026-12-15

## Current state

- Version 1.2.0 (unreleased revision beta for issue #11 on top of `main`).
  The application is Rust-only (`rust/`, single crate): TUI by default with
  the numbered-box fallback, lazy yt-dlp/bgutil initialization, bgutil
  readiness polling on `/ping`, and update stamp touched only after a
  successful `-U`.
- Windows distribution migrated to lightweight tools (issue #11 on `beta`):
  acoustid minimal FFmpeg audio-encode build (only `ffmpeg.exe`; no
  `ffprobe`), QuickJS-ng `qjs.exe` instead of Deno, and `bgutil-pot`. The
  embedded release executable measured **24,410,624 bytes (~23.3 MiB)** vs
  145,512,960 bytes before (about 83% smaller). The vendored PO Token plugin
  stays embedded under `rust/plugins/yt-dlp-plugins/`.
- Startup tool auto-update implemented for embedded builds: before the UI
  opens, each execution checks upstream latest release tags for ffmpeg
  (`acoustid/ffmpeg-build`), qjs (`quickjs-ng/quickjs`), and bgutil-pot
  (`jim60105/bgutil-ytdlp-pot-provider-rs`), downloads newer assets with a
  progress bar, and records versions in `<cache>/payload-<version>/.versions`.
  `workflow_dispatch` accepts pinned old tool tags to test the update path;
  `DOWNTUBE_SKIP_UPDATE_CHECK=1` disables the check for smoke tests/offline.
- Arch Linux distribution: `PKGBUILD` builds the Rust binary with
  `cargo build --release --locked`, depends on `ffmpeg` and `quickjs-ng`
  (provides `/usr/bin/qjs`) instead of `deno`, and installs the vendored
  plugin from the repository. **Arch build/runtime verification is still
  pending.**
- The Python wrapper was removed in issue #4 (merged to `main`); release
  v1.2.0 on GitHub still carries the old Python-built asset. The next tagged
  release from `main` after merging `beta` will ship the lightweight Rust
  executable.
- TUI prototype (issue #5) and the issue #10 lossy-streaming fix are merged
  into `main`; the box fallback remains available.
- Issue #12 fixed on `beta`: a failed or cancelled download removes the
  intermediates it created (source `.webm`/`.m4a` when MP3 conversion fails,
  `.part`, unmerged `.fNNN.*` streams) via a destination-folder snapshot
  (`rust/src/cleanup.rs`). Builds without an embedded payload and without
  system ffmpeg still fail at post-processing ("ffmpeg not found"); release
  builds must use `DOWNTUBE_PAYLOAD_DIR`.
- Issue #13 fixed on `beta`: the video selector prefers H.264 (`avc1`)
  because YouTube also serves VP9/AV1 inside MP4; above 1080p (no H.264)
  downloads can still be VP9/AV1 and need the matching Windows codec
  extension to play.

## Verification

| System | Commit | Checks run | Result |
|---|---|---|---|
| Windows (session host) | `f9b4045` (beta, issue #13) | `cargo test --locked` 41 passed (new H.264-preference regression test); clippy clean; embedded release build `downtube.exe` 24,425,472 bytes; isolated-profile box-mode 1080p download of the issue #13 link selected formats 137+140 and produced an MP4 (119,527,826 bytes) containing `avc1` + `mp4a` and no `vp09`/`av01` | Pass for Windows; Arch verification pending |
| Windows (session host) | `57305fe` (beta, issue #12) | `cargo test --locked` 40 passed (includes 4 cleanup regression tests); `cargo clippy --all-targets -- -D warnings` clean; dev build with empty `DOWNTUBE_BIN_DIR` reproduced "ffmpeg not found" on a music download and the `.webm` was removed (music folder empty afterwards); embedded release build (helpers from latest releases, SHA-256 verified: ffmpeg `v8.1.2-1`, qjs `v0.18.0`, bgutil `v0.8.1`) `downtube.exe` 24,425,472 bytes; copied alone to an isolated profile without ffmpeg on PATH, box-mode music download extracted `payload-1.2.0` and produced the MP3 (4,932,333 bytes) with no leftover `.webm` | Pass for Windows; Arch verification pending |
| Windows (session host + GitHub Actions) | `9667bd9` (beta, issue #11) | Local: `cargo test --locked` 36 passed (includes updater version/URL tests and QuickJS argument test); `cargo clippy --all-targets -- -D warnings` clean; embedded release build `downtube.exe` 24,410,624 bytes; isolated-profile `--box` smoke exited 0 and extracted `payload-1.2.0` (`ffmpeg.exe` 4.87 MB, `qjs.exe` 1.87 MB, `bgutil-pot.exe` 45.8 MB, plugin, `.versions`); forced-old-version build (ffmpeg `v8.1.2-0`, qjs `v0.17.0`, bgutil `v0.8.0`) auto-updated all three to latest (`v8.1.2-1`, `v0.18.0`, `v0.8.1`) before the box menu; box-mode end-to-end music MP3 (15,232,464 bytes) and 144p MP4 merge (35,465,064 bytes) with the extracted lightweight payload and without ffprobe. CI: `workflow_dispatch` run 49441777756 on `beta` passed (tools latest, tests, embedded build, artifact; downloaded artifact `downtube.exe` 24,404,992 bytes, isolated smoke extracted/recorded latest versions); run 49442354285 with pinned old qjs `v0.17.0` and bgutil `v0.8.0` built artifact 24,507,392 bytes whose isolated run auto-updated both to latest before the menu | Pass for Windows; Arch verification pending |
| Windows (session host + GitHub Actions) | `646fd97` (Rust-only migration, issue #4) | Local: `cargo test` 31 passed; clippy clean; release build 145,512,960 bytes with old helpers; extraction SHA-256 match; CI `workflow_dispatch` run 49437243813 passed | Pass (superseded by issue #11 optimization on beta) |
| Windows (session host) | `5d3c265` (TUI, issues #5 and #10) | `cargo test`: 30 passed; `cargo clippy`: clean; release build; maintainer interactive TUI manual test (menu, link entry, resolution, post-download, non-ASCII title, Ctrl+C, no orphan bgutil) | Pass |
| Arch Linux | `47201e2` / `1a76bed` / `95e228d` / `c7ef8ed` (TUI issues #6–#9) | `cargo test` (22–28 passed across commits); `cargo clippy` clean; release build; pty smokes (panel layout, full download to final menu, non-TTY box fallback, Ctrl+C cancel) | Pass for the paths tested; no full parity-battery record on Arch yet |

## Work in progress

- On `beta`: issue #11 (lightweight payload + tool auto-update) is
  implemented and verified on Windows locally and through the updated
  GitHub Actions workflow (`workflow_dispatch` latest and pinned old
  versions). Remaining: verify the Arch package with `quickjs-ng`, then
  merge `beta` into `main` and release. Issue #12 (intermediate cleanup)
  is also on `beta` and ships with that merge.
- Hardening of helper resolution (refuse directories without ffmpeg, check
  before downloading, optional embedding on Arch) was discussed but not
  started; it needs its own issue.

## Next steps

- Verify the Arch Linux package built from `beta` (`makepkg -si`, menu,
  music/video downloads, QuickJS runtime, PO Token 1080p) and record it here.
- Merge `beta` into `main`, close issue #11 (and #4 after Arch record), then
  cut the next release bumping `rust/Cargo.toml`, `PKGBUILD` `pkgver`, and
  the `CHANGELOG.md` section together.

## Blockers and gaps

- Arch Linux verification of the Rust distribution/lightweight tools is
  pending.
- `PKGBUILD` still uses `SKIP` checksums for the bgutil-pot binary and builds
  with crates fetched from crates.io (not an offline/reproducible build yet).
- Windows embedded payload extraction requires ~50 MiB under
  `~/.downtube/payload-<version>` on first run (down from ~351 MiB); old
  `payload-*` directories are cleaned up best-effort.
- The lightweight acoustid FFmpeg build only covers DownTube's current uses
  (MP3 extraction via libmp3lame, stream-copy MP4 merge, common audio/video
  containers); adding re-encoding features would require a different FFmpeg
  build.
- The TUI has no mouse support, and a height fetch already in flight
  finishes its metadata call before a cancel takes effect (the result is
  discarded).
