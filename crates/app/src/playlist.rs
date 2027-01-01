//! Playlist model + file formats.
//!
//! Internal item carries the external subtitle and known duration alongside
//! the path, so MPC playlist entries keep their subtitle attached (the old
//! `Vec<PathBuf>` lost it). Supported formats:
//! - `.mpcpl` (MPC-HC/BE): `MPCPLAYLIST` header, then `N,type,0`,
//!   `N,filename,path`, optional `N,duration,ms`, `N,subtitle,path`.
//! - `.m3u` / `.m3u8`: plain paths / URLs, `#EXTINF:secs,title` durations.
//! - `.pls`: `FileN=` / `LengthN=` pairs.
//! Saving writes `.mpcpl` (UTF-8 BOM, like MPC) or `.m3u8`, so playlists
//! round-trip back into MPC.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Item {
    pub path: PathBuf,
    pub subtitle: Option<PathBuf>,
    /// Known duration in milliseconds, when the playlist file carried it or
    /// playback measured it. `None` = unknown (shown as `--:--`).
    pub duration_ms: Option<u64>,
}

impl Item {
    pub fn new(path: PathBuf) -> Item {
        Item { path, subtitle: None, duration_ms: None }
    }
    pub fn name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.path.to_string_lossy().into_owned())
    }
    pub fn exists(&self) -> bool {
        self.is_url() || self.path.exists()
    }
    pub fn is_url(&self) -> bool {
        self.path.to_string_lossy().contains("://")
    }
}

/// True for files we treat as playlists rather than media.
pub fn is_playlist_file(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(),
        Some("mpcpl") | Some("m3u") | Some("m3u8") | Some("pls")
    )
}

fn read_text(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = bytes[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return Some(String::from_utf16_lossy(&units));
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = bytes[2..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        return Some(String::from_utf16_lossy(&units));
    }
    let body = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) { &bytes[3..] } else { &bytes[..] };
    Some(String::from_utf8_lossy(body).into_owned())
}

fn resolve(base: Option<&Path>, raw: &str) -> PathBuf {
    let p = PathBuf::from(raw.trim());
    if p.is_absolute() || raw.contains("://") {
        p
    } else if let Some(dir) = base {
        dir.join(p)
    } else {
        p
    }
}

fn parse_mpcpl(text: &str, base: Option<&Path>) -> Vec<Item> {
    let mut map: std::collections::BTreeMap<usize, Item> = std::collections::BTreeMap::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        let mut parts = line.splitn(3, ',');
        let (Some(idx), Some(key), Some(val)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let Ok(idx) = idx.trim().parse::<usize>() else { continue };
        let entry = map.entry(idx).or_insert_with(|| Item::new(PathBuf::new()));
        match key.trim() {
            "filename" => entry.path = resolve(base, val),
            "subtitle" => {
                if !val.trim().is_empty() {
                    entry.subtitle = Some(resolve(base, val));
                }
            }
            "duration" => entry.duration_ms = val.trim().parse::<u64>().ok().filter(|d| *d > 0),
            _ => {}
        }
    }
    map.into_values().filter(|i| !i.path.as_os_str().is_empty()).collect()
}

fn parse_m3u(text: &str, base: Option<&Path>) -> Vec<Item> {
    let mut out = Vec::new();
    let mut pending_dur: Option<u64> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXTINF:") {
            let secs: f64 = rest.split(',').next().unwrap_or("").trim().parse().unwrap_or(0.0);
            pending_dur = if secs > 0.0 { Some((secs * 1000.0) as u64) } else { None };
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        let mut item = Item::new(resolve(base, line));
        item.duration_ms = pending_dur.take();
        out.push(item);
    }
    out
}

fn parse_pls(text: &str, base: Option<&Path>) -> Vec<Item> {
    let mut map: std::collections::BTreeMap<usize, Item> = std::collections::BTreeMap::new();
    for line in text.lines() {
        let Some((key, val)) = line.split_once('=') else { continue };
        let key = key.trim().to_ascii_lowercase();
        let val = val.trim();
        if let Some(n) = key.strip_prefix("file") {
            if let Ok(idx) = n.parse::<usize>() {
                map.entry(idx).or_insert_with(|| Item::new(PathBuf::new())).path = resolve(base, val);
            }
        } else if let Some(n) = key.strip_prefix("length") {
            if let Ok(idx) = n.parse::<usize>() {
                let secs: i64 = val.parse().unwrap_or(-1);
                if secs > 0 {
                    map.entry(idx).or_insert_with(|| Item::new(PathBuf::new())).duration_ms = Some(secs as u64 * 1000);
                }
            }
        }
    }
    map.into_values().filter(|i| !i.path.as_os_str().is_empty()).collect()
}

/// Load a playlist file. Missing files are kept; the UI marks them and
/// playback skips them.
pub fn load(path: &Path) -> Vec<Item> {
    let Some(text) = read_text(path) else { return Vec::new() };
    let base = path.parent();
    let ext = path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).unwrap_or_default();
    if ext == "mpcpl" || text.trim_start().starts_with("MPCPLAYLIST") {
        parse_mpcpl(&text, base)
    } else if ext == "pls" {
        parse_pls(&text, base)
    } else {
        parse_m3u(&text, base)
    }
}

/// Save as `.mpcpl` with UTF-8 BOM, matching MPC's own writer.
pub fn save_mpcpl(path: &Path, items: &[Item]) -> std::io::Result<()> {
    let mut out = String::from("\u{feff}MPCPLAYLIST\r\n");
    for (i, item) in items.iter().enumerate() {
        let n = i + 1;
        out += &format!("{n},type,0\r\n");
        out += &format!("{n},filename,{}\r\n", item.path.to_string_lossy());
        if let Some(d) = item.duration_ms {
            out += &format!("{n},duration,{d}\r\n");
        }
        if let Some(sub) = &item.subtitle {
            out += &format!("{n},subtitle,{}\r\n", sub.to_string_lossy());
        }
    }
    std::fs::write(path, out)
}

/// Save as `.m3u8` with `#EXTINF` durations when known.
pub fn save_m3u8(path: &Path, items: &[Item]) -> std::io::Result<()> {
    let mut out = String::from("#EXTM3U\r\n");
    for item in items {
        if let Some(d) = item.duration_ms {
            out += &format!("#EXTINF:{},{}\r\n", d / 1000, item.name());
        }
        out += &format!("{}\r\n", item.path.to_string_lossy());
    }
    std::fs::write(path, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mpcpl_roundtrip() {
        let text = "MPCPLAYLIST\r\n1,type,0\r\n1,filename,C:\\a\\one.mp4\r\n1,duration,123000\r\n1,subtitle,C:\\a\\one.srt\r\n2,type,0\r\n2,filename,D:\\b\\two.mp3\r\n";
        let items = parse_mpcpl(text, None);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].duration_ms, Some(123000));
        assert_eq!(items[0].subtitle.as_deref(), Some(Path::new("C:\\a\\one.srt")));
        let dir = std::env::temp_dir().join("rustmpc-pl-test.mpcpl");
        save_mpcpl(&dir, &items).unwrap();
        let back = load(&dir);
        assert_eq!(back.len(), 2);
        assert_eq!(back[1].path, PathBuf::from("D:\\b\\two.mp3"));
        let _ = std::fs::remove_file(dir);
    }

    #[test]
    fn m3u_relative_and_extinf() {
        let items = parse_m3u("#EXTM3U\n#EXTINF:95,Song\nsub\\song.mp3\nhttps://x/y.mp4\n", Some(Path::new("C:\\music")));
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].path, PathBuf::from("C:\\music\\sub\\song.mp3"));
        assert_eq!(items[0].duration_ms, Some(95000));
        assert!(items[1].is_url());
    }
}

