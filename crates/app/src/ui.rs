//! RustMPC overlay UI — MPC-style controls, drawn natively:
//! top strip (hamburger, filename, window buttons), bottom strip (seek bar,
//! play/prev/next, time, volume, rotate/mirror/repeat/captions/on-top/speed/
//! fullscreen), popups (main menu, speed, audio, subtitles, chapters,
//! settings), tooltips, OSD pill and the idle screen.
//!
//! Everything is drawn with `Gfx` (Direct2D) in logical pixels relative to
//! the strip being painted; all hit-testing lives here too so drawing and
//! clicking can never drift apart.

use crate::overlay::{Align, Color, Gfx, W_REG, W_SEMI};
use crate::playlist::Item as PlItemData;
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
    SetHwMode(HwMode),
    Aspect(String),
    Rotate,
    RotateBack,
    ToggleLoop,
    ToggleMirror,
    ToggleOnTop,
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
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Panel {
    Speed,
    Audio,
    Subtitles,
    Chapters,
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
    pub scroll_seek_secs: f64,
    pub has_prev: bool,
    pub has_next: bool,
    pub hw_mode: HwMode,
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
    pub audio_delay: f64,
    pub sub_delay: f64,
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
}

// ── Layout constants (logical px) ─────────────────────────────────────────────

pub const TOP_H: f32 = 64.0;
/// Top strip height: gradient (64) + room for the OSD pill below the menu button.
pub const TOP_STRIP_H: f32 = 96.0;
pub const BOTTOM_H: f32 = 104.0;
pub const SIDE: f32 = 20.0;
pub const SEEK_FROM_BOTTOM: f32 = 52.0;
pub const ROW_FROM_BOTTOM: f32 = 27.0;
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
}

/// Bottom-strip layout for client width `snap.w` (coordinates are strip-local).
pub fn bottom_layout(g: &Gfx, snap: &Snapshot) -> Layout {
    let w = snap.w.max(1.0);
    let time_text = format!("{} / {}", fmt_time(snap.pos), fmt_time(snap.duration));
    let time = measure_time(g, &time_text, 14.5, W_SEMI);
    let time_w = time.width();
    let row = row_layout(0.0, w, time_w, snap.music);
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
    if snap.popup == Some(Popup::Menu) {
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

    // Window buttons.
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
            if hov || press {
                let fill = if k == 2 {
                    Color::rgb(232, 17, 35).mul(if press { 0.72 } else { 1.0 })
                } else {
                    white_a(if press { 38 } else { 22 })
                };
                g.fill_rect(x, 0.0, WIN_BTN_W, WIN_BTN_H, fill, 0.0);
            }
            let sc = white.mul(if press { 0.85 } else { 1.0 });
            let sw = 1.1;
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
                    g.line(c.0 - 5.0, c.1 + 5.0, c.0 + 5.0, c.1 - 5.0, sc, sw);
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
        draw_osd(g, label, snap.osd_frac, snap.osd_volume, snap.muted, 1.0, accent);
    }
}

fn draw_osd(g: &mut Gfx, label: &str, frac: Option<f32>, volume: bool, muted: bool, alpha: f32, accent: Color) {
    let (x, y) = (OSD_LEFT, OSD_TOP);
    let white = Color::WHITE.mul(alpha);
    if volume {
        let lw = g.text_w(label, 17.0, W_SEMI);
        let w = (lw + 66.0).max(116.0).round();
        let h = 42.0;
        glass_box(g, x, y, w, h, 8.0, alpha);
        let mute_k = if muted || frac.unwrap_or(1.0) <= 0.0 { 1.0 } else { 0.0 };
        let big = if frac.unwrap_or(0.0) >= (40.0 / VOL_MAX) as f32 { 1.0 } else { 0.0 };
        icon_volume(g, (x + 26.0, y + h / 2.0 - 3.0), white, big, mute_k);
        g.text(x + w - 16.0, y + h / 2.0 - 3.0, label, 17.0, W_SEMI, white, Align::Right);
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
        let lw = g.text_w(label, 14.0, W_SEMI);
        let w = (lw + 44.0).max(96.0).round();
        let h = 38.0;
        glass_box(g, x, y, w, h, 8.0, alpha);
        g.fill_circle(x + 17.0, y + h / 2.0, 3.0, accent.mul(alpha));
        g.text(x + 28.0, y + h / 2.0, label, 14.0, W_SEMI, white, Align::Left);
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

    // ── Seek bar ──────────────────────────────────────────────────────────
    let duration = snap.duration;
    let dragging = snap.drag_frac.is_some();
    let shown_frac = if duration > 0.0 { (snap.pos / duration).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let frac = snap.drag_frac.unwrap_or(shown_frac);
    let hot = snap.hover == Some(Control::Seek) || dragging;
    let track_h = if hot { 4.0 } else { 3.0 };
    let (y0, y1) = (seek_y - track_h / 2.0, seek_y + track_h / 2.0);
    g.fill_pill(lay.seek_l, y0, lay.seek_r - lay.seek_l, y1 - y0, TRACK);
    let fill_x = lay.k0 + lay.kw * frac;
    if fill_x > lay.seek_l {
        g.fill_pill(lay.seek_l, y0, fill_x - lay.seek_l, y1 - y0, accent);
    }
    // Chapter marks: small gaps in the bar.
    if duration > 0.0 {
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

    // Hover / drag time preview + chapter title.
    let preview = snap.drag_frac.or(snap.hover_seek);
    if let (Some(f), true) = (preview, duration > 0.0) {
        let secs = f as f64 * duration;
        let txt = fmt_time(secs);
        let tw = g.text_w(&txt, 12.5, W_REG) + 18.0;
        let cx = (lay.k0 + lay.kw * f).clamp(lay.seek_l + tw / 2.0, lay.seek_r - tw / 2.0);
        let bx = cx - tw / 2.0;
        let by = seek_y - 28.0 - 12.0;
        tip_frame(g, bx, by, tw, 24.0, 1.0);
        g.text(cx, by + 12.0, &txt, 12.5, W_REG, TIP_TEXT, Align::Center);
        if let Some(ch) = chapter_at(&snap.info.chapters, secs) {
            let title = ch.title.clone();
            let bw = (g.text_w(&title, 12.5, W_REG) + 19.0).min(240.0);
            let bx2 = (lay.k0 + lay.kw * f - bw / 2.0).clamp(8.0, w - 8.0 - bw);
            let bottom = by - 5.0;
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
        Popup::Menu => PopupModel {
            width: 258.0,
            rows: vec![
                item("Open file\u{2026}", "Ctrl+O", false, Action::OpenFile),
                item("Open folder\u{2026}", "", false, Action::OpenFolder),
                RowKind::Sep,
                item("Play", "\u{203a}", false, Action::OpenSub(0)),
                item("Playlist", "\u{203a}", false, Action::OpenSub(1)),
                RowKind::Sep,
                item("Audio", "\u{203a}", false, Action::OpenPanel(Panel::Audio)),
                item("Subtitles", "\u{203a}", false, Action::OpenPanel(Panel::Subtitles)),
                item("Chapters", "\u{203a}", false, Action::OpenPanel(Panel::Chapters)),
                item("Playback speed", "\u{203a}", false, Action::OpenPanel(Panel::Speed)),
                RowKind::Sep,
                item("View", "\u{203a}", false, Action::OpenSub(2)),
                item("Settings", "\u{203a}", false, Action::OpenPanel(Panel::Settings)),
                item("Take screenshot", "S", false, Action::Screenshot),
                RowKind::Sep,
                item("Exit", "Q", false, Action::Close),
            ],
        },
        Popup::SubMenu(0) => PopupModel {
            width: 258.0,
            rows: vec![
                RowKind::Title("Play".into()),
                item(if snap.paused { "Play" } else { "Pause" }, "Space", false, Action::PlayPause),
                item("Stop", "", false, Action::Stop),
                RowKind::Sep,
                item("Previous", "PageUp", false, Action::Prev),
                item("Next", "PageDown", false, Action::Next),
                RowKind::Sep,
                item("Frame step forward", ".", false, Action::FrameStep),
                item("Frame step back", ",", false, Action::FrameBack),
                item("Go to start", "Home", false, Action::SeekAbs(0.0)),
                RowKind::Sep,
                item("Repeat: off / playlist / one / shuffle", "L", snap.repeat_mode != 0, Action::ToggleLoop),
                RowKind::Sep,
                item("Back", "", false, Action::BackToMenu),
            ],
        },
        Popup::SubMenu(1) => PopupModel {
            width: 268.0,
            rows: vec![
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
            ],
        },
        Popup::SubMenu(_) => PopupModel {
            width: 258.0,
            rows: vec![
                RowKind::Title("View".into()),
                item("Fullscreen", "F", snap.fullscreen, Action::Fullscreen),
                item("Always on top", "", snap.on_top, Action::ToggleOnTop),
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
        Popup::Panel(Panel::Settings) => {
            let mut rows = vec![RowKind::Title("Settings".into()), RowKind::Label("Hardware decoding".into())];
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
            PopupModel { width: 316.0, rows }
        }
        Popup::Playlist => playlist_model(snap),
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
    }
}

fn playlist_model(snap: &Snapshot) -> PopupModel {
    let total_ms: u64 = snap.playlist.iter().filter_map(|i| i.duration_ms).sum();
    let missing = snap.playlist.iter().filter(|i| !i.exists()).count();
    let title = if snap.playlist_name.is_empty() {
        "Playlist".to_string()
    } else {
        format!("Playlist \u{2014} {}", snap.playlist_name)
    };
    let mut rows = vec![RowKind::Title(title)];
    let mut summary = format!("{} items", snap.playlist.len());
    if total_ms > 0 {
        summary += &format!("  \u{b7}  {}", fmt_time(total_ms as f64 / 1000.0));
    }
    if missing > 0 {
        summary += &format!("  \u{b7}  {missing} missing");
    }
    match snap.repeat_mode {
        1 => summary += "  \u{b7}  repeat playlist",
        2 => summary += "  \u{b7}  repeat one",
        3 => summary += "  \u{b7}  shuffle",
        _ => {}
    }
    rows.push(RowKind::Label(summary));
    rows.push(item("Add files\u{2026}", "Ctrl+O", false, Action::PlAddFiles));
    rows.push(item("Shuffle", "Ctrl+R", false, Action::PlShuffle));
    rows.push(item("Save playlist", "Ctrl+S", false, Action::PlSave));
    rows.push(item("Save playlist as\u{2026}", "", false, Action::PlSaveAs));
    rows.push(RowKind::Sep);
    if snap.playlist.is_empty() {
        rows.push(RowKind::Info("Playlist is empty \u{2014} add files or drop a .mpcpl here".into()));
    }
    for (i, it) in snap.playlist.iter().enumerate() {
        if snap.pl_hide_missing && !it.exists() {
            continue;
        }
        rows.push(RowKind::PlItem(i));
    }
    PopupModel { width: 446.0, rows }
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

pub fn draw_popup(g: &mut Gfx, snap: &Snapshot, model: &PopupModel, content_h: f32, scroll: f32) {
    let accent = accent();
    let alpha = 1.0;
    glass_box(g, PAD, PAD, model.width, content_h, 10.0, alpha);
    g.push_clip(PAD + 1.0, PAD + 1.0, model.width - 2.0, content_h - 2.0);
    let x0 = PAD + 8.0;
    let iw = model.width - 16.0;
    let mut y = PAD + 8.0 - scroll;
    for (i, row) in model.rows.iter().enumerate() {
        let h = row.height();
        let cy = y + h / 2.0;
        match row {
            RowKind::Title(t) => g.text(x0 + 8.0, cy, t, 14.5, W_SEMI, Color::rgb(240, 240, 242), Align::Left),
            RowKind::Label(t) => g.text(x0 + 10.0, cy, t, 11.5, W_REG, PANEL_DIM, Align::Left),
            RowKind::Item { text, right, selected, .. } => {
                let hov = snap.hover == Some(Control::PopupRow(i));
                let press = snap.pressed == Some(Control::PopupRow(i)) && hov;
                if hov || press {
                    g.fill_rect(x0, y + 1.0, iw, h - 2.0, white_a(if press { 13 } else { 6 }), 6.0);
                }
                let col = if *selected { accent } else { PANEL_TEXT };
                let rw = if right.is_empty() { 0.0 } else { g.text_w(right, 11.5, W_REG) + 12.0 };
                if !right.is_empty() {
                    g.text(x0 + iw - 10.0, cy, right, 11.5, W_REG, PANEL_DIM, Align::Right);
                }
                if *selected {
                    g.fill_circle(x0 + 11.0, cy, 2.6, accent);
                }
                let tx = x0 + if *selected { 20.0 } else { 10.0 };
                let maxw = (x0 + iw - 10.0 - rw) - tx;
                g.text_elided(tx, cy, maxw.max(20.0), text, 13.0, W_REG, col);
            }
            RowKind::PlItem(idx) => {
                let idx = *idx;
                if let Some(it) = snap.playlist.get(idx) {
                    let hov = snap.hover == Some(Control::PopupRow(i));
                    let marked = snap.pl_selected.get(idx).copied().unwrap_or(false);
                    let current = idx == snap.pl_index && !snap.idle;
                    if marked {
                        g.fill_rect(x0, y + 1.0, iw, h - 2.0, white_a(20), 6.0);
                    } else if hov {
                        g.fill_rect(x0, y + 1.0, iw, h - 2.0, white_a(6), 6.0);
                    }
                    if current {
                        g.fill_rect(x0 + 2.0, y + 6.0, 3.0, h - 12.0, accent, 1.5);
                    }
                    let exists = it.exists();
                    let num_col = if current { accent } else { PANEL_DIM };
                    g.text(x0 + 30.0, cy, &format!("{}", idx + 1), 11.5, W_REG, num_col, Align::Right);
                    let dur = if snap.pl_show_durations {
                        it.duration_ms.map(|d| fmt_time(d as f64 / 1000.0)).unwrap_or_else(|| "--:--".into())
                    } else {
                        String::new()
                    };
                    let dw = if dur.is_empty() { 0.0 } else { g.text_w(&dur, 11.5, W_REG) + 12.0 };
                    if !dur.is_empty() {
                        g.text(x0 + iw - 10.0, cy, &dur, 11.5, W_REG, PANEL_DIM, Align::Right);
                    }
                    let name_col = if !exists {
                        Color::rgb(120, 96, 96)
                    } else if current {
                        accent
                    } else {
                        PANEL_TEXT
                    };
                    let tx = x0 + 40.0;
                    let maxw = (x0 + iw - 10.0 - dw) - tx;
                    let label = if exists { it.name() } else { format!("{}  (missing)", it.name()) };
                    g.text_elided(tx, cy, maxw.max(20.0), &label, 13.0, if current { W_SEMI } else { W_REG }, name_col);
                }
            }
            RowKind::Info(t) => g.text(x0 + 10.0, cy, t, 12.0, W_REG, PANEL_DIM, Align::Left),
            RowKind::Sep => g.line(x0 + 8.0, cy, x0 + iw - 8.0, cy, Color::rgba(58, 62, 70, 220), 1.0),
        }
        y += h;
    }
    g.pop_clip();
}

// ── Idle screen ───────────────────────────────────────────────────────────────

/// Rect of the "Open file…" button on the idle screen (logical client coords).
pub fn idle_open_rect(w: f32, h: f32) -> (f32, f32, f32, f32) {
    let bw = 196.0;
    let bh = 44.0;
    let cx = w / 2.0;
    let cy = h * 0.36 + 168.0;
    (cx - bw / 2.0, cy - bh / 2.0, bw, bh)
}

/// RustMPC logo, drawn natively (matches assets/rustmpc.ico): dark tile,
/// amber loop arc, film-strip bar + rust-orange play triangle.
pub fn draw_logo(g: &mut Gfx, cx: f32, cy: f32, size: f32) {
    let u = size / 1024.0;
    let x = cx - size / 2.0;
    let y = cy - size / 2.0;
    g.fill_rect(x, y, size, size, Color::rgb(24, 28, 38), 190.0 * u);
    g.stroke_rect(x, y, size, size, 190.0 * u, Color::rgba(255, 255, 255, 28), 2.0);
    // Amber loop arc (polyline approximation).
    let amber = Color::rgb(245, 166, 35);
    let mut pts: Vec<(f32, f32)> = Vec::new();
    let r = 307.0 * u;
    let mut a = 115.0f32;
    while a <= 425.0 {
        let rad = a.to_radians();
        pts.push((cx + r * rad.cos(), cy + r * rad.sin()));
        a += 6.0;
    }
    g.polyline(&pts, amber, 26.0 * u);
    let orange = Color::rgb(224, 92, 32);
    // Film bar + play triangle.
    g.fill_rect(x + 300.0 * u, y + 300.0 * u, 62.0 * u, 424.0 * u, orange, 0.0);
    g.fill_poly(
        &[
            (x + 392.0 * u, y + 300.0 * u),
            (x + 392.0 * u, y + 724.0 * u),
            (x + 748.0 * u, y + 512.0 * u),
        ],
        orange,
    );
    // Film perforations.
    let hole = Color::rgb(16, 19, 26);
    for i in 0..9 {
        let hy = y + (330.0 + i as f32 * 42.0) * u;
        g.fill_rect(x + 316.0 * u, hy, 30.0 * u, 20.0 * u, hole, 0.0);
        if i < 8 {
            g.fill_rect(x + 408.0 * u, hy, 30.0 * u, 20.0 * u, hole, 0.0);
        }
    }
}

pub fn draw_idle(g: &mut Gfx, w: f32, h: f32, hover_open: bool) {
    let accent = accent();
    g.fill_rect(0.0, 0.0, w, h, Color::rgb(11, 13, 18), 0.0);
    // Soft accent glow.
    let cy = h * 0.36;
    for i in (0..16).rev() {
        let r = 46.0 + i as f32 * 13.0;
        let a = (4.0 * (1.0 - i as f32 / 17.0)).max(1.0) as u8;
        g.fill_circle(w / 2.0, cy, r, Color::rgba(accent.r, accent.g, accent.b, a));
    }
    draw_logo(g, w / 2.0, cy - 30.0, 168.0);
    g.text(w / 2.0, cy + 92.0, "RustMPC", 44.0, W_SEMI, Color::WHITE, Align::Center);
    g.text(w / 2.0, cy + 130.0, "Sleek player, MPC-class efficiency", 15.0, W_REG, Color::rgb(160, 160, 166), Align::Center);

    let (bx, by, bw, bh) = idle_open_rect(w, h);
    g.fill_rect(bx, by, bw, bh, accent, 10.0);
    if hover_open {
        g.fill_rect(bx, by, bw, bh, white_a(26), 10.0);
    }
    g.text(bx + bw / 2.0, by + bh / 2.0, "Open file\u{2026}", 15.5, W_SEMI, Color::WHITE, Align::Center);
    g.text(w / 2.0, by + bh + 32.0, "or drag & drop media anywhere", 13.0, W_REG, Color::rgb(130, 132, 140), Align::Center);
}
