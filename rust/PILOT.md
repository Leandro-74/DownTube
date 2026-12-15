# Rust implementation and distribution

Status: the Rust wrapper and TUI are the only DownTube implementation on
`main` (issues #2 and #5 complete; Python wrapper removed in issue #4). The
current `beta` carries the issue #11 revision: lightweight helpers to shrink
the Windows executable and a startup auto-update for those tools. Windows is
verified; Arch Linux verification of the updated `PKGBUILD` is still pending
in `docs/STATUS.md`.

## Layout

A single Rust crate in `rust/`:

- `src/main.rs` — entry point, startup payload/update preparation, TUI/box
  selection.
- `src/cli.rs` — `App` backend, lazy runtime init, downloads, height
  listing, piped yt-dlp streaming, box-menu loop.
- `src/menu.rs` — numbered Unicode-box fallback presentation.
- `src/tui.rs` — ratatui + crossterm compact centered panel and worker
  thread state machine.
- `src/config.rs` — binary/plugin resolution, yt-dlp download/update,
  bgutil-pot lifecycle, destination folders, argument builders (including
  `--js-runtimes quickjs:<path>`).
- `src/payload.rs` — extraction of the embedded Windows payload and
  `.versions` metadata.
- `src/update.rs` — startup check/update of embedded ffmpeg, qjs, and
  bgutil-pot from upstream latest releases, with progress bar.
- `build.rs` — optional build-time compression/embedding of helpers, plugin,
  and tool version tags.
- `plugins/yt-dlp-plugins/` — vendored Python PO Token plugin executed by
  yt-dlp via `--plugin-dirs` (not application code).

## Lightweight tools

The old payload (145.5 MB executable) embedded full gyan.dev `ffmpeg.exe` +
`ffprobe.exe` (110 MB each raw), Deno (101 MB), and bgutil-pot (45.8 MB).
The issue #11 revision replaces them with:

- **FFmpeg**: acoustid/ffmpeg-build `audio-encode` variant, only
  `ffmpeg.exe` (~4.87 MB raw / ~2.2 MB compressed). It includes MP3 encoding
  via `libmp3lame`, `mov`/`matroska`/`mp3`/`ogg` demuxers, `mp4`/`mov`/`mp3`
  muxers, and AAC/Opus/Vorbis/MP3 audio decoders. `ffprobe` is dropped;
  DownTube's music extraction and stream-copy MP4 merge were verified with
  yt-dlp without it (yt-dlp falls back to `ffmpeg -i`).
- **QuickJS-ng** (`qjs.exe`, ~1.87 MB raw) instead of Deno, enabled via
  `--js-runtimes quickjs:<path>`; yt-dlp EJS solves YouTube challenges with
  quickjs-ng.
- **bgutil-pot** (~45.8 MB raw / ~18 MB compressed) remains as the PO Token
  provider; its size now dominates the executable.

Measured embedded executable: **24,410,624 bytes (~23.3 MiB)** vs
145,512,960 bytes in issue #4 (about 83% smaller).

## Startup tool auto-update

Embedded builds stamp the tool release tags at build time from
`DOWNTUBE_FFMPEG_VERSION` / `DOWNTUBE_QJS_VERSION` /
`DOWNTUBE_BGUTIL_VERSION` or from `ffmpeg.version` / `qjs.version` /
`bgutil-pot.version` in the payload directory. On every startup, before the
UI opens, `update.rs`:

1. follows the GitHub `/releases/latest` redirects for
   `acoustid/ffmpeg-build`, `quickjs-ng/quickjs`, and
   `jim60105/bgutil-ytdlp-pot-provider-rs` in parallel (4 s timeout each,
   no API rate limit);
2. compares the latest tags against `<cache>/payload-<version>/.versions`;
3. for each newer tool prints an update notice, downloads the upstream asset
   while drawing a progress bar (`[###---] 45% (x/y MB)` on a TTY), extracts
   `ffmpeg.exe` from the acoustid tar.gz when needed, replaces the file in
   the active payload directory, and saves `.versions`.

Network failures/timeouts are ignored so offline startup still works.
`DOWNTUBE_SKIP_UPDATE_CHECK=1` disables the check (smoke tests/offline). The
existing daily yt-dlp `-U` behavior is unchanged.

Testing the update path: build with older versions via env overrides or
`workflow_dispatch` inputs (`ffmpeg_version`, `quickjs_version`,
`bgutil_version`) and run with an isolated `USERPROFILE`; verified locally
with embedded versions ffmpeg `v8.1.2-0`, qjs `v0.17.0`, bgutil `v0.8.0`,
which updated to `v8.1.2-1`, `v0.18.0`, `v0.8.1` before opening the menu.

## Build

Development machine: Windows with VS 2022 Build Tools and MSVC as the
rustup default (run cargo from an x64 Native Tools prompt or after
`vcvars64.bat`). The GNU toolchain also works when a MinGW `gcc` is on PATH.

```powershell
cargo test --manifest-path rust\Cargo.toml
cargo clippy --manifest-path rust\Cargo.toml --all-targets -- -D warnings
cargo build --release --manifest-path rust\Cargo.toml
```

Local helpers live in `rust/payload/` (`ffmpeg.exe`, `qjs.exe`,
`bgutil-pot.exe`, plus `.version` files for embedded builds) or are pointed
to by `DOWNTUBE_BIN_DIR`; the plugin resolves from `rust/plugins/`.

Windows release build mirroring CI (single self-contained executable):

```powershell
$env:DOWNTUBE_PAYLOAD_DIR = (Resolve-Path rust\payload).Path
cargo build --release --locked --manifest-path rust\Cargo.toml
```

`build.rs` zlib-compresses the helpers and plugin files into `OUT_DIR` and
embeds them with the tool version tags. On first run `payload.rs` extracts
everything to `<cache>/payload-<version>` (`~/.downtube/payload-1.2.0` on
Windows) with `.ready` and `.versions`. Without `DOWNTUBE_PAYLOAD_DIR` no
helpers are embedded and development builds resolve them from the dev
layout/system.

On Arch Linux `PKGBUILD` runs `cargo build --release --locked`, installs
`/usr/bin/downtube`, copies the vendored plugin to
`/usr/share/downtube/yt-dlp-plugins/`, and depends on system `ffmpeg`,
`quickjs-ng` (`/usr/bin/qjs`), and `bgutil-pot`.

GitHub Actions `.github/workflows/build-windows.yml` runs on `v*` tags or
manual dispatch: resolves/downloads the lightweight tools (latest by default,
or pinned input tags for older-version tests), verifies GitHub asset
digests, writes `*.version` files, runs `cargo test --locked`, builds the
MSVC release executable with the embedded payload, uploads `downtube.exe` as
an artifact, and on tags attaches it to the GitHub Release using the matching
`CHANGELOG.md` section as body.

## TUI

The TUI sits on the same backend as the box fallback:

- Screens: main menu, link input (typing and paste), resolution list,
  message, and post-download final menu. Arrow keys or `k`/`j` navigate,
  Enter confirms, Esc goes back. Ctrl+C exits from anywhere, except on busy
  screens (height fetching, downloading), where it cancels; a second Ctrl+C
  force-quits.
- Downloads and height fetching run on a worker thread while the panel
  stays up: yt-dlp output is piped, decoded lossily, and shown as a spinner
  / progress bar with a short status (plus the last `ERROR:` line on
  failure), never as a raw log dump. Backend console prints are suppressed
  while the TUI owns the terminal; a panic hook restores the terminal.
- The compact panel is centered, 64 columns wide on large terminals, height
  sized to the screen, in brand red `#bf0000`. Titles render inside the
  panel below the border; display text is sanitized to ASCII/Latin-1 with
  unsupported runs collapsed to `?`; the gauge keeps a 2-column margin.
- Fallback: without a TTY on stdin/stdout, with `--box`, with
  `DOWNTUBE_UI=box`, or if TUI initialization fails, the numbered-box menu
  runs instead.

Known gaps: no mouse support; a height fetch already in flight still
finishes its metadata call before a cancel takes effect (the result is then
discarded); the TUI does not resize/center the Windows console window like
the old Python app did (cosmetic).

## Measured results

- `cargo test --locked`: 36 passed on Windows MSVC, including TUI
  state/`TestBackend` render regressions, cp1252/lossy streaming regression,
  payload extraction, QuickJS argument wiring, and updater version/asset URL
  logic.
- `cargo clippy --all-targets -- -D warnings`: clean.
- Windows embedded release executable: 24,410,624 bytes (single file);
  isolated-profile `--box` smoke exited 0 and extracted `payload-1.2.0`
  (ffmpeg 4.87 MB, qjs 1.87 MB, bgutil-pot 45.8 MB, plugin, `.versions`).
- Forced-old-version build (ffmpeg `v8.1.2-0`, qjs `v0.17.0`, bgutil
  `v0.8.0`) auto-updated all three to latest tags on first run and opened
  the menu; `.versions` recorded the new tags.
- Box-mode end-to-end with the lightweight extracted payload: music MP3
  (15,232,464 bytes) and 144p MP4 merge (35,465,064 bytes) succeeded for
  `Big Buck Bunny` with QuickJS EJS and no ffprobe.

## Issue #11 checklist

- [x] Replace Deno with QuickJS-ng (`qjs.exe`, enabled via
  `--js-runtimes quickjs:<path>`).
- [x] Replace full FFmpeg/ffprobe with the acoustid minimal audio-encode
  FFmpeg build (only `ffmpeg.exe`); verify music MP3 extraction and video
  MP4 merge on Windows without ffprobe.
- [x] Add startup auto-update for embedded ffmpeg/qjs/bgutil-pot with update
  notices and progress bar; persist versions in `.versions`.
- [x] Add build-time version stamping and workflow_dispatch inputs to test
  older embedded versions; verify forced-old-version update locally.
- [x] Update workflow, PKGBUILD (quickjs-ng), docs, and CHANGELOG.
- [x] Run updated GitHub Actions workflow on `beta`: run 49441777756 passed
  with latest tools (artifact downloaded, `downtube.exe` 24,404,992 bytes,
  isolated smoke extracted/recorded latest versions); run 49442354285 with
  pinned old qjs `v0.17.0` and bgutil `v0.8.0` built an artifact that
  auto-updated both to latest before the menu. Note: an older FFmpeg tag is
  only selectable if that upstream release contains the
  `audio-encode` asset (v8.0-1 does not); to test the FFmpeg update path use
  the `DOWNTUBE_FFMPEG_VERSION` stamp override (verified locally with
  `v8.1.2-0` -> `v8.1.2-1`).
- [ ] Arch Linux verification (build, menu, music/video downloads, QuickJS,
  PO Token 1080p) recorded in `docs/STATUS.md`.
