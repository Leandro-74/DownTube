# Pitfalls

Curated lessons and gotchas. Add entries when a surprise costs time; keep
each entry short and actionable.

## `--plugin-dirs` takes the parent directory

yt-dlp iterates the children of each `--plugin-dirs` path, so the wrapper
passes the parent of `bgutil-ytdlp-pot-provider`, not the provider folder
itself. Passing the provider folder directly silently disables PO Tokens and
caps resolutions at about 360p.

## Piped yt-dlp output on Windows is cp1252

When the wrapper pipes yt-dlp stdout on Windows, non-ASCII titles arrive
as cp1252 bytes, which are invalid UTF-8. Read child output as raw bytes
(`read_until(b'\n')`) and decode lossily (`from_utf8_lossy`); never break
the read loop on a decode error. Closing the pipe makes yt-dlp fail with
`[Errno 22] Invalid argument` and exit code 120 (issue #10).

## Lightweight FFmpeg is tailored to DownTube's flows

Windows embeds only `ffmpeg.exe` from acoustid/ffmpeg-build's `audio-encode`
variant. It supports MP3 extraction (`libmp3lame`), MP4 stream-copy merging
(`mov`/`matroska` demuxers, `mp4`/`mov`/`mp3` muxers, audio decoders for
AAC/Opus/Vorbis/MP3) and omits video decoders, `mov_text`, and `ffprobe`.
yt-dlp falls back to `ffmpeg -i` when ffprobe is absent and DownTube's music
and video flows were verified without it. If a future feature needs
re-encoding, subtitles, or ffprobe-only metadata extraction, revisit the
FFmpeg build variant and re-test.

## QuickJS replaces Deno explicitly via `--js-runtimes`

yt-dlp only enables QuickJS with `--js-runtimes quickjs:<path>` (Deno is the
default runtime, not QuickJS). The binary must be named `qjs.exe` / `qjs`
(or the full path passed explicitly, which the wrapper does). Pinned
QuickJS-ng releases are ~1.9 MB vs ~101 MB for Deno.

## Embedded payload needs `DOWNTUBE_PAYLOAD_DIR` at build time

`build.rs` only embeds the Windows helpers and vendored plugin when
`DOWNTUBE_PAYLOAD_DIR` points to a directory containing `ffmpeg.exe`,
`qjs.exe`, and `bgutil-pot.exe`, plus `ffmpeg.version`, `qjs.version`, and
`bgutil-pot.version` (or the matching `DOWNTUBE_*_VERSION` env vars).
Without it, placeholder files are embedded and the binary resolves helpers
from the dev layout or system. The build fails fast when a helper or version
is missing. The plugin files always come from `rust/plugins/yt-dlp-plugins/`
and are embedded alongside the helpers.

## Tool auto-update uses `.versions` inside the payload dir

The embedded binary stamps tool tags at build time into `.versions` under
`<cache>/payload-<version>`; startup checks upstream `releases/latest`
redirects and overwrites outdated tool files in that directory. A new app
version extracts a new payload dir (keyed by `CARGO_PKG_VERSION`), so the
release version bump resets updates to the newly embedded tools. To test the
updater, compile with older versions (env overrides or workflow_dispatch
pinned tags) and run with an isolated profile; `DOWNTUBE_SKIP_UPDATE_CHECK=1`
skips the network check for deterministic smoke tests. Network failures are
ignored on purpose so offline startup still works. Older upstream tags can
only be selected if they carry the current asset names/variants: acoustid
`v8.0-1` has no `audio-encode` asset, so testing an older FFmpeg stamp uses
the `DOWNTUBE_FFMPEG_VERSION` env override instead of an old download tag.

## `ext=mp4` does not mean H.264

YouTube serves VP9 (for example format 616, "Premium", m3u8) and AV1
(`av01`, 39x) inside MP4, not only H.264 (`avc1`). A selector such as
`bestvideo[height=1080][ext=mp4]` picks the highest-bitrate MP4, which can
be VP9; the default Windows player then plays only the audio when the VP9
extension is not installed (issue #13). The video selector filters on
`vcodec^=avc1` first. The bundled lightweight FFmpeg has no video decoders,
so re-encoding is not an option; inspect codecs with `yt-dlp -F`.

## Failed downloads are cleaned by folder snapshot, not by parsing paths

yt-dlp keeps the downloaded source stream when post-processing fails (for
example `.webm` when ffmpeg is missing), plus `.part` files on cancel and
`.fNNN.*` streams when a merge fails (issue #12). Paths in yt-dlp output are
unreliable (cp1252 piped output on Windows, inherited terminal in box mode),
so `cleanup.rs` snapshots the destination folder (and its direct
subfolders) before each run and, on failure, deletes only new files that
look like intermediates. Keep the extension allow-list conservative: files
that existed before the run, and finished MP3/MP4 files, must never be
removed.

## Orphaned bgutil-pot can hold port 4416

The wrapper normally terminates the server through its `BgutilGuard`
(SIGTERM on Unix, kill on Windows, 3 s grace). If the app is killed hard
(for example `SIGKILL` or power loss), the server can survive and occupy
`127.0.0.1:4416`. A later run reuses a responding `/ping` server instead of
spawning a second copy, but check the port if startup behavior looks odd.
A stale server also locks `bgutil-pot.exe` on Windows, so a tool update for
bgutil fails with a warning until the server is gone.

## makepkg LTO breaks the Rust link

Arch's default `/etc/makepkg.conf` enables the `lto` option, which adds
`-flto=auto` to `CFLAGS`. The `ring` crate (TLS for `ureq`) compiles C with
those flags, producing GCC LTO bytecode that the Rust link step cannot
resolve (`undefined symbol: ring_core_..._*`). Plain `cargo build` works,
so the failure only shows under `makepkg`. Keep `options=('!lto')` in the
`PKGBUILD` (issue #14).

## Arch builds are not reproducible yet

`PKGBUILD` uses `SKIP` checksums for the bgutil-pot binary and builds with
Cargo fetching crates from crates.io. The vendored plugin is copied from
`rust/plugins/yt-dlp-plugins/` instead of downloaded from
`releases/latest`. Arch now depends on `quickjs-ng` (`/usr/bin/qjs`), not
`deno`. Pin the helper checksum and consider vendoring Cargo dependencies
for fully reproducible Arch builds.

## Cache locations are deliberate

`~/.downtube` on Windows avoids Microsoft Store/Python redirection (kept for
existing users) and XDG cache is used on Linux. The extracted payload also
lives there (`payload-<version>`). Do not normalize these paths without a
migration path.

## Line endings can break scripts and generated files

The repository stores LF, but a Windows checkout with `core.autocrlf=true`
converts files to CRLF in the working tree. `.gitattributes` pins LF (and
CRLF only for `.bat`/`.cmd`/`.ps1`); do not renormalize existing files when
touching it.

## Video downloads pay for two yt-dlp processes

Choosing a resolution first runs `yt-dlp -J` for metadata and then a second
yt-dlp process to download. That is inherent to the choose-then-download UX
when calling the external binary. Resolving it needs a different yt-dlp
invocation strategy, not a wrapper change.

## Reference folder removed from the working tree

`src/downtube/EXEMPLO/` held an unrelated Bluetooth TUI from another
project. It was kept only as visual reference for the menu box; it was
never DownTube code and never imported. Decision on 2026-12-11: deleted
locally and not uploaded to GitHub. Any reference material from other
projects must not be committed.
