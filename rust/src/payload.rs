//! Runtime extraction of the embedded Windows payload. When the binary was
//! built with `DOWNTUBE_PAYLOAD_DIR`, the helpers (ffmpeg, ffprobe,
//! bgutil-pot, deno) and the vendored PO Token plugin are stored compressed
//! in the executable and unpacked once per version under
//! `<cache>/payload-<version>`.

use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use flate2::read::ZlibDecoder;

struct EmbeddedFile {
    rel_path: &'static str,
    data: &'static [u8],
}

const FFMPEG_NAME: &str = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
const FFPROBE_NAME: &str = if cfg!(windows) { "ffprobe.exe" } else { "ffprobe" };
const BGUTIL_NAME: &str = if cfg!(windows) { "bgutil-pot.exe" } else { "bgutil-pot" };
const DENO_NAME: &str = if cfg!(windows) { "deno.exe" } else { "deno" };

const FFMPEG_Z: &[u8] = include_bytes!(concat!(
    env!("OUT_DIR"),
    "/",
    env!("DOWNTUBE_EMBED_FFMPEG")
));
const FFPROBE_Z: &[u8] = include_bytes!(concat!(
    env!("OUT_DIR"),
    "/",
    env!("DOWNTUBE_EMBED_FFPROBE")
));
const BGUTIL_Z: &[u8] = include_bytes!(concat!(
    env!("OUT_DIR"),
    "/",
    env!("DOWNTUBE_EMBED_BGUTIL")
));
const DENO_Z: &[u8] = include_bytes!(concat!(
    env!("OUT_DIR"),
    "/",
    env!("DOWNTUBE_EMBED_DENO")
));
const PLUGIN_PYPROJECT_Z: &[u8] = include_bytes!(concat!(
    env!("OUT_DIR"),
    "/",
    env!("DOWNTUBE_EMBED_PLUGIN_PYPROJECT")
));
const PLUGIN_GETPOT_Z: &[u8] = include_bytes!(concat!(
    env!("OUT_DIR"),
    "/",
    env!("DOWNTUBE_EMBED_PLUGIN_GETPOT")
));
const PLUGIN_CLI_Z: &[u8] = include_bytes!(concat!(
    env!("OUT_DIR"),
    "/",
    env!("DOWNTUBE_EMBED_PLUGIN_CLI")
));
const PLUGIN_HTTP_Z: &[u8] = include_bytes!(concat!(
    env!("OUT_DIR"),
    "/",
    env!("DOWNTUBE_EMBED_PLUGIN_HTTP")
));

const FILES: &[EmbeddedFile] = &[
    EmbeddedFile {
        rel_path: FFMPEG_NAME,
        data: FFMPEG_Z,
    },
    EmbeddedFile {
        rel_path: FFPROBE_NAME,
        data: FFPROBE_Z,
    },
    EmbeddedFile {
        rel_path: BGUTIL_NAME,
        data: BGUTIL_Z,
    },
    EmbeddedFile {
        rel_path: DENO_NAME,
        data: DENO_Z,
    },
    EmbeddedFile {
        rel_path: "yt-dlp-plugins/bgutil-ytdlp-pot-provider/pyproject.toml",
        data: PLUGIN_PYPROJECT_Z,
    },
    EmbeddedFile {
        rel_path: "yt-dlp-plugins/bgutil-ytdlp-pot-provider/yt_dlp_plugins/extractor/getpot_bgutil.py",
        data: PLUGIN_GETPOT_Z,
    },
    EmbeddedFile {
        rel_path: "yt-dlp-plugins/bgutil-ytdlp-pot-provider/yt_dlp_plugins/extractor/getpot_bgutil_cli.py",
        data: PLUGIN_CLI_Z,
    },
    EmbeddedFile {
        rel_path: "yt-dlp-plugins/bgutil-ytdlp-pot-provider/yt_dlp_plugins/extractor/getpot_bgutil_http.py",
        data: PLUGIN_HTTP_Z,
    },
];

fn embedded_enabled() -> bool {
    env!("DOWNTUBE_PAYLOAD_EMBEDDED") == "1"
}

/// Extracts the embedded payload into `<cache>/payload-<version>` when this
/// binary carries one. Returns the directory to use as binary/plugin root,
/// or `None` for development builds without an embedded payload.
pub fn extract_if_needed(cache_dir: &Path) -> Option<PathBuf> {
    if !embedded_enabled() {
        return None;
    }
    let target = cache_dir.join(format!("payload-{}", env!("CARGO_PKG_VERSION")));
    if target.join(".ready").is_file() {
        return Some(target);
    }
    match extract_all(&target, FILES) {
        Ok(()) => {
            cleanup_old_payloads(cache_dir, &target);
            Some(target)
        }
        Err(e) => {
            eprintln!("[aviso] Falha ao extrair helpers embutidos: {e}");
            None
        }
    }
}

fn extract_all(target: &Path, files: &[EmbeddedFile]) -> io::Result<()> {
    fs::create_dir_all(target)?;
    for file in files {
        extract_one(target, file.rel_path, file.data)?;
    }
    fs::write(target.join(".ready"), env!("CARGO_PKG_VERSION"))?;
    Ok(())
}

fn extract_one(target: &Path, rel_path: &str, data: &[u8]) -> io::Result<()> {
    let dest = target.join(rel_path);
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let file_name = dest
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "payload".to_string());
    let tmp = dest.with_file_name(format!("{file_name}.tmp"));

    let mut reader = BufReader::new(ZlibDecoder::new(data));
    let mut writer = BufWriter::new(File::create(&tmp)?);
    io::copy(&mut reader, &mut writer)?;
    writer.flush()?;
    drop(writer);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if rel_path.ends_with(".py") || rel_path.ends_with(".toml") {
            0o644
        } else {
            0o755
        };
        fs::set_permissions(&tmp, fs::Permissions::from_mode(mode))?;
    }

    let _ = fs::remove_file(&dest);
    fs::rename(&tmp, &dest)?;
    Ok(())
}

fn cleanup_old_payloads(cache_dir: &Path, current: &Path) {
    if let Ok(entries) = fs::read_dir(cache_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if path != current && name.starts_with("payload-") && path.is_dir() {
                let _ = fs::remove_dir_all(path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::ZlibEncoder;
    use flate2::Compression;

    #[test]
    fn extract_one_decompresses_and_writes_nested_file() {
        let dir = std::env::temp_dir().join(format!("downtube-payload-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(b"hello payload").unwrap();
        let data = encoder.finish().unwrap();
        extract_one(&dir, "nested/file.txt", &data).unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("nested/file.txt")).unwrap(),
            "hello payload"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
