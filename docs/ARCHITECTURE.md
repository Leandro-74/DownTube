# Architecture

DownTube is a Rust terminal wrapper around the official `yt-dlp` binary. The
application lives in `rust/` (one crate, edition 2021); the Python wrapper
was removed when distribution moved to Rust (issue #4). The only Python left
is the vendored PO Token plugin under `rust/plugins/yt-dlp-plugins/`, which
runs inside `yt-dlp` and is never imported by DownTube.

The Windows release uses lightweight helpers to keep the executable small:
an acoustid minimal FFmpeg audio-encode build (only `ffmpeg.exe`, no
`ffprobe`), QuickJS-ng (`qjs.exe`) for yt-dlp EJS instead of Deno, and
`bgutil-pot`. The revision beta for size reduction and tool auto-update is
tracked in issue #11.

## Entry points

| Mode | Path | Notes |
|---|---|---|
| Development | `cargo build --release` in `rust/` → `rust/target/release/downtube` | Resolves helpers from `DOWNTUBE_BIN_DIR`, `rust/payload/`, or system paths; plugin from `rust/plugins/` |
| Windows release | `downtube.exe` built by `.github/workflows/build-windows.yml` | Single self-contained MSVC executable with lightweight helpers, plugin, and version metadata; extracted on first run and auto-updated at startup |
| Arch Linux | `/usr/bin/downtube` built by `PKGBUILD` | `cargo build --release --locked`; system `ffmpeg`, `quickjs-ng` (`/usr/bin/qjs`), `bgutil-pot`, plugin under `/usr/share/downtube/yt-dlp-plugins/` |

The TUI (`tui.rs`) runs when stdin/stdout are terminals. Without a TTY, with
`--box`, with `DOWNTUBE_UI=box`, or if TUI initialization fails, the
numbered-box menu (`cli.rs` + `menu.rs`) runs instead.

## Module map

| File | Responsibility |
|---|---|
| `src/main.rs` | Entry point; runs payload extraction/update check before the UI, selects TUI or box fallback, maps exit outcomes |
| `src/cli.rs` | `App` backend: lazy runtime init, download actions, height listing, streaming yt-dlp output, box-menu loop |
| `src/cleanup.rs` | Snapshot of the destination folder before a download and removal of intermediates (source streams, `.part`, `.fNNN.*`, `.temp.*`) created by a failed or cancelled run |
| `src/menu.rs` | Numbered Unicode-box presentation and prompts for the fallback |
| `src/tui.rs` | ratatui + crossterm compact centered panel, state machine, worker-thread progress/cancel |
| `src/config.rs` | Binary/plugin resolution, cache and destination folders, yt-dlp download/update, bgutil-pot lifecycle, yt-dlp argument builders (including `--js-runtimes quickjs:<path>`) |
| `src/payload.rs` | Runtime extraction of the embedded Windows payload under `<cache>/payload-<version>` and write of `.versions` |
| `src/update.rs` | Startup check of upstream latest release tags for embedded tools; downloads/replaces newer ffmpeg, qjs, bgutil-pot with a progress bar |
| `build.rs` | Optional build-time compression/embedding of helpers, plugin, and tool version metadata when `DOWNTUBE_PAYLOAD_DIR` is set |
| `plugins/yt-dlp-plugins/` | Vendored PO Token plugin executed inside yt-dlp (`--plugin-dirs`) |

## Runtime flow

1. At startup `main` ensures the cache directory (`~/.downtube` on Windows,
   XDG cache on Linux), extracts the embedded payload if needed, and (for
   embedded builds without `DOWNTUBE_SKIP_UPDATE_CHECK`) runs
   `update::check_and_update` before creating the UI. The updater checks
   upstream latest tags in parallel (GitHub `/releases/latest` redirects,
   4 s timeout each), compares them with `<payload>/.versions`, and replaces
   outdated tool files with downloaded upstream assets while printing a
   progress bar. Failures are ignored so offline startup still works.
2. `Config::new()` resolves the cache directory and then the binary
   directory in this order: `DOWNTUBE_BIN_DIR` override; embedded payload
   installation; `/usr/bin` when `ffmpeg` and `bgutil-pot` exist (Arch
   package); the nearest `rust/payload/<ffmpeg>` from the exe/cwd ancestors
   (development); `/usr/bin` with only `ffmpeg`; otherwise the exe directory.
   The plugin path prefers
   `/usr/share/downtube/yt-dlp-plugins/bgutil-ytdlp-pot-provider`, then the
   payload directory, then `rust/plugins/yt-dlp-plugins/...` in a clone.
3. Nothing else initializes at startup. On the first download-related
   action, `ensure_ytdlp()` downloads `yt-dlp` on first run or runs
   `yt-dlp -U` when the stamp is older than 24 hours (the stamp is touched
   only after a successful update). `start_bgutil()` reuses a server already
   answering `/ping` on port 4416 or spawns `bgutil-pot server`, polling
   readiness for up to 5 s.
4. Music and playlist actions run one yt-dlp process per link. The video
   action runs yt-dlp with `-J --skip-download --no-playlist` to collect
   heights, then runs a second yt-dlp process at the chosen height.
5. In the TUI, downloads and height fetching run on worker threads while the
   panel stays up; yt-dlp output is piped and parsed into a spinner/progress
   bar. Ctrl+C cancels the running child or fetch. The box fallback inherits
   the terminal. In both UIs a failed or cancelled download removes the
   intermediate files it created in the destination folder (music folder
   and its direct subfolders, or the video folder); finished MP3/MP4 files
   and files that existed before the run are kept.
6. On exit, the `BgutilGuard` terminates the bgutil-pot server (SIGTERM on
   Unix, kill on Windows; 3 s grace then hard kill).

## Embedded Windows payload and tool updater

When `DOWNTUBE_PAYLOAD_DIR` is set at build time, `build.rs` zlib-compresses
(at best compression) the lightweight helpers (`ffmpeg.exe`, `qjs.exe`,
`bgutil-pot.exe`) and the four vendored plugin files into `OUT_DIR`, and
`include_bytes!` embeds them. Tool versions are read from
`DOWNTUBE_FFMPEG_VERSION`/`DOWNTUBE_QJS_VERSION`/`DOWNTUBE_BGUTIL_VERSION`
or from `ffmpeg.version`/`qjs.version`/`bgutil-pot.version` in the payload
directory and stamped into the executable; missing tools or versions fail
the build. Without `DOWNTUBE_PAYLOAD_DIR`, `build.rs` emits empty
placeholders and the binary resolves helpers from the dev layout/system.

On first run of an embedded build, `payload.rs` extracts all files into
`<cache>/payload-<version>` (`version` is `CARGO_PKG_VERSION`), writes
`.ready` and `.versions`, and cleans old `payload-*` directories
best-effort. The updater uses the active payload directory: downloaded
updates overwrite `ffmpeg.exe`/`qjs.exe`/`bgutil-pot.exe` and update
`.versions`, so later runs use the newer copies without re-extracting.
Upstream sources: `acoustid/ffmpeg-build` (`audio-encode` tar.gz, extracting
`ffmpeg.exe`), `quickjs-ng/quickjs` (`qjs-windows-x86_64.exe`), and
`jim60105/bgutil-ytdlp-pot-provider-rs` (`bgutil-pot-windows-x86_64.exe`).

`ffprobe` is intentionally not shipped: DownTube only uses yt-dlp's audio
extraction (MP3 via `libmp3lame`) and stream-copy MP4 merging, for which
yt-dlp falls back to `ffmpeg -i` when ffprobe is absent and does not need
metadata extraction. QuickJS is enabled explicitly with
`--js-runtimes quickjs:<path-to-qjs>`.

## External processes

| Process | Started by | Purpose |
|---|---|---|
| `yt-dlp` binary | wrapper (`Command`) | Extraction and download; inherited stdout for box mode, piped for TUI, captured stdout for `-J`/`-U` |
| `bgutil-pot server` | wrapper (`Command`) | Local PO Token provider on `127.0.0.1:4416` for the vendored plugin |
| `qjs` (QuickJS-ng) | yt-dlp | JavaScript challenge solving (EJS) for YouTube, enabled via `--js-runtimes` |
| `ffmpeg` | yt-dlp | MP3 audio extraction (`libmp3lame`) and MP4 stream-copy merging; located via `--ffmpeg-location` and `PATH` |

The plugin directory is passed as `--plugin-dirs <parent>` because yt-dlp
iterates the children of the given path; the wrapper never imports the
plugin. The plugin prefers the HTTP server and falls back to invoking
`bgutil-pot` per request.

## Filesystem state and configuration

- Cache directory: `~/.downtube/` on Windows (deliberately outside AppData),
  `$XDG_CACHE_HOME/downtube/` or `~/.cache/downtube/` elsewhere. It holds the
  yt-dlp binary, its `.part` temporary file, the `ytdlp-atualizado` stamp,
  and (for embedded Windows builds) `payload-<version>/` with the extracted
  helpers/plugin, `.ready`, and `.versions` (which may point to newer
  downloaded tool versions).
- Destination folders: `DOWNTUBE_MUSIC_DIR` / `DOWNTUBE_VIDEO_DIR`
  environment variables win; otherwise the first existing localized folder
  (`Músicas`/`Music`, `Vídeos`/`Videos`) under the home directory, with the
  last name as fallback. The application reads the process environment; it
  does not load any `.env` file.
- No configuration file is read by the wrapper.

## Invariants

- `--plugin-dirs` receives the parent of `bgutil-ytdlp-pot-provider`; passing
  the plugin folder directly silently disables PO Token loading.
- `yt-dlp` arguments, cache locations, destination folders, and the
  `--plugin-dirs` behavior are the compatibility contract; keep them when
  refactoring.
- TUI and box fallback share the same backend (`App`/`Config`) and must keep
  working together. TUI display text is sanitized to printable ASCII/Latin-1,
  spinner frames are ASCII, and the single status line sits inside the panel.
- Piped yt-dlp output on Windows is decoded as bytes with `from_utf8_lossy`
  and drained to EOF even on decode errors or a dropped receiver (issue #10).
- Embedded payload builds must include ffmpeg, qjs, bgutil-pot, the vendored
  plugin, and version metadata; `build.rs` fails fast when a required file
  or version is missing. The lightweight FFmpeg build covers DownTube's
  current copy/mux/MP3 uses; adding re-encoding features requires revisiting
  the FFmpeg build variant.
- The startup updater only moves forward to newer version tags, ignores
  network failures, and persists successful updates in `.versions`.

## Cross-cutting concerns

- **Platform paths:** Windows uses embedded helpers or dev layout; Arch
  installs the Rust binary plus system `ffmpeg`, `quickjs-ng` (`qjs`), and
  `bgutil-pot`, with plugin files under `/usr/share/downtube`. Cache paths
  are deliberate and must not be "normalized" without a migration path.
- **Timeouts:** the self-update call has a 120 s timeout; bgutil readiness
  poll is bounded to 5 s; upstream tag checks use 4 s each in parallel and
  tool downloads 120 s; yt-dlp metadata/download processes have none.
- **Errors:** handling is local and ad hoc (messages in the TUI or box
  prompt, `Outcome::Fatal` for missing yt-dlp, warnings for failed tool
  updates). There is no logging library or central retry policy.
- **Reproducibility gaps:** `PKGBUILD` checksums for the bgutil-pot binary
  are `SKIP`, and the Arch build fetches Cargo crates from crates.io; the
  vendored plugin is taken from the repository. Windows CI verifies GitHub
  release asset digests when provided by the API.
- **Release versioning:** bump `Cargo.toml` (`CARGO_PKG_VERSION`), `PKGBUILD`
  `pkgver`, and the `CHANGELOG.md` section together on release; the embedded
  payload extraction directory is keyed by the crate version. Tool updates
  are tracked separately in `.versions`, and the workflow can be dispatched
  with pinned old tool tags (`ffmpeg_version`, `quickjs_version`,
  `bgutil_version`) to test the self-update path.
