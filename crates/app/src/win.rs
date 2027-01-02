//! Raw Win32 FFI and small helpers. No windows crate: keeps the build
//! dependency-light and the surface we actually use explicit.
#![allow(dead_code)]

use std::ffi::c_void;

pub type HWND = *mut c_void;
pub type HINSTANCE = *mut c_void;
pub type HDC = *mut c_void;
pub type WPARAM = usize;
pub type LPARAM = isize;
pub type LRESULT = isize;
pub type WndProc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

#[repr(C)]
pub struct WndClassW {
    pub style: u32,
    pub lpfn_wnd_proc: Option<WndProc>,
    pub cb_cls_extra: i32,
    pub cb_wnd_extra: i32,
    pub h_instance: HINSTANCE,
    pub h_icon: *mut c_void,
    pub h_cursor: *mut c_void,
    pub hbr_background: *mut c_void,
    pub lpsz_menu_name: *const u16,
    pub lpsz_class_name: *const u16,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
impl Rect {
    pub fn w(&self) -> i32 { self.right - self.left }
    pub fn h(&self) -> i32 { self.bottom - self.top }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
pub struct Msg {
    pub hwnd: HWND,
    pub message: u32,
    pub w_param: WPARAM,
    pub l_param: LPARAM,
    pub time: u32,
    pub pt: Point,
    pub l_private: u32,
}

#[repr(C)]
pub struct MinMaxInfo {
    pub pt_reserved: Point,
    pub pt_max_size: Point,
    pub pt_max_position: Point,
    pub pt_min_track_size: Point,
    pub pt_max_track_size: Point,
}

#[repr(C)]
pub struct CopyDataStruct {
    pub dw_data: usize,
    pub cb_data: u32,
    pub lp_data: *mut c_void,
}

pub const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
pub const WS_POPUP: u32 = 0x8000_0000;
pub const WS_CHILD: u32 = 0x4000_0000;
pub const WS_VISIBLE: u32 = 0x1000_0000;
pub const WS_CLIPCHILDREN: u32 = 0x0200_0000;
pub const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
pub const CW_USEDEFAULT: i32 = -2147483648;
pub const SW_SHOW: i32 = 5;
pub const SW_HIDE: i32 = 0;
pub const SW_MAXIMIZE: i32 = 3;
pub const SW_RESTORE: i32 = 9;
pub const GWLP_USERDATA: i32 = -21;
pub const GWLP_WNDPROC: i32 = -4;
pub const GWL_STYLE: i32 = -16;
pub const IDC_ARROW: usize = 32512;
pub const CS_DBLCLKS: u32 = 0x0008;
pub const SM_CXSCREEN: i32 = 0;
pub const SM_CYSCREEN: i32 = 1;
pub const SWP_NOZORDER: u32 = 0x0004;
pub const SWP_NOACTIVATE: u32 = 0x0010;
pub const SWP_NOSIZE: u32 = 0x0001;
pub const SWP_NOMOVE: u32 = 0x0002;
pub const SWP_FRAMECHANGED: u32 = 0x0020;
pub const SWP_SHOWWINDOW: u32 = 0x0040;
pub const SWP_HIDEWINDOW: u32 = 0x0080;
pub const HWND_TOP: isize = 0;
pub const MONITOR_DEFAULTTONEAREST: u32 = 2;

pub const WM_DESTROY: u32 = 0x0002;
pub const WM_MOVE: u32 = 0x0003;
pub const WM_SIZE: u32 = 0x0005;
pub const WM_SETFOCUS: u32 = 0x0007;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_SETCURSOR: u32 = 0x0020;
pub const WM_GETMINMAXINFO: u32 = 0x0024;
pub const WM_NCHITTEST: u32 = 0x0084;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_SYSKEYDOWN: u32 = 0x0104;
pub const WM_KEYUP: u32 = 0x0101;
pub const WM_CHAR: u32 = 0x0102;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_LBUTTONDBLCLK: u32 = 0x0203;
pub const WM_RBUTTONDOWN: u32 = 0x0204;
pub const WM_RBUTTONUP: u32 = 0x0205;
pub const WM_MBUTTONDOWN: u32 = 0x0207;
pub const WM_MBUTTONUP: u32 = 0x0208;
pub const WM_MOUSEWHEEL: u32 = 0x020A;
pub const WM_XBUTTONDOWN: u32 = 0x020B;
pub const WM_MOUSELEAVE: u32 = 0x02A3;
pub const WM_DROPFILES: u32 = 0x0233;
pub const WM_COPYDATA: u32 = 0x004A;
pub const WM_APPCOMMAND: u32 = 0x0319;
pub const WM_DPICHANGED: u32 = 0x02E0;
// SMTC events posted from WinRT callbacks to the main window (WM_APP range).
pub const WM_SMTC_BUTTON: u32 = 0x8001;
pub const WM_SMTC_SEEK: u32 = 0x8002;
pub const WM_SMTC_RATE: u32 = 0x8003;
pub const WM_SMTC_SHUFFLE: u32 = 0x8004;
pub const WM_SMTC_REPEAT: u32 = 0x8005;

pub const VK_BACK: usize = 0x08;
pub const VK_TAB: usize = 0x09;
pub const VK_RETURN: usize = 0x0D;
pub const VK_SHIFT: usize = 0x10;
pub const VK_CONTROL: usize = 0x11;
pub const VK_MENU: usize = 0x12;
pub const VK_ESCAPE: usize = 0x1B;
pub const VK_SPACE: usize = 0x20;
pub const VK_PRIOR: usize = 0x21;
pub const VK_NEXT: usize = 0x22;
pub const VK_END: usize = 0x23;
pub const VK_HOME: usize = 0x24;
pub const VK_LEFT: usize = 0x25;
pub const VK_UP: usize = 0x26;
pub const VK_RIGHT: usize = 0x27;
pub const VK_DOWN: usize = 0x28;
pub const VK_DELETE: usize = 0x2E;

pub const MK_LBUTTON: usize = 0x0001;
pub const MK_RBUTTON: usize = 0x0002;
pub const MK_SHIFT: usize = 0x0004;
pub const MK_CONTROL: usize = 0x0008;
pub const MK_MBUTTON: usize = 0x0010;

pub const APPCOMMAND_MEDIA_PLAY_PAUSE: u32 = 14;
pub const APPCOMMAND_MEDIA_STOP: u32 = 13;
pub const APPCOMMAND_MEDIA_NEXTTRACK: u32 = 11;
pub const APPCOMMAND_MEDIA_PREVIOUSTRACK: u32 = 12;
pub const APPCOMMAND_VOLUME_UP: u32 = 10;
pub const APPCOMMAND_VOLUME_DOWN: u32 = 9;
pub const APPCOMMAND_VOLUME_MUTE: u32 = 8;

#[link(name = "user32")]
extern "system" {
    pub fn RegisterClassW(wc: *const WndClassW) -> u16;
    pub fn CreateWindowExW(ex: u32, class: *const u16, title: *const u16, style: u32,
        x: i32, y: i32, w: i32, h: i32, parent: HWND, menu: *mut c_void,
        inst: HINSTANCE, param: *mut c_void) -> HWND;
    pub fn DefWindowProcW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
    pub fn CallWindowProcW(proc_: WndProc, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
    pub fn ShowWindow(hwnd: HWND, cmd: i32) -> i32;
    pub fn UpdateWindow(hwnd: HWND) -> i32;
    pub fn GetMessageW(msg: *mut Msg, hwnd: HWND, min: u32, max: u32) -> i32;
    pub fn TranslateMessage(msg: *const Msg) -> i32;
    pub fn DispatchMessageW(msg: *const Msg) -> LRESULT;
    pub fn PostQuitMessage(code: i32);
    pub fn SetWindowTextW(hwnd: HWND, text: *const u16) -> i32;
    pub fn GetClientRect(hwnd: HWND, rect: *mut Rect) -> i32;
    pub fn GetWindowRect(hwnd: HWND, rect: *mut Rect) -> i32;
    pub fn ClientToScreen(hwnd: HWND, pt: *mut Point) -> i32;
    pub fn ScreenToClient(hwnd: HWND, pt: *mut Point) -> i32;
    pub fn MoveWindow(hwnd: HWND, x: i32, y: i32, w: i32, h: i32, repaint: i32) -> i32;
    pub fn SetWindowPos(hwnd: HWND, after: HWND, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    pub fn SetTimer(hwnd: HWND, id: usize, ms: u32, proc_: *mut c_void) -> usize;
    pub fn GetWindowLongPtrW(hwnd: HWND, index: i32) -> isize;
    pub fn SetWindowLongPtrW(hwnd: HWND, index: i32, value: isize) -> isize;
    pub fn LoadCursorW(inst: HINSTANCE, name: usize) -> *mut c_void;
    pub fn LoadIconW(inst: HINSTANCE, name: usize) -> *mut c_void;
    pub fn SetCursor(cursor: *mut c_void) -> *mut c_void;
    pub fn GetDC(hwnd: HWND) -> HDC;
    pub fn ReleaseDC(hwnd: HWND, hdc: HDC) -> i32;
    pub fn InvalidateRect(hwnd: HWND, rect: *const Rect, erase: i32) -> i32;
    pub fn GetSystemMetrics(index: i32) -> i32;
    pub fn DestroyWindow(hwnd: HWND) -> i32;
    pub fn SetFocus(hwnd: HWND) -> HWND;
    pub fn GetFocus() -> HWND;
    pub fn IsZoomed(hwnd: HWND) -> i32;
    pub fn IsWindowVisible(hwnd: HWND) -> i32;
    pub fn GetCursorPos(pt: *mut Point) -> i32;
    pub fn GetAsyncKeyState(vk: i32) -> i16;
    pub fn GetKeyState(vk: i32) -> i16;
    pub fn SetCapture(hwnd: HWND) -> HWND;
    pub fn ReleaseCapture() -> i32;
    pub fn GetDpiForWindow(hwnd: HWND) -> u32;
    pub fn SetProcessDpiAwarenessContext(ctx: isize) -> i32;
    pub fn MonitorFromWindow(hwnd: HWND, flags: u32) -> *mut c_void;
    pub fn GetMonitorInfoW(monitor: *mut c_void, info: *mut MonitorInfo) -> i32;
    pub fn MessageBoxW(hwnd: HWND, text: *const u16, caption: *const u16, ty: u32) -> i32;
    pub fn PostMessageW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> i32;
    pub fn SetWindowRgn(hwnd: HWND, rgn: *mut c_void, redraw: i32) -> i32;
    pub fn ValidateRect(hwnd: HWND, rect: *const Rect) -> i32;
    pub fn FindWindowW(class: *const u16, title: *const u16) -> HWND;
    pub fn AllowSetForegroundWindow(pid: u32) -> i32;
    pub fn SendMessageTimeoutW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM,
        flags: u32, timeout_ms: u32, result: *mut usize) -> LRESULT;
}

#[repr(C)]
pub struct MonitorInfo {
    pub cb_size: u32,
    pub rc_monitor: Rect,
    pub rc_work: Rect,
    pub dw_flags: u32,
}

#[link(name = "gdi32")]
extern "system" {
    pub fn CreateSolidBrush(color: u32) -> *mut c_void;
    pub fn DeleteObject(obj: *mut c_void) -> i32;
    pub fn CreateRectRgn(x1: i32, y1: i32, x2: i32, y2: i32) -> *mut c_void;
    pub fn CreateRoundRectRgn(x1: i32, y1: i32, x2: i32, y2: i32, w: i32, h: i32) -> *mut c_void;
    pub fn CombineRgn(dst: *mut c_void, src1: *mut c_void, src2: *mut c_void, mode: i32) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
    pub fn GetProcAddress(module: *mut c_void, name: *const i8) -> *mut c_void;
    pub fn LoadLibraryW(name: *const u16) -> *mut c_void;
    pub fn CreateMutexW(attrs: *mut c_void, initial_owner: i32, name: *const u16) -> *mut c_void;
    pub fn GetLastError() -> u32;
    pub fn GetCurrentProcess() -> *mut c_void;
    pub fn SetPriorityClass(process: *mut c_void, class: u32) -> i32;
}

/// Options > General: process priority above normal (or back to normal).
pub fn apply_process_priority(above_normal: bool) {
    const ABOVE_NORMAL_PRIORITY_CLASS: u32 = 0x0000_8000;
    const NORMAL_PRIORITY_CLASS: u32 = 0x0000_0020;
    unsafe {
        SetPriorityClass(
            GetCurrentProcess(),
            if above_normal { ABOVE_NORMAL_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS },
        );
    }
}

#[link(name = "advapi32")]
extern "system" {
    pub fn RegCreateKeyExW(hkey: isize, sub_key: *const u16, reserved: u32, class: *const u16, options: u32, access: u32, security: *mut c_void, result: *mut isize, disposition: *mut u32) -> i32;
    pub fn RegSetValueExW(hkey: isize, value: *const u16, reserved: u32, ty: u32, data: *const u8, len: u32) -> i32;
    pub fn RegDeleteTreeW(hkey: isize, sub_key: *const u16) -> i32;
    pub fn RegCloseKey(hkey: isize) -> i32;
    pub fn RegOpenKeyExW(hkey: isize, sub_key: *const u16, options: u32, access: u32, result: *mut isize) -> i32;
    pub fn RegDeleteValueW(hkey: isize, value: *const u16) -> i32;
    pub fn RegGetValueW(
        hkey: isize,
        sub_key: *const u16,
        value: *const u16,
        flags: u32,
        ty: *mut u32,
        data: *mut c_void,
        data_len: *mut u32,
    ) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    pub fn DragAcceptFiles(hwnd: HWND, accept: i32);
    pub fn DragQueryFileW(drop: *mut c_void, index: u32, buf: *mut u16, count: u32) -> u32;
    pub fn DragFinish(drop: *mut c_void);
    pub fn SHChangeNotify(event: i32, flags: u32, item1: *const c_void, item2: *const c_void);
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn lo_word(v: LPARAM) -> i32 { (v & 0xffff) as i16 as i32 }
pub fn hi_word(v: LPARAM) -> i32 { ((v >> 16) & 0xffff) as i16 as i32 }
/// Wheel notches from WM_MOUSEWHEEL's wParam (high word, signed). Never read
/// this from lParam: its high word is the mouse's screen Y, always positive.
pub fn wheel_delta(wp: WPARAM) -> f32 { ((wp >> 16) & 0xffff) as i16 as f32 / 120.0 }
#[repr(C)]
struct OpenFileNameW {
    l_struct_size: u32,
    hwnd_owner: HWND,
    h_instance: HINSTANCE,
    lpstr_filter: *const u16,
    lpstr_custom_filter: *mut u16,
    n_max_cust_filter: u32,
    n_filter_index: u32,
    lpstr_file: *mut u16,
    n_max_file: u32,
    lpstr_file_title: *mut u16,
    n_max_file_title: u32,
    lpstr_initial_dir: *const u16,
    lpstr_title: *const u16,
    flags: u32,
    n_file_offset: u16,
    n_file_extension: u16,
    lpstr_def_ext: *const u16,
    l_cust_data: isize,
    lpfn_hook: *mut c_void,
    lp_template_name: *const u16,
    pv_reserved: *mut c_void,
    dw_reserved: u32,
    flags_ex: u32,
}

#[link(name = "comdlg32")]
extern "system" {
    fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
}

const OFN_EXPLORER: u32 = 0x0008_0000;
const OFN_ALLOWMULTISELECT: u32 = 0x0000_0200;
const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
const OFN_NOCHANGEDIR: u32 = 0x0000_0008;

/// Native multi-select open dialog. Returns chosen file paths.
pub fn open_file_dialog(owner: HWND, initial_dir: &str) -> Vec<String> {
    open_dialog(owner, initial_dir, false)
}

/// Open dialog filtered to playlist files only (Add playlist).
pub fn open_playlist_dialog(owner: HWND, initial_dir: &str) -> Vec<String> {
    open_dialog(owner, initial_dir, true)
}

fn open_dialog(owner: HWND, initial_dir: &str, playlists_only: bool) -> Vec<String> {
    let filter: Vec<u16> = if playlists_only {
        "Playlists\u{0}*.mpcpl;*.m3u;*.m3u8;*.pls\u{0}All files\u{0}*.*\u{0}\u{0}".encode_utf16().collect()
    } else {
        "Media & playlists\u{0}*.mp4;*.mkv;*.webm;*.mov;*.avi;*.mp3;*.flac;*.wav;*.ogg;*.m4a;*.aac;*.opus;*.ts;*.m2ts;*.wmv;*.flv;*.mpcpl;*.m3u;*.m3u8;*.pls\u{0}Playlists\u{0}*.mpcpl;*.m3u;*.m3u8;*.pls\u{0}All files\u{0}*.*\u{0}\u{0}"
            .encode_utf16().collect()
    };
    let title = wide(if playlists_only { "Add playlist" } else { "Open media" });
    let init = wide(initial_dir);
    let mut buf: Vec<u16> = vec![0; 32768];
    let mut ofn: OpenFileNameW = unsafe { std::mem::zeroed() };
    ofn.l_struct_size = std::mem::size_of::<OpenFileNameW>() as u32;
    ofn.hwnd_owner = owner;
    ofn.lpstr_filter = filter.as_ptr();
    ofn.n_filter_index = 1;
    ofn.lpstr_file = buf.as_mut_ptr();
    ofn.n_max_file = buf.len() as u32;
    ofn.lpstr_initial_dir = if initial_dir.is_empty() { std::ptr::null() } else { init.as_ptr() };
    ofn.lpstr_title = title.as_ptr();
    ofn.flags = OFN_EXPLORER | OFN_ALLOWMULTISELECT | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return Vec::new();
    }
    // Buffer: single file = full path; multi = dir\0name1\0name2\0\0
    let mut parts: Vec<String> = Vec::new();
    let mut start = 0usize;
    for i in 0..buf.len() {
        if buf[i] == 0 {
            if i == start {
                break;
            }
            parts.push(String::from_utf16_lossy(&buf[start..i]));
            start = i + 1;
        }
    }
    if parts.len() <= 1 {
        return parts;
    }
    let dir = parts[0].clone();
    parts[1..].iter().map(|name| format!("{dir}\\{name}")).collect()
}

/// Extract file paths from a WM_DROPFILES handle (and finish the drop).
pub fn dropped_files(drop: *mut c_void) -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let count = DragQueryFileW(drop, 0xFFFF_FFFF, std::ptr::null_mut(), 0);
        for i in 0..count {
            let len = DragQueryFileW(drop, i, std::ptr::null_mut(), 0);
            let mut buf: Vec<u16> = vec![0; len as usize + 1];
            DragQueryFileW(drop, i, buf.as_mut_ptr(), buf.len() as u32);
            out.push(String::from_utf16_lossy(&buf[..len as usize]));
        }
        DragFinish(drop);
    }
    out
}

pub fn monitor_rect(hwnd: HWND) -> Rect {
    unsafe {
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info: MonitorInfo = std::mem::zeroed();
        info.cb_size = std::mem::size_of::<MonitorInfo>() as u32;
        if GetMonitorInfoW(mon, &mut info) != 0 {
            return info.rc_monitor;
        }
        Rect {
            left: 0,
            top: 0,
            right: GetSystemMetrics(SM_CXSCREEN),
            bottom: GetSystemMetrics(SM_CYSCREEN),
        }
    }
}

pub fn dpi_scale(hwnd: HWND) -> f32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 }
}

pub fn cursor_pos() -> Point {
    let mut pt = Point::default();
    unsafe { GetCursorPos(&mut pt) };
    pt
}

pub fn key_down(vk: i32) -> bool {
    unsafe { GetAsyncKeyState(vk) as u16 & 0x8000 != 0 }
}

// --- Stage 2.5: frameless window + layered glass overlay ---
pub const WS_EX_LAYERED: u32 = 0x0008_0000;
pub const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
pub const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
pub const WS_MAXIMIZEBOX: u32 = 0x0001_0000;
pub const SW_MINIMIZE: i32 = 6;
pub const SW_SHOWNOACTIVATE: i32 = 4;
pub const WM_NCCALCSIZE: u32 = 0x0083;
pub const WM_NCLBUTTONDOWN: u32 = 0x00A1;
pub const WM_WINDOWPOSCHANGED: u32 = 0x0047;
pub const WM_MOUSEACTIVATE: u32 = 0x0021;
pub const MA_NOACTIVATE: isize = 3;
pub const TME_LEAVE: u32 = 0x0000_0002;
pub const IDC_HAND: usize = 32649;
pub const IDC_SIZEWE: usize = 32644;
pub const HTCAPTION: usize = 2;
pub const HTLEFT: isize = 10;
pub const HTRIGHT: isize = 11;
pub const HTTOP: isize = 12;
pub const HTTOPLEFT: isize = 13;
pub const HTTOPRIGHT: isize = 14;
pub const HTBOTTOM: isize = 15;
pub const HTBOTTOMLEFT: isize = 16;
pub const HTBOTTOMRIGHT: isize = 17;
pub const HTCLIENT: isize = 1;
pub const HTTRANSPARENT: isize = -1;
pub const ULW_ALPHA: u32 = 0x0000_0002;
pub const AC_SRC_OVER: u8 = 0x00;
pub const AC_SRC_ALPHA: u8 = 0x01;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct BlendFunction {
    pub blend_op: u8,
    pub blend_flags: u8,
    pub source_constant_alpha: u8,
    pub alpha_format: u8,
}

#[repr(C)]
pub struct BitmapInfoHeader {
    pub bi_size: u32,
    pub bi_width: i32,
    pub bi_height: i32,
    pub bi_planes: u16,
    pub bi_bit_count: u16,
    pub bi_compression: u32,
    pub bi_size_image: u32,
    pub bi_x_pels_per_meter: i32,
    pub bi_y_pels_per_meter: i32,
    pub bi_clr_used: u32,
    pub bi_clr_important: u32,
}

#[repr(C)]
pub struct BitmapInfo {
    pub bmi_header: BitmapInfoHeader,
    pub bmi_colors: [u32; 1],
}

#[repr(C)]
pub struct Margins {
    pub cx_left_width: i32,
    pub cx_right_width: i32,
    pub cy_top_height: i32,
    pub cy_bottom_height: i32,
}

#[link(name = "user32")]
extern "system" {
    pub fn UpdateLayeredWindow(hwnd: HWND, hdc_dst: HDC, ppt_dst: *const Point,
        psize: *const Point, hdc_src: HDC, ppt_src: *const Point,
        cr_key: u32, pblend: *const BlendFunction, dw_flags: u32) -> i32;
    pub fn SendMessageW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
    pub fn ShowCursor(show: i32) -> i32;
    pub fn IsIconic(hwnd: HWND) -> i32;
    pub fn SetForegroundWindow(hwnd: HWND) -> i32;
    pub fn TrackMouseEvent(tme: *mut TrackMouseEvent) -> i32;
}

#[repr(C)]
pub struct TrackMouseEvent {
    pub cb_size: u32,
    pub flags: u32,
    pub hwnd_track: HWND,
    pub hover_time: u32,
}

/// Register for WM_MOUSELEAVE on `hwnd`.
pub fn track_leave(hwnd: HWND) {
    let mut t = TrackMouseEvent {
        cb_size: std::mem::size_of::<TrackMouseEvent>() as u32,
        flags: TME_LEAVE,
        hwnd_track: hwnd,
        hover_time: 0,
    };
    unsafe { TrackMouseEvent(&mut t) };
}

/// Read a REG_DWORD from HKCU, `None` if missing.
pub fn reg_dword(sub_key: &str, value: &str) -> Option<u32> {
    let (key, val) = (wide(sub_key), wide(value));
    let mut data: u32 = 0;
    let mut len: u32 = 4;
    let rc = unsafe {
        RegGetValueW(
            0x8000_0001_u32 as i32 as isize, // HKEY_CURRENT_USER
            key.as_ptr(),
            val.as_ptr(),
            0x0000_0010, // RRF_RT_REG_DWORD
            std::ptr::null_mut(),
            &mut data as *mut u32 as *mut c_void,
            &mut len,
        )
    };
    (rc == 0).then_some(data)
}

const HKCU: isize = 0x8000_0001_u32 as i32 as isize;

/// Write a REG_SZ value under HKCU, creating the key.
pub fn reg_set_string(sub_key: &str, value: &str, data: &str) -> bool {
    unsafe {
        let mut key: isize = 0;
        let rc = RegCreateKeyExW(HKCU, wide(sub_key).as_ptr(), 0, std::ptr::null(), 0, 0x0002, std::ptr::null_mut(), &mut key, std::ptr::null_mut());
        if rc != 0 {
            return false;
        }
        let wide_data = wide(data);
        let wide_value = wide(value);
        let value_ptr = if value.is_empty() { std::ptr::null() } else { wide_value.as_ptr() };
        let rc = RegSetValueExW(key, value_ptr, 0, 1, wide_data.as_ptr() as *const u8, (wide_data.len() * 2) as u32);
        RegCloseKey(key);
        rc == 0
    }
}

/// Delete a whole HKCU key tree (missing key is fine).
pub fn reg_delete_tree(sub_key: &str) {
    unsafe {
        RegDeleteTreeW(HKCU, wide(sub_key).as_ptr());
    }
}

/// Read a REG_SZ value from HKCU, `None` if missing.
pub fn reg_string(sub_key: &str, value: &str) -> Option<String> {
    let (key, val) = (wide(sub_key), wide(value));
    let mut len: u32 = 0;
    let rc = unsafe {
        RegGetValueW(HKCU, key.as_ptr(), val.as_ptr(), 0x0000_0002, std::ptr::null_mut(), std::ptr::null_mut(), &mut len)
    };
    if rc != 0 || len == 0 {
        return None;
    }
    let mut buf = vec![0u16; (len / 2) as usize + 1];
    let mut len2 = (buf.len() * 2) as u32;
    let rc = unsafe {
        RegGetValueW(HKCU, key.as_ptr(), val.as_ptr(), 0x0000_0002, std::ptr::null_mut(), buf.as_mut_ptr() as *mut c_void, &mut len2)
    };
    if rc != 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf).trim_end_matches('\0').to_string())
}

/// Delete one HKCU value, leaving the key and other values alone.
pub fn reg_delete_value(sub_key: &str, value: &str) {
    unsafe {
        let mut key: isize = 0;
        // KEY_SET_VALUE; open (not create) so cleanup creates nothing.
        if RegOpenKeyExW(HKCU, wide(sub_key).as_ptr(), 0, 0x0002, &mut key) == 0 {
            RegDeleteValueW(key, wide(value).as_ptr());
            RegCloseKey(key);
        }
    }
}

/// (ProgId, type description, extensions) per media kind. Keep the
/// extensions in sync with library::VIDEO_EXTS / AUDIO_EXTS.
const ASSOC_KINDS: &[(&str, &str, &[&str])] = &[
    (
        "RustMPC.Video",
        "RustMPC video file",
        &[
            ".mp4", ".mkv", ".webm", ".mov", ".avi", ".ts", ".m2ts", ".wmv", ".flv", ".mpg",
            ".mpeg", ".3gp", ".m4v", ".vob", ".ogv", ".3g2", ".f4v",
        ],
    ),
    (
        "RustMPC.Audio",
        "RustMPC audio file",
        &[
            ".mp3", ".flac", ".wav", ".ogg", ".m4a", ".aac", ".opus", ".wma", ".aiff", ".ape",
        ],
    ),
    (
        "RustMPC.Playlist",
        "RustMPC playlist file",
        &[".mpcpl", ".m3u", ".m3u8", ".pls"],
    ),
];

/// Register in Windows "Open with" (per-user, no admin). Idempotent.
pub fn register_open_with() {
    let Ok(exe) = std::env::current_exe() else { return };
    let exe = exe.to_string_lossy().to_string();
    let base = r"Software\Classes\Applications\RustMPC.exe";
    reg_set_string(base, "FriendlyAppName", "RustMPC");
    reg_set_string(&format!(r"{base}\shell\open\command"), "", &format!("\"{exe}\" \"%1\""));
    for (_, _, exts) in ASSOC_KINDS {
        for ext in *exts {
            reg_set_string(&format!(r"{base}\SupportedTypes"), ext, "");
        }
    }
}

/// Undo register_open_with (the --uninstall cleanup).
pub fn unregister_open_with() {
    reg_delete_tree(r"Software\Classes\Applications\RustMPC.exe");
}

fn notify_assoc_changed() {
    // SHCNE_ASSOCCHANGED: Explorer refreshes icons / Open with lists.
    unsafe { SHChangeNotify(0x0800_0000, 0, std::ptr::null(), std::ptr::null()) };
}

/// Register file associations the supported per-user way: ProgIds +
/// Capabilities + RegisteredApplications, so RustMPC appears in Windows
/// Settings > Default apps and in "Open with". This never touches the
/// user's chosen defaults (UserChoice) - picking RustMPC as default is
/// the user's click in Settings or Open with > Always. Idempotent;
/// skips the writes (and the shell notify) when already registered for
/// this exe path, unless `force`.
pub fn register_file_associations(force: bool) {
    let Ok(exe) = std::env::current_exe() else { return };
    let exe = exe.to_string_lossy().to_string();
    let command = format!("\"{exe}\" \"%1\"");
    if !force
        && reg_string(r"Software\Classes\RustMPC.Video\shell\open\command", "").as_deref()
            == Some(command.as_str())
        && reg_string(r"Software\RegisteredApplications", "RustMPC").is_some()
        && reg_string(r"Software\RustMPC\Capabilities", "ApplicationName").is_some()
    {
        return;
    }
    for (prog_id, description, exts) in ASSOC_KINDS {
        let base = format!(r"Software\Classes\{prog_id}");
        reg_set_string(&base, "", description);
        reg_set_string(&format!(r"{base}\DefaultIcon"), "", &format!("\"{exe}\",0"));
        reg_set_string(&format!(r"{base}\shell\open"), "FriendlyAppName", "RustMPC");
        reg_set_string(&format!(r"{base}\shell\open\command"), "", &command);
        for ext in *exts {
            reg_set_string(
                &format!(r"Software\Classes\{ext}\OpenWithProgids"),
                prog_id,
                "",
            );
            reg_set_string(r"Software\RustMPC\Capabilities\FileAssociations", ext, prog_id);
        }
    }
    let caps = r"Software\RustMPC\Capabilities";
    reg_set_string(caps, "ApplicationName", "RustMPC");
    reg_set_string(
        caps,
        "ApplicationDescription",
        "Sleek Windows media player in Rust, dedicated to cloning the MPC experience",
    );
    reg_set_string(caps, "ApplicationIcon", &format!("{exe},0"));
    reg_set_string(r"Software\RegisteredApplications", "RustMPC", caps);
    notify_assoc_changed();
}

/// Undo register_file_associations (the --uninstall cleanup). Only our
/// own ProgIds/values are removed; other apps' entries stay untouched.
pub fn unregister_file_associations() {
    for (prog_id, _, exts) in ASSOC_KINDS {
        reg_delete_tree(&format!(r"Software\Classes\{prog_id}"));
        for ext in *exts {
            reg_delete_value(&format!(r"Software\Classes\{ext}\OpenWithProgids"), prog_id);
        }
    }
    reg_delete_tree(r"Software\RustMPC");
    reg_delete_value(r"Software\RegisteredApplications", "RustMPC");
    notify_assoc_changed();
}

/// Magic tag for our WM_COPYDATA payload ("RPMC"), so foreign senders are ignored.
const COPYDATA_MAGIC: usize = 0x5250_4D43;

/// Claim the single-instance mutex for this profile scope. Returns true for
/// the first instance. The handle is deliberately never closed: the OS
/// releases it at process exit, which is exactly the lifetime we want.
/// Fails open (true) if the mutex cannot be created at all.
pub fn claim_single_instance(scope: &str) -> bool {
    let name = wide(&format!(r"Local\RustMPC.SingleInstance.{scope}"));
    let handle = unsafe { CreateMutexW(std::ptr::null_mut(), 0, name.as_ptr()) };
    if handle.is_null() {
        return true;
    }
    // ERROR_ALREADY_EXISTS: another instance of this profile is running.
    unsafe { GetLastError() != 183 }
}

/// Hand `paths` to the already-running instance and bring it to the front.
/// Retries briefly: the first instance may still be starting (window not
/// created yet, or App not installed yet, which answers 0). Returns false
/// if no instance accepted the files, so the caller can play them itself.
pub fn forward_to_existing_instance(paths: &[String]) -> bool {
    let class = wide("RustMPCMain");
    let mut payload: Vec<u16> = paths.join("\n").encode_utf16().collect();
    let cds = CopyDataStruct {
        dw_data: COPYDATA_MAGIC,
        cb_data: (payload.len() * 2) as u32,
        lp_data: payload.as_mut_ptr() as *mut c_void,
    };
    for _ in 0..30 {
        let hwnd = unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) };
        if !hwnd.is_null() {
            let mut out: usize = 0;
            let sent = unsafe {
                AllowSetForegroundWindow(0xFFFF_FFFF); // ASFW_ANY
                SendMessageTimeoutW(
                    hwnd,
                    WM_COPYDATA,
                    0,
                    &cds as *const CopyDataStruct as LPARAM,
                    0x0002, // SMTO_ABORTIFHUNG
                    3000,
                    &mut out,
                )
            };
            if sent != 0 && out == 1 {
                unsafe { SetForegroundWindow(hwnd) };
                return true;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}

/// Parse a WM_COPYDATA payload sent by forward_to_existing_instance.
/// Anything without our magic tag yields no paths.
pub fn copydata_paths(lp: LPARAM) -> Vec<String> {
    if lp == 0 {
        return Vec::new();
    }
    let cds = unsafe { &*(lp as *const CopyDataStruct) };
    if cds.dw_data != COPYDATA_MAGIC || cds.lp_data.is_null() || cds.cb_data < 2 {
        return Vec::new();
    }
    let units = unsafe {
        std::slice::from_raw_parts(cds.lp_data as *const u16, (cds.cb_data / 2) as usize)
    };
    String::from_utf16_lossy(units)
        .split('\n')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

#[link(name = "gdi32")]
extern "system" {
    pub fn CreateCompatibleDC(hdc: HDC) -> HDC;
    pub fn DeleteDC(hdc: HDC) -> i32;
    pub fn CreateDIBSection(hdc: HDC, bmi: *const BitmapInfo, usage: u32,
        bits: *mut *mut c_void, section: *mut c_void, offset: u32) -> *mut c_void;
    pub fn SelectObject(hdc: HDC, obj: *mut c_void) -> *mut c_void;
    pub fn BitBlt(hdc_dst: HDC, x: i32, y: i32, w: i32, h: i32, hdc_src: HDC, x1: i32, y1: i32, rop: u32) -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    pub fn DwmExtendFrameIntoClientArea(hwnd: HWND, margins: *const Margins) -> i32;
}

// ── Save dialog / clipboard / explorer (playlist) ─────────────────────────────

#[link(name = "comdlg32")]
extern "system" {
    fn GetSaveFileNameW(ofn: *mut OpenFileNameW) -> i32;
}

const OFN_OVERWRITEPROMPT: u32 = 0x0000_0002;

/// Native save dialog. `kind`: 0 = playlist (.mpcpl/.m3u8), 1 = image (.jpg/.png).
pub fn save_file_dialog(owner: HWND, initial_dir: &str, default_name: &str, kind: u8) -> Option<String> {
    let filter_str = if kind == 1 {
        "JPEG image\u{0}*.jpg\u{0}PNG image\u{0}*.png\u{0}\u{0}"
    } else {
        "MPC playlist\u{0}*.mpcpl\u{0}M3U8 playlist\u{0}*.m3u8\u{0}\u{0}"
    };
    let filter: Vec<u16> = filter_str.encode_utf16().collect();
    let title = wide(if kind == 1 { "Save thumbnail" } else { "Save playlist" });
    let init = wide(initial_dir);
    let def_ext = wide(if kind == 1 { "jpg" } else { "mpcpl" });
    let mut buf: Vec<u16> = vec![0; 32768];
    for (i, u) in default_name.encode_utf16().take(32000).enumerate() {
        buf[i] = u;
    }
    let mut ofn: OpenFileNameW = unsafe { std::mem::zeroed() };
    ofn.l_struct_size = std::mem::size_of::<OpenFileNameW>() as u32;
    ofn.hwnd_owner = owner;
    ofn.lpstr_filter = filter.as_ptr();
    ofn.n_filter_index = 1;
    ofn.lpstr_file = buf.as_mut_ptr();
    ofn.n_max_file = buf.len() as u32;
    ofn.lpstr_initial_dir = if initial_dir.is_empty() { std::ptr::null() } else { init.as_ptr() };
    ofn.lpstr_title = title.as_ptr();
    ofn.lpstr_def_ext = def_ext.as_ptr();
    ofn.flags = OFN_EXPLORER | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_OVERWRITEPROMPT;
    let ok = unsafe { GetSaveFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let end = buf.iter().position(|u| *u == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..end]))
}

#[link(name = "kernel32")]
extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
    fn GlobalLock(mem: *mut c_void) -> *mut c_void;
    fn GlobalUnlock(mem: *mut c_void) -> i32;
    fn GlobalFree(mem: *mut c_void) -> *mut c_void;
    fn GlobalSize(mem: *mut c_void) -> usize;
}

#[link(name = "user32")]
extern "system" {
    fn OpenClipboard(owner: HWND) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, mem: *mut c_void) -> *mut c_void;
    fn GetClipboardData(format: u32) -> *mut c_void;
    fn IsClipboardFormatAvailable(format: u32) -> i32;
}

const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;
const GMEM_MOVEABLE: u32 = 0x0002;

fn global_from_bytes(bytes: &[u8]) -> *mut c_void {
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1));
        if mem.is_null() {
            return mem;
        }
        let dst = GlobalLock(mem) as *mut u8;
        if dst.is_null() {
            GlobalFree(mem);
            return std::ptr::null_mut();
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len());
        GlobalUnlock(mem);
        mem
    }
}

/// Copy file paths to the clipboard as CF_HDROP + plain text.
pub fn clipboard_copy_files(owner: HWND, paths: &[String]) -> bool {
    if paths.is_empty() {
        return false;
    }
    let mut drop: Vec<u8> = Vec::new();
    drop.extend_from_slice(&20u32.to_le_bytes());
    drop.extend_from_slice(&[0u8; 8]);
    drop.extend_from_slice(&0u32.to_le_bytes());
    drop.extend_from_slice(&1u32.to_le_bytes());
    for p in paths {
        for u in p.encode_utf16() {
            drop.extend_from_slice(&u.to_le_bytes());
        }
        drop.extend_from_slice(&0u16.to_le_bytes());
    }
    drop.extend_from_slice(&0u16.to_le_bytes());
    let text = paths.join("\r\n");
    let mut text_bytes: Vec<u8> = Vec::new();
    for u in text.encode_utf16() {
        text_bytes.extend_from_slice(&u.to_le_bytes());
    }
    text_bytes.extend_from_slice(&0u16.to_le_bytes());
    unsafe {
        if OpenClipboard(owner) == 0 {
            return false;
        }
        EmptyClipboard();
        let hdrop = global_from_bytes(&drop);
        if !hdrop.is_null() {
            SetClipboardData(CF_HDROP, hdrop);
        }
        let htext = global_from_bytes(&text_bytes);
        if !htext.is_null() {
            SetClipboardData(CF_UNICODETEXT, htext);
        }
        CloseClipboard();
    }
    true
}

/// Read file paths from the clipboard: CF_HDROP first, else text lines.
pub fn clipboard_paste_paths(owner: HWND) -> Vec<String> {
    unsafe {
        if OpenClipboard(owner) == 0 {
            return Vec::new();
        }
        let mut out: Vec<String> = Vec::new();
        if IsClipboardFormatAvailable(CF_HDROP) != 0 {
            let mem = GetClipboardData(CF_HDROP);
            if !mem.is_null() {
                out = dropped_files(mem);
            }
        }
        if out.is_empty() && IsClipboardFormatAvailable(CF_UNICODETEXT) != 0 {
            let mem = GetClipboardData(CF_UNICODETEXT);
            if !mem.is_null() {
                let ptr = GlobalLock(mem) as *const u16;
                if !ptr.is_null() {
                    let max = GlobalSize(mem) / 2;
                    let slice = std::slice::from_raw_parts(ptr, max);
                    let end = slice.iter().position(|u| *u == 0).unwrap_or(max);
                    let text = String::from_utf16_lossy(&slice[..end]);
                    out = text.lines().map(|l| l.trim().trim_matches('"').to_string()).filter(|l| !l.is_empty()).collect();
                    GlobalUnlock(mem);
                }
            }
        }
        CloseClipboard();
        out
    }
}

#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(hwnd: HWND, op: *const u16, file: *const u16, params: *const u16, dir: *const u16, show: i32) -> *mut c_void;
}

/// Open Explorer with the item selected (MPC "Explore item").
#[repr(C)]
struct BrowseInfoW {
    hwnd_owner: HWND,
    pidl_root: *mut std::ffi::c_void,
    psz_display_name: *mut u16,
    lpsz_title: *const u16,
    ul_flags: u32,
    lpfn: Option<unsafe extern "system" fn(HWND, u32, LPARAM, LPARAM) -> i32>,
    l_param: LPARAM,
    i_image: i32,
}
#[link(name = "shell32")]
extern "system" {
    fn SHBrowseForFolderW(bi: *mut BrowseInfoW) -> *mut std::ffi::c_void;
    fn SHGetPathFromIDListW(pidl: *const std::ffi::c_void, psz_path: *mut u16) -> i32;
}
#[link(name = "ole32")]
extern "system" {
    fn CoTaskMemFree(pv: *mut std::ffi::c_void);
}

/// Folder picker (SHBrowseForFolder). Returns the chosen folder path.
pub fn open_folder_dialog(owner: HWND) -> Option<String> {
    unsafe {
        let title = wide("Open folder");
        let mut display = [0u16; 260];
        let mut bi = BrowseInfoW {
            hwnd_owner: owner,
            pidl_root: std::ptr::null_mut(),
            psz_display_name: display.as_mut_ptr(),
            lpsz_title: title.as_ptr(),
            ul_flags: 0x0001 | 0x0040, // BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE
            lpfn: None,
            l_param: 0,
            i_image: 0,
        };
        let pidl = SHBrowseForFolderW(&mut bi);
        if pidl.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let ok = SHGetPathFromIDListW(pidl, buf.as_mut_ptr());
        CoTaskMemFree(pidl);
        if ok == 0 {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

pub fn explore_item(path: &str) {
    let op = wide("open");
    let exe = wide("explorer.exe");
    let params = wide(&format!("/select,\"{path}\""));
    unsafe {
        ShellExecuteW(std::ptr::null_mut(), op.as_ptr(), exe.as_ptr(), params.as_ptr(), std::ptr::null(), SW_SHOW);
    }
}

// -- Taskbar overlay icon (MPC-style play/pause badge) ---------------------
// Static icons, set only on state change: no animation, no timer, no cost.

#[repr(C)]
struct Guid {
    d1: u32,
    d2: u16,
    d3: u16,
    d4: [u8; 8],
}

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> i32;
    fn CoCreateInstance(
        clsid: *const Guid,
        outer: *mut c_void,
        clsctx: u32,
        iid: *const Guid,
        ppv: *mut *mut c_void,
    ) -> i32;
}

#[repr(C)]
struct IconInfo {
    is_icon: i32,
    x_hotspot: u32,
    y_hotspot: u32,
    mask: *mut c_void,
    color: *mut c_void,
}

extern "system" {
    fn CreateIconIndirect(info: *mut IconInfo) -> *mut c_void;
    fn CreateBitmap(w: i32, h: i32, planes: u32, bpp: u32, bits: *const c_void) -> *mut c_void;
}

/// 32x32 badge: filled circle + white play triangle or pause bars.
fn make_badge_icon(paused: bool) -> *mut c_void {
    unsafe {
        let bmi = BitmapInfo {
            bmi_header: BitmapInfoHeader {
                bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                bi_width: 32,
                bi_height: -32,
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
        let mut bits: *mut c_void = std::ptr::null_mut();
        let dc = GetDC(std::ptr::null_mut());
        let bmp = CreateDIBSection(dc, &bmi, 0, &mut bits, std::ptr::null_mut(), 0);
        ReleaseDC(std::ptr::null_mut(), dc);
        if bmp.is_null() || bits.is_null() {
            return std::ptr::null_mut();
        }
        let px = bits as *mut u32;
        // BGRA premultiplied-ish (opaque where drawn).
        let (cr, cg, cb): (u32, u32, u32) = if paused { (245, 166, 35) } else { (46, 184, 92) };
        let circle = 0xFF00_0000 | (cr << 16) | (cg << 8) | cb;
        let white = 0xFFFF_FFFFu32;
        for y in 0..32i32 {
            for x in 0..32i32 {
                let dx = x as f32 - 15.5;
                let dy = y as f32 - 15.5;
                let mut v = 0u32;
                if dx * dx + dy * dy <= 15.0 * 15.0 {
                    v = circle;
                    let glyph = if paused {
                        (10..=13).contains(&x) && (9..=22).contains(&y)
                            || (18..=21).contains(&x) && (9..=22).contains(&y)
                    } else {
                        // Play triangle: x in [11, 23], narrowing with |y-15.5|.
                        x >= 11 && (x as f32) <= 23.0 - (y as f32 - 15.5).abs() * 1.5
                    };
                    if glyph {
                        v = white;
                    }
                }
                *px.add((y * 32 + x) as usize) = v;
            }
        }
        let mask = CreateBitmap(32, 32, 1, 1, std::ptr::null());
        let mut info = IconInfo { is_icon: 1, x_hotspot: 0, y_hotspot: 0, mask, color: bmp };
        let icon = CreateIconIndirect(&mut info);
        DeleteObject(mask);
        DeleteObject(bmp);
        icon
    }
}

/// state: 0 = clear, 1 = playing, 2 = paused.
pub fn set_taskbar_overlay(hwnd: HWND, state: i8) {
    use std::sync::OnceLock;
    static TASKBAR: OnceLock<usize> = OnceLock::new();
    static ICONS: OnceLock<(usize, usize)> = OnceLock::new();
    unsafe {
        let tb = *TASKBAR.get_or_init(|| {
            CoInitializeEx(std::ptr::null_mut(), 2); // COINIT_APARTMENTTHREADED
            let clsid = Guid { d1: 0x56FDF344, d2: 0xFD6D, d3: 0x11D0, d4: [0x95, 0x8A, 0x00, 0x60, 0x97, 0xC9, 0xA0, 0x90] };
            let iid = Guid { d1: 0xEA1AFB91, d2: 0x9E28, d3: 0x4B86, d4: [0x90, 0xE9, 0x9E, 0x9F, 0x8A, 0x5E, 0xEF, 0xAF] };
            let mut obj: *mut c_void = std::ptr::null_mut();
            let hr = CoCreateInstance(&clsid, std::ptr::null_mut(), 1, &iid, &mut obj);
            if hr < 0 || obj.is_null() {
                return 0;
            }
            // HrInit (vtable index 3)
            let vtbl = *(obj as *const *const usize);
            let hr_init: extern "system" fn(*mut c_void) -> i32 = std::mem::transmute(*vtbl.add(3));
            hr_init(obj);
            obj as usize
        });
        if tb == 0 {
            return;
        }
        let (play, pause) = *ICONS.get_or_init(|| (make_badge_icon(false) as usize, make_badge_icon(true) as usize));
        let icon = match state {
            1 => play as *mut c_void,
            2 => pause as *mut c_void,
            _ => std::ptr::null_mut(),
        };
        let desc = wide(match state {
            1 => "Playing",
            2 => "Paused",
            _ => "",
        });
        // SetOverlayIcon (vtable index 18)
        let obj = tb as *mut c_void;
        let vtbl = *(obj as *const *const usize);
        let set_overlay: extern "system" fn(*mut c_void, HWND, *mut c_void, *const u16) -> i32 =
            std::mem::transmute(*vtbl.add(18));
        set_overlay(obj, hwnd, icon, desc.as_ptr());
    }
}

// -- Shell thumbnails (Stage 3 library) ------------------------------------
// IShellItemImageFactory: the same thumbnail Explorer shows, so no
// ffmpeg and no second mpv instance. Returns premultiplied BGRA.

#[repr(C)]
#[derive(Clone, Copy)]
struct SizeXY {
    cx: i32,
    cy: i32,
}

#[repr(C)]
struct GdiBitmap {
    bm_type: i32,
    bm_width: i32,
    bm_height: i32,
    bm_width_bytes: i32,
    bm_planes: u16,
    bm_bits_pixel: u16,
    bm_bits: *mut c_void,
}

#[link(name = "shell32")]
extern "system" {
    fn SHCreateItemFromParsingName(path: *const u16, bind: *mut c_void, iid: *const Guid, ppv: *mut *mut c_void) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn GetObjectW(obj: *mut c_void, len: i32, buf: *mut c_void) -> i32;
    fn GetDIBits(hdc: HDC, bmp: *mut c_void, start: u32, lines: u32, bits: *mut c_void, bmi: *mut BitmapInfo, usage: u32) -> i32;
}

/// Thumbnail (or album art / icon fallback) for a media file, fitted
/// inside `max_w` x `max_h`. Safe to call from a worker thread; COM is
/// initialized per thread on first use. None when the shell has no
/// image for the file (caller draws a placeholder).
pub fn shell_thumbnail(path: &str, max_w: i32, max_h: i32) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        CoInitializeEx(std::ptr::null_mut(), 2); // COINIT_APARTMENTTHREADED
        // IID_IShellItemImageFactory
        let iid = Guid { d1: 0xBCC18B79, d2: 0xBA16, d3: 0x442F, d4: [0x80, 0xC4, 0x8A, 0x59, 0xC3, 0x0C, 0x46, 0x3B] };
        let wide_path = wide(path);
        let mut obj: *mut c_void = std::ptr::null_mut();
        let hr = SHCreateItemFromParsingName(wide_path.as_ptr(), std::ptr::null_mut(), &iid, &mut obj);
        if hr < 0 || obj.is_null() {
            return None;
        }
        let vtbl = *(obj as *const *const usize);
        // GetImage (index 3), Release (index 2)
        let get_image: extern "system" fn(*mut c_void, SizeXY, u32, *mut *mut c_void) -> i32 =
            std::mem::transmute(*vtbl.add(3));
        let release: extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vtbl.add(2));
        let mut bmp: *mut c_void = std::ptr::null_mut();
        // SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK first; then any image
        // (album art / icon) so audio files still get a picture.
        for flags in [0x8u32 | 0x1, 0x1] {
            bmp = std::ptr::null_mut();
            let hr = get_image(obj, SizeXY { cx: max_w, cy: max_h }, flags, &mut bmp);
            if hr >= 0 && !bmp.is_null() {
                break;
            }
            bmp = std::ptr::null_mut();
        }
        release(obj);
        if bmp.is_null() {
            return None;
        }
        let mut bm: GdiBitmap = std::mem::zeroed();
        if GetObjectW(bmp, std::mem::size_of::<GdiBitmap>() as i32, &mut bm as *mut GdiBitmap as *mut c_void) == 0 {
            DeleteObject(bmp);
            return None;
        }
        let (w, h) = (bm.bm_width, bm.bm_height.abs());
        if !(1..=2048).contains(&w) || !(1..=2048).contains(&h) {
            DeleteObject(bmp);
            return None;
        }
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        let mut bmi = BitmapInfo {
            bmi_header: BitmapInfoHeader {
                bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                bi_width: w,
                bi_height: -h, // top-down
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
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let lines = GetDIBits(dc, bmp, 0, h as u32, pixels.as_mut_ptr() as *mut c_void, &mut bmi, 0);
        DeleteDC(dc);
        DeleteObject(bmp);
        if lines == 0 {
            return None;
        }
        // Video thumbnails often come back with a zeroed alpha channel;
        // treat an all-zero alpha as fully opaque. Icons / album art
        // carry real premultiplied alpha and are left alone.
        if pixels.iter().skip(3).step_by(4).all(|a| *a == 0) {
            for a in pixels.iter_mut().skip(3).step_by(4) {
                *a = 255;
            }
        }
        Some((w as u32, h as u32, pixels))
    }
}



