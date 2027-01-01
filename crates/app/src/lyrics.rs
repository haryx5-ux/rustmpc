//! Song lyrics via LRCLIB (free public API, no key, synced LRC).
//! Local `.lrc` beside the audio file wins; fetched lyrics are saved
//! there so the next play works offline.

use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct Lyrics {
    /// (start seconds, text); plain lyrics use -1 for every line.
    pub lines: Vec<(f64, String)>,
    pub synced: bool,
    /// Raw text to save as `.lrc` (synced preferred).
    pub raw: String,
}

/// Parse LRC text. Falls back to plain lines when no timestamps exist.
pub fn parse(text: &str) -> Option<Lyrics> {
    let mut synced: Vec<(f64, String)> = Vec::new();
    let mut plain: Vec<(f64, String)> = Vec::new();
    for raw_line in text.lines() {
        let mut rest = raw_line.trim();
        let mut stamps: Vec<f64> = Vec::new();
        while rest.starts_with('[') {
            let Some(end) = rest.find(']') else { break };
            let tag = &rest[1..end];
            match parse_stamp(tag) {
                Some(t) => stamps.push(t),
                None => break, // metadata tag like [ti:...]
            }
            rest = rest[end + 1..].trim_start();
        }
        let body = rest.trim().to_string();
        if stamps.is_empty() {
            if !body.is_empty() && !raw_line.trim_start().starts_with('[') {
                plain.push((-1.0, body));
            }
        } else {
            for t in stamps {
                synced.push((t, body.clone()));
            }
        }
    }
    if synced.len() >= 2 {
        synced.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        Some(Lyrics { lines: synced, synced: true, raw: text.to_string() })
    } else if plain.len() >= 2 {
        Some(Lyrics { lines: plain, synced: false, raw: text.to_string() })
    } else {
        None
    }
}

fn parse_stamp(tag: &str) -> Option<f64> {
    let (m, rest) = tag.split_once(':')?;
    let mins: f64 = m.trim().parse().ok()?;
    let secs: f64 = rest.trim().replace(',', ".").parse().ok()?;
    if mins < 0.0 || !(0.0..60.0).contains(&secs) {
        return None;
    }
    Some(mins * 60.0 + secs)
}

/// `.lrc` path beside the audio file.
pub fn lrc_path(audio: &Path) -> PathBuf {
    audio.with_extension("lrc")
}

pub fn load_local(audio: &Path) -> Option<Lyrics> {
    let text = std::fs::read_to_string(lrc_path(audio)).ok()?;
    parse(&text)
}

pub fn save_local(audio: &Path, lyrics: &Lyrics) -> bool {
    std::fs::write(lrc_path(audio), &lyrics.raw).is_ok()
}

/// Guess (artist, title) from "Artist - Title" style file names.
pub fn parse_filename(audio: &Path) -> (String, String) {
    let stem = audio.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut s = stem.trim().to_string();
    // Strip leading track number: "01. ", "01 - ", "01 "
    let digits: usize = s.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 && digits <= 3 {
        let rest = s[digits..].trim_start_matches(['.', '-', ' ', '_']);
        if !rest.is_empty() {
            s = rest.to_string();
        }
    }
    for sep in [" - ", " \u{2013} ", " \u{2014} "] {
        if let Some((a, t)) = s.split_once(sep) {
            return (clean(a), clean(t));
        }
    }
    (String::new(), clean(&s))
}

fn clean(s: &str) -> String {
    let mut out = String::new();
    let mut depth = 0i32;
    for c in s.chars() {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' => depth = (depth - 1).max(0),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn json_string(obj: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\"");
    let mut at = obj.find(&pat)? + pat.len();
    let bytes = obj.as_bytes();
    while at < bytes.len() && (bytes[at] == b':' || bytes[at].is_ascii_whitespace()) {
        at += 1;
    }
    if obj[at..].starts_with("null") {
        return None;
    }
    if bytes.get(at) != Some(&b'"') {
        return None;
    }
    let mut out = String::new();
    let mut chars = obj[at + 1..].chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    let mut code = u32::from_str_radix(&hex, 16).unwrap_or(0xFFFD);
                    if (0xD800..0xDC00).contains(&code) {
                        // Surrogate pair: expect \uXXXX low half.
                        let save: String = chars.by_ref().take(6).collect();
                        if let Some(low) = save.strip_prefix("\\u") {
                            if let Ok(lo) = u32::from_str_radix(low, 16) {
                                code = 0x10000 + ((code - 0xD800) << 10) + lo.saturating_sub(0xDC00);
                            }
                        }
                    }
                    out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                }
                other => out.push(other),
            },
            _ => out.push(c),
        }
    }
    None
}

fn json_number(obj: &str, key: &str) -> Option<f64> {
    let pat = format!("\"{key}\"");
    let mut at = obj.find(&pat)? + pat.len();
    let bytes = obj.as_bytes();
    while at < bytes.len() && (bytes[at] == b':' || bytes[at].is_ascii_whitespace()) {
        at += 1;
    }
    let start = at;
    while at < bytes.len() && (bytes[at].is_ascii_digit() || bytes[at] == b'.' || bytes[at] == b'-') {
        at += 1;
    }
    obj[start..at].parse().ok()
}

fn lyrics_from_record(obj: &str) -> Option<Lyrics> {
    if obj.contains("\"instrumental\":true") || obj.contains("\"instrumental\": true") {
        return None;
    }
    if let Some(synced) = json_string(obj, "syncedLyrics") {
        if let Some(l) = parse(&synced) {
            if l.synced {
                return Some(l);
            }
        }
    }
    let plain = json_string(obj, "plainLyrics")?;
    parse(&plain)
}

fn norm(s: &str) -> String {
    s.to_ascii_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Fetch from LRCLIB: exact signature first, then search fallback.
/// Returns Err(message) when nothing usable was found.
pub fn fetch(artist: &str, title: &str, album: &str, duration: f64) -> Result<Lyrics, String> {
    if title.trim().is_empty() {
        return Err("No track title".into());
    }
    let enc = crate::subs::url_encode;
    if !artist.trim().is_empty() && duration > 0.0 {
        let mut url = format!(
            "https://lrclib.net/api/get?artist_name={}&track_name={}&duration={}",
            enc(artist),
            enc(title),
            duration.round() as i64
        );
        if !album.trim().is_empty() {
            url.push_str(&format!("&album_name={}", enc(album)));
        }
        if let Ok((200, body)) = crate::subs::http_get(&url, 512 * 1024) {
            if let Some(l) = lyrics_from_record(&String::from_utf8_lossy(&body)) {
                return Ok(l);
            }
        }
    }
    // Search fallback: pick exact artist+title, closest duration, synced first.
    let q = if artist.trim().is_empty() { title.to_string() } else { format!("{artist} {title}") };
    let url = format!("https://lrclib.net/api/search?q={}", enc(&q));
    let (status, body) = crate::subs::http_get(&url, 1024 * 1024).map_err(|e| e)?;
    if status != 200 {
        return Err(format!("LRCLIB HTTP {status}"));
    }
    let text = String::from_utf8_lossy(&body).into_owned();
    let mut best: Option<(i64, Lyrics)> = None;
    for obj in split_objects(&text) {
        let (Some(track), Some(art)) = (json_string(&obj, "trackName"), json_string(&obj, "artistName")) else {
            continue;
        };
        if norm(&track) != norm(title) {
            continue;
        }
        if !artist.trim().is_empty() && norm(&art) != norm(artist) {
            continue;
        }
        let Some(l) = lyrics_from_record(&obj) else { continue };
        let dur = json_number(&obj, "duration").unwrap_or(0.0);
        let mut score = if duration > 0.0 && dur > 0.0 { (dur - duration).abs() as i64 } else { 999 };
        if !l.synced {
            score += 10_000;
        }
        if best.as_ref().map(|(s, _)| score < *s).unwrap_or(true) {
            best = Some((score, l));
        }
    }
    best.map(|(_, l)| l).ok_or_else(|| "No lyrics found".to_string())
}

/// Split a JSON array of objects into object strings (brace balancing,
/// string-aware). Good enough for LRCLIB search results.
fn split_objects(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'{' {
            i += 1;
            continue;
        }
        let start = i;
        let mut depth = 0i32;
        let mut in_str = false;
        let mut esc = false;
        while i < bytes.len() {
            let c = bytes[i];
            if in_str {
                if esc {
                    esc = false;
                } else if c == b'\\' {
                    esc = true;
                } else if c == b'"' {
                    in_str = false;
                }
            } else {
                match c {
                    b'"' => in_str = true,
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            i += 1;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            i += 1;
        }
        out.push(text[start..i].to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_synced_and_plain() {
        let l = parse("[ti:X]\n[00:12.50]first line\n[01:03.00][02:00.00]chorus\n").unwrap();
        assert!(l.synced);
        assert_eq!(l.lines.len(), 3);
        assert!((l.lines[0].0 - 12.5).abs() < 0.01);
        let p = parse("line one\nline two\n").unwrap();
        assert!(!p.synced);
        assert_eq!(p.lines.len(), 2);
    }

    #[test]
    fn filename_guess() {
        let (a, t) = parse_filename(Path::new("01. Toto - Africa (Remaster).mp3"));
        assert_eq!((a.as_str(), t.as_str()), ("Toto", "Africa"));
    }

    #[test]
    fn record_json() {
        let obj = r#"{"trackName":"Africa","artistName":"Toto","duration":295,"instrumental":false,"plainLyrics":"one\ntwo","syncedLyrics":"[00:01.00]one\n[00:02.00]two"}"#;
        let l = lyrics_from_record(obj).unwrap();
        assert!(l.synced);
        assert_eq!(l.lines[1].1, "two");
    }
}

