//! Startup updater for the tools embedded in the Windows payload (ffmpeg,
//! QuickJS-ng, bgutil-pot). On every run of an embedded build it checks the
//! upstream latest release tag (via the GitHub `/releases/latest` redirect,
//! avoiding API rate limits); if a newer release exists it downloads the
//! asset with a progress bar and replaces the file inside the active payload
//! directory before the UI starts. Network failures are ignored so the app
//! keeps working offline; `DOWNTUBE_SKIP_UPDATE_CHECK=1` disables the check.

use std::cmp::Ordering;
use std::fs;
use std::io::{self, IsTerminal, Read, Write};
use std::path::Path;
use std::time::Duration;

use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};

const CHECK_TIMEOUT: Duration = Duration::from_secs(4);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(120);

const QUICKJS_REPO: &str = "quickjs-ng/quickjs";
const BGUTIL_REPO: &str = "jim60105/bgutil-ytdlp-pot-provider-rs";
const FFMPEG_REPO: &str = "acoustid/ffmpeg-build";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Versions {
    ffmpeg: String,
    qjs: String,
    bgutil: String,
}

impl Default for Versions {
    fn default() -> Self {
        Versions {
            ffmpeg: env!("DOWNTUBE_EMBEDDED_FFMPEG_VERSION").to_string(),
            qjs: env!("DOWNTUBE_EMBEDDED_QJS_VERSION").to_string(),
            bgutil: env!("DOWNTUBE_EMBEDDED_BGUTIL_VERSION").to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Ffmpeg,
    Qjs,
    Bgutil,
}

impl Tool {
    fn name(self) -> &'static str {
        match self {
            Tool::Ffmpeg => "ffmpeg",
            Tool::Qjs => "qjs",
            Tool::Bgutil => "bgutil-pot",
        }
    }

    fn file_name(self) -> &'static str {
        match self {
            Tool::Ffmpeg if cfg!(windows) => "ffmpeg.exe",
            Tool::Ffmpeg => "ffmpeg",
            Tool::Qjs if cfg!(windows) => "qjs.exe",
            Tool::Qjs => "qjs",
            Tool::Bgutil if cfg!(windows) => "bgutil-pot.exe",
            Tool::Bgutil => "bgutil-pot",
        }
    }

    fn asset_url(self, tag: &str) -> String {
        match self {
            Tool::Ffmpeg => {
                let ffver = ffmpeg_asset_version(tag);
                let asset = if cfg!(windows) {
                    format!("ffmpeg-{ffver}-audio-encode-x86_64-w64-mingw32.tar.gz")
                } else {
                    format!("ffmpeg-{ffver}-audio-encode-x86_64-linux-gnu.tar.gz")
                };
                format!(
                    "https://github.com/{FFMPEG_REPO}/releases/download/{tag}/{asset}"
                )
            }
            Tool::Qjs => {
                let asset = if cfg!(windows) {
                    "qjs-windows-x86_64.exe"
                } else if cfg!(target_arch = "aarch64") {
                    "qjs-linux-aarch64"
                } else {
                    "qjs-linux-x86_64"
                };
                format!("https://github.com/{QUICKJS_REPO}/releases/download/{tag}/{asset}")
            }
            Tool::Bgutil => {
                let asset = if cfg!(windows) {
                    "bgutil-pot-windows-x86_64.exe"
                } else if cfg!(target_arch = "aarch64") {
                    "bgutil-pot-linux-aarch64"
                } else {
                    "bgutil-pot-linux-x86_64"
                };
                format!("https://github.com/{BGUTIL_REPO}/releases/download/{tag}/{asset}")
            }
        }
    }
}

fn load_versions(payload_dir: &Path) -> Versions {
    fs::read_to_string(payload_dir.join(".versions"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_versions(payload_dir: &Path, versions: &Versions) {
    if let Ok(text) = serde_json::to_string(versions) {
        let _ = fs::write(payload_dir.join(".versions"), text);
    }
}

/// Returns the latest release tag for `repo` by following the
/// `releases/latest` redirect (no GitHub API rate limit).
fn latest_tag(repo: &str) -> Option<String> {
    let url = format!("https://github.com/{repo}/releases/latest");
    let response = ureq::get(&url).timeout(CHECK_TIMEOUT).call().ok()?;
    let final_url = response.get_url().to_string();
    let tag = final_url.trim_end_matches('/').rsplit('/').next()?.to_string();
    if tag.is_empty() || tag == "latest" {
        None
    } else {
        Some(tag)
    }
}

fn version_parts(version: &str) -> Vec<u64> {
    version
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<u64>().ok())
        .collect()
}

fn is_newer(remote: &str, current: &str) -> bool {
    match version_parts(remote).cmp(&version_parts(current)) {
        Ordering::Greater => true,
        Ordering::Less => false,
        Ordering::Equal => remote.trim() != current.trim() && current.trim() == "0",
    }
}

/// `acoustid/ffmpeg-build` tags look like `v8.1.2-1`; the asset name uses
/// only the FFmpeg version (`8.1.2`).
fn ffmpeg_asset_version(tag: &str) -> &str {
    let version = tag.trim_start_matches(['v', 'V']);
    if let Some(idx) = version.rfind('-') {
        let suffix = &version[idx + 1..];
        if !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_digit()) {
            return &version[..idx];
        }
    }
    version
}

fn checked_latest(repo: &str) -> Option<String> {
    latest_tag(repo)
}

pub fn check_and_update(payload_dir: &Path) {
    if std::env::var_os("DOWNTUBE_SKIP_UPDATE_CHECK").is_some() {
        return;
    }
    let mut versions = load_versions(payload_dir);

    let qjs_check = std::thread::spawn(|| checked_latest(QUICKJS_REPO));
    let bgutil_check = std::thread::spawn(|| checked_latest(BGUTIL_REPO));
    let ffmpeg_check = std::thread::spawn(|| checked_latest(FFMPEG_REPO));
    let remote_qjs = qjs_check.join().ok().flatten();
    let remote_bgutil = bgutil_check.join().ok().flatten();
    let remote_ffmpeg = ffmpeg_check.join().ok().flatten();

    let mut updates: Vec<(Tool, String, String)> = Vec::new();
    if let Some(remote) = remote_ffmpeg {
        if is_newer(&remote, &versions.ffmpeg) {
            updates.push((Tool::Ffmpeg, versions.ffmpeg.clone(), remote));
        }
    }
    if let Some(remote) = remote_qjs {
        if is_newer(&remote, &versions.qjs) {
            updates.push((Tool::Qjs, versions.qjs.clone(), remote));
        }
    }
    if let Some(remote) = remote_bgutil {
        if is_newer(&remote, &versions.bgutil) {
            updates.push((Tool::Bgutil, versions.bgutil.clone(), remote));
        }
    }
    if updates.is_empty() {
        return;
    }

    let mut any_updated = false;
    for (tool, current, remote) in updates {
        println!(
            "Atualizando {} {} -> {}...",
            tool.name(),
            current,
            remote
        );
        let _ = io::stdout().flush();
        match update_tool(payload_dir, tool, &remote) {
            Ok(()) => {
                match tool {
                    Tool::Ffmpeg => versions.ffmpeg = remote,
                    Tool::Qjs => versions.qjs = remote,
                    Tool::Bgutil => versions.bgutil = remote,
                }
                save_versions(payload_dir, &versions);
                any_updated = true;
            }
            Err(e) => {
                eprintln!("[aviso] Falha ao atualizar {}: {e}", tool.name());
            }
        }
    }
    if any_updated {
        println!("Ferramentas atualizadas.");
    }
}

fn update_tool(payload_dir: &Path, tool: Tool, remote: &str) -> Result<(), String> {
    let url = tool.asset_url(remote);
    let data = download_with_progress(&url, tool.name())?;
    let target = payload_dir.join(tool.file_name());
    match tool {
        Tool::Ffmpeg => {
            let binary = extract_ffmpeg(&data, tool.file_name())?;
            replace_file(&target, &binary)
        }
        Tool::Qjs | Tool::Bgutil => replace_file(&target, &data),
    }
}

fn extract_ffmpeg(data: &[u8], wanted_name: &str) -> Result<Vec<u8>, String> {
    let decoder = GzDecoder::new(io::Cursor::new(data));
    let mut archive = tar::Archive::new(decoder);
    let entries = archive.entries().map_err(|e| e.to_string())?;
    for entry in entries {
        let mut entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path().map_err(|e| e.to_string())?.into_owned();
        let matches = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n == wanted_name)
            .unwrap_or(false);
        if matches {
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            return Ok(bytes);
        }
    }
    Err(format!("{wanted_name} não encontrado no arquivo do FFmpeg"))
}

fn replace_file(target: &Path, bytes: &[u8]) -> Result<(), String> {
    let file_name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "tool".to_string());
    let tmp = target.with_file_name(format!("{file_name}.download"));
    fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755));
    }
    let _ = fs::remove_file(target);
    fs::rename(&tmp, target).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })
}

fn download_with_progress(url: &str, label: &str) -> Result<Vec<u8>, String> {
    let response = ureq::get(url)
        .timeout(DOWNLOAD_TIMEOUT)
        .call()
        .map_err(|e| e.to_string())?;
    let total = response
        .header("Content-Length")
        .and_then(|s| s.parse::<u64>().ok());
    let mut reader = response.into_reader();
    let mut data = Vec::with_capacity(total.unwrap_or(0) as usize);
    let mut buf = [0u8; 64 * 1024];
    let tty = io::stdout().is_terminal();
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        data.extend_from_slice(&buf[..n]);
        if tty {
            draw_progress(label, data.len() as u64, total);
        }
    }
    if tty {
        draw_progress(label, data.len() as u64, total.or(Some(data.len() as u64)));
        println!();
    }
    Ok(data)
}

fn draw_progress(label: &str, done: u64, total: Option<u64>) {
    let mb = |v: u64| v as f64 / (1024.0 * 1024.0);
    let line = match total {
        Some(t) if t > 0 => {
            let pct = ((done.min(t) * 100) / t) as usize;
            let width = 24usize;
            let filled = (pct * width / 100).min(width);
            format!(
                "\rAtualizando {label}: [{}{}] {pct:>3}% ({:.1}/{:.1} MB)",
                "#".repeat(filled),
                "-".repeat(width - filled),
                mb(done),
                mb(t)
            )
        }
        _ => format!("\rAtualizando {label}: {:.1} MB", mb(done)),
    };
    print!("{line}");
    let _ = io::stdout().flush();
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn version_comparison_orders_release_tags() {
        assert!(is_newer("v0.18.0", "v0.17.0"));
        assert!(is_newer("v0.8.1", "v0.8.0"));
        assert!(is_newer("v8.1.2-1", "v8.1.2-0"));
        assert!(is_newer("v0.8.1", "0"));
        assert!(!is_newer("v0.18.0", "v0.18.0"));
        assert!(!is_newer("v0.17.0", "v0.18.0"));
    }

    #[test]
    fn ffmpeg_asset_version_strips_build_revision() {
        assert_eq!(ffmpeg_asset_version("v8.1.2-1"), "8.1.2");
        assert_eq!(ffmpeg_asset_version("v8.1.2-2"), "8.1.2");
        assert_eq!(ffmpeg_asset_version("v8.1.2"), "8.1.2");
    }

    #[test]
    fn asset_urls_point_to_expected_release_assets() {
        let ff = Tool::Ffmpeg.asset_url("v8.1.2-1");
        assert!(ff.contains("acoustid/ffmpeg-build/releases/download/v8.1.2-1/"));
        assert!(ff.contains("audio-encode"));
        let qjs = Tool::Qjs.asset_url("v0.18.0");
        assert!(qjs.contains("quickjs-ng/quickjs/releases/download/v0.18.0/"));
        assert!(qjs.contains("qjs-"));
        let bg = Tool::Bgutil.asset_url("v0.8.1");
        assert!(bg.contains("bgutil-ytdlp-pot-provider-rs/releases/download/v0.8.1/"));
    }

    #[test]
    fn embedded_versions_json_has_all_tools() {
        let v: Value = crate::payload::embedded_versions();
        assert!(v.get("ffmpeg").is_some());
        assert!(v.get("qjs").is_some());
        assert!(v.get("bgutil").is_some());
    }
}
