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

/// Fetch chain: LRCLIB (synced) -> LiriQo (synced, strong Indonesian
/// coverage) -> KapanLagi Lirik (plain, Indonesian catalogue).
pub fn fetch(artist: &str, title: &str, album: &str, duration: f64, client_id: &str) -> Result<Lyrics, String> {
    match fetch_lrclib(artist, title, album, duration) {
        Ok(l) => return Ok(l),
        Err(e) => {
            if let Ok(l) = fetch_liriqo(artist, title, duration, client_id) {
                return Ok(l);
            }
            if let Ok(l) = fetch_kapanlagi(artist, title) {
                return Ok(l);
            }
            Err(e)
        }
    }
}

/// LiriQo (api.liriqo-alfarrizi.my.id): free Indonesian lyrics API,
/// synced timed[] lines. Requires a stable per-install X-Client-ID.
fn fetch_liriqo(artist: &str, title: &str, duration: f64, client_id: &str) -> Result<Lyrics, String> {
    if artist.trim().is_empty() || title.trim().is_empty() {
        return Err("no artist/title".into());
    }
    let enc = crate::subs::url_encode;
    let mut url = format!(
        "https://api.liriqo-alfarrizi.my.id/v1/lyrics?title={}&artist={}",
        enc(title),
        enc(artist)
    );
    if duration > 0.0 {
        url.push_str(&format!("&duration={}", duration.round() as i64));
    }
    let headers = format!("X-Client-ID: {client_id}\r\n");
    let (status, body) = crate::subs::http_get_h(&url, 1024 * 1024, &headers)?;
    if status != 200 {
        return Err(format!("LiriQo HTTP {status}"));
    }
    parse_liriqo(&String::from_utf8_lossy(&body), duration).ok_or_else(|| "LiriQo: no match".to_string())
}

/// Slice of the first JSON array in `s` (bracket balancing, string-aware).
fn array_slice(s: &str) -> Option<&str> {
    let start = s.find('[')?;
    let bytes = s.as_bytes();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    for i in start..bytes.len() {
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
                b'[' => depth += 1,
                b']' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(&s[start..=i]);
                    }
                }
                _ => {}
            }
        }
    }
    None
}

fn parse_liriqo(text: &str, duration: f64) -> Option<Lyrics> {
    if json_number(text, "matchScore").unwrap_or(0.0) < 0.6 {
        return None;
    }
    let primary_at = text.find("\"primary\"")?;
    let primary = &text[primary_at..];
    if let Some(timed_at) = primary.find("\"timed\"") {
        let arr = array_slice(&primary[timed_at..]).unwrap_or("");
        let mut lines: Vec<(f64, String)> = Vec::new();
        for obj in split_objects(arr) {
            // Only top-level timed entries carry start+text before any
            // nested words[]; split_objects returns outermost first.
            let (Some(start), Some(txt)) = (json_number(&obj, "start"), json_string(&obj, "text")) else {
                continue;
            };
            if txt.trim().is_empty() {
                continue;
            }
            lines.push((start / 1000.0, txt.trim().to_string()));
            if lines.len() > 400 {
                break;
            }
        }
        lines.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        lines.dedup_by(|a, b| (a.0 - b.0).abs() < 0.01 && a.1 == b.1);
        // Reject a wildly wrong-length match (live/remix mismatch).
        let last = lines.last().map(|l| l.0).unwrap_or(0.0);
        if lines.len() >= 4 && (duration <= 0.0 || last < duration + 60.0) {
            let raw = lines
                .iter()
                .map(|(t, s)| format!("[{:02}:{:05.2}]{}", (*t as i64) / 60, t % 60.0, s))
                .collect::<Vec<_>>()
                .join("\n");
            return Some(Lyrics { lines, synced: true, raw });
        }
    }
    let plain = json_string(primary, "plain")?;
    parse(&plain)
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_ascii_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

/// KapanLagi Lirik: plain lyrics, broad Indonesian catalogue.
/// https://lirik.kapanlagi.com/artis/{artist}/{title}/
fn fetch_kapanlagi(artist: &str, title: &str) -> Result<Lyrics, String> {
    let (a, t) = (slug(artist), slug(title));
    if a.is_empty() || t.is_empty() {
        return Err("no artist/title".into());
    }
    let url = format!("https://lirik.kapanlagi.com/artis/{a}/{t}/");
    let (status, body) = crate::subs::http_get(&url, 1024 * 1024)?;
    if status != 200 {
        return Err(format!("KapanLagi HTTP {status}"));
    }
    parse_kapanlagi(&String::from_utf8_lossy(&body)).ok_or_else(|| "KapanLagi: no lyrics".to_string())
}

fn parse_kapanlagi(html: &str) -> Option<Lyrics> {
    // Each lyric line is an element with class lirik-line.
    let mut lines: Vec<String> = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find("lirik-line") {
        rest = &rest[at..];
        let Some(gt) = rest.find('>') else { break };
        rest = &rest[gt + 1..];
        let Some(lt) = rest.find('<') else { break };
        let txt = decode_entities(rest[..lt].trim());
        if !txt.is_empty() {
            lines.push(txt);
        }
        rest = &rest[lt..];
        if lines.len() > 300 {
            break;
        }
    }
    if lines.len() < 4 {
        return None;
    }
    let raw = lines.join("\n");
    parse(&raw)
}

fn decode_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

/// Fetch from LRCLIB: exact signature first, then search fallback.
fn fetch_lrclib(artist: &str, title: &str, album: &str, duration: f64) -> Result<Lyrics, String> {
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
    fn liriqo_timed_and_slug() {
        let j = r#"{"matchScore":1.0,"primary":{"plain":"a\nb","timed":[{"id":1,"text":"first","start":1000,"end":2000,"words":[{"text":"first","start":1000}]},{"id":2,"text":"second","start":3000,"end":4000,"words":[]},{"id":3,"text":"third","start":5000,"end":6000,"words":[]},{"id":4,"text":"fourth","start":7000,"end":8000,"words":[]}],"words":[{"text":"first","start":1000}]}}"#;
        let l = parse_liriqo(j, 200.0).unwrap();
        assert!(l.synced);
        assert_eq!(l.lines.len(), 4);
        assert!((l.lines[1].0 - 3.0).abs() < 0.01);
        assert_eq!(slug("Dewa 19"), "dewa-19");
        assert_eq!(slug("Aku Disini Untukmu!"), "aku-disini-untukmu");
    }

    #[test]
    fn kapanlagi_lines() {
        let h = "<div class=\"col-lirik lyric-body\"><p class=\"lirik-line lirik_line\">one &amp; two</p><p class=\"lirik-line\">three</p><p class=\"lirik-line\">four</p><p class=\"lirik-line\">five</p></div>";
        let l = parse_kapanlagi(h).unwrap();
        assert!(!l.synced);
        assert_eq!(l.lines[0].1, "one & two");
        assert_eq!(l.lines.len(), 4);
    }

    #[test]
    fn record_json() {
        let obj = r#"{"trackName":"Africa","artistName":"Toto","duration":295,"instrumental":false,"plainLyrics":"one\ntwo","syncedLyrics":"[00:01.00]one\n[00:02.00]two"}"#;
        let l = lyrics_from_record(obj).unwrap();
        assert!(l.synced);
        assert_eq!(l.lines[1].1, "two");
    }
}

