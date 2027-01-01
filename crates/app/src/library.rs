//! Stage 3 media library: picked folders only (never whole drives),
//! recursive scan on a background thread, cached index in
//! %APPDATA%\RustMPC\library.txt, favorites / resume / play history
//! preserved across rescans. Plain text, tab-separated, no database:
//! the whole index for a few thousand files is a few hundred KB and
//! loads in one read.

use crate::settings::config_dir;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const VIDEO_EXTS: &[&str] = &[
    "mp4", "mkv", "webm", "mov", "avi", "ts", "m2ts", "wmv", "flv", "mpg", "mpeg", "3gp",
    "m4v", "vob", "ogv", "3g2", "f4v",
];
pub const AUDIO_EXTS: &[&str] = &[
    "mp3", "flac", "wav", "ogg", "m4a", "aac", "opus", "wma", "aiff", "ape",
];

pub fn ext_of(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).unwrap_or_default()
}
pub fn is_audio(path: &Path) -> bool {
    AUDIO_EXTS.contains(&ext_of(path).as_str())
}
pub fn is_media(path: &Path) -> bool {
    let e = ext_of(path);
    VIDEO_EXTS.contains(&e.as_str()) || AUDIO_EXTS.contains(&e.as_str())
}

pub fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub size: u64,
    pub mtime: i64,
    pub duration_ms: Option<u64>,
    pub favorite: bool,
    /// Resume position in seconds; 0 = start from the beginning.
    pub resume_secs: f64,
    pub last_played: i64,
    pub play_count: u32,
}

impl Entry {
    fn fresh(path: PathBuf, size: u64, mtime: i64) -> Entry {
        Entry { path, size, mtime, duration_ms: None, favorite: false, resume_secs: 0.0, last_played: 0, play_count: 0 }
    }
    pub fn name(&self) -> String {
        self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| self.path.to_string_lossy().into_owned())
    }
    /// Display title: file stem (extension is shown separately as a badge).
    pub fn title(&self) -> String {
        self.path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| self.name())
    }
    pub fn folder_name(&self) -> String {
        self.path.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }
    pub fn audio(&self) -> bool {
        is_audio(&self.path)
    }
    /// 0..1 watched fraction when both resume and duration are known.
    pub fn progress(&self) -> Option<f32> {
        let d = self.duration_ms? as f64 / 1000.0;
        if d <= 0.0 || self.resume_secs <= 0.0 {
            return None;
        }
        Some((self.resume_secs / d).clamp(0.0, 1.0) as f32)
    }
    /// In-progress: worth offering in Continue / Up Next.
    pub fn in_progress(&self) -> bool {
        if self.resume_secs < 5.0 {
            return false;
        }
        match self.duration_ms {
            Some(d) => self.resume_secs < d as f64 / 1000.0 - 20.0,
            None => true,
        }
    }
}

#[derive(Default)]
pub struct Library {
    pub folders: Vec<PathBuf>,
    pub entries: Vec<Entry>,
}

fn key_of(path: &Path) -> String {
    path.to_string_lossy().to_ascii_lowercase()
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "\\r")
}
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('t') => out.push('\t'),
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('\\') => out.push('\\'),
                    // Unescaped path (hand-edited file): keep the backslash.
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => out.push('\\'),
                }
        } else {
            out.push(c);
        }
    }
    out
}

impl Library {
    pub fn index_path() -> PathBuf {
        config_dir().join("library.txt")
    }

    pub fn load() -> Library {
        match std::fs::read_to_string(Self::index_path()) {
            Ok(text) => Self::parse(&text),
            Err(_) => Library::default(),
        }
    }

    pub fn parse(text: &str) -> Library {
        let mut lib = Library::default();
        for line in text.lines() {
            let mut parts = line.split('\t');
            match parts.next() {
                Some("F") => {
                    if let Some(p) = parts.next() {
                        lib.folders.push(PathBuf::from(unescape(p)));
                    }
                }
                Some("E") => {
                    let f: Vec<&str> = parts.collect();
                    if f.len() < 8 {
                        continue;
                    }
                    let duration_ms = f[3].parse::<u64>().ok().filter(|d| *d > 0);
                    lib.entries.push(Entry {
                        path: PathBuf::from(unescape(f[0])),
                        size: f[1].parse().unwrap_or(0),
                        mtime: f[2].parse().unwrap_or(0),
                        duration_ms,
                        favorite: f[4] == "1",
                        resume_secs: f[5].parse::<u64>().unwrap_or(0) as f64 / 1000.0,
                        last_played: f[6].parse().unwrap_or(0),
                        play_count: f[7].parse().unwrap_or(0),
                    });
                }
                _ => {}
            }
        }
        lib
    }

    pub fn serialize(&self) -> String {
        let mut out = String::from("# RustMPC library v1\n");
        for folder in &self.folders {
            out += &format!("F\t{}\n", escape(&folder.to_string_lossy()));
        }
        for e in &self.entries {
            out += &format!(
                "E\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                escape(&e.path.to_string_lossy()),
                e.size,
                e.mtime,
                e.duration_ms.unwrap_or(0),
                if e.favorite { 1 } else { 0 },
                (e.resume_secs.max(0.0) * 1000.0) as u64,
                e.last_played,
                e.play_count,
            );
        }
        out
    }

    pub fn save(&self) {
        let dir = config_dir();
        let _ = std::fs::create_dir_all(&dir);
        let tmp = dir.join("library.txt.tmp");
        if std::fs::write(&tmp, self.serialize()).is_ok() {
            let _ = std::fs::rename(&tmp, Self::index_path());
        }
    }

    /// Add a picked folder. Returns false when an existing folder already
    /// covers it; child folders it covers are dropped as redundant.
    pub fn add_folder(&mut self, folder: PathBuf) -> bool {
        let key = key_of(&folder);
        for existing in &self.folders {
            let ek = key_of(existing);
            if key == ek || key.starts_with(&format!("{ek}\\")) {
                return false;
            }
        }
        self.folders.retain(|existing| !key_of(existing).starts_with(&format!("{key}\\")));
        self.folders.push(folder);
        true
    }

    pub fn remove_folder(&mut self, folder: &Path) {
        let key = key_of(folder);
        self.folders.retain(|f| key_of(f) != key);
        self.entries.retain(|e| !key_of(&e.path).starts_with(&format!("{key}\\")));
    }

    pub fn entry_mut(&mut self, path: &Path) -> Option<&mut Entry> {
        let key = key_of(path);
        self.entries.iter_mut().find(|e| key_of(&e.path) == key)
    }

    /// Fold a fresh scan into the index: favorites / resume / duration /
    /// history carry over by path. Entries under a folder that could not
    /// be read this time (drive unplugged) are kept, not wiped.
    pub fn merge_scan(&mut self, scan: ScanResult) {
        let mut old: HashMap<String, Entry> = self.entries.drain(..).map(|e| (key_of(&e.path), e)).collect();
        let mut next: Vec<Entry> = Vec::with_capacity(scan.entries.len());
        for mut e in scan.entries {
            if let Some(prev) = old.remove(&key_of(&e.path)) {
                e.duration_ms = prev.duration_ms;
                e.favorite = prev.favorite;
                e.resume_secs = prev.resume_secs;
                e.last_played = prev.last_played;
                e.play_count = prev.play_count;
            }
            next.push(e);
        }
        let unreadable: Vec<String> = self
            .folders
            .iter()
            .filter(|f| !scan.ok_folders.iter().any(|ok| key_of(ok) == key_of(f)))
            .map(|f| format!("{}\\", key_of(f)))
            .collect();
        if !unreadable.is_empty() {
            for (_, e) in old {
                if unreadable.iter().any(|prefix| key_of(&e.path).starts_with(prefix)) {
                    next.push(e);
                }
            }
        }
        next.sort_by_key(|e| e.name().to_ascii_lowercase());
        self.entries = next;
    }

    /// Filtered + sorted view as entry indices.
    /// tab: 0 all, 1 favorites, 2 continue. sort: 0 name, 1 newest file,
    /// 2 recently played, 3 duration, 4 size. Continue is always
    /// most-recently-played first.
    pub fn view_indices(&self, tab: u8, query: &str, sort: u8) -> Vec<usize> {
        let words: Vec<String> = query.to_ascii_lowercase().split_whitespace().map(|w| w.to_string()).collect();
        let mut idx: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| match tab {
                1 => e.favorite,
                2 => e.in_progress(),
                3 => e.audio(),
                _ => true,
            })
            .filter(|(_, e)| {
                if words.is_empty() {
                    return true;
                }
                let hay = format!("{} {}", e.name(), e.path.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()).to_ascii_lowercase();
                words.iter().all(|w| hay.contains(w.as_str()))
            })
            .map(|(i, _)| i)
            .collect();
        let entries = &self.entries;
        match if tab == 2 { 2 } else { sort } {
            1 => idx.sort_by(|&a, &b| entries[b].mtime.cmp(&entries[a].mtime).then_with(|| entries[a].name().cmp(&entries[b].name()))),
            2 => idx.sort_by(|&a, &b| entries[b].last_played.cmp(&entries[a].last_played).then_with(|| entries[a].name().cmp(&entries[b].name()))),
            3 => idx.sort_by(|&a, &b| entries[b].duration_ms.unwrap_or(0).cmp(&entries[a].duration_ms.unwrap_or(0))),
            4 => idx.sort_by(|&a, &b| entries[b].size.cmp(&entries[a].size)),
            _ => idx.sort_by_key(|&i| entries[i].name().to_ascii_lowercase()),
        }
        idx
    }
}

pub struct ScanResult {
    pub entries: Vec<Entry>,
    pub ok_folders: Vec<PathBuf>,
}

const SKIP_DIRS: &[&str] = &["$recycle.bin", "system volume information", "node_modules", ".git"];

fn walk(dir: &Path, depth: usize, out: &mut Vec<Entry>, seen: &mut std::collections::HashSet<String>) {
    if depth > 12 {
        return;
    }
    let Ok(read) = std::fs::read_dir(dir) else { return };
    for item in read.flatten() {
        let path = item.path();
        let Ok(ft) = item.file_type() else { continue };
        if ft.is_dir() {
            let name = item.file_name().to_string_lossy().to_ascii_lowercase();
            if name.starts_with('.') || SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }
            walk(&path, depth + 1, out, seen);
        } else if ft.is_file() && is_media(&path) {
            if !seen.insert(key_of(&path)) {
                continue;
            }
            let (size, mtime) = match item.metadata() {
                Ok(md) => {
                    let mtime = md
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_secs() as i64)
                        .unwrap_or(0);
                    (md.len(), mtime)
                }
                Err(_) => (0, 0),
            };
            out.push(Entry::fresh(path, size, mtime));
        }
    }
}

/// Recursive scan of the picked folders. Runs on a worker thread;
/// symlinked directories are not followed (no cycles, no surprises).
/// A folder that cannot be read is reported in `ok_folders` by omission
/// so the merge keeps its old entries.
 pub fn scan(folders: &[PathBuf]) -> ScanResult {
    let mut entries = Vec::new();
    let mut ok_folders = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for folder in folders {
        if std::fs::read_dir(folder).is_ok() {
            ok_folders.push(folder.clone());
            walk(folder, 0, &mut entries, &mut seen);
        }
    }
    ScanResult { entries, ok_folders }
}

/// Stable thumbnail cache key: path + mtime + size, so an edited or
/// replaced file gets a fresh thumbnail.
pub fn thumb_key(e: &Entry) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut h = DefaultHasher::new();
    key_of(&e.path).hash(&mut h);
    e.mtime.hash(&mut h);
    e.size.hash(&mut h);
    h.finish()
}

pub fn thumb_cache_path(key: u64) -> PathBuf {
    config_dir().join("thumbs").join(format!("{key:016x}.bin"))
}

/// Cache key for the large album-art cover used by the music screen.
/// Kept in its own key space so it never collides with card thumbnails.
pub fn cover_key(path: &Path, mtime: i64, size: u64) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut h = DefaultHasher::new();
    "rustmpc-cover".hash(&mut h);
    key_of(path).hash(&mut h);
    mtime.hash(&mut h);
    size.hash(&mut h);
    h.finish()
}

pub fn fmt_size(bytes: u64) -> String {
    const MB: f64 = 1_048_576.0;
    if bytes >= 1_073_741_824 {
        format!("{:.1} GB", bytes as f64 / 1_073_741_824.0)
    } else if bytes >= 1_048_576 {
        format!("{:.0} MB", bytes as f64 / MB)
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str) -> Entry {
        Entry::fresh(PathBuf::from(path), 1000, 42)
    }

    #[test]
    fn serialize_roundtrip() {
        let mut lib = Library::default();
        lib.folders.push(PathBuf::from(r"D:\Movies\A\tB"));
        let mut e = entry(r"D:\Movies\one.mp4");
        e.duration_ms = Some(3_600_000);
        e.favorite = true;
        e.resume_secs = 123.5;
        e.last_played = 999;
        e.play_count = 3;
        lib.entries.push(e);
        let back = Library::parse(&lib.serialize());
        assert_eq!(back.folders.len(), 1);
        assert_eq!(back.entries.len(), 1);
        assert_eq!(back.entries[0].duration_ms, Some(3_600_000));
        assert!(back.entries[0].favorite);
        assert!((back.entries[0].resume_secs - 123.5).abs() < 0.01);
        assert_eq!(back.entries[0].play_count, 3);
    }

    #[test]
    fn add_folder_dedupe_and_subsume() {
        let mut lib = Library::default();
        assert!(lib.add_folder(PathBuf::from(r"D:\Movies\Action")));
        assert!(!lib.add_folder(PathBuf::from(r"D:\Movies\Action")));
        assert!(!lib.add_folder(PathBuf::from(r"D:\Movies\Action\2024")));
        assert!(lib.add_folder(PathBuf::from(r"D:\Movies")));
        assert_eq!(lib.folders.len(), 1);
    }

    #[test]
    fn merge_preserves_history_and_offline_folder() {
        let mut lib = Library::default();
        lib.folders = vec![PathBuf::from(r"D:\Movies"), PathBuf::from(r"E:\Offline")];
        let mut a = entry(r"D:\Movies\a.mp4");
        a.favorite = true;
        a.resume_secs = 60.0;
        lib.entries = vec![a, entry(r"D:\Movies\gone.mp4"), entry(r"E:\Offline\keep.mkv")];
        let scan = ScanResult {
            entries: vec![entry(r"D:\Movies\a.mp4"), entry(r"D:\Movies\new.mp4")],
            ok_folders: vec![PathBuf::from(r"D:\Movies")],
        };
        lib.merge_scan(scan);
        let names: Vec<String> = lib.entries.iter().map(|e| e.name()).collect();
        assert_eq!(names, vec!["a.mp4", "keep.mkv", "new.mp4"]);
        let a = lib.entries.iter().find(|e| e.name() == "a.mp4").unwrap();
        assert!(a.favorite && a.resume_secs == 60.0);
    }

    #[test]
    fn view_tabs_search_sort() {
        let mut lib = Library::default();
        let mut a = entry(r"D:\Movies\Alpha 2024.mp4");
        a.favorite = true;
        let mut b = entry(r"D:\Movies\beta.mp4");
        b.resume_secs = 300.0;
        b.duration_ms = Some(3_600_000);
        b.last_played = 10;
        let mut c = entry(r"D:\Music\gamma.mp3");
        c.resume_secs = 60.0;
        c.last_played = 20;
        lib.entries = vec![a, b, c];
        assert_eq!(lib.view_indices(1, "", 0).len(), 1);
        let cont = lib.view_indices(2, "", 0);
        assert_eq!(cont.len(), 2);
        assert_eq!(lib.entries[cont[0]].name(), "gamma.mp3");
        assert_eq!(lib.view_indices(0, "alpha 2024", 0).len(), 1);
        assert_eq!(lib.view_indices(0, "movies beta", 0).len(), 1);
    }

    #[test]
    fn scan_temp_tree() {
        let base = std::env::temp_dir().join("rustmpc-lib-test");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("sub")).unwrap();
        std::fs::write(base.join("a.mp4"), b"x").unwrap();
        std::fs::write(base.join("sub").join("b.mkv"), b"x").unwrap();
        std::fs::write(base.join("sub").join("c.txt"), b"x").unwrap();
        let result = scan(&[base.clone()]);
        assert_eq!(result.entries.len(), 2);
        assert_eq!(result.ok_folders.len(), 1);
        let _ = std::fs::remove_dir_all(&base);
    }
}
