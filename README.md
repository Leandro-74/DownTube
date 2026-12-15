<h1 align="center">DownTube</h1>

<p align="center">
  A simple, fast command-line tool to download music, videos, and playlists from YouTube, for Windows and Arch Linux.
</p>

<p align="center">
  <a href="https://github.com/Leandro-74/DownTube">English</a> | <a href="README.pt-BR.md">Português</a>
</p>

## About

DownTube is an interactive terminal interface built on top of the official `yt-dlp` binary. It downloads the binary on the first run and keeps it updated daily, so a new DownTube release is never required to fix extractors. A local PO Token provider runs in the background and unlocks resolutions above 360p, up to 1080p and higher.

The application is written in Rust. On a terminal it opens a compact TUI with menu, link entry, resolution choice, post-download actions, and in-TUI download progress; without a terminal (or with `--box`) it falls back to a numbered Unicode-box menu.

## Features

- Download music as MP3 at 192 kbps.
- Download videos at a chosen resolution, from 144p up to 1080p and higher.
- Download entire playlists organized into numbered folders.
- Compact centered TUI with spinner/progress bar and Ctrl+C cancel handling.
- Resolve the YouTube PO Token requirement automatically with a local background server.
- Keep `yt-dlp` updated automatically, once per day.
- Check for newer embedded tools (ffmpeg, QuickJS-ng, bgutil-pot) at startup and update them with a progress bar when a newer upstream release exists.
- Detect the user's music and video folders automatically, in English or Brazilian Portuguese.

## Requirements

- Windows: no installation is required. The single `downtube.exe` already contains a lightweight `ffmpeg`, QuickJS-ng (`qjs`), `bgutil-pot`, and the PO Token plugin; the first run extracts them to the cache folder and downloads `yt-dlp` (needs an internet connection). On later runs, newer tool releases are fetched automatically before the menu opens.
- Arch Linux: `git` and the usual build tools, including Rust's `cargo`, to run `makepkg`. The package installs `ffmpeg`, `quickjs-ng`, the PO Token provider, and the vendored plugin; `yt-dlp` is downloaded on the first run.
- Development: a stable Rust toolchain. No Python runtime is required by DownTube.

### Note for Windows

The executable is not commercially code-signed, so Windows SmartScreen may show an "unknown publisher" warning on the first run. This is expected for an unsigned binary. To continue, click **More information** and then **Run anyway**.

## Installation

On Arch Linux, clone the repository and build the package:

```bash
git clone https://github.com/Leandro-74/DownTube.git
cd DownTube
makepkg -si
```

On Windows:

1. Download the latest `downtube.exe` from the [Releases](https://github.com/Leandro-74/DownTube/releases) page.
2. Run the executable. The first run extracts the embedded helpers into the cache folder and downloads `yt-dlp`; it needs an internet connection.
3. Nothing else is required to install.

## Usage

On Arch Linux, run:

```bash
downtube
```

On Windows, run `downtube.exe`. In development, run `cargo run --manifest-path rust/Cargo.toml --release`. In a terminal the TUI opens; without a TTY, or with `--box` / `DOWNTUBE_UI=box`, the numbered box menu opens instead.

The menu has four options: music, playlist, video, and exit. Paste a link to start a download.

### First run

1. On Windows, the embedded helpers (`ffmpeg`, QuickJS-ng `qjs`, `bgutil-pot`, and the PO Token plugin) are extracted once to `~/.downtube/payload-<version>`. On every run, newer upstream releases of those tools are downloaded and applied before the menu opens.
2. DownTube downloads the official `yt-dlp` binary (about 22.5 MB) into its cache folder.
3. It starts the local PO Token server in the background. No action is required.
4. From then on, `yt-dlp` checks for updates once a day, automatically.

Settings are not stored in a configuration file. Downloads go to your music and video folders, or to the folders named by the `DOWNTUBE_MUSIC_DIR` and `DOWNTUBE_VIDEO_DIR` environment variables. The cache folder is `~/.downtube/` on Windows and `$XDG_CACHE_HOME/downtube/` (or `~/.cache/downtube/`) on Linux.

### Options

`--box` (or `DOWNTUBE_UI=box`) forces the numbered-box menu. The menu options are:

- **1 — Music**: download the audio of a link as MP3.
- **2 — Playlist**: download every item of a playlist into a numbered folder.
- **3 — Video**: list the available resolutions of a link and download at the chosen one.
- **0 — Exit**: close the application.

## Project structure

```
DownTube/
├── PKGBUILD                 # Arch package definition
├── rust/                    # Rust application (single crate)
│   ├── Cargo.toml           # crate definition
│   ├── build.rs             # optional embedded Windows payload builder
│   ├── plugins/             # vendored PO Token plugin for yt-dlp
│   ├── payload/             # local helper binaries (gitignored)
│   ├── PILOT.md             # implementation and distribution notes
│   └── src/                 # main, cli, menu, tui, config, payload, update
├── docs/                    # architecture, status, and pitfalls
└── .github/workflows/       # Windows Rust release build
```

## How it works

The Rust wrapper only builds `yt-dlp` arguments and runs the binary. The TUI keeps the panel on screen while worker threads pipe yt-dlp output and render a spinner/progress bar; the box fallback inherits the terminal. For videos, it first asks `yt-dlp` for metadata (`-J`) to list the available heights. YouTube requires a PO Token for resolutions above 360p; DownTube starts the Rust `bgutil-pot` server locally on port 4416 and passes the vendored Python plugin to `yt-dlp` with `--plugin-dirs`. `yt-dlp` also uses QuickJS-ng (`qjs`) to solve YouTube JavaScript challenges and `ffmpeg` to mux or extract audio. On Windows the release executable embeds the lightweight helpers and plugin compressed, extracts them on first run, and checks for newer tool releases at each startup. See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for details.

## Troubleshooting

- **Downloads are capped at 360p**: the PO Token server is not running or the plugin was not loaded. Check that `bgutil-pot` is present next to the application (or in the extracted payload), then run `yt-dlp -v` on a link and search the output for `pot` to see which provider was selected.
- **Windows blocks the executable**: the binary is unsigned. Click **More information** and then **Run anyway**.
- **A download fails with HTTP 403**: update the application. Older builds pointed `--plugin-dirs` at the wrong folder and the PO Token never loaded.

## Contributing

Found a bug or have an idea? Open an [issue](https://github.com/Leandro-74/DownTube/issues) or send a pull request. Resolution and PO Token problems are the most sensitive area; please include the verbose `yt-dlp` output described in Troubleshooting.

## License

This project is licensed under the MIT license. See the [LICENSE](LICENSE) file for details.
