//! Embeds the Windows release payload (lightweight helpers + vendored yt-dlp
//! plugin) when `DOWNTUBE_PAYLOAD_DIR` is set. Each file is compressed with
//! zlib into `OUT_DIR`; at runtime `payload.rs` extracts them on first run.
//! Without the variable (development builds), empty placeholders are emitted
//! and helpers are resolved from the dev layout / system as before.
//!
//! Embedded tool versions are taken from `DOWNTUBE_<TOOL>_VERSION` env vars or
//! from `<tool>.version` files in the payload directory; they are stamped
//! into the executable so `update.rs` can check upstream for newer releases.

use std::env;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use flate2::write::ZlibEncoder;
use flate2::Compression;

struct PluginSpec {
    src_rel: &'static str,
    out_name: &'static str,
    env_name: &'static str,
}

const PLUGIN_FILES: &[PluginSpec] = &[
    PluginSpec {
        src_rel: "plugins/yt-dlp-plugins/bgutil-ytdlp-pot-provider/pyproject.toml",
        out_name: "plugin_pyproject.toml.z",
        env_name: "DOWNTUBE_EMBED_PLUGIN_PYPROJECT",
    },
    PluginSpec {
        src_rel: "plugins/yt-dlp-plugins/bgutil-ytdlp-pot-provider/yt_dlp_plugins/extractor/getpot_bgutil.py",
        out_name: "plugin_getpot_bgutil.py.z",
        env_name: "DOWNTUBE_EMBED_PLUGIN_GETPOT",
    },
    PluginSpec {
        src_rel: "plugins/yt-dlp-plugins/bgutil-ytdlp-pot-provider/yt_dlp_plugins/extractor/getpot_bgutil_cli.py",
        out_name: "plugin_getpot_bgutil_cli.py.z",
        env_name: "DOWNTUBE_EMBED_PLUGIN_CLI",
    },
    PluginSpec {
        src_rel: "plugins/yt-dlp-plugins/bgutil-ytdlp-pot-provider/yt_dlp_plugins/extractor/getpot_bgutil_http.py",
        out_name: "plugin_getpot_bgutil_http.py.z",
        env_name: "DOWNTUBE_EMBED_PLUGIN_HTTP",
    },
];

struct HelperSpec {
    file_stem: &'static str,
    out_env: &'static str,
    version_env: &'static str,
    version_file: &'static str,
    embedded_version_env: &'static str,
}

const HELPERS: &[HelperSpec] = &[
    HelperSpec {
        file_stem: "ffmpeg",
        out_env: "DOWNTUBE_EMBED_FFMPEG",
        version_env: "DOWNTUBE_FFMPEG_VERSION",
        version_file: "ffmpeg.version",
        embedded_version_env: "DOWNTUBE_EMBEDDED_FFMPEG_VERSION",
    },
    HelperSpec {
        file_stem: "qjs",
        out_env: "DOWNTUBE_EMBED_QJS",
        version_env: "DOWNTUBE_QJS_VERSION",
        version_file: "qjs.version",
        embedded_version_env: "DOWNTUBE_EMBEDDED_QJS_VERSION",
    },
    HelperSpec {
        file_stem: "bgutil-pot",
        out_env: "DOWNTUBE_EMBED_BGUTIL",
        version_env: "DOWNTUBE_BGUTIL_VERSION",
        version_file: "bgutil-pot.version",
        embedded_version_env: "DOWNTUBE_EMBEDDED_BGUTIL_VERSION",
    },
];

fn emit(name: &str, value: &str) {
    println!("cargo:rustc-env={name}={value}");
}

fn compress_file(src: &Path, dst: &Path) -> io::Result<()> {
    let input = File::open(src)?;
    let mut reader = BufReader::new(input);
    let output = File::create(dst)?;
    let mut writer = BufWriter::new(output);
    let mut encoder = ZlibEncoder::new(&mut writer, Compression::best());
    io::copy(&mut reader, &mut encoder)?;
    encoder.finish()?;
    writer.flush()?;
    Ok(())
}

fn main() {
    println!("cargo:rerun-if-env-changed=DOWNTUBE_PAYLOAD_DIR");
    for helper in HELPERS {
        println!("cargo:rerun-if-env-changed={}", helper.version_env);
    }
    println!("cargo:rerun-if-changed=build.rs");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR não definido"));
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| manifest_dir.clone());
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_else(|_| env::consts::OS.to_string());
    let ext = if target_os == "windows" { ".exe" } else { "" };

    let output_files: Vec<String> = HELPERS
        .iter()
        .map(|h| format!("{}{}.z", h.file_stem, ext))
        .chain(PLUGIN_FILES.iter().map(|p| p.out_name.to_string()))
        .collect();

    for helper in HELPERS {
        emit(helper.out_env, &format!("{}{}.z", helper.file_stem, ext));
    }
    for plugin in PLUGIN_FILES {
        emit(plugin.env_name, plugin.out_name);
    }

    let payload_var = env::var("DOWNTUBE_PAYLOAD_DIR").ok().filter(|v| !v.is_empty());
    let Some(payload_var) = payload_var else {
        emit("DOWNTUBE_PAYLOAD_EMBEDDED", "0");
        for helper in HELPERS {
            emit(helper.embedded_version_env, "0");
        }
        for out_name in &output_files {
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

    for helper in HELPERS {
        let src_name = format!("{}{}", helper.file_stem, ext);
        let src = payload_dir.join(&src_name);
        if !src.is_file() {
            panic!(
                "Helper ausente no payload embutido: {} (esperado em {})",
                src_name,
                src.display()
            );
        }
        println!("cargo:rerun-if-changed={}", src.display());
        let out_name = format!("{}{}.z", helper.file_stem, ext);
        compress_file(&src, &out_dir.join(&out_name))
            .unwrap_or_else(|e| panic!("falha ao comprimir {}: {e}", src.display()));

        let version_file = payload_dir.join(helper.version_file);
        let version = env::var(helper.version_env)
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or_else(|| {
                fs::read_to_string(&version_file)
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or_else(|| {
                panic!(
                    "versão ausente para {}: defina {} ou crie {}",
                    helper.file_stem,
                    helper.version_env,
                    version_file.display()
                )
            });
        if version_file.is_file() {
            println!("cargo:rerun-if-changed={}", version_file.display());
        }
        emit(helper.embedded_version_env, &version);
    }

    for plugin in PLUGIN_FILES {
        let src = manifest_dir.join(plugin.src_rel);
        if !src.is_file() {
            panic!("Plugin vendorizado ausente: {}", src.display());
        }
        println!("cargo:rerun-if-changed={}", src.display());
        compress_file(&src, &out_dir.join(plugin.out_name))
            .unwrap_or_else(|e| panic!("falha ao comprimir {}: {e}", src.display()));
    }

    emit("DOWNTUBE_PAYLOAD_EMBEDDED", "1");
}
