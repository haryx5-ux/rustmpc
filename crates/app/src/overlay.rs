//! Native Direct2D + DirectWrite overlay renderer.
//!
//! Instead of a full-window OpenGL/egui stack (WGL context + AMD OpenGL
//! driver + FBO + CPU readback + full-screen layered surface), the UI is
//! drawn with Direct2D's software DC render target straight into small
//! 32-bit premultiplied BGRA DIBs, one per strip:
//!
//!   * top strip    — title bar gradient, menu button, filename, window buttons
//!   * bottom strip — seek bar + button row gradient
//!   * popup        — panels / menus, only alive while one is open
//!
//! Each strip is its own layered window (`UpdateLayeredWindow`). Fully
//! transparent pixels are click-through, so the video underneath keeps
//! receiving mouse input everywhere except on the bars themselves.

use crate::win::*;
use std::cell::RefCell;
use std::collections::HashMap;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::RECT as WRECT;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::HDC as GdiHDC;

// ── Colors ────────────────────────────────────────────────────────────────────

/// Straight-alpha sRGB color.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
        Color { r, g, b, a: 255 }
    }
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
        Color { r, g, b, a }
    }
    pub const fn black(a: u8) -> Color {
        Color { r: 0, g: 0, b: 0, a }
    }
    pub const WHITE: Color = Color::rgb(255, 255, 255);
    pub const TRANSPARENT: Color = Color::rgba(0, 0, 0, 0);
    /// Multiply alpha by `t` (egui's `gamma_multiply` for straight colors).
    pub fn mul(self, t: f32) -> Color {
        let f = t.clamp(0.0, 1.0);
        Color { a: (self.a as f32 * f).round().clamp(0.0, 255.0) as u8, ..self }
    }
    pub fn alpha(self, a: u8) -> Color {
        Color { a, ..self }
    }
}

fn d2c(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r as f32 / 255.0,
        g: c.g as f32 / 255.0,
        b: c.b as f32 / 255.0,
        a: c.a as f32 / 255.0,
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub const W_REG: i32 = 400;
pub const W_SEMI: i32 = 600;

// ── Gfx: the small drawing surface the UI is written against ──────────────────

pub struct Gfx<'a> {
    rt: &'a ID2D1DCRenderTarget,
    factory: &'a ID2D1Factory,
    brush: &'a ID2D1SolidColorBrush,
    round: &'a ID2D1StrokeStyle,
    dwrite: &'a IDWriteFactory,
    formats: &'a RefCell<HashMap<(i32, i32), IDWriteTextFormat>>,
    thumbs: &'a RefCell<HashMap<u64, ID2D1Bitmap>>,
    color: Color,
}

impl<'a> Gfx<'a> {
    fn set(&mut self, c: Color) {
        if self.color != c {
            self.color = c;
            unsafe { self.brush.SetColor(&d2c(c)) };
        }
    }

    // ── primitives ────────────────────────────────────────────────────────
    pub fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Color, radius: f32) {
        if w <= 0.0 || h <= 0.0 || c.a == 0 {
            return;
        }
        self.set(c);
        unsafe {
            if radius <= 0.0 {
                let r = D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
                let _ = self.rt.FillRectangle(&r, self.brush);
            } else {
                let rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h },
                    radiusX: radius.min(w / 2.0),
                    radiusY: radius.min(h / 2.0),
                };
                let _ = self.rt.FillRoundedRectangle(&rr, self.brush);
            }
        }
    }

    pub fn stroke_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, c: Color, width: f32) {
        if w <= 0.0 || h <= 0.0 || c.a == 0 {
            return;
        }
        self.set(c);
        unsafe {
            if radius <= 0.0 {
                let r = D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
                let _ = self.rt.DrawRectangle(&r, self.brush, width, None::<&ID2D1StrokeStyle>);
            } else {
                let rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h },
                    radiusX: radius.min(w / 2.0),
                    radiusY: radius.min(h / 2.0),
                };
                let _ = self.rt.DrawRoundedRectangle(&rr, self.brush, width, None::<&ID2D1StrokeStyle>);
            }
        }
    }

    pub fn fill_pill(&mut self, x: f32, y: f32, w: f32, h: f32, c: Color) {
        self.fill_rect(x, y, w, h, c, h / 2.0);
    }

    pub fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, c: Color, width: f32) {
        if c.a == 0 {
            return;
        }
        self.set(c);
        unsafe {
            self.rt.DrawLine(
                D2D_POINT_2F { x: x1, y: y1 },
                D2D_POINT_2F { x: x2, y: y2 },
                self.brush,
                width,
                self.round,
            );
        }
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, c: Color) {
        if r <= 0.0 || c.a == 0 {
            return;
        }
        self.set(c);
        let e = D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: r, radiusY: r };
        unsafe {
            let _ = self.rt.FillEllipse(&e, self.brush);
        }
    }

    fn geometry(&self, pts: &[(f32, f32)], closed: bool) -> Option<ID2D1PathGeometry> {
        if pts.len() < 2 {
            return None;
        }
        unsafe {
            let geo: ID2D1PathGeometry = self.factory.CreatePathGeometry().ok()?;
            let sink: ID2D1GeometrySink = geo.Open().ok()?;
            sink.SetFillMode(D2D1_FILL_MODE_WINDING);
            sink.BeginFigure(D2D_POINT_2F { x: pts[0].0, y: pts[0].1 }, D2D1_FIGURE_BEGIN_FILLED);
            let rest: Vec<D2D_POINT_2F> = pts[1..].iter().map(|&(x, y)| D2D_POINT_2F { x, y }).collect();
            sink.AddLines(&rest);
            sink.EndFigure(if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
            sink.Close().ok()?;
            Some(geo)
        }
    }

    /// Open polyline with round caps/joins (icons).
    pub fn polyline(&mut self, pts: &[(f32, f32)], c: Color, width: f32) {
        if pts.len() < 2 || c.a == 0 {
            return;
        }
        self.set(c);
        if pts.len() == 2 {
            unsafe {
                self.rt.DrawLine(
                    D2D_POINT_2F { x: pts[0].0, y: pts[0].1 },
                    D2D_POINT_2F { x: pts[1].0, y: pts[1].1 },
                    self.brush,
                    width,
                    self.round,
                );
            }
            return;
        }
        if let Some(geo) = self.geometry(pts, false) {
            unsafe {
                let _ = self.rt.DrawGeometry(&geo, self.brush, width, self.round);
            }
        }
    }

    pub fn fill_poly(&mut self, pts: &[(f32, f32)], c: Color) {
        if pts.len() < 3 || c.a == 0 {
            return;
        }
        self.set(c);
        if let Some(geo) = self.geometry(pts, true) {
            unsafe {
                let _ = self.rt.FillGeometry(&geo, self.brush, None::<&ID2D1Brush>);
            }
        }
    }

    pub fn push_clip(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let r = D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
        unsafe { self.rt.PushAxisAlignedClip(&r, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
    }

    pub fn pop_clip(&mut self) {
        unsafe { self.rt.PopAxisAlignedClip() };
    }

    /// Vertical black shade easing out along a smoothstep curve (`alpha` at the
    /// dark edge). Matches the reference's `eased_shade`.
    pub fn eased_shade(&mut self, x: f32, y: f32, w: f32, h: f32, alpha: f32, dark_at_top: bool) {
        const N: usize = 16;
        unsafe {
            let mut stops: [D2D1_GRADIENT_STOP; N + 1] = std::mem::zeroed();
            for (i, stop) in stops.iter_mut().enumerate() {
                let p = i as f32 / N as f32;
                let s = if dark_at_top { p } else { 1.0 - p };
                let fade = 1.0 - s * s * (3.0 - 2.0 * s);
                *stop = D2D1_GRADIENT_STOP {
                    position: p,
                    color: D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: (alpha * fade).clamp(0.0, 1.0) },
                };
            }
            let Ok(coll) = self.rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else {
                return;
            };
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F { x, y },
                endPoint: D2D_POINT_2F { x, y: y + h },
            };
            let Ok(grad) = self.rt.CreateLinearGradientBrush(&props, None, &coll) else {
                return;
            };
            let r = D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
            let _ = self.rt.FillRectangle(&r, &grad);
        }
    }

    /// Filled rect (optionally rounded) with a two-stop linear gradient.
    /// `vertical` = top→bottom, otherwise left→right.
    pub fn fill_grad(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, from: Color, to: Color, vertical: bool) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        unsafe {
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: d2c(from) },
                D2D1_GRADIENT_STOP { position: 1.0, color: d2c(to) },
            ];
            let Ok(coll) = self.rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else {
                return;
            };
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F { x, y },
                endPoint: D2D_POINT_2F { x: if vertical { x } else { x + w }, y: if vertical { y + h } else { y } },
            };
            let Ok(grad) = self.rt.CreateLinearGradientBrush(&props, None, &coll) else {
                return;
            };
            if radius <= 0.0 {
                let r = D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
                let _ = self.rt.FillRectangle(&r, &grad);
            } else {
                let rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h },
                    radiusX: radius.min(w / 2.0),
                    radiusY: radius.min(h / 2.0),
                };
                let _ = self.rt.FillRoundedRectangle(&rr, &grad);
            }
        }
    }

    // ── text ──────────────────────────────────────────────────────────────
    fn format(&self, size: f32, weight: i32) -> Option<IDWriteTextFormat> {
        let key = ((size * 10.0).round() as i32, weight);
        if let Some(f) = self.formats.borrow().get(&key) {
            return Some(f.clone());
        }
        unsafe {
            let fam = wide("Segoe UI");
            let f: IDWriteTextFormat = self
                .dwrite
                .CreateTextFormat(
                    windows::core::PCWSTR(fam.as_ptr()),
                    None,
                    DWRITE_FONT_WEIGHT(weight),
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    windows::core::w!("en-us"),
                )
                .ok()?;
            let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
            let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            self.formats.borrow_mut().insert(key, f.clone());
            Some(f)
        }
    }

    fn layout(&self, text: &str, size: f32, weight: i32, max_w: f32) -> Option<IDWriteTextLayout> {
        if text.is_empty() {
            return None;
        }
        let fmt = self.format(size, weight)?;
        let u: Vec<u16> = text.encode_utf16().collect();
        unsafe { self.dwrite.CreateTextLayout(&u, &fmt, max_w.max(1.0), 4096.0).ok() }
    }

    fn metrics(l: &IDWriteTextLayout) -> DWRITE_TEXT_METRICS {
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe {
            let _ = l.GetMetrics(&mut m);
        }
        m
    }

    pub fn text_w(&self, text: &str, size: f32, weight: i32) -> f32 {
        let Some(l) = self.layout(text, size, weight, 100000.0) else { return 0.0 };
        Self::metrics(&l).widthIncludingTrailingWhitespace
    }

    fn draw_layout(&mut self, x: f32, y: f32, l: &IDWriteTextLayout, c: Color) {
        self.set(c);
        unsafe {
            let _ = self.rt.DrawTextLayout(D2D_POINT_2F { x, y }, l, self.brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
        }
    }

    /// Single line of text; `x` is the left edge / centre / right edge per `align`,
    /// `cy` the vertical centre of the line box.
    pub fn text(&mut self, x: f32, cy: f32, text: &str, size: f32, weight: i32, c: Color, align: Align) {
        if c.a == 0 {
            return;
        }
        let Some(l) = self.layout(text, size, weight, 100000.0) else { return };
        let m = Self::metrics(&l);
        let lx = match align {
            Align::Left => x,
            Align::Center => x - m.widthIncludingTrailingWhitespace / 2.0,
            Align::Right => x - m.widthIncludingTrailingWhitespace,
        };
        self.draw_layout(lx, cy - m.height / 2.0, &l, c);
    }

    /// White text with the soft dark glow + drop shadow used for
    /// the filename and the hamburger icon.
    pub fn glow_text(&mut self, x: f32, cy: f32, text: &str, size: f32, weight: i32, c: Color, t: f32) {
        let Some(l) = self.layout(text, size, weight, 100000.0) else { return };
        let m = Self::metrics(&l);
        let y = cy - m.height / 2.0;
        for (r, a) in [(2.0f32, 26.0f32), (1.0, 64.0)] {
            for k in 0..8 {
                let ang = k as f32 * std::f32::consts::FRAC_PI_4;
                self.draw_layout(x + ang.cos() * r, y + ang.sin() * r, &l, Color::black((a * t) as u8));
            }
        }
        self.draw_layout(x + 1.0, y + 1.0, &l, Color::black((110.0 * t) as u8));
        self.draw_layout(x, y, &l, c.mul(t));
    }

    /// `text` cut to `max_w` with an ellipsis.
    pub fn elide(&self, text: &str, size: f32, weight: i32, max_w: f32) -> String {
        if self.text_w(text, size, weight) <= max_w {
            return text.to_owned();
        }
        let chars: Vec<char> = text.chars().collect();
        let (mut lo, mut hi) = (0usize, chars.len());
        while lo < hi {
            let mid = (lo + hi + 1) / 2;
            let mut s: String = chars[..mid].iter().collect();
            s.push('\u{2026}');
            if self.text_w(&s, size, weight) <= max_w {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let mut s: String = chars[..lo].iter().collect();
        s.push('\u{2026}');
        s
    }

    pub fn text_elided(&mut self, x: f32, cy: f32, max_w: f32, text: &str, size: f32, weight: i32, c: Color) {
        let s = self.elide(text, size, weight, max_w);
        self.text(x, cy, &s, size, weight, c, Align::Left);
    }

    /// Draw a premultiplied BGRA thumbnail cover-fitted into the rect.
    /// The D2D bitmap is cached by `key` (bounded; a full cache is
    /// dropped and visible thumbs are recreated from the pixel cache).
    pub fn draw_thumb(&mut self, key: u64, pixels: &[u8], pw: u32, ph: u32, x: f32, y: f32, w: f32, h: f32) {
        if pw == 0 || ph == 0 || w <= 0.0 || h <= 0.0 || pixels.len() < (pw * ph * 4) as usize {
            return;
        }
        let bmp = {
            let mut cache = self.thumbs.borrow_mut();
            if let Some(b) = cache.get(&key) {
                b.clone()
            } else {
                if cache.len() >= 96 {
                    cache.clear();
                }
                let props = D2D1_BITMAP_PROPERTIES {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                };
                let created = unsafe {
                    self.rt.CreateBitmap(
                        D2D_SIZE_U { width: pw, height: ph },
                        Some(pixels.as_ptr() as *const std::ffi::c_void),
                        pw * 4,
                        &props,
                    )
                };
                match created {
                    Ok(b) => {
                        cache.insert(key, b.clone());
                        b
                    }
                    Err(_) => return,
                }
            }
        };
        // Cover-fit: crop the source to the destination aspect.
        let (pwf, phf) = (pw as f32, ph as f32);
        let scale = (w / pwf).max(h / phf);
        let (sw, sh) = (w / scale, h / scale);
        let src = D2D_RECT_F {
            left: (pwf - sw) / 2.0,
            top: (phf - sh) / 2.0,
            right: (pwf + sw) / 2.0,
            bottom: (phf + sh) / 2.0,
        };
        let dst = D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
        unsafe {
            self.rt.DrawBitmap(&bmp, Some(&dst), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, Some(&src));
        }
    }
}

// ── DIB-backed layered strip ──────────────────────────────────────────────────

struct Strip {
    hwnd: HWND,
    dc: HDC,
    bmp: *mut std::ffi::c_void,
    old: *mut std::ffi::c_void,
    w_px: i32,
    h_px: i32,
    scale: f32,
}

impl Strip {
    fn new(hwnd: HWND) -> Result<Strip, String> {
        let dc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
        if dc.is_null() {
            return Err("CreateCompatibleDC failed".into());
        }
        Ok(Strip {
            hwnd,
            dc,
            bmp: std::ptr::null_mut(),
            old: std::ptr::null_mut(),
            w_px: 0,
            h_px: 0,
            scale: 1.0,
        })
    }

    fn resize(&mut self, w_px: i32, h_px: i32, scale: f32) {
        if self.w_px == w_px && self.h_px == h_px && (self.scale - scale).abs() < 1e-4 && !self.bmp.is_null() {
            return;
        }
        unsafe {
            if !self.bmp.is_null() {
                SelectObject(self.dc, self.old);
                DeleteObject(self.bmp);
                self.bmp = std::ptr::null_mut();
            }
            let bmi = BitmapInfo {
                bmi_header: BitmapInfoHeader {
                    bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                    bi_width: w_px,
                    bi_height: -h_px, // top-down
                    bi_planes: 1,
                    bi_bit_count: 32,
                    bi_compression: 0, // BI_RGB
                    bi_size_image: 0,
                    bi_x_pels_per_meter: 0,
                    bi_y_pels_per_meter: 0,
                    bi_clr_used: 0,
                    bi_clr_important: 0,
                },
                bmi_colors: [0],
            };
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let bmp = CreateDIBSection(self.dc, &bmi, 0, &mut bits, std::ptr::null_mut(), 0);
            if !bmp.is_null() {
                self.old = SelectObject(self.dc, bmp);
                self.bmp = bmp;
            }
            self.w_px = w_px;
            self.h_px = h_px;
            self.scale = scale;
        }
    }

    fn destroy(&mut self) {
        unsafe {
            if !self.bmp.is_null() {
                SelectObject(self.dc, self.old);
                DeleteObject(self.bmp);
                self.bmp = std::ptr::null_mut();
            }
            if !self.dc.is_null() {
                DeleteDC(self.dc);
                self.dc = std::ptr::null_mut();
            }
        }
    }
}

// ── Overlay ───────────────────────────────────────────────────────────────────

pub struct Overlay {
    pub top_hwnd: HWND,
    pub bottom_hwnd: HWND,
    pub popup_hwnd: HWND,
    /// Second popup surface for the playlist context menu, so the menu
    /// floats over the playlist panel instead of replacing it.
    pub popup2_hwnd: HWND,
    pub scale: f32,
    top: Strip,
    bottom: Strip,
    popup: Strip,
    popup2: Strip,
    rt: ID2D1DCRenderTarget,
    factory: ID2D1Factory,
    dwrite: IDWriteFactory,
    brush: ID2D1SolidColorBrush,
    round: ID2D1StrokeStyle,
    formats: RefCell<HashMap<(i32, i32), IDWriteTextFormat>>,
    thumbs: RefCell<HashMap<u64, ID2D1Bitmap>>,
}

impl Overlay {
    pub fn new(top_hwnd: HWND, bottom_hwnd: HWND, popup_hwnd: HWND, popup2_hwnd: HWND) -> Result<Overlay, String> {
        unsafe {
            let factory: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).map_err(|e| format!("D2D1CreateFactory: {e}"))?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let rt: ID2D1DCRenderTarget =
                factory.CreateDCRenderTarget(&props).map_err(|e| format!("CreateDCRenderTarget: {e}"))?;
            let dwrite: IDWriteFactory =
                DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).map_err(|e| format!("DWriteCreateFactory: {e}"))?;
            let brush = rt
                .CreateSolidColorBrush(&d2c(Color::WHITE), None)
                .map_err(|e| format!("CreateSolidColorBrush: {e}"))?;
            let sp = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 10.0,
                dashStyle: D2D1_DASH_STYLE_SOLID,
                dashOffset: 0.0,
            };
            let round = factory
                .CreateStrokeStyle(&sp, None)
                .map_err(|e| format!("CreateStrokeStyle: {e}"))?;
            Ok(Overlay {
                top_hwnd,
                bottom_hwnd,
                popup_hwnd,
                popup2_hwnd,
                scale: 1.0,
                top: Strip::new(top_hwnd)?,
                bottom: Strip::new(bottom_hwnd)?,
                popup: Strip::new(popup_hwnd)?,
                popup2: Strip::new(popup2_hwnd)?,
                rt,
                factory,
                dwrite,
                brush,
                round,
                formats: RefCell::new(HashMap::new()),
                thumbs: RefCell::new(HashMap::new()),
            })
        }
    }

    fn gfx(&self) -> Gfx<'_> {
        Gfx {
            rt: &self.rt,
            factory: &self.factory,
            brush: &self.brush,
            round: &self.round,
            dwrite: &self.dwrite,
            formats: &self.formats,
            thumbs: &self.thumbs,
            color: Color::WHITE,
        }
    }

    /// Bind the render target to a strip's DC, begin drawing, set the logical
    /// transform and clear to transparent.
    fn begin(&self, strip: &Strip) -> bool {
        unsafe {
            let rect = WRECT { left: 0, top: 0, right: strip.w_px, bottom: strip.h_px };
            if self.rt.BindDC(GdiHDC(strip.dc as isize), &rect).is_err() {
                return false;
            }
            self.rt.BeginDraw();
            self.rt.SetTransform(&Matrix3x2 {
                M11: strip.scale,
                M12: 0.0,
                M21: 0.0,
                M22: strip.scale,
                M31: 0.0,
                M32: 0.0,
            });
            self.rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            self.rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            true
        }
    }

    fn end(&self) {
        unsafe {
            let _ = self.rt.EndDraw(None, None);
        }
    }

    fn present(&self, strip: &Strip, x: i32, y: i32) {
        unsafe {
            let dst = Point { x, y };
            let size = Point { x: strip.w_px, y: strip.h_px };
            let src = Point { x: 0, y: 0 };
            let blend = BlendFunction {
                blend_op: AC_SRC_OVER,
                blend_flags: 0,
                source_constant_alpha: 255,
                alpha_format: AC_SRC_ALPHA,
            };
            UpdateLayeredWindow(
                strip.hwnd,
                std::ptr::null_mut(),
                &dst,
                &size,
                strip.dc,
                &src,
                0,
                &blend,
                ULW_ALPHA,
            );
        }
    }

    /// Paint the top strip (full client width, `h_log` logical px tall) and
    /// present it at screen position (x, y).
    pub fn paint_top(&mut self, x: i32, y: i32, w_px: i32, h_log: f32, scale: f32, f: impl FnOnce(&mut Gfx, f32, f32)) {
        let w_px = w_px.max(1);
        let h_px = ((h_log * scale).round() as i32).max(1);
        self.top.resize(w_px, h_px, scale);
        let (wl, hl) = (w_px as f32 / scale, h_px as f32 / scale);
        if self.begin(&self.top) {
            {
                let mut g = self.gfx();
                f(&mut g, wl, hl);
            }
            self.end();
        }
        self.present(&self.top, x, y);
    }

    /// Paint the bottom strip at screen position (x, y).
    pub fn paint_bottom(&mut self, x: i32, y: i32, w_px: i32, h_log: f32, scale: f32, f: impl FnOnce(&mut Gfx, f32, f32)) {
        let w_px = w_px.max(1);
        let h_px = ((h_log * scale).round() as i32).max(1);
        self.bottom.resize(w_px, h_px, scale);
        let (wl, hl) = (w_px as f32 / scale, h_px as f32 / scale);
        if self.begin(&self.bottom) {
            {
                let mut g = self.gfx();
                f(&mut g, wl, hl);
            }
            self.end();
        }
        self.present(&self.bottom, x, y);
    }

    /// Paint the popup window (`w_log` × `h_log` logical) at screen (x, y).
    pub fn paint_popup(&mut self, x: i32, y: i32, w_log: f32, h_log: f32, scale: f32, f: impl FnOnce(&mut Gfx, f32, f32)) {
        // Split the borrow so the helper can take `&self` for the
        // shared render target while the strip is resized/presented.
        let Self { top: _, bottom: _, popup, popup2: _, rt, factory, dwrite, brush, round, formats, thumbs, .. } = self;
        paint_popup_into(popup, rt, factory, dwrite, brush, round, formats, thumbs, x, y, w_log, h_log, scale, f);
    }

    /// Paint the second popup surface (playlist context menu overlay).
    pub fn paint_popup2(&mut self, x: i32, y: i32, w_log: f32, h_log: f32, scale: f32, f: impl FnOnce(&mut Gfx, f32, f32)) {
        let Self { top: _, bottom: _, popup: _, popup2, rt, factory, dwrite, brush, round, formats, thumbs, .. } = self;
        paint_popup_into(popup2, rt, factory, dwrite, brush, round, formats, thumbs, x, y, w_log, h_log, scale, f);
    }

    /// Paint straight onto a window DC (used for the opaque idle screen).
    pub fn paint_dc(&self, hdc: HDC, w_px: i32, h_px: i32, scale: f32, f: impl FnOnce(&mut Gfx, f32, f32)) {
        if w_px <= 0 || h_px <= 0 {
            return;
        }
        unsafe {
            let rect = WRECT { left: 0, top: 0, right: w_px, bottom: h_px };
            if self.rt.BindDC(GdiHDC(hdc as isize), &rect).is_err() {
                return;
            }
            self.rt.BeginDraw();
            self.rt.SetTransform(&Matrix3x2 {
                M11: scale,
                M12: 0.0,
                M21: 0.0,
                M22: scale,
                M31: 0.0,
                M32: 0.0,
            });
            self.rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            self.rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            {
                let mut g = self.gfx();
                f(&mut g, w_px as f32 / scale, h_px as f32 / scale);
            }
            let _ = self.rt.EndDraw(None, None);
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.top.destroy();
        self.bottom.destroy();
        self.popup.destroy();
        self.popup2.destroy();
    }
}

/// Shared popup paint for both popup surfaces. Takes the render-target
/// parts by reference instead of `&Overlay` so the strip can be borrowed
/// mutably at the same time.
#[allow(clippy::too_many_arguments)]
fn paint_popup_into(
    strip: &mut Strip,
    rt: &ID2D1DCRenderTarget,
    factory: &ID2D1Factory,
    dwrite: &IDWriteFactory,
    brush: &ID2D1SolidColorBrush,
    round: &ID2D1StrokeStyle,
    formats: &RefCell<HashMap<(i32, i32), IDWriteTextFormat>>,
    thumbs: &RefCell<HashMap<u64, ID2D1Bitmap>>,
    x: i32,
    y: i32,
    w_log: f32,
    h_log: f32,
    scale: f32,
    f: impl FnOnce(&mut Gfx, f32, f32),
) {
    let w_px = ((w_log * scale).round() as i32).max(1);
    let h_px = ((h_log * scale).round() as i32).max(1);
    strip.resize(w_px, h_px, scale);
    let (wl, hl) = (w_px as f32 / scale, h_px as f32 / scale);
    let rect = WRECT { left: 0, top: 0, right: strip.w_px, bottom: strip.h_px };
    if unsafe { rt.BindDC(GdiHDC(strip.dc as isize), &rect) }.is_err() {
        return;
    }
    unsafe { rt.BeginDraw() };
    unsafe {
        rt.SetTransform(&Matrix3x2 { M11: scale, M12: 0.0, M21: 0.0, M22: scale, M31: 0.0, M32: 0.0 });
        rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
    }
    {
        let mut g = Gfx { rt, factory, brush, round, dwrite, formats, thumbs, color: Color::WHITE };
        f(&mut g, wl, hl);
    }
    let _ = unsafe { rt.EndDraw(None, None) };
    unsafe {
        let dst = Point { x, y };
        let size = Point { x: strip.w_px, y: strip.h_px };
        let src = Point { x: 0, y: 0 };
        let blend = BlendFunction {
            blend_op: AC_SRC_OVER,
            blend_flags: 0,
            source_constant_alpha: 255,
            alpha_format: AC_SRC_ALPHA,
        };
        UpdateLayeredWindow(
            strip.hwnd,
            std::ptr::null_mut(),
            &dst,
            &size,
            strip.dc,
            &src,
            0,
            &blend,
            ULW_ALPHA,
        );
    }
}
