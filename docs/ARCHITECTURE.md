# Architecture

DownTube is a Rust terminal wrapper around the official `yt-dlp` binary. The
application lives in `rust/` (one crate, edition 2021); the Python wrapper
was removed when distribution moved to Rust (issue #4). The only Python left
is the vendored PO Token plugin under `rust/plugins/yt-dlp-plugins/`, which
runs inside `yt-dlp` and is never imported by DownTube.

## Entry points

| Mode | Path | Notes |
|---|---|---|
| Development | `cargo build --release` in `rust/` → `rust/target/release/downtube` | Resolves helpers from `DOWNTUBE_BIN_DIR`, `rust/payload/`, or system paths; plugin from `rust/plugins/` |
| Windows release | `downtube.exe` built by `.github/workflows/build-windows.yml` | Single self-contained MSVC executable with embedded helpers and plugin, extracted on first run |
| Arch Linux | `/usr/bin/downtube` built by `PKGBUILD` | `cargo build --release --locked`; system `ffmpeg`/`deno`/`bgutil-pot`, plugin under `/usr/share/downtube/yt-dlp-plugins/` |

The TUI (`tui.rs`) runs when stdin/stdout are terminals. Without a TTY, with
`--box`, with `DOWNTUBE_UI=box`, or if TUI initialization fails, the
numbered-box menu (`cli.rs` + `menu.rs`) runs instead.

## Module map

| File | Responsibility |
|---|---|
| `src/main.rs` | Entry point; selects TUI or box fallback and maps exit outcomes |
| `src/cli.rs` | `App` backend: lazy runtime init, download actions, height listing, streaming yt-dlp output, box-menu loop |
| `src/menu.rs` | Numbered Unicode-box presentation and prompts for the fallback |
| `src/tui.rs` | ratatui + crossterm compact centered panel, state machine, worker-thread progress/cancel |
| `src/config.rs` | Binary/plugin discovery, cache and destination folders, yt-dlp download/update, bgutil-pot lifecycle, yt-dlp argument builders |
| `src/payload.rs` | Runtime extraction of the embedded Windows payload under `<cache>/payload-<version>` |
| `build.rs` | Optional build-time compression/embedding of helpers and plugin when `DOWNTUBE_PAYLOAD_DIR` is set |
| `plugins/yt-dlp-plugins/` | Vendored PO Token plugin executed inside yt-dlp (`--plugin-dirs`) |

## Runtime flow

1. `Config::new()` resolves the cache directory (`~/.downtube` on Windows,
   XDG cache on Linux), then resolves the binary directory in this order:
   `DOWNTUBE_BIN_DIR` override; embedded payload extraction (release builds);
   `/usr/bin` when both `ffmpeg` and `bgutil-pot` exist; the nearest
   `rust/payload/<ffmpeg>` from the exe/cwd ancestors (development); `/usr/bin`
   with only `ffmpeg`; otherwise the exe directory. The plugin path prefers
   `/usr/share/downtube/yt-dlp-plugins/bgutil-ytdlp-pot-provider`, then the
   payload directory, then `rust/plugins/yt-dlp-plugins/...` in a clone.
2. Nothing initializes at startup. On the first download-related action,
   `ensure_ytdlp()` downloads `yt-dlp` on first run or runs `yt-dlp -U` when
   the stamp is older than 24 hours (the stamp is touched only after a
   successful update). `start_bgutil()` reuses a server already answering
   `/ping` on port 4416 or spawns `bgutil-pot server`, polling readiness for
   up to 5 s.
3. Music and playlist actions run one yt-dlp process per link. The video
   action runs yt-dlp with `-J --skip-download --no-playlist` to collect
   heights, then runs a second yt-dlp process at the chosen height.
4. In the TUI, downloads and height fetching run on worker threads while the
   panel stays up; yt-dlp output is piped and parsed into a spinner/progress
   bar. Ctrl+C cancels the running child or fetch. The box fallback inherits
   the terminal.
5. On exit, the `BgutilGuard` terminates the bgutil-pot server (SIGTERM on
   Unix, kill on Windows; 3 s grace then hard kill).

## Embedded Windows payload

When `DOWNTUBE_PAYLOAD_DIR` is set at build time, `build.rs` compresses each
helper (`ffmpeg.exe`, `ffprobe.exe`, `bgutil-pot.exe`, `deno.exe`) and the
four vendored plugin files with zlib into `OUT_DIR`, and `include_bytes!`
embeds them in the executable. Without the variable, `build.rs` emits empty
placeholders and the binary resolves helpers from the dev layout/system;
this keeps normal development builds small.

On first run of an embedded build, `payload.rs` extracts all files into
`<cache>/payload-<version>` (`version` is `CARGO_PKG_VERSION`) and writes a
`.ready` marker; subsequent runs reuse that directory. Extraction is atomic
per file (`.tmp` + rename), old `payload-*` directories are cleaned up on a
best-effort basis, and the extracted directory is returned as the binary
root. The plugin is installed inside the same directory so the single `.exe`
needs no external files.

## External processes

| Process | Started by | Purpose |
|---|---|---|
| `yt-dlp` binary | wrapper (`Command`) | Extraction and download; inherited stdout for box mode, piped for TUI, captured stdout for `-J`/`-U` |
| `bgutil-pot server` | wrapper (`Command`) | Local PO Token provider on `127.0.0.1:4416` for the vendored plugin |
| `deno` | yt-dlp | JavaScript challenge solving (EJS) for YouTube |
| `ffmpeg` / `ffprobe` | yt-dlp | Muxing and audio extraction; located via `--ffmpeg-location` and `PATH` |

The plugin directory is passed as `--plugin-dirs <parent>` because yt-dlp
iterates the children of the given path; the wrapper never imports the
plugin. The plugin prefers the HTTP server and falls back to invoking
`bgutil-pot` per request.

## Filesystem state and configuration

- Cache directory: `~/.downtube/` on Windows (deliberately outside AppData),
  `$XDG_CACHE_HOME/downtube/` or `~/.cache/downtube/` elsewhere. It holds the
  yt-dlp binary, its `.part` temporary file, the `ytdlp-atualizado` stamp,
  and (for embedded Windows builds) the extracted `payload-<version>/`.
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
- Embedded payload builds must include all four helpers and the vendored
  plugin; `build.rs` fails fast when a required payload file is missing.

## Cross-cutting concerns

- **Platform paths:** Windows uses embedded helpers or dev layout; Arch
  installs the Rust binary plus helper/plugin files under `/usr/bin` and
  `/usr/share/downtube`. Cache paths are deliberate and must not be
  "normalized" without a migration path.
- **Timeouts:** the self-update call has a 120 s timeout; bgutil readiness
  poll is bounded to 5 s; yt-dlp metadata/download processes have none.
- **Errors:** handling is local and ad hoc (messages in the TUI or box
  prompt, `Outcome::Fatal` for missing yt-dlp). There is no logging library
  or central retry policy.
- **Reproducibility gaps:** `PKGBUILD` checksums for the bgutil-pot binary are
  `SKIP`, and the Arch build fetches Cargo crates from crates.io; the vendored
  plugin is now taken from the repository instead of `releases/latest`.
- **Release versioning:** bump `Cargo.toml` (`CARGO_PKG_VERSION`), `PKGBUILD`
  `pkgver`, and the `CHANGELOG.md` section together on release; the embedded
  payload extraction directory is keyed by the crate version.
