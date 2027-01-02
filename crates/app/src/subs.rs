//! Subtitle download connectors.
//!
//! Providers: SubDL (official API, user's own key) primary,
//! SubtitleCat (HTML scrape, no key) fallback. English first, then
//! Indonesian by default. Downloaded subtitles are saved beside the
//! video file, MPC-HC style.

use std::ffi::c_void;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Candidate {
    pub provider: &'static str,
    pub lang: String,
    pub release: String,
    pub url: String,
    pub score: i32,
}

pub struct SearchOutcome {
    pub candidates: Vec<Candidate>,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Query {
    pub title: String,
    pub year: Option<u32>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub tokens: Vec<String>,
}

const STOP_TOKENS: &[&str] = &[
    "1080p", "720p", "2160p", "480p", "4k", "bluray", "blu", "ray", "brrip", "bdrip",
    "webrip", "web", "dl", "hdtv", "dvdrip", "x264", "x265", "h264", "h265", "hevc",
    "avc", "aac", "ac3", "dts", "mp3", "10bit", "8bit", "hdr", "hdr10", "proper",
    "repack", "extended", "uncut", "remastered", "internal", "limited", "multi",
    "subs", "subbed", "dubbed", "hc", "cam", "ts", "hdts", "yify", "yts",
];

fn tokens_of(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| t.to_ascii_lowercase())
        .collect()
}

fn parse_season_episode(tok: &str) -> Option<(u32, u32)> {
    let b = tok.as_bytes();
    if b.len() >= 6 && b[0] == b's' {
        if let Some(epos) = tok.find('e') {
            let (s, e) = (&tok[1..epos], &tok[epos + 1..]);
            if !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())
                && !e.is_empty() && e.bytes().all(|c| c.is_ascii_digit())
            {
                return Some((s.parse().ok()?, e.parse().ok()?));
            }
        }
    }
    None
}

pub fn parse_filename(path: &Path) -> Query {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let toks = tokens_of(&stem);
    let mut q = Query { tokens: toks.clone(), ..Default::default() };
    let mut title_toks: Vec<String> = Vec::new();
    for tok in &toks {
        if let Some((s, e)) = parse_season_episode(tok) {
            q.season = Some(s);
            q.episode = Some(e);
            break;
        }
        if tok.len() == 4 {
            if let Ok(y) = tok.parse::<u32>() {
                if (1920..=2035).contains(&y) && !title_toks.is_empty() {
                    q.year = Some(y);
                    break;
                }
            }
        }
        if STOP_TOKENS.contains(&tok.as_str()) {
            break;
        }
        title_toks.push(tok.clone());
    }
    if title_toks.is_empty() {
        title_toks = toks.iter().take(4).cloned().collect();
    }
    q.title = title_toks.join(" ");
    q
}

fn release_score(file_tokens: &[String], release: &str) -> i32 {
    let rt = tokens_of(release);
    let mut score = 0;
    for t in &rt {
        if file_tokens.contains(t) {
            score += if STOP_TOKENS.contains(&t.as_str()) || t.len() >= 5 { 3 } else { 1 };
        }
    }
    score
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            // Decode on bytes, never by string slicing: `%` followed by a
            // multi-byte UTF-8 char is not a char boundary and used to panic.
            if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn html_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

// ── WinHTTP GET (no extra dependency, system DLL) ────────────────────────────

type HInternet = *mut c_void;

#[link(name = "winhttp")]
extern "system" {
    fn WinHttpOpen(agent: *const u16, access: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> HInternet;
    fn WinHttpConnect(session: HInternet, server: *const u16, port: u16, reserved: u32) -> HInternet;
    fn WinHttpOpenRequest(connect: HInternet, verb: *const u16, object: *const u16, version: *const u16, referrer: *const u16, accept: *const *const u16, flags: u32) -> HInternet;
    fn WinHttpAddRequestHeaders(request: HInternet, headers: *const u16, len: u32, modifiers: u32) -> i32;
    fn WinHttpSendRequest(request: HInternet, headers: *const u16, headers_len: u32, optional: *mut c_void, optional_len: u32, total_len: u32, context: usize) -> i32;
    fn WinHttpReceiveResponse(request: HInternet, reserved: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(request: HInternet, level: u32, name: *const u16, buffer: *mut c_void, len: *mut u32, index: *mut u32) -> i32;
    fn WinHttpReadData(request: HInternet, buffer: *mut c_void, to_read: u32, read: *mut u32) -> i32;
    fn WinHttpSetTimeouts(handle: HInternet, resolve: i32, connect: i32, send: i32, receive: i32) -> i32;
    fn WinHttpCloseHandle(handle: HInternet) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct Handle(HInternet);
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

/// HTTPS GET with a size cap. Returns (status, body).
pub fn http_get(url: &str, max_bytes: usize) -> Result<(u32, Vec<u8>), String> {
    http_get_h(url, max_bytes, "")
}

/// True for an absolute https URL with a plain host name: no userinfo,
/// no port, no whitespace or other characters. `http_get_h` always
/// connects to the host on port 443, so anything else would be
/// mis-parsed.
fn is_https_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    !host.is_empty()
        && host.len() <= 253
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
}

/// Same, with extra request headers ("Name: value\r\n" lines).
pub fn http_get_h(url: &str, max_bytes: usize, extra_headers: &str) -> Result<(u32, Vec<u8>), String> {
    if !is_https_url(url) {
        return Err("only https URLs with a plain host name are supported".into());
    }
    let rest = url.strip_prefix("https://").ok_or("only https URLs are supported")?;
    let (host, object) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    unsafe {
        let session = Handle(WinHttpOpen(wide(concat!("RustMPC v", env!("CARGO_PKG_VERSION"), " (https://github.com/haryx5-ux/rustmpc)")).as_ptr(), 4, std::ptr::null(), std::ptr::null(), 0));
        if session.0.is_null() {
            return Err("WinHttpOpen failed".into());
        }
        WinHttpSetTimeouts(session.0, 8000, 8000, 10000, 20000);
        let connect = Handle(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0));
        if connect.0.is_null() {
            return Err(format!("cannot connect to {host}"));
        }
        let request = Handle(WinHttpOpenRequest(
            connect.0,
            wide("GET").as_ptr(),
            wide(object).as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            0x0080_0000, // WINHTTP_FLAG_SECURE
        ));
        if request.0.is_null() {
            return Err("WinHttpOpenRequest failed".into());
        }
        let headers = wide(&format!("Accept: */*\r\nAccept-Encoding: identity\r\n{extra_headers}"));
        WinHttpAddRequestHeaders(request.0, headers.as_ptr(), u32::MAX, 0x2000_0000);
        if WinHttpSendRequest(request.0, std::ptr::null(), 0, std::ptr::null_mut(), 0, 0, 0) == 0 {
            return Err(format!("request to {host} failed (network?)"));
        }
        if WinHttpReceiveResponse(request.0, std::ptr::null_mut()) == 0 {
            return Err(format!("no response from {host}"));
        }
        let mut status: u32 = 0;
        let mut len = 4u32;
        WinHttpQueryHeaders(request.0, 19 | 0x2000_0000, std::ptr::null(), &mut status as *mut u32 as *mut c_void, &mut len, std::ptr::null_mut());
        let mut body: Vec<u8> = Vec::new();
        let mut buf = [0u8; 16384];
        loop {
            let mut read: u32 = 0;
            if WinHttpReadData(request.0, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut read) == 0 {
                return Err("read failed".into());
            }
            if read == 0 {
                break;
            }
            body.extend_from_slice(&buf[..read as usize]);
            if body.len() > max_bytes {
                return Err("response too large".into());
            }
        }
        Ok((status, body))
    }
}

// ── SubDL (official API, user's own key) ─────────────────────────────────────

fn json_str(obj: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\"");
    let start = obj.find(&pat)? + pat.len();
    let rest = obj[start..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some(other) => out.push(other),
                None => break,
            },
            _ => out.push(c),
        }
    }
    None
}

fn parse_subdl(body: &str, file_tokens: &[String]) -> Vec<Candidate> {
    let mut out = Vec::new();
    let mut search_from = 0;
    while let Some(rel) = body[search_from..].find("\"release_name\"") {
        let at = search_from + rel;
        let obj_start = body[..at].rfind('{').unwrap_or(at);
        let obj_end = body[at..].find('}').map(|i| at + i).unwrap_or(body.len());
        let obj = &body[obj_start..obj_end];
        search_from = obj_end;
        let (Some(release), Some(lang), Some(url)) =
            (json_str(obj, "release_name"), json_str(obj, "lang"), json_str(obj, "url"))
        else {
            continue;
        };
        let score = release_score(file_tokens, &release);
        out.push(Candidate {
            provider: "SubDL",
            lang: lang.to_ascii_lowercase(),
            release,
            url: if is_https_url(&url) {
                url
            } else {
                // Relative (or non-https) result: keep it on SubDL, never
                // follow it to another host or scheme.
                format!("https://dl.subdl.com/{}", url.trim_start_matches('/'))
            },
            score,
        });
    }
    out
}

fn search_subdl(path: &Path, q: &Query, langs: &[String], api_key: &str) -> Result<Vec<Candidate>, String> {
    let file_name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let lang_param = langs.iter().map(|l| l.to_ascii_uppercase()).collect::<Vec<_>>().join(",");
    let mut url = format!(
        "https://api.subdl.com/api/v1/subtitles?api_key={}&file_name={}&languages={}&subs_per_page=30",
        url_encode(api_key),
        url_encode(&file_name),
        url_encode(&lang_param)
    );
    if let (Some(s), Some(e)) = (q.season, q.episode) {
        url.push_str(&format!("&season_number={s}&episode_number={e}&type=tv"));
    } else if let Some(y) = q.year {
        url.push_str(&format!("&year={y}&type=movie"));
    }
    let (status, body) = http_get(&url, 4 * 1024 * 1024)?;
    if status != 200 {
        return Err(format!("SubDL HTTP {status}"));
    }
    Ok(parse_subdl(&String::from_utf8_lossy(&body), &q.tokens))
}

// ── SubtitleCat (HTML scrape, no key) ────────────────────────────────────────

fn parse_subcat_results(html: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut from = 0;
    while let Some(rel) = html[from..].find("href=\"subs/") {
        let at = from + rel + 6;
        let Some(end) = html[at..].find('"') else { break };
        let href = &html[at..at + end];
        from = at + end;
        if href.ends_with(".html") && !out.iter().any(|h| h == href) {
            out.push(href.to_string());
        }
    }
    out
}

fn parse_subcat_detail(html: &str, release: &str, langs: &[String], file_tokens: &[String]) -> Vec<Candidate> {
    let mut out = Vec::new();
    for lang in langs {
        let marker = format!("id=\"download_{lang}\"");
        let mut from = 0;
        while let Some(rel) = html[from..].find(&marker) {
            let at = from + rel;
            from = at + marker.len();
            let Some(hrel) = html[at..].find("href=\"") else { continue };
            let hstart = at + hrel + 6;
            let Some(hend) = html[hstart..].find('"') else { continue };
            let href = html_unescape(&html[hstart..hstart + hend]);
            let url = if is_https_url(&href) {
                href
            } else if href.contains("://") {
                // Absolute URL with another scheme or a broken host: skip.
                continue;
            } else {
                format!("https://www.subtitlecat.com{}", if href.starts_with('/') { href } else { format!("/{href}") })
            };
            out.push(Candidate {
                provider: "SubtitleCat",
                lang: lang.clone(),
                release: release.to_string(),
                url,
                score: release_score(file_tokens, release),
            });
            break;
        }
    }
    out
}

fn search_subcat(q: &Query, langs: &[String]) -> Result<Vec<Candidate>, String> {
    let mut keyword = q.title.clone();
    if let (Some(s), Some(e)) = (q.season, q.episode) {
        keyword.push_str(&format!(" s{s:02}e{e:02}"));
    } else if let Some(y) = q.year {
        keyword.push_str(&format!(" {y}"));
    }
    let url = format!("https://www.subtitlecat.com/index.php?search={}", url_encode(&keyword));
    let (status, body) = http_get(&url, 4 * 1024 * 1024)?;
    if status != 200 {
        return Err(format!("SubtitleCat HTTP {status}"));
    }
    let html = String::from_utf8_lossy(&body);
    let mut results = parse_subcat_results(&html);
    // Fetch detail pages only for the best release-name matches.
    results.sort_by_key(|href| -release_score(&q.tokens, &percent_decode(href)));
    results.truncate(6);
    let mut out = Vec::new();
    for href in results {
        let release = percent_decode(href.rsplit('/').next().unwrap_or("").trim_end_matches(".html"));
        let detail_url = format!("https://www.subtitlecat.com/{href}");
        if let Ok((200, dbody)) = http_get(&detail_url, 4 * 1024 * 1024) {
            out.extend(parse_subcat_detail(&String::from_utf8_lossy(&dbody), &release, langs, &q.tokens));
        }
    }
    Ok(out)
}

pub fn search_all(path: &Path, langs: &[String], subdl_key: &str) -> SearchOutcome {
    let q = parse_filename(path);
    let mut candidates: Vec<Candidate> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    if subdl_key.trim().is_empty() {
        notes.push("SubDL: no API key in settings (subdl_api_key)".into());
    } else {
        match search_subdl(path, &q, langs, subdl_key.trim()) {
            Ok(mut c) => candidates.append(&mut c),
            Err(e) => notes.push(e),
        }
    }
    match search_subcat(&q, langs) {
        Ok(mut c) => candidates.append(&mut c),
        Err(e) => notes.push(e),
    }
    // Rank: language priority first, then release-name match, then provider.
    let lang_rank = |l: &str| langs.iter().position(|x| x == l).unwrap_or(99);
    candidates.sort_by(|a, b| {
        lang_rank(&a.lang)
            .cmp(&lang_rank(&b.lang))
            .then(b.score.cmp(&a.score))
            .then(a.provider.cmp(b.provider))
    });
    candidates.dedup_by(|a, b| a.lang == b.lang && a.release.eq_ignore_ascii_case(&b.release));
    candidates.truncate(40);
    SearchOutcome { candidates, notes }
}

// ── ZIP extraction (stored + raw deflate via miniz_oxide) ───────────────────

/// Subtitle files are small; refuse archives whose header claims or whose
/// stream expands to more than this (a crafted header can claim up to
/// 4 GiB and would otherwise be used as the decompression limit).
const MAX_SUBTITLE_BYTES: usize = 16 * 1024 * 1024;

fn inflate_raw(data: &[u8], expected: usize) -> Result<Vec<u8>, String> {
    if expected > MAX_SUBTITLE_BYTES {
        return Err(format!("zip entry too large ({expected} bytes)"));
    }
    miniz_oxide::inflate::decompress_to_vec_with_limit(data, expected.max(1024) + 1024)
        .map_err(|e| format!("inflate failed: {e:?}"))
}

fn read_u16(b: &[u8], at: usize) -> usize {
    u16::from_le_bytes([b[at], b[at + 1]]) as usize
}
fn read_u32(b: &[u8], at: usize) -> usize {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize
}

/// Extract the best subtitle entry from a ZIP archive.
/// Returns (extension, bytes).
pub fn unzip_subtitle(zip: &[u8]) -> Result<(String, Vec<u8>), String> {
    // Find End Of Central Directory.
    let eocd = (0..zip.len().saturating_sub(21))
        .rev()
        .find(|&i| zip[i..i + 4] == [0x50, 0x4B, 0x05, 0x06])
        .ok_or("not a zip archive")?;
    let count = read_u16(zip, eocd + 10);
    let mut at = read_u32(zip, eocd + 16);
    let mut best: Option<(i32, String, usize, usize, usize)> = None; // score, name, method, comp_size, local_off
    for _ in 0..count {
        if at + 46 > zip.len() || zip[at..at + 4] != [0x50, 0x4B, 0x01, 0x02] {
            break;
        }
        let method = read_u16(zip, at + 10);
        let comp_size = read_u32(zip, at + 20);
        let name_len = read_u16(zip, at + 28);
        let extra_len = read_u16(zip, at + 30);
        let comment_len = read_u16(zip, at + 32);
        let local_off = read_u32(zip, at + 42);
        // A corrupt central directory can claim a name longer than the
        // remaining archive: treat it as the end of the directory.
        let Some(raw_name) = zip.get(at + 46..at + 46 + name_len) else {
            break;
        };
        let name = String::from_utf8_lossy(raw_name).into_owned();
        at += 46 + name_len + extra_len + comment_len;
        let lower = name.to_ascii_lowercase();
        let score = if lower.ends_with(".srt") {
            4
        } else if lower.ends_with(".ass") || lower.ends_with(".ssa") {
            3
        } else if lower.ends_with(".vtt") {
            2
        } else if lower.ends_with(".sub") {
            1
        } else {
            continue;
        };
        if best.as_ref().map_or(true, |(s, ..)| score > *s) {
            best = Some((score, name, method, comp_size, local_off));
        }
    }
    let (_score, name, method, comp_size, local_off) = best.ok_or("no subtitle file inside zip")?;
    if local_off + 30 > zip.len() || zip[local_off..local_off + 4] != [0x50, 0x4B, 0x03, 0x04] {
        return Err("corrupt zip local header".into());
    }
    let uncomp_size = read_u32(zip, local_off + 22);
    let data_at = local_off + 30 + read_u16(zip, local_off + 26) + read_u16(zip, local_off + 28);
    let data = zip.get(data_at..data_at + comp_size).ok_or("corrupt zip entry")?;
    let bytes = match method {
        0 => data.to_vec(),
        8 => inflate_raw(data, uncomp_size)?,
        m => return Err(format!("unsupported zip method {m}")),
    };
    let ext = name.rsplit('.').next().unwrap_or("srt").to_ascii_lowercase();
    Ok((ext, bytes))
}

fn looks_like_subtitle(bytes: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(8192)]);
    head.contains("-->") || head.contains("[Script Info]") || head.trim_start().starts_with("WEBVTT")
}

/// One file-name component from untrusted text: keep ASCII letters,
/// digits, '-' and '_' only, lowercased and length-capped, so separators
/// and `..` can never form part of the path. Empty input -> `fallback`.
fn sanitize_component(raw: &str, fallback: &str, max: usize) -> String {
    let out: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .map(|c| c.to_ascii_lowercase())
        .take(max)
        .collect();
    if out.is_empty() { fallback.to_string() } else { out }
}

/// `<stem>.<lang>.<ext>` for the saved subtitle. `lang` (provider JSON) and
/// `ext` (zip member name) are untrusted, so both go through
/// sanitize_component and `ext` must be a known subtitle extension.
fn subtitle_file_name(stem: &str, lang: &str, ext: &str) -> String {
    let lang = sanitize_component(lang, "und", 32);
    let ext = sanitize_component(ext, "srt", 8);
    let ext = if ["srt", "ass", "ssa", "vtt", "sub"].contains(&ext.as_str()) {
        ext
    } else {
        "srt".to_string()
    };
    format!("{stem}.{lang}.{ext}")
}

/// Download a candidate and save it beside the video as
/// `<stem>.<lang>.<ext>`; falls back to `<config>/subs/` when the
/// video folder is not writable. Returns the saved path.
pub fn download_candidate(cand: &Candidate, video: &Path, config_dir: &Path) -> Result<PathBuf, String> {
    // SubtitleCat hrefs may contain spaces; encode them for WinHTTP.
    let url = cand.url.replace(' ', "%20");
    let (status, body) = http_get(&url, 16 * 1024 * 1024)?;
    if status != 200 {
        return Err(format!("{} download HTTP {status}", cand.provider));
    }
    let (ext, bytes) = if body.starts_with(b"PK\x03\x04") {
        unzip_subtitle(&body)?
    } else {
        let ext = url.rsplit('.').next().unwrap_or("srt").split('?').next().unwrap_or("srt").to_ascii_lowercase();
        (if ["srt", "ass", "ssa", "vtt", "sub"].contains(&ext.as_str()) { ext } else { "srt".into() }, body)
    };
    if !looks_like_subtitle(&bytes) {
        return Err("downloaded file does not look like a subtitle".into());
    }
    let stem = video.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "subtitle".into());
    let file_name = subtitle_file_name(&stem, &cand.lang, &ext);
    if let Some(dir) = video.parent() {
        let target = dir.join(&file_name);
        if std::fs::write(&target, &bytes).is_ok() {
            return Ok(target);
        }
    }
    let dir = config_dir.join("subs");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let target = dir.join(&file_name);
    std::fs::write(&target, &bytes).map_err(|e| e.to_string())?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_movie_and_episode() {
        let q = parse_filename(Path::new("Inception.2010.1080p.BrRip.x264.YIFY.mp4"));
        assert_eq!(q.title, "inception");
        assert_eq!(q.year, Some(2010));
        let q = parse_filename(Path::new("The.Big.Bang.Theory.S09E01.720p.HDTV.x264.mkv"));
        assert_eq!(q.title, "the big bang theory");
        assert_eq!((q.season, q.episode), (Some(9), Some(1)));
        let q = parse_filename(Path::new("1917.2019.2160p.WEB-DL.mkv"));
        assert_eq!(q.title, "1917");
        assert_eq!(q.year, Some(2019));
    }

    #[test]
    fn parse_subcat_html() {
        let html = r#"<a href="subs/1655/Inception.2010.1080p.BrRip.x264.html">x</a><a href="subs/1604/Inception.2010.html">y</a>"#;
        assert_eq!(parse_subcat_results(html).len(), 2);
        let detail = r#"<a id="download_en" onclick="log_download(1);" href="/subs/1655/Inception-en.srt">EN</a><a id="download_id" href="/subs/1655/Inception-id.srt">ID</a>"#;
        let cands = parse_subcat_detail(detail, "Inception.2010", &["en".into(), "id".into()], &[]);
        assert_eq!(cands.len(), 2);
        assert_eq!(cands[0].url, "https://www.subtitlecat.com/subs/1655/Inception-en.srt");
    }

    #[test]
    fn parse_subdl_json() {
        let body = r#"{"status":true,"subtitles":[{"release_name":"Inception.2010.1080p.BrRip.x264","lang":"EN","url":"/subtitle/123-456.zip","hearing_impaired":false},{"release_name":"Inception.2010.WEBRip","lang":"ID","url":"/subtitle/789-1.zip"}]}"#;
        let cands = parse_subdl(body, &tokens_of("Inception.2010.1080p.BrRip.x264"));
        assert_eq!(cands.len(), 2);
        assert_eq!(cands[0].lang, "en");
        assert_eq!(cands[0].url, "https://dl.subdl.com/subtitle/123-456.zip");
        assert!(cands[0].score > cands[1].score);
    }

    #[test]
    fn https_url_validation_and_candidate_hosts() {
        assert!(is_https_url("https://api.subdl.com/api/v1/subtitles?file_name=x"));
        assert!(is_https_url("https://www.subtitlecat.com/subs/1/a.srt"));
        assert!(!is_https_url("http://api.subdl.com/x"));
        assert!(!is_https_url("https://user:pass@evil.example/x"));
        assert!(!is_https_url("https://evil.example:8443/x"));
        assert!(!is_https_url("https://evil.example@good.example/x"));
        assert!(!is_https_url("https:///x"));
        assert!(!is_https_url("https://good.example\\@evil.example/x"));
        assert!(!is_https_url("https://good .example/x"));
        // Non-https SubDL result stays on SubDL.
        let body = r#"{"subtitles":[{"release_name":"X","lang":"EN","url":"http://evil.example/x.zip"}]}"#;
        let cands = parse_subdl(body, &[]);
        assert_eq!(cands.len(), 1);
        assert!(cands[0].url.starts_with("https://dl.subdl.com/"), "{}", cands[0].url);
        // SubtitleCat absolute hrefs with userinfo or http are skipped.
        let detail = r#"<a id="download_en" href="https://user@evil.example/a.srt">EN</a>"#;
        assert!(parse_subcat_detail(detail, "X", &["en".into()], &[]).is_empty());
        let detail = r#"<a id="download_en" href="http://evil.example/a.srt">EN</a>"#;
        assert!(parse_subcat_detail(detail, "X", &["en".into()], &[]).is_empty());
    }

    #[test]
    fn unzip_stored_entry() {
        // Minimal zip with one stored .srt entry, built by hand.
        let name = b"movie.en.srt";
        let data = b"1\n00:00:01,000 --> 00:00:02,000\nHello\n";
        let mut zip: Vec<u8> = Vec::new();
        let mut push16 = |z: &mut Vec<u8>, v: u16| z.extend_from_slice(&v.to_le_bytes());
        let mut push32 = |z: &mut Vec<u8>, v: u32| z.extend_from_slice(&v.to_le_bytes());
        push32(&mut zip, 0x04034b50);
        push16(&mut zip, 20); push16(&mut zip, 0); push16(&mut zip, 0);
        push16(&mut zip, 0); push16(&mut zip, 0); push32(&mut zip, 0);
        push32(&mut zip, data.len() as u32); push32(&mut zip, data.len() as u32);
        push16(&mut zip, name.len() as u16); push16(&mut zip, 0);
        zip.extend_from_slice(name);
        zip.extend_from_slice(data);
        let cd_at = zip.len();
        push32(&mut zip, 0x02014b50);
        push16(&mut zip, 20); push16(&mut zip, 20); push16(&mut zip, 0); push16(&mut zip, 0);
        push16(&mut zip, 0); push16(&mut zip, 0); push32(&mut zip, 0);
        push32(&mut zip, data.len() as u32); push32(&mut zip, data.len() as u32);
        push16(&mut zip, name.len() as u16);
        push16(&mut zip, 0); push16(&mut zip, 0); push16(&mut zip, 0); push16(&mut zip, 0);
        push32(&mut zip, 0); push32(&mut zip, 0);
        zip.extend_from_slice(name);
        let cd_size = zip.len() - cd_at;
        push32(&mut zip, 0x06054b50);
        push16(&mut zip, 0); push16(&mut zip, 0); push16(&mut zip, 1); push16(&mut zip, 1);
        push32(&mut zip, cd_size as u32); push32(&mut zip, cd_at as u32); push16(&mut zip, 0);
        let (ext, bytes) = unzip_subtitle(&zip).unwrap();
        assert_eq!(ext, "srt");
        assert_eq!(bytes, data);
    }

    #[test]
    fn subtitle_file_name_rejects_path_parts() {
        // Server-provided lang and zip-provided ext must stay one name
        // inside the target folder, with no separators and no `..`.
        for (lang, ext) in [
            ("../../evil", "srt"),
            ("..\\..\\evil", "srt"),
            ("en/../../x", "srt"),
            ("en", "srt/../../exe"),
            ("", ""),
        ] {
            let name = subtitle_file_name("movie", lang, ext);
            assert!(!name.contains('/'), "{name}");
            assert!(!name.contains('\\'), "{name}");
            assert!(!name.contains(".."), "{name}");
            assert!(name.starts_with("movie."), "{name}");
            assert!(Path::new(&name).components().count() == 1, "{name}");
        }
        assert_eq!(subtitle_file_name("movie", "EN", "SRT"), "movie.en.srt");
        assert_eq!(subtitle_file_name("movie", "../../evil", "zip"), "movie.evil.srt");
        assert_eq!(subtitle_file_name("movie", "", ""), "movie.und.srt");
    }

    #[test]
    fn percent_decode_utf8_and_bad_sequences() {
        assert_eq!(percent_decode("Inception%202010"), "Inception 2010");
        assert_eq!(percent_decode("a+b%20c"), "a b c");
        assert_eq!(percent_decode("%E2%82%AC"), "\u{20ac}");
        // `%` followed by a multi-byte char must not panic.
        assert_eq!(percent_decode("%\u{20ac}"), "%\u{20ac}");
        assert_eq!(percent_decode("ab%\u{20ac}cd"), "ab%\u{20ac}cd");
        assert_eq!(percent_decode("100%25"), "100%");
        assert_eq!(percent_decode("%4"), "%4");
        assert_eq!(percent_decode("%zz"), "%zz");
        assert_eq!(percent_decode("%%41"), "%A");
    }

    #[test]
    fn unzip_corrupt_metadata_is_error_not_panic() {
        // EOCD pointing at a central-directory entry whose name length
        // (0xFFFF) runs past the end of the archive.
        let mut zip: Vec<u8> = Vec::new();
        zip.extend_from_slice(&[0x50, 0x4B, 0x01, 0x02]);
        zip.extend_from_slice(&[0u8; 24]); // rest of the 46-byte CD header before name_len
        zip.extend_from_slice(&0xFFFFu16.to_le_bytes()); // name_len at +28
        zip.extend_from_slice(&0u16.to_le_bytes()); // extra_len
        zip.extend_from_slice(&0u16.to_le_bytes()); // comment_len
        zip.extend_from_slice(&[0u8; 12]); // disk/attrs/local offset to 46 bytes
        zip.extend_from_slice(&[0x50, 0x4B, 0x05, 0x06]);
        zip.extend_from_slice(&[0u8; 10]);
        zip.extend_from_slice(&1u16.to_le_bytes()); // entries on disk
        zip.extend_from_slice(&1u16.to_le_bytes()); // entries total
        zip.extend_from_slice(&0u32.to_le_bytes()); // cd size
        zip.extend_from_slice(&0u32.to_le_bytes()); // cd offset
        zip.extend_from_slice(&0u16.to_le_bytes()); // comment len
        assert!(unzip_subtitle(&zip).is_err());
        // Truncated / non-zip input is a clean error too.
        assert!(unzip_subtitle(b"").is_err());
        assert!(unzip_subtitle(b"PK\x03\x04").is_err());
    }

    #[test]
    fn unzip_deflate_rejects_huge_claimed_size() {
        let data = b"1\n00:00:01,000 --> 00:00:02,000\nHello\n".to_vec();
        let comp = miniz_oxide::deflate::compress_to_vec(&data, 6);
        let name = b"movie.en.srt";
        let build = |uncomp_field: u32| -> Vec<u8> {
            let mut zip: Vec<u8> = Vec::new();
            let mut push16 = |z: &mut Vec<u8>, v: u16| z.extend_from_slice(&v.to_le_bytes());
            let mut push32 = |z: &mut Vec<u8>, v: u32| z.extend_from_slice(&v.to_le_bytes());
            push32(&mut zip, 0x04034b50);
            push16(&mut zip, 20); push16(&mut zip, 0); push16(&mut zip, 8);
            push16(&mut zip, 0); push16(&mut zip, 0); push32(&mut zip, 0);
            push32(&mut zip, comp.len() as u32); push32(&mut zip, uncomp_field);
            push16(&mut zip, name.len() as u16); push16(&mut zip, 0);
            zip.extend_from_slice(name);
            zip.extend_from_slice(&comp);
            let cd_at = zip.len();
            push32(&mut zip, 0x02014b50);
            push16(&mut zip, 20); push16(&mut zip, 20); push16(&mut zip, 0); push16(&mut zip, 8);
            push16(&mut zip, 0); push16(&mut zip, 0); push32(&mut zip, 0);
            push32(&mut zip, comp.len() as u32); push32(&mut zip, uncomp_field);
            push16(&mut zip, name.len() as u16);
            push16(&mut zip, 0); push16(&mut zip, 0); push16(&mut zip, 0); push16(&mut zip, 0);
            push32(&mut zip, 0); push32(&mut zip, 0);
            zip.extend_from_slice(name);
            let cd_size = zip.len() - cd_at;
            push32(&mut zip, 0x06054b50);
            push16(&mut zip, 0); push16(&mut zip, 0); push16(&mut zip, 1); push16(&mut zip, 1);
            push32(&mut zip, cd_size as u32); push32(&mut zip, cd_at as u32); push16(&mut zip, 0);
            zip
        };
        let (ext, out) = unzip_subtitle(&build(data.len() as u32)).unwrap();
        assert_eq!(ext, "srt");
        assert_eq!(out, data);
        assert!(unzip_subtitle(&build(0xFFFF_FFFF)).is_err());
    }
}
