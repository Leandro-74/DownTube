//! Configuration and runtime helpers for the Rust implementation.
//!
//! Startup is lazy: yt-dlp download/update and the bgutil-pot server only
//! happen on the first download-related action. The daily update stamp is
//! only touched after a successful `-U` run, and bgutil readiness is polled
//! on its `/ping` endpoint (an already-responding server is reused).
//! Release builds on Windows embed the lightweight helpers (ffmpeg, QuickJS,
//! bgutil-pot) and PO Token plugin (see `payload.rs`); development and Arch
//! Linux builds resolve them from the dev layout or `/usr/bin`.

use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

pub const BGUTIL_PORT: u16 = 4416;
const UPDATE_INTERVAL_SECS: u64 = 24 * 60 * 60;
const UPDATE_TIMEOUT: Duration = Duration::from_secs(120);
const BGUTIL_READY_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone)]
pub struct Config {
    pub ffmpeg_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub ytdlp: PathBuf,
    pub stamp: PathBuf,
    pub music_dir: PathBuf,
    pub video_dir: PathBuf,
    /// Suppress console prints while the TUI owns the terminal.
    pub quiet: bool,
}

impl Config {
    pub fn new() -> Self {
        let cache_dir = cache_dir();
        let _ = fs::create_dir_all(&cache_dir);
        let ffmpeg_dir = resolve_ffmpeg_dir(&cache_dir);
        prepend_to_path(&ffmpeg_dir);
        let music_dir = resolve_folder("DOWNTUBE_MUSIC_DIR", &["Músicas", "Music"], &home_dir());
        let video_dir = resolve_folder("DOWNTUBE_VIDEO_DIR", &["Vídeos", "Videos"], &home_dir());
        Config {
            ffmpeg_dir,
            ytdlp: cache_dir.join(ytdlp_name()),
            stamp: cache_dir.join("ytdlp-atualizado"),
            cache_dir,
            music_dir,
            video_dir,
            quiet: false,
        }
    }

    pub fn bgutil_binary(&self) -> PathBuf {
        let name = if cfg!(windows) { "bgutil-pot.exe" } else { "bgutil-pot" };
        self.ffmpeg_dir.join(name)
    }

    pub fn qjs_binary(&self) -> PathBuf {
        let name = if cfg!(windows) { "qjs.exe" } else { "qjs" };
        self.ffmpeg_dir.join(name)
    }

    pub fn plugin_path(&self) -> PathBuf {
        let system_plugin =
            Path::new("/usr/share/downtube/yt-dlp-plugins/bgutil-ytdlp-pot-provider");
        if system_plugin.is_dir() {
            return system_plugin.to_path_buf();
        }
        let local_plugin = self
            .ffmpeg_dir
            .join("yt-dlp-plugins")
            .join("bgutil-ytdlp-pot-provider");
        if local_plugin.is_dir() {
            return local_plugin;
        }
        dev_plugin_path().unwrap_or(local_plugin)
    }

    fn args_base(&self) -> Vec<String> {
        let mut args = vec![
            "--ffmpeg-location".to_string(),
            self.ffmpeg_dir.to_string_lossy().into_owned(),
            "--remote-components".to_string(),
            "ejs:github".to_string(),
        ];
        let qjs = self.qjs_binary();
        if qjs.is_file() {
            args.push("--js-runtimes".to_string());
            args.push(format!("quickjs:{}", qjs.to_string_lossy()));
        }
        // yt-dlp iterates the children of --plugin-dirs; the child must
        // contain yt_dlp_plugins, so the parent directory is passed.
        if let Some(plugin) = self.plugin_path().parent() {
            if plugin.is_dir() {
                args.push("--plugin-dirs".to_string());
                args.push(plugin.to_string_lossy().into_owned());
            }
        }
        args
    }

    pub fn args_music(&self) -> Vec<String> {
        let mut args = self.args_base();
        args.extend(
            ["-x", "--audio-format", "mp3", "--audio-quality", "192"]
                .into_iter()
                .map(str::to_string),
        );
        args.push("-o".to_string());
        args.push(
            self.music_dir
                .join("%(title)s.%(ext)s")
                .to_string_lossy()
                .into_owned(),
        );
        args
    }

    pub fn args_playlist(&self) -> Vec<String> {
        let mut args = self.args_base();
        args.extend(
            [
                "-x",
                "--audio-format",
                "mp3",
                "--audio-quality",
                "192",
                "--ignore-errors",
            ]
            .into_iter()
            .map(str::to_string),
        );
        args.push("-o".to_string());
        args.push(
            self.music_dir
                .join("%(playlist_title)s")
                .join("%(playlist_index)02d - %(title)s.%(ext)s")
                .to_string_lossy()
                .into_owned(),
        );
        args
    }

    pub fn args_metadata(&self) -> Vec<String> {
        let mut args = self.args_base();
        args.extend(
            ["-J", "--skip-download", "--no-playlist"]
                .into_iter()
                .map(str::to_string),
        );
        args
    }

    pub fn args_video(&self, height: i64) -> Vec<String> {
        let mut args = self.args_base();
        args.push("-f".to_string());
        // H.264 (avc1) first: YouTube also serves VP9 and AV1 inside MP4, so
        // `ext=mp4` alone can pick a codec the default Windows player cannot
        // decode (audio-only playback, issue #13). Heights without H.264
        // (above 1080p) fall back to the other codecs.
        args.push(format!(
            "bestvideo[height={height}][vcodec^=avc1]+bestaudio[ext=m4a]/bestvideo[height={height}][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height={height}]+bestaudio/best[height={height}]"
        ));
        args.extend(
            ["--merge-output-format", "mp4", "--no-playlist"]
                .into_iter()
                .map(str::to_string),
        );
        args.push("-o".to_string());
        args.push(
            self.video_dir
                .join("%(title)s.%(ext)s")
                .to_string_lossy()
                .into_owned(),
        );
        args
    }
}

pub fn home_dir() -> PathBuf {
    if cfg!(windows) {
        env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("."))
    } else {
        env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
    }
}

pub(crate) fn cache_dir() -> PathBuf {
    if cfg!(windows) {
        // Same deliberate location as the Python version: outside AppData.
        home_dir().join(".downtube")
    } else {
        let base = env::var_os("XDG_CACHE_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir().join(".cache"));
        base.join("downtube")
    }
}

pub fn ytdlp_name() -> &'static str {
    if cfg!(windows) {
        "yt-dlp.exe"
    } else if cfg!(target_arch = "aarch64") {
        "yt-dlp_linux_aarch64"
    } else {
        "yt-dlp_linux"
    }
}

/// Binary directory resolution:
/// 1. `DOWNTUBE_BIN_DIR` override (tests, local packaging, custom installs);
/// 2. embedded release payload extracted to the cache directory;
/// 3. `/usr/bin` when `ffmpeg` and `bgutil-pot` exist there (Arch package);
/// 4. development layout: nearest ancestor (of the exe or the cwd) with
///    `rust/payload/<ffmpeg>` (helpers populated locally, gitignored);
/// 5. `/usr/bin` when only `ffmpeg` exists there (bgutil then reports
///    missing, but downloads work); otherwise the exe directory.
fn resolve_ffmpeg_dir(cache_dir: &Path) -> PathBuf {
    if let Ok(dir) = env::var("DOWNTUBE_BIN_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    if let Some(payload_dir) = crate::payload::extract_if_needed(cache_dir) {
        return payload_dir;
    }
    let usr_bin = Path::new("/usr/bin");
    if usr_bin.join("ffmpeg").exists() && usr_bin.join("bgutil-pot").exists() {
        return usr_bin.to_path_buf();
    }
    let mut starts: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            starts.push(dir.to_path_buf());
        }
    }
    if let Ok(cwd) = env::current_dir() {
        starts.push(cwd);
    }
    let ffmpeg_name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    for start in starts {
        for ancestor in start.ancestors() {
            let candidate = ancestor.join("rust").join("payload");
            if candidate.join(ffmpeg_name).exists() {
                return candidate;
            }
        }
    }
    if usr_bin.join("ffmpeg").exists() {
        return usr_bin.to_path_buf();
    }
    env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn dev_plugin_path() -> Option<PathBuf> {
    let mut starts: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            starts.push(dir.to_path_buf());
        }
    }
    if let Ok(cwd) = env::current_dir() {
        starts.push(cwd);
    }
    for start in starts {
        for ancestor in start.ancestors() {
            let in_rust = ancestor
                .join("rust")
                .join("plugins")
                .join("yt-dlp-plugins")
                .join("bgutil-ytdlp-pot-provider");
            if in_rust.is_dir() {
                return Some(in_rust);
            }
            let direct = ancestor
                .join("plugins")
                .join("yt-dlp-plugins")
                .join("bgutil-ytdlp-pot-provider");
            if direct.is_dir() {
                return Some(direct);
            }
        }
    }
    None
}

fn prepend_to_path(dir: &Path) {
    let mut paths: Vec<PathBuf> = vec![dir.to_path_buf()];
    if let Some(old) = env::var_os("PATH") {
        paths.extend(env::split_paths(&old));
    }
    if let Ok(joined) = env::join_paths(paths) {
        env::set_var("PATH", joined);
    }
}

fn resolve_folder(var: &str, names: &[&str], home: &Path) -> PathBuf {
    let path = match env::var_os(var) {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => names
            .iter()
            .map(|n| home.join(n))
            .find(|p| p.is_dir())
            .unwrap_or_else(|| home.join(names[names.len() - 1])),
    };
    let _ = fs::create_dir_all(&path);
    path
}

fn touch_stamp(stamp: &Path) {
    let _ = fs::File::create(stamp);
}

/// Downloads the official yt-dlp binary on first run and runs the official
/// `-U` updater at most once a day. Returns `Err` only when the binary is
/// missing and cannot be downloaded.
pub fn ensure_ytdlp(cfg: &Config) -> Result<(), String> {
    if !cfg.ytdlp.is_file() {
        download_ytdlp(cfg)?;
        touch_stamp(&cfg.stamp);
        return Ok(());
    }
    let stale = match fs::metadata(&cfg.stamp) {
        Ok(meta) => meta
            .modified()
            .ok()
            .and_then(|mtime| SystemTime::now().duration_since(mtime).ok())
            .map(|age| age.as_secs() > UPDATE_INTERVAL_SECS)
            .unwrap_or(true),
        Err(_) => true,
    };
    if stale && run_update(cfg) {
        touch_stamp(&cfg.stamp);
    }
    Ok(())
}

fn download_ytdlp(cfg: &Config) -> Result<(), String> {
    let url = format!(
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/{}",
        ytdlp_name()
    );
    if !cfg.quiet {
        println!("Baixando yt-dlp (primeira execução)...");
    }
    let tmp = cfg.cache_dir.join(format!("{}.part", ytdlp_name()));
    let response = ureq::get(&url).call().map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &cfg.ytdlp).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&cfg.ytdlp, fs::Permissions::from_mode(0o755));
    }
    Ok(())
}

/// Runs `yt-dlp -U` with a timeout. Returns true only on a clean run, so the
/// stamp is not touched after a failed update.
fn run_update(cfg: &Config) -> bool {
    let mut child = match Command::new(&cfg.ytdlp)
        .arg("-U")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(_) => return false,
    };
    let deadline = Instant::now() + UPDATE_TIMEOUT;
    let output = loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                // Child exited; collect through wait_with_output semantics by
                // taking the piped handles. Output is small by design.
                let out = child.wait_with_output();
                break out.ok();
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return false;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(_) => return false,
        }
    };
    match output {
        Some(out) => {
            let text = String::from_utf8_lossy(&out.stdout);
            if text.contains("Updated") && !cfg.quiet {
                println!("{}", text.trim());
            }
            out.status.success()
        }
        None => false,
    }
}

fn bgutil_ping() -> bool {
    let url = format!("http://127.0.0.1:{BGUTIL_PORT}/ping");
    match ureq::get(&url).timeout(Duration::from_millis(500)).call() {
        Ok(resp) => resp.status() == 200,
        Err(_) => false,
    }
}

/// RAII guard for the bgutil-pot server process. Dropping it terminates the
/// server (SIGTERM on Unix, kill on Windows), with a grace period before a
/// hard kill.
pub struct BgutilGuard {
    child: Option<Child>,
}

impl Drop for BgutilGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            #[cfg(unix)]
            {
                unsafe {
                    libc::kill(child.id() as i32, libc::SIGTERM);
                }
            }
            #[cfg(not(unix))]
            {
                let _ = child.kill();
            }
            let deadline = Instant::now() + Duration::from_secs(3);
            loop {
                match child.try_wait() {
                    Ok(Some(_)) => break,
                    Ok(None) => {
                        if Instant::now() >= deadline {
                            let _ = child.kill();
                            let _ = child.wait();
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    Err(_) => break,
                }
            }
        }
    }
}

/// Starts the bgutil-pot HTTP server, reusing one that already answers on
/// the port. Returns `None` (with a warning printed) when the binary is
/// missing or fails to become ready; the app then runs without a PO Token
/// provider.
pub fn start_bgutil(cfg: &Config) -> Option<BgutilGuard> {
    if bgutil_ping() {
        return Some(BgutilGuard { child: None });
    }
    let binary = cfg.bgutil_binary();
    if !binary.is_file() {
        if !cfg.quiet {
            eprintln!(
                "[aviso] bgutil-pot não encontrado em {}, seguindo sem PO Token provider.",
                binary.display()
            );
        }
        return None;
    }
    let mut child = match Command::new(&binary)
        .args(["server", "--host", "127.0.0.1", "--port", &BGUTIL_PORT.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            if !cfg.quiet {
                eprintln!("[aviso] Falha ao iniciar bgutil-pot: {e}");
            }
            return None;
        }
    };
    let deadline = Instant::now() + BGUTIL_READY_TIMEOUT;
    loop {
        if bgutil_ping() {
            return Some(BgutilGuard { child: Some(child) });
        }
        match child.try_wait() {
            Ok(Some(_)) => {
                if !cfg.quiet {
                    eprintln!("[aviso] bgutil-pot encerrou antes de ficar pronto.");
                }
                return None;
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    if !cfg.quiet {
                        eprintln!("[aviso] bgutil-pot não respondeu a tempo; seguindo sem PO Token.");
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(_) => return None,
        }
    }
}

impl std::fmt::Debug for BgutilGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BgutilGuard")
            .field("running", &self.child.is_some())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config() -> Config {
        Config {
            ffmpeg_dir: PathBuf::from("/opt/fake/bin"),
            cache_dir: PathBuf::from("/tmp/downtube-test-cache"),
            ytdlp: PathBuf::from("/tmp/downtube-test-cache/yt-dlp"),
            stamp: PathBuf::from("/tmp/downtube-test-cache/ytdlp-atualizado"),
            music_dir: PathBuf::from("/tmp/Music"),
            video_dir: PathBuf::from("/tmp/Videos"),
            quiet: false,
        }
    }

    #[test]
    fn args_video_builds_expected_format_string() {
        let cfg = test_config();
        let args = cfg.args_video(720);
        let joined = args.join(" ");
        assert!(joined.contains(
            "bestvideo[height=720][vcodec^=avc1]+bestaudio[ext=m4a]/bestvideo[height=720][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height=720]+bestaudio/best[height=720]"
        ));
        assert!(joined.contains("--merge-output-format mp4"));
        assert!(joined.contains("--no-playlist"));
        assert!(joined.contains("ejs:github"));
    }

    #[test]
    fn args_video_prefers_h264_before_any_mp4_codec() {
        // Regression test for issue #13: `ext=mp4` matched VP9 Premium
        // streams, producing files that play audio-only on Windows.
        let args = cfg_video_format(1080);
        let avc = args.find("[vcodec^=avc1]").expect("H.264 preference missing");
        let mp4 = args.find("[ext=mp4]").expect("mp4 fallback missing");
        assert!(avc < mp4, "{args}");
        assert!(args.starts_with("bestvideo[height=1080][vcodec^=avc1]"), "{args}");
    }

    fn cfg_video_format(height: i64) -> String {
        let args = test_config().args_video(height);
        let idx = args.iter().position(|a| a == "-f").unwrap();
        args[idx + 1].clone()
    }

    #[test]
    fn args_music_playlist_and_metadata_build_expected_flags() {
        let cfg = test_config();
        let music = cfg.args_music().join(" ");
        assert!(music.contains("-x --audio-format mp3 --audio-quality 192"));
        let meta = cfg.args_metadata().join(" ");
        assert!(meta.contains("-J --skip-download --no-playlist"));
        let playlist = cfg.args_playlist().join(" ");
        assert!(playlist.contains("--ignore-errors"));
        assert!(playlist.contains("%(playlist_index)02d - %(title)s.%(ext)s"));
    }

    #[test]
    fn args_base_enables_quickjs_runtime_when_present() {
        let dir = env::temp_dir().join(format!("downtube-qjs-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let qjs_name = if cfg!(windows) { "qjs.exe" } else { "qjs" };
        fs::write(dir.join(qjs_name), b"").unwrap();
        let mut cfg = test_config();
        cfg.ffmpeg_dir = dir.clone();
        let joined = cfg.args_music().join(" ");
        assert!(joined.contains("--js-runtimes quickjs:"), "{joined}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_folder_prefers_existing_localized_dir() {
        let home = env::temp_dir().join("downtube-test-home");
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("Músicas")).unwrap();
        let resolved = resolve_folder("DOWNTUBE_TEST_MISSING_VAR_XYZ", &["Músicas", "Music"], &home);
        assert_eq!(resolved, home.join("Músicas"));
        let _ = fs::remove_dir_all(&home);
    }
}
