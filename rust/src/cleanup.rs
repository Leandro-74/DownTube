//! Removal of intermediate files left behind by a failed or cancelled
//! download (issue #12).
//!
//! yt-dlp writes the source stream (for example `.webm`) before converting
//! it to MP3 or merging video and audio. When post-processing fails (such as
//! ffmpeg missing) or the user cancels, those files stay in the destination
//! folder. Parsing yt-dlp output for paths is unreliable (cp1252 piped
//! output on Windows, inherited terminal in box mode), so the destination
//! folder is snapshotted before the run and only files created by the run
//! that look like intermediates are removed afterwards.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Source formats yt-dlp may download before extracting MP3 audio.
const AUDIO_SOURCE_EXTS: &[&str] = &[
    "webm", "m4a", "mp4", "opus", "ogg", "oga", "aac", "mka", "mkv", "3gp", "flv", "wav",
];

/// Files present in a destination folder (and its direct subfolders, where
/// playlists are written) before a download starts.
pub struct Snapshot {
    root: PathBuf,
    files: HashSet<PathBuf>,
    dirs: HashSet<PathBuf>,
}

/// Records the current files of `root` and of its direct subdirectories.
pub fn snapshot(root: &Path) -> Snapshot {
    let mut files = HashSet::new();
    let mut dirs = HashSet::new();
    for path in list(root) {
        if path.is_dir() {
            files.extend(list(&path).into_iter().filter(|p| p.is_file()));
            dirs.insert(path);
        } else {
            files.insert(path);
        }
    }
    Snapshot {
        root: root.to_path_buf(),
        files,
        dirs,
    }
}

fn list(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .map(|entries| entries.flatten().map(|e| e.path()).collect())
        .unwrap_or_default()
}

/// True for yt-dlp intermediates: partial/temporary files, per-format
/// streams (`name.f137.mp4`), and, when the target is MP3 (`audio`), the
/// downloaded source stream (`name.webm`, `name.m4a`, ...).
fn is_leftover(path: &Path, audio: bool) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".part")
        || lower.ends_with(".ytdl")
        || lower.ends_with(".temp")
        || lower.contains(".part-frag")
        || lower.contains(".temp.")
    {
        return true;
    }
    let has_format_segment = lower.split('.').any(|segment| {
        segment.len() > 1
            && segment.starts_with('f')
            && segment[1..].chars().all(|c| c.is_ascii_digit() || c == '-')
            && segment[1..].starts_with(|c: char| c.is_ascii_digit())
    });
    if has_format_segment {
        return true;
    }
    audio
        && path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| AUDIO_SOURCE_EXTS.contains(&e.to_ascii_lowercase().as_str()))
            .unwrap_or(false)
}

/// Deletes intermediates created since `before` was taken and removes
/// subfolders created by the run that ended up empty. Finished files (MP3,
/// merged MP4) and anything that existed before are kept. Returns the
/// removed files.
pub fn remove_leftovers(before: &Snapshot, audio: bool) -> Vec<PathBuf> {
    let after = snapshot(&before.root);
    let mut removed = Vec::new();
    for path in &after.files {
        if !before.files.contains(path) && is_leftover(path, audio) && fs::remove_file(path).is_ok()
        {
            removed.push(path.clone());
        }
    }
    for dir in &after.dirs {
        if !before.dirs.contains(dir) && list(dir).is_empty() {
            let _ = fs::remove_dir(dir);
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "downtube-cleanup-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn failed_mp3_conversion_removes_downloaded_source() {
        // Regression test for issue #12: the .webm stayed after ffmpeg failed.
        let root = temp_root("music");
        fs::write(root.join("old.webm"), b"user file").unwrap();
        fs::write(root.join("old.mp3"), b"user file").unwrap();
        let before = snapshot(&root);
        fs::write(root.join("Song.webm"), b"source").unwrap();
        fs::write(root.join("Other.m4a.part"), b"partial").unwrap();
        fs::write(root.join("Done.mp3"), b"converted").unwrap();

        let removed = remove_leftovers(&before, true);

        assert_eq!(removed.len(), 2, "{removed:?}");
        assert!(!root.join("Song.webm").exists());
        assert!(!root.join("Other.m4a.part").exists());
        assert!(root.join("Done.mp3").exists());
        assert!(root.join("old.webm").exists(), "pre-existing files are kept");
        assert!(root.join("old.mp3").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn failed_playlist_cleans_new_subfolder() {
        let root = temp_root("playlist");
        let before = snapshot(&root);
        let list_dir = root.join("My List");
        fs::create_dir_all(&list_dir).unwrap();
        fs::write(list_dir.join("01 - A.mp3"), b"ok").unwrap();
        fs::write(list_dir.join("02 - B.webm"), b"source").unwrap();
        let empty_dir = root.join("Empty List");
        fs::create_dir_all(&empty_dir).unwrap();
        fs::write(empty_dir.join("01 - C.opus"), b"source").unwrap();

        remove_leftovers(&before, true);

        assert!(list_dir.join("01 - A.mp3").exists());
        assert!(!list_dir.join("02 - B.webm").exists());
        assert!(!empty_dir.exists(), "empty folder created by the run is removed");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn failed_video_merge_keeps_final_files_and_removes_streams() {
        let root = temp_root("video");
        let before = snapshot(&root);
        fs::write(root.join("Clip.f137.mp4"), b"video").unwrap();
        fs::write(root.join("Clip.f140.m4a"), b"audio").unwrap();
        fs::write(root.join("Clip.temp.mp4"), b"merging").unwrap();
        fs::write(root.join("Final.mp4"), b"done").unwrap();

        remove_leftovers(&before, false);

        assert!(!root.join("Clip.f137.mp4").exists());
        assert!(!root.join("Clip.f140.m4a").exists());
        assert!(!root.join("Clip.temp.mp4").exists());
        assert!(root.join("Final.mp4").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn leftover_detection_ignores_ordinary_names() {
        assert!(!is_leftover(Path::new("Song.mp3"), true));
        assert!(!is_leftover(Path::new("final.fantasy.mp4"), false));
        assert!(!is_leftover(Path::new("Song.mp4"), false));
        assert!(is_leftover(Path::new("Song.mp4"), true));
        assert!(is_leftover(Path::new("x.f251-1.webm"), false));
        assert!(is_leftover(Path::new("x.webm.ytdl"), false));
    }
}
