# Pitfalls

Curated lessons and gotchas. Add entries when a surprise costs time; keep
each entry short and actionable.

## Import-time side effects run before the UTF-8 fix

`config.py` downloads yt-dlp and starts the bgutil-pot server at import time
(`config.py:147-148` in v1.1.1), while stdout is only reconfigured to UTF-8
later in `cli.main()`. Configuration messages therefore print under the
locale encoding. Any startup refactor must configure output first, or make
initialization lazy (tracked in issue #3).

## Fixed sleeps instead of readiness checks

Startup sleeps 0.5 s for bgutil-pot and 0.25 s (+ 0.15 s) for the Windows
console title lookup. These are guesses: too short on a slow machine, wasted
time on a fast one. Prefer polling the bgutil `/ping` endpoint and waiting on
the actual window operation (tracked in issue #3).

## The daily update stamp is touched even on failure

`garantir_ytdlp()` recreates the stamp file after `-U` regardless of the
result, so a failed update is not retried until the next day. Only touch the
stamp after success (tracked in issue #3).

## Orphaned bgutil-pot can hold port 4416

The server is cleaned up via `atexit` plus `terminate()`/`kill()`. If the
wrapper is killed hard (for example `SIGKILL` or power loss), the server can
survive and occupy `127.0.0.1:4416`. A later run then talks to the stale
server or fails to bind. Check for a responding `/ping` before spawning, and
never spawn a second copy blindly.

## Piped yt-dlp output on Windows is cp1252

When the wrapper pipes yt-dlp stdout on Windows, non-ASCII titles arrive
as cp1252 bytes, which are invalid UTF-8. Read child output as raw bytes
(`read_until(b'\n')`) and decode lossily (`from_utf8_lossy`); never break
the read loop on a decode error. Closing the pipe makes yt-dlp fail with
`[Errno 22] Invalid argument` and exit code 120 (issue #10).

## `--plugin-dirs` takes the parent directory

yt-dlp iterates the children of each `--plugin-dirs` path, so the wrapper
passes the parent of `bgutil-ytdlp-pot-provider`, not the provider folder
itself. Passing the provider folder directly silently disables PO Tokens and
caps resolutions at about 360p.

## The PyInstaller spec and CI can drift

`downtube.spec` exists only locally (it is git-ignored) and is not used by
the GitHub Actions workflow, which rebuilds the same options via CLI flags.
The spec enables UPX; the workflow command does not. Treat the workflow as
the source of truth, or start tracking the spec and using it in CI — do not
maintain both silently.

## Arch builds are not reproducible yet

`PKGBUILD` uses `sha256sums` of `SKIP` and downloads the plugin from
`releases/latest`. It also declares `unzip` in `makedepends` while the
`package()` step runs `bsdtar`. Pin versions, fill in checksums, and align
the declared tools with the commands actually used.

## Line endings can break the Arch launcher

The repository stores LF, but a Windows checkout with `core.autocrlf=true`
converts files to CRLF in the working tree. A CRLF launcher breaks its
`#!/usr/bin/env bash` shebang. `.gitattributes` now pins LF (and CRLF only
for `.bat`/`.cmd`/`.ps1`); do not renormalize existing files when touching
it.

## Video downloads pay for two yt-dlp processes

Choosing a resolution first runs `yt-dlp -J` for metadata and then a second
yt-dlp process to download. That is inherent to the choose-then-download UX
when calling the external binary; a Rust wrapper calling the same binary
keeps the same cost. Resolving it needs a different yt-dlp invocation
strategy, not a language change.

## Reference folder removed from the working tree

`src/downtube/EXEMPLO/` held an unrelated Bluetooth TUI from another
project. It was kept only as visual reference for adapting the menu box into
a fuller TUI one day; it was never DownTube code and never imported.
Decision on 2026-12-11: the maintainer asked for it to be deleted locally
and not uploaded to GitHub. Deleting an untracked folder produces no git
change, so this entry is the record. Any future TUI work is tracked as its
own issue; do not commit reference material from other projects.
