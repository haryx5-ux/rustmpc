// RustMPC — sleek Windows media player with MPC-class efficiency.
// Stage 3: libmpv (wid/D3D11/d3d11va) + native Direct2D overlay strips.
#![windows_subsystem = "windows"]

mod library;
mod lyrics;
mod overlay;
mod playlist;
mod playlists;
mod preview;
mod settings;
mod smtc;
mod discord;
mod subs;
mod ui;
mod win;

use library::{Library, ScanResult};
use overlay::Overlay;
use playlist::Item;
use rustmpc_engine::{Event, HwMode, MediaInfo, Player};
use settings::Settings;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Instant;
use ui::{Action, Control, HomeHit, HomeView, Layout, LibHit, LibView, NavItem, NavView, Panel, PlDockHit, PlDockView, PlsHit, PlsView, Popup, PopupModel, RowKind, Snapshot};
use win::*;

static APP: AtomicPtr<App> = AtomicPtr::new(std::ptr::null_mut());

const MEDIA_EXTS: &[&str] = &[
    "mp4", "mkv", "webm", "mov", "avi", "mp3", "flac", "wav", "ogg", "m4a", "aac",
    "opus", "ts", "m2ts", "wmv", "flv", "mpg", "mpeg", "3gp", "wma", "m4v", "vob",
    "ogv", "3g2", "f4v", "aiff", "ape",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Drag {
    Seek,
    Volume,
}

struct Osd {
    label: String,
    frac: Option<f32>,
    volume: bool,
    at: Instant,
}

struct PopupView {
    model: PopupModel,
    content_h: f32,
    scroll_max: f32,
    // window rect in logical client coordinates
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

pub struct App {
    settings: Settings,
    player: Option<Player>,
    overlay: Option<Overlay>,
    main_wnd: HWND,
    video_wnd: HWND,
    top_wnd: HWND,
    bottom_wnd: HWND,
    popup_wnd: HWND,
    /// Second popup surface: playlist context menu, floats over the
    /// playlist panel instead of replacing it.
    popup2_wnd: HWND,
    orig_video_proc: Option<WndProc>,
    playlist: Vec<Item>,
    pl_selected: Vec<bool>,
    pl_anchor: usize,
    pl_menu_pos: (f32, f32),
    /// 0 off, 1 repeat playlist, 2 repeat one, 3 shuffle.
    repeat_mode: u8,
    playlist_path: Option<PathBuf>,
    menu_pos: (f32, f32),
    /// When a Panel/SubDownload was opened from the right-click menu,
    /// it opens at the menu position instead of the right edge.
    panel_anchor: Option<(f32, f32)>,
    eof_handled: bool,
    /// EOF signals count only after the current file's FileLoaded:
    /// eof-reached stays true from the previous file during loadfile,
    /// which otherwise cascades advance_eof (repeat/shuffle bug).
    eof_armed: bool,
    /// Set while a replay/seek from EOF is in flight. EOF polling pauses
    /// until mpv reports eof-reached false, so the stale EOF state cannot
    /// call advance_eof() (skip to next, or swallow the next real EOF).
    eof_rewind_pending: bool,
    overlay_state: i8,
    pl_show_durations: bool,
    pl_hide_missing: bool,
    /// Search-box state for the docked playlist side panel (mockup).
    pl_query: String,
    pl_search_focus: bool,
    pl_hover: Option<PlDockHit>,
    pl_scroll: f32,
    playlist_name: String,
    pending_subtitle: Option<PathBuf>,
    pl_props: Option<usize>,
    index: usize,
    idle: bool,
    info: MediaInfo,
    popup: Option<Popup>,
    scroll: f32,
    popup_view: Option<PopupView>,
    /// Context menu over the playlist panel (PlaylistMenu/Sort/Options);
    /// `popup` stays Playlist so the panel keeps painting underneath.
    pl_menu: Option<Popup>,
    pl_menu_scroll: f32,
    pl_menu_view: Option<PopupView>,
    layout: Option<Layout>,
    w_log: f32,
    hover: Option<Control>,
    pressed: Option<Control>,
    press_strip: u8,
    drag: Option<Drag>,
    drag_frac: Option<f32>,
    hover_seek: Option<f32>,
    // Seek preview (0.4.11): worker channels + latest frame.
    preview_tx: Option<Sender<preview::PreviewReq>>,
    preview_rx: Option<Receiver<preview::PreviewFrame>>,
    preview_frame: Option<preview::PreviewFrame>,
    preview_visible: bool,
    preview_req_at: Instant,
    preview_req_secs: f64,
    preview_wnd: HWND,
    /// Handle of the preview worker thread, joined before its hidden
    /// host window is destroyed on exit.
    preview_join: Option<std::thread::JoinHandle<()>>,
    hover_since: Instant,
    tip_shown: bool,
    hover_cursor: u8,
    last_seek_send: Instant,
    controls_visible: bool,
    force_hide_controls: bool,
    force_show_controls: bool,
    last_mouse_move: Instant,
    last_cursor: Point,
    fullscreen: bool,
    saved_rect: Rect,
    osd: Option<Osd>,
    mirrored: bool,
    frame_mode: u8,
    ar_diff: bool,
    flipped: bool,
    stereo: u8,
    on_top: bool,
    mini: bool,
    pre_mini_rect: Rect,
    pre_mini_on_top: bool,
    skip: Option<(f64, Instant)>,
    needs_repaint: bool,
    last_cw: i32,
    last_ch: i32,
    last_scale: f32,
    tick_count: u64,
    started: Instant,
    quit_after_secs: u64,
    stats_log: Option<std::fs::File>,
    pending_single_click: Option<Instant>,
    load_time: Instant,
    capture_path: Option<String>,
    capture_delay_ms: u64,
    capture_done: bool,
    capture_stage: u8,
    debug_mode: Option<String>,
    selftest: bool,
    selftest_step: usize,
    st_muted0: bool,
    // Stage 3 library.
    library: Library,
    lib_view: Vec<usize>,
    lib_tab: u8,
    lib_query: String,
    lib_search_focus: bool,
    lib_selected: Option<usize>,
    lib_hover: Option<LibHit>,
    lib_scroll: f32,
    lib_scanning: bool,
    lib_scan_rx: Option<Receiver<ScanResult>>,
    lib_thumb_tx: Option<Sender<(u64, PathBuf, u32, u32)>>,
    lib_thumb_rx: Option<Receiver<(u64, Option<(u32, u32, Arc<Vec<u8>>)>)>>,
    lib_thumbs: ui::ThumbMap,
    lib_thumb_pending: HashSet<u64>,
    pending_resume: Option<f64>,
    current_path: Option<PathBuf>,
    /// Cover-art cache key for the current audio file: (path, key).
    /// Metadata is read once per file, not on every tick and repaint.
    music_cover_cache: Option<(PathBuf, Option<u64>)>,
    suppress_video_click_until: Option<Instant>,
    st_lib_folders: Vec<PathBuf>,
    st_lib_entries: Vec<library::Entry>,
    st_wheel_pos: f64,
    // UI revamp shell (0.3.3+): left drawer state, right dock state.
    nav_hover: Option<NavItem>,
    nav_active: NavItem,
    right_dock: bool,
    // Playlists manager (0.3.4): right docked panel state.
    pls_store: playlists::PlsStore,
    pls_entries: Vec<playlists::PlsEntry>,
    pls_hover: Option<PlsHit>,
    pls_scroll: f32,
    // Home landing (0.3.5).
    recent: playlists::RecentStore,
    home_hover: Option<HomeHit>,
    home_scroll: f32,
    home_folder_expanded: Vec<bool>,
    home_continue: Vec<usize>,
    home_favs: Vec<usize>,
    // Subtitle download.
    sub_rx: Option<Receiver<SubEvent>>,
    sub_status: String,
    sub_candidates: Vec<subs::Candidate>,
    sub_rows: Vec<(String, String)>,
    sub_for: Option<PathBuf>,
    sub_auto_pick: bool,
    sub_info_refresh: Option<Instant>,
    /// Bottom-bar status pill: (label, kind 0=busy 1=ok 2=error, since).
    sub_notice: Option<(String, u8, Instant)>,
    /// Language label of a just-downloaded subtitle awaiting the
    /// selected-track confirmation before the panel closes.
    sub_pending_lang: Option<String>,
    sub_active_tries: u8,
    /// Scheduled auto-download check after FileLoaded.
    sub_auto_at: Option<Instant>,
    /// Paths already auto-searched this session (no repeat searches).
    sub_auto_done: std::collections::HashSet<PathBuf>,
    /// Current track lyrics (path they belong to, parsed lines).
    lyrics: Option<(PathBuf, lyrics::Lyrics)>,
    lyrics_active: i32,
    lyrics_rx: Option<std::sync::mpsc::Receiver<(PathBuf, Result<lyrics::Lyrics, String>)>>,
    lyrics_at: Option<Instant>,
    lyrics_done: std::collections::HashSet<PathBuf>,
    /// Windows System Media Transport Controls (media flyout / keys).
    smtc: smtc::Smtc,
    /// Optional Discord Rich Presence (local IPC; needs a Discord app ID).
    discord: discord::Discord,
}

enum SubEvent {
    SearchDone(subs::SearchOutcome),
    DownloadDone(Result<PathBuf, String>),
}

/// Tick-level EOF decision: count eof-reached once per file, never during
/// repeat-one (mpv loops) and never while a rewind from EOF is pending.
fn eof_should_advance(
    armed: bool,
    handled: bool,
    rewind_pending: bool,
    eof_reached: bool,
    repeat_mode: u8,
) -> bool {
    armed && !handled && !rewind_pending && eof_reached && repeat_mode != 2
}

/// A subtitle result belongs to the file it was requested for; apply it
/// only while that file is still the one on screen.
fn sub_result_matches(
    sub_for: Option<&std::path::Path>,
    current: Option<&std::path::Path>,
    idle: bool,
) -> bool {
    !idle && sub_for.is_some() && sub_for == current
}

impl App {
    fn player(&self) -> &Player {
        self.player.as_ref().expect("player")
    }
    fn player_mut(&mut self) -> &mut Player {
        self.player.as_mut().expect("player")
    }

    fn is_music(&self) -> bool {
        !self.idle && self.current_path.as_deref().map(library::is_audio).unwrap_or(false)
    }

    fn set_repeat_mode(&mut self, mode: u8) {
        self.repeat_mode = mode;
        self.player().set_loop_file(mode == 2);
        self.needs_repaint = true;
    }

    /// Push playback state to SMTC; the module throttles timeline updates
    /// and only sends metadata/buttons/status when they actually change.
    fn smtc_sync(&mut self) {
        let active = !self.idle && self.current_path.is_some();
        let mut title = self.info.title.trim().to_string();
        let mut artist = self.info.artist.trim().to_string();
        if title.is_empty() {
            title = self
                .current_path
                .as_deref()
                .and_then(|p| p.file_stem())
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "RustMPC".into());
            if artist.is_empty() {
                if let Some((a, t)) = title.split_once(" - ") {
                    artist = a.trim().into();
                    title = t.trim().into();
                }
            }
        }
        let duration = if self.info.duration > 0.0 {
            self.info.duration
        } else {
            self.player().duration()
        };
        let state = smtc::SmtcState {
            enabled: active || !self.playlist.is_empty(),
            active,
            playing: active && !self.player().paused(),
            title,
            artist,
            album: self.info.album.trim().to_string(),
            music: self.is_music(),
            position: if active { self.player().position() } else { 0.0 },
            duration,
            rate: self.player().speed(),
            can_next: (self.repeat_mode == 3 && self.playlist.len() > 1)
                || self.index + 1 < self.playlist.len(),
            can_prev: self.index > 0,
            shuffle: self.repeat_mode == 3,
            repeat: match self.repeat_mode {
                1 => 1,
                2 => 2,
                _ => 0,
            },
        };
        self.smtc.sync(&state);
        self.discord.sync(&state);
    }

    fn toast(&mut self, text: String) {
        self.osd = Some(Osd { label: text, frac: None, volume: false, at: Instant::now() });
        self.show_controls();
        self.needs_repaint = true;
    }

    fn set_sub_notice(&mut self, label: String, kind: u8) {
        self.sub_notice = Some((label, kind, Instant::now()));
        self.show_controls();
        self.needs_repaint = true;
    }

    fn sub_langs(&self) -> Vec<String> {
        let langs: Vec<String> = self.settings.subs_langs.split(',').map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty()).collect();
        if langs.is_empty() { vec!["en".into(), "id".into()] } else { langs }
    }

    fn start_sub_search(&mut self, auto_pick: bool, open_panel: bool) {
        let Some(path) = self.current_path.clone() else {
            self.toast("No video playing".into());
            return;
        };
        self.sub_auto_pick = auto_pick;
        self.sub_for = Some(path.clone());
        self.sub_candidates.clear();
        self.sub_rows.clear();
        self.sub_status = "Searching SubDL + SubtitleCat\u{2026}".into();
        self.set_sub_notice("Searching subtitles\u{2026}".into(), 0);
        if open_panel {
            self.popup = Some(Popup::SubDownload);
            self.scroll = 0.0;
        }
        let (tx, rx) = channel();
        self.sub_rx = Some(rx);
        let langs = self.sub_langs();
        let key = self.settings.subdl_api_key.clone();
        std::thread::spawn(move || {
            let _ = tx.send(SubEvent::SearchDone(subs::search_all(&path, &langs, &key)));
        });
        self.show_controls();
        self.needs_repaint = true;
        self.flush();
    }

    /// True when a subtitle in the first preferred language already
    /// exists (embedded track or external file beside the video).
    fn has_preferred_sub(&self, path: &std::path::Path) -> bool {
        let first = self.sub_langs().into_iter().next().unwrap_or_else(|| "en".into());
        let lang_match = |lang: &str| {
            let l = lang.to_ascii_lowercase();
            l == first || l.starts_with(&first) || (first == "en" && (l == "eng" || l.contains("english")))
        };
        if self.info.tracks.iter().any(|t| t.kind == "sub" && lang_match(&t.lang)) {
            return true;
        }
        if let Some(stem) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) {
            if let Some(dir) = path.parent() {
                for ext in ["srt", "ass", "ssa", "vtt"] {
                    if dir.join(format!("{stem}.{ext}")).exists()
                        || dir.join(format!("{stem}.{first}.{ext}")).exists()
                    {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Auto-download on play: scheduled shortly after FileLoaded so
    /// track info has settled. Background only, no panel.
    fn maybe_auto_subs(&mut self) {
        let Some(at) = self.sub_auto_at else { return };
        if at.elapsed() < std::time::Duration::from_millis(1500) {
            return;
        }
        self.sub_auto_at = None;
        if !self.settings.subs_auto || self.idle || self.sub_rx.is_some() {
            return;
        }
        let Some(path) = self.current_path.clone() else { return };
        if library::is_audio(&path) || self.sub_auto_done.contains(&path) {
            return;
        }
        // Only search names that look like a movie/episode release.
        let q = subs::parse_filename(&path);
        if q.year.is_none() && q.episode.is_none() {
            return;
        }
        self.info = self.player().media_info();
        if self.has_preferred_sub(&path) {
            return;
        }
        self.sub_auto_done.insert(path);
        self.start_sub_search(true, false);
    }

    /// Lyrics on play: local .lrc first, else LRCLIB in background.
    fn maybe_auto_lyrics(&mut self) {
        let Some(at) = self.lyrics_at else { return };
        if at.elapsed() < std::time::Duration::from_millis(1200) {
            return;
        }
        self.lyrics_at = None;
        if self.idle || self.lyrics_rx.is_some() {
            return;
        }
        let Some(path) = self.current_path.clone() else { return };
        if !library::is_audio(&path) {
            return;
        }
        if self.lyrics.as_ref().map(|(p, _)| p == &path).unwrap_or(false) {
            return;
        }
        self.lyrics = None;
        self.lyrics_active = -1;
        if let Some(l) = lyrics::load_local(&path) {
            self.set_sub_notice("Lyrics loaded".into(), 1);
            self.lyrics = Some((path, l));
            self.needs_repaint = true;
            return;
        }
        if !self.settings.lyrics_auto || self.lyrics_done.contains(&path) {
            return;
        }
        self.info = self.player().media_info();
        let (mut artist, mut title) = (self.info.artist.clone(), self.info.title.clone());
        if title.trim().is_empty() || artist.trim().is_empty() {
            // Incomplete tags: a "Artist - Title" file name is a matched
            // pair, so it wins over a lone title/artist tag.
            let (fa, ft) = lyrics::parse_filename(&path);
            if !fa.is_empty() {
                artist = fa;
                title = ft;
            } else {
                if artist.trim().is_empty() {
                    artist = fa;
                }
                if title.trim().is_empty() {
                    title = ft;
                }
            }
        }
        if title.trim().is_empty() {
            return;
        }
        let album = self.info.album.clone();
        let dur = if self.info.duration > 0.0 { self.info.duration } else { self.player().duration() };
        self.lyrics_done.insert(path.clone());
        self.set_sub_notice("Searching lyrics\u{2026}".into(), 0);
        // Stable per-install identifier for LiriQo's X-Client-ID: random
        // and stored locally, not derived from the config path.
        let client_id = settings::client_id();
        let (tx, rx) = std::sync::mpsc::channel();
        self.lyrics_rx = Some(rx);
        std::thread::spawn(move || {
            let r = lyrics::fetch(&artist, &title, &album, dur, &client_id);
            let _ = tx.send((path, r));
        });
    }

    fn poll_lyrics(&mut self) {
        let Some(rx) = &self.lyrics_rx else { return };
        match rx.try_recv() {
            Ok((path, Ok(l))) => {
                self.lyrics_rx = None;
                if self.current_path.as_ref() == Some(&path) {
                    lyrics::save_local(&path, &l);
                    self.set_sub_notice(if l.synced { "Lyrics active".into() } else { "Lyrics loaded".into() }, 1);
                    self.lyrics = Some((path, l));
                    self.lyrics_active = -1;
                    self.needs_repaint = true;
                }
            }
            Ok((path, Err(e))) => {
                self.lyrics_rx = None;
                if self.current_path.as_ref() == Some(&path) {
                    self.set_sub_notice(e, 2);
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.lyrics_rx = None,
        }
    }

    /// Highlight follows playback position; repaint only on line change.
    fn update_lyrics_active(&mut self) {
        let Some((path, l)) = &self.lyrics else { return };
        if self.current_path.as_ref() != Some(path) || !self.is_music() {
            return;
        }
        let pos = self.player().position();
        let active = if l.synced {
            let mut a = -1i32;
            for (i, (t, _)) in l.lines.iter().enumerate() {
                if *t <= pos {
                    a = i as i32;
                } else {
                    break;
                }
            }
            a
        } else {
            let dur = self.player().duration();
            if dur > 0.0 && !l.lines.is_empty() {
                (((pos / dur) * l.lines.len() as f64) as i32).min(l.lines.len() as i32 - 1)
            } else {
                0
            }
        };
        if active != self.lyrics_active {
            self.lyrics_active = active;
            self.needs_repaint = true;
        }
    }

    fn pick_sub(&mut self, i: usize) {
        if self.sub_rx.is_some() {
            return; // a search/download is already running
        }
        let (Some(cand), Some(video)) = (self.sub_candidates.get(i).cloned(), self.sub_for.clone()) else { return };
        self.sub_pending_lang = Some(cand.lang.to_ascii_uppercase());
        self.sub_status = format!("Downloading {} {} subtitle\u{2026}", cand.lang.to_ascii_uppercase(), cand.provider);
        self.set_sub_notice(format!("Downloading {} subtitle ({})\u{2026}", cand.lang.to_ascii_uppercase(), cand.provider), 0);
        let (tx, rx) = channel();
        self.sub_rx = Some(rx);
        let config = settings::config_dir();
        std::thread::spawn(move || {
            let _ = tx.send(SubEvent::DownloadDone(subs::download_candidate(&cand, &video, &config)));
        });
        self.needs_repaint = true;
        self.flush();
    }

    fn poll_subs(&mut self) {
        // Expire finished notices (busy ones stay until replaced).
        if matches!(&self.sub_notice, Some((_, 0, _))) && self.controls_visible {
            self.needs_repaint = true; // pulse animation
        }
        if let Some((_, kind, at)) = &self.sub_notice {
            if *kind != 0 && at.elapsed() > std::time::Duration::from_secs(4) {
                self.sub_notice = None;
                self.needs_repaint = true;
            }
        }
        if let Some(at) = self.sub_info_refresh {
            if at.elapsed() > std::time::Duration::from_millis(400) {
                self.info = self.player().media_info();
                self.needs_repaint = true;
                if let Some(lang) = self.sub_pending_lang.clone() {
                    let active = self.info.tracks.iter().any(|t| t.kind == "sub" && t.selected);
                    if active {
                        self.sub_info_refresh = None;
                        self.sub_pending_lang = None;
                        self.sub_status = format!("Subtitles active \u{b7} {lang}");
                        self.set_sub_notice(format!("Subtitles active \u{b7} {lang}"), 1);
                        if self.popup == Some(Popup::SubDownload) {
                            self.close_popup();
                        }
                    } else if self.sub_active_tries < 5 {
                        self.sub_active_tries += 1;
                        self.sub_info_refresh = Some(Instant::now());
                    } else {
                        self.sub_info_refresh = None;
                        self.sub_pending_lang = None;
                        self.set_sub_notice("Subtitle downloaded (not confirmed active)".into(), 2);
                    }
                } else {
                    self.sub_info_refresh = None;
                }
            }
        }
        let Some(rx) = &self.sub_rx else { return };
        match rx.try_recv() {
            Ok(SubEvent::SearchDone(outcome)) => {
                self.sub_rx = None;
                if !sub_result_matches(self.sub_for.as_deref(), self.current_path.as_deref(), self.idle) {
                    // The file changed while the search ran: drop the result.
                    self.sub_auto_pick = false;
                    self.needs_repaint = true;
                    return;
                }
                self.sub_candidates = outcome.candidates;
                self.sub_rows = self.sub_candidates.iter().map(|c| {
                    let mut text = c.release.clone();
                    if text.chars().count() > 52 {
                        text = text.chars().take(51).collect::<String>() + "\u{2026}";
                    }
                    (text, format!("{} \u{b7} {}", c.lang.to_ascii_uppercase(), c.provider))
                }).collect();
                self.sub_status = if self.sub_candidates.is_empty() {
                    let mut s = "No subtitles found".to_string();
                    if !outcome.notes.is_empty() {
                        s.push_str(&format!(" ({})", outcome.notes.join("; ")));
                    }
                    s
                } else if outcome.notes.is_empty() {
                    format!("{} found \u{2014} click to download", self.sub_candidates.len())
                } else {
                    format!("{} found ({})", self.sub_candidates.len(), outcome.notes.join("; "))
                };
                if self.sub_candidates.is_empty() {
                    self.set_sub_notice("No subtitles found".into(), 2);
                } else {
                    self.set_sub_notice(format!("{} subtitles found \u{2014} pick one", self.sub_candidates.len()), 1);
                }
                self.needs_repaint = true;
                if self.sub_auto_pick && !self.sub_candidates.is_empty() {
                    self.sub_auto_pick = false;
                    self.pick_sub(0);
                }
            }
            Ok(SubEvent::DownloadDone(Ok(saved))) => {
                self.sub_rx = None;
                if !sub_result_matches(self.sub_for.as_deref(), self.current_path.as_deref(), self.idle) {
                    // Saved for a file that is no longer current: keep the
                    // file, but do not add it to the file now playing.
                    self.sub_info_refresh = None;
                    self.sub_pending_lang = None;
                    self.sub_active_tries = 0;
                    self.needs_repaint = true;
                    return;
                }
                self.player().cmd(&["sub-add", &saved.to_string_lossy(), "select"]);
                self.settings.subtitles_on = true;
                self.sub_active_tries = 0;
                self.sub_info_refresh = Some(Instant::now());
                let name = saved.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                self.sub_status = format!("Downloaded {name} \u{2014} loading\u{2026}");
                self.set_sub_notice(format!("Subtitle downloaded \u{b7} {name}"), 0);
                self.needs_repaint = true;
            }
            Ok(SubEvent::DownloadDone(Err(e))) => {
                self.sub_rx = None;
                self.sub_pending_lang = None;
                self.sub_status = format!("Download failed: {e}");
                self.toast(format!("Subtitle download failed: {e}"));
                self.needs_repaint = true;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.sub_rx = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
    }

    fn volume_osd(&mut self) {
        let p = self.player();
        let muted = p.muted();
        let vol = p.volume();
        let label = if muted { "Muted".to_string() } else { format!("{}%", vol.round() as i32) };
        let frac = if muted { 0.0 } else { (vol / ui::VOL_MAX).clamp(0.0, 1.0) as f32 };
        self.osd = Some(Osd { label, frac: Some(frac), volume: true, at: Instant::now() });
        self.show_controls();
        self.needs_repaint = true;
    }

    fn show_controls(&mut self) {
        self.last_mouse_move = Instant::now();
        if !self.controls_visible {
            self.controls_visible = true;
            self.needs_repaint = true;
        }
    }

    fn hide_controls(&mut self) {
        if self.controls_visible
            && !self.idle
            && self.popup.is_none()
            && self.drag.is_none()
        {
            self.controls_visible = false;
            self.pressed = None;
            self.hover = None;
            self.hover_seek = None;
            self.tip_shown = false;
            unsafe {
                ShowWindow(self.top_wnd, SW_HIDE);
                ShowWindow(self.bottom_wnd, SW_HIDE);
                ShowWindow(self.popup_wnd, SW_HIDE);
                ShowWindow(self.popup2_wnd, SW_HIDE);
            }
        }
    }

    /// Reposition / resize the strip windows and repaint when geometry changed.
    fn layout(&mut self) {
        unsafe {
            let mut rc = Rect::default();
            GetClientRect(self.main_wnd, &mut rc);
            let (cw, ch) = (rc.w().max(1), rc.h().max(1));
            let scale = self.overlay.as_ref().map(|o| o.scale).unwrap_or(1.0);
            // Right docks cut the video area (mockup); the left drawer
            // overlays. The playlist dock is wider than the Playlists one.
            let dock_px = if self.right_dock && !self.fullscreen {
                let dock_w = if self.popup == Some(Popup::Playlist) {
                    ui::PL_DOCK_W
                } else {
                    ui::RIGHT_DOCK_W
                };
                (dock_w * scale).round() as i32
            } else {
                0
            };
            let vw = (cw - dock_px).max(1);
            MoveWindow(self.video_wnd, 0, 0, vw, ch, 1);
            let top_h = (ui::TOP_STRIP_H * scale).round() as i32;
            let bot_h = (ui::BOTTOM_H * scale).round() as i32;
            if IsIconic(self.main_wnd) != 0 {
                ShowWindow(self.top_wnd, SW_HIDE);
                ShowWindow(self.bottom_wnd, SW_HIDE);
                ShowWindow(self.popup_wnd, SW_HIDE);
                ShowWindow(self.popup2_wnd, SW_HIDE);
                // Restore to the same size must still repaint: the
                // strips were hidden (and must never be painted at
                // minimized geometry, which is ~160px wide).
                self.needs_repaint = true;
                return;
            }
            let mut origin = Point { x: 0, y: 0 };
            ClientToScreen(self.main_wnd, &mut origin);
            let size_changed = cw != self.last_cw || ch != self.last_ch || (scale - self.last_scale).abs() > 1e-4;
            self.last_cw = cw;
            self.last_ch = ch;
            self.last_scale = scale;
            // Always move/resize the strips with the window, even on a
            // size change: paint present() also does this, but geometry
            // must be right even if that paint is skipped or stale.
            SetWindowPos(self.top_wnd, std::ptr::null_mut(), origin.x, origin.y, cw, top_h, SWP_NOZORDER | SWP_NOACTIVATE);
            SetWindowPos(self.bottom_wnd, std::ptr::null_mut(), origin.x, origin.y + ch - bot_h, cw, bot_h, SWP_NOZORDER | SWP_NOACTIVATE);
            if let Some(pv) = &self.popup_view {
                let px = origin.x + (pv.x * scale).round() as i32;
                let py = origin.y + (pv.y * scale).round() as i32;
                let pw = (pv.w * scale).round() as i32;
                let ph = (pv.h * scale).round() as i32;
                SetWindowPos(self.popup_wnd, std::ptr::null_mut(), px, py, pw, ph, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            if let Some(pv) = &self.pl_menu_view {
                let px = origin.x + (pv.x * scale).round() as i32;
                let py = origin.y + (pv.y * scale).round() as i32;
                let pw = (pv.w * scale).round() as i32;
                let ph = (pv.h * scale).round() as i32;
                SetWindowPos(self.popup2_wnd, std::ptr::null_mut(), px, py, pw, ph, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            if size_changed {
                self.w_log = cw as f32 / scale;
                if self.idle || self.is_music() {
                    InvalidateRect(self.main_wnd, std::ptr::null(), 0);
                }
                if self.controls_visible {
                    self.needs_repaint = true;
                }
            }
            if self.controls_visible {
                self.flush();
            }
        }
    }

    fn toggle_fullscreen(&mut self) {
        unsafe {
            if self.fullscreen {
                SetWindowLongPtrW(self.main_wnd, GWL_STYLE, (WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN | WS_VISIBLE) as isize);
                let r = self.saved_rect;
                SetWindowPos(self.main_wnd, std::ptr::null_mut(), r.left, r.top, r.w(), r.h(), SWP_NOZORDER | SWP_FRAMECHANGED);
                self.fullscreen = false;
            } else {
                if self.mini {
                    self.toggle_mini();
                }
                GetWindowRect(self.main_wnd, &mut self.saved_rect);
                let mon = monitor_rect(self.main_wnd);
                SetWindowLongPtrW(self.main_wnd, GWL_STYLE, (WS_POPUP | WS_CLIPCHILDREN | WS_VISIBLE) as isize);
                SetWindowPos(self.main_wnd, std::ptr::null_mut(), mon.left, mon.top, mon.w(), mon.h(), SWP_NOZORDER | SWP_FRAMECHANGED);
                self.fullscreen = true;
            }
        }
        self.layout();
        self.show_controls();
        self.needs_repaint = true;
        self.flush();
    }

    /// MPC Video Frame Half/Normal/Double Size: resize the window so the
    /// client area is `factor` x the video's native size (rotation swaps
    /// the axes). Clamped to the minimum track size and the monitor.
    fn resize_to_video(&mut self, factor: f64) {
        if self.idle || self.info.width <= 0 || self.info.height <= 0 {
            self.toast("No video".into());
            return;
        }
        if self.fullscreen {
            self.toggle_fullscreen();
        }
        if self.mini {
            self.toggle_mini();
        }
        let rot = self.player().rotate_deg();
        let (vw, vh) = if rot == 90 || rot == 270 {
            (self.info.height as f64, self.info.width as f64)
        } else {
            (self.info.width as f64, self.info.height as f64)
        };
        unsafe {
            if IsZoomed(self.main_wnd) != 0 {
                ShowWindow(self.main_wnd, SW_RESTORE);
            }
            let mut win = Rect::default();
            let mut client = Rect::default();
            GetWindowRect(self.main_wnd, &mut win);
            GetClientRect(self.main_wnd, &mut client);
            let frame_w = (win.w() - client.w()).max(0);
            let frame_h = (win.h() - client.h()).max(0);
            let mon = monitor_rect(self.main_wnd);
            let tw = ((vw * factor).round() as i32 + frame_w).clamp(640, mon.w().max(640));
            let th = ((vh * factor).round() as i32 + frame_h).clamp(400, mon.h().max(400));
            let x = win.left.clamp(mon.left, (mon.right - tw).max(mon.left));
            let y = win.top.clamp(mon.top, (mon.bottom - th).max(mon.top));
            SetWindowPos(self.main_wnd, std::ptr::null_mut(), x, y, tw, th, SWP_NOZORDER | SWP_FRAMECHANGED);
        }
        self.toast(format!("{}%", (factor * 100.0).round() as i64));
        self.layout();
        self.show_controls();
        self.needs_repaint = true;
        self.flush();
    }

    /// Mini player: compact 640x360 (logical) always-on-top window.
    /// Entering saves the current rect and on-top state; leaving restores
    /// both. The bottom bar is unchanged - 640 wide is where its row
    /// layout still fits, narrower would collide with the transport.
    fn toggle_mini(&mut self) {
        self.close_popup();
        unsafe {
            if self.mini {
                self.mini = false;
                let r = self.pre_mini_rect;
                if r.w() > 0 && r.h() > 0 {
                    SetWindowPos(self.main_wnd, std::ptr::null_mut(), r.left, r.top, r.w(), r.h(), SWP_NOZORDER | SWP_FRAMECHANGED);
                }
                self.on_top = self.pre_mini_on_top;
                self.apply_on_top();
            } else {
                if self.fullscreen {
                    self.toggle_fullscreen();
                }
                if IsZoomed(self.main_wnd) != 0 {
                    ShowWindow(self.main_wnd, SW_RESTORE);
                }
                GetWindowRect(self.main_wnd, &mut self.pre_mini_rect);
                self.pre_mini_on_top = self.on_top;
                // Set the flag before resizing so WM_GETMINMAXINFO
                // allows the compact height.
                self.mini = true;
                let scale = self.overlay.as_ref().map(|o| o.scale).unwrap_or(1.0);
                let mw = (640.0 * scale).round() as i32;
                let mh = (360.0 * scale).round() as i32;
                let mon = monitor_rect(self.main_wnd);
                let x = self.pre_mini_rect.left.clamp(mon.left, (mon.right - mw).max(mon.left));
                let y = self.pre_mini_rect.top.clamp(mon.top, (mon.bottom - mh).max(mon.top));
                SetWindowPos(self.main_wnd, std::ptr::null_mut(), x, y, mw, mh, SWP_NOZORDER | SWP_FRAMECHANGED);
                self.on_top = true;
                self.apply_on_top();
            }
        }
        self.toast(if self.mini { "Mini player".into() } else { "Mini player off".into() });
        self.layout();
        self.show_controls();
        self.needs_repaint = true;
        self.flush();
    }

    fn set_title(&self) {
        let title = if self.idle {
            "RustMPC".to_string()
        } else if let Some(item) = self.playlist.get(self.index) {
            let name = if self.settings.title_bar_mode == 1 { item.path.display().to_string() } else { item.name() };
            format!("{name} — RustMPC")
        } else {
            "RustMPC".into()
        };
        unsafe { SetWindowTextW(self.main_wnd, wide(&title).as_ptr()) };
    }

    fn play_current(&mut self) {
        self.eof_handled = false;
        self.eof_armed = false;
        self.play_current_dir(1);
    }

    /// Play playlist[index], skipping missing files in `dir` direction.
    fn play_current_dir(&mut self, dir: i32) {
        self.eof_armed = false;
        self.eof_rewind_pending = false;
        if self.playlist.is_empty() {
            return;
        }
        let mut idx = self.index.min(self.playlist.len() - 1);
        let mut skipped = 0usize;
        while !self.playlist[idx].exists() {
            skipped += 1;
            if dir >= 0 {
                if idx + 1 < self.playlist.len() {
                    idx += 1;
                } else if let Some(first) = self.playlist.iter().position(|i| i.exists()) {
                    idx = first;
                    break;
                } else {
                    break;
                }
            } else if idx > 0 {
                idx -= 1;
            } else if let Some(last) = self.playlist.iter().rposition(|i| i.exists()) {
                idx = last;
                break;
            } else {
                break;
            }
            if skipped > self.playlist.len() {
                break;
            }
        }
        if !self.playlist[idx].exists() {
            self.toast("No playable files in playlist (all missing)".into());
            self.go_idle();
            return;
        }
        if skipped > 0 {
            self.toast(format!("Skipped {skipped} missing file(s)"));
        }
        if self.current_path.as_deref() != Some(self.playlist[idx].path.as_path()) {
            self.save_resume();
        }
        self.index = idx;
        let item = self.playlist[idx].clone();
        self.recent.record(&item.path);
        self.current_path = Some(item.path.clone());
        self.idle = false;
        // Subtitle state belongs to the previous file; a late result for
        // it must not attach to this one.
        self.sub_info_refresh = None;
        self.sub_pending_lang = None;
        self.sub_active_tries = 0;
        self.sub_auto_pick = false;
        self.load_time = Instant::now();
        self.info = MediaInfo::default();
        self.layout = None;
        self.pending_subtitle = item.subtitle.clone().filter(|s| s.exists());
        // Audio-only files use the music screen on the main window; skip the
        // video output entirely (no blank video window, no cover-art decode).
        let audio_only = library::is_audio(&item.path);
        self.player_mut().set_prop("vid", if audio_only { "no" } else { "auto" });
        unsafe { ShowWindow(self.video_wnd, if audio_only { SW_HIDE } else { SW_SHOW }) };
        self.player_mut().load_file(&item.path.to_string_lossy());
        if let Some(e) = self.library.entry_mut(&item.path) {
            e.last_played = library::now_secs();
            e.play_count += 1;
            self.library.save();
        }
        if let Some(parent) = item.path.parent() {
            self.settings.last_folder = parent.to_string_lossy().into_owned();
        }
        self.set_title();
        self.show_controls();
        self.needs_repaint = true;
        self.flush();
    }

    /// Expand paths (media, folders, playlist files) into playlist items.
    fn expand_paths(paths: Vec<PathBuf>) -> (Vec<Item>, Option<String>, Option<PathBuf>) {
        let mut items: Vec<Item> = Vec::new();
        let mut source_name: Option<String> = None;
        let mut source_path: Option<PathBuf> = None;
        for p in paths {
            if p.is_dir() {
                if let Ok(entries) = std::fs::read_dir(&p) {
                    let mut inner: Vec<PathBuf> =
                        entries.flatten().map(|e| e.path()).filter(|f| is_media(f)).collect();
                    inner.sort();
                    items.extend(inner.into_iter().map(Item::new));
                }
            } else if playlist::is_playlist_file(&p) {
                let loaded = playlist::load(&p);
                if source_name.is_none() {
                    source_name = p.file_stem().map(|n| n.to_string_lossy().into_owned());
                    source_path = Some(p.clone());
                }
                items.extend(loaded);
            } else if is_media(&p) {
                items.push(Item::new(p));
            }
        }
        (items, source_name, source_path)
    }
    fn open_paths(&mut self, paths: Vec<PathBuf>) {
        let (items, source_name, source_path) = Self::expand_paths(paths);
        if items.is_empty() {
            self.toast("No playable media found".into());
            self.flush();
            return;
        }
        // Dropping media while a popup (e.g. Home landing) is open must reveal the player.
        self.close_popup();
        self.playlist_name = source_name.unwrap_or_default();
        if let Some(p) = &source_path {
            self.pls_store.record_history(p);
        }
        self.playlist_path = source_path;
        if items.len() == 1 && self.playlist_name.is_empty() {
            let file = items[0].path.clone();
            if let Some(parent) = file.parent() {
                if let Ok(entries) = std::fs::read_dir(parent) {
                    let mut siblings: Vec<PathBuf> =
                        entries.flatten().map(|e| e.path()).filter(|f| is_media(f)).collect();
                    siblings.sort();
                    if let Some(pos) = siblings.iter().position(|f| f == &file) {
                        self.playlist = siblings.into_iter().map(Item::new).collect();
                        self.index = pos;
                        self.sync_selection();
                        self.play_current();
                        return;
                    }
                }
            }
        }
        self.playlist = items;
        self.index = 0;
        self.sync_selection();
        self.play_current();
    }

    /// Append paths to the playlist without interrupting playback.
    fn add_paths(&mut self, paths: Vec<PathBuf>) -> usize {
        let (items, _, _) = Self::expand_paths(paths);
        let n = items.len();
        if n == 0 {
            return 0;
        }
        let was_empty = self.playlist.is_empty();
        self.playlist.extend(items);
        self.sync_selection();
        if was_empty || self.idle {
            self.index = self.playlist.len() - n;
            self.play_current();
        }
        self.needs_repaint = true;
        n
    }

    fn sync_selection(&mut self) {
        self.pl_selected.resize(self.playlist.len(), false);
        if self.pl_anchor >= self.playlist.len() {
            self.pl_anchor = self.index.min(self.playlist.len().saturating_sub(1));
        }
    }
    fn next(&mut self) {
        if self.repeat_mode == 3 && self.playlist.len() > 1 {
            self.index = self.random_index();
            self.play_current();
        } else if self.index + 1 < self.playlist.len() {
            self.index += 1;
            self.play_current();
        }
    }
    fn random_index(&self) -> usize {
        let n = self.playlist.len();
        if n <= 1 {
            return 0;
        }
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0x9e3779b97f4a7c15);
        let mut x = seed ^ (self.index as u64).wrapping_mul(0x2545F4914F6CDD1D);
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let mut idx = (x % n as u64) as usize;
        if idx == self.index {
            idx = (idx + 1) % n;
        }
        idx
    }
    /// Current file finished: advance per repeat mode. Called from the
    /// END_FILE event and from tick polling eof-reached (keep-open=yes
    /// suppresses END_FILE, so polling is the reliable path).
    /// Restart playback from 0 at EOF. Disarm EOF handling until mpv
    /// leaves the EOF state again; otherwise the tick sees the stale
    /// eof-reached and calls advance_eof().
    fn rewind_from_eof(&mut self) {
        self.eof_handled = false;
        self.eof_armed = false;
        self.eof_rewind_pending = true;
        self.player().seek_abs(0.0);
    }

    fn advance_eof(&mut self) {
        if let Some(path) = self.current_path.clone() {
            if let Some(e) = self.library.entry_mut(&path) {
                if e.resume_secs != 0.0 {
                    e.resume_secs = 0.0;
                    self.library.save();
                }
            }
        }
        if self.repeat_mode == 3 && self.playlist.len() > 1 {
            self.index = self.random_index();
            self.play_current();
        } else if self.index + 1 < self.playlist.len() {
            self.next();
        } else if self.repeat_mode == 1 && !self.playlist.is_empty() {
            self.index = 0;
            self.play_current();
        } else {
            self.show_controls();
            self.needs_repaint = true;
        }
    }
    fn prev(&mut self) {
        if self.index > 0 {
            self.index -= 1;
            self.play_current_dir(-1);
        }
    }

    fn go_idle(&mut self) {
        self.save_resume();
        self.idle = true;
        self.popup = None;
        self.popup_view = None;
        self.pl_menu = None;
        self.pl_menu_view = None;
        self.scroll = 0.0;
        self.layout = None;
        self.drag = None;
        self.drag_frac = None;
        self.hover_seek = None;
        if matches!(self.hover, Some(Control::PopupRow(_))) {
            self.hover = None;
        }
        self.info = MediaInfo::default();
        unsafe {
            ShowWindow(self.video_wnd, SW_HIDE);
            ShowWindow(self.bottom_wnd, SW_HIDE);
            ShowWindow(self.popup_wnd, SW_HIDE);
            ShowWindow(self.popup2_wnd, SW_HIDE);
            InvalidateRect(self.main_wnd, std::ptr::null(), 0);
        }
        self.set_title();
        self.show_controls();
        self.open_home();
    }

    /// Options > Mouse action codes (see settings.rs).
    fn run_mouse_action(&mut self, code: u8) {
        match code {
            1 => self.handle_action(Action::PlayPause),
            2 => self.toggle_fullscreen(),
            3 => self.toggle_popup(Popup::Menu),
            4 => self.handle_action(Action::ToggleMute),
            5 => self.handle_action(Action::Stop),
            6 => self.toggle_playlist(),
            7 => self.handle_action(Action::Prev),
            8 => self.handle_action(Action::Next),
            _ => {}
        }
        self.needs_repaint = true;
    }

    fn toggle_popup(&mut self, p: Popup) {
        self.close_pl_menu();
        // Bottom-bar/keyboard opens keep the classic right-edge panel.
        self.panel_anchor = None;
        if self.popup == Some(p) {
            self.close_popup();
        } else {
            self.popup = Some(p);
            self.scroll = 0.0;
            if matches!(self.hover, Some(Control::PopupRow(_))) {
                self.hover = None;
            }
            self.needs_repaint = true;
            self.show_controls();
        }
    }

    fn close_popup(&mut self) {
        self.close_pl_menu();
        if self.popup.take().is_some() {
            self.scroll = 0.0;
            if matches!(self.hover, Some(Control::PopupRow(_))) {
                self.hover = None;
                self.hover_cursor = 0;
            }
            self.needs_repaint = true;
        }
    }

    /// Close just the playlist context menu; the panel stays open.
    fn close_pl_menu(&mut self) {
        if self.pl_menu.take().is_some() {
            self.pl_menu_view = None;
            self.pl_menu_scroll = 0.0;
            if matches!(self.hover, Some(Control::PopupRow(_))) {
                self.hover = None;
                self.hover_cursor = 0;
            }
            self.needs_repaint = true;
        }
    }

    fn apply_on_top(&mut self) {
        let after: HWND = if self.on_top { (-1isize) as HWND } else { (-2isize) as HWND }; // TOPMOST / NOTOPMOST
        unsafe {
            for w in [self.main_wnd, self.top_wnd, self.bottom_wnd, self.popup_wnd] {
                SetWindowPos(w, after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }

    fn handle_action(&mut self, action: Action) {
        match action {
            Action::PlayPause => {
                if self.idle {
                    if !self.playlist.is_empty() {
                        self.play_current();
                    }
                } else if self.player().eof_reached() {
                    self.rewind_from_eof();
                    self.player().set_pause(false);
                } else {
                    self.player().toggle_pause();
                }
            }
            Action::Stop => {
                self.save_resume();
                self.player().stop();
                self.go_idle();
            }
            Action::ToggleLibrary => self.toggle_library(),
            Action::DownloadSubs => self.start_sub_search(false, true),
            Action::ToggleSubsAuto => {
                self.settings.subs_auto = !self.settings.subs_auto;
                self.settings.save();
                self.toast(if self.settings.subs_auto {
                    "Auto-download subtitles on".into()
                } else {
                    "Auto-download subtitles off".into()
                });
            }
            Action::ToggleLyricsAuto => {
                self.settings.lyrics_auto = !self.settings.lyrics_auto;
                self.settings.save();
                self.toast(if self.settings.lyrics_auto {
                    "Lyrics on play on".into()
                } else {
                    "Lyrics on play off".into()
                });
            }
            Action::CycleSubsLangs => {
                let next = match self.settings.subs_langs.trim() {
                    "en,id" => "id,en",
                    "id,en" => "en",
                    "en" => "id",
                    _ => "en,id",
                };
                self.settings.subs_langs = next.into();
                self.settings.save();
                self.toast(format!("Subtitle languages: {next}"));
            }
            Action::PickSub(i) => self.pick_sub(i),
            Action::Prev => self.prev(),
            Action::Next => self.next(),
            Action::SeekAbs(t) => {
                if !self.idle {
                    self.player().seek_abs(t);
                }
            }
            Action::SetVolume(v) => {
                self.player().set_volume(v);
                if self.player().muted() {
                    self.player().set_mute(false);
                }
                self.settings.volume = v;
                self.settings.muted = false;
                self.volume_osd();
            }
            Action::ToggleMute => {
                let m = !self.player().muted();
                self.player().set_mute(m);
                self.settings.muted = m;
                self.volume_osd();
            }
            Action::SetSpeed(s) => {
                self.player().set_speed(s);
                self.settings.speed = s;
                let label = ui::SPEEDS
                    .iter()
                    .find(|(v, _)| (*v - s).abs() < 0.001)
                    .map(|(_, l)| *l)
                    .map(|l| l.to_string())
                    .unwrap_or_else(|| format!("{s}\u{d7}"));
                self.toast(format!("Speed {label}"));
            }
            Action::SelectAudio(id) => {
                self.player().select_audio(id);
                self.info = self.player().media_info();
            }
            Action::SelectSub(id) => {
                self.player().select_sub(id);
                self.settings.subtitles_on = id.is_some();
                self.info = self.player().media_info();
            }
            Action::ToggleSubtitles => {
                let any = self.info.tracks.iter().any(|t| t.kind == "sub" && t.selected);
                if any {
                    self.handle_action(Action::SelectSub(None));
                    self.toast("Subtitles off".into());
                } else if let Some(t) = self.info.tracks.iter().find(|t| t.kind == "sub") {
                    let id = t.id;
                    self.handle_action(Action::SelectSub(Some(id)));
                    self.toast("Subtitles on".into());
                } else {
                    self.toast("No subtitles".into());
                }
            }
            Action::Minimize => unsafe {
                if self.fullscreen {
                    self.toggle_fullscreen();
                }
                ShowWindow(self.main_wnd, SW_MINIMIZE);
            },
            Action::MaximizeToggle => unsafe {
                if self.mini {
                    self.toggle_mini();
                } else if self.fullscreen {
                    self.toggle_fullscreen();
                } else if IsZoomed(self.main_wnd) != 0 {
                    ShowWindow(self.main_wnd, SW_RESTORE);
                } else {
                    ShowWindow(self.main_wnd, SW_MAXIMIZE);
                }
                self.layout();
            },
            Action::Close => {
                self.save_resume();
                unsafe { PostQuitMessage(0) }
            }
            Action::SetHwMode(mode) => {
                self.player_mut().set_hw_mode(mode);
                self.settings.hwdec = mode.as_str().into();
                self.toast(format!("Decoding: {}", mode.label()));
            }
            Action::Aspect(v) => self.player().set_aspect_override(&v),
            Action::SelectVideo(id) => {
                self.player().select_video(id);
                self.info = self.player().media_info();
                self.toast(format!("Video track #{id}"));
            }
            Action::SelectSecondarySub(id) => {
                self.player().select_secondary_sub(id);
                self.info = self.player().media_info();
                self.toast(match id {
                    Some(id) => format!("Secondary subtitle #{id}"),
                    None => "Secondary subtitle off".into(),
                });
            }
            Action::FrameMode(mode) => {
                self.frame_mode = mode;
                self.player().set_frame_mode(mode);
                self.toast(match mode {
                    1 => "Stretch To Window".into(),
                    2 => "Zoom 1".into(),
                    3 => "Zoom 2".into(),
                    4 => "Touch Window From Outside".into(),
                    _ => "Touch Window From Inside".into(),
                });
            }
            Action::ToggleArDiff => {
                self.ar_diff = !self.ar_diff;
                let mon = monitor_rect(self.main_wnd);
                let ratio = if mon.h() > 0 { mon.w() as f64 / mon.h() as f64 } else { 0.0 };
                self.player().set_monitor_aspect(self.ar_diff, ratio);
                self.toast(if self.ar_diff {
                    "Correct Monitor/Desktop AR Diff on".into()
                } else {
                    "Correct Monitor/Desktop AR Diff off".into()
                });
            }
            Action::FrameSize(factor) => self.resize_to_video(factor),
            Action::PnS(code) => {
                // Codes match the SubMenu(10) rows / Numpad shortcuts.
                match code {
                    0 => { let v = self.player().pns_zoom(0.1); self.toast(format!("Size {:.0}%", 2f64.powf(v) * 100.0)); }
                    1 => { let v = self.player().pns_zoom(-0.1); self.toast(format!("Size {:.0}%", 2f64.powf(v) * 100.0)); }
                    2 => { let v = self.player().pns_scale_axis(true, 1.05); self.toast(format!("Width {:.0}%", v * 100.0)); }
                    3 => { let v = self.player().pns_scale_axis(true, 1.0 / 1.05); self.toast(format!("Width {:.0}%", v * 100.0)); }
                    4 => { let v = self.player().pns_scale_axis(false, 1.05); self.toast(format!("Height {:.0}%", v * 100.0)); }
                    5 => { let v = self.player().pns_scale_axis(false, 1.0 / 1.05); self.toast(format!("Height {:.0}%", v * 100.0)); }
                    6 => { self.player().pns_pan(0.02, 0.0); self.toast("Move right".into()); }
                    7 => { self.player().pns_pan(-0.02, 0.0); self.toast("Move left".into()); }
                    8 => { self.player().pns_pan(0.0, -0.02); self.toast("Move up".into()); }
                    9 => { self.player().pns_pan(0.0, 0.02); self.toast("Move down".into()); }
                    10 => { self.player().pns_center(); self.toast("Center".into()); }
                    11 => {
                        self.flipped = !self.flipped;
                        self.player().apply_video_filters(self.mirrored, self.flipped, self.stereo);
                        self.toast(if self.flipped { "Flip vertically on".into() } else { "Flip vertically off".into() });
                    }
                    12 => {
                        self.player().set_aspect_override("16:9");
                        self.toast("Scale to 16:9 TV".into());
                    }
                    13 => {
                        // Fill the window (crop), aspect back to auto.
                        self.player().set_aspect_override("-1");
                        self.frame_mode = 4;
                        self.player().set_frame_mode(4);
                        self.toast("Zoom to Widescreen".into());
                    }
                    14 => {
                        self.player().set_aspect_override("21:9");
                        self.frame_mode = 4;
                        self.player().set_frame_mode(4);
                        self.toast("Zoom to Ultra-Widescreen".into());
                    }
                    15 | 16 => {
                        let want = if code == 15 { 1 } else { 2 };
                        self.stereo = if self.stereo == want { 0 } else { want };
                        self.player().apply_video_filters(self.mirrored, self.flipped, self.stereo);
                        self.toast(match self.stereo {
                            1 => "3D SBS > 2D".into(),
                            2 => "3D TB > 2D".into(),
                            _ => "3D off".into(),
                        });
                    }
                    _ => {}
                }
            }
            Action::Opt(code) => {
                // Codes match the Panel::Settings rows.
                match code {
                    0 => {
                        self.settings.new_player_each_file = !self.settings.new_player_each_file;
                        self.toast(if self.settings.new_player_each_file {
                            "New player for each file (next launch)".into()
                        } else {
                            "Same player for each file".into()
                        });
                    }
                    1 => {
                        self.settings.cover_art = !self.settings.cover_art;
                        self.toast(if self.settings.cover_art { "Cover-art on".into() } else { "Cover-art off".into() });
                    }
                    2 => {
                        self.settings.title_bar_mode = if self.settings.title_bar_mode == 1 { 0 } else { 1 };
                        self.set_title();
                        self.toast(if self.settings.title_bar_mode == 1 {
                            "Title bar: Full path".into()
                        } else {
                            "Title bar: File name only".into()
                        });
                    }
                    3 => {
                        self.settings.remember_file_position = !self.settings.remember_file_position;
                        if !self.settings.remember_file_position {
                            self.pending_resume = None;
                        }
                        self.toast(if self.settings.remember_file_position {
                            "Remember file position on".into()
                        } else {
                            "Remember file position off".into()
                        });
                    }
                    4 => {
                        self.settings.remember_window = !self.settings.remember_window;
                        self.toast(if self.settings.remember_window {
                            "Remember window position on".into()
                        } else {
                            "Remember window position off".into()
                        });
                    }
                    5 => {
                        self.settings.priority_above_normal = !self.settings.priority_above_normal;
                        apply_process_priority(self.settings.priority_above_normal);
                        self.toast(if self.settings.priority_above_normal {
                            "Priority above normal".into()
                        } else {
                            "Priority normal".into()
                        });
                    }
                    6 => {
                        self.settings.seekbar_height = match self.settings.seekbar_height { 8 => 12, 12 => 16, 16 => 20, 20 => 24, _ => 8 };
                        self.toast(format!("Seekbar height: {}", self.settings.seekbar_height));
                    }
                    7 => {
                        self.settings.show_chapter_marks = !self.settings.show_chapter_marks;
                        self.toast(if self.settings.show_chapter_marks { "Chapter marks on".into() } else { "Chapter marks off".into() });
                    }
                    8 => {
                        self.settings.time_on_seekbar = (self.settings.time_on_seekbar + 1) % 3;
                        self.toast(match self.settings.time_on_seekbar { 1 => "Time on seekbar: Always".into(), 2 => "Time on seekbar: Hover".into(), _ => "Time on seekbar: Never".into() });
                    }
                    9 => {
                        self.settings.show_video_preview = !self.settings.show_video_preview;
                        if !self.settings.show_video_preview { self.preview_visible = false; }
                        self.toast(if self.settings.show_video_preview { "Video preview on".into() } else { "Video preview off".into() });
                    }
                    10 => {
                        self.settings.preview_hover_below = !self.settings.preview_hover_below;
                        self.toast(if self.settings.preview_hover_below { "Hover position: Below seekbar".into() } else { "Hover position: Above seekbar".into() });
                    }
                    11 => {
                        self.settings.preview_width_pct = match self.settings.preview_width_pct { 15 => 20, 20 => 25, 25 => 30, 30 => 40, _ => 15 };
                        self.toast(format!("Preview width: {}%", self.settings.preview_width_pct));
                    }
                    12 => {
                        self.settings.status_video_info = !self.settings.status_video_info;
                        self.toast(if self.settings.status_video_info { "Status video info on".into() } else { "Status video info off".into() });
                    }
                    13 => {
                        self.settings.status_audio_info = !self.settings.status_audio_info;
                        self.toast(if self.settings.status_audio_info { "Status audio info on".into() } else { "Status audio info off".into() });
                    }
                    14 => {
                        self.settings.osd_font_size = match self.settings.osd_font_size { 14 => 16, 16 => 18, 18 => 20, 20 => 24, _ => 14 };
                        self.toast(format!("OSD font size: {}", self.settings.osd_font_size));
                    }
                    15 => { self.settings.mouse_click = (self.settings.mouse_click + 1) % 9; self.toast(format!("Click: {}", ui::mouse_action_label(self.settings.mouse_click))); }
                    16 => { self.settings.mouse_double_click = (self.settings.mouse_double_click + 1) % 9; self.toast(format!("Double click: {}", ui::mouse_action_label(self.settings.mouse_double_click))); }
                    17 => { self.settings.mouse_right_click = (self.settings.mouse_right_click + 1) % 9; self.toast(format!("Right click: {}", ui::mouse_action_label(self.settings.mouse_right_click))); }
                    18 => { self.settings.mouse_middle_click = (self.settings.mouse_middle_click + 1) % 9; self.toast(format!("Middle click: {}", ui::mouse_action_label(self.settings.mouse_middle_click))); }
                    19 => { self.settings.mouse_x1_click = (self.settings.mouse_x1_click + 1) % 9; self.toast(format!("X1 click: {}", ui::mouse_action_label(self.settings.mouse_x1_click))); }
                    20 => { self.settings.mouse_x2_click = (self.settings.mouse_x2_click + 1) % 9; self.toast(format!("X2 click: {}", ui::mouse_action_label(self.settings.mouse_x2_click))); }
                    21 => {
                        self.settings.mouse_wheel = (self.settings.mouse_wheel + 1) % 3;
                        self.toast(match self.settings.mouse_wheel { 1 => "Wheel: Seek".into(), 2 => "Wheel: None".into(), _ => "Wheel: Volume".into() });
                    }
                    _ => {}
                }
                self.settings.save();
                self.needs_repaint = true;
                self.flush();
            }
            Action::Rotate => {
                self.player().rotate_by(90);
                self.toast(format!("Rotate {}°", self.player().rotate_deg()));
            }
            Action::RotateBack => {
                self.player().rotate_by(-90);
                self.toast(format!("Rotate {}°", self.player().rotate_deg()));
            }
            Action::ToggleLoop => {
                self.repeat_mode = (self.repeat_mode + 1) % 4;
                self.player().set_loop_file(self.repeat_mode == 2);
                self.toast(match self.repeat_mode {
                    1 => "Repeat playlist".into(),
                    2 => "Repeat one".into(),
                    3 => "Shuffle".into(),
                    _ => "Repeat off".into(),
                });
            }
            Action::OpenSub(which) => {
                self.popup = Some(Popup::SubMenu(which));
                self.scroll = 0.0;
            }
            Action::BackToMenu => {
                self.popup = Some(Popup::Menu);
                self.scroll = 0.0;
            }
            Action::CycleScrollSeek => {
                let cur = self.settings.scroll_seek_secs;
                self.settings.scroll_seek_secs = if cur < 7.5 { 10.0 } else if cur < 12.5 { 15.0 } else if cur < 22.5 { 30.0 } else if cur < 45.0 { 60.0 } else { 5.0 };
                self.settings.save();
                self.toast(format!("Scroll seek: {}s", self.settings.scroll_seek_secs as i64));
            }
            Action::OpenFolder => {
                self.needs_repaint = true;
                self.flush();
                if let Some(folder) = open_folder_dialog(self.main_wnd) {
                    self.open_paths(vec![PathBuf::from(folder)]);
                }
            }
            Action::ToggleMirror => {
                self.mirrored = !self.mirrored;
                self.player().apply_video_filters(self.mirrored, self.flipped, self.stereo);
                self.toast(if self.mirrored { "Mirror on".into() } else { "Mirror off".into() });
            }
            Action::ToggleOnTop => {
                self.on_top = !self.on_top;
                self.apply_on_top();
                self.toast(if self.on_top { "Always on top".into() } else { "Always on top off".into() });
            }
            Action::Screenshot => {
                self.player().screenshot();
                self.toast("Screenshot saved".into());
            }
            Action::OpenFile => {
                self.needs_repaint = true;
                self.flush();
                let files = open_file_dialog(self.main_wnd, &self.settings.last_folder);
                if !files.is_empty() {
                    self.open_paths(files.into_iter().map(PathBuf::from).collect());
                }
            }
            Action::Fullscreen => self.toggle_fullscreen(),
            Action::ToggleMini => self.toggle_mini(),
            Action::SubDelay(d) => {
                let v = self.player().sub_delay() + d;
                self.player().set_sub_delay(v);
                self.toast(format!("Subtitle delay {v:+.1}s"));
            }
            Action::AudioDelay(d) => {
                let v = self.player().audio_delay() + d;
                self.player().set_audio_delay(v);
                self.toast(format!("Audio delay {v:+.1}s"));
            }
            Action::FrameStep => {
                self.player().set_pause(true);
                self.player().frame_step();
            }
            Action::FrameBack => {
                self.player().set_pause(true);
                self.player().frame_back_step();
            }
            Action::OpenPanel(p) => {
                self.popup = Some(Popup::Panel(p));
                self.scroll = 0.0;
                if matches!(self.hover, Some(Control::PopupRow(_))) {
                    self.hover = None;
                }
            }
            Action::TogglePlaylist => self.toggle_playlist(),
            Action::PlPlay(i) => {
                if i < self.playlist.len() {
                    self.index = i;
                    self.select_only(i);
                    self.play_current();
                }
            }
            Action::PlAddFiles => self.pl_add_files(),
            Action::PlShuffle => self.pl_shuffle(),
            Action::PlSort(code) => self.pl_sort(code),
            Action::PlCopy => self.pl_copy(),
            Action::PlPaste => self.pl_paste(),
            Action::PlSelectAll => {
                for s in self.pl_selected.iter_mut() { *s = true; }
            }
            Action::PlRemove => self.pl_remove(),
            Action::PlMove(dir) => self.pl_move(dir),
            Action::PlSaveAs => self.pl_save_as(),
            Action::PlSaveThumbnail => self.pl_save_thumbnail(),
            Action::PlExplore => self.pl_explore(),
            Action::PlProperties => {
                self.pl_props = self.first_selected().or(Some(self.index));
                self.popup = Some(Popup::PlaylistProps);
                self.scroll = 0.0;
            }
            Action::PlSubMenu(which) => {
                // Always on the popup2 surface over the panel, whether
                // reached from the context menu or the panel header.
                // `popup` stays Playlist so the panel never disappears.
                self.pl_menu = Some(if which == 0 { Popup::PlaylistSort } else { Popup::PlaylistOptions });
                self.pl_menu_scroll = 0.0;
            }
            Action::PlOption(code) => match code {
                0 => {
                    self.repeat_mode = if self.repeat_mode == 1 { 0 } else { 1 };
                    self.player().set_loop_file(false);
                    self.toast(if self.repeat_mode == 1 { "Repeat playlist on".into() } else { "Repeat playlist off".into() });
                }
                1 => self.pl_show_durations = !self.pl_show_durations,
                _ => self.pl_hide_missing = !self.pl_hide_missing,
            },
            Action::PlSave => self.pl_save(),
            Action::PlAddFolder => self.pl_add_folder(),
            Action::PlClear => {
                self.playlist.clear();
                self.pl_selected.clear();
                self.index = 0;
                self.playlist_name.clear();
                self.player().stop();
                self.go_idle();
                self.popup = Some(Popup::Playlist);
            }
            Action::PlBack => {
                self.popup = Some(Popup::Playlist);
            }
        }
        self.needs_repaint = true;
    }

    // ── Playlist panel ────────────────────────────────────────────────────

    fn toggle_playlist(&mut self) {
        if self.popup == Some(Popup::Playlist) {
            self.close_popup();
        } else {
            self.close_pl_menu();
            self.popup = Some(Popup::Playlist);
            self.sync_selection();
            if !self.pl_selected.iter().any(|s| *s) && !self.playlist.is_empty() {
                let i = self.index.min(self.playlist.len() - 1);
                self.pl_selected[i] = true;
                self.pl_anchor = i;
            }
            self.pl_hover = None;
            self.pl_scroll = 0.0;
            self.show_controls();
        }
        self.needs_repaint = true;
        self.flush();
    }

    /// Borrow the docked-playlist view (shared by paint and hit tests).
    fn pl_dock_view_ref(&self) -> PlDockView<'_> {
        PlDockView {
            items: &self.playlist,
            query: &self.pl_query,
            search_focus: self.pl_search_focus,
            hover: self.pl_hover,
            scroll: self.pl_scroll,
            pl_index: self.index,
            pl_selected: &self.pl_selected,
            idle: self.idle,
            show_durations: self.pl_show_durations,
            hide_missing: self.pl_hide_missing,
            repeat_mode: self.repeat_mode,
            playlist_name: &self.playlist_name,
        }
    }

    fn pl_dock_activate(&mut self, hit: PlDockHit) {
        match hit {
            PlDockHit::Close => self.close_popup(),
            PlDockHit::Search => {
                self.pl_search_focus = true;
                self.needs_repaint = true;
            }
            PlDockHit::More => {
                let (w, _h) = self.popup_view.as_ref().map(|v| (v.w, v.h)).unwrap_or((ui::PL_DOCK_W, 0.0));
                self.pl_menu_pos = ((w - 264.0).max(8.0), 8.0);
                self.pl_menu = Some(Popup::PlaylistMenu);
                self.pl_menu_scroll = 0.0;
            }
            PlDockHit::Add => self.pl_add_files(),
            PlDockHit::Remove => self.pl_remove(),
            PlDockHit::Clear => self.handle_action(Action::PlClear),
            PlDockHit::Sort => {
                let (w, h) = self.popup_view.as_ref().map(|v| (v.w, v.h)).unwrap_or((ui::PL_DOCK_W, 0.0));
                self.pl_menu_pos = ((w - 264.0).max(8.0), h - 190.0);
                self.pl_menu = Some(Popup::PlaylistSort);
                self.pl_menu_scroll = 0.0;
            }
            PlDockHit::Shuffle => self.pl_shuffle(),
            PlDockHit::Item(idx) => {
                // Single click selects; double-click plays (see popup_proc).
                if idx < self.playlist.len() {
                    self.sync_selection();
                    if key_down(VK_CONTROL as i32) {
                        if idx < self.pl_selected.len() {
                            self.pl_selected[idx] = !self.pl_selected[idx];
                        }
                        self.pl_anchor = idx;
                    } else if key_down(VK_SHIFT as i32) {
                        let (a, b) = (self.pl_anchor.min(idx), self.pl_anchor.max(idx));
                        for (i, s) in self.pl_selected.iter_mut().enumerate() {
                            *s = i >= a && i <= b;
                        }
                    } else {
                        self.select_only(idx);
                    }
                }
            }
        }
        self.needs_repaint = true;
        self.flush();
    }

    // ── Library (Stage 3) ─────────────────────────────────────────────────

    fn lib_surface_rect(&self) -> (f32, f32, f32, f32) {
        let scale = self.overlay.as_ref().map(|o| o.scale).unwrap_or(1.0);
        let w_log = if self.last_cw > 0 { self.last_cw as f32 / scale } else { self.w_log };
        let ch_log = if self.last_ch > 0 { self.last_ch as f32 / scale } else { 720.0 };
        let bottom = if self.idle { 12.0 } else { ui::BOTTOM_H + 8.0 };
        (12.0, 42.0, (w_log - 24.0).max(320.0), (ch_log - 42.0 - bottom).max(240.0))
    }

    fn lib_view_ref(&self) -> LibView<'_> {
        LibView {
            entries: &self.library.entries,
            view: &self.lib_view,
            folders: &self.library.folders,
            tab: self.lib_tab,
            query: &self.lib_query,
            search_focus: self.lib_search_focus,
            grid: self.settings.library_grid,
            sort: self.settings.library_sort,
            selected: self.lib_selected,
            hover: self.lib_hover,
            scroll: self.lib_scroll,
            scanning: self.lib_scanning,
            thumbs: &self.lib_thumbs,
            current: if self.idle { None } else { self.playlist.get(self.index).map(|i| i.path.as_path()) },
        }
    }

    fn lib_refresh_view(&mut self) {
        self.lib_view = self.library.view_indices(self.lib_tab, &self.lib_query, self.settings.library_sort);
        if self.lib_view.is_empty() {
            self.lib_selected = None;
        } else {
            let sel = self.lib_selected.unwrap_or(0).min(self.lib_view.len() - 1);
            self.lib_selected = Some(sel);
        }
        let rect = self.lib_surface_rect();
        let max = {
            let view = self.lib_view_ref();
            ui::lib_scroll_max(&view, rect.2, rect.3)
        };
        self.lib_scroll = self.lib_scroll.clamp(0.0, max);
    }

    fn toggle_library(&mut self) {
        if self.popup == Some(Popup::Library) {
            self.close_popup();
        } else {
            self.close_pl_menu();
            self.popup = Some(Popup::Library);
            self.lib_hover = None;
            self.lib_refresh_view();
            if !self.idle {
                if let Some(cur) = self.playlist.get(self.index).map(|i| i.path.clone()) {
                    if let Some(pos) = self.lib_view.iter().position(|&i| self.library.entries[i].path == cur) {
                        self.lib_selected = Some(pos);
                    }
                }
            }
            if !self.library.folders.is_empty() && self.library.entries.is_empty() && !self.lib_scanning {
                self.lib_start_scan();
            }
            self.show_controls();
        }
        self.needs_repaint = true;
        self.flush();
    }

    fn open_library_tab(&mut self, tab: u8) {
        self.lib_tab = tab;
        if self.popup == Some(Popup::Library) {
            self.lib_refresh_view();
            self.needs_repaint = true;
            self.flush();
        } else {
            self.toggle_library();
        }
    }

    fn nav_activate(&mut self, item: NavItem) {
        self.nav_active = item;
        match item {
            NavItem::Home => self.open_home(),
            NavItem::Library => self.open_library_tab(0),
            NavItem::Favorites => self.open_library_tab(1),
            NavItem::Continue => self.open_library_tab(2),
            NavItem::Playlists => self.open_playlists(),
            NavItem::Music => self.open_library_tab(3),
            NavItem::OpenFile => {
                self.close_popup();
                self.handle_action(Action::OpenFile);
            }
            NavItem::OpenFolder => {
                self.close_popup();
                self.handle_action(Action::OpenFolder);
            }
            NavItem::Settings => {
                self.popup = Some(Popup::Panel(Panel::Settings));
                self.scroll = 0.0;
                self.needs_repaint = true;
                self.flush();
            }
        }
        self.needs_repaint = true;
        self.flush();
    }

    fn pls_refresh(&mut self) {
        let expanded: Vec<PathBuf> = self.pls_entries.iter().filter(|e| e.expanded).map(|e| e.path.clone()).collect();
        self.pls_entries = playlists::collect(&self.pls_store);
        for e in &mut self.pls_entries {
            e.expanded = expanded.contains(&e.path);
        }
    }

    fn open_playlists(&mut self) {
        self.pls_refresh();
        self.popup = Some(Popup::Playlists);
        self.layout();
        self.show_controls();
        self.needs_repaint = true;
        self.flush();
    }

    fn pls_play(&mut self, entry: usize, item: usize) {
        let Some(e) = self.pls_entries.get(entry) else { return };
        if e.items.is_empty() {
            self.toast(format!("{} is empty", e.name));
            self.flush();
            return;
        }
        self.playlist = e.items.clone();
        self.playlist_name = e.name.clone();
        self.playlist_path = Some(e.path.clone());
        self.index = item.min(self.playlist.len() - 1);
        self.pls_store.record_history(&e.path.clone());
        self.sync_selection();
        self.play_current();
        self.needs_repaint = true;
        self.flush();
    }

    fn pls_activate(&mut self, hit: PlsHit) {
        match hit {
            PlsHit::Close => self.close_popup(),
            PlsHit::AddNew => {
                let files = open_playlist_dialog(self.main_wnd, &self.settings.last_folder);
                let mut added: Vec<PathBuf> = Vec::new();
                for f in files {
                    let p = PathBuf::from(&f);
                    if playlist::is_playlist_file(&p) {
                        self.pls_store.record_history(&p);
                        added.push(p);
                    }
                }
                if !added.is_empty() {
                    self.pls_refresh();
                    for e in &mut self.pls_entries {
                        e.expanded = added.contains(&e.path);
                    }
                    self.toast(format!("Added {} playlist(s)", added.len()));
                }
            }
            PlsHit::ScanFolder => {
                if let Some(folder) = open_folder_dialog(self.main_wnd) {
                    if self.pls_store.add_folder(PathBuf::from(&folder)) {
                        self.pls_refresh();
                        self.toast(format!("{} playlists found", self.pls_entries.len()));
                    } else {
                        self.toast("Folder already scanned".into());
                    }
                }
            }
            PlsHit::Toggle(i) => {
                if let Some(e) = self.pls_entries.get_mut(i) {
                    e.expanded = !e.expanded;
                }
            }
            PlsHit::Play(i) => self.pls_play(i, 0),
            PlsHit::Item(i, j) => self.pls_play(i, j),
        }
        self.needs_repaint = true;
        self.flush();
    }

    fn home_refresh(&mut self) {
        let mut cont: Vec<usize> = self.library.entries.iter().enumerate().filter(|(_, e)| e.in_progress()).map(|(i, _)| i).collect();
        cont.sort_by_key(|&i| std::cmp::Reverse(self.library.entries[i].last_played));
        self.home_continue = cont;
        self.home_favs = self.library.entries.iter().enumerate().filter(|(_, e)| e.favorite).map(|(i, _)| i).collect();
        self.home_folder_expanded.resize(self.library.folders.len(), false);
    }

    /// Windowed Home shows only the center hero card; maximized and
    /// fullscreen keep the full 3x2 grid. Mini counts as windowed.
    fn home_center_only(&self) -> bool {
        !self.fullscreen && unsafe { IsZoomed(self.main_wnd) == 0 }
    }

    fn home_view_ref(&self) -> HomeView<'_> {
        HomeView {
            entries: &self.library.entries,
            continue_idx: &self.home_continue,
            fav_idx: &self.home_favs,
            recent: &self.recent.items,
            folders: &self.library.folders,
            folder_expanded: &self.home_folder_expanded,
            playlists: &self.pls_entries,
            thumbs: &self.lib_thumbs,
            hover: self.home_hover,
            scroll: self.home_scroll,
            playing: !self.idle,
            center_only: self.home_center_only(),
        }
    }

    fn open_home(&mut self) {
        self.home_refresh();
        self.pls_refresh();
        if !self.library.folders.is_empty() && self.library.entries.is_empty() && !self.lib_scanning {
            self.lib_start_scan();
        }
        self.popup = Some(Popup::Home);
        self.nav_active = NavItem::Home;
        self.show_controls();
        self.needs_repaint = true;
        self.flush();
    }

    fn home_play_entry(&mut self, idx: usize) {
        let Some(entry) = self.library.entries.get(idx).cloned() else { return };
        if !self.idle && self.current_path.as_deref() == Some(entry.path.as_path()) {
            self.close_popup();
            self.needs_repaint = true;
            self.flush();
            return;
        }
        self.playlist = vec![Item { path: entry.path.clone(), subtitle: None, duration_ms: entry.duration_ms }];
        self.playlist_name = String::new();
        self.playlist_path = None;
        self.index = 0;
        if entry.in_progress() {
            self.pending_resume = Some(entry.resume_secs);
        }
        self.close_popup();
        self.sync_selection();
        self.play_current();
    }

    fn home_activate(&mut self, hit: HomeHit) {
        match hit {
            HomeHit::Close => self.close_popup(),
            HomeHit::OpenFile => {
                self.close_popup();
                self.handle_action(Action::OpenFile);
            }
            HomeHit::AddFolder => {
                if let Some(folder) = open_folder_dialog(self.main_wnd) {
                    if self.library.add_folder(PathBuf::from(&folder)) {
                        self.library.save();
                        self.home_refresh();
                        self.lib_start_scan();
                        self.toast("Scanning folder\u{2026}".into());
                    } else {
                        self.toast("Folder already in library".into());
                    }
                }
                self.popup = Some(Popup::Home);
            }
            HomeHit::OpenFolder => {
                self.close_popup();
                self.handle_action(Action::OpenFolder);
            }
            HomeHit::StreamUrl => self.toast("Stream URL \u{2014} coming soon".into()),
            HomeHit::LoadPlaylist => {
                let files = open_playlist_dialog(self.main_wnd, &self.settings.last_folder);
                if !files.is_empty() {
                    self.close_popup();
                    self.open_paths(files.into_iter().map(PathBuf::from).collect());
                } else {
                    self.popup = Some(Popup::Home);
                }
            }
            HomeHit::Settings => self.popup = Some(Popup::Panel(Panel::Settings)),
            HomeHit::OpenFavorites => self.open_library_tab(1),
            HomeHit::Music => self.nav_activate(NavItem::Music),
            HomeHit::MiniPlayer => self.toggle_mini(),
            HomeHit::Soon(_) => self.toast("Coming soon".into()),
            HomeHit::OpenLibrary => self.open_library_tab(0),
            HomeHit::OpenPlaylists => self.open_playlists(),
            HomeHit::Entry(i) => self.home_play_entry(i),
            HomeHit::Recent(i) => {
                if let Some(r) = self.recent.items.get(i).cloned() {
                    if let Some(pos) = self.library.entries.iter().position(|e| e.path == r.path) {
                        self.home_play_entry(pos);
                    } else {
                        self.close_popup();
                        self.open_paths(vec![r.path]);
                    }
                }
            }
            HomeHit::FolderToggle(_fi) => self.open_library_tab(0),
            HomeHit::Playlist(i) => {
                self.pls_play(i, 0);
                self.close_popup();
            }
        }
        self.needs_repaint = true;
        self.flush();
    }

    fn lib_start_scan(&mut self) {
        if self.lib_scanning || self.library.folders.is_empty() {
            return;
        }
        self.lib_scanning = true;
        self.st_log(format!("LIB scan start folders={}", self.library.folders.len()));
        let folders = self.library.folders.clone();
        let (tx, rx) = channel();
        self.lib_scan_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(library::scan(&folders));
        });
        self.needs_repaint = true;
    }

    fn lib_ensure_thumb_worker(&mut self) {
        if self.lib_thumb_tx.is_some() {
            return;
        }
        let (req_tx, req_rx) = channel::<(u64, PathBuf, u32, u32)>();
        let (res_tx, res_rx) = channel();
        self.lib_thumb_tx = Some(req_tx);
        self.lib_thumb_rx = Some(res_rx);
        std::thread::spawn(move || {
            while let Ok((key, path, tw, th)) = req_rx.recv() {
                let cache = library::thumb_cache_path(key);
                let mut image: Option<(u32, u32, Arc<Vec<u8>>)> = None;
                if let Ok(bytes) = std::fs::read(&cache) {
                    if bytes.len() > 8 {
                        let pw = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                        let ph = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
                        if pw > 0 && ph > 0 && bytes.len() == 8 + (pw * ph * 4) as usize {
                            image = Some((pw, ph, Arc::new(bytes[8..].to_vec())));
                        }
                    }
                }
                if image.is_none() {
                    if let Some((pw, ph, pixels)) = shell_thumbnail(&path.to_string_lossy(), tw as i32, th as i32) {
                        if let Some(dir) = cache.parent() {
                            let _ = std::fs::create_dir_all(dir);
                        }
                        let mut out = Vec::with_capacity(8 + pixels.len());
                        out.extend_from_slice(&pw.to_le_bytes());
                        out.extend_from_slice(&ph.to_le_bytes());
                        out.extend_from_slice(&pixels);
                        let _ = std::fs::write(&cache, out);
                        image = Some((pw, ph, Arc::new(pixels)));
                    }
                }
                if res_tx.send((key, image)).is_err() {
                    break;
                }
            }
        });
    }

    /// Queue shell thumbnails for the cards currently on screen only.
    fn lib_request_thumbs(&mut self) {
        let keys: Vec<(u64, PathBuf)> = if self.popup == Some(Popup::Library) {
            let rect = self.lib_surface_rect();
            let view = self.lib_view_ref();
            ui::lib_visible_positions(&view, rect.2, rect.3)
                .iter()
                .filter_map(|&pos| view.view.get(pos).and_then(|&i| view.entries.get(i)))
                .map(|e| (library::thumb_key(e), e.path.clone()))
                .filter(|(k, _)| !self.lib_thumbs.contains_key(k) && !self.lib_thumb_pending.contains(k))
                .collect()
        } else if self.popup == Some(Popup::Home) {
            let (w, h) = self.popup_view.as_ref().map(|v| (v.w, v.h)).unwrap_or((1280.0, 720.0));
            let view = self.home_view_ref();
            ui::home_visible_entries(&view, w, h)
                .iter()
                .filter_map(|&i| view.entries.get(i))
                .map(|e| (library::thumb_key(e), e.path.clone()))
                .filter(|(k, _)| !self.lib_thumbs.contains_key(k) && !self.lib_thumb_pending.contains(k))
                .collect()
        } else {
            return;
        };
        if keys.is_empty() {
            return;
        }
        self.lib_ensure_thumb_worker();
        if let Some(tx) = &self.lib_thumb_tx {
            for (key, path) in keys {
                self.lib_thumb_pending.insert(key);
                let _ = tx.send((key, path, 320, 180));
            }
        }
    }

    /// Stable cache key for the large cover art of a music file.
    fn music_cover_key(&self, path: &std::path::Path) -> Option<u64> {
        let md = std::fs::metadata(path).ok()?;
        let mtime = md
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        Some(library::cover_key(path, mtime, md.len()))
    }

    /// Cached cover key for `path`: computes metadata once per file.
    fn music_cover_key_cached(&mut self, path: &std::path::Path) -> Option<u64> {
        if let Some((p, k)) = &self.music_cover_cache {
            if p == path {
                return *k;
            }
        }
        let k = self.music_cover_key(path);
        self.music_cover_cache = Some((path.to_path_buf(), k));
        k
    }

    /// Ask the thumbnail worker for the current track's cover art (once).
    fn music_request_cover(&mut self) {
        if !self.settings.cover_art || self.idle {
            return;
        }
        let Some(path) = self.current_path.clone() else { return };
        if !library::is_audio(&path) {
            return;
        }
        let Some(key) = self.music_cover_key_cached(&path) else { return };
        if self.lib_thumbs.contains_key(&key) || self.lib_thumb_pending.contains(&key) {
            return;
        }
        self.lib_ensure_thumb_worker();
        if let Some(tx) = &self.lib_thumb_tx {
            self.lib_thumb_pending.insert(key);
            let _ = tx.send((key, path, 360, 360));
        }
    }

    /// Drain scan + thumbnail workers. Called from the 100 ms tick.
    fn lib_poll(&mut self) {
        if let Some(rx) = &self.lib_scan_rx {
            match rx.try_recv() {
                Ok(result) => {
                    self.lib_scan_rx = None;
                    self.lib_scanning = false;
                    self.st_log(format!("LIB scan done found={} ok_folders={}", result.entries.len(), result.ok_folders.len()));
                    self.library.merge_scan(result);
                    self.library.save();
                    self.lib_refresh_view();
                    self.toast(format!("Library: {} items", self.library.entries.len()));
                    self.needs_repaint = true;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.lib_scan_rx = None;
                    self.lib_scanning = false;
                    self.needs_repaint = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        let mut got_thumb = false;
        if let Some(rx) = &self.lib_thumb_rx {
            while let Ok((key, image)) = rx.try_recv() {
                self.lib_thumb_pending.remove(&key);
                if self.lib_thumbs.len() >= 192 {
                    self.lib_thumbs.clear();
                }
                self.lib_thumbs.insert(key, image);
                got_thumb = true;
            }
        }
        if got_thumb && (matches!(self.popup, Some(Popup::Library) | Some(Popup::Home)) || self.is_music()) {
            self.needs_repaint = true;
        }
    }

    fn lib_play(&mut self, pos: usize) {
        let Some(&idx) = self.lib_view.get(pos) else { return };
        let Some(entry) = self.library.entries.get(idx).cloned() else { return };
        if !self.idle && self.current_path.as_deref() == Some(entry.path.as_path()) {
            self.close_popup();
            self.needs_repaint = true;
            self.flush();
            return;
        }
        // Playlist = the current library view, so Next/Prev walk the
        // library (Up Next) in the order on screen.
        self.playlist = self
            .lib_view
            .iter()
            .filter_map(|&i| self.library.entries.get(i))
            .map(|e| Item { path: e.path.clone(), subtitle: None, duration_ms: e.duration_ms })
            .collect();
        self.index = pos.min(self.playlist.len().saturating_sub(1));
        self.playlist_name = match self.lib_tab {
            1 => "Favorites".into(),
            2 => "Continue".into(),
            3 => "Music".into(),
            _ => "Library".into(),
        };
        self.playlist_path = None;
        self.sync_selection();
        self.select_only(self.index);
        self.lib_selected = Some(pos);
        self.pending_resume = if entry.in_progress() { Some(entry.resume_secs) } else { None };
        self.suppress_video_click_until = Some(Instant::now() + std::time::Duration::from_millis(450));
        self.close_popup();
        self.play_current();
    }

    fn lib_toggle_favorite(&mut self, pos: usize) {
        let Some(&idx) = self.lib_view.get(pos) else { return };
        if let Some(e) = self.library.entries.get_mut(idx) {
            e.favorite = !e.favorite;
        }
        self.library.save();
        if self.lib_tab == 1 {
            self.lib_refresh_view();
        }
        self.needs_repaint = true;
        self.flush();
    }

    fn lib_add_folder(&mut self) {
        self.needs_repaint = true;
        self.flush();
        if let Some(folder) = open_folder_dialog(self.main_wnd) {
            if self.library.add_folder(PathBuf::from(&folder)) {
                self.library.save();
                self.lib_refresh_view();
                self.lib_start_scan();
                self.toast("Scanning folder\u{2026}".into());
            } else {
                self.toast("Folder already in library".into());
            }
        }
        self.popup = Some(Popup::Library);
        self.lib_refresh_view();
        self.needs_repaint = true;
        self.flush();
    }

    fn lib_handle_hit(&mut self, hit: LibHit) {
        if hit != LibHit::Search {
            self.lib_search_focus = false;
        }
        match hit {
            LibHit::Close => self.close_popup(),
            LibHit::AddFolder | LibHit::EmptyAdd => self.lib_add_folder(),
            LibHit::Rescan => {
                self.lib_start_scan();
                if self.library.folders.is_empty() {
                    self.toast("Add a folder first".into());
                }
            }
            LibHit::ToggleGrid => {
                self.settings.library_grid = !self.settings.library_grid;
                self.settings.save();
                self.lib_refresh_view();
            }
            LibHit::CycleSort => {
                self.settings.library_sort = (self.settings.library_sort + 1) % 5;
                self.settings.save();
                self.lib_scroll = 0.0;
                self.lib_refresh_view();
            }
            LibHit::Tab(tab) => {
                self.lib_tab = tab;
                self.lib_scroll = 0.0;
                self.lib_selected = Some(0);
                self.lib_refresh_view();
            }
            LibHit::Search => self.lib_search_focus = true,
            LibHit::FolderChip(i) => {
                if let Some(folder) = self.library.folders.get(i) {
                    self.lib_query = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    self.lib_tab = 0;
                    self.lib_scroll = 0.0;
                    self.lib_refresh_view();
                }
            }
            LibHit::FolderRemove(i) => {
                if let Some(folder) = self.library.folders.get(i).cloned() {
                    self.library.remove_folder(&folder);
                    self.library.save();
                    self.lib_refresh_view();
                    self.toast("Folder removed from library (files untouched)".into());
                }
            }
            LibHit::Card(pos) => {
                self.lib_selected = Some(pos);
                self.lib_play(pos);
            }
            LibHit::Star(pos) => self.lib_toggle_favorite(pos),
        }
        self.needs_repaint = true;
        self.flush();
    }

    fn lib_right_click(&mut self, lx: f32, ly: f32) {
        let rect = self.lib_surface_rect();
        let hit = {
            let view = self.lib_view_ref();
            ui::lib_hit(&view, rect.2, rect.3, lx, ly)
        };
        match hit {
            Some(LibHit::Card(pos)) | Some(LibHit::Star(pos)) => self.lib_toggle_favorite(pos),
            _ => {}
        }
    }

    fn lib_move_selection(&mut self, delta: i32) {
        if self.lib_view.is_empty() {
            return;
        }
        let cur = self.lib_selected.unwrap_or(0) as i32;
        let next = (cur + delta).clamp(0, self.lib_view.len() as i32 - 1) as usize;
        self.lib_selected = Some(next);
        let rect = self.lib_surface_rect();
        let scroll = {
            let view = self.lib_view_ref();
            ui::lib_scroll_to_show(&view, rect.2, rect.3, next)
        };
        self.lib_scroll = scroll;
        self.needs_repaint = true;
        self.flush();
    }

    /// Persist the resume point of the file currently loaded, if it is
    /// in the library. Near the end counts as finished.
    fn save_resume(&mut self) {
        if !self.settings.remember_file_position {
            return;
        }
        let Some(path) = self.current_path.clone() else { return };
        if self.idle {
            return;
        }
        let pos = self.player().position();
        let dur = self.player().duration();
        let mut changed = false;
        if let Some(e) = self.library.entry_mut(&path) {
            let next = if dur > 0.0 && pos >= dur - 20.0 {
                0.0
            } else if pos >= 5.0 {
                pos
            } else {
                e.resume_secs
            };
            if (next - e.resume_secs).abs() > 4.0 || (next == 0.0 && e.resume_secs != 0.0) {
                e.resume_secs = next;
                changed = true;
            }
        }
        if changed {
            self.library.save();
        }
    }

    fn select_only(&mut self, i: usize) {
        self.sync_selection();
        for s in self.pl_selected.iter_mut() { *s = false; }
        if i < self.pl_selected.len() { self.pl_selected[i] = true; }
        self.pl_anchor = i;
    }

    fn first_selected(&self) -> Option<usize> {
        self.pl_selected.iter().position(|s| *s)
    }

    fn selected_or_current(&self) -> Vec<usize> {
        let sel: Vec<usize> = self.pl_selected.iter().enumerate().filter(|(_, s)| **s).map(|(i, _)| i).collect();
        if sel.is_empty() && !self.playlist.is_empty() {
            vec![self.index.min(self.playlist.len() - 1)]
        } else {
            sel
        }
    }

    fn pl_add_files(&mut self) {
        self.needs_repaint = true;
        self.flush();
        let files = open_file_dialog(self.main_wnd, &self.settings.last_folder);
        if !files.is_empty() {
            let n = self.add_paths(files.into_iter().map(PathBuf::from).collect());
            self.toast(format!("Added {n} item(s)"));
        }
        self.popup = Some(Popup::Playlist);
        self.needs_repaint = true;
        self.flush();
    }

    fn pl_shuffle(&mut self) {
        let n = self.playlist.len();
        if n < 2 { return; }
        let mut order: Vec<usize> = (0..n).collect();
        let mut seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0x9E3779B97F4A7C15) | 1;
        for i in (1..n).rev() {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let j = (seed % (i as u64 + 1)) as usize;
            order.swap(i, j);
        }
        self.reorder(order);
        self.toast("Playlist shuffled".into());
    }

    fn pl_sort(&mut self, code: u8) {
        let n = self.playlist.len();
        if n < 2 {
            self.popup = Some(Popup::Playlist);
            return;
        }
        let mut order: Vec<usize> = (0..n).collect();
        match code {
            0 => order.sort_by_key(|&i| self.playlist[i].name().to_ascii_lowercase()),
            1 => order.sort_by_key(|&i| self.playlist[i].path.to_string_lossy().to_ascii_lowercase()),
            2 => order.sort_by_key(|&i| self.playlist[i].duration_ms.unwrap_or(u64::MAX)),
            3 => order.sort_by_key(|&i| self.playlist[i].path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()),
            _ => order.reverse(),
        }
        self.reorder(order);
        self.popup = Some(Popup::Playlist);
        self.toast("Playlist sorted".into());
    }

    fn reorder(&mut self, order: Vec<usize>) {
        let old_index = self.index;
        let old_sel = self.pl_selected.clone();
        self.playlist = order.iter().map(|&i| self.playlist[i].clone()).collect();
        self.pl_selected = order.iter().map(|&i| old_sel.get(i).copied().unwrap_or(false)).collect();
        self.index = order.iter().position(|&i| i == old_index).unwrap_or(0);
        self.pl_anchor = self.index;
        self.needs_repaint = true;
    }

    fn pl_copy(&mut self) {
        let paths: Vec<String> = self.selected_or_current().iter().filter_map(|&i| self.playlist.get(i)).map(|it| it.path.to_string_lossy().into_owned()).collect();
        if clipboard_copy_files(self.main_wnd, &paths) {
            self.toast(format!("Copied {} item(s)", paths.len()));
        }
        self.popup = Some(Popup::Playlist);
    }

    fn pl_paste(&mut self) {
        let paths = clipboard_paste_paths(self.main_wnd);
        if paths.is_empty() {
            self.toast("Clipboard has no files".into());
        } else {
            let n = self.add_paths(paths.into_iter().map(PathBuf::from).collect());
            self.toast(format!("Pasted {n} item(s)"));
        }
        self.popup = Some(Popup::Playlist);
    }

    fn pl_remove(&mut self) {
        let sel = self.selected_or_current();
        if sel.is_empty() { return; }
        let removed_current = sel.contains(&self.index);
        let first_removed = *sel.iter().min().unwrap_or(&0);
        let mut kept: Vec<Item> = Vec::new();
        for (i, item) in self.playlist.iter().enumerate() {
            if !sel.contains(&i) { kept.push(item.clone()); }
        }
        let removed_before = sel.iter().filter(|&&i| i < self.index).count();
        self.playlist = kept;
        self.pl_selected = vec![false; self.playlist.len()];
        if self.playlist.is_empty() {
            self.index = 0;
            self.player().stop();
            self.go_idle();
            self.popup = Some(Popup::Playlist);
        } else if removed_current {
            self.index = first_removed.min(self.playlist.len() - 1);
            self.select_only(self.index);
            if !self.idle { self.play_current(); }
        } else {
            self.index -= removed_before;
            self.select_only(self.index.min(self.playlist.len() - 1));
        }
        self.toast(format!("Removed {} item(s)", sel.len()));
        self.needs_repaint = true;
    }

    fn pl_move(&mut self, dir: i32) {
        let n = self.playlist.len();
        if n < 2 { return; }
        self.sync_selection();
        let range: Vec<usize> = if dir < 0 { (1..n).collect() } else { (0..n - 1).rev().collect() };
        for i in range {
            let j = (i as i32 + dir) as usize;
            if self.pl_selected[i] && !self.pl_selected[j] {
                self.playlist.swap(i, j);
                self.pl_selected.swap(i, j);
                if self.index == i { self.index = j; } else if self.index == j { self.index = i; }
            }
        }
        self.needs_repaint = true;
    }

    fn pl_save(&mut self) {
        match self.playlist_path.clone() {
            Some(path) => {
                let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                let res = if ext == "m3u" || ext == "m3u8" {
                    playlist::save_m3u8(&path, &self.playlist)
                } else {
                    playlist::save_mpcpl(&path, &self.playlist)
                };
                match res {
                    Ok(()) => self.toast(format!("Saved {}", path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())),
                    Err(e) => self.toast(format!("Save failed: {e}")),
                }
                if matches!(self.popup, Some(Popup::PlaylistMenu) | Some(Popup::SubMenu(_)) | Some(Popup::Menu)) {
                    self.popup = Some(Popup::Playlist);
                }
            }
            None => self.pl_save_as(),
        }
    }
    fn pl_add_folder(&mut self) {
        let idx = self.first_selected().unwrap_or(self.index);
        let Some(item) = self.playlist.get(idx) else {
            self.toast("No item selected".into());
            return;
        };
        let Some(parent) = item.path.parent().map(|p| p.to_path_buf()) else {
            self.toast("Item has no containing folder".into());
            return;
        };
        let n = self.add_paths(vec![parent]);
        self.toast(format!("Added {n} item(s) from folder"));
        self.popup = Some(Popup::Playlist);
        self.scroll = 0.0;
    }
    fn pl_save_as(&mut self) {
        if self.playlist.is_empty() {
            self.toast("Playlist is empty".into());
            return;
        }
        self.needs_repaint = true;
        self.flush();
        let default = if self.playlist_name.is_empty() { "playlist.mpcpl".to_string() } else { format!("{}.mpcpl", self.playlist_name) };
        if let Some(path) = save_file_dialog(self.main_wnd, &self.settings.last_folder, &default, 0) {
            let p = PathBuf::from(&path);
            let is_m3u = p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("m3u8") || e.eq_ignore_ascii_case("m3u")).unwrap_or(false);
            let result = if is_m3u { playlist::save_m3u8(&p, &self.playlist) } else { playlist::save_mpcpl(&p, &self.playlist) };
            match result {
                Ok(()) => {
                    self.playlist_name = p.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    self.playlist_path = Some(p.clone());
                    self.toast(format!("Saved {}", p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
                }
                Err(e) => self.toast(format!("Save failed: {e}")),
            }
        }
        self.popup = Some(Popup::Playlist);
        self.needs_repaint = true;
        self.flush();
    }

    fn pl_save_thumbnail(&mut self) {
        let target = self.first_selected().unwrap_or(self.index);
        if self.idle || target != self.index {
            self.toast("Play the item first, then save its thumbnail".into());
            self.popup = Some(Popup::Playlist);
            return;
        }
        self.needs_repaint = true;
        self.flush();
        let stem = self.playlist.get(self.index).and_then(|i| i.path.file_stem()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "thumbnail".into());
        if let Some(path) = save_file_dialog(self.main_wnd, &self.settings.last_folder, &format!("{stem}.jpg"), 1) {
            self.player().cmd(&["screenshot-to-file", &path, "video"]);
            self.toast("Thumbnail saved".into());
        }
        self.popup = Some(Popup::Playlist);
        self.needs_repaint = true;
        self.flush();
    }

    fn pl_explore(&mut self) {
        let target = self.first_selected().unwrap_or(self.index);
        if let Some(item) = self.playlist.get(target) {
            explore_item(&item.path.to_string_lossy());
        }
        self.popup = Some(Popup::Playlist);
    }

    /// Mouse wheel on the strips: over the seek bar seeks by the
    /// configured step (default 10s), over volume/mute adjusts volume,
    /// elsewhere on the bottom bar volume, top bar volume.
    /// `lx, ly` are strip-local logical coords, `delta` signed wheel
    /// notches (positive = scroll up). Callers convert lParam screen
    /// coords via ScreenToClient first; lParam is never client coords.
    fn strip_wheel(&mut self, which: u8, lx: f32, ly: f32, delta: f32) {
        if self.idle {
            return;
        }
        self.show_controls();
        if which == 2 {
            if let Some(lay) = self.layout.clone() {
                // Match hit_bottom's seek tolerance (10px) so the wheel
                // zone lines up with the clickable bar, not a wider band.
                let over_seek = (ly - lay.seek_y).abs() <= 10.0 && lx >= lay.seek_l && lx <= lay.seek_r;
                let over_vol = lay.row.vol_x.map(|vx| lx >= lay.row.mute - 16.0 && lx <= vx + ui::VOL_W + 8.0 && (ly - lay.row_y).abs() <= 16.0).unwrap_or(false);
                if over_seek && !over_vol {
                    let step = self.settings.scroll_seek_secs * delta as f64;
                    self.player().seek_rel(step);
                    self.eof_handled = false;
                    let pos = self.player().position();
                    self.toast(format!("{} / {}", ui::fmt_time(pos), ui::fmt_time(self.player().duration())));
                    self.needs_repaint = true;
                    return;
                }
            }
        }
        let v = (self.player().volume() + delta as f64 * 5.0).clamp(0.0, 130.0);
        self.handle_action(Action::SetVolume(v));
    }
    /// WM_CHAR: search-box typing while the library is open, or while the
    /// docked playlist side panel's search field is focused.
    fn handle_char(&mut self, c: char) -> bool {
        if self.popup == Some(Popup::Playlist) && self.pl_search_focus {
            match c {
                '\u{8}' => {
                    self.pl_query.pop();
                }
                '\r' | '\n' => {
                    if let Some(i) = self.first_selected() {
                        self.handle_action(Action::PlPlay(i));
                    }
                    return true;
                }
                '\u{1b}' => return true,
                c if !c.is_control() => {
                    if self.pl_query.chars().count() < 120 {
                        self.pl_query.push(c);
                    }
                }
                _ => return true,
            }
            self.pl_scroll = 0.0;
            self.needs_repaint = true;
            self.flush();
            return true;
        }
        if self.popup != Some(Popup::Library) || !self.lib_search_focus {
            return false;
        }
        match c {
            '\u{8}' => {
                self.lib_query.pop();
            }
            '\r' | '\n' => {
                if let Some(pos) = self.lib_selected.or(if self.lib_view.is_empty() { None } else { Some(0) }) {
                    self.lib_play(pos);
                }
                return true;
            }
            '\u{1b}' => return true,
            c if !c.is_control() => {
                if self.lib_query.chars().count() < 120 {
                    self.lib_query.push(c);
                }
            }
            _ => return true,
        }
        self.lib_scroll = 0.0;
        self.lib_selected = Some(0);
        self.lib_refresh_view();
        self.needs_repaint = true;
        self.flush();
        true
    }

    fn handle_key(&mut self, vk: usize, ctrl: bool, shift: bool) -> bool {
        // Context menu over the panel: Escape closes just the menu.
        if self.pl_menu.is_some() && vk == VK_ESCAPE {
            self.pl_menu = None;
            self.pl_menu_view = None;
            self.needs_repaint = true;
            self.flush();
            return true;
        }
        if ctrl && vk == 0x4C {
            self.toggle_library();
            return true;
        }
        if ctrl && vk == 0x4D {
            self.toggle_mini();
            return true;
        }
        // Docked playlist search: Escape leaves the field; arrows move the
        // selection (handled by the pl_open block below, but a focused
        // search field should never fall through to seek keys).
        if self.popup == Some(Popup::Playlist) && self.pl_search_focus {
            match vk {
                VK_ESCAPE => {
                    self.pl_search_focus = false;
                    self.needs_repaint = true;
                    self.flush();
                    return true;
                }
                VK_RETURN => {
                    if let Some(i) = self.first_selected() {
                        self.handle_action(Action::PlPlay(i));
                    }
                    return true;
                }
                VK_UP | VK_DOWN => {
                    if !self.playlist.is_empty() {
                        let cur = self.first_selected().unwrap_or(self.index);
                        let next = if vk == VK_UP {
                            cur.saturating_sub(1)
                        } else {
                            (cur + 1).min(self.playlist.len() - 1)
                        };
                        self.select_only(next);
                        self.needs_repaint = true;
                        self.flush();
                    }
                    return true;
                }
                _ => return true,
            }
        }
        if self.popup == Some(Popup::Library) {
            let rect = self.lib_surface_rect();
            let cols = {
                let view = self.lib_view_ref();
                ui::lib_cols(&view, rect.2).max(1) as i32
            };
            let handled = match vk {
                VK_ESCAPE => {
                    if self.lib_search_focus && !self.lib_query.is_empty() {
                        self.lib_query.clear();
                        self.lib_scroll = 0.0;
                        self.lib_refresh_view();
                    } else if self.lib_search_focus {
                        self.lib_search_focus = false;
                    } else {
                        self.close_popup();
                    }
                    true
                }
                VK_RETURN => {
                    if let Some(pos) = self.lib_selected.or(if self.lib_view.is_empty() { None } else { Some(0) }) {
                        self.lib_play(pos);
                    }
                    true
                }
                VK_LEFT => { self.lib_move_selection(-1); true }
                VK_RIGHT => { self.lib_move_selection(1); true }
                VK_UP => { self.lib_move_selection(-cols); true }
                VK_DOWN => { self.lib_move_selection(cols); true }
                VK_PRIOR => { self.lib_move_selection(-cols * 3); true }
                VK_NEXT => { self.lib_move_selection(cols * 3); true }
                VK_HOME => { self.lib_move_selection(-(self.lib_view.len() as i32)); true }
                VK_END => { self.lib_move_selection(self.lib_view.len() as i32); true }
                0x46 if !self.lib_search_focus => {
                    if let Some(pos) = self.lib_selected {
                        self.lib_toggle_favorite(pos);
                    }
                    true
                }
                0x47 if !self.lib_search_focus => {
                    self.lib_handle_hit(LibHit::ToggleGrid);
                    true
                }
                // While typing in search, characters arrive via WM_CHAR;
                // swallow shortcut keys so "q"/space/F don't fire.
                _ if self.lib_search_focus => true,
                _ => false,
            };
            if handled {
                self.show_controls();
                self.needs_repaint = true;
                self.flush();
                return true;
            }
        }
        let pl_open = matches!(self.popup, Some(Popup::Playlist) | Some(Popup::PlaylistMenu) | Some(Popup::PlaylistSort) | Some(Popup::PlaylistOptions) | Some(Popup::PlaylistProps)) || self.pl_menu.is_some();
        if ctrl && vk == 0x37 {
            self.toggle_playlist();
            return true;
        }
        if pl_open {
            let handled = match vk {
                VK_DELETE => { self.handle_action(Action::PlRemove); true }
                VK_RETURN => {
                    if let Some(i) = self.first_selected() { self.handle_action(Action::PlPlay(i)); }
                    true
                }
                VK_UP if ctrl => { self.handle_action(Action::PlMove(-1)); true }
                VK_DOWN if ctrl => { self.handle_action(Action::PlMove(1)); true }
                VK_UP | VK_DOWN => {
                    if !self.playlist.is_empty() {
                        let cur = self.first_selected().unwrap_or(self.index);
                        let next = if vk == VK_UP { cur.saturating_sub(1) } else { (cur + 1).min(self.playlist.len() - 1) };
                        self.select_only(next);
                        self.needs_repaint = true;
                        self.flush();
                    }
                    true
                }
                0x41 if ctrl => { self.handle_action(Action::PlSelectAll); true }
                0x43 if ctrl => { self.handle_action(Action::PlCopy); true }
                0x56 if ctrl => { self.handle_action(Action::PlPaste); true }
                0x52 if ctrl => { self.handle_action(Action::PlShuffle); true }
                0x4F if ctrl => { self.handle_action(Action::PlAddFiles); true }
                0x53 if ctrl => { self.handle_action(Action::PlSave); true }
                _ => false,
            };
            if handled {
                self.show_controls();
                self.needs_repaint = true;
                self.flush();
                return true;
            }
        }
        // PnS Numpad shortcuts + Alt+X (Alt arrives via WM_SYSKEYDOWN,
        // routed here by every window proc). Numpad 0-9 = 0x60..=0x69.
        let alt = key_down(VK_MENU as i32);
        if alt && vk == 0x58 {
            self.handle_action(Action::Close);
            return true;
        }
        let pns_action = match (ctrl, alt, vk) {
            (false, false, 0x69) => Some(Action::PnS(0)),
            (false, false, 0x61) => Some(Action::PnS(1)),
            (false, false, 0x66) => Some(Action::PnS(2)),
            (false, false, 0x64) => Some(Action::PnS(3)),
            (false, false, 0x68) => Some(Action::PnS(4)),
            (false, false, 0x62) => Some(Action::PnS(5)),
            (true, false, 0x66) => Some(Action::PnS(6)),
            (true, false, 0x64) => Some(Action::PnS(7)),
            (true, false, 0x68) => Some(Action::PnS(8)),
            (true, false, 0x62) => Some(Action::PnS(9)),
            (true, false, 0x65) => Some(Action::PnS(10)),
            (false, true, 0x63) => Some(Action::Rotate),
            (false, true, 0x61) => Some(Action::RotateBack),
            (false, true, 0x62) => Some(Action::PnS(11)),
            (false, true, 0x66) => Some(Action::ToggleMirror),
            _ => None,
        };
        if let Some(action) = pns_action {
            self.handle_action(action);
            self.show_controls();
            self.needs_repaint = true;
            self.flush();
            return true;
        }
        let handled = match vk {
            VK_SPACE | 0x4B => {
                self.handle_action(Action::PlayPause);
                true
            }
            VK_LEFT | VK_RIGHT => {
                let secs = if vk == VK_LEFT {
                    if shift { -30.0 } else if ctrl { -60.0 } else { -5.0 }
                } else if shift {
                    30.0
                } else if ctrl {
                    60.0
                } else {
                    5.0
                };
                if !self.idle {
                    self.player().seek_rel(secs);
                    self.skip = Some((secs, Instant::now()));
                }
                true
            }
            VK_UP => {
                let v = (self.player().volume() + 5.0).min(130.0);
                self.handle_action(Action::SetVolume(v));
                true
            }
            VK_DOWN => {
                let v = (self.player().volume() - 5.0).max(0.0);
                self.handle_action(Action::SetVolume(v));
                true
            }
            VK_HOME => {
                if !self.idle {
                    self.player().seek_abs(0.0);
                }
                true
            }
            VK_END => {
                let d = self.player().duration();
                if !self.idle {
                    self.player().seek_abs((d - 5.0).max(0.0));
                }
                true
            }
            VK_PRIOR | 0x50 => {
                self.prev();
                true
            }
            VK_NEXT | 0x4E => {
                self.next();
                true
            }
            VK_RETURN => {
                self.toggle_fullscreen();
                true
            }
            VK_ESCAPE => {
                if self.pl_menu.is_some() {
                    self.pl_menu = None;
                    self.pl_menu_view = None;
                } else if self.popup.is_some() {
                    self.close_popup();
                } else if self.fullscreen {
                    self.toggle_fullscreen();
                } else if self.mini {
                    self.toggle_mini();
                }
                true
            }
            0x46 => {
                self.toggle_fullscreen();
                true
            }
            0x4D => {
                self.handle_action(Action::ToggleMute);
                true
            }
            0x4F if ctrl => {
                self.handle_action(Action::OpenFile);
                true
            }
            0x4F => {
                self.handle_action(Action::OpenPanel(Panel::Settings));
                true
            }
            0x7A => {
                self.toggle_fullscreen();
                true
            }
            0x79 if shift => {
                self.handle_action(Action::OpenPanel(Panel::Properties));
                true
            }
            0x51 => {
                unsafe { PostQuitMessage(0) };
                true
            }
            0x56 => {
                self.handle_action(Action::ToggleSubtitles);
                true
            }
            0x44 if !ctrl => {
                self.handle_action(Action::DownloadSubs);
                true
            }
            0x4C => {
                self.handle_action(Action::ToggleLoop);
                true
            }
            0x41 => {
                let audios: Vec<i64> = self.info.tracks.iter().filter(|t| t.kind == "audio").map(|t| t.id).collect();
                if audios.len() > 1 {
                    let cur = self.info.tracks.iter().find(|t| t.kind == "audio" && t.selected).map(|t| t.id).unwrap_or(audios[0]);
                    let pos = audios.iter().position(|id| *id == cur).unwrap_or(0);
                    let next = audios[(pos + 1) % audios.len()];
                    self.handle_action(Action::SelectAudio(next));
                    self.toast(format!("Audio track #{next}"));
                }
                true
            }
            0x52 => {
                if shift {
                    self.handle_action(Action::RotateBack);
                } else {
                    self.handle_action(Action::Rotate);
                }
                true
            }
            0x53 => {
                self.handle_action(Action::Screenshot);
                true
            }
            0xBE => {
                if shift {
                    self.handle_action(Action::FrameStep);
                } else {
                    self.handle_action(Action::Stop);
                }
                true
            }
            0xBC => {
                self.handle_action(Action::FrameBack);
                true
            }
            0xDB => {
                let s = (self.player().speed() - 0.1).max(0.1);
                self.handle_action(Action::SetSpeed((s * 10.0).round() / 10.0));
                true
            }
            0xDD => {
                let s = (self.player().speed() + 0.1).min(4.0);
                self.handle_action(Action::SetSpeed((s * 10.0).round() / 10.0));
                true
            }
            0x30..=0x39 => {
                let pct = (vk - 0x30) as f64 / 10.0;
                let d = self.player().duration();
                if d > 0.0 && !self.idle {
                    self.player().seek_abs(d * pct);
                }
                true
            }
            _ => false,
        };
        if handled {
            self.show_controls();
            self.needs_repaint = true;
            self.flush();
        }
        handled
    }

    // ── Hover / click helpers ─────────────────────────────────────────────

    fn hit_bottom_ctl(&self, lx: f32, ly: f32) -> Option<Control> {
        self.layout.as_ref().and_then(|lay| ui::hit_bottom(lay, self.fullscreen, lx, ly))
    }

    fn hit_top_ctl(&self, lx: f32, ly: f32) -> Option<Control> {
        let maximized = unsafe { IsZoomed(self.main_wnd) != 0 };
        ui::hit_top(self.w_log, self.fullscreen, maximized, lx, ly)
    }

    fn set_hover(&mut self, h: Option<Control>) {
        if self.hover != h {
            self.hover = h;
            self.hover_since = Instant::now();
            self.tip_shown = false;
            self.hover_cursor = h.map(ui::cursor_for).unwrap_or(0);
            self.needs_repaint = true;
            unsafe {
                let cur = match self.hover_cursor {
                    1 => IDC_HAND,
                    2 => IDC_SIZEWE,
                    _ => IDC_ARROW,
                };
                SetCursor(LoadCursorW(std::ptr::null_mut(), cur));
            }
        }
    }

    fn activate_control(&mut self, c: Control) {
        match c {
            Control::Menu => {
                self.nav_hover = None;
                self.toggle_popup(Popup::Nav);
            }
            Control::WinMin => self.handle_action(Action::Minimize),
            Control::WinMax => self.handle_action(Action::MaximizeToggle),
            Control::WinClose => self.handle_action(Action::Close),
            Control::Play => self.handle_action(Action::PlayPause),
            Control::Prev => {
                if self.index > 0 && !self.idle {
                    self.prev();
                }
            }
            Control::Next => {
                if self.index + 1 < self.playlist.len() && !self.idle {
                    self.next();
                }
            }
            Control::Mute => self.handle_action(Action::ToggleMute),
            Control::Rotate => self.handle_action(Action::Rotate),
            Control::Mirror => self.handle_action(Action::ToggleMirror),
            Control::Repeat => self.handle_action(Action::ToggleLoop),
            Control::Captions => self.toggle_popup(Popup::Panel(Panel::Subtitles)),
            Control::OnTop => self.handle_action(Action::ToggleOnTop),
            Control::Speed => self.toggle_popup(Popup::Panel(Panel::Speed)),
            Control::DecoderChip => self.toggle_popup(Popup::Panel(Panel::Decoder)),
            Control::Playlist => self.toggle_playlist(),
            Control::Fullscreen => self.handle_action(Action::Fullscreen),
            _ => {}
        }
    }

    // ── Mouse handling: strips ────────────────────────────────────────────

    fn strip_mouse_move(&mut self, which: u8, lx: f32, ly: f32) {
        // No show_controls() here: hiding the strips generates a synthetic
        // WM_MOUSEMOVE on the window under the stationary cursor, which
        // would reshow them and blink. Tick cursor polling handles real
        // movement; this only updates hover state.
        if self.drag == Some(Drag::Seek) {
            self.drag_seek_to(lx);
            return;
        }
        if self.drag == Some(Drag::Volume) {
            self.drag_volume_to(lx);
            return;
        }
        let h = if which == 1 { self.hit_top_ctl(lx, ly) } else { self.hit_bottom_ctl(lx, ly) };
        let hs = if which == 2 && h == Some(Control::Seek) {
            self.layout.as_ref().map(|lay| ((lx - lay.k0) / lay.kw).clamp(0.0, 1.0))
        } else {
            None
        };
        if hs != self.hover_seek {
            self.hover_seek = hs;
            self.needs_repaint = true;
        }
        self.set_hover(h);
        if self.needs_repaint {
            self.flush();
        }
    }

    fn strip_mouse_leave(&mut self) {
        if self.drag.is_none() {
            let had = self.hover.is_some() || self.hover_seek.is_some();
            self.hover_seek = None;
            self.set_hover(None);
            if had || self.needs_repaint {
                self.needs_repaint = true;
                self.flush();
            }
        }
    }

    fn strip_lbutton_down(&mut self, which: u8, lx: f32, ly: f32) {
        self.show_controls();
        unsafe {
            SetForegroundWindow(self.main_wnd);
            SetFocus(self.main_wnd);
        }
        if which == 1 {
            match self.hit_top_ctl(lx, ly) {
                Some(Control::TitleDrag) => {
                    if self.popup.is_some() {
                        self.close_popup();
                        self.flush();
                        return;
                    }
                    unsafe {
                        ReleaseCapture();
                        SendMessageW(self.main_wnd, WM_NCLBUTTONDOWN, HTCAPTION, 0);
                    }
                }
                Some(c) => {
                    if self.popup.is_some() && c != Control::Menu {
                        self.close_popup();
                    }
                    self.pressed = Some(c);
                    self.press_strip = 1;
                    self.set_hover(Some(c));
                    unsafe { SetCapture(self.top_wnd) };
                    self.needs_repaint = true;
                    self.flush();
                }
                None => {
                    if self.popup.is_some() {
                        self.close_popup();
                        self.flush();
                    }
                }
            }
            return;
        }
        // Bottom strip.
        let hit = self.hit_bottom_ctl(lx, ly);
        if self.popup.is_some() {
            let same = matches!(
                (self.popup, hit),
                (Some(Popup::Panel(Panel::Speed)), Some(Control::Speed))
                    | (Some(Popup::Panel(Panel::Subtitles)), Some(Control::Captions))
                    | (Some(Popup::Playlist), Some(Control::Playlist))
            );
            if !same {
                self.close_popup();
                if hit.is_none() {
                    self.flush();
                    return;
                }
            }
        }
        match hit {
            Some(Control::Seek) => {
                unsafe { SetCapture(self.bottom_wnd) };
                self.press_seek(lx);
            }
            Some(Control::Volume) => {
                unsafe { SetCapture(self.bottom_wnd) };
                self.press_volume(lx);
            }
            Some(c) => {
                self.pressed = Some(c);
                self.press_strip = 2;
                self.set_hover(Some(c));
                unsafe { SetCapture(self.bottom_wnd) };
                self.needs_repaint = true;
                self.flush();
            }
            None => {
                unsafe {
                    ReleaseCapture();
                    SendMessageW(self.main_wnd, WM_NCLBUTTONDOWN, HTCAPTION, 0);
                }
            }
        }
    }

    fn strip_lbutton_up(&mut self, which: u8, lx: f32, ly: f32) {
        unsafe { ReleaseCapture() };
        if let Some(d) = self.drag {
            match d {
                Drag::Seek => {
                    let f = self.drag_frac.take();
                    self.drag = None;
                    if let Some(f) = f {
                        let dur = self.player().duration();
                        if dur > 0.0 {
                            self.player().seek_abs(f as f64 * dur);
                        }
                    }
                    let h = self.hit_bottom_ctl(lx, ly);
                    self.hover_seek = if h == Some(Control::Seek) {
                        self.layout.as_ref().map(|lay| ((lx - lay.k0) / lay.kw).clamp(0.0, 1.0))
                    } else {
                        None
                    };
                    self.set_hover(h);
                }
                Drag::Volume => {
                    self.drag = None;
                    let h = self.hit_bottom_ctl(lx, ly);
                    self.set_hover(h);
                }
            }
            self.needs_repaint = true;
            self.flush();
            return;
        }
        if let Some(p) = self.pressed.take() {
            self.press_strip = 0;
            let h = if which == 1 { self.hit_top_ctl(lx, ly) } else { self.hit_bottom_ctl(lx, ly) };
            if h == Some(p) {
                self.activate_control(p);
            }
            self.needs_repaint = true;
            self.flush();
        }
    }

    fn press_seek(&mut self, lx: f32) {
        let Some(lay) = self.layout.clone() else { return };
        let f = ((lx - lay.k0) / lay.kw).clamp(0.0, 1.0);
        self.drag = Some(Drag::Seek);
        self.drag_frac = Some(f);
        self.hover_seek = Some(f);
        self.set_hover(Some(Control::Seek));
        let dur = self.player().duration();
        if dur > 0.0 {
            self.player().seek_abs(f as f64 * dur);
            self.last_seek_send = Instant::now();
        }
        self.needs_repaint = true;
        self.flush();
    }

    fn drag_seek_to(&mut self, lx: f32) {
        let Some(lay) = self.layout.clone() else { return };
        let f = ((lx - lay.k0) / lay.kw).clamp(0.0, 1.0);
        if self.drag_frac == Some(f) {
            return;
        }
        self.drag_frac = Some(f);
        self.hover_seek = Some(f);
        let dur = self.player().duration();
        if dur > 0.0 && self.last_seek_send.elapsed().as_millis() >= 110 {
            self.player().seek_keyframe(f as f64 * dur);
            self.last_seek_send = Instant::now();
        }
        self.needs_repaint = true;
        self.flush();
    }

    fn press_volume(&mut self, lx: f32) {
        self.drag = Some(Drag::Volume);
        self.set_hover(Some(Control::Volume));
        self.drag_volume_to(lx);
    }

    fn drag_volume_to(&mut self, lx: f32) {
        let Some(space) = self.layout.as_ref().and_then(|l| l.row.vol_x) else { return };
        let vl = space + 4.0;
        let vw = ui::VOL_W - 8.0;
        let mut v = ((lx - vl) / vw).clamp(0.0, 1.0) as f64 * ui::VOL_MAX;
        if (v - 100.0).abs() < 2.5 {
            v = 100.0;
        }
        let v = v.round();
        let cur = self.player().volume();
        let was_muted = self.player().muted();
        if (cur - v).abs() < 0.01 && !was_muted {
            return;
        }
        self.player().set_volume(v);
        if was_muted {
            self.player().set_mute(false);
            self.settings.muted = false;
        }
        self.settings.volume = v;
        self.volume_osd();
        self.needs_repaint = true;
        self.flush();
    }

    // ── Mouse handling: popup ─────────────────────────────────────────────

    fn popup_hit(&self, lx: f32, ly: f32) -> Option<usize> {
        let pv = self.popup_view.as_ref()?;
        ui::popup_hit(&pv.model, pv.content_h, self.scroll, lx, ly)
    }

    /// Row under the cursor in the playlist context menu (popup2), if open.
    fn pl_menu_hit(&self, lx: f32, ly: f32) -> Option<usize> {
        let pv = self.pl_menu_view.as_ref()?;
        ui::popup_hit(&pv.model, pv.content_h, self.pl_menu_scroll, lx, ly)
    }

    fn pls_view_ref(&self) -> PlsView<'_> {
        PlsView {
            entries: &self.pls_entries,
            hover: self.pls_hover,
            scroll: self.pls_scroll,
            current: if self.idle { None } else { self.playlist.get(self.index).map(|i| i.path.as_path()) },
        }
    }

    fn popup_mouse_move(&mut self, lx: f32, ly: f32) {
        if self.popup == Some(Popup::Playlist) && self.pl_menu.is_none() {
            let (w, h) = self.popup_view.as_ref().map(|v| (v.w, v.h)).unwrap_or((ui::PL_DOCK_W, 0.0));
            let hit = {
                let view = self.pl_dock_view_ref();
                ui::pl_dock_hit(&view, w, h, lx, ly)
            };
            if hit != self.pl_hover {
                self.pl_hover = hit;
                self.needs_repaint = true;
                self.flush();
            }
            return;
        }
        if self.popup == Some(Popup::Home) && self.pl_menu.is_none() {
            let (w, h) = self.popup_view.as_ref().map(|v| (v.w, v.h)).unwrap_or((0.0, 0.0));
            let hit = {
                let view = self.home_view_ref();
                ui::home_hit(&view, w, h, lx, ly)
            };
            if hit != self.home_hover {
                self.home_hover = hit;
                self.needs_repaint = true;
                self.flush();
            }
            return;
        }
        if self.popup == Some(Popup::Playlists) && self.pl_menu.is_none() {
            let (w, h) = self.popup_view.as_ref().map(|v| (v.w, v.h)).unwrap_or((ui::RIGHT_DOCK_W, 0.0));
            let hit = {
                let view = self.pls_view_ref();
                ui::pls_hit(&view, w, h, lx, ly)
            };
            if hit != self.pls_hover {
                self.pls_hover = hit;
                self.needs_repaint = true;
                self.flush();
            }
            return;
        }
        if self.popup == Some(Popup::Nav) && self.pl_menu.is_none() {
            let hit = ui::nav_hit(ui::NAV_W, self.popup_view.as_ref().map(|v| v.h).unwrap_or(0.0), lx, ly);
            if hit != self.nav_hover {
                self.nav_hover = hit;
                self.needs_repaint = true;
                self.flush();
            }
            return;
        }
        if self.popup == Some(Popup::Library) && self.pl_menu.is_none() {
            let rect = self.lib_surface_rect();
            let hit = {
                let view = self.lib_view_ref();
                ui::lib_hit(&view, rect.2, rect.3, lx, ly)
            };
            if hit != self.lib_hover {
                self.lib_hover = hit;
                self.needs_repaint = true;
                self.flush();
            }
            return;
        }
        let h = if self.pl_menu_view.is_some() {
            self.pl_menu_hit(lx, ly)
        } else {
            self.popup_hit(lx, ly)
        }.map(Control::PopupRow);
        self.set_hover(h);
        if self.needs_repaint {
            self.flush();
        }
    }

    fn popup_mouse_leave(&mut self) {
        if self.home_hover.take().is_some() {
            self.needs_repaint = true;
            self.flush();
        }
        if self.pls_hover.take().is_some() {
            self.needs_repaint = true;
            self.flush();
        }
        if self.nav_hover.take().is_some() {
            self.needs_repaint = true;
            self.flush();
        }
        if self.pl_hover.take().is_some() {
            self.needs_repaint = true;
            self.flush();
        }
        if self.lib_hover.take().is_some() {
            self.needs_repaint = true;
            self.flush();
        }
        if self.pressed.is_none() {
            let had = self.hover.is_some();
            self.set_hover(None);
            if had || self.needs_repaint {
                self.needs_repaint = true;
                self.flush();
            }
        }
    }

    fn popup_lbutton_down(&mut self, lx: f32, ly: f32) {
        unsafe {
            SetForegroundWindow(self.main_wnd);
            SetFocus(self.main_wnd);
        }
        if self.popup == Some(Popup::Playlist) && self.pl_menu.is_none() {
            let (w, h) = self.popup_view.as_ref().map(|v| (v.w, v.h)).unwrap_or((ui::PL_DOCK_W, 0.0));
            let hit = {
                let view = self.pl_dock_view_ref();
                ui::pl_dock_hit(&view, w, h, lx, ly)
            };
            if let Some(hit) = hit {
                self.pl_dock_activate(hit);
            }
            return;
        }
        if self.popup == Some(Popup::Home) && self.pl_menu.is_none() {
            let (w, h) = self.popup_view.as_ref().map(|v| (v.w, v.h)).unwrap_or((0.0, 0.0));
            let hit = {
                let view = self.home_view_ref();
                ui::home_hit(&view, w, h, lx, ly)
            };
            if let Some(hit) = hit {
                self.home_activate(hit);
            }
            return;
        }
        if self.popup == Some(Popup::Playlists) && self.pl_menu.is_none() {
            let (w, h) = self.popup_view.as_ref().map(|v| (v.w, v.h)).unwrap_or((ui::RIGHT_DOCK_W, 0.0));
            let hit = {
                let view = self.pls_view_ref();
                ui::pls_hit(&view, w, h, lx, ly)
            };
            if let Some(hit) = hit {
                self.pls_activate(hit);
            }
            return;
        }
        if self.popup == Some(Popup::Nav) && self.pl_menu.is_none() {
            let hit = ui::nav_hit(ui::NAV_W, self.popup_view.as_ref().map(|v| v.h).unwrap_or(0.0), lx, ly);
            if let Some(item) = hit {
                self.nav_activate(item);
            }
            return;
        }
        if self.popup == Some(Popup::Library) && self.pl_menu.is_none() {
            let rect = self.lib_surface_rect();
            let hit = {
                let view = self.lib_view_ref();
                ui::lib_hit(&view, rect.2, rect.3, lx, ly)
            };
            match hit {
                Some(hit) => self.lib_handle_hit(hit),
                None => {
                    self.lib_search_focus = false;
                    self.needs_repaint = true;
                    self.flush();
                }
            }
            return;
        }
        // Context menu over the playlist panel: press a row, never
        // touch the panel's own selection.
        if self.pl_menu.is_some() {
            if let Some(i) = self.pl_menu_hit(lx, ly) {
                self.pressed = Some(Control::PopupRow(i));
                self.press_strip = 4;
                self.set_hover(Some(Control::PopupRow(i)));
                unsafe { SetCapture(self.popup2_wnd) };
                self.needs_repaint = true;
                self.flush();
            }
            return;
        }
        if self.popup == Some(Popup::Playlist) {
            if let Some(row) = self.popup_hit(lx, ly) {
                let pl_idx = match self.popup_view.as_ref().and_then(|pv| pv.model.rows.get(row)) {
                    Some(RowKind::PlItem(i)) => Some(*i),
                    _ => None,
                };
                if let Some(idx) = pl_idx {
                    self.sync_selection();
                    if key_down(VK_CONTROL as i32) {
                        if idx < self.pl_selected.len() { self.pl_selected[idx] = !self.pl_selected[idx]; }
                        self.pl_anchor = idx;
                    } else if key_down(VK_SHIFT as i32) {
                        let (a, b) = (self.pl_anchor.min(idx), self.pl_anchor.max(idx));
                        for (i, s) in self.pl_selected.iter_mut().enumerate() { *s = i >= a && i <= b; }
                    } else {
                        self.select_only(idx);
                    }
                    self.needs_repaint = true;
                    self.flush();
                    return;
                }
            }
        }
        if let Some(i) = self.popup_hit(lx, ly) {
            self.pressed = Some(Control::PopupRow(i));
            self.press_strip = 3;
            self.set_hover(Some(Control::PopupRow(i)));
            unsafe { SetCapture(self.popup_wnd) };
            self.needs_repaint = true;
            self.flush();
        }
    }

    fn popup_lbutton_up(&mut self, lx: f32, ly: f32) {
        if self.popup == Some(Popup::Playlist) && self.pl_menu.is_none() {
            // Single click only selects (handled on down); release is a no-op.
            return;
        }
        if self.popup == Some(Popup::Home) && self.pl_menu.is_none() {
            return;
        }
        if self.popup == Some(Popup::Playlists) && self.pl_menu.is_none() {
            return;
        }
        if self.popup == Some(Popup::Nav) && self.pl_menu.is_none() {
            return;
        }
        if self.popup == Some(Popup::Library) && self.pl_menu.is_none() {
            return;
        }
        unsafe { ReleaseCapture() };
        let p = self.pressed.take();
        if self.press_strip == 4 {
            self.press_strip = 0;
            let h = self.pl_menu_hit(lx, ly).map(Control::PopupRow);
            if let (Some(Control::PopupRow(i)), Some(Control::PopupRow(j))) = (p, h) {
                if i == j {
                    self.activate_pl_menu_row(i);
                }
            }
            self.set_hover(h);
            self.needs_repaint = true;
            self.flush();
            return;
        }
        self.press_strip = 0;
        let h = self.popup_hit(lx, ly).map(Control::PopupRow);
        if let (Some(Control::PopupRow(i)), Some(Control::PopupRow(j))) = (p, h) {
            if i == j {
                self.activate_popup_row(i);
            }
        }
        self.set_hover(h);
        self.needs_repaint = true;
        self.flush();
    }

    fn activate_popup_row(&mut self, i: usize) {
        let action = match self.popup_view.as_ref().and_then(|pv| pv.model.rows.get(i)) {
            Some(RowKind::Item { action, .. }) => action.clone(),
            Some(RowKind::PlItem(idx)) => Action::PlPlay(*idx),
            _ => return,
        };
        if let Action::OpenPanel(p) = &action {
            // Open where the menu was, not at the right edge.
            if matches!(self.popup, Some(Popup::Menu) | Some(Popup::SubMenu(_))) {
                self.panel_anchor = Some(self.menu_pos);
            }
            self.popup = Some(Popup::Panel(*p));
            self.scroll = 0.0;
            if matches!(self.hover, Some(Control::PopupRow(_))) {
                self.hover = None;
                self.hover_cursor = 0;
            }
            self.needs_repaint = true;
            return;
        }
        self.handle_action(action.clone());
        let keep_open = self.popup == Some(Popup::SubDownload)
            || matches!(&action, Action::DownloadSubs | Action::PickSub(_))
            || self.popup == Some(Popup::Library)
            || matches!(self.popup, Some(Popup::Playlist) | Some(Popup::PlaylistMenu) | Some(Popup::PlaylistSort) | Some(Popup::PlaylistOptions) | Some(Popup::PlaylistProps))
            || (matches!(self.popup, Some(Popup::Panel(_)) | Some(Popup::Menu) | Some(Popup::SubMenu(_)))
                && matches!(
                    &action,
                    Action::AudioDelay(_)
                        | Action::SubDelay(_)
                        | Action::SetHwMode(_)
                        | Action::Aspect(_)
                        | Action::ToggleLoop
                        | Action::ToggleMirror
                        | Action::ToggleOnTop
                        | Action::Rotate
                        | Action::RotateBack
                        | Action::Screenshot
                        | Action::OpenSub(_)
                        | Action::BackToMenu
                        | Action::OpenPanel(_)
                        | Action::CycleScrollSeek
                        | Action::ToggleSubsAuto
                        | Action::CycleSubsLangs
                        | Action::ToggleLyricsAuto
                ));
        if !keep_open {
            self.close_popup();
        }
    }

    /// Activate a row of the playlist context menu (popup2). The playlist
    /// panel itself stays open; the menu closes on most actions, or
    /// switches to a submenu (Sort / Options) when one is picked.
    fn activate_pl_menu_row(&mut self, i: usize) {
        let Some(action) = self.pl_menu_view.as_ref().and_then(|pv| pv.model.rows.get(i)).and_then(|row| match row {
            RowKind::Item { action, .. } => Some(action.clone()),
            _ => None,
        }) else { return };
        // Submenus keep the menu surface open on the other variant.
        if let Action::PlSubMenu(which) = &action {
            self.pl_menu = Some(if *which == 0 { Popup::PlaylistSort } else { Popup::PlaylistOptions });
            self.pl_menu_scroll = 0.0;
            self.needs_repaint = true;
            return;
        }
        let is_back = matches!(action, Action::PlBack);
        self.handle_action(action);
        // Keep the menu open only when the action wants a follow-up
        // surface that is not the panel itself (PlProperties swaps
        // `popup` to PlaylistProps, so the menu closes there).
        // Playlist actions that leave `popup == Playlist` and do not
        // set `pl_menu` (PlSubMenu handled above) close the menu but
        // never close the panel.
        if self.popup != Some(Popup::Playlist) || is_back {
            self.pl_menu = None;
            self.pl_menu_view = None;
        }
        self.needs_repaint = true;
    }

    fn popup_wheel(&mut self, delta_lines: f32) {
        if self.popup == Some(Popup::Playlist) && self.pl_menu.is_none() {
            let h = self.popup_view.as_ref().map(|v| v.h).unwrap_or(0.0);
            let max = {
                let view = self.pl_dock_view_ref();
                ui::pl_dock_scroll_max(&view, h)
            };
            if max > 0.0 {
                self.pl_scroll = (self.pl_scroll - delta_lines * 84.0).clamp(0.0, max);
                self.needs_repaint = true;
                self.flush();
            }
            return;
        }
        if self.popup == Some(Popup::Home) && self.pl_menu.is_none() {
            let (w, h) = self.popup_view.as_ref().map(|v| (v.w, v.h)).unwrap_or((0.0, 0.0));
            let max = {
                let view = self.home_view_ref();
                ui::home_scroll_max(&view, w, h)
            };
            if max > 0.0 {
                self.home_scroll = (self.home_scroll - delta_lines * 84.0).clamp(0.0, max);
                self.needs_repaint = true;
                self.flush();
            }
            return;
        }
        if self.popup == Some(Popup::Playlists) && self.pl_menu.is_none() {
            let h = self.popup_view.as_ref().map(|v| v.h).unwrap_or(0.0);
            let max = {
                let view = self.pls_view_ref();
                ui::pls_scroll_max(&view, h)
            };
            if max > 0.0 {
                self.pls_scroll = (self.pls_scroll - delta_lines * 84.0).clamp(0.0, max);
                self.needs_repaint = true;
                self.flush();
            }
            return;
        }
        if self.popup == Some(Popup::Library) && self.pl_menu.is_none() {
            let rect = self.lib_surface_rect();
            let max = {
                let view = self.lib_view_ref();
                ui::lib_scroll_max(&view, rect.2, rect.3)
            };
            if max > 0.0 {
                self.lib_scroll = (self.lib_scroll - delta_lines * 84.0).clamp(0.0, max);
                self.needs_repaint = true;
                self.flush();
            }
            return;
        }
        if self.pl_menu.is_some() {
            let max = self.pl_menu_view.as_ref().map_or(0.0, |v| v.scroll_max);
            if max > 0.0 {
                self.pl_menu_scroll = (self.pl_menu_scroll - delta_lines * 42.0).clamp(0.0, max);
                self.needs_repaint = true;
                self.flush();
            }
            return;
        }
        let max = self.popup_view.as_ref().map_or(0.0, |v| v.scroll_max);
        if max <= 0.0 {
            return;
        }
        self.scroll = (self.scroll - delta_lines * 42.0).clamp(0.0, max);
        self.needs_repaint = true;
        self.flush();
    }

    // ── Painting ──────────────────────────────────────────────────────────

    /// Paint dirty strips / popup and sync their visibility.
    fn flush(&mut self) {
        // Minimized: the strips are separate top-level windows, so
        // hiding them in layout() is not enough - flush runs on
        // every tick and would show them again over the desktop.
        if unsafe { IsIconic(self.main_wnd) } != 0 {
            unsafe {
                ShowWindow(self.top_wnd, SW_HIDE);
                ShowWindow(self.bottom_wnd, SW_HIDE);
                ShowWindow(self.popup_wnd, SW_HIDE);
                ShowWindow(self.popup2_wnd, SW_HIDE);
            }
            self.needs_repaint = true;
            return;
        }
        // The idle splash and the music screen live on the main window.
        if self.needs_repaint && (self.idle || self.is_music()) {
            unsafe { InvalidateRect(self.main_wnd, std::ptr::null(), 0) };
        }
        // Both right docks (Playlists manager and the current playlist)
        // cut the video area; the playlist dock is wider.
        // Right panels are floating overlays now; video is never cut.
        let want_dock = false;
        if want_dock != self.right_dock {
            self.right_dock = want_dock;
            self.layout();
        }
        if !self.controls_visible {
            unsafe {
                if IsWindowVisible(self.top_wnd) != 0 {
                    ShowWindow(self.top_wnd, SW_HIDE);
                }
                if IsWindowVisible(self.bottom_wnd) != 0 {
                    ShowWindow(self.bottom_wnd, SW_HIDE);
                }
                if IsWindowVisible(self.popup_wnd) != 0 {
                    ShowWindow(self.popup_wnd, SW_HIDE);
                }
                if IsWindowVisible(self.popup2_wnd) != 0 {
                    ShowWindow(self.popup2_wnd, SW_HIDE);
                }
            }
            self.needs_repaint = false;
            return;
        }
        if self.needs_repaint {
            self.paint_overlay();
        }
        let want_top = true;
        let want_bottom = !self.idle;
        let want_popup = self.popup.is_some();
        let want_popup2 = self.pl_menu.is_some() || self.preview_visible;
        unsafe {
            if (IsWindowVisible(self.top_wnd) != 0) != want_top {
                ShowWindow(self.top_wnd, if want_top { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
            if (IsWindowVisible(self.bottom_wnd) != 0) != want_bottom {
                ShowWindow(self.bottom_wnd, if want_bottom { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
            if (IsWindowVisible(self.popup_wnd) != 0) != want_popup {
                ShowWindow(self.popup_wnd, if want_popup { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
            if (IsWindowVisible(self.popup2_wnd) != 0) != want_popup2 {
                ShowWindow(self.popup2_wnd, if want_popup2 { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
            // popup2 floats above the playlist panel; keep it on top of
            // popup_wnd even when both are visible.
            if want_popup && want_popup2 {
                SetWindowPos(self.popup2_wnd, (-1isize) as HWND, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
        self.needs_repaint = false;
    }

    fn paint_overlay(&mut self) {
        // Never paint at minimized geometry (~160px wide): the tiny
        // paint would stick after restore when paused, because no
        // progress repaint runs to overwrite it.
        if unsafe { IsIconic(self.main_wnd) } != 0 {
            return;
        }
        let Some(o) = self.overlay.as_ref() else { return };
        let scale = o.scale;
        unsafe {
            let mut rc = Rect::default();
            GetClientRect(self.main_wnd, &mut rc);
            let (cw, ch) = (rc.w().max(1), rc.h().max(1));
            let mut origin = Point { x: 0, y: 0 };
            ClientToScreen(self.main_wnd, &mut origin);
            let w_log = cw as f32 / scale;
            let ch_log = ch as f32 / scale;
            self.w_log = w_log;
            let bottom_y = origin.y + ch - (ui::BOTTOM_H * scale).round() as i32;

            let title = self.playlist.get(self.index).map(|i| i.name()).unwrap_or_default();
            let (pos, dur, paused, volume, muted, speed, audio_delay, sub_delay) = if self.idle {
                (0.0, 0.0, true, self.settings.volume, self.settings.muted, self.settings.speed, 0.0, 0.0)
            } else {
                let p = self.player();
                (
                    p.position(),
                    p.duration(),
                    p.paused(),
                    p.volume(),
                    p.muted(),
                    p.speed(),
                    p.audio_delay(),
                    p.sub_delay(),
                )
            };
            let has_prev = self.index > 0 && !self.idle;
            let has_next = self.index + 1 < self.playlist.len() && !self.idle;
            let maximized = IsZoomed(self.main_wnd) != 0;
            let hover_age = self.hover_since.elapsed().as_secs_f32();
            let tip_alpha = if self.tip_shown && self.hover.is_some() && self.drag.is_none() {
                ((hover_age - 0.5) / 0.12).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let tip_string = if tip_alpha > 0.0 {
                self.hover.and_then(|c| ui::tip_for(c, paused, muted, maximized, self.repeat_mode))
            } else {
                None
            };
            let osd_label = self.osd.as_ref().map(|o| o.label.clone());
            let osd_frac = self.osd.as_ref().and_then(|o| o.frac);
            let osd_volume = self.osd.as_ref().map_or(false, |o| o.volume);
            let skip_secs = self.skip.filter(|(_, t)| t.elapsed().as_secs_f32() < 1.5).map(|(s, _)| s);
            let music = self.is_music();

            self.lib_request_thumbs();
            let hwdec_current = if self.idle { String::new() } else { self.player().prop("hwdec-current") };
            let lib_rect = self.lib_surface_rect();
            let snap = Snapshot {
                idle: self.idle,
                paused,
                pos,
                duration: dur,
                volume,
                muted,
                speed,
                title: &title,
                info: &self.info,
                repeat_mode: self.repeat_mode,
                settings: &self.settings,
                scroll_seek_secs: self.settings.scroll_seek_secs,
                has_prev,
                has_next,
                hw_mode: self.player().hw_mode,
                hwdec_current: &hwdec_current,
                osd: osd_label.as_deref(),
                osd_frac,
                osd_volume,
                seek_preview: None,
                drag_frac: self.drag_frac,
                hover_seek: if self.hover == Some(Control::Seek) || self.drag == Some(Drag::Seek) {
                    self.hover_seek
                } else {
                    None
                },
                maximized,
                fullscreen: self.fullscreen,
                rotation: self.player().rotate_deg(),
                mirrored: self.mirrored,
                frame_mode: self.frame_mode,
                ar_diff: self.ar_diff,
                flipped: self.flipped,
                stereo: self.stereo,
                on_top: self.on_top,
                mini: self.mini,
                audio_delay,
                sub_delay,
                sub_status: &self.sub_status,
                sub_rows: &self.sub_rows,
                sub_key_set: !self.settings.subdl_api_key.trim().is_empty(),
                sub_langs_label: &self.settings.subs_langs,
                subs_auto: self.settings.subs_auto,
                lyrics_auto: self.settings.lyrics_auto,
                sub_notice: self.sub_notice.as_ref().map(|(label, kind, at)| {
                    (label.as_str(), *kind, (at.elapsed().as_secs_f32() % 1.0))
                }),
                popup: self.popup,
                scroll: self.scroll,
                hover: self.hover,
                pressed: self.pressed,
                tip: tip_string.as_deref(),
                tip_alpha,
                w: w_log,
                music,
                skip: skip_secs,
                playlist: &self.playlist,
                pl_index: self.index,
                pl_selected: &self.pl_selected,
                playlist_name: &self.playlist_name,
                pl_show_durations: self.pl_show_durations,
                pl_hide_missing: self.pl_hide_missing,
                pl_props: self.pl_props,
                pl_dock: if self.popup == Some(Popup::Playlist) {
                    Some(PlDockView {
                        items: &self.playlist,
                        query: &self.pl_query,
                        search_focus: self.pl_search_focus,
                        hover: self.pl_hover,
                        scroll: self.pl_scroll,
                        pl_index: self.index,
                        pl_selected: &self.pl_selected,
                        idle: self.idle,
                        show_durations: self.pl_show_durations,
                        hide_missing: self.pl_hide_missing,
                        repeat_mode: self.repeat_mode,
                        playlist_name: &self.playlist_name,
                    })
                } else {
                    None
                },
                lib: if self.popup == Some(Popup::Library) {
                    Some(LibView {
                        entries: &self.library.entries,
                        view: &self.lib_view,
                        folders: &self.library.folders,
                        tab: self.lib_tab,
                        query: &self.lib_query,
                        search_focus: self.lib_search_focus,
                        grid: self.settings.library_grid,
                        sort: self.settings.library_sort,
                        selected: self.lib_selected,
                        hover: self.lib_hover,
                        scroll: self.lib_scroll,
                        scanning: self.lib_scanning,
                        thumbs: &self.lib_thumbs,
                        current: if self.idle { None } else { self.playlist.get(self.index).map(|i| i.path.as_path()) },
                    })
                } else {
                    None
                },
                nav: if self.popup == Some(Popup::Nav) {
                    Some(NavView {
                        hover: self.nav_hover,
                        active: self.nav_active,
                        lib_count: self.library.entries.len(),
                        fav_count: self.library.entries.iter().filter(|e| e.favorite).count(),
                        cont_count: self.library.entries.iter().filter(|e| e.in_progress()).count(),
                        playlist_count: self.pls_entries.len(),
                        music_count: self.library.entries.iter().filter(|e| e.audio()).count(),
                    })
                } else {
                    None
                },
                home: if self.popup == Some(Popup::Home) {
                    Some(HomeView {
                        entries: &self.library.entries,
                        continue_idx: &self.home_continue,
                        fav_idx: &self.home_favs,
                        recent: &self.recent.items,
                        folders: &self.library.folders,
                        folder_expanded: &self.home_folder_expanded,
                        playlists: &self.pls_entries,
                        thumbs: &self.lib_thumbs,
                        hover: self.home_hover,
                        scroll: self.home_scroll,
                        playing: !self.idle,
                        center_only: self.home_center_only(),
                    })
                } else {
                    None
                },
                pls: if self.popup == Some(Popup::Playlists) {
                    Some(PlsView {
                        entries: &self.pls_entries,
                        hover: self.pls_hover,
                        scroll: self.pls_scroll,
                        current: if self.idle { None } else { self.playlist.get(self.index).map(|i| i.path.as_path()) },
                    })
                } else {
                    None
                },
            };

            let Some(overlay) = self.overlay.as_mut() else { return };
            overlay.paint_top(origin.x, origin.y, cw, ui::TOP_STRIP_H, scale, |g, _w, _h| {
                ui::draw_top(g, &snap);
            });

            let mut new_layout: Option<Layout> = None;
            if !self.idle {
                overlay.paint_bottom(origin.x, bottom_y, cw, ui::BOTTOM_H, scale, |g, _w, _h| {
                    let lay = ui::bottom_layout(g, &snap);
                    ui::draw_bottom(g, &snap, &lay);
                    new_layout = Some(lay);
                });
            }
            self.layout = new_layout;

            let mut new_view: Option<PopupView> = None;
            if self.popup == Some(Popup::Nav) {
                let (nw, nh) = (ui::NAV_W.min(w_log), ch_log);
                overlay.paint_popup(origin.x, origin.y, nw, nh, scale, |g, ww, hh| {
                    if let Some(nav) = &snap.nav {
                        ui::draw_left_panel(g, ww, hh, nav);
                    }
                });
                new_view = Some(PopupView {
                    model: PopupModel { width: 0.0, rows: Vec::new() },
                    content_h: nh,
                    scroll_max: 0.0,
                    x: 0.0,
                    y: 0.0,
                    w: nw,
                    h: nh,
                });
            } else if self.popup == Some(Popup::Home) {
                let bottom = if self.idle { 0.0 } else { ui::BOTTOM_H };
                let (hw, hh) = (w_log, (ch_log - 42.0 - bottom).max(240.0));
                let py = origin.y + (42.0 * scale).round() as i32;
                overlay.paint_popup(origin.x, py, hw, hh, scale, |g, ww, hhh| {
                    if let Some(home) = &snap.home {
                        ui::draw_home(g, ww, hhh, home);
                    }
                });
                new_view = Some(PopupView {
                    model: PopupModel { width: 0.0, rows: Vec::new() },
                    content_h: hh,
                    scroll_max: 0.0,
                    x: 0.0,
                    y: 42.0,
                    w: hw,
                    h: hh,
                });
            } else if self.popup == Some(Popup::Playlists) {
                // Floating glass overlay: inset from the edges, stops
                // above the bottom strip so seek/controls/chips stay clear.
                let bottom = if self.idle { 14.0 } else { ui::BOTTOM_H + 14.0 };
                let pw = ui::RIGHT_DOCK_W.min((w_log - 28.0).max(200.0));
                // Min height for usability, but never past the window bottom
                // (mini player: the forced 240 overflowed the controls).
                let ph = (ch_log - 56.0 - bottom).max(240.0).min((ch_log - 64.0).max(160.0));
                let px = origin.x + ((w_log - pw - 14.0) * scale).round() as i32;
                let py = origin.y + (56.0 * scale).round() as i32;
                overlay.paint_popup(px, py, pw, ph, scale, |g, ww, hh| {
                    if let Some(pls) = &snap.pls {
                        ui::draw_right_panel(g, ww, hh, pls);
                    }
                });
                new_view = Some(PopupView {
                    model: PopupModel { width: 0.0, rows: Vec::new() },
                    content_h: ph,
                    scroll_max: 0.0,
                    x: w_log - pw - 14.0,
                    y: 56.0,
                    w: pw,
                    h: ph,
                });
            } else if self.popup == Some(Popup::Playlist) {
                // Floating glass overlay (mockup right panel): inset from
                // the edges, stops above the bottom strip.
                let bottom = if self.idle { 14.0 } else { ui::BOTTOM_H + 14.0 };
                let pw = ui::PL_DOCK_W.min((w_log - 28.0).max(200.0));
                // Min height for usability, but never past the window bottom
                // (mini player: the forced 240 overflowed the controls).
                let ph = (ch_log - 56.0 - bottom).max(240.0).min((ch_log - 64.0).max(160.0));
                let px = origin.x + ((w_log - pw - 14.0) * scale).round() as i32;
                let py = origin.y + (56.0 * scale).round() as i32;
                overlay.paint_popup(px, py, pw, ph, scale, |g, ww, hh| {
                    if let Some(dock) = &snap.pl_dock {
                        ui::draw_pl_dock(g, ww, hh, dock);
                    }
                });
                // scroll_max from the snap's own view (same data as
                // pl_dock_view_ref, without borrowing `self` under overlay).
                let scroll_max = snap
                    .pl_dock
                    .as_ref()
                    .map(|v| ui::pl_dock_scroll_max(v, ph))
                    .unwrap_or(0.0);
                self.pl_scroll = self.pl_scroll.min(scroll_max);
                new_view = Some(PopupView {
                    model: PopupModel { width: 0.0, rows: Vec::new() },
                    content_h: ph,
                    scroll_max,
                    x: w_log - pw - 14.0,
                    y: 56.0,
                    w: pw,
                    h: ph,
                });
            } else if self.popup == Some(Popup::Library) {
                let rect = lib_rect;
                let px = origin.x + (rect.0 * scale).round() as i32;
                let py = origin.y + (rect.1 * scale).round() as i32;
                overlay.paint_popup(px, py, rect.2, rect.3, scale, |g, ww, hh| {
                    if let Some(lib) = &snap.lib {
                        ui::draw_library(g, ww, hh, lib);
                    }
                });
                new_view = Some(PopupView {
                    model: PopupModel { width: 0.0, rows: Vec::new() },
                    content_h: rect.3,
                    scroll_max: 0.0,
                    x: rect.0,
                    y: rect.1,
                    w: rect.2,
                    h: rect.3,
                });
            } else if let Some(popup) = self.popup {
                let model = ui::popup_model(popup, &snap);
                let full_h = model.height();
                let ww = model.width + 2.0 * ui::PAD;
                let avail = match popup {
                    Popup::Menu | Popup::SubMenu(_) => (ch_log - 16.0).max(80.0),
                    Popup::Panel(_) | Popup::SubDownload => {
                        if self.panel_anchor.is_some() {
                            (ch_log - 16.0).max(80.0)
                        } else {
                            (ch_log - ui::BOTTOM_H - 4.0 - 8.0 - 8.0).max(80.0)
                        }
                    }
                    Popup::Playlist | Popup::PlaylistProps => (ch_log - 42.0 - ui::BOTTOM_H - 16.0).max(120.0),
                    Popup::PlaylistMenu | Popup::PlaylistSort | Popup::PlaylistOptions => (ch_log - 16.0).max(120.0),
                    Popup::Library | Popup::Nav | Popup::Playlists | Popup::Home => (ch_log - 16.0).max(120.0), // handled above
                };
                let content_h = full_h.min(avail);
                let wh = content_h + 2.0 * ui::PAD;
                let x_log = match popup {
                    Popup::Menu | Popup::SubMenu(_) => self.menu_pos.0.clamp(8.0, (w_log - ww - 8.0).max(8.0)),
                    Popup::Panel(_) | Popup::SubDownload => match self.panel_anchor {
                        Some((ax, _)) => ax.clamp(8.0, (w_log - ww - 8.0).max(8.0)),
                        None => (w_log - 12.0 - ww).max(8.0),
                    },
                    Popup::Playlist | Popup::PlaylistProps => (w_log - 12.0 - ww).max(8.0),
                    Popup::PlaylistMenu | Popup::PlaylistSort | Popup::PlaylistOptions => self.pl_menu_pos.0.clamp(8.0, (w_log - ww - 8.0).max(8.0)),
                    Popup::Library | Popup::Nav | Popup::Playlists | Popup::Home => 12.0,
                };
                let y_log = match popup {
                    Popup::Menu | Popup::SubMenu(_) => self.menu_pos.1.clamp(8.0, (ch_log - wh - 8.0).max(8.0)),
                    Popup::Playlist | Popup::PlaylistProps => 42.0,
                    Popup::Panel(_) | Popup::SubDownload => match self.panel_anchor {
                        Some((_, ay)) => ay.clamp(8.0, (ch_log - wh - 8.0).max(8.0)),
                        None => (ch_log - ui::BOTTOM_H - 4.0 - wh).max(8.0),
                    },
                    Popup::PlaylistMenu | Popup::PlaylistSort | Popup::PlaylistOptions => self.pl_menu_pos.1.clamp(8.0, (ch_log - wh - 8.0).max(8.0)),
                    Popup::Library | Popup::Nav | Popup::Playlists | Popup::Home => 42.0,
                };
                let scroll = self.scroll.min((full_h - content_h).max(0.0));
                let px = origin.x + (x_log * scale).round() as i32;
                let py = origin.y + (y_log * scale).round() as i32;
                overlay.paint_popup(px, py, ww, wh, scale, |g, _w, _h| {
                    ui::draw_popup(g, &snap, &model, content_h, scroll);
                });
                new_view = Some(PopupView {
                    model,
                    content_h,
                    scroll_max: (full_h - content_h).max(0.0),
                    x: x_log,
                    y: y_log,
                    w: ww,
                    h: wh,
                });
                self.scroll = scroll;
            }
            self.popup_view = new_view;

            // Playlist context menu on the second surface, over the panel.
            // `popup` stays Playlist, so the panel is painted above and
            // this menu just floats in front of it.
            let mut new_menu_view: Option<PopupView> = None;
            if let Some(menu) = self.pl_menu {
                if self.popup == Some(Popup::Playlist) {
                    let model = ui::popup_model(menu, &snap);
                    let full_h = model.height();
                    let ww = model.width + 2.0 * ui::PAD;
                    let avail = (ch_log - 16.0).max(120.0);
                    let content_h = full_h.min(avail);
                    let wh = content_h + 2.0 * ui::PAD;
                    let x_log = self.pl_menu_pos.0.clamp(8.0, (w_log - ww - 8.0).max(8.0));
                    let y_log = self.pl_menu_pos.1.clamp(8.0, (ch_log - wh - 8.0).max(8.0));
                    let scroll = self.pl_menu_scroll.min((full_h - content_h).max(0.0));
                    let px = origin.x + (x_log * scale).round() as i32;
                    let py = origin.y + (y_log * scale).round() as i32;
                    overlay.paint_popup2(px, py, ww, wh, scale, |g, _w, _h| {
                        ui::draw_popup(g, &snap, &model, content_h, scroll);
                    });
                    new_menu_view = Some(PopupView {
                        model,
                        content_h,
                        scroll_max: (full_h - content_h).max(0.0),
                        x: x_log,
                        y: y_log,
                        w: ww,
                        h: wh,
                    });
                    self.pl_menu_scroll = scroll;
                }
            }
            self.pl_menu_view = new_menu_view;

            // Seek preview card above the seek bar (second surface,
            // only when the playlist context menu is not using it).
            let frac = self.drag_frac.or(if self.hover == Some(Control::Seek) { self.hover_seek } else { None });
            let mut preview_painted = false;
            if self.pl_menu.is_none() && self.settings.show_video_preview {
                if let (Some(f), Some(frame)) = (frac, self.preview_frame.as_ref()) {
                    let cur = self.current_path.as_ref().map(|p| p.to_string_lossy().into_owned());
                    if cur.as_deref() == Some(frame.path.as_str()) && !snap.idle && !snap.music {
                        let ww = (w_log * self.settings.preview_width_pct as f32 / 100.0).clamp(160.0, 420.0);
                        let img_h = ((ww - 16.0) * frame.h as f32 / frame.w.max(1) as f32).clamp(60.0, 320.0);
                        let wh = img_h + 42.0;
                        let cx = 16.0 + (w_log - 32.0) * f;
                        let x_log = (cx - ww / 2.0).clamp(8.0, (w_log - ww - 8.0).max(8.0));
                        let y_log = if self.settings.preview_hover_below {
                            (ch_log - ui::SEEK_FROM_BOTTOM + 12.0).min((ch_log - wh - 8.0).max(8.0))
                        } else {
                            (ch_log - ui::BOTTOM_H - wh - 6.0).max(8.0)
                        };
                        let px = origin.x + (x_log * scale).round() as i32;
                        let py = origin.y + (y_log * scale).round() as i32;
                        let (pw, ph, pixels, secs) = (frame.w, frame.h, frame.pixels.clone(), frame.secs);
                        overlay.paint_popup2(px, py, ww, wh, scale, |g, w, h| {
                            ui::draw_seek_preview(g, w, h, pw, ph, &pixels, secs);
                        });
                        preview_painted = true;
                    }
                }
            }
            self.preview_visible = preview_painted;
            if self.pl_menu.is_none() && !preview_painted {
                unsafe { ShowWindow(self.popup2_wnd, SW_HIDE) };
            }
        }
    }

    fn apply_debug(&mut self, d: &str) {
        match d {
            "menu" => self.toggle_popup(Popup::Menu),
            "nav" => self.toggle_popup(Popup::Nav),
            "home" => {
                self.open_home();
                if let Some(v) = self.home_folder_expanded.first_mut() {
                    *v = true;
                }
            }
            "playlists" => {
                self.open_playlists();
                if let Some(e) = self.pls_entries.first_mut() {
                    e.expanded = true;
                }
            }
            "speed" => self.toggle_popup(Popup::Panel(Panel::Speed)),
            "decoder" => self.toggle_popup(Popup::Panel(Panel::Decoder)),
            "audio" => self.toggle_popup(Popup::Panel(Panel::Audio)),
            "subtitles" => self.toggle_popup(Popup::Panel(Panel::Subtitles)),
            "subdownload" => self.start_sub_search(false, true),
            "chapters" => self.toggle_popup(Popup::Panel(Panel::Chapters)),
            "settings" => self.toggle_popup(Popup::Panel(Panel::Settings)),
            "osd" => self.volume_osd(),
            "mute-osd" => {
                self.player().set_mute(true);
                self.volume_osd();
            }
            "toast" => self.toast("Hardware decoding: D3D11VA".into()),
            "hover-play" => {
                self.hover = Some(Control::Play);
                self.hover_since = Instant::now();
                self.tip_shown = false;
                self.last_mouse_move = Instant::now();
            }
            "tip-play" => {
                self.hover = Some(Control::Play);
                self.hover_since = Instant::now() - std::time::Duration::from_millis(900);
                self.tip_shown = true;
                self.last_mouse_move = Instant::now();
            }
            "tip-rotate" => {
                self.hover = Some(Control::Rotate);
                self.hover_since = Instant::now() - std::time::Duration::from_millis(900);
                self.tip_shown = true;
                self.last_mouse_move = Instant::now();
            }
            "tip-mute" => {
                self.hover = Some(Control::Mute);
                self.hover_since = Instant::now() - std::time::Duration::from_millis(900);
                self.tip_shown = true;
                self.last_mouse_move = Instant::now();
            }
            "hover-close" => {
                self.hover = Some(Control::WinClose);
                self.hover_since = Instant::now();
                self.tip_shown = false;
                self.last_mouse_move = Instant::now();
            }
            "hover-seek" => {
                self.hover = Some(Control::Seek);
                self.hover_seek = Some(0.55);
                self.hover_since = Instant::now();
                self.tip_shown = false;
                self.last_mouse_move = Instant::now();
            }
            "skip" => {
                self.skip = Some((5.0, Instant::now()));
                self.hover = None;
                self.last_mouse_move = Instant::now();
            }
            "playlist" => {
                self.toggle_playlist();
                self.last_mouse_move = Instant::now();
            }
            "library" => {
                if self.popup != Some(Popup::Library) {
                    self.toggle_library();
                }
            }
            "library-list" => {
                self.settings.library_grid = false;
                if self.popup != Some(Popup::Library) {
                    self.toggle_library();
                }
                self.lib_refresh_view();
            }
            "library-fav" => {
                self.lib_tab = 1;
                if self.popup != Some(Popup::Library) {
                    self.toggle_library();
                }
                self.lib_refresh_view();
            }
            "library-continue" => {
                self.lib_tab = 2;
                if self.popup != Some(Popup::Library) {
                    self.toggle_library();
                }
                self.lib_refresh_view();
            }
            "music" => {
                self.lib_tab = 3;
                self.nav_active = NavItem::Music;
                if self.popup != Some(Popup::Library) {
                    self.toggle_library();
                }
                self.lib_refresh_view();
            }
            "hover-menu" => {
                self.hover = Some(Control::Menu);
                self.hover_since = Instant::now();
                self.tip_shown = false;
                self.last_mouse_move = Instant::now();
            }
            _ => {}
        }
        self.needs_repaint = true;
    }

    fn st_log(&mut self, line: String) {
        use std::io::Write;
        if let Some(f) = self.stats_log.as_mut() {
            let _ = writeln!(f, "{line}");
            let _ = f.flush();
        }
    }

    fn st_click_popup_row(&mut self, pred: impl Fn(&str, &str) -> bool) {
        let Some(pv) = self.popup_view.as_ref() else {
            self.st_log("ST click FAIL: no popup".into());
            return;
        };
        let mut y = ui::PAD + 8.0;
        let mut target = None;
        for row in &pv.model.rows {
            let h = row.height();
            if let RowKind::Item { text, right, .. } = row {
                if pred(text, right) {
                    target = Some(y + h / 2.0);
                    break;
                }
            }
            y += h;
        }
        match target {
            Some(ly) => {
                let lx = ui::PAD + 20.0;
                self.popup_lbutton_down(lx, ly);
                self.popup_lbutton_up(lx, ly);
            }
            None => self.st_log("ST click FAIL: row not found".into()),
        }
    }

    fn selftest_tick(&mut self) {
        if !self.selftest || self.idle || self.load_time.elapsed().as_millis() < 1600 || self.tick_count % 3 != 0 {
            return;
        }
        let step = self.selftest_step;
        self.selftest_step += 1;
        let dur = self.player().duration();
        match step {
            0 => {
                let hw = self.player().prop("hwdec-current");
                self.st_log(format!("ST0 info dur={dur:.2} hwdec={hw} tracks={}", self.info.tracks.len()));
                let lay = self.layout.clone();
                if let Some(lay) = lay {
                    let lx = lay.k0 + lay.kw * 0.5;
                    self.strip_lbutton_down(2, lx, lay.seek_y);
                    self.strip_lbutton_up(2, lx, lay.seek_y);
                } else {
                    self.st_log("ST0 FAIL no layout".into());
                }
            }
            1 => {
                let pos = self.player().position();
                let ok = pos > dur * 0.4 && pos < dur * 0.65;
                self.st_log(format!("ST1 seek50 pos={pos:.2} dur={dur:.2} {}", if ok { "PASS" } else { "FAIL" }));
            }
            2 => {
                self.st_log(format!("ST2 paused_before={}", self.player().paused()));
                if let Some(lay) = self.layout.clone() {
                    self.strip_lbutton_down(2, lay.row.play, lay.row_y);
                    self.strip_lbutton_up(2, lay.row.play, lay.row_y);
                }
            }
            3 => {
                let p = self.player().paused();
                self.st_log(format!("ST3 play_toggles_pause paused={p} {}", if p { "PASS" } else { "FAIL" }));
            }
            4 => {
                if let Some(lay) = self.layout.clone() {
                    self.strip_lbutton_down(2, lay.row.play, lay.row_y);
                    self.strip_lbutton_up(2, lay.row.play, lay.row_y);
                }
            }
            5 => {
                let p = self.player().paused();
                self.st_log(format!("ST5 play_resumes paused={p} {}", if !p { "PASS" } else { "FAIL" }));
            }
            6 => {
                self.st_muted0 = self.player().muted();
                if let Some(lay) = self.layout.clone() {
                    self.strip_lbutton_down(2, lay.row.mute, lay.row_y);
                    self.strip_lbutton_up(2, lay.row.mute, lay.row_y);
                }
            }
            7 => {
                let m = self.player().muted();
                self.st_log(format!("ST7 mute muted={m} {}", if m != self.st_muted0 { "PASS" } else { "FAIL" }));
                if let Some(lay) = self.layout.clone() {
                    self.strip_lbutton_down(2, lay.row.mute, lay.row_y);
                    self.strip_lbutton_up(2, lay.row.mute, lay.row_y);
                }
            }
            8 => {
                let m = self.player().muted();
                self.st_log(format!("ST8 unmute muted={m} {}", if m == self.st_muted0 { "PASS" } else { "FAIL" }));
                if let Some(lay) = self.layout.clone() {
                    if let Some(vx) = lay.row.vol_x {
                        let lx = vx + 4.0 + (ui::VOL_W - 8.0) * 0.75;
                        self.strip_lbutton_down(2, lx, lay.row_y);
                        self.strip_lbutton_up(2, lx, lay.row_y);
                    }
                }
            }
            9 => {
                let v = self.player().volume();
                let ok = (v - 97.5).abs() <= 1.5;
                self.st_log(format!("ST9 volume75 vol={v} {}", if ok { "PASS" } else { "FAIL" }));
            }
            10 => {
                self.st_log(format!("ST10 key_seek pos_before={:.2}", self.player().position()));
                self.handle_key(0x27, false, false);
            }
            11 => {
                let pos = self.player().position();
                let ok = pos > 3.0;
                self.st_log(format!("ST11 key_right pos={pos:.2} {}", if ok { "PASS" } else { "FAIL" }));
                self.handle_key(0x4D, false, false);
            }
            12 => {
                let m = self.player().muted();
                self.st_log(format!("ST12 key_m muted={m} {}", if m { "PASS" } else { "FAIL" }));
                self.handle_key(0x4D, false, false);
            }
            13 => {
                if let Some(lay) = self.layout.clone() {
                    if let Some(rx) = lay.row.rotate {
                        self.strip_lbutton_down(2, rx, lay.row_y);
                        self.strip_lbutton_up(2, rx, lay.row_y);
                    }
                }
            }
            14 => {
                let r = self.player().rotate_deg();
                self.st_log(format!("ST14 rotate90 rot={r} {}", if r == 90 { "PASS" } else { "FAIL" }));
                if let Some(lay) = self.layout.clone() {
                    if let Some(rx) = lay.row.rotate {
                        for _ in 0..3 {
                            self.strip_lbutton_down(2, rx, lay.row_y);
                            self.strip_lbutton_up(2, rx, lay.row_y);
                        }
                    }
                }
            }
            15 => {
                let r = self.player().rotate_deg();
                self.st_log(format!("ST15 rotate360 rot={r} {}", if r == 0 { "PASS" } else { "FAIL" }));
                if let Some(lay) = self.layout.clone() {
                    if let Some(mx) = lay.row.mirror {
                        self.strip_lbutton_down(2, mx, lay.row_y);
                        self.strip_lbutton_up(2, mx, lay.row_y);
                    }
                }
            }
            16 => {
                let m = self.mirrored;
                self.st_log(format!("ST16 mirror_on mirrored={m} {}", if m { "PASS" } else { "FAIL" }));
                if let Some(lay) = self.layout.clone() {
                    if let Some(mx) = lay.row.mirror {
                        self.strip_lbutton_down(2, mx, lay.row_y);
                        self.strip_lbutton_up(2, mx, lay.row_y);
                    }
                }
            }
            17 => {
                let m = self.mirrored;
                self.st_log(format!("ST17 mirror_off mirrored={m} {}", if !m { "PASS" } else { "FAIL" }));
                if let Some(lay) = self.layout.clone() {
                    self.strip_lbutton_down(2, lay.row.repeat, lay.row_y);
                    self.strip_lbutton_up(2, lay.row.repeat, lay.row_y);
                }
            }
            18 => {
                let l = self.repeat_mode;
                self.st_log(format!("ST18 repeat_mode mode={l} {}", if l == 1 { "PASS" } else { "FAIL" }));
                self.strip_lbutton_down(1, ui::MENU_X, ui::MENU_Y);
                self.strip_lbutton_up(1, ui::MENU_X, ui::MENU_Y);
            }
            19 => {
                let ok = self.popup == Some(Popup::Nav) && self.popup_view.is_some();
                self.st_log(format!("ST19 nav_open={ok} {}", if ok { "PASS" } else { "FAIL" }));
                self.menu_pos = (8.0, 42.0);
                self.popup = Some(Popup::Menu);
                self.handle_action(Action::OpenSub(0));
                self.flush();
                self.st_click_popup_row(|text, right| (text == "Play" || text == "Pause") && right == "Space");
            }
            20 => {
                let p = self.player().paused();
                let closed = self.popup.is_none();
                let ok = p && closed;
                self.st_log(format!("ST20 menu_playpause paused={p} closed={closed} {}", if ok { "PASS" } else { "FAIL" }));
                if let Some(lay) = self.layout.clone() {
                    self.strip_lbutton_down(2, lay.row.speed, lay.row_y);
                    self.strip_lbutton_up(2, lay.row.speed, lay.row_y);
                }
            }
            21 => {
                let ok = self.popup == Some(Popup::Panel(Panel::Speed));
                self.st_log(format!("ST21 speed_panel={ok} {}", if ok { "PASS" } else { "FAIL" }));
                self.st_click_popup_row(|text, _| text.starts_with("1.5"));
            }
            22 => {
                let s = self.player().speed();
                let ok = (s - 1.5).abs() < 0.01;
                self.st_log(format!("ST22 speed15 speed={s:.2} {}", if ok { "PASS" } else { "FAIL" }));
                if let Some(lay) = self.layout.clone() {
                    if let Some(cx) = lay.row.captions {
                        self.strip_lbutton_down(2, cx, lay.row_y);
                        self.strip_lbutton_up(2, cx, lay.row_y);
                    }
                }
            }
            23 => {
                let ok = self.popup == Some(Popup::Panel(Panel::Subtitles));
                self.st_log(format!("ST23 subtitles_panel={ok} {}", if ok { "PASS" } else { "FAIL" }));
                self.handle_key(0x1B, false, false);
            }
            24 => {
                let ok = self.popup.is_none();
                self.st_log(format!("ST24 esc_closes={ok} {}", if ok { "PASS" } else { "FAIL" }));
                if let Some(lay) = self.layout.clone() {
                    self.strip_lbutton_down(2, lay.row.fullscreen, lay.row_y);
                    self.strip_lbutton_up(2, lay.row.fullscreen, lay.row_y);
                }
            }
            25 => {
                let ok = self.fullscreen;
                self.st_log(format!("ST25 fullscreen_on={ok} {}", if ok { "PASS" } else { "FAIL" }));
                if let Some(lay) = self.layout.clone() {
                    self.strip_lbutton_down(2, lay.row.fullscreen, lay.row_y);
                    self.strip_lbutton_up(2, lay.row.fullscreen, lay.row_y);
                }
            }
            26 => {
                let ok = !self.fullscreen;
                self.st_log(format!("ST26 fullscreen_off={ok} {}", if ok { "PASS" } else { "FAIL" }));
                self.handle_key(0x35, false, false);
            }
            27 => {
                let pos = self.player().position();
                let ok = pos > dur * 0.4;
                self.st_log(format!("ST27 key_5 pos={pos:.2} dur={dur:.2} {}", if ok { "PASS" } else { "FAIL" }));
                let hw = self.player().prop("hwdec-current");
                let drop = self.player().prop("frame-drop-count");
                self.st_log(format!("ST28 hwdec={hw} drop={drop} {}", if hw == "d3d11va" { "PASS" } else { "FAIL" }));
            }
            28 => {
                self.handle_key(0x37, true, false);
                let ok = self.popup == Some(Popup::Playlist) && self.playlist.len() > 1;
                self.st_log(format!("ST29 playlist_open={} items={} {}", self.popup == Some(Popup::Playlist), self.playlist.len(), if ok { "PASS" } else { "FAIL" }));
            }
            29 => {
                let first = self.playlist[0].name();
                self.select_only(0);
                self.handle_action(Action::PlMove(1));
                let ok = self.playlist[1].name() == first;
                self.st_log(format!("ST30 pl_move_down {}", if ok { "PASS" } else { "FAIL" }));
                self.handle_action(Action::PlMove(-1));
            }
            30 => {
                let cur = self.playlist[self.index].name();
                let len = self.playlist.len();
                self.handle_action(Action::PlShuffle);
                let ok = self.playlist.len() == len && self.playlist[self.index].name() == cur;
                self.st_log(format!("ST31 pl_shuffle_keeps_current {}", if ok { "PASS" } else { "FAIL" }));
            }
            31 => {
                self.handle_action(Action::PlSort(0));
                let names: Vec<String> = self.playlist.iter().map(|i| i.name().to_ascii_lowercase()).collect();
                let mut sorted = names.clone();
                sorted.sort();
                let ok = names == sorted && self.popup == Some(Popup::Playlist);
                self.st_log(format!("ST32 pl_sort_name {}", if ok { "PASS" } else { "FAIL" }));
            }
            32 => {
                let len = self.playlist.len();
                let victim = if self.index == 0 { 1 } else { 0 };
                self.select_only(victim);
                self.handle_action(Action::PlRemove);
                let ok = self.playlist.len() == len - 1;
                self.st_log(format!("ST33 pl_remove len={} {}", self.playlist.len(), if ok { "PASS" } else { "FAIL" }));
            }
            33 => {
                self.handle_action(Action::PlSelectAll);
                let ok = self.pl_selected.iter().all(|s| *s);
                self.st_log(format!("ST34 pl_select_all {}", if ok { "PASS" } else { "FAIL" }));
                if let Some(lay) = self.layout.clone() {
                    // Wheel seek applies async while paused; checked
                    // at the start of the next step (ST35).
                    self.st_wheel_pos = self.player().position();
                    self.strip_wheel(2, lay.seek_l + 20.0, lay.seek_y, 1.0);
                    let vol0 = self.player().volume();
                    self.strip_wheel(2, lay.row.mute, lay.row_y, 1.0);
                    let vol1 = self.player().volume();
                    let ok = (vol1 - vol0 - 5.0).abs() < 0.6 || vol0 >= 125.0;
                    self.st_log(format!("ST36 scroll_volume vol {vol0:.0}->{vol1:.0} {}", if ok { "PASS" } else { "FAIL" }));
                }
            }
            34 => {
                let pos1 = self.player().position();
                let ok = (pos1 - self.st_wheel_pos - self.settings.scroll_seek_secs).abs() < 2.0;
                self.st_log(format!("ST35 scroll_seek pos {:.1}->{pos1:.1} {}", self.st_wheel_pos, if ok { "PASS" } else { "FAIL" }));
                // Library: swap in synthetic entries from the playlist,
                // restore the real library at the end.
                self.st_lib_folders = self.library.folders.clone();
                self.st_lib_entries = self.library.entries.clone();
                let resume = if dur > 90.0 { dur * 0.5 } else { 10.0 };
                let mut seen: Vec<PathBuf> = Vec::new();
                self.library.entries = self
                    .playlist
                    .iter()
                    .filter(|item| {
                        if seen.contains(&item.path) {
                            false
                        } else {
                            seen.push(item.path.clone());
                            true
                        }
                    })
                    .enumerate()
                    .map(|(i, item)| library::Entry {
                        path: item.path.clone(),
                        size: 0,
                        mtime: 0,
                        duration_ms: if dur > 0.0 { Some((dur * 1000.0) as u64) } else { None },
                        favorite: false,
                        resume_secs: if i == 0 { resume } else { 0.0 },
                        last_played: if i == 0 { library::now_secs() } else { 0 },
                        play_count: 0,
                    })
                    .collect();
                self.library.folders = self.library.entries.first().and_then(|e| e.path.parent().map(|p| p.to_path_buf())).into_iter().collect();
                self.lib_tab = 0;
                self.lib_query.clear();
                self.settings.library_sort = 0;
                self.settings.library_grid = true;
                self.lib_refresh_view();
                self.handle_key(0x4C, true, false); // Ctrl+L
                let ok = self.popup == Some(Popup::Library) && self.lib_view.len() == self.library.entries.len() && !self.lib_view.is_empty();
                self.st_log(format!("ST37 lib_open view={} {}", self.lib_view.len(), if ok { "PASS" } else { "FAIL" }));
            }
            35 => {
                self.lib_search_focus = true;
                let q: String = self.library.entries.first().map(|e| e.title().chars().take(3).collect::<String>().to_lowercase()).unwrap_or_default();
                for c in q.chars() {
                    self.handle_char(c);
                }
                let ok = !self.lib_view.is_empty()
                    && self.lib_view.iter().all(|&i| self.library.entries[i].name().to_lowercase().contains(&q));
                self.st_log(format!("ST38 lib_search q={q} view={} {}", self.lib_view.len(), if ok { "PASS" } else { "FAIL" }));
                self.handle_key(VK_ESCAPE, false, false); // clears query
            }
            36 => {
                self.lib_search_focus = false;
                self.lib_selected = Some(0);
                self.handle_key(0x46, false, false); // F = favorite
                self.lib_handle_hit(LibHit::Tab(1));
                let ok = self.lib_view.len() == 1 && self.library.entries[self.lib_view[0]].favorite;
                self.st_log(format!("ST39 lib_favorite {}", if ok { "PASS" } else { "FAIL" }));
                self.lib_handle_hit(LibHit::Tab(0));
            }
            37 => {
                let before = self.settings.library_grid;
                self.handle_key(0x47, false, false); // G = grid/list
                let flipped = self.settings.library_grid != before;
                self.handle_key(0x47, false, false);
                let ok = flipped && self.settings.library_grid == before;
                self.st_log(format!("ST40 lib_grid_toggle {}", if ok { "PASS" } else { "FAIL" }));
            }
            38 => {
                let pos = self.lib_view.iter().position(|&i| self.library.entries[i].resume_secs > 0.0).unwrap_or(0);
                let view_len = self.lib_view.len();
                self.lib_play(pos);
                let ok = self.popup.is_none() && self.playlist.len() == view_len && self.index == pos;
                self.st_log(format!("ST41 lib_play_upnext len={} idx={} {}", self.playlist.len(), self.index, if ok { "PASS" } else { "FAIL" }));
            }
            39 => {}
            40 => {
                let pos = self.player().position();
                let resume = self.library.entries.iter().map(|e| e.resume_secs).fold(0.0f64, f64::max);
                let ok = resume <= 0.0 || (pos - resume).abs() < 8.0;
                self.st_log(format!("ST42 lib_resume pos={pos:.1} resume={resume:.1} {}", if ok { "PASS" } else { "FAIL" }));
                self.activate_control(Control::Menu);
                let nav_open = self.popup == Some(Popup::Nav);
                let hit = ui::nav_hit(ui::NAV_W, 800.0, 100.0, 96.0 + 4.0 * 48.0 + 22.0);
                self.nav_activate(NavItem::Favorites);
                let ok = nav_open && hit == Some(NavItem::Favorites) && self.popup == Some(Popup::Library) && self.lib_tab == 1;
                self.st_log(format!("ST43 nav_drawer {}", if ok { "PASS" } else { "FAIL" }));
                self.close_popup();
                self.nav_activate(NavItem::Playlists);
                let docked = self.popup == Some(Popup::Playlists) && !self.right_dock;
                if !self.pls_entries.is_empty() {
                    self.pls_activate(PlsHit::Toggle(0));
                }
                let expanded = self.pls_entries.first().map(|e| e.expanded).unwrap_or(true);
                self.pls_activate(PlsHit::Close);
                self.flush();
                let ok = docked && expanded && self.popup.is_none() && !self.right_dock;
                self.st_log(format!("ST44 playlists_dock entries={} {}", self.pls_entries.len(), if ok { "PASS" } else { "FAIL" }));
                let saved_playlist = self.playlist.clone();
                let saved_index = self.index;
                if let Some(first) = saved_playlist.first().cloned() {
                    self.playlist = vec![first.clone(), first.clone(), first];
                    self.repeat_mode = 1;
                    self.index = 2;
                    self.eof_armed = true;
                    self.advance_eof();
                    let wrapped = self.index == 0 && !self.eof_armed;
                    self.repeat_mode = 3;
                    self.eof_armed = true;
                    self.advance_eof();
                    let shuffled = self.index != 0;
                    let ok = wrapped && shuffled;
                    self.st_log(format!("ST45 repeat_shuffle wrapped={wrapped} shuffled={shuffled} {}", if ok { "PASS" } else { "FAIL" }));
                }
                self.repeat_mode = 0;
                self.open_home();
                let home_open = self.popup == Some(Popup::Home);
                let recent_ok = !self.recent.items.is_empty();
                let hit = {
                    let view = self.home_view_ref();
                    ui::home_hit(&view, 1280.0, 720.0, 640.0, 662.0)
                };
                self.home_activate(HomeHit::Close);
                let ok = home_open && recent_ok && hit == Some(HomeHit::AddFolder) && self.popup.is_none();
                self.st_log(format!("ST46 home recent={} {}", self.recent.items.len(), if ok { "PASS" } else { "FAIL" }));
                self.info = self.player().media_info();
                self.show_controls();
                self.needs_repaint = true;
                self.flush();
                let chips = self.layout.as_ref().map(|l| l.chips.len()).unwrap_or(0);
                self.activate_control(Control::DecoderChip);
                let panel = self.popup == Some(Popup::Panel(Panel::Decoder));
                self.close_popup();
                let hw = self.player().prop("hwdec-current");
                let ok = chips >= 2 && panel;
                self.st_log(format!("ST47 info_chips chips={chips} hwdec={hw} {}", if ok { "PASS" } else { "FAIL" }));
                let mut before = Rect::default();
                unsafe { GetWindowRect(self.main_wnd, &mut before) };
                self.toggle_mini();
                let mut mini_rc = Rect::default();
                unsafe { GetWindowRect(self.main_wnd, &mut mini_rc) };
                let mini_ok = self.mini && self.on_top && mini_rc.w() < before.w() && mini_rc.h() < before.h();
                self.toggle_mini();
                let mut after = Rect::default();
                unsafe { GetWindowRect(self.main_wnd, &mut after) };
                let ok = mini_ok && !self.mini && after.w() == before.w() && after.h() == before.h();
                self.st_log(format!("ST48 mini {}x{}->{}x{}->{}x{} {}", before.w(), before.h(), mini_rc.w(), mini_rc.h(), after.w(), after.h(), if ok { "PASS" } else { "FAIL" }));
                self.playlist = saved_playlist;
                self.index = saved_index;
                self.library.folders = std::mem::take(&mut self.st_lib_folders);
                self.library.entries = std::mem::take(&mut self.st_lib_entries);
                self.library.save();
                self.lib_refresh_view();
                self.st_log("ST_DONE".into());
                unsafe { PostQuitMessage(0) };
            }
            _ => unsafe { PostQuitMessage(0) },
        }
    }

    fn do_capture(&mut self, path: &str) {
        unsafe {
            let mut rc = Rect::default();
            GetWindowRect(self.main_wnd, &mut rc);
            let w = (rc.right - rc.left).max(1);
            let h = (rc.bottom - rc.top).max(1);
            let screen = GetDC(std::ptr::null_mut());
            let mem = CreateCompatibleDC(screen);
            let bmi = BitmapInfo {
                bmi_header: BitmapInfoHeader {
                    bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                    bi_width: w,
                    bi_height: -h,
                    bi_planes: 1,
                    bi_bit_count: 32,
                    bi_compression: 0,
                    bi_size_image: 0,
                    bi_x_pels_per_meter: 0,
                    bi_y_pels_per_meter: 0,
                    bi_clr_used: 0,
                    bi_clr_important: 0,
                },
                bmi_colors: [0],
            };
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let bmp = CreateDIBSection(mem, &bmi, 0, &mut bits, std::ptr::null_mut(), 0);
            if bmp.is_null() || bits.is_null() {
                DeleteDC(mem);
                ReleaseDC(std::ptr::null_mut(), screen);
                return;
            }
            let old = SelectObject(mem, bmp);
            BitBlt(mem, 0, 0, w, h, screen, rc.left, rc.top, 0x00CC_0020 | 0x4000_0000);
            let mut out: Vec<u8> = Vec::with_capacity(54 + (w * h * 4) as usize);
            out.extend_from_slice(b"BM");
            out.extend_from_slice(&((54 + w * h * 4) as u32).to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&54u32.to_le_bytes());
            out.extend_from_slice(&40u32.to_le_bytes());
            out.extend_from_slice(&w.to_le_bytes());
            out.extend_from_slice(&(-h).to_le_bytes());
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&32u16.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&(w * h * 4).to_le_bytes());
            out.extend_from_slice(&[0u8; 16]);
            let slice = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
            out.extend_from_slice(slice);
            let _ = std::fs::write(path, out);
            SelectObject(mem, old);
            DeleteObject(bmp);
            DeleteDC(mem);
            ReleaseDC(std::ptr::null_mut(), screen);
        }
    }

    fn paint_idle(&self) {
        let Some(overlay) = self.overlay.as_ref() else { return };
        let scale = overlay.scale;
        unsafe {
            let mut rc = Rect::default();
            GetClientRect(self.main_wnd, &mut rc);
            let (cw, ch) = (rc.w().max(1), rc.h().max(1));
            let hdc = GetDC(self.main_wnd);
            overlay.paint_dc(hdc, cw, ch, scale, |g, w, h| ui::draw_idle(g, w, h));
            ReleaseDC(self.main_wnd, hdc);
        }
    }

    /// Title, subtitle and technical line for the music now-playing screen.
    fn music_texts(&self, path: &std::path::Path) -> (String, String, String) {
        let stem = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let fname = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let title = if !self.info.title.is_empty() && self.info.title != fname {
            self.info.title.clone()
        } else {
            stem
        };
        let folder = path.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut sub: Vec<String> = Vec::new();
        if !self.info.artist.is_empty() {
            sub.push(self.info.artist.clone());
        }
        if !self.info.album.is_empty() {
            sub.push(self.info.album.clone());
        }
        if sub.is_empty() && !folder.is_empty() {
            sub.push(folder);
        }
        let mut meta: Vec<String> = Vec::new();
        let ext = library::ext_of(path).to_ascii_uppercase();
        if !ext.is_empty() {
            meta.push(ext);
        }
        let mut kbps = self.info.audio_bitrate / 1000;
        if kbps <= 0 {
            // mpv reports no bitrate until it has decoded a while; estimate
            // from the file size and duration so the screen is complete.
            let dur = if self.info.duration > 0.0 { self.info.duration } else { self.player().duration() };
            let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
            if dur > 0.0 && size > 0 {
                kbps = ((size as f64 * 8.0) / dur / 1000.0).round() as i64;
            }
        }
        if kbps > 0 {
            meta.push(format!("{kbps} kbps"));
        }
        if self.info.audio_channels > 0 {
            meta.push(format!("{} ch", self.info.audio_channels));
        }
        let dur = if self.info.duration > 0.0 { self.info.duration } else { self.player().duration() };
        if dur > 0.0 {
            meta.push(ui::fmt_time(dur));
        }
        (title, sub.join("  \u{b7}  "), meta.join("  \u{b7}  "))
    }

    /// Album-art now-playing screen for audio-only playback.
    fn paint_music(&mut self) {
        if self.overlay.is_none() {
            return;
        }
        let Some(path) = self.current_path.clone() else { return };
        let ckey = self.music_cover_key_cached(&path);
        let Some(overlay) = self.overlay.as_ref() else { return };
        let scale = overlay.scale;
        let (title, sub, meta) = self.music_texts(&path);
        let cover = ckey
            .and_then(|k| self.lib_thumbs.get(&k).map(|o| (k, o)))
            .and_then(|(k, o)| o.as_ref().map(|(pw, ph, px)| (k, *pw, *ph, px.as_slice())));
        let lyrics = self
            .lyrics
            .as_ref()
            .filter(|(p, _)| p == &path)
            .map(|(_, l)| (l.lines.as_slice(), self.lyrics_active, l.synced));
        let mv = ui::MusicView { title: &title, sub: &sub, meta: &meta, cover, lyrics };
        unsafe {
            let mut rc = Rect::default();
            GetClientRect(self.main_wnd, &mut rc);
            let (cw, ch) = (rc.w().max(1), rc.h().max(1));
            let hdc = GetDC(self.main_wnd);
            overlay.paint_dc(hdc, cw, ch, scale, |g, w, h| ui::draw_music(g, w, h, &mv));
            ReleaseDC(self.main_wnd, hdc);
        }
    }

    // ── 100 ms timer ──────────────────────────────────────────────────────

    /// Lazily create the hidden preview host window and the preview worker.
    /// Returns true when a request sender is ready.
    fn preview_spawn_worker(&mut self) -> bool {
        if self.preview_wnd.is_null() {
            let class = wide("STATIC");
            let title = wide("");
            self.preview_wnd = unsafe {
                CreateWindowExW(0, class.as_ptr(), title.as_ptr(), WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS, -400, -400, 320, 180, self.main_wnd, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut())
            };
            if self.preview_wnd.is_null() {
                return false;
            }
        }
        // A previous worker may have exited on its 30 s idle timeout;
        // join it so its thread handle is not leaked.
        if let Some(join) = self.preview_join.take() {
            let _ = join.join();
        }
        let libmpv = settings::find_libmpv(&self.settings);
        let (tx, rx, join) = preview::spawn(libmpv, self.preview_wnd as isize);
        self.preview_tx = Some(tx);
        self.preview_rx = Some(rx);
        self.preview_join = Some(join);
        true
    }

    /// Seek preview: poll worker frames, request the hovered frame
    /// (debounced, video only). Worker + hidden window spawn lazily
    /// on first hover so idle cost stays zero; the worker tears its
    /// libmpv down after 30 s without requests and is respawned here.
    fn preview_poll(&mut self) {
        if let Some(rx) = &self.preview_rx {
            let mut got = false;
            while let Ok(frame) = rx.try_recv() {
                self.preview_frame = Some(frame);
                got = true;
            }
            if got {
                self.needs_repaint = true;
            }
        }
        let frac = self.drag_frac.or(if self.hover == Some(Control::Seek) { self.hover_seek } else { None });
        let Some(f) = frac else { return };
        if !self.settings.show_video_preview {
            return;
        }
        if self.idle || self.is_music() || self.info.duration <= 0.0 {
            return;
        }
        let Some(path) = self.current_path.clone() else { return };
        let secs = f as f64 * self.info.duration;
        let fresh = self.preview_frame.as_ref().map(|fr| fr.path == path.to_string_lossy() && (fr.secs - secs).abs() < 1.0).unwrap_or(false);
        if fresh || (secs - self.preview_req_secs).abs() < 0.5 {
            return;
        }
        if self.preview_req_at.elapsed().as_millis() < 120 {
            return;
        }
        if self.preview_tx.is_none() && !self.preview_spawn_worker() {
            return;
        }
        let req_path = path.to_string_lossy().into_owned();
        let sent = match &self.preview_tx {
            Some(tx) => tx.send(preview::PreviewReq { path: req_path.clone(), secs }).is_ok(),
            None => false,
        };
        if !sent {
            // The worker exited after its idle timeout: drop the stale
            // channel and start a fresh worker + mpv for this hover.
            self.preview_tx = None;
            self.preview_rx = None;
            if self.preview_spawn_worker() {
                if let Some(tx) = &self.preview_tx {
                    let _ = tx.send(preview::PreviewReq { path: req_path, secs });
                }
            }
        }
        self.preview_req_at = Instant::now();
        self.preview_req_secs = secs;
    }

    fn tick(&mut self) {
        self.tick_count += 1;
        self.smtc_sync();
        self.preview_poll();
        self.lib_poll();
        self.poll_subs();
        self.maybe_auto_subs();
        self.poll_lyrics();
        self.maybe_auto_lyrics();
        self.update_lyrics_active();
        self.music_request_cover();
        if self.tick_count % 50 == 0 && !self.idle && !self.player().paused() {
            self.save_resume();
        }
        // mpv events
        let events = self.player().poll_events();
        for ev in events {
            match ev {
                Event::Shutdown => unsafe { PostQuitMessage(0) },
                Event::FileLoaded => {
                    self.eof_armed = true;
                    self.eof_rewind_pending = false;
                    if let Some(sub) = self.pending_subtitle.take() {
                        self.player().cmd(&["sub-add", &sub.to_string_lossy(), "select"]);
                    }
                    let dur = self.player().duration();
                    if dur > 0.0 {
                        if let Some(item) = self.playlist.get_mut(self.index) {
                            item.duration_ms = Some((dur * 1000.0) as u64);
                        }
                        if let Some(path) = self.current_path.clone() {
                            let mut changed = false;
                            if let Some(e) = self.library.entry_mut(&path) {
                                let ms = (dur * 1000.0) as u64;
                                if e.duration_ms != Some(ms) {
                                    e.duration_ms = Some(ms);
                                    changed = true;
                                }
                            }
                            if changed {
                                self.library.save();
                            }
                        }
                    }
                    if let Some(resume) = self.pending_resume.take() {
                        if self.settings.remember_file_position && (dur <= 0.0 || resume < dur - 20.0) {
                            self.player().seek_abs(resume);
                            self.toast(format!("Resumed at {}", ui::fmt_time(resume)));
                        }
                    }
                    self.info = self.player().media_info();
                    if self.settings.subs_auto {
                        self.sub_auto_at = Some(Instant::now());
                    }
                    self.lyrics_at = Some(Instant::now());
                    if !self.settings.subtitles_on {
                        self.player().select_sub(None);
                        self.info = self.player().media_info();
                    }
                    self.needs_repaint = true;
                }
                Event::EndFileEof => {
                    if self.eof_armed && !self.eof_handled {
                        self.eof_handled = true;
                        self.advance_eof();
                    }
                }
                Event::EndFileError => {
                    self.toast("Could not play this file".into());
                    if self.index + 1 < self.playlist.len() {
                        self.next();
                    } else {
                        self.go_idle();
                    }
                }
                Event::Other(_) => {}
            }
        }
        // A replay from EOF is done once mpv reports eof-reached false
        // again; only then re-arm EOF handling for the new end of file.
        if self.eof_rewind_pending && !self.idle && !self.player().eof_reached() {
            self.eof_rewind_pending = false;
            self.eof_armed = true;
            self.eof_handled = false;
        }
        // keep-open=yes pauses at EOF without END_FILE: poll eof-reached.
        // Taskbar overlay badge (MPC-style), only on state change.
        let ov: i8 = if self.idle {
            0
        } else if self.player().paused() {
            2
        } else {
            1
        };
        if ov != self.overlay_state {
            self.overlay_state = ov;
            set_taskbar_overlay(self.main_wnd, ov);
        }
        if !self.idle
            && eof_should_advance(
                self.eof_armed,
                self.eof_handled,
                self.eof_rewind_pending,
                self.player().eof_reached(),
                self.repeat_mode,
            )
        {
            self.eof_handled = true;
            self.advance_eof();
        }
        // hwdec verification (after load settles)
        if !self.idle && self.load_time.elapsed().as_millis() > 800 {
            if let Some(note) = self.player_mut().verify_hwdec() {
                self.toast(note);
                self.info = self.player().media_info();
            }
        }
        // pending single click vs double click (Options > Mouse)
        if let Some(t) = self.pending_single_click {
            if t.elapsed().as_millis() > 260 {
                self.pending_single_click = None;
                let code = self.settings.mouse_click;
                self.run_mouse_action(code);
            }
        }
        // cursor movement shows controls
        let cursor = cursor_pos();
        if cursor.x != self.last_cursor.x || cursor.y != self.last_cursor.y {
            self.last_cursor = cursor;
            let mut rc = Rect::default();
            unsafe {
                GetWindowRect(self.main_wnd, &mut rc);
            }
            if cursor.x >= rc.left && cursor.x < rc.right && cursor.y >= rc.top && cursor.y < rc.bottom {
                self.show_controls();
            }
        }
        // auto-hide controls while playing
        if self.controls_visible
            && !self.idle
            && self.popup.is_none()
            && self.drag.is_none()
            && !self.player().paused()
            && !self.force_show_controls
            && self.last_mouse_move.elapsed().as_millis() > 5000
        {
            self.hide_controls();
        }
        if self.force_hide_controls && !self.idle {
            self.hide_controls();
        }
        // tooltip delay / fade
        if let Some(_) = self.hover {
            if self.drag.is_none() {
                let ms = self.hover_since.elapsed().as_millis();
                if !self.tip_shown && ms >= 500 {
                    self.tip_shown = true;
                    self.needs_repaint = true;
                } else if self.tip_shown && ms < 700 {
                    self.needs_repaint = true;
                }
            }
        }
        // OSD / skip pill expiry
        if let Some(o) = &self.osd {
            if o.at.elapsed().as_millis() > 1500 {
                self.osd = None;
                self.needs_repaint = true;
            }
        }
        if let Some((_, t)) = &self.skip {
            if t.elapsed().as_millis() > 1500 {
                self.skip = None;
                self.needs_repaint = true;
            }
        }
        // stats log (benchmark)
        if self.tick_count % 5 == 0 {
            if self.stats_log.is_some() {
                use std::io::Write;
                let line = {
                    let p = self.player();
                    format!(
                        "t={:.1} hwdec={} pos={:.2} drop={} vdrop={}",
                        self.started.elapsed().as_secs_f64(),
                        p.prop("hwdec-current"),
                        p.position(),
                        p.prop("frame-drop-count"),
                        p.prop("decoder-frame-drop-count")
                    )
                };
                if let Some(f) = self.stats_log.as_mut() {
                    let _ = writeln!(f, "{line}");
                    let _ = f.flush();
                }
            }
        }
        if let Some(path) = self.capture_path.clone() {
            if !self.capture_done && self.started.elapsed().as_millis() as u64 >= self.capture_delay_ms {
                if self.capture_stage == 0 {
                    if let Some(d) = self.debug_mode.clone() {
                        self.apply_debug(&d);
                        self.flush();
                    }
                    unsafe {
                        for w in [self.main_wnd, self.top_wnd, self.bottom_wnd, self.popup_wnd] {
                            SetWindowPos(w, (-1isize) as HWND, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                        }
                    }
                    self.capture_stage = 1;
                } else {
                    self.capture_done = true;
                    self.do_capture(&path);
                    unsafe {
                        for w in [self.main_wnd, self.top_wnd, self.bottom_wnd, self.popup_wnd] {
                            SetWindowPos(w, (-2isize) as HWND, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                        }
                    }
                }
            }
        }
        if self.quit_after_secs > 0 && self.started.elapsed().as_secs() >= self.quit_after_secs {
            unsafe { PostQuitMessage(0) };
            return;
        }
        self.selftest_tick();
        // Self-heal stale strip geometry: if a strip window no longer
        // matches the client width (e.g. painted while minimized, then
        // restored to the same size while paused), repaint even though
        // nothing else asked for one.
        if self.controls_visible && unsafe { IsIconic(self.main_wnd) } == 0 {
            let mut rc = Rect::default();
            let mut brc = Rect::default();
            let mut trc = Rect::default();
            unsafe {
                GetClientRect(self.main_wnd, &mut rc);
                GetWindowRect(self.bottom_wnd, &mut brc);
                GetWindowRect(self.top_wnd, &mut trc);
            }
            if brc.w() != rc.w() || trc.w() != rc.w() {
                self.needs_repaint = true;
            }
        }
        // repaint: on demand, plus seek progress at 5 fps while visible+playing
        let progress_paint = self.controls_visible && !self.idle && !self.player().paused() && self.tick_count % 5 == 0;
        if self.needs_repaint || progress_paint {
            self.needs_repaint = true;
            self.flush();
        }
    }
}

fn is_media(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| MEDIA_EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

fn app() -> *mut App {
    APP.load(Ordering::SeqCst)
}

/// True when the screen point in `lp` is on the main window's resize
/// border. The video child covers the whole client area and the
/// strips are owned popups, so both must answer HTTRANSPARENT there
/// or the main window's WM_NCHITTEST never sees the edge and the
/// window cannot be resized at all.
unsafe fn on_resize_edge(app: &App, lp: LPARAM) -> bool {
    if app.fullscreen || IsZoomed(app.main_wnd) != 0 {
        return false;
    }
    let mut rc = Rect::default();
    GetWindowRect(app.main_wnd, &mut rc);
    let scale = app.overlay.as_ref().map(|o| o.scale).unwrap_or(1.0);
    let edge = (7.0 * scale).round() as i32;
    let x = lo_word(lp);
    let y = hi_word(lp);
    x < rc.left + edge || x >= rc.right - edge || y < rc.top + edge || y >= rc.bottom - edge
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_NCCALCSIZE {
        return 0; // frameless even before App exists (window creation)
    }
    let a = app();
    if a.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let app = &mut *a;
    match msg {
        WM_NCHITTEST => {
            if app.fullscreen || IsZoomed(hwnd) != 0 {
                return HTCLIENT;
            }
            let mut rc = Rect::default();
            GetWindowRect(hwnd, &mut rc);
            let x = lo_word(lp) as i32;
            let y = hi_word(lp) as i32;
            let scale = app.overlay.as_ref().map(|o| o.scale).unwrap_or(1.0);
            let edge = (7.0 * scale).round() as i32;
            let left = x < rc.left + edge;
            let right = x >= rc.right - edge;
            let top = y < rc.top + edge;
            let bottom = y >= rc.bottom - edge;
            match (left, right, top, bottom) {
                (true, _, true, _) => HTTOPLEFT,
                (_, true, true, _) => HTTOPRIGHT,
                (true, _, _, true) => HTBOTTOMLEFT,
                (_, true, _, true) => HTBOTTOMRIGHT,
                (true, _, _, _) => HTLEFT,
                (_, true, _, _) => HTRIGHT,
                (_, _, true, _) => HTTOP,
                (_, _, _, true) => HTBOTTOM,
                _ => HTCLIENT,
            }
        }
        WM_SIZE | WM_MOVE | WM_WINDOWPOSCHANGED => {
            app.layout();
            0
        }
        WM_DPICHANGED => {
            let s = dpi_scale(hwnd);
            if let Some(overlay) = app.overlay.as_mut() {
                overlay.scale = s;
            }
            app.layout();
            0
        }
        WM_PAINT => {
            if app.idle {
                app.paint_idle();
                ValidateRect(hwnd, std::ptr::null());
                0
            } else if app.is_music() {
                app.paint_music();
                ValidateRect(hwnd, std::ptr::null());
                0
            } else {
                DefWindowProcW(hwnd, msg, wp, lp)
            }
        }
        WM_MOUSEMOVE | WM_LBUTTONDOWN => DefWindowProcW(hwnd, msg, wp, lp),
        WM_TIMER => {
            app.tick();
            0
        }
        WM_CHAR => {
            if let Some(c) = char::from_u32(wp as u32) {
                if app.handle_char(c) {
                    return 0;
                }
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let ctrl = key_down(VK_CONTROL as i32);
            let shift = key_down(VK_SHIFT as i32);
            if app.handle_key(wp, ctrl, shift) {
                0
            } else {
                DefWindowProcW(hwnd, msg, wp, lp)
            }
        }
        WM_DROPFILES => {
            let files = dropped_files(wp as *mut std::ffi::c_void);
            app.open_paths(files.into_iter().map(PathBuf::from).collect());
            0
        }
        WM_COPYDATA => {
            // A second launch forwarded its files (single instance).
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd);
            let files = copydata_paths(lp);
            if !files.is_empty() {
                app.open_paths(files.into_iter().map(PathBuf::from).collect());
            }
            1
        }
        WM_SMTC_BUTTON => {
            match wp {
                smtc::BTN_PLAY => {
                    if app.idle {
                        if !app.playlist.is_empty() {
                            app.play_current();
                        }
                    } else if app.player().eof_reached() {
                        app.rewind_from_eof();
                        app.player().set_pause(false);
                    } else {
                        app.player().set_pause(false);
                    }
                }
                smtc::BTN_PAUSE => {
                    if !app.idle {
                        app.player().set_pause(true);
                    }
                }
                smtc::BTN_STOP => app.handle_action(Action::Stop),
                smtc::BTN_NEXT => app.next(),
                smtc::BTN_PREVIOUS => app.prev(),
                smtc::BTN_FAST_FORWARD => {
                    if !app.idle {
                        app.player().seek_rel(10.0);
                    }
                }
                smtc::BTN_REWIND => {
                    if !app.idle {
                        app.player().seek_rel(-10.0);
                    }
                }
                _ => {}
            }
            app.needs_repaint = true;
            app.flush();
            1
        }
        WM_SMTC_SEEK => {
            if !app.idle {
                app.player().seek_abs(lp.max(0) as f64 / 1000.0);
            }
            app.needs_repaint = true;
            app.flush();
            1
        }
        WM_SMTC_RATE => {
            let rate = (wp as f64 / 1000.0).clamp(0.25, 4.0);
            app.handle_action(Action::SetSpeed(rate));
            app.needs_repaint = true;
            app.flush();
            1
        }
        WM_SMTC_SHUFFLE => {
            if wp != 0 {
                app.set_repeat_mode(3);
            } else if app.repeat_mode == 3 {
                app.set_repeat_mode(0);
            }
            app.flush();
            1
        }
        WM_SMTC_REPEAT => {
            app.set_repeat_mode(match wp {
                1 => 1,
                2 => 2,
                _ => 0,
            });
            app.flush();
            1
        }
        WM_APPCOMMAND => {
            let cmd = ((lp >> 16) & 0x0fff) as u32;
            match cmd {
                APPCOMMAND_MEDIA_PLAY_PAUSE => app.handle_action(Action::PlayPause),
                APPCOMMAND_MEDIA_STOP => app.handle_action(Action::Stop),
                APPCOMMAND_MEDIA_NEXTTRACK => app.next(),
                APPCOMMAND_MEDIA_PREVIOUSTRACK => app.prev(),
                APPCOMMAND_VOLUME_MUTE => app.handle_action(Action::ToggleMute),
                APPCOMMAND_VOLUME_UP => {
                    let v = (app.player().volume() + 5.0).min(130.0);
                    app.handle_action(Action::SetVolume(v));
                }
                APPCOMMAND_VOLUME_DOWN => {
                    let v = (app.player().volume() - 5.0).max(0.0);
                    app.handle_action(Action::SetVolume(v));
                }
                _ => return DefWindowProcW(hwnd, msg, wp, lp),
            }
            app.needs_repaint = true;
            app.flush();
            1
        }
        WM_GETMINMAXINFO => {
            let info = &mut *(lp as *mut MinMaxInfo);
            info.pt_min_track_size = if app.mini {
                let s = app.overlay.as_ref().map(|o| o.scale).unwrap_or(1.0);
                Point { x: (480.0 * s).round() as i32, y: (270.0 * s).round() as i32 }
            } else {
                Point { x: 640, y: 400 }
            };
            0
        }
        WM_ERASEBKGND => 1,
        WM_CLOSE => {
            PostQuitMessage(0);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// Subclass proc on top of mpv's video window: intercept clicks/keys/wheel,
/// forward everything else to mpv's own proc.
unsafe extern "system" fn video_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let a = app();
    if a.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let app = &mut *a;
    match msg {
        WM_NCHITTEST => {
            if on_resize_edge(app, lp) {
                HTTRANSPARENT
            } else {
                HTCLIENT
            }
        }
        WM_LBUTTONDOWN => {
            SetFocus(app.main_wnd);
            if app.suppress_video_click_until.map(|t| Instant::now() < t).unwrap_or(false) {
                return 0;
            }
            if app.popup.is_some() {
                app.close_popup();
                app.show_controls();
                app.needs_repaint = true;
                app.flush();
                return 0;
            }
            app.show_controls();
            app.flush();
            if !app.idle && app.settings.mouse_click != 0 {
                app.pending_single_click = Some(Instant::now());
            }
            0
        }
        WM_LBUTTONDBLCLK => {
            if app.suppress_video_click_until.map(|t| Instant::now() < t).unwrap_or(false) {
                return 0;
            }
            app.pending_single_click = None;
            let scale = app.overlay.as_ref().map(|o| o.scale).unwrap_or(1.0);
            app.menu_pos = (lo_word(lp) as f32 / scale, hi_word(lp) as f32 / scale);
            let code = app.settings.mouse_double_click;
            app.run_mouse_action(code);
            app.flush();
            0
        }
        WM_RBUTTONDOWN => {
            app.show_controls();
            let scale = app.overlay.as_ref().map(|o| o.scale).unwrap_or(1.0);
            app.menu_pos = (lo_word(lp) as f32 / scale, hi_word(lp) as f32 / scale);
            let code = app.settings.mouse_right_click;
            app.run_mouse_action(code);
            app.needs_repaint = true;
            app.flush();
            0
        }
        WM_MBUTTONDOWN => {
            app.show_controls();
            let scale = app.overlay.as_ref().map(|o| o.scale).unwrap_or(1.0);
            app.menu_pos = (lo_word(lp) as f32 / scale, hi_word(lp) as f32 / scale);
            let code = app.settings.mouse_middle_click;
            app.run_mouse_action(code);
            app.flush();
            0
        }
        WM_XBUTTONDOWN => {
            app.show_controls();
            let scale = app.overlay.as_ref().map(|o| o.scale).unwrap_or(1.0);
            app.menu_pos = (lo_word(lp) as f32 / scale, hi_word(lp) as f32 / scale);
            let which = ((wp >> 16) & 0xffff) as u16;
            let code = if which == 2 { app.settings.mouse_x2_click } else { app.settings.mouse_x1_click };
            app.run_mouse_action(code);
            app.flush();
            1
        }
        WM_MOUSEWHEEL => {
            let delta = wheel_delta(wp);
            match app.settings.mouse_wheel {
                1 => {
                    if !app.idle {
                        let step = app.settings.scroll_seek_secs * delta as f64;
                        if app.player().eof_reached() {
                            // Seeking away from EOF: pause EOF handling until
                            // mpv reports eof-reached false, so the stale EOF
                            // state cannot advance to the next file.
                            app.eof_handled = false;
                            app.eof_armed = false;
                            app.eof_rewind_pending = true;
                        }
                        app.player().seek_rel(step);
                        let pos = app.player().position();
                        app.toast(format!("{} / {}", ui::fmt_time(pos), ui::fmt_time(app.player().duration())));
                    }
                }
                2 => {}
                _ => {
                    let v = (app.player().volume() + delta as f64 * 5.0).clamp(0.0, 130.0);
                    app.handle_action(Action::SetVolume(v));
                }
            }
            app.flush();
            0
        }
        WM_MOUSEMOVE => chain_video(app, hwnd, msg, wp, lp),
        WM_CHAR => {
            if let Some(c) = char::from_u32(wp as u32) {
                if app.handle_char(c) {
                    return 0;
                }
            }
            chain_video(app, hwnd, msg, wp, lp)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let ctrl = key_down(VK_CONTROL as i32);
            let shift = key_down(VK_SHIFT as i32);
            if app.handle_key(wp, ctrl, shift) {
                0
            } else {
                chain_video(app, hwnd, msg, wp, lp)
            }
        }
        WM_DROPFILES => {
            let files = dropped_files(wp as *mut std::ffi::c_void);
            app.open_paths(files.into_iter().map(PathBuf::from).collect());
            0
        }
        _ => chain_video(app, hwnd, msg, wp, lp),
    }
}

unsafe fn chain_video(app: &App, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match app.orig_video_proc {
        Some(proc_) => CallWindowProcW(proc_, hwnd, msg, wp, lp),
        None => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// Top / bottom strip window proc (`which`: 1 = top, 2 = bottom).
unsafe extern "system" fn strip_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let a = app();
    if a.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let app = &mut *a;
    let which = if hwnd == app.top_wnd {
        1
    } else if hwnd == app.bottom_wnd {
        2
    } else {
        0
    };
    let scale = app.overlay.as_ref().map(|o| o.scale).unwrap_or(1.0);
    let lx = lo_word(lp) as f32 / scale;
    let ly = hi_word(lp) as f32 / scale;
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE,
        WM_SETCURSOR => {
            let cur = match app.hover_cursor {
                1 => IDC_HAND,
                2 => IDC_SIZEWE,
                _ => IDC_ARROW,
            };
            SetCursor(LoadCursorW(std::ptr::null_mut(), cur));
            1
        }
        WM_NCHITTEST => {
            // Resize border belongs to the main window: pass the hit
            // through (strip -> video -> main) instead of returning
            // resize codes for the strip popup itself.
            if on_resize_edge(app, lp) {
                HTTRANSPARENT
            } else {
                HTCLIENT
            }
        }
        WM_MOUSEMOVE => {
            track_leave(hwnd);
            app.strip_mouse_move(which, lx, ly);
            0
        }
        WM_MOUSELEAVE => {
            app.strip_mouse_leave();
            0
        }
        WM_LBUTTONDOWN => {
            app.strip_lbutton_down(which, lx, ly);
            0
        }
        WM_LBUTTONUP => {
            app.strip_lbutton_up(which, lx, ly);
            0
        }
        WM_LBUTTONDBLCLK => {
            let hit = if which == 1 {
                app.hit_top_ctl(lx, ly) == Some(Control::TitleDrag)
            } else {
                which == 2 && app.hit_bottom_ctl(lx, ly).is_none()
            };
            if hit && app.popup.is_none() {
                app.menu_pos = (lx, if which == 2 { app.last_ch as f32 / scale - ui::BOTTOM_H + ly } else { ly });
                let code = app.settings.mouse_double_click;
                app.run_mouse_action(code);
                app.flush();
            }
            0
        }
        WM_RBUTTONDOWN => {
            if which == 1 {
                app.menu_pos = (8.0, 42.0);
                let code = app.settings.mouse_right_click;
                app.run_mouse_action(code);
                app.needs_repaint = true;
                app.flush();
            } else if which == 2 {
                match app.hit_bottom_ctl(lx, ly) {
                    Some(Control::Rotate) => {
                        app.handle_action(Action::RotateBack);
                        app.needs_repaint = true;
                        app.flush();
                    }
                    Some(Control::Playlist) => {
                        app.toggle_playlist();
                        app.needs_repaint = true;
                        app.flush();
                    }
                    None => {
                        app.menu_pos = (lx, app.last_ch as f32 / scale - ui::BOTTOM_H + ly);
                        let code = app.settings.mouse_right_click;
                        app.run_mouse_action(code);
                        app.needs_repaint = true;
                        app.flush();
                    }
                    _ => {}
                }
            }
            0
        }
        WM_MBUTTONDOWN => {
            app.menu_pos = (lx, if which == 2 { app.last_ch as f32 / scale - ui::BOTTOM_H + ly } else { ly });
            let code = app.settings.mouse_middle_click;
            app.run_mouse_action(code);
            app.flush();
            0
        }
        WM_XBUTTONDOWN => {
            app.menu_pos = (lx, if which == 2 { app.last_ch as f32 / scale - ui::BOTTOM_H + ly } else { ly });
            let xb = ((wp >> 16) & 0xffff) as u16;
            let code = if xb == 2 { app.settings.mouse_x2_click } else { app.settings.mouse_x1_click };
            app.run_mouse_action(code);
            app.flush();
            1
        }
        WM_MOUSEWHEEL => {
            // WM_MOUSEWHEEL lParam is screen coords; convert to this
            // window's client coords before comparing with layout.
            let mut pt = Point { x: lo_word(lp), y: hi_word(lp) };
            ScreenToClient(hwnd, &mut pt);
            let delta = wheel_delta(wp);
            app.strip_wheel(which, pt.x as f32 / scale, pt.y as f32 / scale, delta);
            app.flush();
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let ctrl = key_down(VK_CONTROL as i32);
            let shift = key_down(VK_SHIFT as i32);
            if app.handle_key(wp, ctrl, shift) {
                0
            } else {
                DefWindowProcW(hwnd, msg, wp, lp)
            }
        }
        WM_DROPFILES => {
            let files = dropped_files(wp as *mut std::ffi::c_void);
            app.open_paths(files.into_iter().map(PathBuf::from).collect());
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// Popup (menus / panels) window proc. `hwnd` is popup_wnd for the
/// panel itself and popup2_wnd for the playlist context menu; both
/// share this proc and dispatch on the window, so the panel stays
/// painted while the menu floats over it.
unsafe extern "system" fn popup_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let a = app();
    if a.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let app = &mut *a;
    let is_menu_surface = hwnd == app.popup2_wnd;
    let scale = app.overlay.as_ref().map(|o| o.scale).unwrap_or(1.0);
    let lx = lo_word(lp) as f32 / scale;
    let ly = hi_word(lp) as f32 / scale;
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE,
        WM_NCHITTEST => {
            if on_resize_edge(app, lp) {
                HTTRANSPARENT
            } else {
                HTCLIENT
            }
        }
        WM_SETCURSOR => {
            SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_ARROW));
            1
        }
        WM_MOUSEMOVE => {
            track_leave(hwnd);
            app.popup_mouse_move(lx, ly);
            0
        }
        WM_MOUSELEAVE => {
            app.popup_mouse_leave();
            0
        }
        WM_LBUTTONDOWN => {
            app.popup_lbutton_down(lx, ly);
            0
        }
        WM_LBUTTONUP => {
            app.popup_lbutton_up(lx, ly);
            0
        }
        WM_RBUTTONDOWN => {
            if app.popup == Some(Popup::Library) && !is_menu_surface {
                app.lib_right_click(lx, ly);
                app.needs_repaint = true;
                app.flush();
                return 0;
            }
            if is_menu_surface {
                // Right-clicking the context menu itself closes just
                // the menu; the playlist panel underneath stays open.
                app.pl_menu = None;
                app.pl_menu_view = None;
            } else {
                match app.popup {
                    Some(Popup::Playlist) => {
                        // Docked side panel: rows are hit-tested by the dock
                        // layout, and the context menu anchors inside it.
                        let (w, h) = app.popup_view.as_ref().map(|v| (v.w, v.h)).unwrap_or((ui::PL_DOCK_W, 0.0));
                        if app.pl_menu.is_some() {
                            // Re-right-clicking the panel while the menu
                            // is open just refreshes the menu position.
                            if let Some(pv) = &app.popup_view {
                                app.pl_menu_pos = (pv.x + lx, pv.y + ly);
                            }
                            app.pl_menu_scroll = 0.0;
                        } else {
                            let view = app.pl_dock_view_ref();
                            if let Some(PlDockHit::Item(idx)) = ui::pl_dock_hit(&view, w, h, lx, ly) {
                                app.sync_selection();
                                if !app.pl_selected.get(idx).copied().unwrap_or(false) {
                                    app.select_only(idx);
                                }
                            }
                            if let Some(pv) = &app.popup_view {
                                // Keep the menu inside the dock width.
                                let mx = (pv.x + lx).min(pv.x + w - 272.0).max(pv.x + 8.0);
                                app.pl_menu_pos = (mx, pv.y + ly);
                            }
                            app.pl_menu = Some(Popup::PlaylistMenu);
                            app.pl_menu_scroll = 0.0;
                        }
                    }
                    Some(Popup::PlaylistMenu) | Some(Popup::PlaylistSort) | Some(Popup::PlaylistOptions) | Some(Popup::PlaylistProps) => {
                        app.popup = Some(Popup::Playlist);
                        app.pl_menu = None;
                        app.pl_menu_view = None;
                    }
                    _ => app.close_popup(),
                }
            }
            app.needs_repaint = true;
            app.flush();
            0
        }
        WM_LBUTTONDBLCLK => {
            if app.popup == Some(Popup::Playlist) && app.pl_menu.is_none() {
                let (w, h) = app.popup_view.as_ref().map(|v| (v.w, v.h)).unwrap_or((ui::PL_DOCK_W, 0.0));
                let view = app.pl_dock_view_ref();
                if let Some(PlDockHit::Item(idx)) = ui::pl_dock_hit(&view, w, h, lx, ly) {
                    app.handle_action(Action::PlPlay(idx));
                    app.needs_repaint = true;
                    app.flush();
                }
            }
            0
        }
        WM_MOUSEWHEEL => {
            app.popup_wheel(wheel_delta(wp));
            0
        }
        WM_CHAR => {
            if let Some(c) = char::from_u32(wp as u32) {
                if app.handle_char(c) {
                    return 0;
                }
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let ctrl = key_down(VK_CONTROL as i32);
            let shift = key_down(VK_SHIFT as i32);
            if app.handle_key(wp, ctrl, shift) {
                0
            } else {
                DefWindowProcW(hwnd, msg, wp, lp)
            }
        }
        WM_DROPFILES => {
            let files = dropped_files(wp as *mut std::ffi::c_void);
            if app.popup == Some(Popup::Library) {
                let mut added = false;
                for f in files {
                    let p = PathBuf::from(&f);
                    let folder = if p.is_dir() { Some(p) } else { p.parent().map(|d| d.to_path_buf()) };
                    if let Some(folder) = folder {
                        if app.library.add_folder(folder) {
                            added = true;
                        }
                    }
                }
                if added {
                    app.library.save();
                    app.lib_refresh_view();
                    app.lib_start_scan();
                    app.toast("Scanning folder\u{2026}".into());
                }
                app.needs_repaint = true;
                app.flush();
            } else if app.popup == Some(Popup::Playlist) {
                let n = app.add_paths(files.into_iter().map(PathBuf::from).collect());
                app.toast(format!("Added {n} item(s)"));
                app.popup = Some(Popup::Playlist);
                app.needs_repaint = true;
                app.flush();
            } else {
                app.open_paths(files.into_iter().map(PathBuf::from).collect());
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

struct CliArgs {
    files: Vec<PathBuf>,
    fullscreen: bool,
    mute: bool,
    loop_file: bool,
    hide_controls: bool,
    force_controls: bool,
    quit_after_secs: u64,
    stats_log: Option<String>,
    hwdec: Option<String>,
    capture: Option<String>,
    capture_delay_ms: u64,
    debug: Option<String>,
    selftest: bool,
    new_instance: bool,
    mini: bool,
    fetch_subs: bool,
}

fn parse_cli() -> CliArgs {
    let mut a = CliArgs {
        files: Vec::new(),
        fullscreen: false,
        mute: false,
        loop_file: false,
        hide_controls: false,
        force_controls: false,
        quit_after_secs: 0,
        stats_log: None,
        hwdec: None,
        capture: None,
        capture_delay_ms: 3000,
        debug: None,
        selftest: false,
        new_instance: false,
        mini: false,
        fetch_subs: false,
    };
    let mut args = std::env::args().skip(1).peekable();
    while let Some(arg) = args.next() {
        if arg == "--theme" || arg == "--lang" {
            args.next(); // host launch preferences; look.json wins when present
            continue;
        }
        if arg == "--selftest" {
            a.selftest = true;
        } else if arg == "--new-instance" {
            a.new_instance = true;
        } else if arg == "--mini" {
            a.mini = true;
        } else if arg == "--fetch-subs" {
            a.fetch_subs = true;
        } else if let Some(v) = arg.strip_prefix("--debug=") {
            a.debug = Some(v.into());
        } else if let Some(v) = arg.strip_prefix("--capture=") {
            a.capture = Some(v.into());
        } else if let Some(v) = arg.strip_prefix("--capture-delay=") {
            a.capture_delay_ms = v.parse().unwrap_or(3000);
        } else if let Some(v) = arg.strip_prefix("--quit-after=") {
            a.quit_after_secs = v.parse().unwrap_or(0);
        } else if let Some(v) = arg.strip_prefix("--stats-log=") {
            a.stats_log = Some(v.into());
        } else if let Some(v) = arg.strip_prefix("--hwdec=") {
            a.hwdec = Some(v.into());
        } else if arg == "--fullscreen" {
            a.fullscreen = true;
        } else if arg == "--mute" {
            a.mute = true;
        } else if arg == "--loop" {
            a.loop_file = true;
        } else if arg == "--force-controls" {
            a.force_controls = true;
        } else if arg == "--hide-controls" {
            a.hide_controls = true;
        } else if arg.starts_with("--") {
            // Unknown flag (host launch args etc.): ignore.
        } else {
            a.files.push(PathBuf::from(arg));
        }
    }
    a
}

/// Stable per-profile scope for the single-instance mutex: FNV-1a over the
/// config dir, so a test profile never forwards into the real player.
fn instance_scope() -> String {
    let dir = settings::config_dir();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in dir.to_string_lossy().to_lowercase().bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn main() {
    if std::env::args().any(|a| a == "--uninstall") {
        unregister_open_with();
        unregister_file_associations();
        return;
    }
    if std::env::args().any(|a| a == "--register-associations") {
        register_open_with();
        register_file_associations(true);
        return;
    }
    if std::env::args().any(|a| a == "--unregister-associations") {
        unregister_open_with();
        unregister_file_associations();
        return;
    }
    let cli = parse_cli();
    let mut settings = Settings::load();
    apply_process_priority(settings.priority_above_normal);
    // Single instance: a second launch forwards its files to the running
    // player and exits. Automation flags, --new-instance and the
    // "new player for each file" option bypass this.
    let automation = cli.capture.is_some() || cli.debug.is_some() || cli.selftest;
    if !cli.new_instance && !settings.new_player_each_file && !automation && !claim_single_instance(&instance_scope()) {
        let paths: Vec<String> =
            cli.files.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        if forward_to_existing_instance(&paths) {
            return;
        }
        // Running instance unreachable (starting up / closing): fall through
        // and play here rather than dropping the user's files.
    }
    register_open_with();
    register_file_associations(false);
    if let Some(hw) = &cli.hwdec {
        settings.hwdec = hw.clone();
    }
    unsafe {
        // Per-monitor DPI awareness v2.
        SetProcessDpiAwarenessContext(-4);
        let inst = GetModuleHandleW(std::ptr::null());
        let cursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
        let black = CreateSolidBrush(0x0000_0000);
        let main_class = wide("RustMPCMain");
        let strip_class = wide("RustMPCStrip");
        let popup_class = wide("RustMPCPopup");
        for (class, proc_) in [
            (&main_class, main_proc as WndProc),
            (&strip_class, strip_proc as WndProc),
            (&popup_class, popup_proc as WndProc),
        ] {
            let wc = WndClassW {
                style: CS_DBLCLKS,
                lpfn_wnd_proc: Some(proc_),
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: inst,
                h_icon: LoadIconW(inst, 1), // embedded app icon (assets/app.rc)
                h_cursor: cursor,
                hbr_background: black,
                lpsz_menu_name: std::ptr::null(),
                lpsz_class_name: class.as_ptr(),
            };
            RegisterClassW(&wc);
        }

        let (x, y) = if settings.remember_window && settings.window_x >= 0 && settings.window_y >= 0 {
            (settings.window_x, settings.window_y)
        } else {
            (CW_USEDEFAULT, CW_USEDEFAULT)
        };
        let title = wide("RustMPC");
        let main_wnd = CreateWindowExW(
            0,
            main_class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            x,
            y,
            if settings.remember_window { settings.window_w.max(640) } else { 1280 },
            if settings.remember_window { settings.window_h.max(400) } else { 720 },
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            inst,
            std::ptr::null_mut(),
        );
        let video_wnd = CreateWindowExW(
            0,
            main_class.as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
            0,
            0,
            1280,
            720,
            main_wnd,
            std::ptr::null_mut(),
            inst,
            std::ptr::null_mut(),
        );
        let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let top_wnd = CreateWindowExW(
            ex,
            strip_class.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            0,
            0,
            100,
            100,
            main_wnd,
            std::ptr::null_mut(),
            inst,
            std::ptr::null_mut(),
        );
        let bottom_wnd = CreateWindowExW(
            ex,
            strip_class.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            0,
            0,
            100,
            100,
            main_wnd,
            std::ptr::null_mut(),
            inst,
            std::ptr::null_mut(),
        );
        let popup_wnd = CreateWindowExW(
            ex,
            popup_class.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            0,
            0,
            100,
            100,
            main_wnd,
            std::ptr::null_mut(),
            inst,
            std::ptr::null_mut(),
        );
        // Second popup surface: playlist context menu floats over the
        // playlist panel (popup_wnd) instead of replacing it.
        let popup2_wnd = CreateWindowExW(
            ex,
            popup_class.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            0,
            0,
            100,
            100,
            main_wnd,
            std::ptr::null_mut(),
            inst,
            std::ptr::null_mut(),
        );
        for w in [main_wnd, video_wnd, top_wnd, bottom_wnd, popup_wnd, popup2_wnd] {
            DragAcceptFiles(w, 1);
        }
        let margins = Margins { cx_left_width: 0, cx_right_width: 0, cy_top_height: 0, cy_bottom_height: 1 };
        DwmExtendFrameIntoClientArea(main_wnd, &margins);
        SetWindowPos(
            main_wnd,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED,
        );

        let libmpv = settings::find_libmpv(&settings);
        let hw_mode = HwMode::from_str(&settings.hwdec);
        let player = match Player::new(&libmpv, video_wnd as isize, hw_mode) {
            Ok(p) => p,
            Err(e) => {
                let text = wide(&format!("{e}\n\nRustMPC needs libmpv-2.dll next to the exe or set in settings."));
                let caption = wide("RustMPC");
                MessageBoxW(main_wnd, text.as_ptr(), caption.as_ptr(), 0x10);
                return;
            }
        };
        // Subclass the video window on top of mpv's proc.
        let orig = GetWindowLongPtrW(video_wnd, GWLP_WNDPROC);
        let orig_video_proc: Option<WndProc> = if orig != 0 { Some(std::mem::transmute(orig)) } else { None };
        SetWindowLongPtrW(video_wnd, GWLP_WNDPROC, video_proc as WndProc as isize);

        let mut overlay = match Overlay::new(top_wnd, bottom_wnd, popup_wnd, popup2_wnd) {
            Ok(o) => o,
            Err(e) => {
                let text = wide(&format!("Overlay init failed: {e}"));
                let caption = wide("RustMPC");
                MessageBoxW(main_wnd, text.as_ptr(), caption.as_ptr(), 0x10);
                return;
            }
        };
        overlay.scale = dpi_scale(main_wnd);

        let stats_log = cli
            .stats_log
            .as_ref()
            .map(|p| std::fs::OpenOptions::new().create(true).append(true).open(p).expect("stats log"));

        let app = Box::new(App {
            settings,
            player: Some(player),
            overlay: Some(overlay),
            main_wnd,
            video_wnd,
            top_wnd,
            bottom_wnd,
            popup_wnd,
            popup2_wnd,
            orig_video_proc,
            playlist: Vec::new(),
            pl_selected: Vec::new(),
            pl_anchor: 0,
            pl_menu_pos: (0.0, 0.0),
            repeat_mode: 0,
            playlist_path: None,
            menu_pos: (8.0, 42.0),
            panel_anchor: None,
            eof_handled: false,
            eof_armed: false,
            eof_rewind_pending: false,
        overlay_state: -1,
            pl_show_durations: true,
            pl_hide_missing: false,
            pl_query: String::new(),
            pl_search_focus: false,
            pl_hover: None,
            pl_scroll: 0.0,
            playlist_name: String::new(),
            pending_subtitle: None,
            pl_props: None,
            index: 0,
            idle: true,
            info: MediaInfo::default(),
            popup: None,
            scroll: 0.0,
            popup_view: None,
            pl_menu: None,
            pl_menu_scroll: 0.0,
            pl_menu_view: None,
            layout: None,
            w_log: 1280.0,
            hover: None,
            pressed: None,
            press_strip: 0,
            drag: None,
            drag_frac: None,
            hover_seek: None,
            preview_tx: None,
            preview_rx: None,
            preview_frame: None,
            preview_visible: false,
            preview_req_at: Instant::now(),
            preview_req_secs: -1.0,
            preview_wnd: std::ptr::null_mut(),
            preview_join: None,
            hover_since: Instant::now(),
            tip_shown: false,
            hover_cursor: 0,
            last_seek_send: Instant::now(),
            controls_visible: true,
            force_hide_controls: cli.hide_controls,
            force_show_controls: cli.force_controls,
            last_mouse_move: Instant::now(),
            last_cursor: cursor_pos(),
            fullscreen: false,
            saved_rect: Rect::default(),
            osd: None,

            mirrored: false,
            frame_mode: 0,
            ar_diff: false,
            flipped: false,
            stereo: 0,
            on_top: false,
            mini: false,
            pre_mini_rect: Rect::default(),
            pre_mini_on_top: false,
            skip: None,
            needs_repaint: true,
            last_cw: 0,
            last_ch: 0,
            last_scale: 0.0,
            tick_count: 0,
            started: Instant::now(),
            quit_after_secs: cli.quit_after_secs,
            stats_log,
            pending_single_click: None,
            load_time: Instant::now(),
            capture_path: cli.capture.clone(),
            capture_delay_ms: cli.capture_delay_ms,
            capture_done: false,
            capture_stage: 0,
            debug_mode: cli.debug.clone(),
            selftest: cli.selftest,
            selftest_step: 0,
            st_muted0: false,
            library: Library::load(),
            lib_view: Vec::new(),
            lib_tab: 0,
            lib_query: String::new(),
            lib_search_focus: false,
            lib_selected: None,
            lib_hover: None,
            lib_scroll: 0.0,
            lib_scanning: false,
            lib_scan_rx: None,
            lib_thumb_tx: None,
            lib_thumb_rx: None,
            lib_thumbs: HashMap::new(),
            lib_thumb_pending: HashSet::new(),
            pending_resume: None,
            current_path: None,
            music_cover_cache: None,
            suppress_video_click_until: None,
            st_lib_folders: Vec::new(),
            st_lib_entries: Vec::new(),
            st_wheel_pos: 0.0,
            nav_hover: None,
            nav_active: NavItem::Home,
            right_dock: false,
            pls_store: playlists::PlsStore::load(),
            pls_entries: Vec::new(),
            pls_hover: None,
            pls_scroll: 0.0,
            recent: playlists::RecentStore::load(),
            home_hover: None,
            home_scroll: 0.0,
            home_folder_expanded: Vec::new(),
            home_continue: Vec::new(),
            home_favs: Vec::new(),
        sub_rx: None,
        sub_status: String::new(),
        sub_candidates: Vec::new(),
        sub_rows: Vec::new(),
        sub_for: None,
        sub_auto_pick: false,
        sub_info_refresh: None,
        sub_notice: None,
        sub_pending_lang: None,
        sub_active_tries: 0,
        sub_auto_at: None,
        sub_auto_done: std::collections::HashSet::new(),
        lyrics: None,
        lyrics_active: -1,
        lyrics_rx: None,
        lyrics_at: None,
        lyrics_done: std::collections::HashSet::new(),
        smtc: smtc::Smtc::default(),
        discord: discord::Discord::default(),
        });
        let app_ptr = Box::into_raw(app);
        APP.store(app_ptr, Ordering::SeqCst);
        let app = &mut *app_ptr;
        app.smtc.init(main_wnd);
        app.discord
            .start(app.settings.discord_rpc, app.settings.discord_app_id.clone());

        // Apply persisted playback settings.
        app.player().set_volume(app.settings.volume);
        app.player().set_mute(app.settings.muted || cli.mute);
        app.player().set_speed(app.settings.speed);
        if cli.loop_file {
            app.repeat_mode = 2;
            app.player().set_loop_file(true);
        }
        if !app.settings.sub_lang.is_empty() {
            let lang = app.settings.sub_lang.clone();
            app.player().set_prop("slang", &lang);
        }

        if cli.files.is_empty() {
            unsafe { ShowWindow(video_wnd, SW_HIDE) };
        }
        ShowWindow(main_wnd, if app.settings.maximized { SW_MAXIMIZE } else { SW_SHOW });
        UpdateWindow(main_wnd);
        app.layout();
        SetFocus(main_wnd);
        if cli.fullscreen {
            app.toggle_fullscreen();
        }
        if !cli.files.is_empty() {
            app.open_paths(cli.files.clone());
        } else {
            app.open_home();
        }
        if cli.mini && !cli.fullscreen {
            app.toggle_mini();
        }
        if cli.fetch_subs && !cli.files.is_empty() {
            app.start_sub_search(true, true);
        }
        app.lib_refresh_view();
        SetTimer(main_wnd, 1, 100, std::ptr::null_mut());
        app.needs_repaint = true;
        app.flush();

        let mut msg: Msg = std::mem::zeroed();
        loop {
            let r = GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
            if r <= 0 {
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        // Save settings + window placement.
        let app = &mut *app_ptr;
        if !app.fullscreen && !app.mini && app.settings.remember_window {
            let mut rc = Rect::default();
            GetWindowRect(main_wnd, &mut rc);
            app.settings.maximized = IsZoomed(main_wnd) != 0;
            if !app.settings.maximized {
                app.settings.window_x = rc.left;
                app.settings.window_y = rc.top;
                app.settings.window_w = rc.w();
                app.settings.window_h = rc.h();
            }
        }
        app.save_resume();
        app.settings.volume = app.player().volume();
        app.settings.speed = app.player().speed();
        app.settings.save();

        APP.store(std::ptr::null_mut(), Ordering::SeqCst);
        let mut app = Box::from_raw(app_ptr);
        // Drop overlay (D2D resources) and player before destroying windows.
        // Stop and join the seek-preview worker first: its second Player
        // renders into the hidden preview_wnd child of main_wnd.
        app.preview_tx = None;
        app.preview_rx = None;
        if let Some(join) = app.preview_join.take() {
            let _ = join.join();
        }
        app.smtc.shutdown();
        app.discord.shutdown();
        app.overlay = None;
        app.player = None;
        DestroyWindow(popup2_wnd);
        DestroyWindow(popup_wnd);
        DestroyWindow(bottom_wnd);
        DestroyWindow(top_wnd);
        DestroyWindow(video_wnd);
        DestroyWindow(main_wnd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subtitle_result_only_applies_to_its_file() {
        let a = std::path::Path::new("a.mp4");
        let b = std::path::Path::new("b.mp4");
        assert!(sub_result_matches(Some(a), Some(a), false));
        assert!(!sub_result_matches(Some(a), Some(b), false));
        assert!(!sub_result_matches(Some(a), None, false));
        assert!(!sub_result_matches(None, Some(a), false));
        assert!(!sub_result_matches(Some(a), Some(a), true));
    }

    #[test]
    fn eof_tick_ignores_stale_eof_after_rewind() {
        // Normal EOF after FileLoaded: advance once.
        assert!(eof_should_advance(true, false, false, true, 0));
        // Already handled: no second advance.
        assert!(!eof_should_advance(true, true, false, true, 0));
        // Rewind from EOF in flight: stale eof-reached must not advance.
        assert!(!eof_should_advance(false, false, true, true, 0));
        assert!(!eof_should_advance(true, false, true, true, 0));
        // Repeat one: mpv loops by itself.
        assert!(!eof_should_advance(true, false, false, true, 2));
    }
}
