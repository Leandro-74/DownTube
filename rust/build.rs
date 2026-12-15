//! Embeds the Windows release payload (helpers + vendored yt-dlp plugin) when
//! `DOWNTUBE_PAYLOAD_DIR` is set. Each file is compressed with zlib into
//! `OUT_DIR`; at runtime `payload.rs` extracts them on first run. Without the
//! variable (development builds), empty placeholders are emitted and helpers
//! are resolved from the dev layout / system as before.

use std::env;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use flate2::write::ZlibEncoder;
use flate2::Compression;

const PLUGIN_FILES: &[(&str, &str, &str)] = &[
    (
        "plugins/yt-dlp-plugins/bgutil-ytdlp-pot-provider/pyproject.toml",
        "plugin_pyproject.toml.z",
        "DOWNTUBE_EMBED_PLUGIN_PYPROJECT",
    ),
    (
        "plugins/yt-dlp-plugins/bgutil-ytdlp-pot-provider/yt_dlp_plugins/extractor/getpot_bgutil.py",
        "plugin_getpot_bgutil.py.z",
        "DOWNTUBE_EMBED_PLUGIN_GETPOT",
    ),
    (
        "plugins/yt-dlp-plugins/bgutil-ytdlp-pot-provider/yt_dlp_plugins/extractor/getpot_bgutil_cli.py",
        "plugin_getpot_bgutil_cli.py.z",
        "DOWNTUBE_EMBED_PLUGIN_CLI",
    ),
    (
        "plugins/yt-dlp-plugins/bgutil-ytdlp-pot-provider/yt_dlp_plugins/extractor/getpot_bgutil_http.py",
        "plugin_getpot_bgutil_http.py.z",
        "DOWNTUBE_EMBED_PLUGIN_HTTP",
    ),
];

fn emit(name: &str, value: &str) {
    println!("cargo:rustc-env={name}={value}");
}

fn compress_file(src: &Path, dst: &Path) -> io::Result<()> {
    let input = File::open(src)?;
    let mut reader = BufReader::new(input);
    let output = File::create(dst)?;
    let mut writer = BufWriter::new(output);
    let mut encoder = ZlibEncoder::new(&mut writer, Compression::new(6));
    io::copy(&mut reader, &mut encoder)?;
    encoder.finish()?;
    writer.flush()?;
    Ok(())
}

fn main() {
    println!("cargo:rerun-if-env-changed=DOWNTUBE_PAYLOAD_DIR");
    println!("cargo:rerun-if-changed=build.rs");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR não definido"));
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| manifest_dir.clone());
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_else(|_| env::consts::OS.to_string());
    let ext = if target_os == "windows" { ".exe" } else { "" };

    let helper_specs = [
        (
            format!("ffmpeg{ext}"),
            format!("ffmpeg{ext}.z"),
            "DOWNTUBE_EMBED_FFMPEG",
        ),
        (
            format!("ffprobe{ext}"),
            format!("ffprobe{ext}.z"),
            "DOWNTUBE_EMBED_FFPROBE",
        ),
        (
            format!("bgutil-pot{ext}"),
            format!("bgutil-pot{ext}.z"),
            "DOWNTUBE_EMBED_BGUTIL",
        ),
        (
            format!("deno{ext}"),
            format!("deno{ext}.z"),
            "DOWNTUBE_EMBED_DENO",
        ),
    ];

    for (_, out_name, env_name) in &helper_specs {
        emit(env_name, out_name);
    }
    for (_, out_name, env_name) in PLUGIN_FILES {
        emit(env_name, out_name);
    }

    let payload_var = env::var("DOWNTUBE_PAYLOAD_DIR").ok().filter(|v| !v.is_empty());
    let Some(payload_var) = payload_var else {
        emit("DOWNTUBE_PAYLOAD_EMBEDDED", "0");
        for (_, out_name, _) in &helper_specs {
            fs::write(out_dir.join(out_name), b"").expect("não foi possível criar placeholder");
        }
        for (_, out_name, _) in PLUGIN_FILES {
            fs::write(out_dir.join(out_name), b"").expect("não foi possível criar placeholder");
        }
        return;
    };

    let payload_dir = {
        let p = PathBuf::from(&payload_var);
        if p.is_absolute() {
            p
        } else {
            repo_root.join(p)
        }
    };
    if !payload_dir.is_dir() {
        panic!(
            "DOWNTUBE_PAYLOAD_DIR aponta para um diretório inexistente: {}",
            payload_dir.display()
        );
    }

    for (src_name, out_name, _) in &helper_specs {
        let src = payload_dir.join(src_name);
        if !src.is_file() {
            panic!(
                "Helper ausente no payload embutido: {} (esperado em {})",
                src_name,
                src.display()
            );
        }
        println!("cargo:rerun-if-changed={}", src.display());
        compress_file(&src, &out_dir.join(out_name))
            .unwrap_or_else(|e| panic!("falha ao comprimir {}: {e}", src.display()));
    }

    for (src_rel, out_name, _) in PLUGIN_FILES {
        let src = manifest_dir.join(src_rel);
        if !src.is_file() {
            panic!("Plugin vendorizado ausente: {}", src.display());
        }
        println!("cargo:rerun-if-changed={}", src.display());
        compress_file(&src, &out_dir.join(out_name))
            .unwrap_or_else(|e| panic!("falha ao comprimir {}: {e}", src.display()));
    }

    emit("DOWNTUBE_PAYLOAD_EMBEDDED", "1");
}
