<h1 align="center">DownTube</h1>

<p align="center">
  A simple, fast command-line tool to download music, videos, and playlists from YouTube, for Windows and Arch Linux.
</p>

<p align="center">
  <a href="https://github.com/Leandro-74/DownTube">English</a> | <a href="README.pt-BR.md">Português</a>
</p>

## About

DownTube is an interactive terminal menu built on top of the official `yt-dlp` binary. It downloads the binary on the first run and keeps it updated daily, so a new DownTube release is never required to fix extractors. A local PO Token provider runs in the background and unlocks resolutions above 360p, up to 1080p and higher.

## Features

- Download music as MP3 at 192 kbps.
- Download videos at a chosen resolution, from 144p up to 1080p and higher.
- Download entire playlists organized into numbered folders.
- Resolve the YouTube PO Token requirement automatically with a local background server.
- Keep `yt-dlp` updated automatically, once per day.
- Detect the user's music and video folders automatically, in English or Brazilian Portuguese.

## Requirements

- Windows: no installation is required. The first run needs an internet connection.
- Arch Linux: `git` and the usual build tools to run `makepkg`. The package installs `ffmpeg`, `deno`, and the PO Token provider; `yt-dlp` is downloaded on the first run.
- Development: Python 3.12 or higher. There are no Python dependencies. The first run needs an internet connection to download `yt-dlp`.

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
2. Run the executable. The first run downloads `yt-dlp` and needs an internet connection.
3. The executable already bundles `ffmpeg`, `bgutil-pot`, and the PO Token plugin. Nothing else is required.

## Usage

On Arch Linux, run:

```bash
downtube
```

On Windows, run `downtube.exe`. In development, run `python3 main.py` from the `src/downtube/` folder. A numbered menu opens with four options: music, playlist, video, and exit. Paste a link to start a download.

### First run

1. DownTube downloads the official `yt-dlp` binary (about 22.5 MB) into its cache folder.
2. It starts the local PO Token server in the background. No action is required.
3. From then on, `yt-dlp` checks for updates once a day, automatically.

Settings are not stored in a configuration file. Downloads go to your music and video folders, or to the folders named by the `DOWNTUBE_MUSIC_DIR` and `DOWNTUBE_VIDEO_DIR` environment variables. The cache folder is `~/.downtube/` on Windows and `$XDG_CACHE_HOME/downtube/` (or `~/.cache/downtube/`) on Linux.

### Options

DownTube has no command-line flags. The menu options are:

- **1 — Music**: download the audio of a link as MP3.
- **2 — Playlist**: download every item of a playlist into a numbered folder.
- **3 — Video**: list the available resolutions of a link and download at the chosen one.
- **0 — Exit**: close the application.

## Project structure

```
DownTube/
├── downtube                 # Arch Linux launcher script
├── PKGBUILD                 # Arch package definition
├── src/downtube/
│   ├── main.py              # entry point
│   ├── cli.py               # main loop and download actions
│   ├── menu.py              # terminal menu rendering
│   ├── console.py           # Windows console window adjustment
│   ├── config.py            # binary discovery, updates, yt-dlp arguments
│   └── yt-dlp-plugins/      # vendored PO Token plugin for yt-dlp
├── rust/                    # Rust wrapper (merged pilot, issue #2; TUI, issue #5)
│   ├── Cargo.toml           # wrapper crate definition
│   ├── PILOT.md             # pilot/TUI scope and measured results
│   └── src/                 # config, menu, cli, and tui modules
└── docs/                    # architecture, status, and pitfalls
```

## How it works

The wrapper only builds `yt-dlp` arguments and runs the binary, inheriting the terminal so download progress is shown live. For videos, it first asks `yt-dlp` for metadata (`-J`) to list the available heights. YouTube requires a PO Token for resolutions above 360p; DownTube starts the Rust `bgutil-pot` server locally on port 4416 and passes the vendored Python plugin to `yt-dlp` with `--plugin-dirs`. `yt-dlp` also uses `deno` to solve YouTube JavaScript challenges and `ffmpeg` to mux or extract audio. See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for details.

## Troubleshooting

- **Downloads are capped at 360p**: the PO Token server is not running or the plugin was not loaded. Check that `bgutil-pot` is present next to the application, then run `yt-dlp -v` on a link and search the output for `pot` to see which provider was selected.
- **Windows blocks the executable**: the binary is unsigned. Click **More information** and then **Run anyway**.
- **A download fails with HTTP 403**: update the application. Older builds pointed `--plugin-dirs` at the wrong folder and the PO Token never loaded.

## Contributing

Found a bug or have an idea? Open an [issue](https://github.com/Leandro-74/DownTube/issues) or send a pull request. Resolution and PO Token problems are the most sensitive area; please include the verbose `yt-dlp` output described in Troubleshooting.

## License

This project is licensed under the MIT license. See the [LICENSE](LICENSE) file for details.
