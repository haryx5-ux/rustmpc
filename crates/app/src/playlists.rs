//! Playlists manager data: created playlists, scanned playlist folders
//! and recently opened playlist files (.mpcpl/.m3u/.m3u8/.pls).

use crate::playlist::{self, Item};
use crate::settings::config_dir;
use std::path::{Path, PathBuf};

pub const SRC_CREATED: u8 = 0;
pub const SRC_SCANNED: u8 = 1;
pub const SRC_HISTORY: u8 = 2;

#[derive(Clone)]
pub struct PlsEntry {
    pub name: String,
    pub path: PathBuf,
    pub items: Vec<Item>,
    pub expanded: bool,
    pub source: u8,
}

#[derive(Default)]
pub struct PlsStore {
    pub folders: Vec<PathBuf>,
    /// (playlist file, last opened epoch secs), newest first.
    pub history: Vec<(PathBuf, u64)>,
}

fn store_path() -> PathBuf {
    config_dir().join("playlists.txt")
}

pub fn created_dir() -> PathBuf {
    config_dir().join("playlists")
}

impl PlsStore {
    pub fn load() -> PlsStore {
        let mut s = PlsStore::default();
        let Ok(text) = std::fs::read_to_string(store_path()) else {
            return s;
        };
        for line in text.lines() {
            let mut parts = line.splitn(3, '\t');
            match (parts.next(), parts.next(), parts.next()) {
                (Some("F"), Some(p), _) => s.folders.push(PathBuf::from(p)),
                (Some("H"), Some(ts), Some(p)) => {
                    s.history.push((PathBuf::from(p), ts.parse().unwrap_or(0)))
                }
                _ => {}
            }
        }
        s
    }

    pub fn save(&self) {
        let dir = config_dir();
        let _ = std::fs::create_dir_all(&dir);
        let mut out = String::from("# RustMPC playlists v1\n");
        for f in &self.folders {
            out.push_str(&format!("F\t{}\n", f.display()));
        }
        for (p, ts) in &self.history {
            out.push_str(&format!("H\t{ts}\t{}\n", p.display()));
        }
        let tmp = dir.join("playlists.txt.tmp");
        if std::fs::write(&tmp, out).is_ok() {
            let _ = std::fs::rename(&tmp, store_path());
        }
    }

    pub fn add_folder(&mut self, folder: PathBuf) -> bool {
        let key = folder.to_string_lossy().to_lowercase();
        if self.folders.iter().any(|f| f.to_string_lossy().to_lowercase() == key) {
            return false;
        }
        self.folders.push(folder);
        self.save();
        true
    }

    pub fn record_history(&mut self, path: &Path) {
        let key = path.to_string_lossy().to_lowercase();
        self.history.retain(|(p, _)| p.to_string_lossy().to_lowercase() != key);
        self.history.insert(0, (path.to_path_buf(), crate::library::now_secs().max(0) as u64));
        self.history.truncate(50);
        self.save();
    }
}

fn scan_playlist_files(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        if name.starts_with('.') {
            continue;
        }
        if p.is_dir() {
            scan_playlist_files(&p, depth + 1, out);
        } else if playlist::is_playlist_file(&p) {
            out.push(p);
        }
    }
}

/// All known playlists: created first, then scanned folders, then
/// history; deduped by path. Items are parsed eagerly (playlist files
/// are small text).
pub fn collect(store: &PlsStore) -> Vec<PlsEntry> {
    collect_from(&created_dir(), &store.folders, &store.history)
}

pub fn collect_from(created: &Path, folders: &[PathBuf], history: &[(PathBuf, u64)]) -> Vec<PlsEntry> {
    let mut seen: Vec<String> = Vec::new();
    let mut out: Vec<PlsEntry> = Vec::new();
    let mut push = |path: PathBuf, source: u8, out: &mut Vec<PlsEntry>| {
        let key = path.to_string_lossy().to_lowercase();
        if seen.contains(&key) || !path.is_file() {
            return;
        }
        seen.push(key);
        let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let items = playlist::load(&path);
        out.push(PlsEntry { name, path, items, expanded: false, source });
    };
    let mut created_files = Vec::new();
    scan_playlist_files(created, 0, &mut created_files);
    for p in created_files {
        push(p, SRC_CREATED, &mut out);
    }
    for folder in folders {
        let mut files = Vec::new();
        scan_playlist_files(folder, 0, &mut files);
        for p in files {
            push(p, SRC_SCANNED, &mut out);
        }
    }
    for (p, _) in history {
        push(p.clone(), SRC_HISTORY, &mut out);
    }
    out
}

/// Recently played media files (video + music), newest first.
#[derive(Clone)]
pub struct RecentItem {
    pub path: PathBuf,
    pub ts: u64,
}

#[derive(Default)]
pub struct RecentStore {
    pub items: Vec<RecentItem>,
}

fn recent_path() -> PathBuf {
    config_dir().join("recent.txt")
}

impl RecentStore {
    pub fn load() -> RecentStore {
        let mut s = RecentStore::default();
        if let Ok(text) = std::fs::read_to_string(recent_path()) {
            for line in text.lines() {
                if let Some((ts, p)) = line.split_once('\t') {
                    s.items.push(RecentItem { path: PathBuf::from(p), ts: ts.parse().unwrap_or(0) });
                }
            }
        }
        s
    }

    pub fn record(&mut self, path: &Path) {
        let key = path.to_string_lossy().to_lowercase();
        self.items.retain(|i| i.path.to_string_lossy().to_lowercase() != key);
        self.items.insert(0, RecentItem { path: path.to_path_buf(), ts: crate::library::now_secs().max(0) as u64 });
        self.items.truncate(60);
        let dir = config_dir();
        let _ = std::fs::create_dir_all(&dir);
        let mut out = String::new();
        for i in &self.items {
            out.push_str(&format!("{}\t{}\n", i.ts, i.path.display()));
        }
        let tmp = dir.join("recent.txt.tmp");
        if std::fs::write(&tmp, out).is_ok() {
            let _ = std::fs::rename(&tmp, recent_path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collect_dedupes_and_parses() {
        let base = std::env::temp_dir().join(format!("rustmpc-pls-test-{}", std::process::id()));
        let created = base.join("created");
        let scanned = base.join("scanned");
        std::fs::create_dir_all(&created).unwrap();
        std::fs::create_dir_all(scanned.join("sub")).unwrap();
        let media = base.join("song.mp3");
        std::fs::write(&media, b"x").unwrap();
        let a = created.join("Mine.mpcpl");
        playlist::save_mpcpl(&a, &[Item::new(media.clone())]).unwrap();
        let b = scanned.join("sub").join("Other.m3u8");
        playlist::save_m3u8(&b, &[Item::new(media)]).unwrap();
        let history = vec![(a.clone(), 1), (b.clone(), 2)];
        let entries = collect_from(&created, &[scanned], &history);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].source, SRC_CREATED);
        assert_eq!(entries[1].source, SRC_SCANNED);
        assert_eq!(entries[0].items.len(), 1);
        let _ = std::fs::remove_dir_all(&base);
    }
}
