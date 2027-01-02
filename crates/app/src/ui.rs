//! RustMPC overlay UI — MPC-style controls, drawn natively:
//! top strip (hamburger, filename, window buttons), bottom strip (seek bar,
//! play/prev/next, time, volume, rotate/mirror/repeat/captions/on-top/speed/
//! fullscreen), popups (main menu, speed, audio, subtitles, chapters,
//! settings), tooltips, OSD pill and the idle screen.
//!
//! Everything is drawn with `Gfx` (Direct2D) in logical pixels relative to
//! the strip being painted; all hit-testing lives here too so drawing and
//! clicking can never drift apart.

use crate::library::{ext_of, fmt_size, thumb_key, Entry as LibEntry};
use crate::overlay::{Align, Color, Gfx, W_REG, W_SEMI};
use crate::playlist::Item as PlItemData;
use crate::settings::Settings;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use crate::win::reg_dword;
use rustmpc_engine::{HwMode, MediaInfo};

// ── Actions / panels ──────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    PlayPause,
    Stop,
    Prev,
    Next,
    SeekAbs(f64),
    SetVolume(f64),
    ToggleMute,
    SetSpeed(f64),
    SelectAudio(i64),
    SelectSub(Option<i64>),
    SelectVideo(i64),
    SelectSecondarySub(Option<i64>),
    FrameSize(f64),
    FrameMode(u8),
    ToggleArDiff,
    /// PnS Frame Adjust item code (see SubMenu(10) rows).
    PnS(u8),
    /// Options setting code (see Panel::Settings rows).
    Opt(u8),
    SetHwMode(HwMode),
    Aspect(String),
    Rotate,
    RotateBack,
    ToggleLoop,
    ToggleMirror,
    ToggleOnTop,
    ToggleMini,
    Screenshot,
    OpenFile,
    Fullscreen,
    SubDelay(f64),
    AudioDelay(f64),
    FrameStep,
    FrameBack,
    ToggleSubtitles,
    Minimize,
    MaximizeToggle,
    Close,
    OpenPanel(Panel),
    TogglePlaylist,
    PlPlay(usize),
    PlAddFiles,
    PlShuffle,
    PlSort(u8),
    PlCopy,
    PlPaste,
    PlSelectAll,
    PlRemove,
    PlMove(i32),
    PlSaveAs,
    PlSaveThumbnail,
    PlExplore,
    PlProperties,
    PlSubMenu(u8),
    PlOption(u8),
    PlClear,
    PlBack,
    PlSave,
    PlAddFolder,
    OpenSub(u8),
    BackToMenu,
    CycleScrollSeek,
    OpenFolder,
    ToggleLibrary,
    DownloadSubs,
    PickSub(usize),
    ToggleSubsAuto,
    CycleSubsLangs,
    ToggleLyricsAuto,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Panel {
    Decoder,
    Speed,
    Audio,
    Subtitles,
    Chapters,
    Video,
    SecondarySubtitles,
    Properties,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Popup {
    Menu,
    SubMenu(u8),
    Panel(Panel),
    Playlist,
    PlaylistMenu,
    PlaylistSort,
    PlaylistOptions,
    PlaylistProps,
    Library,
    /// Left navigation drawer (overlay, hamburger toggle).
    Nav,
    /// Right playlists manager panel (docked, cuts the video area).
    Playlists,
    /// Home landing (full overlay; startup screen).
    Home,
    /// Subtitle download candidates.
    SubDownload,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HomeHit {
    Close,
    OpenFile,
    OpenFolder,
    StreamUrl,
    LoadPlaylist,
    AddFolder,
    OpenLibrary,
    OpenFavorites,
    OpenPlaylists,
    Settings,
    Music,
    MiniPlayer,
    Soon(u8),
    Entry(usize),
    Recent(usize),
    FolderToggle(usize),
    Playlist(usize),
}

pub struct HomeView<'a> {
    pub entries: &'a [LibEntry],
    pub continue_idx: &'a [usize],
    pub fav_idx: &'a [usize],
    pub recent: &'a [crate::playlists::RecentItem],
    pub folders: &'a [PathBuf],
    pub folder_expanded: &'a [bool],
    pub playlists: &'a [crate::playlists::PlsEntry],
    pub thumbs: &'a ThumbMap,
    pub hover: Option<HomeHit>,
    pub scroll: f32,
    pub playing: bool,
    /// Windowed (not maximized, not fullscreen): show only the center hero
    /// card, sized to the window, instead of the 3x2 grid that overlaps in
    /// a small window.
    pub center_only: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlsHit {
    Close,
    AddNew,
    ScanFolder,
    Toggle(usize),
    Play(usize),
    Item(usize, usize),
}

pub struct PlsView<'a> {
    pub entries: &'a [crate::playlists::PlsEntry],
    pub hover: Option<PlsHit>,
    pub scroll: f32,
    pub current: Option<&'a Path>,
}

/// Hit targets of the docked current-playlist side panel (mockup).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlDockHit {
    Close,
    Search,
    More,
    Add,
    Remove,
    Clear,
    Sort,
    Shuffle,
    Item(usize),
}

pub struct PlDockView<'a> {
    pub items: &'a [PlItemData],
    pub query: &'a str,
    pub search_focus: bool,
    pub hover: Option<PlDockHit>,
    pub scroll: f32,
    pub pl_index: usize,
    pub pl_selected: &'a [bool],
    pub idle: bool,
    pub show_durations: bool,
    pub hide_missing: bool,
    pub repeat_mode: u8,
    pub playlist_name: &'a str,
}

/// Whether `item` passes the panel's search query (case-insensitive name match).
pub fn pl_dock_visible(item: &PlItemData, query: &str, hide_missing: bool) -> bool {
    if hide_missing && !item.exists() {
        return false;
    }
    if query.is_empty() {
        return true;
    }
    item.name().to_lowercase().contains(&query.to_lowercase())
}

/// Left-panel navigation entries, in mockup order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NavItem {
    Home,
    Library,
    Playlists,
    Music,
    Favorites,
    Continue,
    OpenFile,
    OpenFolder,
    Settings,
}

pub struct NavView {
    pub hover: Option<NavItem>,
    pub active: NavItem,
    pub lib_count: usize,
    pub fav_count: usize,
    pub cont_count: usize,
    pub playlist_count: usize,
    pub music_count: usize,
}

/// Interactive elements of the overlay.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Control {
    Menu,
    WinMin,
    WinMax,
    WinClose,
    TitleDrag,
    Play,
    Prev,
    Next,
    Mute,
    Rotate,
    Mirror,
    Repeat,
    Captions,
    OnTop,
    Speed,
    Playlist,
    Fullscreen,
    Seek,
    Volume,
    DecoderChip,
    PopupRow(usize),
}

pub struct Snapshot<'a> {
    pub idle: bool,
    pub paused: bool,
    pub pos: f64,
    pub duration: f64,
    pub volume: f64,
    pub muted: bool,
    pub speed: f64,
    pub title: &'a str,
    pub info: &'a MediaInfo,
    /// 0 off, 1 repeat playlist, 2 repeat one, 3 shuffle.
    pub repeat_mode: u8,
    pub settings: &'a Settings,
    pub scroll_seek_secs: f64,
    pub has_prev: bool,
    pub has_next: bool,
    pub hw_mode: HwMode,
    /// Live hwdec-current ("d3d11va" / "dxva2" / "no" / ...).
    pub hwdec_current: &'a str,
    pub osd: Option<&'a str>,
    pub osd_frac: Option<f32>,
    pub osd_volume: bool,
    pub seek_preview: Option<f64>,
    pub drag_frac: Option<f32>,
    pub hover_seek: Option<f32>,
    pub maximized: bool,
    pub fullscreen: bool,
    pub rotation: i64,
    pub mirrored: bool,
    pub on_top: bool,
    pub mini: bool,
    /// Video Frame mode: 0 touch-inside, 1 stretch, 2 zoom1, 3 zoom2, 4 touch-outside.
    pub frame_mode: u8,
    pub ar_diff: bool,
    pub flipped: bool,
    pub stereo: u8,
    pub audio_delay: f64,
    pub sub_delay: f64,
    pub sub_status: &'a str,
    pub sub_rows: &'a [(String, String)],
    pub sub_key_set: bool,
    pub sub_langs_label: &'a str,
    pub subs_auto: bool,
    pub lyrics_auto: bool,
    /// (label, kind 0=busy 1=ok 2=error, pulse phase 0..1)
    pub sub_notice: Option<(&'a str, u8, f32)>,
    pub popup: Option<Popup>,
    pub scroll: f32,
    pub hover: Option<Control>,
    pub pressed: Option<Control>,
    pub tip: Option<&'a str>,
    pub tip_alpha: f32,
    pub w: f32,
    pub music: bool,
    pub skip: Option<f64>,
    pub playlist: &'a [PlItemData],
    pub pl_index: usize,
    pub pl_selected: &'a [bool],
    pub playlist_name: &'a str,
    pub pl_show_durations: bool,
    pub pl_hide_missing: bool,
    pub pl_props: Option<usize>,
    pub pl_dock: Option<PlDockView<'a>>,
    pub lib: Option<LibView<'a>>,
    pub nav: Option<NavView>,
    pub pls: Option<PlsView<'a>>,
    pub home: Option<HomeView<'a>>,
}

// ── Layout constants (logical px) ─────────────────────────────────────────────

pub const TOP_H: f32 = 64.0;
/// Top strip height: gradient (64) + room for the OSD pill below the menu button.
pub const TOP_STRIP_H: f32 = 96.0;
pub const BOTTOM_H: f32 = 168.0;
pub const SIDE: f32 = 20.0;
pub const SEEK_FROM_BOTTOM: f32 = 132.0;
pub const ROW_FROM_BOTTOM: f32 = 91.0;
pub const BTN_BOX: f32 = 28.0;
pub const BTN_STEP: f32 = 32.0;
pub const VOL_W: f32 = 90.0;
pub const VOL_GAP: f32 = 7.0;
pub const WIN_BTN_W: f32 = 46.0;
pub const WIN_BTN_H: f32 = 34.0;
pub const BTN_EDGE: f32 = 3.0;
pub const MENU_X: f32 = 8.0 + BTN_BOX / 2.0;
pub const MENU_Y: f32 = 7.0 + BTN_BOX / 2.0;
pub const TITLE_X: f32 = MENU_X + BTN_BOX / 2.0 + 8.0;
pub const TITLE_Y: f32 = MENU_Y - 1.0;
pub const OSD_LEFT: f32 = TITLE_X;
pub const OSD_TOP: f32 = MENU_Y + BTN_BOX / 2.0 + 11.0;
pub const KNOB_INSET: f32 = 7.5;
pub const VOL_MAX: f64 = 130.0;
pub const PAD: f32 = 8.0;
/// Left navigation drawer width (overlay).
pub const NAV_W: f32 = 252.0;
/// Right playlist dock width (cuts the video area, mockup-style).
pub const RIGHT_DOCK_W: f32 = 344.0;
/// Current-playlist dock (mockup right panel): wider than the Playlists
/// manager so rows breathe; still cuts the video area like a dock.
pub const PL_DOCK_W: f32 = 360.0;

pub const SPEEDS: [(f64, &str); 7] = [
    (0.25, "0.25\u{d7}"),
    (0.5, "0.5\u{d7}"),
    (0.75, "0.75\u{d7}"),
    (1.0, "Normal"),
    (1.25, "1.25\u{d7}"),
    (1.5, "1.5\u{d7}"),
    (2.0, "2\u{d7}"),
];

const KNOB_RING: Color = Color::rgb(186, 186, 188);
const TRACK: Color = Color::rgb(190, 184, 180);
const VOL_TRACK: Color = Color::rgb(160, 158, 155);
const TIP_TEXT: Color = Color::rgb(235, 235, 235);
const MENU_BG: Color = Color::rgb(0x2A, 0x2D, 0x33);
const BORDER: Color = Color::rgb(0x3A, 0x3E, 0x46);
const PANEL_TEXT: Color = Color::rgb(236, 236, 238);
const PANEL_DIM: Color = Color::rgb(158, 162, 172);

// ── Accent (Windows accent colour, vivid system accent) ──────────────

/// Accent from the host appearance file (look.json), if present.
/// Checked at most once a second; accent() is called per paint.
fn look_accent() -> Option<Color> {
    use std::sync::Mutex;
    static CACHE: Mutex<Option<(std::time::Instant, Option<Color>)>> = Mutex::new(None);
    let mut cache = CACHE.lock().ok()?;
    if let Some((t, c)) = *cache {
        if t.elapsed() < std::time::Duration::from_secs(1) {
            return c;
        }
    }
    let path = std::env::var_os("RUSTYFILES_LOOK")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::current_exe()
                .ok()?
                .ancestors()
                .nth(3)
                .map(|p| p.join("look.json"))
        });
    let found = path.and_then(|p| std::fs::read_to_string(p).ok()).and_then(|text| {
        let at = text.find("\"accent\"")?;
        let rest = &text[at..];
        let hash = rest.find('#')?;
        let hex = rest.get(hash + 1..hash + 7)?;
        let v = u32::from_str_radix(hex, 16).ok()?;
        Some(Color::rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
    });
    *cache = Some((std::time::Instant::now(), found));
    found
}

pub fn accent() -> Color {
    if let Some(c) = look_accent() {
        return c;
    }
    static A: std::sync::OnceLock<Color> = std::sync::OnceLock::new();
    *A.get_or_init(|| {
        let abgr = reg_dword(
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent",
            "AccentColorMenu",
        )
        .or_else(|| reg_dword(r"Software\Microsoft\Windows\DWM", "AccentColor"));
        let border = match abgr {
            Some(v) => {
                let ch = |c: u32| ((c & 0xFF) as f32 * 0.9 + 223.0 * 0.1).round() as u8;
                Color::rgb(ch(v), ch(v >> 8), ch(v >> 16))
            }
            None => Color::rgb(0, 95, 184),
        };
        system_accent(border)
    })
}

fn system_accent(border: Color) -> Color {
    let (h, s, v) = rgb_to_hsv(border.r as f32 / 255.0, border.g as f32 / 255.0, border.b as f32 / 255.0);
    let s_vivid = if s < 0.12 { s } else { (s * 1.25).clamp(0.65, 1.0) };
    let v_vivid = v.max(0.96);
    let (r, g, b) = hsv_to_rgb(h, (s + s_vivid) / 2.0, (v + v_vivid) / 2.0);
    Color::rgb((r * 255.0).round() as u8, (g * 255.0).round() as u8, (b * 255.0).round() as u8)
}

fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, if max == 0.0 { 0.0 } else { d / max }, max)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0) as u32 % 6 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (r + m, g + m, b + m)
}

// ── Time ──────────────────────────────────────────────────────────────────────

pub fn fmt_time(secs: f64) -> String {
    if !secs.is_finite() || secs < 0.0 {
        return "0:00".into();
    }
    let s = secs as u64;
    let (h, m, sec) = (s / 3600, (s % 3600) / 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m}:{sec:02}")
    }
}

/// Time text split so the ticking part can be right-aligned in a fixed width.
#[derive(Clone)]
pub struct TimeText {
    pub now: String,
    pub rest: String,
    pub space: f32,
    pub rest_w: f32,
}

impl TimeText {
    pub fn width(&self) -> f32 {
        self.space + self.rest_w
    }
}

fn measure_time(g: &Gfx, text: &str, size: f32, weight: i32) -> TimeText {
    let (now, rest) = match text.find(" /") {
        Some(i) => (&text[..i], &text[i..]),
        None => (text, ""),
    };
    let mut widest = ('0', 0.0f32);
    for c in '0'..='9' {
        let w = g.text_w(&c.to_string(), size, weight);
        if w > widest.1 {
            widest = (c, w);
        }
    }
    let subst: String = now.chars().map(|c| if c.is_ascii_digit() { widest.0 } else { c }).collect();
    let space = g.text_w(&subst, size, weight);
    let rest_w = if rest.is_empty() { 0.0 } else { g.text_w(rest, size, weight) };
    TimeText { now: now.to_owned(), rest: rest.to_owned(), space, rest_w }
}

fn draw_time(g: &mut Gfx, x: f32, cy: f32, t: &TimeText, size: f32, weight: i32, col: Color) {
    g.text(x + t.space, cy, &t.now, size, weight, col, Align::Right);
    if !t.rest.is_empty() {
        g.text(x + t.space, cy, &t.rest, size, weight, col, Align::Left);
    }
}

// ── Control row layout (MPC-style arrangement) ────────────────────────

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowLayout {
    pub play: f32,
    pub prev: f32,
    pub next: f32,
    pub time_x: f32,
    pub mute: f32,
    pub vol_x: Option<f32>,
    pub rotate: Option<f32>,
    pub mirror: Option<f32>,
    pub repeat: f32,
    pub captions: Option<f32>,
    pub ontop: f32,
    pub speed: f32,
    pub playlist: f32,
    pub fullscreen: f32,
}

pub fn row_layout(left: f32, right: f32, time_w: f32, music: bool) -> RowLayout {
    let half = BTN_BOX / 2.0;

    // Center transport: previous - play/pause - next.
    let play = (left + right) / 2.0;
    let prev = play - BTN_STEP;
    let next = play + BTN_STEP;

    // Right group: playlist - repeat - subtitles - speed - fullscreen
    // (music has no subtitle button).
    let fullscreen = right - SIDE - half;
    let speed = fullscreen - BTN_STEP;
    let captions = if music { None } else { Some(speed - BTN_STEP) };
    let repeat = captions.unwrap_or(speed) - BTN_STEP;
    let playlist = repeat - BTN_STEP;

    // Mute + volume slider just left of the right group, when they fit
    // clear of the center transport.
    let vol_candidate = playlist - half - 12.0 - VOL_W;
    let m = vol_candidate - VOL_GAP - half;
    let (mute, vol_x) = if m - half >= next + half + 14.0 {
        (m, Some(vol_candidate))
    } else {
        (playlist - BTN_STEP, None)
    };

    // Left group: rotate - mirror - always on top, then the time text
    // (music: always on top only). On narrow windows where the time would
    // collide with the center transport, rotate/mirror drop out first.
    let first = left + SIDE + half;
    let (rotate, mirror, ontop, time_x) = if music {
        (None, None, first, first + half + 10.0)
    } else {
        let ontop = first + 2.0 * BTN_STEP;
        let time_x = ontop + half + 10.0;
        if time_x + time_w <= prev - half - 10.0 {
            (Some(first), Some(first + BTN_STEP), ontop, time_x)
        } else {
            (None, None, first, first + half + 10.0)
        }
    };

    RowLayout {
        play,
        prev,
        next,
        time_x,
        mute,
        vol_x,
        rotate,
        mirror,
        repeat,
        captions,
        ontop,
        speed,
        playlist,
        fullscreen,
    }
}
#[derive(Clone)]
pub struct Layout {
    pub w: f32,
    pub music: bool,
    pub time: TimeText,
    pub row: RowLayout,
    pub seek_y: f32,
    pub row_y: f32,
    pub seek_l: f32,
    pub seek_r: f32,
    pub k0: f32,
    pub kw: f32,
    /// Info chips above the seek bar: (label, x, w, is_decoder).
    pub chips: Vec<(String, f32, f32, bool)>,
}

pub fn mouse_action_label(code: u8) -> &'static str {
    match code {
        1 => "Play/Pause",
        2 => "Fullscreen",
        3 => "Player Menu",
        4 => "Mute",
        5 => "Stop",
        6 => "Playlist",
        7 => "Previous",
        8 => "Next",
        _ => "None",
    }
}

pub fn codec_label(codec: &str) -> String {
    match codec.to_lowercase().as_str() {
        "h264" => "H.264".into(),
        "hevc" => "HEVC".into(),
        "vp9" => "VP9".into(),
        "vp8" => "VP8".into(),
        "av1" => "AV1".into(),
        "mpeg4" => "MPEG-4".into(),
        "mpeg2video" => "MPEG-2".into(),
        "aac" => "AAC".into(),
        "mp3" => "MP3".into(),
        "flac" => "FLAC".into(),
        "opus" => "Opus".into(),
        "vorbis" => "Vorbis".into(),
        "ac3" => "AC-3".into(),
        "eac3" => "E-AC-3".into(),
        "dts" => "DTS".into(),
        "truehd" => "TrueHD".into(),
        "" => String::new(),
        other => other.to_uppercase(),
    }
}

pub fn decoder_label(hwdec_current: &str) -> &'static str {
    match hwdec_current {
        "d3d11va" => "D3D11VA",
        "d3d11va-copy" => "D3D11VA copy",
        "dxva2" => "DXVA2",
        "dxva2-copy" => "DXVA2 copy",
        _ => "Software",
    }
}

/// Bottom-strip layout for client width `snap.w` (coordinates are strip-local).
pub fn bottom_layout(g: &Gfx, snap: &Snapshot) -> Layout {
    let w = snap.w.max(1.0);
    let time_text = format!("{} / {}", fmt_time(snap.pos), fmt_time(snap.duration));
    let time = measure_time(g, &time_text, 14.5, W_SEMI);
    let time_w = time.width();
    let row = row_layout(0.0, w, time_w, snap.music);
    let mut chips: Vec<(String, f32, f32, bool)> = Vec::new();
    if !snap.idle && !snap.music && snap.info.width > 0 {
        let info = snap.info;
        let mut labels: Vec<String> = Vec::new();
        if snap.settings.status_video_info {
            labels.push(format!("{}x{}", info.width, info.height));
            let vc = codec_label(&info.video_codec);
            if !vc.is_empty() {
                labels.push(vc);
            }
            if info.fps > 0.0 {
                labels.push(format!("{:.3} fps", info.fps));
            }
            if info.video_bitrate > 0 {
                labels.push(format!("{:.1} Mbps", info.video_bitrate as f64 / 1_000_000.0));
            }
        }
        let ac = codec_label(&info.audio_codec);
        if snap.settings.status_audio_info && !ac.is_empty() {
            let ch = match info.audio_channels {
                1 => " mono",
                2 => " stereo",
                6 => " 5.1",
                8 => " 7.1",
                _ => "",
            };
            labels.push(format!("{ac}{ch}"));
        }
        let dec = format!("{} \u{25be}", decoder_label(snap.hwdec_current));
        let dec_w = g.text_w(&dec, 12.0, W_SEMI) + 24.0;
        let mut x = SIDE;
        for label in labels {
            let cw = g.text_w(&label, 12.0, W_REG) + 22.0;
            if x + cw > w - SIDE - dec_w - 12.0 {
                break;
            }
            chips.push((label, x, cw, false));
            x += cw + 8.0;
        }
        chips.push((dec, w - SIDE - dec_w, dec_w, true));
    }
    let seek_l = SIDE;
    let seek_r = w - SIDE;
    Layout {
        w,
        music: snap.music,
        time,
        row,
        seek_y: BOTTOM_H - SEEK_FROM_BOTTOM,
        row_y: BOTTOM_H - ROW_FROM_BOTTOM,
        seek_l,
        seek_r,
        k0: seek_l + KNOB_INSET,
        kw: (seek_r - seek_l) - 2.0 * KNOB_INSET,
        chips,
    }
}

// ── Hit testing ───────────────────────────────────────────────────────────────

/// Top strip hit test (local logical coords). `w` is the client width.
pub fn hit_top(w: f32, fullscreen: bool, maximized: bool, lx: f32, ly: f32) -> Option<Control> {
    if !fullscreen {
        let bx0 = w - WIN_BTN_W * 3.0;
        if lx >= bx0 && lx < w {
            let y_min = if maximized { 0.0 } else { BTN_EDGE };
            if ly >= y_min && ly < WIN_BTN_H {
                let k = ((lx - bx0) / WIN_BTN_W).floor() as i32;
                return Some(match k {
                    0 => Control::WinMin,
                    1 => Control::WinMax,
                    _ => Control::WinClose,
                });
            }
        }
    }
    if (lx - MENU_X).abs() <= BTN_STEP / 2.0 && (ly - MENU_Y).abs() <= 17.0 {
        return Some(Control::Menu);
    }
    if ly >= 0.0 && ly <= TOP_H && lx >= 0.0 && lx < w - if fullscreen { 0.0 } else { WIN_BTN_W * 3.0 } {
        return Some(Control::TitleDrag);
    }
    None
}

/// Bottom strip hit test (local logical coords).
pub fn hit_bottom(lay: &Layout, fullscreen: bool, lx: f32, ly: f32) -> Option<Control> {
    let row = &lay.row;
    let half = BTN_STEP / 2.0;

    for (_, x, cw, is_dec) in &lay.chips {
        if *is_dec && lx >= *x && lx < x + cw && ly >= BOTTOM_H - 38.0 && ly < BOTTOM_H - 6.0 {
            return Some(Control::DecoderChip);
        }
    }

    // Seek bar
    if lx >= lay.seek_l && lx <= lay.seek_r && (ly - lay.seek_y).abs() <= 10.0 {
        return Some(Control::Seek);
    }

    if (ly - lay.row_y).abs() <= 17.0 {
        let near = |cx: f32| (lx - cx).abs() <= half;
        if near(row.play) {
            return Some(Control::Play);
        }
        if near(row.prev) {
            return Some(Control::Prev);
        }
        if near(row.next) {
            return Some(Control::Next);
        }
        if near(row.mute) {
            return Some(Control::Mute);
        }
        if let Some(rx) = row.rotate {
            if near(rx) {
                return Some(Control::Rotate);
            }
        }
        if let Some(mx) = row.mirror {
            if near(mx) {
                return Some(Control::Mirror);
            }
        }
        if near(row.repeat) {
            return Some(Control::Repeat);
        }
        if let Some(cx) = row.captions {
            if near(cx) {
                return Some(Control::Captions);
            }
        }
        if near(row.ontop) {
            return Some(Control::OnTop);
        }
        if near(row.speed) {
            return Some(Control::Speed);
        }
        if near(row.playlist) {
            return Some(Control::Playlist);
        }
        if near(row.fullscreen) {
            return Some(Control::Fullscreen);
        }
        if let Some(space) = row.vol_x {
            if lx >= space - VOL_GAP && lx <= space + VOL_W + 8.0 {
                return Some(Control::Volume);
            }
        }
    }
    if fullscreen && lx >= row.fullscreen - half && ly >= lay.seek_y + 10.0 {
        return Some(Control::Fullscreen);
    }
    None
}

/// Tooltip text for a hovered control.
pub fn tip_for(c: Control, paused: bool, muted: bool, maximized: bool, repeat_mode: u8) -> Option<String> {
    Some(match c {
        Control::Menu => "Menu".into(),
        Control::WinMin => "Minimize".into(),
        Control::WinMax => if maximized { "Restore Down".into() } else { "Maximize".into() },
        Control::WinClose => "Close".into(),
        Control::Play => if paused { "Play (Space)".into() } else { "Pause (Space)".into() },
        Control::Prev => "Previous (PageUp)".into(),
        Control::Next => "Next (PageDown)".into(),
        Control::Mute => if muted { "Unmute (M)".into() } else { "Mute (M)".into() },
        Control::Rotate => "Rotate 90\u{b0} (R) \u{b7} right-click: the other way".into(),
        Control::Mirror => "Mirror".into(),
        Control::Repeat => match repeat_mode {
            1 => "Repeat playlist (L) - click for repeat one".into(),
            2 => "Repeat one (L) - click for shuffle".into(),
            3 => "Shuffle (L) - click to turn off".into(),
            _ => "Repeat off (L) - click for repeat playlist".into(),
        },
        Control::Captions => "Subtitles".into(),
        Control::OnTop => "Always on top".into(),
        Control::Speed => "Playback speed".into(),
        Control::Playlist => "Playlist (Ctrl+7)".into(),
        Control::Fullscreen => "Full screen (Enter)".into(),
        Control::DecoderChip => "Decoder - click to change".into(),
        _ => return None,
    })
}

/// Cursor kind wanted over a control: 0 arrow, 1 hand, 2 horizontal resize.
pub fn cursor_for(c: Control) -> u8 {
    match c {
        Control::Seek | Control::Volume => 2,
        Control::TitleDrag | Control::PopupRow(_) => 0,
        _ => 1,
    }
}

// ── Small drawing helpers ─────────────────────────────────────────────────────

fn white_a(a: u8) -> Color {
    Color::rgba(255, 255, 255, a)
}

fn black_a(a: f32) -> Color {
    Color::black(a.clamp(0.0, 255.0) as u8)
}

fn shadow(g: &mut Gfx, x: f32, y: f32, w: f32, h: f32, r: f32, alpha: f32) {
    for (e, a) in [(4.0f32, 14.0f32), (2.5, 26.0), (1.0, 40.0)] {
        g.fill_rect(x - e, y - e, w + 2.0 * e, h + 2.0 * e, black_a(a * alpha), r + e);
    }
}

fn glass_box(g: &mut Gfx, x: f32, y: f32, w: f32, h: f32, r: f32, alpha: f32) {
    shadow(g, x, y, w, h, r, alpha * 0.6);
    g.fill_rect(x, y, w, h, Color::rgba(MENU_BG.r, MENU_BG.g, MENU_BG.b, (245.0 * alpha) as u8), r);
    g.stroke_rect(x + 0.5, y + 0.5, w - 1.0, h - 1.0, (r - 0.5).max(0.0), BORDER.mul(alpha), 1.0);
}

fn tip_frame(g: &mut Gfx, x: f32, y: f32, w: f32, h: f32, alpha: f32) {
    glass_box(g, x, y, w, h, 5.0, alpha);
}

fn draw_tooltip(g: &mut Gfx, screen_w: f32, cx: f32, anchor_top: f32, anchor_bottom: f32, text: &str, above: bool, alpha: f32) {
    if alpha <= 0.0 {
        return;
    }
    let tw = g.text_w(text, 12.5, W_REG) + 18.0;
    let th = 25.0;
    let x = (cx - tw / 2.0).min(screen_w - 6.0 - tw).max(6.0).round();
    let y = if above { anchor_top - 6.0 - th } else { anchor_bottom + 6.0 }.round();
    tip_frame(g, x, y, tw, th, alpha);
    g.text(x + tw / 2.0, y + th / 2.0, text, 12.5, W_REG, TIP_TEXT.mul(alpha), Align::Center);
}

fn button_bg(g: &mut Gfx, c: (f32, f32), snap: &Snapshot, ctl: Control) {
    let hov = snap.hover == Some(ctl);
    let press = snap.pressed == Some(ctl) && hov;
    if hov || press {
        let a = if press { 13 } else { 6 };
        g.fill_rect(c.0 - BTN_BOX / 2.0, c.1 - BTN_BOX / 2.0, BTN_BOX, BTN_BOX, white_a(a), 8.0);
    }
}

fn lit_bg(g: &mut Gfx, c: (f32, f32)) {
    g.fill_rect(c.0 - BTN_BOX / 2.0, c.1 - BTN_BOX / 2.0, BTN_BOX, BTN_BOX, white_a(13), 8.0);
}

// ── Icons (vector shapes) ───────────────────────────

const K: f32 = 0.92;
const SW: f32 = 1.35;
const ROUND: f32 = 2.08;

fn rounded_outline(pts: &[(f32, f32)], r: f32) -> Vec<(f32, f32)> {
    rounded_outline_each(pts, &vec![r; pts.len()])
}

fn rounded_outline_each(pts: &[(f32, f32)], radii: &[f32]) -> Vec<(f32, f32)> {
    let mut v: Vec<(f32, f32)> = Vec::new();
    let mut rs: Vec<f32> = Vec::new();
    for (&q, &r) in pts.iter().zip(radii) {
        if v.last().map_or(true, |l| (l.0 - q.0).hypot(l.1 - q.1) > 0.05) {
            v.push(q);
            rs.push(r);
        }
    }
    if v.len() > 1 && (v[0].0 - v[v.len() - 1].0).hypot(v[0].1 - v[v.len() - 1].1) <= 0.05 {
        v.pop();
        rs.pop();
    }
    let n = v.len();
    if n < 3 {
        return v;
    }
    let mut out = Vec::with_capacity(n * 7);
    for i in 0..n {
        let (a, b, d) = (v[(i + n - 1) % n], v[i], v[(i + 1) % n]);
        let (l1, l2) = ((a.0 - b.0).hypot(a.1 - b.1), (d.0 - b.0).hypot(d.1 - b.1));
        let rr = rs[i].min(l1 * 0.45).min(l2 * 0.45);
        let p1 = (b.0 + (a.0 - b.0) * rr / l1, b.1 + (a.1 - b.1) * rr / l1);
        let p2 = (b.0 + (d.0 - b.0) * rr / l2, b.1 + (d.1 - b.1) * rr / l2);
        for k in 0..=6 {
            let s = k as f32 / 6.0;
            let (u, w) = ((1.0 - s) * (1.0 - s), 2.0 * s * (1.0 - s));
            out.push((u * p1.0 + w * b.0 + s * s * p2.0, u * p1.1 + w * b.1 + s * s * p2.1));
        }
    }
    out
}

fn kpoly(g: &mut Gfx, c: (f32, f32), pts: &[(f32, f32)], col: Color, w: f32) {
    let v: Vec<(f32, f32)> = pts.iter().map(|&(x, y)| (c.0 + x * K, c.1 + y * K)).collect();
    g.polyline(&v, col, w);
}

fn kclosed(g: &mut Gfx, c: (f32, f32), pts: &[(f32, f32)], col: Color, w: f32) {
    let mut v: Vec<(f32, f32)> = pts.iter().map(|&(x, y)| (c.0 + x * K, c.1 + y * K)).collect();
    if let Some(&first) = v.first() {
        v.push(first);
    }
    g.polyline(&v, col, w);
}

fn kfill_round(g: &mut Gfx, c: (f32, f32), pts: &[(f32, f32)], r: f32, col: Color) {
    let v: Vec<(f32, f32)> = rounded_outline(pts, r).iter().map(|&(x, y)| (c.0 + x * K, c.1 + y * K)).collect();
    g.fill_poly(&v, col);
}

fn icon_play_pause(g: &mut Gfx, c: (f32, f32), col: Color, k: f32) {
    if k >= 0.5 {
        kfill_round(g, c, &[(-4.5, -7.5), (7.5, 0.0), (-4.5, 7.5)], ROUND, col);
    } else {
        kfill_round(g, c, &[(-4.8, -6.5), (-2.2, -6.5), (-2.2, 6.5), (-4.8, 6.5)], ROUND, col);
        kfill_round(g, c, &[(2.2, -6.5), (4.8, -6.5), (4.8, 6.5), (2.2, 6.5)], ROUND, col);
    }
}

fn icon_step(g: &mut Gfx, c: (f32, f32), col: Color, dir: f32) {
    let (b0, b1) = (7.2 * dir, 4.6 * dir);
    kfill_round(
        g,
        c,
        &[(b0.min(b1), -6.5), (b0.max(b1), -6.5), (b0.max(b1), 6.5), (b0.min(b1), 6.5)],
        ROUND,
        col,
    );
    kfill_round(g, c, &[(-6.8 * dir, -6.8), (3.2 * dir, 0.0), (-6.8 * dir, 6.8)], ROUND, col);
}

fn icon_prev(g: &mut Gfx, c: (f32, f32), col: Color) {
    icon_step(g, c, col, -1.0);
}

fn icon_next(g: &mut Gfx, c: (f32, f32), col: Color) {
    icon_step(g, c, col, 1.0);
}

fn icon_volume(g: &mut Gfx, c: (f32, f32), col: Color, big: f32, mute: f32) {
    let c = (c.0 - 3.0 * K, c.1);
    // Speaker body (rounded polygon).
    let v: Vec<(f32, f32)> = rounded_outline(
        &[(-6.5, -3.2), (-3.0, -3.2), (1.8, -7.5), (1.8, 7.5), (-3.0, 3.2), (-6.5, 3.2)],
        1.2,
    )
    .iter()
    .map(|&(x, y)| (c.0 + x * K, c.1 + y * K))
    .collect();
    g.fill_poly(&v, col);

    let k = mute.clamp(0.0, 1.0);
    let (cx, turn) = (7.75f32, std::f32::consts::FRAC_PI_2);
    let turned = |pts: &[(f32, f32)], a: f32| -> Vec<(f32, f32)> {
        let (sn, cs) = a.sin_cos();
        pts.iter()
            .map(|&(x, y)| (cx + (x - cx) * cs - y * sn, (x - cx) * sn + y * cs))
            .collect()
    };
    if k < 1.0 {
        let arc = |r: f32, span: f32| -> Vec<(f32, f32)> {
            (-4..=4)
                .map(|i| {
                    let a = (i as f32) * 11.0_f32.to_radians() * span;
                    (1.5 + r * a.cos(), r * a.sin())
                })
                .collect()
        };
        let wc = col.mul(1.0 - k);
        kpoly(g, c, &turned(&arc(5.0, 1.0), -turn * k), wc, SW);
        let big = big.clamp(0.0, 1.0);
        if big > 0.0 {
            let span = 5.0 / 9.0 + 4.0 / 9.0 * big;
            kpoly(g, c, &turned(&arc(9.0, span), -turn * k), wc.mul((big * 2.5).min(1.0)), SW);
        }
    }
    if k > 0.0 {
        let xc = col.mul(k);
        let a = turn * (1.0 - k);
        kpoly(g, c, &turned(&[(5.0, -3.5), (10.5, 3.5)], a), xc, SW);
        kpoly(g, c, &turned(&[(5.0, 3.5), (10.5, -3.5)], a), xc, SW);
    }
}

fn icon_shuffle(g: &mut Gfx, c: (f32, f32), col: Color) {
    g.line(c.0 - 8.0, c.1 - 5.0, c.0 + 3.0, c.1 + 5.0, col, 1.7);
    g.line(c.0 + 3.0, c.1 + 5.0, c.0 + 8.0, c.1 + 5.0, col, 1.7);
    g.line(c.0 + 5.0, c.1 + 2.0, c.0 + 8.0, c.1 + 5.0, col, 1.7);
    g.line(c.0 + 5.0, c.1 + 8.0, c.0 + 8.0, c.1 + 5.0, col, 1.7);
    g.line(c.0 - 8.0, c.1 + 5.0, c.0 + 3.0, c.1 - 5.0, col, 1.7);
    g.line(c.0 + 3.0, c.1 - 5.0, c.0 + 8.0, c.1 - 5.0, col, 1.7);
    g.line(c.0 + 5.0, c.1 - 8.0, c.0 + 8.0, c.1 - 5.0, col, 1.7);
    g.line(c.0 + 5.0, c.1 - 2.0, c.0 + 8.0, c.1 - 5.0, col, 1.7);
}

fn icon_repeat(g: &mut Gfx, c: (f32, f32), col: Color) {
    kpoly(g, c, &[(-8.0, 2.0), (-8.0, -2.0), (-5.0, -5.0), (6.0, -5.0)], col, SW);
    kpoly(g, c, &[(3.5, -7.5), (6.0, -5.0), (3.5, -2.5)], col, SW);
    kpoly(g, c, &[(8.0, -2.0), (8.0, 2.0), (5.0, 5.0), (-6.0, 5.0)], col, SW);
    kpoly(g, c, &[(-3.5, 2.5), (-6.0, 5.0), (-3.5, 7.5)], col, SW);
}

fn icon_captions(g: &mut Gfx, c: (f32, f32), col: Color) {
    let (w, h) = (18.0 * K, 13.0 * K);
    g.stroke_rect(c.0 - w / 2.0, c.1 - h / 2.0, w, h, 2.0, col, SW);
    kpoly(g, c, &[(-5.0, -1.0), (-1.5, -1.0)], col, SW);
    kpoly(g, c, &[(1.5, -1.0), (5.0, -1.0)], col, SW);
    kpoly(g, c, &[(-5.0, 2.5), (2.0, 2.5)], col, SW);
}

fn icon_compact(g: &mut Gfx, c: (f32, f32), col: Color) {
    let (w, h) = (17.0 * K, 13.0 * K);
    g.stroke_rect(c.0 - w / 2.0, c.1 - h / 2.0, w, h, 1.5, col, SW);
    g.fill_rect(c.0 + 0.5 * K, c.1 - 0.5 * K, 6.0 * K, 4.5 * K, col, 0.5);
}

fn icon_fullscreen(g: &mut Gfx, c: (f32, f32), col: Color) {
    kpoly(g, c, &[(-6.5, 6.5), (6.5, -6.5)], col, SW);
    kpoly(g, c, &[(6.5, -1.5), (6.5, -6.5), (1.5, -6.5)], col, SW);
    kpoly(g, c, &[(-6.5, 1.5), (-6.5, 6.5), (-1.5, 6.5)], col, SW);
}

fn icon_rotate(g: &mut Gfx, c: (f32, f32), col: Color) {
    let c = (c.0, c.1 - 1.5 * K);
    g.stroke_rect(c.0 - 7.5 * K, c.1, 7.0 * K, 8.0 * K, 1.5, col, SW);
    let (ox, oy, r) = (0.5f32, 1.5f32, 6.5f32);
    let arc: Vec<(f32, f32)> = (0..=16)
        .map(|i| {
            let a = (225.0 + 130.0 * i as f32 / 16.0).to_radians();
            (ox + r * a.cos(), oy + r * a.sin())
        })
        .collect();
    kpoly(g, c, &arc, col, SW);
    let (ex, ey) = *arc.last().unwrap();
    kpoly(g, c, &[(ex - 2.8, ey - 2.2), (ex, ey + 0.6), (ex + 2.6, ey - 2.4)], col, SW);
}

fn icon_mirror(g: &mut Gfx, c: (f32, f32), col: Color) {
    for i in 0..4 {
        let y0 = -8.0 + i as f32 * 4.5;
        kpoly(g, c, &[(0.0, y0), (0.0, y0 + 2.2)], col, SW);
    }
    let v = vec![
        (c.0 - 2.5 * K, c.1 - 6.0 * K),
        (c.0 - 2.5 * K, c.1 + 6.0 * K),
        (c.0 - 8.5 * K, c.1 + 6.0 * K),
    ];
    g.fill_poly(&v, col);
    kclosed(g, c, &[(2.5, -6.0), (2.5, 6.0), (8.5, 6.0)], col, SW);
}

fn icon_speed(g: &mut Gfx, c: (f32, f32), col: Color) {
    let c = (c.0, c.1 + 1.5 * K);
    let r = 8.0f32;
    let dial: Vec<(f32, f32)> = (0..=24)
        .map(|i| {
            let a = (135.0 + 270.0 * i as f32 / 24.0).to_radians();
            (r * a.cos(), r * a.sin())
        })
        .collect();
    kpoly(g, c, &dial, col, SW);
    let n = (-50.0f32).to_radians();
    kpoly(g, c, &[(0.0, 0.0), (5.5 * n.cos(), 5.5 * n.sin())], col, SW + 0.15);
    g.fill_circle(c.0, c.1, 1.7 * K, col);
}

fn icon_playlist(g: &mut Gfx, c: (f32, f32), col: Color) {
    for (i, dy) in [-6.0f32, 0.0, 6.0].iter().enumerate() {
        let x0 = if i == 0 { c.0 - 1.0 } else { c.0 - 8.0 };
        g.line(x0, c.1 + dy, c.0 + 8.0, c.1 + dy, col, 1.6);
    }
    kfill_round(g, c, &[(-8.5, -9.0), (-8.5, -3.0), (-3.5, -6.0)], 1.2, col);
}

fn draw_knob(g: &mut Gfx, cx: f32, cy: f32, hot: bool, accent: Color) {
    let (ring, dot) = if hot { (7.5, 4.6) } else { (6.5, 3.9) };
    g.fill_circle(cx, cy + 1.0, ring + 0.8, Color::black(80));
    g.fill_circle(cx, cy, ring, KNOB_RING);
    g.fill_circle(cx, cy, dot, accent);
}

fn skip_label(secs: f64) -> String {
    let sign = if secs < 0.0 { "\u{2212}" } else { "+" };
    let a = secs.abs().round();
    if a < 60.0 {
        format!("{sign}{a}")
    } else {
        format!("{sign}{}", fmt_time(a))
    }
}

// ── Top bar ───────────────────────────────────────────────────────────────────

pub fn draw_top(g: &mut Gfx, snap: &Snapshot) {
    let w = snap.w;
    g.eased_shade(0.0, 0.0, w, TOP_H, 0.30, true);

    let accent = accent();
    let white = Color::WHITE;

    // Menu button (hamburger) with soft glow, like the filename beside it.
    let mc = (MENU_X, MENU_Y);
    if matches!(snap.popup, Some(Popup::Menu) | Some(Popup::Nav)) {
        lit_bg(g, mc);
    }
    button_bg(g, mc, snap, Control::Menu);
    let hamburger = |g: &mut Gfx, dx: f32, dy: f32, col: Color| {
        for off in [-4.5f32, 0.0, 4.5] {
            g.line(mc.0 - 7.0 + dx, mc.1 + off + dy, mc.0 + 7.0 + dx, mc.1 + off + dy, col, SW);
        }
    };
    for (r, a) in [(2.0f32, 26.0f32), (1.0, 64.0)] {
        for k in 0..8 {
            let ang = k as f32 * std::f32::consts::FRAC_PI_4;
            hamburger(g, ang.cos() * r, ang.sin() * r, Color::black(a as u8));
        }
    }
    hamburger(g, 1.0, 1.0, Color::black(110));
    hamburger(g, 0.0, 0.0, white);

    // Filename.
    let title: &str = if snap.idle || snap.title.is_empty() { "RustMPC" } else { snap.title };
    let right_limit = if snap.fullscreen { w - 20.0 } else { w - WIN_BTN_W * 3.0 - 10.0 };
    let room = (right_limit - TITLE_X).max(10.0);
    g.push_clip(TITLE_X, 0.0, room, TOP_H);
    let elided = g.elide(title, 14.5, W_SEMI, room - 2.0);
    g.glow_text(TITLE_X, TITLE_Y, &elided, 14.5, W_SEMI, white, 1.0);
    g.pop_clip();

    // Window buttons: glossy glass tiles (min / max / close).
    if !snap.fullscreen {
        let bx0 = w - WIN_BTN_W * 3.0;
        for k in 0..3 {
            let ctl = match k {
                0 => Control::WinMin,
                1 => Control::WinMax,
                _ => Control::WinClose,
            };
            let x = bx0 + k as f32 * WIN_BTN_W;
            let c = (x + WIN_BTN_W / 2.0, WIN_BTN_H / 2.0);
            let hov = snap.hover == Some(ctl);
            let press = snap.pressed == Some(ctl) && hov;
            // Rounded glass tile inside the hit cell.
            let (tw, th, r) = (34.0f32, 26.0f32, 9.0f32);
            let tx = c.0 - tw / 2.0;
            let ty = 4.0 + (WIN_BTN_H - 8.0 - th) / 2.0;
            if k == 2 {
                if hov || press {
                    let (c1, c2) = if press {
                        (Color::rgb(196, 44, 60), Color::rgb(156, 26, 44))
                    } else {
                        (Color::rgb(255, 98, 106), Color::rgb(222, 40, 66))
                    };
                    shadow(g, tx, ty, tw, th, r, 0.5);
                    g.fill_grad(tx, ty, tw, th, r, c1, c2, true);
                    g.fill_grad(tx + 2.0, ty + 1.0, tw - 4.0, th * 0.46, r - 1.0, white_a(if press { 28 } else { 76 }), white_a(0), true);
                    g.stroke_rect(tx + 0.5, ty + 0.5, tw - 1.0, th - 1.0, r - 0.5, Color::rgba(255, 208, 212, if press { 110 } else { 176 }), 1.0);
                } else {
                    g.fill_grad(tx, ty, tw, th, r, white_a(18), white_a(7), true);
                    g.stroke_rect(tx + 0.5, ty + 0.5, tw - 1.0, th - 1.0, r - 0.5, white_a(34), 1.0);
                    g.fill_rect(tx + r * 0.8, ty + 1.0, tw - r * 1.6, 1.0, white_a(26), 0.5);
                }
            } else if hov || press {
                let (c1, c2) = if press {
                    (Color::rgb(72, 112, 228), Color::rgb(96, 66, 216))
                } else {
                    (Color::rgb(92, 132, 252), Color::rgb(120, 84, 246))
                };
                shadow(g, tx, ty, tw, th, r, 0.5);
                g.fill_grad(tx, ty, tw, th, r, c1, c2, true);
                g.fill_grad(tx + 2.0, ty + 1.0, tw - 4.0, th * 0.46, r - 1.0, white_a(if press { 34 } else { 72 }), white_a(0), true);
                g.stroke_rect(tx + 0.5, ty + 0.5, tw - 1.0, th - 1.0, r - 0.5, Color::rgba(198, 210, 255, if press { 120 } else { 184 }), 1.0);
            } else {
                g.fill_grad(tx, ty, tw, th, r, white_a(16), white_a(6), true);
                g.stroke_rect(tx + 0.5, ty + 0.5, tw - 1.0, th - 1.0, r - 0.5, white_a(30), 1.0);
                g.fill_rect(tx + r * 0.8, ty + 1.0, tw - r * 1.6, 1.0, white_a(24), 0.5);
            }
            let sc = white.mul(if press { 0.86 } else { 1.0 });
            let sw = 1.35;
            match k {
                0 => g.line(c.0 - 5.0, c.1, c.0 + 5.0, c.1, sc, sw),
                1 => {
                    if snap.maximized {
                        g.stroke_rect(c.0 - 5.0, c.1 - 2.0, 7.0, 7.0, 0.0, sc, sw);
                        g.polyline(
                            &[
                                (c.0 - 2.0, c.1 - 2.0),
                                (c.0 - 2.0, c.1 - 5.0),
                                (c.0 + 5.0, c.1 - 5.0),
                                (c.0 + 5.0, c.1 + 2.0),
                                (c.0 + 2.0, c.1 + 2.0),
                            ],
                            sc,
                            sw,
                        );
                    } else {
                        g.stroke_rect(c.0 - 5.0, c.1 - 5.0, 10.0, 10.0, 0.0, sc, sw);
                    }
                }
                _ => {
                    g.line(c.0 - 5.0, c.1 - 5.0, c.0 + 5.0, c.1 + 5.0, sc, sw);
                    g.line(c.0 - 5.0, c.1 + 5.0, c.0 - 5.0 + 10.0, c.1 - 5.0, sc, sw);
                }
            }
            // Tooltip below the button.
            if hov {
                if let Some(tip) = snap.tip {
                    let alpha = snap.tip_alpha;
                    let tw = g.text_w(tip, 12.5, W_REG) + 18.0;
                    let th = 25.0;
                    let tx = (c.0 - tw / 2.0).min(w - 6.0 - tw).max(6.0).round();
                    let ty = (WIN_BTN_H + 6.0).round();
                    tip_frame(g, tx, ty, tw, th, alpha);
                    g.text(tx + tw / 2.0, ty + th / 2.0, tip, 12.5, W_REG, TIP_TEXT.mul(alpha), Align::Center);
                }
            }
        }
    }
    // Menu button tooltip (below).
    if snap.hover == Some(Control::Menu) {
        if let Some(tip) = snap.tip {
            draw_tooltip(g, w, mc.0, 0.0, mc.1 + BTN_BOX / 2.0, tip, false, snap.tip_alpha);
        }
    }

    // OSD pill (volume / toast), below the menu button, lined up with the title.
    if let Some(label) = snap.osd {
        draw_osd(g, label, snap.osd_frac, snap.osd_volume, snap.muted, 1.0, accent, snap.settings.osd_font_size as f32);
    }
}

fn draw_osd(g: &mut Gfx, label: &str, frac: Option<f32>, volume: bool, muted: bool, alpha: f32, accent: Color, font: f32) {
    let (x, y) = (OSD_LEFT, OSD_TOP);
    let white = Color::WHITE.mul(alpha);
    if volume {
        let fs = (font - 1.0).max(10.0);
        let lw = g.text_w(label, fs, W_SEMI);
        let w = (lw + 66.0).max(116.0).round();
        let h = font + 24.0;
        glass_box(g, x, y, w, h, 8.0, alpha);
        let mute_k = if muted || frac.unwrap_or(1.0) <= 0.0 { 1.0 } else { 0.0 };
        let big = if frac.unwrap_or(0.0) >= (40.0 / VOL_MAX) as f32 { 1.0 } else { 0.0 };
        icon_volume(g, (x + 26.0, y + h / 2.0 - 3.0), white, big, mute_k);
        g.text(x + w - 16.0, y + h / 2.0 - 3.0, label, fs, W_SEMI, white, Align::Right);
        if let Some(f) = frac {
            let (bl, br, bt) = (x + 14.0, x + w - 14.0, y + h - 10.0);
            g.fill_pill(bl, bt, br - bl, 4.0, white_a((22.0 * alpha) as u8));
            let iw = (br - bl) - 2.0;
            let f = f.clamp(0.0, 1.0);
            let fill = (iw * f).max(if f > 0.0 { 2.0 } else { 0.0 });
            if fill > 0.0 {
                g.fill_pill(bl + 1.0, bt + 1.0, fill, 2.0, accent.mul(alpha));
            }
        }
    } else {
        let fs = (font - 4.0).max(10.0);
        let lw = g.text_w(label, fs, W_SEMI);
        let w = (lw + 44.0).max(96.0).round();
        let h = font + 20.0;
        glass_box(g, x, y, w, h, 8.0, alpha);
        g.fill_circle(x + 17.0, y + h / 2.0, 3.0, accent.mul(alpha));
        g.text(x + 28.0, y + h / 2.0, label, fs, W_SEMI, white, Align::Left);
    }
}

// ── Bottom bar ────────────────────────────────────────────────────────────────

pub fn draw_bottom(g: &mut Gfx, snap: &Snapshot, lay: &Layout) {
    let w = lay.w;
    let accent = accent();
    let white = Color::WHITE;
    let row_y = lay.row_y;
    let seek_y = lay.seek_y;
    let row = &lay.row;

    g.eased_shade(0.0, 0.0, w, BOTTOM_H, 175.0 / 255.0, false);

    // Info chips: resolution / codec / fps / bitrate / audio / decoder.
    for (label, x, cw, is_dec) in &lay.chips {
        let hover = *is_dec && snap.hover == Some(Control::DecoderChip);
        let open = *is_dec && snap.popup == Some(Popup::Panel(Panel::Decoder));
        let cy = BOTTOM_H - 36.0;
        if *is_dec {
            g.fill_pill(*x, cy, *cw, 27.0, Color::rgba(accent.r, accent.g, accent.b, if hover || open { 90 } else { 55 }));
            g.stroke_rect(*x, cy, *cw, 27.0, 13.5, Color::rgba(accent.r, accent.g, accent.b, 150), 1.0);
            g.text(x + cw / 2.0, cy + 13.5, label, 12.0, W_SEMI, white, Align::Center);
        } else {
            g.fill_pill(*x, cy, *cw, 27.0, Color::black(95));
            g.stroke_rect(*x, cy, *cw, 27.0, 13.5, white_a(26), 1.0);
            g.text(x + cw / 2.0, cy + 13.5, label, 12.0, W_REG, Color::rgba(235, 238, 245, 225), Align::Center);
        }
    }

    // Subtitle status pill, centred in the space between the control
    // row and the info chips: searching / downloading / active.
    if let Some((label, kind, phase)) = snap.sub_notice {
        let cy = BOTTOM_H - 58.0;
        let lw = g.text_w(label, 13.0, W_SEMI);
        let pw = (lw + 52.0).min(w - 40.0).round();
        let px = ((w - pw) / 2.0).round();
        glass_box(g, px, cy - 16.0, pw, 32.0, 16.0, 1.0);
        let dot = match kind {
            1 => Color::rgb(74, 222, 128),
            2 => Color::rgb(248, 113, 113),
            _ => accent,
        };
        let pulse = if kind == 0 { 0.45 + 0.55 * (phase * std::f32::consts::TAU).sin().abs() } else { 1.0 };
        g.fill_circle(px + 20.0, cy, 4.5, dot.mul(pulse));
        let shown = g.elide(label, 13.0, W_SEMI, pw - 44.0);
        g.text(px + 32.0, cy, &shown, 13.0, W_SEMI, white, Align::Left);
    }

    // ── Seek bar ──────────────────────────────────────────────────────────
    let duration = snap.duration;
    let dragging = snap.drag_frac.is_some();
    let shown_frac = if duration > 0.0 { (snap.pos / duration).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let frac = snap.drag_frac.unwrap_or(shown_frac);
    let hot = snap.hover == Some(Control::Seek) || dragging;
    let track_h = (snap.settings.seekbar_height as f32 * 0.25).clamp(2.0, 8.0) + if hot { 1.0 } else { 0.0 };
    let (y0, y1) = (seek_y - track_h / 2.0, seek_y + track_h / 2.0);
    g.fill_pill(lay.seek_l, y0, lay.seek_r - lay.seek_l, y1 - y0, TRACK);
    let fill_x = lay.k0 + lay.kw * frac;
    if fill_x > lay.seek_l {
        g.fill_pill(lay.seek_l, y0, fill_x - lay.seek_l, y1 - y0, accent);
    }
    // Chapter marks: small gaps in the bar.
    if duration > 0.0 && snap.settings.show_chapter_marks {
        for ch in &snap.info.chapters {
            let start = ch.time;
            if start > 0.5 && start < duration - 0.5 {
                let x = lay.k0 + lay.kw * (start / duration).clamp(0.0, 1.0) as f32;
                g.fill_rect(x - 1.0, seek_y - track_h / 2.0, 2.0, track_h, Color::black(200), 0.0);
            }
        }
    }
    draw_knob(g, fill_x, seek_y, hot, accent);

    // Skip pill (arrow keys): the knob grows into a pill with the seconds.
    if let Some(secs) = snap.skip {
        let label = skip_label(secs);
        let tw = g.text_w(&label, 12.5, W_SEMI);
        let (pw, ph) = ((tw + 18.0).max(22.0 * 1.3), 22.0);
        let px = fill_x.clamp(lay.seek_l + pw / 2.0, lay.seek_r - pw / 2.0);
        g.fill_pill(px - pw / 2.0, seek_y - ph / 2.0 + 1.0, pw, ph, Color::black(80));
        g.fill_pill(px - pw / 2.0, seek_y - ph / 2.0, pw, ph, accent);
        g.text(px, seek_y, &label, 12.5, W_SEMI, white, Align::Center);
    }

    // Time on seekbar: Always shows the current time above the knob.
    let preview = snap.drag_frac.or(snap.hover_seek);
    if snap.settings.time_on_seekbar == 1 && duration > 0.0 && preview.is_none() {
        let txt = fmt_time(snap.pos);
        let tw = g.text_w(&txt, 12.5, W_REG) + 18.0;
        let cx = fill_x.clamp(lay.seek_l + tw / 2.0, lay.seek_r - tw / 2.0);
        tip_frame(g, cx - tw / 2.0, seek_y - 40.0, tw, 24.0, 1.0);
        g.text(cx, seek_y - 28.0, &txt, 12.5, W_REG, TIP_TEXT, Align::Center);
    }
    // Hover / drag time preview + chapter title.
    if let (Some(f), true) = (preview, duration > 0.0) {
        let secs = f as f64 * duration;
        let show_time = snap.settings.time_on_seekbar != 0;
        let txt = fmt_time(secs);
        let tw = g.text_w(&txt, 12.5, W_REG) + 18.0;
        let cx = (lay.k0 + lay.kw * f).clamp(lay.seek_l + tw / 2.0, lay.seek_r - tw / 2.0);
        let bx = cx - tw / 2.0;
        let by = seek_y - 28.0 - 12.0;
        if show_time {
            tip_frame(g, bx, by, tw, 24.0, 1.0);
            g.text(cx, by + 12.0, &txt, 12.5, W_REG, TIP_TEXT, Align::Center);
        }
        if let Some(ch) = chapter_at(&snap.info.chapters, secs) {
            let title = ch.title.clone();
            let bw = (g.text_w(&title, 12.5, W_REG) + 19.0).min(240.0);
            let bx2 = (lay.k0 + lay.kw * f - bw / 2.0).clamp(8.0, w - 8.0 - bw);
            let bottom = if show_time { by - 5.0 } else { seek_y - 16.0 };
            tip_frame(g, bx2, bottom - 24.0, bw, 24.0, 1.0);
            let elided = g.elide(&title, 12.5, W_REG, bw - 18.0);
            g.text(bx2 + bw / 2.0, bottom - 12.0, &elided, 12.5, W_REG, TIP_TEXT, Align::Center);
        }
    }

    // ── Button row ────────────────────────────────────────────────────────
    // Play / pause.
    let c = (row.play, row_y);
    button_bg(g, c, snap, Control::Play);
    icon_play_pause(g, c, white, if snap.paused { 1.0 } else { 0.0 });

    // Previous / next (dimmed when there is none).
    let dim = white.mul(0.4);
    let c = (row.prev, row_y);
    if snap.has_prev {
        button_bg(g, c, snap, Control::Prev);
    }
    icon_prev(g, c, if snap.has_prev { white } else { dim });

    let c = (row.next, row_y);
    if snap.has_next {
        button_bg(g, c, snap, Control::Next);
    }
    icon_next(g, c, if snap.has_next { white } else { dim });

    // Time.
    draw_time(g, row.time_x, row_y - 1.0, &lay.time, 14.5, W_SEMI, white);

    // Chapter currently playing, after the time.
    if let Some(ch) = chapter_at(&snap.info.chapters, snap.pos) {
        let x = row.time_x + lay.time.width() + 10.0;
        let room = row.prev - BTN_BOX / 2.0 - 14.0 - x;
        if room > 60.0 {
            g.text(x, row_y - 1.0, "|", 14.0, W_REG, white_a(90), Align::Left);
            let title = ch.title.clone();
            g.text_elided(x + 12.0, row_y - 1.0, room - 14.0, &title, 14.0, W_REG, white);
        }
    }

    // Volume icon + slider.
    let c = (row.mute, row_y);
    button_bg(g, c, snap, Control::Mute);
    let silent = if snap.muted || snap.volume <= 0.0 { 1.0 } else { 0.0 };
    let big = if snap.volume >= 40.0 { 1.0 } else { 0.0 };
    icon_volume(g, c, white, big, silent);

    if let Some(space) = row.vol_x {
        let vl = space + 4.0;
        let vw = VOL_W - 8.0;
        let ease = |x: f32| if x < 0.5 { 4.0 * x * x * x } else { 1.0 - (-2.0 * x + 2.0).powi(3) / 2.0 };
        let vf = (snap.volume / VOL_MAX).clamp(0.0, 1.0) as f32 * (1.0 - ease(silent));
        let vhot = snap.hover == Some(Control::Volume);
        g.fill_pill(space, row_y - 1.5, VOL_W, 3.0, VOL_TRACK);
        let x100 = vl + vw * (100.0 / VOL_MAX) as f32;
        g.line(x100, row_y - 4.0, x100, row_y + 4.0, VOL_TRACK.mul(0.8), 1.0);
        if vf > 0.0 {
            g.fill_pill(space, row_y - 1.5, (vl + vw * vf) - space, 3.0, accent);
        }
        draw_knob(g, vl + vw * vf, row_y, vhot, accent);
    }

    // Right-hand buttons.
    let tint = |on: bool| if on { accent } else { white };

    if let (Some(rx), Some(mx)) = (row.rotate, row.mirror) {
        let c = (rx, row_y);
        button_bg(g, c, snap, Control::Rotate);
        icon_rotate(g, c, tint(snap.rotation != 0));

        let c = (mx, row_y);
        button_bg(g, c, snap, Control::Mirror);
        icon_mirror(g, c, tint(snap.mirrored));
    }

    let c = (row.repeat, row_y);
    button_bg(g, c, snap, Control::Repeat);
    if snap.repeat_mode == 3 {
        icon_shuffle(g, c, tint(true));
    } else {
        icon_repeat(g, c, tint(snap.repeat_mode != 0));
        if snap.repeat_mode == 2 {
            g.text(c.0 + 5.0, c.1 + 5.0, "1", 10.0, W_SEMI, tint(true), Align::Left);
        }
    }

    if let Some(cx) = row.captions {
        let c = (cx, row_y);
        if snap.popup == Some(Popup::Panel(Panel::Subtitles)) {
            lit_bg(g, c);
        }
        button_bg(g, c, snap, Control::Captions);
        icon_captions(g, c, white);
    }

    let c = (row.ontop, row_y);
    button_bg(g, c, snap, Control::OnTop);
    icon_compact(g, c, tint(snap.on_top));

    let c = (row.speed, row_y);
    if snap.popup == Some(Popup::Panel(Panel::Speed)) {
        lit_bg(g, c);
    }
    button_bg(g, c, snap, Control::Speed);
    icon_speed(g, c, white);

    let c = (row.playlist, row_y);
    if snap.popup == Some(Popup::Playlist) {
        lit_bg(g, c);
    }
    button_bg(g, c, snap, Control::Playlist);
    icon_playlist(g, c, white);

    let c = (row.fullscreen, row_y);
    button_bg(g, c, snap, Control::Fullscreen);
    icon_fullscreen(g, c, white);

    // Tooltip for the hovered row button (drawn inside this strip, above it).
    if let Some(h) = snap.hover {
        if let Some(tip) = snap.tip {
            let cx = match h {
                Control::Play => Some(row.play),
                Control::Prev => Some(row.prev),
                Control::Next => Some(row.next),
                Control::Mute => Some(row.mute),
                Control::Rotate => row.rotate,
                Control::Mirror => row.mirror,
                Control::Repeat => Some(row.repeat),
                Control::Captions => row.captions,
                Control::OnTop => Some(row.ontop),
                Control::Speed => Some(row.speed),
                Control::Playlist => Some(row.playlist),
                Control::Fullscreen => Some(row.fullscreen),
                _ => None,
            };
            if let Some(cx) = cx {
                draw_tooltip(g, w, cx, row_y - BTN_BOX / 2.0, row_y + BTN_BOX / 2.0, tip, true, snap.tip_alpha);
            }
        }
    }
}

fn chapter_at(chapters: &[rustmpc_engine::Chapter], secs: f64) -> Option<&rustmpc_engine::Chapter> {
    chapters.iter().rev().find(|c| c.time <= secs + 0.01)
}

// ── Popups (main menu + panels) ───────────────────────────────────────────────

#[derive(Clone)]
pub enum RowKind {
    Title(String),
    Label(String),
    Item { text: String, right: String, selected: bool, action: Action },
    PlItem(usize),
    Soon(String),
    Info(String),
    Sep,
}

impl RowKind {
    pub fn height(&self) -> f32 {
        match self {
            RowKind::Title(_) => 36.0,
            RowKind::Label(_) => 26.0,
            RowKind::Item { .. } => 30.0,
            RowKind::PlItem(_) => 34.0,
            RowKind::Soon(_) => 30.0,
            RowKind::Info(_) => 22.0,
            RowKind::Sep => 9.0,
        }
    }
}

#[derive(Clone)]
pub struct PopupModel {
    pub width: f32,
    pub rows: Vec<RowKind>,
}

impl PopupModel {
    pub fn height(&self) -> f32 {
        16.0 + self.rows.iter().map(|r| r.height()).sum::<f32>()
    }
}

fn item(text: &str, right: &str, selected: bool, action: Action) -> RowKind {
    RowKind::Item { text: text.into(), right: right.into(), selected, action }
}

fn track_label(t: &rustmpc_engine::Track) -> String {
    let mut s = format!("#{} {}", t.id, t.codec);
    if !t.lang.is_empty() {
        s += &format!(" [{}]", t.lang);
    }
    if !t.title.is_empty() {
        s += &format!(" \u{2014} {}", t.title);
    }
    if t.external {
        s += " (file)";
    }
    s
}

pub fn popup_model(popup: Popup, snap: &Snapshot) -> PopupModel {
    let info = snap.info;
    match popup {
        Popup::Menu => PopupModel { width: 272.0, rows: vec![
            item("File", "\u{203a}", false, Action::OpenSub(0)),
            item("Play/Pause", "Space", !snap.paused && !snap.idle, Action::PlayPause),
            item("Stop", "Period", false, Action::Stop),
            item("Repeat", "\u{203a}", snap.repeat_mode != 0, Action::OpenSub(1)),
            item("Playback Rate", "\u{203a}", false, Action::OpenPanel(Panel::Speed)),
            RowKind::Sep,
            item("Full Screen", "F11", snap.fullscreen, Action::Fullscreen),
            item("Zoom", "\u{203a}", false, Action::OpenSub(3)),
            item("Video Frame", "\u{203a}", false, Action::OpenSub(4)),
            item("PnS Frame Adjust", "\u{203a}", false, Action::OpenSub(10)),
            RowKind::Sep,
            item("Navigate", "\u{203a}", false, Action::OpenSub(5)),
            item("Favorites", "\u{203a}", false, Action::OpenSub(6)),
            RowKind::Sep,
            RowKind::Soon("Filters".into()),
            RowKind::Soon("Color controls...".into()),
            RowKind::Soon("Shaders".into()),
            RowKind::Sep,
            item("Audio Track", "\u{203a}", false, Action::OpenPanel(Panel::Audio)),
            item("Subtitle Track", "\u{203a}", false, Action::OpenPanel(Panel::Subtitles)),
            item("Secondary Subtitle Track", "\u{203a}", info.secondary_sid.is_some(), Action::OpenPanel(Panel::SecondarySubtitles)),
            item("Video Track", "\u{203a}", false, Action::OpenPanel(Panel::Video)),
            RowKind::Sep,
            item("Volume", "\u{203a}", false, Action::OpenSub(7)),
            RowKind::Soon("After Playback".into()),
            RowKind::Sep,
            item("View", "\u{203a}", false, Action::OpenSub(2)),
            RowKind::Soon("Renderer Settings".into()),
            item("Properties", "Shift+F10", false, Action::OpenPanel(Panel::Properties)),
            item("Options...", "O", false, Action::OpenPanel(Panel::Settings)),
            RowKind::Sep,
            item("Exit", "Alt+X", false, Action::Close),
        ] },
        Popup::SubMenu(0) => PopupModel { width: 268.0, rows: vec![
            RowKind::Title("File".into()),
            item("Open file\u{2026}", "Ctrl+O", false, Action::OpenFile),
            item("Open folder\u{2026}", "", false, Action::OpenFolder),
            item("Library", "Ctrl+L", false, Action::ToggleLibrary),
            RowKind::Sep,
            item("Playlist", "\u{203a}", false, Action::OpenSub(8)),
            item("Take screenshot", "S", false, Action::Screenshot),
            RowKind::Sep,
            item("Back", "", false, Action::BackToMenu),
        ] },
        Popup::SubMenu(1) => PopupModel { width: 300.0, rows: vec![
            RowKind::Title("Repeat".into()),
            item("Cycle: off / playlist / one / shuffle", "L", snap.repeat_mode != 0, Action::ToggleLoop),
            RowKind::Sep,
            item("Back", "", false, Action::BackToMenu),
        ] },
        Popup::SubMenu(3) => PopupModel { width: 258.0, rows: vec![
            RowKind::Title("Zoom".into()),
            item("50%", "", false, Action::FrameSize(0.5)),
            item("100%", "", false, Action::FrameSize(1.0)),
            item("200%", "", false, Action::FrameSize(2.0)),
            RowKind::Sep,
            item("Back", "", false, Action::BackToMenu),
        ] },
        // Video Frame, in the exact order of the MPC menu (screenshot
        // 2027-01-02 165705): size, frame mode, aspect, AR correction.
        Popup::SubMenu(4) => PopupModel { width: 300.0, rows: vec![
            RowKind::Title("Video Frame".into()),
            item("Half Size", "", false, Action::FrameSize(0.5)),
            item("Normal Size", "", false, Action::FrameSize(1.0)),
            item("Double Size", "", false, Action::FrameSize(2.0)),
            item("Stretch To Window", "", snap.frame_mode == 1, Action::FrameMode(1)),
            item("Touch Window From Inside", "", snap.frame_mode == 0, Action::FrameMode(0)),
            item("Zoom 1", "", snap.frame_mode == 2, Action::FrameMode(2)),
            item("Zoom 2", "", snap.frame_mode == 3, Action::FrameMode(3)),
            item("Touch Window From Outside", "", snap.frame_mode == 4, Action::FrameMode(4)),
            RowKind::Sep,
            item("Aspect Ratio", "\u{203a}", false, Action::OpenSub(9)),
            item("Correct Monitor/Desktop AR Diff", "", snap.ar_diff, Action::ToggleArDiff),
            RowKind::Sep,
            item("Back", "", false, Action::BackToMenu),
        ] },
        // PnS Frame Adjust, in the exact order of the MPC menu
        // (screenshot 2027-01-02 165739).
        Popup::SubMenu(10) => PopupModel { width: 340.0, rows: vec![
            RowKind::Title("PnS Frame Adjust".into()),
            item("Increase Size", "Numpad 9", false, Action::PnS(0)),
            item("Decrease Size", "Numpad 1", false, Action::PnS(1)),
            item("Increase Width", "Numpad 6", false, Action::PnS(2)),
            item("Decrease Width", "Numpad 4", false, Action::PnS(3)),
            item("Increase Height", "Numpad 8", false, Action::PnS(4)),
            item("Decrease Height", "Numpad 2", false, Action::PnS(5)),
            RowKind::Sep,
            item("Move Right", "Ctrl+Numpad 6", false, Action::PnS(6)),
            item("Move Left", "Ctrl+Numpad 4", false, Action::PnS(7)),
            item("Move Up", "Ctrl+Numpad 8", false, Action::PnS(8)),
            item("Move Down", "Ctrl+Numpad 2", false, Action::PnS(9)),
            item("Center", "Ctrl+Numpad 5", false, Action::PnS(10)),
            RowKind::Sep,
            item("Rotate Clockwise", "Alt+Numpad 3", false, Action::Rotate),
            item("Rotate Counter-Clockwise", "Alt+Numpad 1", false, Action::RotateBack),
            item("Flip Vertically", "Alt+Numpad 2", snap.flipped, Action::PnS(11)),
            item("Mirror", "Alt+Numpad 6", snap.mirrored, Action::ToggleMirror),
            RowKind::Sep,
            item("Scale to 16:9 TV", "", false, Action::PnS(12)),
            item("Zoom to Widescreen", "", false, Action::PnS(13)),
            item("Zoom to Ultra-Widescreen", "", false, Action::PnS(14)),
            item("3D SBS > 2D", "", snap.stereo == 1, Action::PnS(15)),
            item("3D TB > 2D", "", snap.stereo == 2, Action::PnS(16)),
            RowKind::Sep,
            item("Back", "", false, Action::BackToMenu),
        ] },
        Popup::SubMenu(9) => PopupModel { width: 258.0, rows: vec![
            RowKind::Title("Aspect Ratio".into()),
            item("Auto", "", false, Action::Aspect("-1".into())),
            item("16:9", "", false, Action::Aspect("16:9".into())),
            item("4:3", "", false, Action::Aspect("4:3".into())),
            item("21:9", "", false, Action::Aspect("21:9".into())),
            item("1:1", "", false, Action::Aspect("1:1".into())),
            RowKind::Sep,
            item("Back", "", false, Action::OpenSub(4)),
        ] },
        Popup::SubMenu(5) => PopupModel { width: 268.0, rows: vec![
            RowKind::Title("Navigate".into()),
            item("Previous", "PageUp", false, Action::Prev),
            item("Next", "PageDown", false, Action::Next),
            RowKind::Sep,
            item("Frame step forward", "Shift+.", false, Action::FrameStep),
            item("Frame step back", ",", false, Action::FrameBack),
            item("Go to start", "Home", false, Action::SeekAbs(0.0)),
            RowKind::Sep,
            item("Chapters", "\u{203a}", false, Action::OpenPanel(Panel::Chapters)),
            RowKind::Sep,
            item("Back", "", false, Action::BackToMenu),
        ] },
        Popup::SubMenu(6) => PopupModel { width: 268.0, rows: vec![
            RowKind::Title("Favorites".into()),
            item("Library (favorites tab)", "Ctrl+L", false, Action::ToggleLibrary),
            item("Show playlist", "Ctrl+7", false, Action::TogglePlaylist),
            RowKind::Soon("Add current to favorites".into()),
            RowKind::Sep,
            item("Back", "", false, Action::BackToMenu),
        ] },
        Popup::SubMenu(7) => PopupModel { width: 258.0, rows: vec![
            RowKind::Title("Volume".into()),
            item("Mute", "M", snap.muted, Action::ToggleMute),
            item("Volume +10", "", false, Action::SetVolume((snap.volume + 10.0).min(130.0))),
            item("Volume \u{2212}10", "", false, Action::SetVolume((snap.volume - 10.0).max(0.0))),
            RowKind::Sep,
            item("Back", "", false, Action::BackToMenu),
        ] },
        Popup::SubMenu(8) => PopupModel { width: 268.0, rows: vec![
            RowKind::Title("Playlist".into()),
            item("Show playlist", "Ctrl+7", false, Action::TogglePlaylist),
            RowKind::Sep,
            item("Add files\u{2026}", "Ctrl+O", false, Action::PlAddFiles),
            item("Add containing folder", "", false, Action::PlAddFolder),
            item("Shuffle order", "Ctrl+R", false, Action::PlShuffle),
            RowKind::Sep,
            item("Save playlist", "Ctrl+S", false, Action::PlSave),
            item("Save playlist as\u{2026}", "", false, Action::PlSaveAs),
            RowKind::Sep,
            item("Back", "", false, Action::BackToMenu),
        ] },
        Popup::SubMenu(_) => PopupModel {
            width: 258.0,
            rows: vec![
                RowKind::Title("View".into()),
                item("Fullscreen", "F", snap.fullscreen, Action::Fullscreen),
                item("Always on top", "", snap.on_top, Action::ToggleOnTop),
                item("Mini player", "Ctrl+M", snap.mini, Action::ToggleMini),
                RowKind::Sep,
                item("Mirror", "", snap.mirrored, Action::ToggleMirror),
                item("Rotate 90\u{b0}", "R", snap.rotation != 0, Action::Rotate),
                RowKind::Sep,
                RowKind::Label("Aspect ratio".into()),
                item("Auto", "", false, Action::Aspect("-1".into())),
                item("16:9", "", false, Action::Aspect("16:9".into())),
                item("4:3", "", false, Action::Aspect("4:3".into())),
                item("21:9", "", false, Action::Aspect("21:9".into())),
                item("1:1", "", false, Action::Aspect("1:1".into())),
                RowKind::Sep,
                item("Back", "", false, Action::BackToMenu),
            ],
        },
        Popup::Panel(Panel::Speed) => {
            let mut rows = vec![RowKind::Title("Playback speed".into())];
            for (s, label) in SPEEDS {
                rows.push(item(label, "", (snap.speed - s).abs() < 0.01, Action::SetSpeed(s)));
            }
            PopupModel { width: 248.0, rows }
        }
        Popup::Panel(Panel::Audio) => {
            let mut rows = vec![RowKind::Title("Audio tracks".into())];
            let tracks: Vec<_> = info.tracks.iter().filter(|t| t.kind == "audio").collect();
            if tracks.is_empty() {
                rows.push(RowKind::Info("No audio tracks".into()));
            }
            for t in tracks {
                rows.push(item(&track_label(t), "", t.selected, Action::SelectAudio(t.id)));
            }
            rows.push(RowKind::Sep);
            rows.push(RowKind::Label(format!("Audio delay   {:+.1} s", snap.audio_delay)));
            rows.push(item("\u{2212} 0.1 s", "", false, Action::AudioDelay(-0.1)));
            rows.push(item("+ 0.1 s", "", false, Action::AudioDelay(0.1)));
            PopupModel { width: 312.0, rows }
        }
        Popup::Panel(Panel::Subtitles) => {
            let mut rows = vec![RowKind::Title("Subtitles".into())];
            rows.push(item("Download subtitles\u{2026}", "D", false, Action::DownloadSubs));
            rows.push(RowKind::Sep);
            let tracks: Vec<_> = info.tracks.iter().filter(|t| t.kind == "sub").collect();
            let any = tracks.iter().any(|t| t.selected);
            rows.push(item("Off", "", !any, Action::SelectSub(None)));
            for t in tracks {
                rows.push(item(&track_label(t), "", t.selected, Action::SelectSub(Some(t.id))));
            }
            rows.push(RowKind::Sep);
            rows.push(RowKind::Label(format!("Subtitle delay   {:+.1} s", snap.sub_delay)));
            rows.push(item("\u{2212} 0.1 s", "", false, Action::SubDelay(-0.1)));
            rows.push(item("+ 0.1 s", "", false, Action::SubDelay(0.1)));
            PopupModel { width: 312.0, rows }
        }
        Popup::Panel(Panel::Video) => {
            let mut rows = vec![RowKind::Title("Video tracks".into())];
            let tracks: Vec<_> = info.tracks.iter().filter(|t| t.kind == "video").collect();
            if tracks.is_empty() {
                rows.push(RowKind::Info("No video tracks".into()));
            }
            for t in tracks {
                rows.push(item(&track_label(t), "", t.selected, Action::SelectVideo(t.id)));
            }
            PopupModel { width: 312.0, rows }
        }
        Popup::Panel(Panel::SecondarySubtitles) => {
            let mut rows = vec![RowKind::Title("Secondary subtitle".into())];
            let tracks: Vec<_> = info.tracks.iter().filter(|t| t.kind == "sub").collect();
            rows.push(item("Off", "", info.secondary_sid.is_none(), Action::SelectSecondarySub(None)));
            if tracks.is_empty() {
                rows.push(RowKind::Info("No subtitle tracks".into()));
            }
            for t in tracks {
                rows.push(item(&track_label(t), "", info.secondary_sid == Some(t.id), Action::SelectSecondarySub(Some(t.id))));
            }
            PopupModel { width: 312.0, rows }
        }
        Popup::Panel(Panel::Properties) => {
            let dash = |s: &str| if s.is_empty() { "-".to_string() } else { s.to_string() };
            let kbps = |b: i64| if b > 0 { format!("{} kbps", b / 1000) } else { "-".into() };
            let rows = vec![
                RowKind::Title("Properties".into()),
                RowKind::Info(format!("Title: {}", dash(&info.title))),
                RowKind::Info(format!("Duration: {}", fmt_time(info.duration))),
                RowKind::Sep,
                RowKind::Label("Video".into()),
                RowKind::Info(format!("Codec: {}", dash(&info.video_codec))),
                RowKind::Info(format!("Resolution: {}x{}  {:.3} fps", info.width, info.height, info.fps)),
                RowKind::Info(format!("Bitrate: {}", kbps(info.video_bitrate))),
                RowKind::Info(format!("Decoder: {}", dash(&info.hwdec_current))),
                RowKind::Sep,
                RowKind::Label("Audio".into()),
                RowKind::Info(format!("Codec: {}", dash(&info.audio_codec))),
                RowKind::Info(format!("Channels: {}", if info.audio_channels > 0 { info.audio_channels.to_string() } else { "-".into() })),
                RowKind::Info(format!("Bitrate: {}", kbps(info.audio_bitrate))),
                RowKind::Sep,
                RowKind::Info(format!("Tracks: {}   Chapters: {}", info.tracks.len(), info.chapters.len())),
            ];
            PopupModel { width: 340.0, rows }
        }
        Popup::Panel(Panel::Chapters) => {
            let mut rows = vec![RowKind::Title("Chapters".into())];
            if info.chapters.is_empty() {
                rows.push(RowKind::Info("No chapters".into()));
            }
            for (i, ch) in info.chapters.iter().enumerate() {
                let current = snap.pos >= ch.time
                    && info.chapters.get(i + 1).map(|n| snap.pos < n.time).unwrap_or(true);
                let title = if ch.title.is_empty() { format!("Chapter {}", i + 1) } else { ch.title.clone() };
                rows.push(item(&format!("{}   {}", fmt_time(ch.time), title), "", current, Action::SeekAbs(ch.time)));
            }
            PopupModel { width: 340.0, rows }
        }
        Popup::Panel(Panel::Decoder) => {
            let mut rows = vec![RowKind::Title("Decoder".into())];
            rows.push(RowKind::Info(format!("Active: {}", decoder_label(snap.hwdec_current))));
            for mode in HwMode::ALL {
                rows.push(item(mode.label(), "", snap.hw_mode == mode, Action::SetHwMode(mode)));
            }
            rows.push(RowKind::Info("Applies live; unsupported codecs stay on Software.".into()));
            PopupModel { width: 300.0, rows }
        }
        Popup::Panel(Panel::Settings) => {
            let st = snap.settings;
            let mut rows = vec![RowKind::Title("Options".into()), RowKind::Label("Player / General".into())];
            rows.push(item("Open a new player for each media file played", "", st.new_player_each_file, Action::Opt(0)));
            rows.push(item("Use the same player for each media file played", "", !st.new_player_each_file, Action::Opt(0)));
            rows.push(item("Enable cover-art support", "", st.cover_art, Action::Opt(1)));
            rows.push(item("Title bar", if st.title_bar_mode == 1 { "Full path" } else { "File name only" }, false, Action::Opt(2)));
            rows.push(RowKind::Label("History".into()));
            rows.push(item("Remember file position", "", st.remember_file_position, Action::Opt(3)));
            rows.push(item("Remember window position and size", "", st.remember_window, Action::Opt(4)));
            rows.push(item("Process priority above normal", "", st.priority_above_normal, Action::Opt(5)));
            rows.push(RowKind::Sep);
            rows.push(RowKind::Label("User Interface".into()));
            rows.push(item("Seekbar height", &format!("{}", st.seekbar_height), false, Action::Opt(6)));
            rows.push(item("Show chapter marks", "", st.show_chapter_marks, Action::Opt(7)));
            rows.push(item("Time on seekbar", match st.time_on_seekbar { 1 => "Always", 2 => "Hover", _ => "Never" }, false, Action::Opt(8)));
            rows.push(item("Show video preview", "", st.show_video_preview, Action::Opt(9)));
            rows.push(item("Hover position", if st.preview_hover_below { "Below seekbar" } else { "Above seekbar" }, false, Action::Opt(10)));
            rows.push(item("Preview width", &format!("{}%", st.preview_width_pct), false, Action::Opt(11)));
            rows.push(item("Status bar: video info", "", st.status_video_info, Action::Opt(12)));
            rows.push(item("Status bar: audio info", "", st.status_audio_info, Action::Opt(13)));
            rows.push(item("OSD font size", &format!("{}", st.osd_font_size), false, Action::Opt(14)));
            rows.push(RowKind::Sep);
            rows.push(RowKind::Label("Mouse".into()));
            rows.push(item("Click", mouse_action_label(st.mouse_click), false, Action::Opt(15)));
            rows.push(item("Double click", mouse_action_label(st.mouse_double_click), false, Action::Opt(16)));
            rows.push(item("Right click", mouse_action_label(st.mouse_right_click), false, Action::Opt(17)));
            rows.push(item("Middle click", mouse_action_label(st.mouse_middle_click), false, Action::Opt(18)));
            rows.push(item("X1 click", mouse_action_label(st.mouse_x1_click), false, Action::Opt(19)));
            rows.push(item("X2 click", mouse_action_label(st.mouse_x2_click), false, Action::Opt(20)));
            rows.push(item("Wheel (video area)", match st.mouse_wheel { 1 => "Seek", 2 => "None", _ => "Volume" }, false, Action::Opt(21)));
            rows.push(RowKind::Sep);
            rows.push(RowKind::Label("Hardware decoding".into()));
            for mode in HwMode::ALL {
                rows.push(item(mode.label(), "", snap.hw_mode == mode, Action::SetHwMode(mode)));
            }
            rows.push(RowKind::Sep);
            rows.push(RowKind::Label("Aspect ratio".into()));
            for (label, value) in [("Auto", "-1"), ("16:9", "16:9"), ("4:3", "4:3"), ("21:9", "21:9"), ("1:1", "1:1")] {
                rows.push(item(label, "", false, Action::Aspect(value.into())));
            }
            rows.push(RowKind::Sep);
            rows.push(RowKind::Label("Playback".into()));
            rows.push(item("Repeat mode (off/playlist/one/shuffle)", "L", snap.repeat_mode != 0, Action::ToggleLoop));
            rows.push(item(&format!("Scroll seek step: {}s", snap.scroll_seek_secs as i64), "", false, Action::CycleScrollSeek));
            rows.push(item("Mirror", "", snap.mirrored, Action::ToggleMirror));
            rows.push(item("Rotate 90\u{b0}", "R", snap.rotation != 0, Action::Rotate));
            rows.push(item("Take screenshot", "S", false, Action::Screenshot));
            rows.push(RowKind::Sep);
            rows.push(RowKind::Label("Subtitles".into()));
            rows.push(item("Download subtitles\u{2026}", "D", false, Action::DownloadSubs));
            rows.push(RowKind::Info(if snap.sub_key_set {
                "SubDL API key: set".into()
            } else {
                "SubDL API key: not set (settings.txt: subdl_api_key=)".into()
            }));
            rows.push(item(
                "Auto-download on play",
                if snap.subs_auto { "On" } else { "Off" },
                snap.subs_auto,
                Action::ToggleSubsAuto,
            ));
            rows.push(item(
                "Lyrics on play (LRCLIB)",
                if snap.lyrics_auto { "On" } else { "Off" },
                snap.lyrics_auto,
                Action::ToggleLyricsAuto,
            ));
            rows.push(item(
                "Language order",
                snap.sub_langs_label,
                false,
                Action::CycleSubsLangs,
            ));
            rows.push(RowKind::Sep);
            rows.push(RowKind::Label("Media".into()));
            rows.push(RowKind::Info(format!(
                "Decoder: {}",
                if info.hwdec_current.is_empty() { "-" } else { &info.hwdec_current }
            )));
            rows.push(RowKind::Info(format!(
                "Video: {} {}x{} {:.3} fps",
                info.video_codec, info.width, info.height, info.fps
            )));
            rows.push(RowKind::Info(format!("Audio: {}", info.audio_codec)));
            PopupModel { width: 380.0, rows }
        }
        Popup::SubDownload => {
            let mut rows = vec![RowKind::Title("Download subtitles".into())];
            if !snap.sub_status.is_empty() {
                rows.push(RowKind::Info(snap.sub_status.to_string()));
            }
            for (i, (text, right)) in snap.sub_rows.iter().enumerate() {
                rows.push(item(text, right, false, Action::PickSub(i)));
            }
            rows.push(RowKind::Sep);
            rows.push(item("Back", "", false, Action::OpenPanel(Panel::Subtitles)));
            PopupModel { width: 460.0, rows }
        }
        // The Playlist surface is a docked side panel now (see
        // draw_pl_dock); popup_model keeps it out of the generic row path.
        Popup::Playlist => PopupModel { width: 0.0, rows: Vec::new() },
        Popup::PlaylistMenu => PopupModel {
            width: 262.0,
            rows: vec![
                item("Add Files\u{2026}", "Ctrl+O", false, Action::PlAddFiles),
                item("Add containing folder", "", false, Action::PlAddFolder),
                item("Shuffle", "Ctrl+R", false, Action::PlShuffle),
                item("Sort By", "\u{203a}", false, Action::PlSubMenu(0)),
                RowKind::Sep,
                item("Copy", "Ctrl+C", false, Action::PlCopy),
                item("Paste", "Ctrl+V", false, Action::PlPaste),
                item("Select All", "Ctrl+A", false, Action::PlSelectAll),
                RowKind::Sep,
                item("Remove", "Del", false, Action::PlRemove),
                item("Move Up", "Ctrl+\u{2191}", false, Action::PlMove(-1)),
                item("Move Down", "Ctrl+\u{2193}", false, Action::PlMove(1)),
                RowKind::Sep,
                item("Save", "Ctrl+S", false, Action::PlSave),
                item("Save As\u{2026}", "", false, Action::PlSaveAs),
                item("Copy to Clipboard", "", false, Action::PlCopy),
                item("Save thumbnail\u{2026}", "", false, Action::PlSaveThumbnail),
                item("Explore item", "", false, Action::PlExplore),
                item("Item properties", "", false, Action::PlProperties),
                RowKind::Sep,
                item("Options", "\u{203a}", false, Action::PlSubMenu(1)),
                item("Back to playlist", "", false, Action::PlBack),
            ],
        },
        Popup::PlaylistSort => PopupModel {
            width: 232.0,
            rows: vec![
                RowKind::Title("Sort by".into()),
                item("Name", "", false, Action::PlSort(0)),
                item("Path", "", false, Action::PlSort(1)),
                item("Duration", "", false, Action::PlSort(2)),
                item("Extension", "", false, Action::PlSort(3)),
                item("Reverse order", "", false, Action::PlSort(4)),
                RowKind::Sep,
                item("Back", "", false, Action::PlBack),
            ],
        },
        Popup::PlaylistOptions => PopupModel {
            width: 268.0,
            rows: vec![
                RowKind::Title("Playlist options".into()),
                item("Repeat playlist", "", snap.repeat_mode == 1, Action::PlOption(0)),
                item("Show durations", "", snap.pl_show_durations, Action::PlOption(1)),
                item("Hide missing files", "", snap.pl_hide_missing, Action::PlOption(2)),
                RowKind::Sep,
                item("Clear playlist", "", false, Action::PlClear),
                item("Back", "", false, Action::PlBack),
            ],
        },
        Popup::PlaylistProps => props_model(snap),
        // Library is drawn/hit-tested by draw_library/lib_hit, not rows.
        Popup::Library | Popup::Nav | Popup::Playlists | Popup::Home => PopupModel { width: 0.0, rows: Vec::new() },
    }
}

// ── Docked playlist side panel (mockup right panel) ──────────────────────

const PLD_HEAD_H: f32 = 44.0; // header: "MPC Playlist (N items)" + search + ⋯
const PLD_SEARCH_H: f32 = 40.0; // search field row
const PLD_LIST_TOP: f32 = PLD_HEAD_H + PLD_SEARCH_H + 2.0;
const PLD_ROW_H: f32 = 38.0; // "01.  Name — 00:01:45"
const PLD_FOOT_H: f32 = 52.0; // footer: Add File / Remove / Clear / Sort / Shuffle
/// Bottom reserve inside the docked panel: just the footer. The caller
/// already stops the panel above the bottom controls strip, so reserving
/// BOTTOM_H again here pushed the footer up over the header/search in
/// short windows (mini player) and left dead space in tall ones.
pub const PLD_BOTTOM_RESERVE: f32 = PLD_FOOT_H;

fn pl_dock_rects(w: f32, _h: f32) -> Vec<(PlDockHit, f32, f32, f32, f32)> {
    let x0 = 12.0;
    let iw = (w - 24.0).max(60.0);
    let mut out = vec![
        (PlDockHit::Search, x0, PLD_HEAD_H + 4.0, iw, 32.0),
        (PlDockHit::More, w - 48.0, 6.0, 36.0, 32.0),
    ];
    // Footer actions: evenly split, icons + label, like the mockup.
    let labels = [
        PlDockHit::Add,
        PlDockHit::Remove,
        PlDockHit::Clear,
        PlDockHit::Sort,
        PlDockHit::Shuffle,
    ];
    let fw = (iw - 4.0 * 8.0) / 5.0;
    for (i, hit) in labels.iter().enumerate() {
        out.push((*hit, x0 + i as f32 * (fw + 8.0), 8.0, fw, 36.0));
    }
    out
}

/// Row hit rects in panel-local coords; shared by drawing and hit-testing.
/// Footer rects are reported separately (they live in footer-local coords,
/// handled by the caller) — this returns only the scrollable item rows.
pub fn pl_dock_items(view: &PlDockView) -> Vec<(usize, f32)> {
    view.items
        .iter()
        .enumerate()
        .filter(|(_, it)| pl_dock_visible(it, view.query, view.hide_missing))
        .map(|(i, _)| (i, 0.0))
        .collect()
}

pub fn pl_dock_row_rects(view: &PlDockView, w: f32) -> Vec<(PlDockHit, f32, f32, f32, f32)> {
    let mut out = Vec::new();
    let mut y = PLD_LIST_TOP;
    for (idx, _) in pl_dock_items(view) {
        out.push((PlDockHit::Item(idx), 12.0, y, (w - 24.0).max(60.0), PLD_ROW_H));
        y += PLD_ROW_H;
    }
    out
}

pub fn pl_dock_content_h(view: &PlDockView) -> f32 {
    PLD_LIST_TOP + pl_dock_items(view).len() as f32 * PLD_ROW_H + 12.0
}

/// Scroll range for the item list: the viewport is the panel minus the
/// header/search block and the footer reserve (bottom controls strip).
pub fn pl_dock_scroll_max(view: &PlDockView, h: f32) -> f32 {
    let viewport = (h - PLD_LIST_TOP - PLD_BOTTOM_RESERVE).max(0.0);
    (pl_dock_content_h(view) - PLD_LIST_TOP - viewport).max(0.0)
}

/// Hit test inside the dock: header/footer buttons (footer coords are
/// panel-local with the footer drawn at `h - PLD_BOTTOM_RESERVE`) and rows.
pub fn pl_dock_hit(view: &PlDockView, w: f32, h: f32, x: f32, y: f32) -> Option<PlDockHit> {
    let foot_top = h - PLD_BOTTOM_RESERVE;
    if y >= foot_top {
        // Footer-local: same layout as the footer row, shifted by foot_top.
        for (hit, rx, ry, rw, rh) in pl_dock_rects(w, h) {
            if matches!(
                hit,
                PlDockHit::Add | PlDockHit::Remove | PlDockHit::Clear | PlDockHit::Sort | PlDockHit::Shuffle
            ) {
                if x >= rx && x < rx + rw && y >= foot_top + ry && y < foot_top + ry + rh {
                    return Some(hit);
                }
            }
        }
        return None;
    }
    for (hit, rx, ry, rw, rh) in pl_dock_rects(w, h) {
        if matches!(hit, PlDockHit::Search | PlDockHit::More)
            && x >= rx && x < rx + rw && y >= ry && y < ry + rh
        {
            return Some(hit);
        }
    }
    if y < PLD_LIST_TOP {
        return None;
    }
    for (hit, rx, ry, rw, rh) in pl_dock_row_rects(view, w) {
        let sy = ry - view.scroll;
        if x >= rx && x < rx + rw && y >= sy && y < sy + rh {
            return Some(hit);
        }
    }
    None
}

fn pl_dock_footer_icon(g: &mut Gfx, hit: PlDockHit, cx: f32, cy: f32, col: Color) {
    let sw = 1.6;
    match hit {
        PlDockHit::Add => {
            g.line(cx - 6.0, cy, cx + 6.0, cy, col, sw);
            g.line(cx, cy - 6.0, cx, cy + 6.0, col, sw);
        }
        PlDockHit::Remove => {
            g.line(cx - 6.0, cy, cx + 6.0, cy, col, sw);
            g.line(cx - 3.0, cy - 3.0, cx - 3.0, cy + 3.0, col, sw);
            g.line(cx + 3.0, cy - 3.0, cx + 3.0, cy + 3.0, col, sw);
        }
        PlDockHit::Clear => {
            g.polyline(
                &[(cx - 7.0, cy - 6.0), (cx - 4.0, cy - 8.0), (cx + 4.0, cy - 8.0), (cx + 7.0, cy - 6.0)],
                col,
                sw,
            );
            g.polyline(
                &[(cx - 5.0, cy - 6.0), (cx - 5.0, cy + 7.0), (cx + 5.0, cy + 7.0), (cx + 5.0, cy - 6.0)],
                col,
                sw,
            );
            g.line(cx - 3.0, cy - 2.0, cx - 3.0, cy + 4.0, col, sw);
            g.line(cx + 3.0, cy - 2.0, cx + 3.0, cy + 4.0, col, sw);
        }
        PlDockHit::Sort => {
            g.polyline(&[(cx - 3.0, cy - 7.0), (cx - 3.0, cy + 4.0), (cx - 6.0, cy + 1.0), (cx - 3.0, cy + 4.0), (cx, cy + 1.0)], col, sw);
            g.polyline(&[(cx + 4.0, cy - 4.0), (cx + 4.0, cy + 7.0), (cx + 1.0, cy + 4.0), (cx + 4.0, cy + 7.0), (cx + 7.0, cy + 4.0)], col, sw);
        }
        PlDockHit::Shuffle => {
            g.polyline(&[(cx - 7.0, cy - 6.0), (cx - 3.0, cy - 6.0), (cx + 3.0, cy + 6.0), (cx + 7.0, cy + 6.0)], col, sw);
            g.polyline(&[(cx - 7.0, cy + 6.0), (cx - 3.0, cy + 6.0), (cx + 3.0, cy - 6.0), (cx + 7.0, cy - 6.0)], col, sw);
            g.polyline(&[(cx - 7.0, cy - 6.0), (cx - 7.0, cy + 6.0)], col, sw);
            g.polyline(&[(cx + 7.0, cy - 6.0), (cx + 7.0, cy + 6.0)], col, sw);
        }
        _ => {}
    }
}

fn pl_dock_footer_label(hit: PlDockHit) -> &'static str {
    match hit {
        PlDockHit::Add => "Add File",
        PlDockHit::Remove => "Remove",
        PlDockHit::Clear => "Clear",
        PlDockHit::Sort => "Sort",
        PlDockHit::Shuffle => "Shuffle",
        _ => "",
    }
}

/// Docked playlist side panel, mockup-style: header with item count, a
/// search field, plain numbered rows ("01.  Name — 00:01:45"), and a
/// footer action bar. Uses only the shared dark theme; no other surface
/// changes. Current item gets the accent treatment; missing files dim.
pub fn draw_pl_dock(g: &mut Gfx, w: f32, h: f32, view: &PlDockView) {
    // Glossy glass shell (home landing theme).
    home_glass(g, 0.0, 0.0, w, h, 18.0, false);

    let total = view.items.len();
    let visible = pl_dock_items(view).len();
    let title = if total == 1 {
        format!("MPC Playlist (1 item)")
    } else {
        format!("MPC Playlist ({total} items)")
    };
    // Header row: gradient marker + title.
    g.fill_grad(16.0, PLD_HEAD_H / 2.0 - 8.0, 3.0, 16.0, 1.5, HOME_CYAN, HOME_VIOLET, true);
    let shown = if !view.query.is_empty() && visible != total {
        format!("{title}  ·  {visible} shown")
    } else {
        title
    };
    g.text(27.0, PLD_HEAD_H / 2.0, &shown, 15.0, W_SEMI, HOME_TEXT, Align::Left);
    let more_hov = view.hover == Some(PlDockHit::More);
    if more_hov {
        g.fill_grad(w - 48.0, 6.0, 36.0, 32.0, 9.0, Color::rgba(88, 102, 200, 140), Color::rgba(52, 58, 134, 128), true);
        g.stroke_rect(w - 47.5, 6.5, 35.0, 31.0, 8.5, Color::rgba(170, 185, 255, 120), 1.0);
    }
    for dx in [-5.0f32, 0.0, 5.0] {
        g.fill_circle(w - 30.0 + dx, PLD_HEAD_H / 2.0, 1.7, if more_hov { Color::WHITE } else { HOME_DIM });
    }
    // Sub-line: name + mode, kept quiet like the mockup's status row.
    let mode = match view.repeat_mode {
        1 => " · repeat playlist",
        2 => " · repeat one",
        3 => " · shuffle",
        _ => "",
    };
    if !view.playlist_name.is_empty() {
        let tw = g.text_w(&shown, 15.0, W_SEMI);
        let avail = (w - 56.0) - (27.0 + tw + 10.0);
        if avail > 40.0 {
            let sub = g.elide(&format!("{} · {total} items{mode}", view.playlist_name), 11.0, W_REG, avail);
            g.text(w - 54.0, PLD_HEAD_H / 2.0, &sub, 11.0, W_REG, HOME_DIM, Align::Right);
        }
    }

    // Search field: glossy inset glass, cyan→violet focus.
    let search = pl_dock_rects(w, h)
        .into_iter()
        .find(|(hit, ..)| *hit == PlDockHit::Search)
        .map(|(_, x, y, rw, rh)| (x, y, rw, rh))
        .unwrap_or((12.0, PLD_HEAD_H + 4.0, (w - 24.0).max(60.0), 32.0));
    let focused = view.search_focus;
    let search_hov = view.hover == Some(PlDockHit::Search);
    if focused || search_hov {
        g.stroke_rect(
            search.0 - 1.0,
            search.1 - 1.0,
            search.2 + 2.0,
            search.3 + 2.0,
            9.0,
            Color::rgba(120, 134, 255, if focused { 90 } else { 46 }),
            2.0,
        );
    }
    g.fill_grad(
        search.0,
        search.1,
        search.2,
        search.3,
        8.0,
        Color::rgba(22, 26, 54, 222),
        Color::rgba(13, 15, 34, 232),
        true,
    );
    g.fill_rect(search.0 + 8.0, search.1 + 1.0, (search.2 - 16.0).max(0.0), 1.0, white_a(18), 0.5);
    g.stroke_rect(
        search.0 + 0.5,
        search.1 + 0.5,
        search.2 - 1.0,
        search.3 - 1.0,
        8.0,
        if focused {
            Color::rgba(122, 138, 255, 235)
        } else if search_hov {
            Color::rgba(150, 165, 255, 120)
        } else {
            Color::rgba(150, 165, 255, 58)
        },
        1.0,
    );
    // Magnifier (ring + handle).
    let (mx, my) = (search.0 + 14.0, search.1 + search.3 / 2.0);
    let mcol = if focused { HOME_CYAN } else { HOME_DIM };
    g.polyline(&ellipse_pts(mx - 1.0, my - 1.0, 4.6, 4.6), mcol, 1.5);
    g.line(mx + 2.6, my + 2.6, mx + 6.2, my + 6.2, mcol, 1.7);
    if view.query.is_empty() {
        g.text(search.0 + 28.0, search.1 + search.3 / 2.0, "Search", 12.5, W_REG, HOME_DIM, Align::Left);
    } else {
        g.text(search.0 + 28.0, search.1 + search.3 / 2.0, &view.query, 12.5, W_REG, HOME_TEXT, Align::Left);
    }
    if focused {
        let tw = g.text_w(&view.query, 12.5, W_REG);
        g.line(search.0 + 28.0 + tw + 1.0, search.1 + 7.0, search.0 + 28.0 + tw + 1.0, search.1 + search.3 - 7.0, HOME_CYAN, 1.4);
    }

    // Items.
    if view.items.is_empty() {
        draw_logo(g, w / 2.0, h / 2.0 - 60.0, 64.0);
        g.text(w / 2.0, h / 2.0 - 6.0, "Playlist is empty", 15.0, W_SEMI, HOME_TEXT, Align::Center);
        g.text(w / 2.0, h / 2.0 + 16.0, "Add files, or drop a .mpcpl / .m3u here.", 12.5, W_REG, HOME_DIM, Align::Center);
    } else if visible == 0 {
        g.text(w / 2.0, h / 2.0 - 6.0, "No matches", 15.0, W_SEMI, HOME_TEXT, Align::Center);
        g.text(w / 2.0, h / 2.0 + 16.0, "Try a different search.", 12.5, W_REG, HOME_DIM, Align::Center);
    } else {
        g.push_clip(0.0, PLD_LIST_TOP, w, h - PLD_LIST_TOP - PLD_BOTTOM_RESERVE);
        for (hit, x, y0, rw, rh) in pl_dock_row_rects(view, w) {
            let PlDockHit::Item(idx) = hit else { continue };
            let y = y0 - view.scroll;
            if y + rh < PLD_LIST_TOP || y > h {
                continue;
            }
            let Some(it) = view.items.get(idx) else { continue };
            let current = idx == view.pl_index && !view.idle;
            let marked = view.pl_selected.get(idx).copied().unwrap_or(false);
            let hover = view.hover == Some(hit);
            if current {
                g.fill_grad(
                    x,
                    y + 1.0,
                    rw,
                    rh - 2.0,
                    9.0,
                    Color::rgba(96, 118, 250, 152),
                    Color::rgba(110, 76, 238, 130),
                    true,
                );
                g.fill_rect(x + rw * 0.12, y + 2.0, rw * 0.76, 1.0, white_a(46), 0.5);
                g.stroke_rect(x + 0.5, y + 1.5, rw - 1.0, rh - 3.0, 8.5, Color::rgba(180, 195, 255, 136), 1.0);
            } else if marked {
                g.fill_grad(
                    x,
                    y + 1.0,
                    rw,
                    rh - 2.0,
                    9.0,
                    Color::rgba(74, 86, 176, 136),
                    Color::rgba(42, 48, 114, 124),
                    true,
                );
                g.stroke_rect(x + 0.5, y + 1.5, rw - 1.0, rh - 3.0, 8.5, Color::rgba(165, 180, 255, 96), 1.0);
            } else if hover {
                g.fill_grad(x, y + 1.0, rw, rh - 2.0, 9.0, Color::rgba(255, 255, 255, 18), Color::rgba(255, 255, 255, 8), true);
                g.stroke_rect(x + 0.5, y + 1.5, rw - 1.0, rh - 3.0, 8.5, white_a(28), 1.0);
            }
            if current {
                g.fill_grad(x + 2.0, y + 8.0, 3.0, rh - 16.0, 1.5, HOME_CYAN, HOME_VIOLET, true);
            }
            let exists = it.exists();
            let num_col = if current { HOME_CYAN } else { HOME_DIM };
            g.text(
                x + 34.0,
                y + rh / 2.0,
                &format!("{:02}.", idx + 1),
                12.5,
                if current { W_SEMI } else { W_REG },
                num_col,
                Align::Right,
            );
            let dur = if view.show_durations {
                it.duration_ms.map(|d| fmt_time(d as f64 / 1000.0)).unwrap_or_else(|| "--:--".into())
            } else {
                String::new()
            };
            let dw = if dur.is_empty() { 0.0 } else { g.text_w(&dur, 12.5, W_REG) + 12.0 };
            if !dur.is_empty() {
                g.text(
                    x + rw - 10.0,
                    y + rh / 2.0,
                    &dur,
                    12.5,
                    W_REG,
                    if current { Color::rgb(214, 224, 255) } else { HOME_DIM },
                    Align::Right,
                );
            }
            let name_col = if !exists {
                Color::rgb(170, 118, 126)
            } else if current {
                Color::WHITE
            } else {
                HOME_TEXT
            };
            let tx = x + 44.0;
            let maxw = (x + rw - 10.0 - dw) - tx;
            let label = if exists { it.name() } else { format!("{}  (missing)", it.name()) };
            g.text_elided(tx, y + rh / 2.0, maxw.max(20.0), &label, 13.0, if current { W_SEMI } else { W_REG }, name_col);
        }
        g.pop_clip();
    }

    // Footer: gradient divider + glossy action buttons (footer-local coords,
    // anchored above the bottom controls strip).
    let foot_top = h - PLD_BOTTOM_RESERVE;
    g.fill_grad(12.0, foot_top, w - 24.0, 1.0, 0.0, Color::rgba(150, 165, 255, 64), Color::rgba(150, 165, 255, 8), false);
    for (hit, x, y, rw, rh) in pl_dock_rects(w, h) {
        if !matches!(
            hit,
            PlDockHit::Add | PlDockHit::Remove | PlDockHit::Clear | PlDockHit::Sort | PlDockHit::Shuffle
        ) {
            continue;
        }
        let fy = foot_top + y;
        let hover = view.hover == Some(hit);
        let empty = matches!(hit, PlDockHit::Remove | PlDockHit::Clear) && view.items.is_empty();
        if hover && !empty {
            g.fill_grad(x, fy, rw, rh, 9.0, Color::rgba(86, 98, 192, 146), Color::rgba(50, 56, 130, 132), true);
            g.stroke_rect(x + 0.5, fy + 0.5, rw - 1.0, rh - 1.0, 8.5, Color::rgba(170, 185, 255, 116), 1.0);
        }
        let col = if empty {
            Color::rgba(158, 168, 202, 110)
        } else if hover {
            Color::WHITE
        } else {
            HOME_TEXT
        };
        // Stacked cell: icon on top, label centred below (cells are narrow).
        pl_dock_footer_icon(g, hit, x + rw / 2.0, fy + 13.0, col);
        g.text(x + rw / 2.0, fy + 28.0, pl_dock_footer_label(hit), 10.5, if hover { W_SEMI } else { W_REG }, col, Align::Center);
    }
}

fn props_model(snap: &Snapshot) -> PopupModel {
    let mut rows = vec![RowKind::Title("Item properties".into())];
    if let Some(it) = snap.pl_props.and_then(|i| snap.playlist.get(i)) {
        rows.push(RowKind::Label(it.name()));
        rows.push(RowKind::Info(it.path.to_string_lossy().into_owned()));
        match std::fs::metadata(&it.path) {
            Ok(md) => {
                let mb = md.len() as f64 / 1_048_576.0;
                rows.push(RowKind::Info(format!("Size: {mb:.1} MB")));
            }
            Err(_) => rows.push(RowKind::Info("File not found (missing)".into())),
        }
        if let Some(d) = it.duration_ms {
            rows.push(RowKind::Info(format!("Duration: {}", fmt_time(d as f64 / 1000.0))));
        }
        if let Some(sub) = &it.subtitle {
            rows.push(RowKind::Info(format!("Subtitle: {}", sub.to_string_lossy())));
        }
        rows.push(RowKind::Sep);
        rows.push(item("Explore item", "", false, Action::PlExplore));
        rows.push(item("Play", "", false, Action::PlPlay(snap.pl_props.unwrap_or(0))));
    } else {
        rows.push(RowKind::Info("No item selected".into()));
    }
    rows.push(item("Back", "", false, Action::PlBack));
    PopupModel { width: 446.0, rows }
}

/// Hit test inside the popup content: local logical coords, returns the row index.
pub fn popup_hit(model: &PopupModel, content_h: f32, scroll: f32, lx: f32, ly: f32) -> Option<usize> {
    let x0 = PAD + 8.0;
    let iw = model.width - 16.0;
    if lx < x0 || lx > x0 + iw || ly < PAD || ly > PAD + content_h {
        return None;
    }
    let mut y = PAD + 8.0 - scroll;
    for (i, row) in model.rows.iter().enumerate() {
        let h = row.height();
        if matches!(row, RowKind::Item { .. } | RowKind::PlItem(_)) {
            if ly >= y && ly < y + h {
                return Some(i);
            }
        }
        y += h;
    }
    None
}

/// Seek-preview card on the second popup surface: frame + time label.
pub fn draw_seek_preview(g: &mut Gfx, w: f32, h: f32, pw: u32, ph: u32, pixels: &[u8], secs: f64) {
    tip_frame(g, 0.0, 0.0, w, h, 1.0);
    let img_h = (h - 30.0).max(10.0);
    g.draw_thumb(0x5eed_0000 ^ (secs * 10.0) as u64, pixels, pw, ph, 6.0, 6.0, w - 12.0, img_h - 6.0);
    g.text(w / 2.0, h - 15.0, &fmt_time(secs), 12.5, W_SEMI, TIP_TEXT, Align::Center);
}

pub fn draw_popup(g: &mut Gfx, snap: &Snapshot, model: &PopupModel, content_h: f32, scroll: f32) {
    let accent = accent();
    // Glossy glass panel (home landing theme) for menus / context menus / panels.
    home_glass(g, PAD, PAD, model.width, content_h, 12.0, false);
    g.push_clip(PAD + 1.0, PAD + 1.0, model.width - 2.0, content_h - 2.0);
    let x0 = PAD + 8.0;
    let iw = model.width - 16.0;
    let mut y = PAD + 8.0 - scroll;
    for (i, row) in model.rows.iter().enumerate() {
        let h = row.height();
        let cy = y + h / 2.0;
        match row {
            RowKind::Title(t) => {
                g.fill_grad(x0 + 6.0, cy - 7.0, 3.0, 14.0, 1.5, HOME_CYAN, HOME_VIOLET, true);
                g.text(x0 + 16.0, cy, t, 14.5, W_SEMI, HOME_TEXT, Align::Left);
            }
            RowKind::Label(t) => g.text(x0 + 12.0, cy, t, 11.5, W_REG, HOME_DIM, Align::Left),
            RowKind::Item { text, right, selected, .. } => {
                let hov = snap.hover == Some(Control::PopupRow(i));
                let press = snap.pressed == Some(Control::PopupRow(i)) && hov;
                if hov || press {
                    let (c1, c2) = if press {
                        (Color::rgba(70, 84, 184, 176), Color::rgba(46, 52, 130, 156))
                    } else {
                        (Color::rgba(96, 108, 208, 144), Color::rgba(58, 64, 152, 124))
                    };
                    g.fill_grad(x0, y + 1.0, iw, h - 2.0, 7.0, c1, c2, true);
                    g.fill_rect(x0 + 10.0, y + 2.0, (iw - 20.0).max(0.0), 1.0, white_a(if press { 18 } else { 34 }), 0.5);
                    g.stroke_rect(x0 + 0.5, y + 1.5, iw - 1.0, h - 3.0, 6.5, Color::rgba(172, 186, 255, if press { 84 } else { 126 }), 1.0);
                }
                let col = if *selected { Color::WHITE } else { HOME_TEXT };
                let rw = if right.is_empty() { 0.0 } else { g.text_w(right, 11.5, W_REG) + 12.0 };
                if !right.is_empty() {
                    g.text(x0 + iw - 10.0, cy, right, 11.5, W_REG, if hov { Color::rgb(214, 224, 255) } else { HOME_DIM }, Align::Right);
                }
                if *selected {
                    g.fill_circle(x0 + 11.0, cy, 4.6, Color::rgba(accent.r, accent.g, accent.b, 70));
                    g.fill_circle(x0 + 11.0, cy, 2.6, accent);
                }
                let tx = x0 + if *selected { 20.0 } else { 10.0 };
                let maxw = (x0 + iw - 10.0 - rw) - tx;
                g.text_elided(tx, cy, maxw.max(20.0), text, 13.0, if *selected { W_SEMI } else { W_REG }, col);
            }
            RowKind::PlItem(idx) => {
                let idx = *idx;
                if let Some(it) = snap.playlist.get(idx) {
                    let hov = snap.hover == Some(Control::PopupRow(i));
                    let marked = snap.pl_selected.get(idx).copied().unwrap_or(false);
                    let current = idx == snap.pl_index && !snap.idle;
                    if marked {
                        g.fill_grad(x0, y + 1.0, iw, h - 2.0, 7.0, Color::rgba(78, 88, 178, 140), Color::rgba(44, 50, 118, 126), true);
                        g.stroke_rect(x0 + 0.5, y + 1.5, iw - 1.0, h - 3.0, 6.5, Color::rgba(165, 180, 255, 96), 1.0);
                    } else if hov {
                        g.fill_grad(x0, y + 1.0, iw, h - 2.0, 7.0, Color::rgba(255, 255, 255, 20), Color::rgba(255, 255, 255, 8), true);
                    }
                    if current {
                        g.fill_grad(x0 + 2.0, y + 6.0, 3.0, h - 12.0, 1.5, HOME_CYAN, HOME_VIOLET, true);
                    }
                    let exists = it.exists();
                    let num_col = if current { HOME_CYAN } else { HOME_DIM };
                    g.text(x0 + 30.0, cy, &format!("{}", idx + 1), 11.5, W_REG, num_col, Align::Right);
                    let dur = if snap.pl_show_durations {
                        it.duration_ms.map(|d| fmt_time(d as f64 / 1000.0)).unwrap_or_else(|| "--:--".into())
                    } else {
                        String::new()
                    };
                    let dw = if dur.is_empty() { 0.0 } else { g.text_w(&dur, 11.5, W_REG) + 12.0 };
                    if !dur.is_empty() {
                        g.text(x0 + iw - 10.0, cy, &dur, 11.5, W_REG, HOME_DIM, Align::Right);
                    }
                    let name_col = if !exists {
                        Color::rgb(170, 118, 126)
                    } else if current {
                        Color::WHITE
                    } else {
                        HOME_TEXT
                    };
                    let tx = x0 + 40.0;
                    let maxw = (x0 + iw - 10.0 - dw) - tx;
                    let label = if exists { it.name() } else { format!("{}  (missing)", it.name()) };
                    g.text_elided(tx, cy, maxw.max(20.0), &label, 13.0, if current { W_SEMI } else { W_REG }, name_col);
                }
            }
            RowKind::Soon(t) => {
                g.text(x0 + 10.0, cy, t, 13.0, W_REG, HOME_DIM, Align::Left);
                g.text(x0 + iw - 10.0, cy, "Soon", 11.5, W_SEMI, HOME_DIM, Align::Right);
            }            RowKind::Info(t) => g.text(x0 + 12.0, cy, t, 12.0, W_REG, HOME_DIM, Align::Left),
            RowKind::Sep => g.fill_grad(x0 + 8.0, cy, iw - 16.0, 1.0, 0.0, Color::rgba(150, 165, 255, 66), Color::rgba(150, 165, 255, 14), false),
        }
        y += h;
    }
    g.pop_clip();
}

// ── Idle splash ───────────────────────────────────────────────────────────────

/// RustMPC logo (matches assets/rustmpc.ico): dark rounded tile, light
/// play triangle with a film-strip curve. Embedded as premultiplied BGRA
/// generated from assets/logo-source.jpg by assets/generate-icon.ps1.
pub fn draw_logo(g: &mut Gfx, cx: f32, cy: f32, size: f32) {
    static LOGO: &[u8] = include_bytes!("../assets/logo-256.bgra");
    g.draw_thumb(u64::MAX, LOGO, 256, 256, cx - size / 2.0, cy - size / 2.0, size, size);
}

// ── Left navigation panel (mockup drawer) ─────────────────────────────────────

const NAV_ITEMS: [(NavItem, &str); 9] = [
    (NavItem::Home, "Home"),
    (NavItem::Library, "Library"),
    (NavItem::Playlists, "Playlists"),
    (NavItem::Music, "Music"),
    (NavItem::Favorites, "Favorites"),
    (NavItem::Continue, "Continue"),
    (NavItem::OpenFile, "Open file\u{2026}"),
    (NavItem::OpenFolder, "Open folder\u{2026}"),
    (NavItem::Settings, "Settings"),
];

/// Item rects in panel-local coords; shared by drawing and hit-testing.
/// Section headings (Browse / Open / System) sit between groups; the
/// geometry mirrors draw_left_panel's separators exactly.
fn nav_rects(w: f32, _h: f32) -> Vec<(NavItem, f32, f32, f32, f32)> {
    let mut out = Vec::new();
    let mut y = 92.0;
    for (i, (item, _)) in NAV_ITEMS.iter().enumerate() {
        if i == 6 {
            y += 20.0; // separator + "Open" heading before Open file
        }
        if i == 8 {
            y += 20.0; // separator + "System" heading before Settings
        }
        out.push((*item, 14.0, y, w - 28.0, 44.0));
        y += 48.0;
    }
    out
}

pub fn nav_hit(w: f32, h: f32, x: f32, y: f32) -> Option<NavItem> {
    nav_rects(w, h)
        .into_iter()
        .find(|(_, rx, ry, rw, rh)| x >= *rx && x < rx + rw && y >= *ry && y < ry + rh)
        .map(|(item, ..)| item)
}

fn draw_nav_icon(g: &mut Gfx, item: NavItem, cx: f32, cy: f32, col: Color) {
    let sw = 1.7;
    match item {
        NavItem::Home => {
            g.polyline(&[(cx - 9.0, cy + 1.0), (cx, cy - 8.0), (cx + 9.0, cy + 1.0)], col, sw);
            g.polyline(
                &[(cx - 6.5, cy - 1.0), (cx - 6.5, cy + 8.0), (cx + 6.5, cy + 8.0), (cx + 6.5, cy - 1.0)],
                col,
                sw,
            );
        }
        NavItem::Library => {
            g.stroke_rect(cx - 9.0, cy - 8.0, 18.0, 16.0, 2.5, col, sw);
            for dx in [-5.5f32, 5.5] {
                for dy in [-4.5f32, 0.0, 4.5] {
                    g.fill_circle(cx + dx, cy + dy, 1.3, col);
                }
            }
            g.fill_poly(&[(cx - 2.5, cy - 4.0), (cx - 2.5, cy + 4.0), (cx + 3.5, cy)], col);
        }
        NavItem::Playlists => {
            for dy in [-6.0f32, 0.0, 6.0] {
                g.line(cx - 9.0, cy + dy, cx + 2.0, cy + dy, col, sw);
            }
            g.fill_poly(&[(cx + 4.0, cy - 4.5), (cx + 4.0, cy + 4.5), (cx + 10.0, cy)], col);
        }
        NavItem::Music => {
            g.line(cx + 4.0, cy - 8.0, cx + 4.0, cy + 5.0, col, sw);
            g.line(cx + 4.0, cy - 8.0, cx + 9.0, cy - 6.0, col, sw);
            g.fill_circle(cx + 0.5, cy + 6.0, 3.6, col);
        }
        NavItem::Favorites => {
            g.fill_poly(&star_points(cx, cy, 9.0), col);
        }
        NavItem::Continue => {
            let mut pts = Vec::new();
            for k in 0..=24 {
                let a = k as f32 / 24.0 * std::f32::consts::TAU;
                pts.push((cx + 8.5 * a.cos(), cy + 8.5 * a.sin()));
            }
            g.polyline(&pts, col, sw);
            g.line(cx, cy, cx, cy - 5.0, col, sw);
            g.line(cx, cy, cx + 3.5, cy + 1.5, col, sw);
        }
        NavItem::OpenFile | NavItem::OpenFolder => {
            g.polyline(
                &[
                    (cx - 9.0, cy + 7.0),
                    (cx - 9.0, cy - 6.0),
                    (cx - 3.0, cy - 6.0),
                    (cx - 1.0, cy - 3.5),
                    (cx + 9.0, cy - 3.5),
                    (cx + 9.0, cy + 7.0),
                    (cx - 9.0, cy + 7.0),
                ],
                col,
                sw,
            );
            if item == NavItem::OpenFolder {
                g.line(cx, cy - 1.0, cx, cy + 5.0, col, sw);
                g.line(cx - 3.0, cy + 2.0, cx + 3.0, cy + 2.0, col, sw);
            }
        }
        NavItem::Settings => {
            g.fill_circle(cx, cy, 3.2, col);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                g.line(
                    cx + 5.5 * a.cos(),
                    cy + 5.5 * a.sin(),
                    cx + 8.5 * a.cos(),
                    cy + 8.5 * a.sin(),
                    col,
                    sw,
                );
            }
        }
    }
}

/// Left navigation drawer (mockup theme): logo + name header, section
/// headings, pill-shaped rows with icon + label + count chip, an active
/// accent state, and a stats card pinned to the bottom. Layout is shared
/// with nav_rects so hit-testing never drifts from the paint.
pub fn draw_left_panel(g: &mut Gfx, w: f32, h: f32, nav: &NavView) {
    let accent = accent();
    glass_box(g, 0.0, 0.0, w, h, 0.0, 1.0);
    g.line(w - 0.5, 0.0, w - 0.5, h, white_a(26), 1.0);

    // Header: logo + name + version, with a divider under it.
    draw_logo(g, 38.0, 40.0, 44.0);
    g.text(70.0, 32.0, "RustMPC", 17.0, W_SEMI, PANEL_TEXT, Align::Left);
    g.text(70.0, 53.0, concat!("v", env!("CARGO_PKG_VERSION")), 11.5, W_REG, PANEL_DIM, Align::Left);
    g.line(20.0, 76.0, w - 20.0, 76.0, white_a(22), 1.0);
    g.text(28.0, 92.0 - 12.0, "BROWSE", 10.5, W_SEMI, PANEL_DIM, Align::Left);

    let rects = nav_rects(w, h);
    let open_y = rects
        .iter()
        .find(|(item, ..)| *item == NavItem::OpenFile)
        .map(|(_, _, y, ..)| *y - 20.0 + 12.0)
        .unwrap_or(0.0);
    if open_y > 0.0 {
        g.line(20.0, open_y - 8.0, w - 20.0, open_y - 8.0, white_a(22), 1.0);
        g.text(28.0, open_y, "OPEN", 10.5, W_SEMI, PANEL_DIM, Align::Left);
    }
    let settings_y = rects
        .iter()
        .find(|(item, ..)| *item == NavItem::Settings)
        .map(|(_, _, y, ..)| *y - 20.0 + 12.0)
        .unwrap_or(0.0);
    if settings_y > 0.0 {
        g.line(20.0, settings_y - 8.0, w - 20.0, settings_y - 8.0, white_a(22), 1.0);
        g.text(28.0, settings_y, "SYSTEM", 10.5, W_SEMI, PANEL_DIM, Align::Left);
    }

    for (item, x, y, rw, rh) in rects {
        let label = NAV_ITEMS.iter().find(|(i, _)| *i == item).map(|(_, l)| *l).unwrap_or("");
        let active = nav.active == item;
        let hover = nav.hover == Some(item);
        if active {
            g.fill_rect(x, y, rw, rh, Color::rgba(accent.r, accent.g, accent.b, 52), 10.0);
            g.stroke_rect(x + 0.5, y + 0.5, rw - 1.0, rh - 1.0, 9.5, Color::rgba(accent.r, accent.g, accent.b, 120), 1.0);
            g.fill_rect(x + 2.0, y + 10.0, 3.0, rh - 20.0, accent, 1.5);
        } else if hover {
            g.fill_rect(x, y, rw, rh, white_a(12), 10.0);
        }
        let col = if active {
            Color::WHITE
        } else {
            PANEL_TEXT
        };
        draw_nav_icon(g, item, x + 24.0, y + rh / 2.0, if active { accent } else { col });
        g.text(x + 46.0, y + rh / 2.0, label, 14.0, if active { W_SEMI } else { W_REG }, col, Align::Left);
        let count = match item {
            NavItem::Library => Some(nav.lib_count),
            NavItem::Favorites => Some(nav.fav_count),
            NavItem::Continue => Some(nav.cont_count),
            NavItem::Playlists => Some(nav.playlist_count),
            NavItem::Music => Some(nav.music_count),
            _ => None,
        };
        if let Some(n) = count {
            if n > 0 {
                let tw = g.text_w(&n.to_string(), 11.5, W_SEMI) + 16.0;
                g.fill_rect(x + rw - tw - 10.0, y + rh / 2.0 - 10.0, tw, 20.0, white_a(16), 10.0);
                g.text(x + rw - tw / 2.0 - 10.0, y + rh / 2.0, &n.to_string(), 11.5, W_SEMI, PANEL_DIM, Align::Center);
            }
        }
    }

    // Footer stats card: library totals, accent-tinted, pinned to the bottom.
    // nav_rects starts at 92 with two +20 section gaps (516 + 44 = 560).
    let last_y = 560.0;
    let fy = h - 92.0;
    if fy > last_y + 12.0 {
        g.fill_rect(14.0, fy, w - 28.0, 76.0, Color::rgba(accent.r, accent.g, accent.b, 18), 12.0);
        g.stroke_rect(14.0, fy, w - 28.0, 76.0, 12.0, Color::rgba(accent.r, accent.g, accent.b, 60), 1.0);
        g.text(28.0, fy + 22.0, "Library", 12.5, W_SEMI, PANEL_TEXT, Align::Left);
        let line = format!("{} items  \u{b7}  {} favorites", nav.lib_count, nav.fav_count);
        g.text(28.0, fy + 44.0, &line, 12.0, W_REG, PANEL_DIM, Align::Left);
        let line2 = format!("{} in progress", nav.cont_count);
        g.text(28.0, fy + 62.0, &line2, 12.0, W_REG, PANEL_DIM, Align::Left);
    }
}

// ── Right playlists panel (mockup dock) ──────────────────────────────────────

const PLS_LIST_TOP: f32 = 112.0;

fn pls_rows(view: &PlsView, w: f32) -> Vec<(PlsHit, f32, f32, f32, f32)> {
    let mut out = vec![
        (PlsHit::Close, w - 48.0, 14.0, 36.0, 36.0),
        (PlsHit::AddNew, 14.0, 62.0, 152.0, 36.0),
        (PlsHit::ScanFolder, 174.0, 62.0, (w - 188.0).max(60.0), 36.0),
    ];
    let mut y = PLS_LIST_TOP;
    for (i, e) in view.entries.iter().enumerate() {
        out.push((PlsHit::Toggle(i), 12.0, y, w - 24.0, 54.0));
        out.push((PlsHit::Play(i), w - 58.0, y + 9.0, 36.0, 36.0));
        y += 58.0;
        if e.expanded {
            for j in 0..e.items.len() {
                out.push((PlsHit::Item(i, j), 24.0, y, w - 36.0, 38.0));
                y += 40.0;
            }
            y += 6.0;
        }
    }
    out
}

fn pls_content_h(view: &PlsView) -> f32 {
    let mut y = PLS_LIST_TOP;
    for e in view.entries {
        y += 58.0;
        if e.expanded {
            y += e.items.len() as f32 * 40.0 + 6.0;
        }
    }
    y + 12.0
}

pub fn pls_scroll_max(view: &PlsView, h: f32) -> f32 {
    (pls_content_h(view) - h).max(0.0)
}

pub fn pls_hit(view: &PlsView, w: f32, _h: f32, x: f32, y: f32) -> Option<PlsHit> {
    // Play buttons win over the toggle row under them.
    let rows = pls_rows(view, w);
    for want_play in [true, false] {
        for (hit, rx, ry, rw, rh) in &rows {
            if matches!(hit, PlsHit::Play(_)) != want_play {
                continue;
            }
            let sy = if *ry >= PLS_LIST_TOP { ry - view.scroll } else { *ry };
            if x >= *rx && x < rx + rw && y >= sy && y < sy + rh {
                return Some(*hit);
            }
        }
    }
    None
}

fn draw_pls_header(g: &mut Gfx, w: f32, view: &PlsView, rows: &[(PlsHit, f32, f32, f32, f32)]) {
    // Opaque backdrop so scrolled rows never cover the close button;
    // this header is drawn again after the item list.
    g.fill_grad(0.0, 0.0, w, PLS_LIST_TOP - 4.0, 18.0, Color::rgba(18, 22, 48, 244), Color::rgba(11, 13, 32, 248), true);
    // Title with gradient marker bar + quiet count line.
    g.fill_grad(16.0, 22.0, 3.0, 18.0, 1.5, HOME_CYAN, HOME_VIOLET, true);
    g.text(27.0, 32.0, "Playlists", 19.0, W_SEMI, HOME_TEXT, Align::Left);
    let total: usize = view.entries.iter().map(|e| e.items.len()).sum();
    g.text(
        27.0,
        52.0,
        &format!("{} playlists  \u{b7}  {} items", view.entries.len(), total),
        11.5,
        W_REG,
        HOME_DIM,
        Align::Left,
    );
    let rows = pls_rows(view, w);
    let rect_of = |hit: PlsHit| rows.iter().find(|(x, ..)| *x == hit).map(|(_, x, y, rw, rh)| (*x, *y, *rw, *rh));
    if let Some(r) = rect_of(PlsHit::Close) {
        let hover = view.hover == Some(PlsHit::Close);
        if hover {
            g.fill_grad(r.0, r.1, r.2, r.3, 9.0, Color::rgba(255, 255, 255, 28), Color::rgba(255, 255, 255, 10), true);
            g.stroke_rect(r.0 + 0.5, r.1 + 0.5, r.2 - 1.0, r.3 - 1.0, 8.5, white_a(44), 1.0);
        }
        let (cx, cy) = (r.0 + 18.0, r.1 + 18.0);
        g.line(cx - 6.0, cy - 6.0, cx + 6.0, cy + 6.0, if hover { Color::WHITE } else { HOME_TEXT }, 1.6);
        g.line(cx + 6.0, cy - 6.0, cx - 6.0, cy + 6.0, if hover { Color::WHITE } else { HOME_TEXT }, 1.6);
    }
    for (hit, label) in [(PlsHit::AddNew, "+  Add playlist"), (PlsHit::ScanFolder, "Scan folder\u{2026}")] {
        if let Some(r) = rect_of(hit) {
            draw_home_button(g, r, label, hit == PlsHit::AddNew, view.hover == Some(hit), 13.0);
        }
    }
}

pub fn draw_right_panel(g: &mut Gfx, w: f32, h: f32, view: &PlsView) {
    // Glossy glass shell (home landing theme).
    home_glass(g, 0.0, 0.0, w, h, 18.0, false);
    let rows = pls_rows(view, w);
    draw_pls_header(g, w, view, &rows);
    if view.entries.is_empty() {
        draw_logo(g, w / 2.0, h / 2.0 - 70.0, 72.0);
        g.text(w / 2.0, h / 2.0 - 8.0, "No playlists yet", 15.0, W_SEMI, HOME_TEXT, Align::Center);
        g.text(w / 2.0, h / 2.0 + 16.0, "Add a playlist, or scan a folder of", 12.5, W_REG, HOME_DIM, Align::Center);
        g.text(w / 2.0, h / 2.0 + 36.0, ".mpcpl / .m3u / .m3u8 / .pls files.", 12.5, W_REG, HOME_DIM, Align::Center);
        return;
    }
    g.push_clip(0.0, PLS_LIST_TOP - 4.0, w, h - PLS_LIST_TOP + 4.0);
    for (hit, x, y0, rw, rh) in &rows {
        if *y0 < PLS_LIST_TOP {
            continue;
        }
        let y = y0 - view.scroll;
        if y + rh < PLS_LIST_TOP || y > h {
            continue;
        }
        match *hit {
            PlsHit::Toggle(i) => {
                let e = &view.entries[i];
                let hover = view.hover == Some(PlsHit::Toggle(i));
                home_row(g, *x, y, *rw, *rh, 11.0, hover);
                let (cx, cy) = (x + 20.0, y + rh / 2.0);
                if e.expanded {
                    g.polyline(&[(cx - 5.0, cy - 2.5), (cx, cy + 3.0), (cx + 5.0, cy - 2.5)], HOME_DIM, 1.7);
                } else {
                    g.polyline(&[(cx - 2.5, cy - 5.0), (cx + 3.0, cy), (cx - 2.5, cy + 5.0)], HOME_DIM, 1.7);
                }
                draw_nav_icon(g, NavItem::Playlists, x + 44.0, cy, HOME_ICON);
                let name = g.elide(&e.name, 14.0, W_SEMI, rw - 118.0);
                g.text(x + 64.0, y + 19.0, &name, 14.0, W_SEMI, HOME_TEXT, Align::Left);
                let src = match e.source {
                    crate::playlists::SRC_CREATED => "Created",
                    crate::playlists::SRC_SCANNED => "Scanned",
                    _ => "Recent",
                };
                g.text(x + 64.0, y + 38.0, &format!("{} items  \u{b7}  {src}", e.items.len()), 11.5, W_REG, HOME_DIM, Align::Left);
            }
            PlsHit::Play(i) => {
                let hover = view.hover == Some(PlsHit::Play(i));
                let (cx, cy) = (x + 18.0, y + 18.0);
                // Glossy gradient play orb.
                g.fill_circle(cx, cy + 1.2, 16.4, Color::black(90));
                g.fill_circle(cx, cy, 16.0, if hover { Color::rgb(118, 112, 255) } else { Color::rgb(94, 106, 250) });
                g.fill_circle(cx, cy - 4.0, 11.5, Color::rgba(150, 176, 255, if hover { 110 } else { 78 }));
                g.fill_circle(cx - 4.5, cy - 7.0, 3.6, white_a(if hover { 130 } else { 92 }));
                g.polyline(&ellipse_pts(cx, cy, 16.0, 16.0), Color::rgba(200, 214, 255, if hover { 200 } else { 140 }), 1.2);
                g.fill_poly(&[(cx - 4.0, cy - 6.0), (cx - 4.0, cy + 6.0), (cx + 6.0, cy)], Color::WHITE);
                let _ = i;
            }
            PlsHit::Item(i, j) => {
                let e = &view.entries[i];
                let item = &e.items[j];
                let hover = view.hover == Some(PlsHit::Item(i, j));
                let current = view.current == Some(item.path.as_path());
                if current {
                    g.fill_grad(*x, y, *rw, *rh, 8.0, Color::rgba(96, 118, 250, 152), Color::rgba(110, 76, 238, 130), true);
                    g.stroke_rect(x + 0.5, y + 0.5, rw - 1.0, rh - 1.0, 7.5, Color::rgba(180, 195, 255, 128), 1.0);
                } else if hover {
                    g.fill_grad(*x, y, *rw, *rh, 8.0, Color::rgba(255, 255, 255, 20), Color::rgba(255, 255, 255, 8), true);
                }
                if current {
                    g.fill_grad(*x + 2.0, y + 6.0, 3.0, rh - 12.0, 1.5, HOME_CYAN, HOME_VIOLET, true);
                }
                let missing = !item.exists();
                let col = if missing {
                    Color::rgb(170, 118, 126)
                } else if current {
                    Color::WHITE
                } else {
                    HOME_TEXT
                };
                g.text(x + 12.0, y + rh / 2.0, &format!("{}", j + 1), 11.5, W_REG, if current { HOME_CYAN } else { HOME_DIM }, Align::Left);
                let name = g.elide(&item.name(), 13.0, W_REG, rw - 92.0);
                g.text(x + 38.0, y + rh / 2.0, &name, 13.0, W_REG, col, Align::Left);
                if let Some(d) = item.duration_ms {
                    g.text(x + rw - 10.0, y + rh / 2.0, &fmt_time(d as f64 / 1000.0), 11.5, W_REG, if current { Color::rgb(214, 224, 255) } else { HOME_DIM }, Align::Right);
                }
            }
            _ => {}
        }
    }
    g.pop_clip();
    draw_pls_header(g, w, view, &rows);
}

// ── Home landing (3x2 grid, mockup) ─────────────────────────────────────────
// Glossy dark-glass theme: deep navy/violet backdrop with soft colour glows,
// gradient glass panels, glossy CTA buttons and the mockup hero banner
// (glowing upload orb, floating file-type chips, drag & drop hint).
// Areas: [Continue Watching | Hero (logo + banner + 4 buttons) | YouTube History]
//        [Playlists         | Library                         | Settings & more]

const HOME_TEXT: Color = Color::rgb(238, 241, 250);
const HOME_DIM: Color = Color::rgb(158, 168, 202);
const HOME_CYAN: Color = Color::rgb(84, 214, 255);
const HOME_VIOLET: Color = Color::rgb(139, 108, 255);
const HOME_ICON: Color = Color::rgb(162, 178, 255);
const HOME_BORDER: Color = Color::rgba(150, 165, 255, 46);

fn home_areas(w: f32, h: f32) -> [(f32, f32, f32, f32); 6] {
    let pad = 22.0;
    let gap = 16.0;
    let aw = ((w - pad * 2.0 - gap * 2.0) / 3.0).max(180.0);
    let ah = ((h - pad * 2.0 - gap) / 2.0).max(200.0);
    let mut out = [(0.0, 0.0, 0.0, 0.0); 6];
    for i in 0..6 {
        let col = (i % 3) as f32;
        let row = (i / 3) as f32;
        out[i] = (pad + col * (aw + gap), pad + row * (ah + gap), aw, ah);
    }
    out
}

/// Center hero card for the windowed Home: as large as the window allows
/// (capped so it still reads as one mockup card), never overflowing it.
/// Shared by drawing and hit-testing via home_layout/draw_home.
fn home_center_area(w: f32, h: f32) -> (f32, f32, f32, f32) {
    let pad = if w < 560.0 || h < 420.0 { 14.0 } else { 22.0 };
    let aw = (w - pad * 2.0).clamp(280.0, 560.0).min((w - 16.0).max(240.0));
    let ah = (h - pad * 2.0).clamp(300.0, 560.0).min((h - 16.0).max(240.0));
    ((w - aw) / 2.0, (h - ah) / 2.0, aw, ah)
}

/// Soft radial glow built from stacked translucent circles.
fn home_glow(g: &mut Gfx, cx: f32, cy: f32, radius: f32, c: Color, strength: f32) {
    let steps = 18usize;
    for i in (0..steps).rev() {
        let t = i as f32 / steps as f32;
        let r = radius * (0.18 + 0.82 * t);
        let a = ((1.0 - t).powf(2.0) * strength).round() as u8;
        if a > 0 {
            g.fill_circle(cx, cy, r, Color::rgba(c.r, c.g, c.b, a));
        }
    }
}

fn ellipse_pts(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<(f32, f32)> {
    let n = 40usize;
    (0..=n)
        .map(|i| {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            (cx + rx * a.cos(), cy + ry * a.sin())
        })
        .collect()
}

/// Glossy glass panel: gradient fill, soft shadow, lit border + top edge.
fn home_glass(g: &mut Gfx, x: f32, y: f32, w: f32, h: f32, r: f32, hover: bool) {
    shadow(g, x, y, w, h, r, if hover { 0.62 } else { 0.5 });
    let (top, bot) = if hover {
        (Color::rgba(40, 46, 88, 232), Color::rgba(20, 22, 46, 236))
    } else {
        (Color::rgba(28, 32, 58, 224), Color::rgba(14, 16, 32, 234))
    };
    g.fill_grad(x, y, w, h, r, top, bot, true);
    // Violet sheen across the top of the glass.
    g.fill_grad(
        x + 1.5,
        y + 1.5,
        w - 3.0,
        (h * 0.34).min(74.0),
        (r - 1.5).max(0.0),
        Color::rgba(120, 130, 255, 26),
        Color::rgba(120, 130, 255, 0),
        true,
    );
    // Lit border + glossy top edge.
    g.stroke_rect(
        x + 0.5,
        y + 0.5,
        w - 1.0,
        h - 1.0,
        (r - 0.5).max(0.0),
        if hover { Color::rgba(165, 180, 255, 96) } else { HOME_BORDER },
        1.0,
    );
    let inset = r * 0.95;
    g.fill_rect(x + inset, y + 1.2, (w - inset * 2.0).max(0.0), 1.0, white_a(30), 0.5);
}

/// Glossy inner tile / row (used for lists and the Settings tiles).
fn home_row(g: &mut Gfx, x: f32, y: f32, w: f32, h: f32, r: f32, hover: bool) {
    if hover {
        g.fill_grad(x, y, w, h, r, Color::rgba(78, 88, 178, 150), Color::rgba(42, 46, 108, 140), true);
        g.stroke_rect(x + 0.5, y + 0.5, w - 1.0, h - 1.0, (r - 0.5).max(0.0), Color::rgba(170, 185, 255, 120), 1.0);
    } else {
        g.fill_grad(x, y, w, h, r, Color::rgba(255, 255, 255, 16), Color::rgba(255, 255, 255, 6), true);
        g.stroke_rect(x + 0.5, y + 0.5, w - 1.0, h - 1.0, (r - 0.5).max(0.0), white_a(20), 1.0);
    }
    g.fill_rect(x + r * 0.8, y + 1.0, (w - r * 1.6).max(0.0), 1.0, white_a(if hover { 26 } else { 16 }), 0.5);
}

/// Glossy CTA button: primary = blue→violet gradient pill like the mockup
/// "Open File"; secondary = dark glass with a lit border.
fn draw_home_button(g: &mut Gfx, r: (f32, f32, f32, f32), label: &str, primary: bool, hover: bool, size: f32) {
    let (x, y, w, h) = r;
    shadow(g, x, y + 1.0, w, h, 10.0, if primary { 0.55 } else { 0.32 });
    if primary {
        let (c1, c2) = if hover {
            (Color::rgb(98, 142, 255), Color::rgb(128, 90, 252))
        } else {
            (Color::rgb(78, 122, 250), Color::rgb(108, 73, 242))
        };
        g.fill_grad(x, y, w, h, 10.0, c1, c2, true);
        g.fill_grad(x + 2.5, y + 1.2, w - 5.0, h * 0.44, 8.0, white_a(if hover { 76 } else { 58 }), white_a(0), true);
        g.stroke_rect(x + 0.5, y + 0.5, w - 1.0, h - 1.0, 9.5, Color::rgba(196, 210, 255, if hover { 210 } else { 150 }), 1.2);
        g.text(x + w / 2.0, y + h / 2.0, label, size, W_SEMI, Color::WHITE, Align::Center);
    } else {
        let (c1, c2) = if hover {
            (Color::rgb(52, 60, 106), Color::rgb(38, 44, 84))
        } else {
            (Color::rgb(38, 44, 78), Color::rgb(26, 30, 58))
        };
        g.fill_grad(x, y, w, h, 10.0, c1, c2, true);
        g.fill_grad(x + 2.5, y + 1.2, w - 5.0, h * 0.44, 8.0, white_a(if hover { 42 } else { 28 }), white_a(0), true);
        g.stroke_rect(x + 0.5, y + 0.5, w - 1.0, h - 1.0, 9.5, Color::rgba(165, 180, 255, if hover { 136 } else { 78 }), 1.2);
        g.text(x + w / 2.0, y + h / 2.0, label, size, W_REG, HOME_TEXT, Align::Center);
    }
}

/// Hero geometry shared by drawing and hit-testing: header height, drop
/// banner rect, and the 2x2 glossy button rects.
fn home_hero_geom(x: f32, y: f32, aw: f32, ah: f32) -> (f32, (f32, f32, f32, f32), [(f32, f32, f32, f32); 4]) {
    let compact = ah < 280.0;
    let header_h = if compact { 48.0 } else { 62.0 };
    let btn_h = if compact { 32.0 } else { 38.0 };
    let btn_gap = if compact { 7.0 } else { 9.0 };
    let footer = 2.0 * btn_h + btn_gap + 12.0;
    let bx = x + 12.0;
    let bw = aw - 24.0;
    let bh = (ah - header_h - footer - 8.0).max(80.0);
    let banner = (bx, y + header_h, bw, bh);
    let col_w = (bw - 8.0) / 2.0;
    let gy = y + ah - 12.0 - 2.0 * btn_h - btn_gap;
    let rects = [
        (bx, gy, col_w, btn_h),
        (bx + col_w + 8.0, gy, col_w, btn_h),
        (bx, gy + btn_h + btn_gap, col_w, btn_h),
        (bx + col_w + 8.0, gy + btn_h + btn_gap, col_w, btn_h),
    ];
    (header_h, banner, rects)
}

fn home_layout(view: &HomeView, w: f32, h: f32) -> Vec<(HomeHit, f32, f32, f32, f32)> {
    let a = home_areas(w, h);
    let mut hits: Vec<(HomeHit, f32, f32, f32, f32)> = Vec::new();
    if view.playing {
        hits.push((HomeHit::Close, w - 52.0, 8.0, 36.0, 36.0));
    }
    if view.center_only {
        // Windowed Home: hero buttons only, from the same centered card
        // draw_home renders.
        let (x, y, aw, ah) = home_center_area(w, h);
        let (_header_h, _banner, btns) = home_hero_geom(x, y, aw, ah);
        for (hit, r) in [HomeHit::OpenFile, HomeHit::OpenFolder, HomeHit::StreamUrl, HomeHit::LoadPlaylist].iter().zip(btns.iter()) {
            hits.push((*hit, r.0, r.1, r.2, r.3));
        }
        return hits;
    }
    // 1. Continue Watching: recent files as rows.
    let (x, y, aw, ah) = a[0];
    let rows = (((ah - 64.0) / 58.0).floor() as usize).clamp(1, 6);
    for i in 0..view.recent.len().min(rows) {
        hits.push((HomeHit::Recent(i), x + 12.0, y + 52.0 + i as f32 * 58.0, aw - 24.0, 52.0));
    }
    // 2. Hero: logo + drop banner + four glossy buttons (2x2).
    let (x, y, aw, ah) = a[1];
    let (_header_h, _banner, btns) = home_hero_geom(x, y, aw, ah);
    for (hit, r) in [HomeHit::OpenFile, HomeHit::OpenFolder, HomeHit::StreamUrl, HomeHit::LoadPlaylist].iter().zip(btns.iter()) {
        hits.push((*hit, r.0, r.1, r.2, r.3));
    }
    // 3. YouTube History (soon).
    let (x, y, aw, _ah) = a[2];
    hits.push((HomeHit::Soon(0), x + 12.0, y + 52.0, aw - 24.0, 52.0));
    // 4. Playlists.
    let (x, y, aw, ah) = a[3];
    hits.push((HomeHit::OpenPlaylists, x + aw - 92.0, y + 10.0, 80.0, 28.0));
    let rows = (((ah - 64.0) / 50.0).floor() as usize).clamp(1, 6);
    for i in 0..view.playlists.len().min(rows) {
        hits.push((HomeHit::Playlist(i), x + 12.0, y + 52.0 + i as f32 * 50.0, aw - 24.0, 44.0));
    }
    // 5. Library.
    let (x, y, aw, ah) = a[4];
    hits.push((HomeHit::OpenLibrary, x + aw - 92.0, y + 10.0, 80.0, 28.0));
    let rows = (((ah - 128.0) / 50.0).floor() as usize).clamp(0, 5);
    for fi in 0..view.folders.len().min(rows) {
        hits.push((HomeHit::FolderToggle(fi), x + 12.0, y + 52.0 + fi as f32 * 50.0, aw - 24.0, 44.0));
    }
    hits.push((HomeHit::AddFolder, x + 12.0, y + ah - 56.0, aw - 24.0, 40.0));
    // 6. Settings & more.
    let (x, y, aw, ah) = a[5];
    let tw = (aw - 36.0) / 2.0;
    // Tile height grows with the panel (clamped) so icon + label +
    // subtitle always fit; draw anchors text to this same rect.
    let th = ((ah - 76.0) / 2.0).clamp(62.0, 76.0);
    hits.push((HomeHit::Settings, x + 12.0, y + 52.0, tw, th));
    hits.push((HomeHit::OpenFavorites, x + 24.0 + tw, y + 52.0, tw, th));
    hits.push((HomeHit::Music, x + 12.0, y + 64.0 + th, tw, th));
    hits.push((HomeHit::MiniPlayer, x + 24.0 + tw, y + 64.0 + th, tw, th));
    hits
}

pub fn home_scroll_max(_view: &HomeView, _w: f32, _h: f32) -> f32 {
    0.0
}

pub fn home_hit(view: &HomeView, w: f32, h: f32, x: f32, y: f32) -> Option<HomeHit> {
    for (hit, rx, ry, rw, rh) in home_layout(view, w, h).iter().rev() {
        if x >= *rx && x < rx + rw && y >= *ry && y < ry + rh {
            return Some(*hit);
        }
    }
    None
}

/// Library entry indices whose rows are on screen (thumbnail requests).
pub fn home_visible_entries(view: &HomeView, _w: f32, _h: f32) -> Vec<usize> {
    let mut out = Vec::new();
    if view.center_only {
        return out;
    }
    for r in view.recent.iter().take(6) {
        if let Some(pos) = view.entries.iter().position(|e| e.path == r.path) {
            out.push(pos);
        }
    }
    out
}

fn home_panel(g: &mut Gfx, r: (f32, f32, f32, f32), title: &str) {
    home_glass(g, r.0, r.1, r.2, r.3, 18.0, false);
    // Gradient marker bar + title, then a fading divider (mockup headers).
    g.fill_grad(r.0 + 18.0, r.1 + 19.0, 3.0, 14.0, 1.5, HOME_CYAN, HOME_VIOLET, true);
    g.text(r.0 + 28.0, r.1 + 26.0, title, 16.0, W_SEMI, HOME_TEXT, Align::Left);
    g.fill_grad(
        r.0 + 16.0,
        r.1 + 43.0,
        r.2 - 32.0,
        1.0,
        0.0,
        Color::rgba(150, 165, 255, 52),
        Color::rgba(150, 165, 255, 0),
        false,
    );
}

fn home_soon_badge(g: &mut Gfx, x: f32, y: f32) {
    g.fill_grad(x, y - 10.0, 46.0, 20.0, 10.0, Color::rgba(128, 96, 255, 214), Color::rgba(74, 112, 250, 204), true);
    g.text(x + 23.0, y, "Soon", 11.0, W_SEMI, Color::WHITE, Align::Center);
}

/// Hero panel: logo + two-tone wordmark, the big drop banner with the
/// glowing upload orb and floating file-type chips, and the 4 glossy buttons.
fn draw_home_hero(g: &mut Gfx, area: (f32, f32, f32, f32), view: &HomeView) {
    let (x, y, aw, ah) = area;
    let (header_h, banner, btns) = home_hero_geom(x, y, aw, ah);
    let compact = ah < 280.0;
    let cx = x + aw / 2.0;
    home_glass(g, x, y, aw, ah, 18.0, false);

    // Header: logo tile + two-tone wordmark (white "Rust", rust-orange "MPC"
    // like the mockup wordmark) + the same tagline.
    let word_size = if compact { 21.0 } else { 25.0 };
    let w1 = g.text_w("Rust", word_size, W_SEMI);
    let w2 = g.text_w("MPC", word_size, W_SEMI);
    let logo_s = if compact { 30.0 } else { 36.0 };
    let gap = 7.0;
    let total = logo_s + gap + w1 + w2;
    let left = cx - total / 2.0;
    let hcy = y + header_h * 0.42;
    draw_logo(g, left + logo_s / 2.0, hcy, logo_s);
    g.text(left + logo_s + gap, hcy, "Rust", word_size, W_SEMI, HOME_TEXT, Align::Left);
    g.text(left + logo_s + gap + w1, hcy, "MPC", word_size, W_SEMI, Color::rgb(255, 138, 66), Align::Left);
    g.text(
        cx,
        y + header_h - 11.0,
        "Sleek player, MPC-class efficiency",
        if compact { 10.5 } else { 11.5 },
        W_REG,
        HOME_DIM,
        Align::Center,
    );

    // ── Big drop banner (mockup: glowing upload orb + floating file chips) ──
    let (bx, by, bw, bh) = banner;
    g.stroke_rect(bx - 1.0, by - 1.0, bw + 2.0, bh + 2.0, 15.0, Color::rgba(120, 110, 255, 34), 2.4);
    g.fill_grad(bx, by, bw, bh, 14.0, Color::rgba(44, 48, 100, 186), Color::rgba(18, 18, 44, 206), true);
    g.fill_grad(bx + 1.0, by + 1.0, bw - 2.0, bh * 0.5, 13.0, Color::rgba(140, 140, 255, 30), Color::rgba(140, 140, 255, 0), true);
    g.stroke_rect(bx + 0.5, by + 0.5, bw - 1.0, bh - 1.0, 13.5, Color::rgba(150, 165, 255, 84), 1.1);

    let orb_area = (bh - 46.0).max(38.0);
    let s = (orb_area / 100.0).clamp(0.55, 1.15);
    let ox = cx;
    let oy = by + orb_area * 0.52;
    let hx = (bw / 377.0).clamp(0.62, 1.0);
    let vs = if compact { s * 0.62 } else { s };

    // Halo + platform rings behind the orb.
    home_glow(g, ox, oy, 56.0 * s, Color::rgb(112, 104, 255), 8.0);
    home_glow(g, ox, oy, 32.0 * s, Color::rgb(84, 200, 255), 8.0);
    g.polyline(&ellipse_pts(ox, oy + 17.0 * s, 36.0 * s, 12.5 * s), Color::rgba(160, 142, 255, 130), 1.5);
    g.polyline(&ellipse_pts(ox, oy + 17.0 * s, 25.0 * s, 8.5 * s), Color::rgba(96, 206, 255, 150), 1.3);
    g.polyline(&ellipse_pts(ox, oy + 17.0 * s, 14.0 * s, 4.5 * s), Color::rgba(205, 222, 255, 130), 1.1);

    // Sparkle dots around the orb.
    for (sx, sy, sr, col) in [
        (-70.0f32, -40.0f32, 1.4f32, Color::rgba(130, 220, 255, 180)),
        (74.0, 34.0, 1.2, Color::rgba(170, 150, 255, 170)),
        (-116.0, 24.0, 1.1, Color::rgba(130, 220, 255, 140)),
        (118.0, -24.0, 1.0, Color::rgba(170, 150, 255, 140)),
    ] {
        g.fill_circle(ox + sx * s * hx, oy + sy * vs, sr * s.max(0.7), col);
    }

    // Glossy orb with the upload glyph.
    let orad = 19.0 * s;
    g.fill_circle(ox, oy, orad + 2.2, Color::rgba(140, 170, 255, 64));
    g.fill_circle(ox, oy, orad, Color::rgb(62, 102, 240));
    g.fill_circle(ox, oy - orad * 0.30, orad * 0.72, Color::rgba(132, 170, 255, 96));
    g.fill_circle(ox - orad * 0.30, oy - orad * 0.48, orad * 0.24, white_a(120));
    g.polyline(&ellipse_pts(ox, oy, orad, orad), Color::rgba(200, 214, 255, 150), 1.2);
    let k = s.clamp(0.62, 1.0);
    let iw = (1.9 * k).max(1.3);
    g.polyline(
        &[
            (ox - 8.0 * k, oy + 3.5 * k),
            (ox - 8.0 * k, oy + 8.0 * k),
            (ox + 8.0 * k, oy + 8.0 * k),
            (ox + 8.0 * k, oy + 3.5 * k),
        ],
        Color::WHITE,
        iw,
    );
    g.line(ox, oy + 5.5 * k, ox, oy - 6.5 * k, Color::WHITE, iw);
    g.polyline(
        &[(ox - 4.4 * k, oy - 2.2 * k), (ox, oy - 6.5 * k), (ox + 4.4 * k, oy - 2.2 * k)],
        Color::WHITE,
        iw,
    );

    // Floating file-type chips around the orb (mockup).
    let chips: [(&str, f32, f32); 8] = [
        ("MKV", -96.0, 2.0),
        ("MP4", -66.0, -17.0),
        ("AVI", -35.0, -34.0),
        ("WEBM", -54.0, 23.0),
        ("MKA", 58.0, -33.0),
        ("M3U", 84.0, -15.0),
        ("M3U8", 102.0, 4.0),
        ("SRT", 47.0, 22.0),
    ];
    // Chips need room around the orb; in a short/narrow banner they would
    // collide with the captions, so they drop out instead of overlapping.
    let show_chips = bw >= 340.0 && bh >= 108.0;
    for (label, dx, dy) in chips {
        if !show_chips {
            break;
        }
        let ccx = ox + dx * s * hx;
        let ccy = oy + dy * vs;
        let tw = g.text_w(label, 9.0, W_SEMI);
        let cw = tw + 12.0;
        let ch = 16.0;
        g.fill_rect(ccx - cw / 2.0 + 0.5, ccy - ch / 2.0 + 1.5, cw, ch, Color::black(70), 4.5);
        g.fill_grad(
            ccx - cw / 2.0,
            ccy - ch / 2.0,
            cw,
            ch,
            4.5,
            Color::rgba(48, 54, 104, 236),
            Color::rgba(26, 30, 64, 236),
            true,
        );
        g.stroke_rect(ccx - cw / 2.0 + 0.5, ccy - ch / 2.0 + 0.5, cw - 1.0, ch - 1.0, 4.0, Color::rgba(165, 180, 255, 86), 1.0);
        g.text(ccx, ccy, label, 9.0, W_SEMI, Color::rgb(228, 233, 252), Align::Center);
    }

    // Banner captions.
    let title_size = if compact { 12.5 } else { 14.0 };
    let title_y = if bh >= 96.0 { by + bh - 40.0 } else { by + bh - 24.0 };
    g.text(cx, title_y, "Drag & Drop Media Here to Play", title_size, W_SEMI, Color::WHITE, Align::Center);
    if bh >= 96.0 {
        g.text(cx, by + bh - 21.0, "Or browse local video, audio, playlists, and subtitles", 10.5, W_REG, HOME_DIM, Align::Center);
    }

    // Glossy action buttons (2x2): primary "Open File" + three glass buttons.
    let labels: [(&str, bool, bool); 4] = [
        ("Open File", true, false),
        ("Open Folder", false, false),
        ("Stream URL", false, true),
        ("Load Playlist", false, false),
    ];
    let button_hits = [HomeHit::OpenFile, HomeHit::OpenFolder, HomeHit::StreamUrl, HomeHit::LoadPlaylist];
    for (i, (label, primary, soon)) in labels.iter().enumerate() {
        let r = btns[i];
        draw_home_button(
            g,
            r,
            label,
            *primary,
            view.hover == Some(button_hits[i]),
            if compact { 12.0 } else { 13.0 },
        );
        if *soon && r.2 >= 180.0 {
            home_soon_badge(g, r.0 + r.2 - 50.0, r.1 + r.3 / 2.0);
        }
    }
}

pub fn draw_home(g: &mut Gfx, w: f32, h: f32, view: &HomeView) {
    // Mockup backdrop: deep navy/purple with violet, blue and cyan glows.
    g.fill_grad(0.0, 0.0, w, h, 0.0, Color::rgb(8, 11, 22), Color::rgb(17, 12, 34), true);
    home_glow(g, w * 0.54, h * 0.16, w * 0.44, Color::rgb(104, 84, 255), 7.5);
    home_glow(g, w * 0.10, h * 0.94, w * 0.34, Color::rgb(54, 104, 255), 6.5);
    home_glow(g, w * 0.92, h * 0.12, w * 0.28, Color::rgb(150, 76, 226), 6.0);
    home_glow(g, w * 0.46, h * 0.56, w * 0.30, Color::rgb(70, 74, 214), 4.5);
    home_glow(g, w * 0.80, h * 0.86, w * 0.26, Color::rgb(46, 150, 226), 4.0);

    let a = home_areas(w, h);
    let hits = home_layout(view, w, h);
    let rect_of = |hit: HomeHit| hits.iter().find(|(x, ..)| *x == hit).map(|(_, x, y, rw, rh)| (*x, *y, *rw, *rh));

    if view.center_only {
        // Windowed (not maximized/fullscreen): only the middle hero card,
        // centered and sized to the window so logo, chips, captions and
        // buttons never overlap. The 3x2 grid returns on maximize/fullscreen.
        draw_home_hero(g, home_center_area(w, h), view);
        if let Some(r) = rect_of(HomeHit::Close) {
            if view.hover == Some(HomeHit::Close) {
                g.fill_rect(r.0, r.1, r.2, r.3, white_a(18), 8.0);
            }
            let (cx, cy) = (r.0 + 18.0, r.1 + 18.0);
            g.line(cx - 6.0, cy - 6.0, cx + 6.0, cy + 6.0, HOME_TEXT, 1.6);
            g.line(cx + 6.0, cy - 6.0, cx - 6.0, cy + 6.0, HOME_TEXT, 1.6);
        }
        return;
    }

    // 1. Continue Watching (recent files)
    home_panel(g, a[0], "Continue Watching");
    if view.recent.is_empty() {
        g.text(a[0].0 + 18.0, a[0].1 + 76.0, "Nothing played yet.", 13.0, W_REG, HOME_DIM, Align::Left);
        g.text(a[0].0 + 18.0, a[0].1 + 98.0, "Open a file and it will show up here.", 12.0, W_REG, HOME_DIM, Align::Left);
    }
    for (hit, x, y, rw, rh) in &hits {
        if let HomeHit::Recent(i) = *hit {
            if let Some(r) = view.recent.get(i) {
                let hover = view.hover == Some(*hit);
                home_row(g, *x, *y, *rw, *rh, 11.0, hover);
                let entry = view.entries.iter().find(|e| e.path == r.path);
                let mut drew = false;
                if let Some(e) = entry {
                    let key = thumb_key(e);
                    if let Some(Some((pw, ph, pixels))) = view.thumbs.get(&key) {
                        g.draw_thumb(key, pixels, *pw, *ph, x + 6.0, y + 6.0, 72.0, rh - 12.0);
                        drew = true;
                    }
                }
                if !drew {
                    g.fill_rect(x + 6.0, y + 6.0, 72.0, rh - 12.0, Color::rgba(26, 32, 62, 220), 8.0);
                    let music = matches!(ext_of(&r.path).as_str(), "mp3" | "flac" | "wav" | "ogg" | "m4a" | "aac" | "opus");
                    draw_nav_icon(g, if music { NavItem::Music } else { NavItem::Library }, x + 42.0, y + rh / 2.0, HOME_ICON);
                }
                let title = r.path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let t = g.elide(&title, 13.5, W_SEMI, rw - 96.0);
                g.text(x + 90.0, y + 19.0, &t, 13.5, W_SEMI, HOME_TEXT, Align::Left);
                let meta = match entry {
                    Some(e) if e.in_progress() => format!("Resume at {}", fmt_time(e.resume_secs)),
                    Some(e) => e.folder_name(),
                    None => r.path.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                };
                let m = g.elide(&meta, 11.5, W_REG, rw - 96.0);
                g.text(x + 90.0, y + 38.0, &m, 11.5, W_REG, HOME_DIM, Align::Left);
                if let Some(e) = entry {
                    if e.in_progress() {
                        if let Some(d) = e.duration_ms {
                            if d > 0 {
                                let frac = (e.resume_secs * 1000.0 / d as f64).clamp(0.0, 1.0) as f32;
                                g.fill_rect(x + 6.0, y + rh - 6.0, rw - 12.0, 3.0, white_a(34), 1.5);
                                g.fill_grad(x + 6.0, y + rh - 6.0, ((rw - 12.0) * frac).max(2.0), 3.0, 1.5, HOME_CYAN, HOME_VIOLET, false);
                            }
                        }
                    }
                }
            }
        }
    }

    // 2. Hero: logo + drop banner + four glossy buttons (mockup center)
    draw_home_hero(g, a[1], view);

    // 3. YouTube History (soon)
    home_panel(g, a[2], "YouTube History");
    home_soon_badge(g, a[2].0 + a[2].2 - 64.0, a[2].1 + 26.0);
    g.text(a[2].0 + 18.0, a[2].1 + 76.0, "Your watched YouTube videos", 13.0, W_REG, HOME_DIM, Align::Left);
    g.text(a[2].0 + 18.0, a[2].1 + 98.0, "will appear here.", 13.0, W_REG, HOME_DIM, Align::Left);
    for i in 0..3 {
        let y = a[2].1 + 124.0 + i as f32 * 58.0;
        if y + 52.0 < a[2].1 + a[2].3 - 10.0 {
            home_row(g, a[2].0 + 12.0, y, a[2].2 - 24.0, 52.0, 11.0, false);
            g.fill_rect(a[2].0 + 18.0, y + 6.0, 72.0, 40.0, Color::rgba(26, 32, 62, 200), 8.0);
            g.fill_rect(a[2].0 + 102.0, y + 14.0, (a[2].2 - 150.0).max(40.0), 10.0, white_a(12), 5.0);
            g.fill_rect(a[2].0 + 102.0, y + 32.0, (a[2].2 - 200.0).max(30.0), 8.0, white_a(8), 4.0);
        }
    }

    // 4. Playlists
    home_panel(g, a[3], "Playlists");
    if let Some(r) = rect_of(HomeHit::OpenPlaylists) {
        let hover = view.hover == Some(HomeHit::OpenPlaylists);
        g.text(r.0 + r.2, r.1 + r.3 / 2.0, "All", 12.5, W_REG, if hover { Color::WHITE } else { HOME_CYAN }, Align::Right);
    }
    if view.playlists.is_empty() {
        g.text(a[3].0 + 18.0, a[3].1 + 76.0, "No playlists yet.", 13.0, W_REG, HOME_DIM, Align::Left);
        g.text(a[3].0 + 18.0, a[3].1 + 98.0, "Load one, or scan a playlist folder.", 12.0, W_REG, HOME_DIM, Align::Left);
    }
    for (hit, x, y, rw, rh) in &hits {
        if let HomeHit::Playlist(i) = *hit {
            if let Some(p) = view.playlists.get(i) {
                let hover = view.hover == Some(*hit);
                home_row(g, *x, *y, *rw, *rh, 11.0, hover);
                draw_nav_icon(g, NavItem::Playlists, x + 26.0, y + rh / 2.0, HOME_ICON);
                let t = g.elide(&p.name, 14.0, W_SEMI, rw - 150.0);
                g.text(x + 48.0, y + rh / 2.0, &t, 14.0, W_SEMI, HOME_TEXT, Align::Left);
                g.text(x + rw - 14.0, y + rh / 2.0, &format!("{} items", p.items.len()), 11.5, W_REG, HOME_DIM, Align::Right);
            }
        }
    }

    // 5. Library
    home_panel(g, a[4], "Library");
    if let Some(r) = rect_of(HomeHit::OpenLibrary) {
        let hover = view.hover == Some(HomeHit::OpenLibrary);
        g.text(r.0 + r.2, r.1 + r.3 / 2.0, "Open", 12.5, W_REG, if hover { Color::WHITE } else { HOME_CYAN }, Align::Right);
    }
    g.text(
        a[4].0 + 18.0,
        a[4].1 + 44.0,
        &format!("{} items  \u{b7}  {} folders", view.entries.len(), view.folders.len()),
        11.5,
        W_REG,
        HOME_DIM,
        Align::Left,
    );
    if view.folders.is_empty() {
        g.text(a[4].0 + 18.0, a[4].1 + 84.0, "No library folders yet.", 13.0, W_REG, HOME_DIM, Align::Left);
    }
    for (hit, x, y, rw, rh) in &hits {
        if let HomeHit::FolderToggle(fi) = *hit {
            if let Some(folder) = view.folders.get(fi) {
                let hover = view.hover == Some(*hit);
                home_row(g, *x, *y, *rw, *rh, 11.0, hover);
                draw_nav_icon(g, NavItem::OpenFolder, x + 26.0, y + rh / 2.0, HOME_ICON);
                let name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| folder.display().to_string());
                let count = view.entries.iter().filter(|e| e.path.starts_with(folder)).count();
                let t = g.elide(&name, 14.0, W_SEMI, rw - 150.0);
                g.text(x + 48.0, y + 18.0, &t, 14.0, W_SEMI, HOME_TEXT, Align::Left);
                g.text(x + 48.0, y + 36.0, &format!("{} items", count), 11.5, W_REG, HOME_DIM, Align::Left);
            }
        }
    }
    if let Some(r) = rect_of(HomeHit::AddFolder) {
        let hover = view.hover == Some(HomeHit::AddFolder);
        draw_home_button(g, r, "+  Add folder", false, hover, 13.0);
    }

    // 6. Settings & more
    home_panel(g, a[5], "Settings & More");
    for (hit, label, sub, soon) in [
        (HomeHit::Settings, "Settings", "Player options", false),
        (HomeHit::OpenFavorites, "Favorites", "Starred items", false),
        (HomeHit::Music, "Music", "Music library", false),
        (HomeHit::MiniPlayer, "Mini Player", "Compact mode", false),
    ] {
        if let Some(r) = rect_of(hit) {
            let hover = view.hover == Some(hit);
            home_row(g, r.0, r.1, r.2, r.3, 12.0, hover);
            let icon = match hit {
                HomeHit::Settings => NavItem::Settings,
                HomeHit::OpenFavorites => NavItem::Favorites,
                HomeHit::Music => NavItem::Music,
                _ => NavItem::Library,
            };
            // Anchor to tile height: subtitle keeps 14px from the
            // bottom edge so its line box stays inside the border.
            let sub_y = r.1 + r.3 - 14.0;
            let label_y = sub_y - 15.0;
            draw_nav_icon(g, icon, r.0 + 24.0, label_y - 22.0, HOME_ICON);
            let label = g.elide(label, 13.5, W_SEMI, r.2 - 28.0);
            let sub = g.elide(sub, 10.5, W_REG, r.2 - 28.0);
            g.text(r.0 + 14.0, label_y, &label, 13.5, W_SEMI, HOME_TEXT, Align::Left);
            g.text(r.0 + 14.0, sub_y, &sub, 10.5, W_REG, HOME_DIM, Align::Left);
            if soon {
                home_soon_badge(g, r.0 + r.2 - 56.0, r.1 + 20.0);
            }
        }
    }

    if let Some(r) = rect_of(HomeHit::Close) {
        if view.hover == Some(HomeHit::Close) {
            g.fill_rect(r.0, r.1, r.2, r.3, white_a(18), 8.0);
        }
        let (cx, cy) = (r.0 + 18.0, r.1 + 18.0);
        g.line(cx - 6.0, cy - 6.0, cx + 6.0, cy + 6.0, HOME_TEXT, 1.6);
        g.line(cx + 6.0, cy - 6.0, cx - 6.0, cy + 6.0, HOME_TEXT, 1.6);
    }
}

/// Splash shown on the main window while idle (behind the Home landing): logo only.
pub fn draw_idle(g: &mut Gfx, w: f32, h: f32) {
    let accent = accent();
    g.fill_rect(0.0, 0.0, w, h, Color::rgb(11, 13, 18), 0.0);
    // Soft accent glow.
    let cy = h / 2.0;
    for i in (0..16).rev() {
        let r = 46.0 + i as f32 * 13.0;
        let a = (4.0 * (1.0 - i as f32 / 17.0)).max(1.0) as u8;
        g.fill_circle(w / 2.0, cy, r, Color::rgba(accent.r, accent.g, accent.b, a));
    }
    draw_logo(g, w / 2.0, cy, 168.0);
}

// ── Music now-playing screen ─────────────────────────────────────────────────

/// Data for the full-window music screen shown while an audio file plays.
pub struct MusicView<'a> {
    pub title: &'a str,
    pub sub: &'a str,
    pub meta: &'a str,
    /// Cover art: cache key, width, height, premultiplied BGRA pixels.
    pub cover: Option<(u64, u32, u32, &'a [u8])>,
    /// Lyrics lines (start seconds, text), active index, synced flag.
    pub lyrics: Option<(&'a [(f64, String)], i32, bool)>,
}

/// Album-art now-playing screen for audio-only playback (drawn on the main
/// window while the video window is hidden). Static per track: no timers,
/// no animation, so idle CPU stays at zero.
pub fn draw_music(g: &mut Gfx, w: f32, h: f32, mv: &MusicView) {
    let accent = accent();
    g.fill_rect(0.0, 0.0, w, h, Color::rgb(9, 11, 17), 0.0);
    home_glow(g, w * 0.50, h * 0.40, w * 0.44, Color::rgb(54, 104, 255), 5.5);
    home_glow(g, w * 0.10, h * 0.94, w * 0.30, Color::rgb(150, 76, 226), 4.0);
    home_glow(g, w * 0.92, h * 0.10, w * 0.26, Color::rgb(46, 150, 226), 3.5);

    // Leave room for the bottom control strip.
    let area_h = (h - BOTTOM_H - 8.0).max(200.0);
    let two_col = mv.lyrics.is_some() && w >= 900.0;
    let art = if two_col {
        ((area_h * 0.52).min(w * 0.24)).clamp(150.0, 320.0)
    } else {
        ((area_h * 0.52).min(w * 0.30)).clamp(150.0, 340.0)
    };
    let text_h = 136.0;
    let top = ((area_h - (art + text_h)) / 2.0).max(24.0);
    let cx = if two_col { w * 0.26 } else { w / 2.0 };
    let ax = cx - art / 2.0;

    // Cover card: soft shadow, glass edge, art or logo placeholder.
    shadow(g, ax - 4.0, top + 8.0, art + 8.0, art, 18.0, 0.55);
    g.fill_rect(ax - 1.0, top - 1.0, art + 2.0, art + 2.0, Color::rgba(255, 255, 255, 24), 17.0);
    if let Some((key, pw, ph, pixels)) = mv.cover {
        g.push_clip(ax, top, art, art);
        g.draw_thumb(key, pixels, pw, ph, ax, top, art, art);
        g.pop_clip();
    } else {
        g.fill_grad(ax, top, art, art, 16.0, Color::rgba(34, 40, 74, 240), Color::rgba(16, 18, 36, 245), true);
        g.stroke_rect(ax + 0.5, top + 0.5, art - 1.0, art - 1.0, 15.5, Color::rgba(accent.r, accent.g, accent.b, 96), 1.2);
        draw_logo(g, cx, top + art / 2.0, art * 0.58);
    }
    g.stroke_rect(ax - 0.5, top - 0.5, art + 1.0, art + 1.0, 17.0, Color::rgba(180, 192, 255, 48), 1.0);

    // Track text block: title, artist / album, technical line.
    let tw = if two_col { (w * 0.44).max(200.0) } else { (w - 120.0).max(200.0) };
    let ty = top + art + 36.0;
    let title = g.elide(mv.title, 24.0, W_SEMI, tw);
    g.text(cx, ty, &title, 24.0, W_SEMI, Color::WHITE, Align::Center);
    if !mv.sub.is_empty() {
        let sub = g.elide(mv.sub, 14.5, W_REG, tw);
        g.text(cx, ty + 30.0, &sub, 14.5, W_REG, Color::rgb(166, 172, 190), Align::Center);
    }
    if !mv.meta.is_empty() {
        let meta = g.elide(mv.meta, 12.5, W_REG, tw);
        g.text(cx, ty + 56.0, &meta, 12.5, W_REG, Color::rgb(120, 126, 146), Align::Center);
    }

    // Lyrics: window of lines around the active one.
    if let Some((lines, active, _synced)) = mv.lyrics {
        if !lines.is_empty() {
            let (lx, lw, ly, lh) = if two_col {
                (w * 0.50, w * 0.44, 48.0, (area_h - 72.0).max(160.0))
            } else {
                (60.0, (w - 120.0).max(200.0), ty + 92.0, (area_h - (ty + 92.0) - 8.0).max(0.0))
            };
            if lh >= 80.0 {
                g.fill_rect(lx - 18.0, ly - 14.0, lw + 36.0, lh + 28.0, Color::rgba(16, 20, 34, 150), 18.0);
                g.stroke_rect(lx - 18.0, ly - 14.0, lw + 36.0, lh + 28.0, 18.0, Color::rgba(180, 192, 255, 36), 1.0);
                let row_h = 34.0;
                let visible = ((lh / row_h) as i32).max(3);
                let center = active.max(0);
                let start = (center - visible / 2).clamp(0, (lines.len() as i32 - visible).max(0));
                g.push_clip(lx - 18.0, ly - 14.0, lw + 36.0, lh + 28.0);
                for row in 0..visible {
                    let i = start + row;
                    if i < 0 || i as usize >= lines.len() {
                        continue;
                    }
                    let text = &lines[i as usize].1;
                    if text.trim().is_empty() {
                        continue;
                    }
                    let dist = (i - active).abs();
                    let (size, weight, color) = if i == active {
                        (19.0, W_SEMI, Color::rgb(accent.r, accent.g, accent.b))
                    } else if dist == 1 {
                        (16.0, W_REG, Color::rgb(205, 210, 226))
                    } else if dist == 2 {
                        (15.0, W_REG, Color::rgb(150, 156, 176))
                    } else {
                        (14.5, W_REG, Color::rgb(104, 110, 130))
                    };
                    let shown = g.elide(text, size, weight, lw);
                    g.text(lx + lw / 2.0, ly + row as f32 * row_h + 8.0, &shown, size, weight, color, Align::Center);
                }
                g.pop_clip();
            }
        }
    }
}

// ── Library (Stage 3) ─────────────────────────────────────────────────────────
// Full-surface view on the popup window: header (search, tabs, actions),
// folder chips, then a scrolling grid of cards or a list. Drawing and
// hit-testing share the same rect helpers so they cannot drift apart.

/// Thumbnail pixel cache: key -> image, or None = shell has no image.
pub type ThumbMap = HashMap<u64, Option<(u32, u32, Arc<Vec<u8>>)>>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LibHit {
    Close,
    AddFolder,
    Rescan,
    ToggleGrid,
    CycleSort,
    Tab(u8),
    Search,
    FolderChip(usize),
    FolderRemove(usize),
    Card(usize),
    Star(usize),
    EmptyAdd,
}

pub struct LibView<'a> {
    pub entries: &'a [LibEntry],
    /// Filtered/sorted entry indices currently shown.
    pub view: &'a [usize],
    pub folders: &'a [PathBuf],
    pub tab: u8,
    pub query: &'a str,
    pub search_focus: bool,
    pub grid: bool,
    pub sort: u8,
    /// Selected position within `view`.
    pub selected: Option<usize>,
    pub hover: Option<LibHit>,
    pub scroll: f32,
    pub scanning: bool,
    pub thumbs: &'a ThumbMap,
    pub current: Option<&'a Path>,
}

const LIB_GAP: f32 = 14.0;
const SORT_LABELS: [&str; 5] = ["Name", "Newest", "Recently played", "Duration", "Size"];

fn lib_inner(w: f32, h: f32) -> (f32, f32, f32, f32) {
    (PAD + 16.0, PAD + 12.0, (w - 2.0 * PAD - 32.0).max(200.0), (h - 2.0 * PAD - 24.0).max(160.0))
}

fn chip_w(name: &str) -> f32 {
    (name.chars().count() as f32 * 7.0 + 46.0).clamp(88.0, 232.0)
}

fn folder_label(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.to_string_lossy().into_owned())
}

fn lib_header_rects(lib: &LibView, w: f32, h: f32) -> Vec<(LibHit, f32, f32, f32, f32)> {
    let (ix, iy, iw, _ih) = lib_inner(w, h);
    let mut rects = Vec::new();
    // Row 1: search + close on the right.
    let search_w = 264.0f32.min((iw - 220.0).max(140.0));
    rects.push((LibHit::Close, ix + iw - 36.0, iy, 36.0, 36.0));
    rects.push((LibHit::Search, ix + iw - 44.0 - search_w, iy + 1.0, search_w, 34.0));
    // Row 2: tabs left, actions right.
    let y2 = iy + 46.0;
    let mut x = ix;
    for (tab, tw) in [(0u8, 72.0f32), (1, 112.0), (2, 112.0), (3, 112.0)] {
        rects.push((LibHit::Tab(tab), x, y2, tw, 34.0));
        x += tw + 6.0;
    }
    let mut rx = ix + iw;
    for (hit, bw) in [(LibHit::CycleSort, 168.0f32), (LibHit::ToggleGrid, 92.0), (LibHit::Rescan, 84.0), (LibHit::AddFolder, 122.0)] {
        rx -= bw;
        rects.push((hit, rx, y2, bw, 34.0));
        rx -= 8.0;
    }
    // Folder chips row.
    if !lib.folders.is_empty() {
        let y3 = iy + 88.0;
        let mut cx = ix;
        for (i, folder) in lib.folders.iter().enumerate() {
            let cw = chip_w(&folder_label(folder));
            if cx + cw > ix + iw {
                break;
            }
            rects.push((LibHit::FolderChip(i), cx, y3, cw, 28.0));
            rects.push((LibHit::FolderRemove(i), cx + cw - 26.0, y3, 26.0, 28.0));
            cx += cw + 8.0;
        }
    }
    rects
}

fn lib_content_top(lib: &LibView, h: f32) -> f32 {
    let (_ix, iy, _iw, _ih) = lib_inner(0.0, h);
    iy + 88.0 + if lib.folders.is_empty() { 0.0 } else { 36.0 }
}

fn lib_grid_metrics(lib: &LibView, w: f32) -> (usize, f32, f32, f32) {
    let (_ix, _iy, iw, _ih) = lib_inner(w, 0.0);
    if !lib.grid {
        return (1, iw, 40.0, 52.0);
    }
    let cols = (((iw + LIB_GAP) / (204.0 + LIB_GAP)).floor() as usize).max(1);
    let card_w = (iw - (cols - 1) as f32 * LIB_GAP) / cols as f32;
    let thumb_h = (card_w - 12.0) * 9.0 / 16.0;
    (cols, card_w, thumb_h, thumb_h + 62.0)
}

pub fn lib_cols(lib: &LibView, w: f32) -> usize {
    lib_grid_metrics(lib, w).0
}

fn lib_total_h(lib: &LibView, w: f32) -> f32 {
    let (cols, _cw, _th, card_h) = lib_grid_metrics(lib, w);
    let rows = lib.view.len().div_ceil(cols.max(1));
    if rows == 0 {
        0.0
    } else {
        rows as f32 * card_h + (rows - 1) as f32 * LIB_GAP
    }
}

pub fn lib_scroll_max(lib: &LibView, w: f32, h: f32) -> f32 {
    let (_ix, iy, _iw, ih) = lib_inner(w, h);
    let viewport = (iy + ih - lib_content_top(lib, h)).max(60.0);
    (lib_total_h(lib, w) - viewport).max(0.0)
}

fn lib_card_rect(lib: &LibView, w: f32, h: f32, pos: usize) -> (f32, f32, f32, f32) {
    let (ix, _iy, _iw, _ih) = lib_inner(w, h);
    let (cols, card_w, _th, card_h) = lib_grid_metrics(lib, w);
    let col = pos % cols;
    let row = pos / cols;
    (
        ix + col as f32 * (card_w + LIB_GAP),
        lib_content_top(lib, h) + row as f32 * (card_h + LIB_GAP) - lib.scroll,
        card_w,
        card_h,
    )
}

fn lib_star_rect(lib: &LibView, card: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
    if lib.grid {
        (card.0 + card.2 - 38.0, card.1 + 8.0, 30.0, 30.0)
    } else {
        (card.0 + card.2 - 42.0, card.1 + 11.0, 30.0, 30.0)
    }
}

fn in_rect(lx: f32, ly: f32, r: (f32, f32, f32, f32)) -> bool {
    lx >= r.0 && lx < r.0 + r.2 && ly >= r.1 && ly < r.1 + r.3
}

fn lib_empty_add_rect(w: f32, h: f32) -> (f32, f32, f32, f32) {
    (w / 2.0 - 96.0, h / 2.0 + 44.0, 192.0, 42.0)
}

pub fn lib_hit(lib: &LibView, w: f32, h: f32, lx: f32, ly: f32) -> Option<LibHit> {
    // Header first; later rects (folder remove) win over earlier ones.
    for (hit, x, y, rw, rh) in lib_header_rects(lib, w, h).into_iter().rev() {
        if in_rect(lx, ly, (x, y, rw, rh)) {
            return Some(hit);
        }
    }
    if lib.folders.is_empty() && in_rect(lx, ly, lib_empty_add_rect(w, h)) {
        return Some(LibHit::EmptyAdd);
    }
    let top = lib_content_top(lib, h);
    let (_ix, iy, _iw, ih) = lib_inner(w, h);
    if ly < top || ly > iy + ih {
        return None;
    }
    for pos in 0..lib.view.len() {
        let card = lib_card_rect(lib, w, h, pos);
        if card.1 + card.3 < top || card.1 > iy + ih {
            continue;
        }
        if in_rect(lx, ly, lib_star_rect(lib, card)) {
            return Some(LibHit::Star(pos));
        }
        if in_rect(lx, ly, card) {
            return Some(LibHit::Card(pos));
        }
    }
    None
}

/// View positions whose cards intersect the viewport (thumbnail requests).
pub fn lib_visible_positions(lib: &LibView, w: f32, h: f32) -> Vec<usize> {
    let top = lib_content_top(lib, h);
    let (_ix, iy, _iw, ih) = lib_inner(w, h);
    (0..lib.view.len())
        .filter(|&pos| {
            let card = lib_card_rect(lib, w, h, pos);
            card.1 + card.3 >= top && card.1 <= iy + ih
        })
        .collect()
}

/// Scroll offset that brings `pos` into the viewport (keyboard nav).
pub fn lib_scroll_to_show(lib: &LibView, w: f32, h: f32, pos: usize) -> f32 {
    let top = lib_content_top(lib, h);
    let (_ix, iy, _iw, ih) = lib_inner(w, h);
    let bottom = iy + ih;
    let card = lib_card_rect(lib, w, h, pos);
    let mut scroll = lib.scroll;
    if card.1 < top {
        scroll -= top - card.1;
    } else if card.1 + card.3 > bottom {
        scroll += card.1 + card.3 - bottom;
    }
    scroll.clamp(0.0, lib_scroll_max(lib, w, h))
}

fn star_points(cx: f32, cy: f32, r: f32) -> Vec<(f32, f32)> {
    let mut pts = Vec::with_capacity(10);
    for i in 0..10 {
        let rad = if i % 2 == 0 { r } else { r * 0.45 };
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        pts.push((cx + rad * a.cos(), cy + rad * a.sin()));
    }
    pts
}

fn lib_button(g: &mut Gfx, r: (f32, f32, f32, f32), label: &str, active: bool, hover: bool, accent: Color) {
    let bg = if active {
        Color::rgba(accent.r, accent.g, accent.b, 235)
    } else if hover {
        white_a(22)
    } else {
        white_a(11)
    };
    g.fill_rect(r.0, r.1, r.2, r.3, bg, 8.0);
    if !active {
        g.stroke_rect(r.0, r.1, r.2, r.3, 8.0, white_a(26), 1.0);
    }
    let col = if active { Color::WHITE } else { PANEL_TEXT };
    g.text(r.0 + r.2 / 2.0, r.1 + r.3 / 2.0, label, 12.5, if active { W_SEMI } else { W_REG }, col, Align::Center);
}

fn badge(g: &mut Gfx, right: f32, bottom: f32, text: &str) {
    let tw = g.text_w(text, 11.0, W_SEMI) + 12.0;
    g.fill_rect(right - tw, bottom - 20.0, tw, 20.0, Color::black(168), 5.0);
    g.text(right - tw / 2.0, bottom - 10.0, text, 11.0, W_SEMI, Color::WHITE, Align::Center);
}

fn draw_thumb_or_placeholder(g: &mut Gfx, lib: &LibView, e: &LibEntry, x: f32, y: f32, w: f32, h: f32) {
    g.fill_rect(x, y, w, h, Color::rgb(22, 26, 36), 7.0);
    let key = thumb_key(e);
    match lib.thumbs.get(&key) {
        Some(Some((pw, ph, pixels))) => {
            g.push_clip(x, y, w, h);
            g.draw_thumb(key, pixels, *pw, *ph, x, y, w, h);
            g.pop_clip();
        }
        _ => {
            if e.audio() {
                g.text(x + w / 2.0, y + h / 2.0, "\u{266a}", (h * 0.42).clamp(16.0, 34.0), W_REG, Color::rgb(150, 156, 170), Align::Center);
            } else {
                draw_logo(g, x + w / 2.0, y + h / 2.0, (h * 0.72).clamp(24.0, 64.0));
            }
        }
    }
    // Extension badge, top-left.
    let ext = ext_of(&e.path).to_ascii_uppercase();
    if !ext.is_empty() {
        let tw = g.text_w(&ext, 10.0, W_SEMI) + 10.0;
        g.fill_rect(x + 6.0, y + 6.0, tw, 17.0, Color::black(150), 4.0);
        g.text(x + 6.0 + tw / 2.0, y + 14.5, &ext, 10.0, W_SEMI, Color::rgb(220, 224, 232), Align::Center);
    }
    if let Some(d) = e.duration_ms {
        badge(g, x + w - 6.0, y + h - 6.0, &fmt_time(d as f64 / 1000.0));
    }
    if let Some(p) = e.progress() {
        if p > 0.005 {
            g.fill_rect(x, y + h - 3.0, w, 3.0, white_a(70), 0.0);
            g.fill_rect(x, y + h - 3.0, w * p, 3.0, accent(), 0.0);
        }
    }
}

fn draw_star(g: &mut Gfx, lib: &LibView, e: &LibEntry, card: (f32, f32, f32, f32), pos: usize) {
    let r = lib_star_rect(lib, card);
    let (cx, cy) = (r.0 + 15.0, r.1 + 15.0);
    let hover = lib.hover == Some(LibHit::Star(pos));
    if e.favorite || hover {
        g.fill_circle(cx, cy, 13.0, Color::black(if hover { 190 } else { 140 }));
    }
    let col = if e.favorite {
        Color::rgb(245, 176, 65)
    } else if hover {
        Color::WHITE
    } else {
        Color::rgba(255, 255, 255, 120)
    };
    g.fill_poly(&star_points(cx, cy, 8.5), col);
}

fn meta_line(lib: &LibView, e: &LibEntry) -> String {
    if lib.tab == 2 && e.resume_secs >= 5.0 {
        let left = e.duration_ms.map(|d| (d as f64 / 1000.0 - e.resume_secs).max(0.0));
        return match left {
            Some(l) => format!("Resume at {}  \u{b7}  {} left", fmt_time(e.resume_secs), fmt_time(l)),
            None => format!("Resume at {}", fmt_time(e.resume_secs)),
        };
    }
    let folder = e.folder_name();
    if folder.is_empty() {
        fmt_size(e.size)
    } else {
        format!("{folder}  \u{b7}  {}", fmt_size(e.size))
    }
}

pub fn draw_library(g: &mut Gfx, w: f32, h: f32, lib: &LibView) {
    let accent = accent();
    glass_box(g, PAD, PAD, w - 2.0 * PAD, h - 2.0 * PAD, 12.0, 1.0);
    let (ix, iy, iw, ih) = lib_inner(w, h);
    let rects = lib_header_rects(lib, w, h);
    let rect_of = |hit: LibHit| rects.iter().find(|(x, ..)| *x == hit).map(|(_, x, y, rw, rh)| (*x, *y, *rw, *rh));

    // Title + counts.
    g.text(ix, iy + 18.0, "Library", 21.0, W_SEMI, Color::rgb(242, 242, 244), Align::Left);
    let favs = lib.entries.iter().filter(|e| e.favorite).count();
    let cont = lib.entries.iter().filter(|e| e.in_progress()).count();
    let songs = lib.entries.iter().filter(|e| e.audio()).count();
    let mut count = if lib.view.len() == lib.entries.len() {
        format!("{} items", lib.entries.len())
    } else {
        format!("{} of {} items", lib.view.len(), lib.entries.len())
    };
    if lib.scanning {
        count += "  \u{b7}  Scanning\u{2026}";
    }
    g.text(ix + 92.0, iy + 19.0, &count, 12.5, W_REG, PANEL_DIM, Align::Left);

    // Search box.
    if let Some(r) = rect_of(LibHit::Search) {
        g.fill_rect(r.0, r.1, r.2, r.3, white_a(12), 8.0);
        g.stroke_rect(r.0, r.1, r.2, r.3, 8.0, if lib.search_focus { accent } else { white_a(30) }, 1.0);
        if lib.query.is_empty() {
            g.text(r.0 + 12.0, r.1 + r.3 / 2.0, "Search library\u{2026}", 13.0, W_REG, PANEL_DIM, Align::Left);
        } else {
            let shown = g.elide(lib.query, 13.0, W_REG, r.2 - 24.0);
            g.text(r.0 + 12.0, r.1 + r.3 / 2.0, &shown, 13.0, W_REG, PANEL_TEXT, Align::Left);
            if lib.search_focus {
                let cx = r.0 + 13.0 + g.text_w(&shown, 13.0, W_REG);
                g.line(cx, r.1 + 8.0, cx, r.1 + r.3 - 8.0, accent, 1.4);
            }
        }
    }
    if let Some(r) = rect_of(LibHit::Close) {
        let hover = lib.hover == Some(LibHit::Close);
        if hover {
            g.fill_rect(r.0, r.1, r.2, r.3, white_a(18), 8.0);
        }
        let (cx, cy) = (r.0 + 18.0, r.1 + 18.0);
        g.line(cx - 6.0, cy - 6.0, cx + 6.0, cy + 6.0, PANEL_TEXT, 1.6);
        g.line(cx + 6.0, cy - 6.0, cx - 6.0, cy + 6.0, PANEL_TEXT, 1.6);
    }

    // Tabs + actions.
    for (tab, label) in [
        (0u8, format!("All {}", lib.entries.len())),
        (1, format!("Favorites {favs}")),
        (2, format!("Continue {cont}")),
        (3, format!("Music {songs}")),
    ] {
        if let Some(r) = rect_of(LibHit::Tab(tab)) {
            lib_button(g, r, &label, lib.tab == tab, lib.hover == Some(LibHit::Tab(tab)), accent);
        }
    }
    if let Some(r) = rect_of(LibHit::AddFolder) {
        lib_button(g, r, "Add folder\u{2026}", false, lib.hover == Some(LibHit::AddFolder), accent);
    }
    if let Some(r) = rect_of(LibHit::Rescan) {
        lib_button(g, r, if lib.scanning { "Scanning" } else { "Rescan" }, false, lib.hover == Some(LibHit::Rescan), accent);
    }
    if let Some(r) = rect_of(LibHit::ToggleGrid) {
        lib_button(g, r, if lib.grid { "List view" } else { "Grid view" }, false, lib.hover == Some(LibHit::ToggleGrid), accent);
    }
    if let Some(r) = rect_of(LibHit::CycleSort) {
        let label = format!("Sort: {}", SORT_LABELS[(lib.sort as usize).min(4)]);
        lib_button(g, r, &label, false, lib.hover == Some(LibHit::CycleSort), accent);
    }

    // Folder chips.
    for (i, folder) in lib.folders.iter().enumerate() {
        let Some(r) = rect_of(LibHit::FolderChip(i)) else { break };
        let hover = lib.hover == Some(LibHit::FolderChip(i)) || lib.hover == Some(LibHit::FolderRemove(i));
        g.fill_rect(r.0, r.1, r.2, r.3, white_a(if hover { 20 } else { 10 }), 14.0);
        g.stroke_rect(r.0, r.1, r.2, r.3, 14.0, white_a(26), 1.0);
        g.text_elided(r.0 + 12.0, r.1 + 14.0, r.2 - 42.0, &folder_label(folder), 12.0, W_REG, PANEL_TEXT);
        let (cx, cy) = (r.0 + r.2 - 13.0, r.1 + 14.0);
        g.line(cx - 4.0, cy - 4.0, cx + 4.0, cy + 4.0, PANEL_DIM, 1.4);
        g.line(cx + 4.0, cy - 4.0, cx - 4.0, cy + 4.0, PANEL_DIM, 1.4);
    }

    let top = lib_content_top(lib, h);
    let bottom = iy + ih;

    // Empty states.
    if lib.view.is_empty() {
        let cy = (top + bottom) / 2.0;
        if lib.folders.is_empty() {
            draw_logo(g, w / 2.0, cy - 84.0, 84.0);
            g.text(w / 2.0, cy - 18.0, "Your library is empty", 19.0, W_SEMI, PANEL_TEXT, Align::Center);
            g.text(w / 2.0, cy + 8.0, "Add a folder and RustMPC indexes the media inside it. Nothing is scanned until you pick it.", 13.0, W_REG, PANEL_DIM, Align::Center);
            let r = lib_empty_add_rect(w, h);
            let hover = lib.hover == Some(LibHit::EmptyAdd);
            g.fill_rect(r.0, r.1, r.2, r.3, accent, 10.0);
            if hover {
                g.fill_rect(r.0, r.1, r.2, r.3, white_a(26), 10.0);
            }
            g.text(r.0 + r.2 / 2.0, r.1 + r.3 / 2.0, "Add folder\u{2026}", 14.5, W_SEMI, Color::WHITE, Align::Center);
        } else {
            let msg = if !lib.query.is_empty() {
                format!("No matches for \u{201c}{}\u{201d}", lib.query)
            } else if lib.tab == 1 {
                "No favorites yet \u{2014} tap the star on any item".to_string()
            } else if lib.tab == 2 {
                "Nothing in progress \u{2014} resume points appear here".to_string()
            } else if lib.tab == 3 {
                "No music yet \u{2014} add a folder that contains songs".to_string()
            } else if lib.scanning {
                "Scanning\u{2026}".to_string()
            } else {
                "No media found in the picked folders".to_string()
            };
            g.text(w / 2.0, cy, &msg, 14.0, W_REG, PANEL_DIM, Align::Center);
        }
        return;
    }

    // Cards / rows.
    g.push_clip(ix - 4.0, top - 2.0, iw + 8.0, bottom - top + 4.0);
    let (_cols, _card_w, thumb_h, _card_h) = lib_grid_metrics(lib, w);
    for pos in lib_visible_positions(lib, w, h) {
        let Some(e) = lib.view.get(pos).and_then(|&i| lib.entries.get(i)) else { continue };
        let card = lib_card_rect(lib, w, h, pos);
        let hover = lib.hover == Some(LibHit::Card(pos)) || lib.hover == Some(LibHit::Star(pos));
        let selected = lib.selected == Some(pos);
        let current = lib.current.map(|p| p == e.path.as_path()).unwrap_or(false);
        g.fill_rect(card.0, card.1, card.2, card.3, white_a(if hover { 16 } else { 8 }), 10.0);
        if selected || current {
            g.stroke_rect(card.0, card.1, card.2, card.3, 10.0, accent, if selected { 1.8 } else { 1.2 });
        }
        if lib.grid {
            draw_thumb_or_placeholder(g, lib, e, card.0 + 6.0, card.1 + 6.0, card.2 - 12.0, thumb_h);
            if current {
                badge(g, card.0 + 6.0 + 86.0, card.1 + 6.0 + thumb_h - 6.0, "Now playing");
            }
            g.text_elided(card.0 + 10.0, card.1 + 6.0 + thumb_h + 17.0, card.2 - 20.0, &e.title(), 13.0, W_SEMI, PANEL_TEXT);
            g.text_elided(card.0 + 10.0, card.1 + 6.0 + thumb_h + 38.0, card.2 - 20.0, &meta_line(lib, e), 11.5, W_REG, PANEL_DIM);
        } else {
            draw_thumb_or_placeholder(g, lib, e, card.0 + 6.0, card.1 + 6.0, 72.0, 40.0);
            let tx = card.0 + 90.0;
            let right_w = 210.0;
            g.text_elided(tx, card.1 + 18.0, (card.2 - 90.0 - right_w).max(80.0), &e.title(), 13.5, W_SEMI, PANEL_TEXT);
            g.text_elided(tx, card.1 + 37.0, (card.2 - 90.0 - right_w).max(80.0), &meta_line(lib, e), 11.5, W_REG, PANEL_DIM);
            if let Some(d) = e.duration_ms {
                g.text(card.0 + card.2 - 52.0, card.1 + 26.0, &fmt_time(d as f64 / 1000.0), 12.0, W_REG, PANEL_DIM, Align::Right);
            }
            if current {
                g.fill_circle(tx - 8.0, card.1 + 18.0, 3.0, accent);
            }
        }
        draw_star(g, lib, e, card, pos);
    }
    g.pop_clip();

    // Scrollbar.
    let max = lib_scroll_max(lib, w, h);
    if max > 0.0 {
        let viewport = bottom - top;
        let total = lib_total_h(lib, w);
        let thumb_h = (viewport * viewport / total).clamp(36.0, viewport);
        let thumb_y = top + (viewport - thumb_h) * (lib.scroll / max).clamp(0.0, 1.0);
        g.fill_rect(ix + iw + 6.0, thumb_y, 4.0, thumb_h, white_a(70), 2.0);
    }
}
