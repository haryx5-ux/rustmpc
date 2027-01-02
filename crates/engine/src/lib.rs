//! RustMPC playback engine.
//!
//! Own minimal libmpv FFI (dynamic loading, no link-time dependency).
//! Presentation is native D3D11: mpv renders into a child window (`wid`)
//! with `vo=gpu-next`, `gpu-api=d3d11`, hardware decoding `d3d11va`
//! (zero-copy) with `dxva2` then software fallback.

use std::ffi::{c_char, c_int, c_void, CString};

type MpvHandle = *mut c_void;

#[repr(C)]
struct MpvEvent {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct MpvEventEndFile {
    reason: c_int,
    error: c_int,
    playlist_entry_id: i64,
    playlist_insert_id: i64,
    playlist_insert_num_entries: c_int,
}

/// mpv_node (client.h): union of string/flag/int64/double/list/bytearray.
#[repr(C)]
struct MpvNode {
    u: MpvNodeUnion,
    format: c_int,
}
#[repr(C)]
#[derive(Clone, Copy)]
union MpvNodeUnion {
    string: *mut c_char,
    flag: c_int,
    int64: i64,
    double_: f64,
    list: *mut MpvNodeList,
    ba: *mut MpvByteArray,
}
#[repr(C)]
struct MpvNodeList {
    num: c_int,
    values: *mut MpvNode,
    keys: *mut *mut c_char,
}
#[repr(C)]
struct MpvByteArray {
    data: *mut c_void,
    size: usize,
}
const MPV_FORMAT_STRING: c_int = 1;
const MPV_FORMAT_INT64: c_int = 4;
const MPV_FORMAT_NODE_ARRAY: c_int = 7;
const MPV_FORMAT_NODE_MAP: c_int = 8;
const MPV_FORMAT_BYTE_ARRAY: c_int = 9;

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct Api {
    create: unsafe extern "C" fn() -> MpvHandle,
    set_option: unsafe extern "C" fn(MpvHandle, *const c_char, *const c_char) -> c_int,
    initialize: unsafe extern "C" fn(MpvHandle) -> c_int,
    command: unsafe extern "C" fn(MpvHandle, *const *const c_char) -> c_int,
    command_node: unsafe extern "C" fn(MpvHandle, *mut MpvNode, *mut MpvNode) -> c_int,
    free_node: unsafe extern "C" fn(*mut MpvNode),
    set_property: unsafe extern "C" fn(MpvHandle, *const c_char, *const c_char) -> c_int,
    get_property_string: unsafe extern "C" fn(MpvHandle, *const c_char) -> *mut c_char,
    free: unsafe extern "C" fn(*mut c_void),
    wait_event: unsafe extern "C" fn(MpvHandle, f64) -> *mut MpvEvent,
    terminate_destroy: unsafe extern "C" fn(MpvHandle),
    client_api_version: unsafe extern "C" fn() -> u64,
}

impl Api {
    fn load(path: &str) -> Result<Api, String> {
        unsafe {
            let dll = LoadLibraryW(wide(path).as_ptr());
            if dll.is_null() {
                return Err(format!("could not load libmpv: {path}"));
            }
            macro_rules! sym {
                ($name:literal) => {{
                    let p = GetProcAddress(dll, concat!($name, "\0").as_ptr() as *const c_char);
                    if p.is_null() {
                        return Err(format!("libmpv missing export {}", $name));
                    }
                    std::mem::transmute(p)
                }};
            }
            Ok(Api {
                create: sym!("mpv_create"),
                set_option: sym!("mpv_set_option_string"),
                initialize: sym!("mpv_initialize"),
                command: sym!("mpv_command"),
                command_node: sym!("mpv_command_node"),
                free_node: sym!("mpv_free_node_contents"),
                set_property: sym!("mpv_set_property_string"),
                get_property_string: sym!("mpv_get_property_string"),
                free: sym!("mpv_free"),
                wait_event: sym!("mpv_wait_event"),
                terminate_destroy: sym!("mpv_terminate_destroy"),
                client_api_version: sym!("mpv_client_api_version"),
            })
        }
    }
}

/// Hardware decoding modes, best first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HwMode {
    D3d11va,
    Dxva2,
    D3d11vaCopy,
    Software,
}

impl HwMode {
    pub fn as_str(self) -> &'static str {
        match self {
            HwMode::D3d11va => "d3d11va",
            HwMode::Dxva2 => "dxva2",
            HwMode::D3d11vaCopy => "d3d11va-copy",
            HwMode::Software => "no",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            HwMode::D3d11va => "D3D11VA (zero-copy)",
            HwMode::Dxva2 => "DXVA2",
            HwMode::D3d11vaCopy => "D3D11VA copy-back",
            HwMode::Software => "Software",
        }
    }
    pub fn from_str(s: &str) -> HwMode {
        match s {
            "dxva2" => HwMode::Dxva2,
            "d3d11va-copy" => HwMode::D3d11vaCopy,
            "no" | "software" => HwMode::Software,
            _ => HwMode::D3d11va,
        }
    }
    pub const ALL: [HwMode; 4] = [
        HwMode::D3d11va,
        HwMode::Dxva2,
        HwMode::D3d11vaCopy,
        HwMode::Software,
    ];
}

#[derive(Clone, Debug, Default)]
pub struct Track {
    pub id: i64,
    pub kind: String, // "video" | "audio" | "sub"
    pub title: String,
    pub lang: String,
    pub codec: String,
    pub selected: bool,
    pub external: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Chapter {
    pub title: String,
    pub time: f64,
}

#[derive(Clone, Debug, Default)]
pub struct MediaInfo {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f64,
    pub width: i64,
    pub height: i64,
    pub fps: f64,
    pub video_codec: String,
    pub audio_codec: String,
    pub hwdec_current: String,
    pub video_bitrate: i64,
    pub audio_bitrate: i64,
    pub audio_channels: i64,
    pub tracks: Vec<Track>,
    pub chapters: Vec<Chapter>,
    /// Selected secondary subtitle track id, if any (mpv secondary-sid).
    pub secondary_sid: Option<i64>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Shutdown,
    EndFileEof,
    EndFileError,
    FileLoaded,
    Other(i32),
}
pub struct Player {
    api: Api,
    handle: MpvHandle,
    pub hw_mode: HwMode,
    hw_fallback_stage: u8, // 0 = unverified, 1 = tried dxva2, 2 = settled
    pub api_version: (u64, u64),
}

// The handle is only used from the UI thread.
unsafe impl Send for Player {}

impl Player {
    /// Create a player rendering into `wid` (a Win32 HWND as isize).
    pub fn new(libmpv_path: &str, wid: isize, hw_mode: HwMode) -> Result<Player, String> {
        let api = Api::load(libmpv_path)?;
        let ver = unsafe { (api.client_api_version)() };
        let handle = unsafe { (api.create)() };
        if handle.is_null() {
            return Err("mpv_create failed".into());
        }
        let p = Player {
            api,
            handle,
            hw_mode,
            hw_fallback_stage: 0,
            api_version: (ver >> 16, ver & 0xffff),
        };
        let wid_s = wid.to_string();
        for (k, v) in [
            ("wid", wid_s.as_str()),
            ("vo", "gpu-next"),
            ("gpu-api", "d3d11"),
            ("hwdec", hw_mode.as_str()),
            ("osc", "no"),
            ("idle", "yes"),
            ("keep-open", "yes"),
            ("input-default-bindings", "no"),
            ("input-vo-keyboard", "no"),
            ("cursor-autohide", "2000"),
            ("terminal", "no"),
            ("volume-max", "130"),
            ("sub-auto", "fuzzy"),
            ("audio-file-auto", "fuzzy"),
            // Memory diet: mpv defaults cache far more than local playback needs.
            ("demuxer-max-bytes", "32MiB"),
            ("demuxer-max-back-bytes", "16MiB"),
            ("demuxer-readahead-secs", "5"),
        ] {
            p.opt(k, v);
        }
        let rc = unsafe { (p.api.initialize)(p.handle) };
        if rc < 0 {
            return Err(format!("mpv_initialize failed ({rc})"));
        }
        Ok(p)
    }

    fn opt(&self, k: &str, v: &str) {
        let (k, v) = (CString::new(k).unwrap(), CString::new(v).unwrap());
        unsafe { (self.api.set_option)(self.handle, k.as_ptr(), v.as_ptr()); }
    }

    pub fn prop(&self, k: &str) -> String {
        let kc = CString::new(k).unwrap();
        unsafe {
            let ptr = (self.api.get_property_string)(self.handle, kc.as_ptr());
            if ptr.is_null() {
                return String::new();
            }
            let s = std::ffi::CStr::from_ptr(ptr).to_string_lossy().into_owned();
            (self.api.free)(ptr as *mut c_void);
            s
        }
    }

    pub fn prop_f64(&self, k: &str) -> f64 {
        self.prop(k).parse().unwrap_or(0.0)
    }
    pub fn prop_i64(&self, k: &str) -> i64 {
        self.prop(k).parse().unwrap_or(0)
    }
    pub fn prop_bool(&self, k: &str) -> bool {
        self.prop(k) == "yes"
    }

    pub fn set_prop(&self, k: &str, v: &str) {
        let (k, v) = (CString::new(k).unwrap(), CString::new(v).unwrap());
        unsafe { (self.api.set_property)(self.handle, k.as_ptr(), v.as_ptr()); }
    }

    pub fn cmd(&self, args: &[&str]) {
        let owned: Vec<CString> = args.iter().map(|a| CString::new(*a).unwrap()).collect();
        let mut ptrs: Vec<*const c_char> = owned.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        unsafe { (self.api.command)(self.handle, ptrs.as_ptr()); }
    }

    // ---- transport ----
    pub fn load_file(&mut self, path: &str) {
        self.hw_fallback_stage = 0;
        self.cmd(&["loadfile", path, "replace"]);
        // A paused predecessor (keep-open=yes pauses at EOF; a user pressing
        // Next while paused) must not carry into the next file. loadfile
        // alone leaves `pause=yes` set, so the next file sat paused.
        self.set_pause(false);
    }
    pub fn stop(&self) {
        self.cmd(&["stop"]);
    }
    pub fn toggle_pause(&self) {
        self.cmd(&["cycle", "pause"]);
    }
    pub fn set_pause(&self, pause: bool) {
        self.set_prop("pause", if pause { "yes" } else { "no" });
    }
    pub fn eof_reached(&self) -> bool {
        self.prop_bool("eof-reached")
    }
    pub fn paused(&self) -> bool {
        self.prop_bool("pause")
    }
    pub fn position(&self) -> f64 {
        self.prop_f64("time-pos")
    }
    pub fn duration(&self) -> f64 {
        self.prop_f64("duration")
    }
    pub fn seek_rel(&self, secs: f64) {
        self.cmd(&["seek", &format!("{secs}")]);
    }
    pub fn seek_abs(&self, secs: f64) {
        self.cmd(&["seek", &format!("{secs}"), "absolute"]);
    }
    /// Quick seek to the nearest keyframe (used while dragging the seek bar).
    pub fn seek_keyframe(&self, secs: f64) {
        self.cmd(&["seek", &format!("{secs}"), "absolute+keyframes"]);
    }
    pub fn frame_step(&self) {
        self.cmd(&["frame-step"]);
    }
    pub fn frame_back_step(&self) {
        self.cmd(&["frame-back-step"]);
    }
    pub fn volume(&self) -> f64 {
        self.prop_f64("volume")
    }
    pub fn set_volume(&self, v: f64) {
        self.set_prop("volume", &format!("{}", v.clamp(0.0, 130.0)));
    }
    pub fn muted(&self) -> bool {
        self.prop_bool("mute")
    }
    pub fn set_mute(&self, m: bool) {
        self.set_prop("mute", if m { "yes" } else { "no" });
    }
    pub fn speed(&self) -> f64 {
        let s = self.prop_f64("speed");
        if s > 0.0 { s } else { 1.0 }
    }
    pub fn set_speed(&self, s: f64) {
        self.set_prop("speed", &format!("{}", s.clamp(0.1, 4.0)));
    }
    pub fn set_loop_file(&self, on: bool) {
        self.set_prop("loop-file", if on { "inf" } else { "no" });
    }
    pub fn ab_loop(&self) {
        self.cmd(&["ab-loop"]);
    }

    // ---- tracks / chapters ----
    pub fn select_audio(&self, id: i64) {
        self.set_prop("aid", &id.to_string());
    }
    pub fn select_sub(&self, id: Option<i64>) {
        match id {
            Some(id) => self.set_prop("sid", &id.to_string()),
            None => self.set_prop("sid", "no"),
        }
    }
    pub fn select_video(&self, id: i64) {
        self.set_prop("vid", &id.to_string());
    }
    pub fn select_secondary_sub(&self, id: Option<i64>) {
        match id {
            Some(id) => self.set_prop("secondary-sid", &id.to_string()),
            None => self.set_prop("secondary-sid", "no"),
        }
    }
    pub fn sub_delay(&self) -> f64 {
        self.prop_f64("sub-delay")
    }
    pub fn set_sub_delay(&self, v: f64) {
        self.set_prop("sub-delay", &format!("{v}"));
    }
    pub fn audio_delay(&self) -> f64 {
        self.prop_f64("audio-delay")
    }
    pub fn set_audio_delay(&self, v: f64) {
        self.set_prop("audio-delay", &format!("{v}"));
    }
    pub fn set_aspect_override(&self, v: &str) {
        self.set_prop("video-aspect-override", v);
    }
    /// MPC Video Frame modes: 0 Touch Window From Inside (fit),
    /// 1 Stretch To Window, 2 Zoom 1, 3 Zoom 2, 4 Touch Window From
    /// Outside (fill/crop). Zoom 1/2 are the intermediate panscan steps
    /// between fit and fill.
    pub fn set_frame_mode(&self, mode: u8) {
        let (keep, pan) = match mode {
            1 => ("no", "0"),
            2 => ("yes", "0.34"),
            3 => ("yes", "0.67"),
            4 => ("yes", "1"),
            _ => ("yes", "0"),
        };
        self.set_prop("keepaspect", keep);
        self.set_prop("panscan", pan);
    }
    /// Correct Monitor/Desktop AR Diff: tell mpv the real monitor aspect
    /// ratio so it compensates; off restores mpv auto detection.
    pub fn set_monitor_aspect(&self, on: bool, ratio: f64) {
        if on && ratio > 0.0 {
            self.set_prop("monitoraspect", &format!("{ratio:.6}"));
        } else {
            self.set_prop("monitoraspect", "-1");
        }
    }
    pub fn cycle_rotate(&self) {
        self.rotate_by(90);
    }
    /// Rotate by `delta` degrees (multiple of 90), wrapping into 0..360.
    pub fn rotate_by(&self, delta: i64) {
        let cur = self.prop_i64("video-rotate").clamp(0, 359);
        self.set_prop("video-rotate", &((cur + delta).rem_euclid(360)).to_string());
    }
    pub fn rotate_deg(&self) -> i64 {
        self.prop_i64("video-rotate").rem_euclid(360)
    }
    /// Rebuild the whole `vf` chain from the PnS toggles so mirror,
    /// flip and 3D-to-2D never overwrite each other. `stereo`:
    /// 0 = off, 1 = side-by-side to mono, 2 = top-bottom to mono
    /// (ffmpeg stereo3d, left eye kept).
    pub fn apply_video_filters(&self, mirror: bool, flip: bool, stereo: u8) {
        let mut chain: Vec<&str> = Vec::new();
        match stereo {
            1 => chain.push("stereo3d=sbsl:ml"),
            2 => chain.push("stereo3d=tbl:ml"),
            _ => {}
        }
        if mirror {
            chain.push("mirror");
        }
        if flip {
            chain.push("vflip");
        }
        self.set_prop("vf", &chain.join(","));
    }
    /// PnS Increase/Decrease Size: mpv video-zoom is log2 scale.
    pub fn pns_zoom(&self, delta: f64) -> f64 {
        let v = (self.prop_f64("video-zoom") + delta).clamp(-2.0, 3.0);
        self.set_prop("video-zoom", &format!("{v:.4}"));
        v
    }
    /// PnS Increase/Decrease Width (x) or Height (y) only.
    pub fn pns_scale_axis(&self, x_axis: bool, factor: f64) -> f64 {
        let key = if x_axis { "video-scale-x" } else { "video-scale-y" };
        let cur = self.prop_f64(key);
        let cur = if cur <= 0.0 { 1.0 } else { cur };
        let v = (cur * factor).clamp(0.25, 4.0);
        self.set_prop(key, &format!("{v:.4}"));
        v
    }
    /// PnS Move: mpv video-pan-x/y, +x right, +y down.
    pub fn pns_pan(&self, dx: f64, dy: f64) -> (f64, f64) {
        let x = (self.prop_f64("video-pan-x") + dx).clamp(-1.0, 1.0);
        let y = (self.prop_f64("video-pan-y") + dy).clamp(-1.0, 1.0);
        self.set_prop("video-pan-x", &format!("{x:.4}"));
        self.set_prop("video-pan-y", &format!("{y:.4}"));
        (x, y)
    }
    pub fn pns_center(&self) {
        self.set_prop("video-pan-x", "0");
        self.set_prop("video-pan-y", "0");
    }
    pub fn screenshot(&self) {
        self.cmd(&["screenshot"]);
    }

    /// Current video frame as tightly-packed BGRA pixels (w, h, pixels).
    pub fn screenshot_raw(&self) -> Option<(u32, u32, Vec<u8>)> {
        let cmd = CString::new("screenshot-raw").unwrap();
        let flag = CString::new("video").unwrap();
        let mut values = [
            MpvNode { u: MpvNodeUnion { string: cmd.as_ptr() as *mut c_char }, format: MPV_FORMAT_STRING },
            MpvNode { u: MpvNodeUnion { string: flag.as_ptr() as *mut c_char }, format: MPV_FORMAT_STRING },
        ];
        let mut list = MpvNodeList { num: 2, values: values.as_mut_ptr(), keys: std::ptr::null_mut() };
        let mut arg = MpvNode { u: MpvNodeUnion { list: &mut list }, format: MPV_FORMAT_NODE_ARRAY };
        let mut result = MpvNode { u: MpvNodeUnion { int64: 0 }, format: 0 };
        let rc = unsafe { (self.api.command_node)(self.handle, &mut arg, &mut result) };
        if rc < 0 || result.format != MPV_FORMAT_NODE_MAP {
            unsafe { (self.api.free_node)(&mut result) };
            return None;
        }
        let mut out = None;
        unsafe {
            let map = &*result.u.list;
            let (mut w, mut h, mut stride) = (0i64, 0i64, 0i64);
            let mut fmt = String::new();
            let mut data: Option<(*const u8, usize)> = None;
            for i in 0..map.num as isize {
                let key = std::ffi::CStr::from_ptr(*map.keys.offset(i)).to_string_lossy();
                let val = &*map.values.offset(i);
                match key.as_ref() {
                    "w" if val.format == MPV_FORMAT_INT64 => w = val.u.int64,
                    "h" if val.format == MPV_FORMAT_INT64 => h = val.u.int64,
                    "stride" if val.format == MPV_FORMAT_INT64 => stride = val.u.int64,
                    "format" if val.format == MPV_FORMAT_STRING => {
                        fmt = std::ffi::CStr::from_ptr(val.u.string).to_string_lossy().into_owned()
                    }
                    "data" if val.format == MPV_FORMAT_BYTE_ARRAY => {
                        let ba = &*val.u.ba;
                        data = Some((ba.data as *const u8, ba.size));
                    }
                    _ => {}
                }
            }
            if w > 0 && h > 0 && stride >= w * 4 {
                if let Some((ptr, size)) = data {
                    if size >= (stride * h) as usize && matches!(fmt.as_str(), "bgr0" | "bgra" | "rgb0" | "rgba") {
                        let swap = fmt.starts_with('r');
                        let mut px = Vec::with_capacity((w * h * 4) as usize);
                        for y in 0..h {
                            let row = std::slice::from_raw_parts(ptr.offset((y * stride) as isize), (w * 4) as usize);
                            if swap {
                                for c in row.chunks_exact(4) {
                                    px.extend_from_slice(&[c[2], c[1], c[0], 255]);
                                }
                            } else {
                                for c in row.chunks_exact(4) {
                                    px.extend_from_slice(&[c[0], c[1], c[2], 255]);
                                }
                            }
                        }
                        out = Some((w as u32, h as u32, px));
                    }
                }
            }
            (self.api.free_node)(&mut result);
        }
        out
    }

    pub fn media_info(&self) -> MediaInfo {
        let mut info = MediaInfo {
            title: self.prop("media-title"),
            artist: self.prop("metadata/by-key/artist"),
            album: self.prop("metadata/by-key/album"),
            duration: self.duration(),
            width: self.prop_i64("width"),
            height: self.prop_i64("height"),
            fps: self.prop_f64("container-fps"),
            video_codec: self.prop("video-codec"),
            audio_codec: self.prop("audio-codec"),
            hwdec_current: self.prop("hwdec-current"),
            video_bitrate: self.prop_i64("video-bitrate"),
            audio_bitrate: self.prop_i64("audio-bitrate"),
            audio_channels: self.prop_i64("audio-params/channel-count"),
            secondary_sid: self.prop("secondary-sid").parse().ok(),
            ..Default::default()
        };
        let n = self.prop_i64("track-list/count");
        for i in 0..n {
            let base = format!("track-list/{i}");
            info.tracks.push(Track {
                id: self.prop_i64(&format!("{base}/id")),
                kind: self.prop(&format!("{base}/type")),
                title: self.prop(&format!("{base}/title")),
                lang: self.prop(&format!("{base}/lang")),
                codec: self.prop(&format!("{base}/codec")),
                selected: self.prop_bool(&format!("{base}/selected")),
                external: self.prop_bool(&format!("{base}/external")),
            });
        }
        let cn = self.prop_i64("chapter-list/count");
        for i in 0..cn {
            info.chapters.push(Chapter {
                title: self.prop(&format!("chapter-list/{i}/title")),
                time: self.prop_f64(&format!("chapter-list/{i}/time")),
            });
        }
        info
    }

    /// Verify hardware decoding actually engaged for the current file.
    /// Call ~1s after load and periodically. Returns a note when a
    /// fallback step was taken.
    pub fn verify_hwdec(&mut self) -> Option<String> {
        if self.hw_mode == HwMode::Software || self.hw_fallback_stage >= 2 {
            return None;
        }
        let current = self.prop("hwdec-current");
        if current.is_empty() {
            return None; // not loaded yet
        }
        if current != "no" {
            self.hw_fallback_stage = 2;
            return None;
        }
        // Hardware decoding did not engage.
        if self.hw_mode == HwMode::D3d11va && self.hw_fallback_stage == 0 {
            self.hw_fallback_stage = 1;
            self.set_prop("hwdec", HwMode::Dxva2.as_str());
            return Some("d3d11va did not engage; trying dxva2".into());
        }
        self.hw_fallback_stage = 2;
        Some(format!("hardware decoding unavailable for this file; software decode (requested {})", self.hw_mode.as_str()))
    }

    pub fn set_hw_mode(&mut self, mode: HwMode) {
        self.hw_mode = mode;
        self.hw_fallback_stage = 0;
        self.set_prop("hwdec", mode.as_str());
    }

    /// Drain pending mpv events (non-blocking).
    pub fn poll_events(&self) -> Vec<Event> {
        let mut out = Vec::new();
        loop {
            let ev = unsafe { (self.api.wait_event)(self.handle, 0.0) };
            if ev.is_null() {
                break;
            }
            let (id, data) = unsafe { ((*ev).event_id, (*ev).data) };
            match id {
                0 => break, // MPV_EVENT_NONE
                1 => out.push(Event::Shutdown),
                7 => {
                    // MPV_EVENT_END_FILE; reason 0 = eof, 2 = stop, 4 = error
                    let reason = if data.is_null() {
                        -1
                    } else {
                        unsafe { (*(data as *const MpvEventEndFile)).reason }
                    };
                    match reason {
                        0 => out.push(Event::EndFileEof),
                        4 => out.push(Event::EndFileError),
                        _ => {}
                    }
                }
                8 => out.push(Event::FileLoaded),
                other => out.push(Event::Other(other)),
            }
        }
        out
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        unsafe { (self.api.terminate_destroy)(self.handle) };
    }
}

