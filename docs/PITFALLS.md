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

## Embedded payload needs `DOWNTUBE_PAYLOAD_DIR` at build time

`build.rs` only embeds the Windows helpers and vendored plugin when
`DOWNTUBE_PAYLOAD_DIR` points to a directory containing `ffmpeg.exe`,
`ffprobe.exe`, `bgutil-pot.exe`, and `deno.exe`; without it, placeholder
files are embedded and the binary resolves helpers from the dev layout or
system. The CI release step must set the variable (absolute path). A
missing helper fails the build with a clear message instead of producing a
half-working `.exe`. The plugin files always come from
`rust/plugins/yt-dlp-plugins/` and are embedded alongside the helpers.

## The extracted payload directory is keyed by the crate version

`payload.rs` extracts the embedded files to `<cache>/payload-<version>`
using `CARGO_PKG_VERSION` and a `.ready` marker. When cutting a release,
bump `rust/Cargo.toml` version together with `PKGBUILD` `pkgver` and the
`CHANGELOG.md` section; otherwise an older payload directory can be reused
after updating the executable.

## Orphaned bgutil-pot can hold port 4416

The wrapper normally terminates the server through its `BgutilGuard`
(SIGTERM on Unix, kill on Windows, 3 s grace). If the app is killed hard
(for example `SIGKILL` or power loss), the server can survive and occupy
`127.0.0.1:4416`. A later run reuses a responding `/ping` server instead of
spawning a second copy, but check the port if startup behavior looks odd.

## Arch builds are not reproducible yet

`PKGBUILD` uses `SKIP` checksums for the bgutil-pot binary and builds with
Cargo fetching crates from crates.io. The vendored plugin is now copied from
`rust/plugins/yt-dlp-plugins/` instead of downloaded from
`releases/latest`, removing that moving target. Pin the helper version
checksum and consider vendoring Cargo dependencies for fully reproducible
Arch builds.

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
