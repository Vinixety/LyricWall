//! Draws shapes and text into a picture in memory, with Windows' own Direct2D and
//! DirectWrite. Both are only loaded when the first window opens.

use crate::panel::Rect;
use crate::raster::{Path, Seg};
use crate::scene::Rgba;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use windows::core::{s, w, Interface, Result, GUID, HRESULT, HSTRING, PCSTR, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Align {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Weight {
    Normal,
    Strong,
}

pub struct Pen {
    rt: ID2D1DCRenderTarget,
    d2: ID2D1Factory,
    dw: IDWriteFactory,
    family: HSTRING,
    round: ID2D1StrokeStyle,
    brush: ID2D1SolidColorBrush,
    formats: RefCell<HashMap<(u32, Weight, Align), IDWriteTextFormat>>,
    dc: HDC,
    bmp: HBITMAP,
    before: HGDIOBJ,
    bits: *mut u8,
    pub size: [i32; 2],
    pub scale: f32,
}

/// A picture that can be drawn, and its size.
pub struct Picture(ID2D1Bitmap, [f32; 2]);

fn colour(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c[0], g: c[1], b: c[2], a: c[3] }
}

fn rect(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F { left: r[0], top: r[1], right: r[2], bottom: r[3] }
}

fn rounded(r: Rect, k: f32) -> D2D1_ROUNDED_RECT {
    let k = k.min((r[2] - r[0]) * 0.5).min((r[3] - r[1]) * 0.5).max(0.0);
    D2D1_ROUNDED_RECT { rect: rect(r), radiusX: k, radiusY: k }
}

fn v2(p: [f32; 2]) -> Vector2 {
    Vector2 { x: p[0], y: p[1] }
}

const FORMAT: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };

/// A function of a system file that is only loaded now.
unsafe fn from_system(file: PCWSTR, name: PCSTR) -> Result<unsafe extern "system" fn() -> isize> {
    let m = LoadLibraryExW(file, None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
    GetProcAddress(m, name).ok_or_else(windows::core::Error::from_thread)
}

unsafe fn factories() -> Result<(ID2D1Factory, IDWriteFactory)> {
    type MakeD2 = unsafe extern "system" fn(D2D1_FACTORY_TYPE, *const GUID, *const c_void, *mut *mut c_void) -> HRESULT;
    type MakeDw = unsafe extern "system" fn(DWRITE_FACTORY_TYPE, *const GUID, *mut *mut c_void) -> HRESULT;
    let d2: MakeD2 = std::mem::transmute(from_system(w!("d2d1.dll"), s!("D2D1CreateFactory"))?);
    let dw: MakeDw = std::mem::transmute(from_system(w!("dwrite.dll"), s!("DWriteCreateFactory"))?);
    let (mut a, mut b) = (std::ptr::null_mut(), std::ptr::null_mut());
    d2(D2D1_FACTORY_TYPE_SINGLE_THREADED, &ID2D1Factory::IID, std::ptr::null(), &mut a).ok()?;
    let a = ID2D1Factory::from_raw(a);
    dw(DWRITE_FACTORY_TYPE_SHARED, &IDWriteFactory::IID, &mut b).ok()?;
    Ok((a, IDWriteFactory::from_raw(b)))
}

impl Pen {
    /// A picture of `size` pixels in which everything is `scale` times as large as given.
    pub fn new(size: [i32; 2], scale: f32) -> Result<Pen> {
        unsafe {
            let (d2, dw) = factories()?;
            let props = D2D1_RENDER_TARGET_PROPERTIES { r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE, pixelFormat: FORMAT, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
            // Hardly any memory on the graphics card for a window that is rarely open.
            let rt = d2.CreateDCRenderTarget(&props).or_else(|_| d2.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES { r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT, ..props }))?;
            let cap = D2D1_CAP_STYLE_ROUND;
            let round = d2.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { startCap: cap, endCap: cap, dashCap: cap, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 10.0, ..Default::default() }, None)?;
            // Windows 11 has a finer version of its usual letters.
            let mut fonts = None;
            dw.GetSystemFontCollection(&mut fonts, false)?;
            let has = |name: &HSTRING| {
                let (mut i, mut yes) = (0, Default::default());
                fonts.as_ref().is_some_and(|f| f.FindFamilyName(name, &mut i, &mut yes).is_ok() && yes.as_bool())
            };
            let family = ["Segoe UI Variable Text", "Segoe UI", "Arial"].map(HSTRING::from).into_iter().find(|f| has(f)).unwrap_or_else(|| "Segoe UI".into());

            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: size[0], biHeight: -size[1], biPlanes: 1, biBitCount: 32, ..Default::default() },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            let before = SelectObject(dc, bmp.into());
            let bound = rt.BindDC(dc, &RECT { left: 0, top: 0, right: size[0], bottom: size[1] });
            let brush = bound.and_then(|_| rt.CreateSolidColorBrush(&colour([0.0; 4]), None));
            let brush = match brush {
                Ok(b) => b,
                Err(e) => {
                    SelectObject(dc, before);
                    let _ = DeleteDC(dc);
                    let _ = DeleteObject(bmp.into());
                    return Err(e);
                }
            };
            Ok(Pen { rt, d2, dw, family, round, brush, formats: RefCell::default(), dc, bmp, before, bits: bits as *mut u8, size, scale })
        }
    }

    /// Draws a new picture.
    pub fn draw(&self, f: impl FnOnce(&Pen)) -> Result<()> {
        unsafe {
            self.rt.BeginDraw();
            self.rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.rt.SetTransform(&Matrix3x2::scale(self.scale, self.scale));
            self.rt.Clear(Some(&colour([0.0; 4])));
            f(self);
            let r = self.rt.EndDraw(None, None);
            let _ = GdiFlush();
            r
        }
    }

    /// Copies the picture to a window, with how see-through it is.
    pub fn show(&self, to: HDC) {
        unsafe {
            let _ = BitBlt(to, 0, 0, self.size[0], self.size[1], Some(self.dc), 0, 0, SRCCOPY);
        }
    }

    /// Blue, green, red, alpha; colours already multiplied by alpha.
    pub fn pixels(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.bits, (self.size[0] * self.size[1] * 4) as usize) }
    }

    fn ink(&self, c: Rgba) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&colour(c)) };
        &self.brush
    }

    pub fn fill(&self, r: Rect, round: f32, c: Rgba) {
        unsafe { self.rt.FillRoundedRectangle(&rounded(r, round), self.ink(c)) }
    }

    /// A line around the inside of `r`.
    pub fn frame(&self, r: Rect, round: f32, thick: f32, c: Rgba) {
        let h = thick * 0.5;
        unsafe { self.rt.DrawRoundedRectangle(&rounded([r[0] + h, r[1] + h, r[2] - h, r[3] - h], round - h), self.ink(c), thick, None) }
    }

    pub fn disc(&self, at: [f32; 2], r: f32, c: Rgba) {
        unsafe { self.rt.FillEllipse(&D2D1_ELLIPSE { point: v2(at), radiusX: r, radiusY: r }, self.ink(c)) }
    }

    pub fn ring(&self, at: [f32; 2], r: f32, thick: f32, c: Rgba) {
        unsafe { self.rt.DrawEllipse(&D2D1_ELLIPSE { point: v2(at), radiusX: r, radiusY: r }, self.ink(c), thick, None) }
    }

    pub fn line(&self, points: &[[f32; 2]], thick: f32, c: Rgba) {
        for p in points.windows(2) {
            unsafe { self.rt.DrawLine(v2(p[0]), v2(p[1]), self.ink(c), thick, &self.round) }
        }
    }

    /// A shape made of outlines, `k` times as large, with its origin at `at`.
    pub fn shape(&self, path: &[Seg], at: [f32; 2], k: f32, c: Rgba) {
        let p = |q: [f32; 2]| v2([at[0] + q[0] * k, at[1] + q[1] * k]);
        let go = || -> Result<()> {
            unsafe {
                let g = self.d2.CreatePathGeometry()?;
                let s = g.Open()?;
                s.SetFillMode(D2D1_FILL_MODE_WINDING);
                let mut open = false;
                for seg in path {
                    match *seg {
                        Seg::Move(a) => {
                            if open {
                                s.EndFigure(D2D1_FIGURE_END_CLOSED);
                            }
                            s.BeginFigure(p(a), D2D1_FIGURE_BEGIN_FILLED);
                            open = true;
                        }
                        Seg::Line(a) => s.AddLine(p(a)),
                        Seg::Curve(a, b, c) => s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: p(a), point2: p(b), point3: p(c) }),
                    }
                }
                if open {
                    s.EndFigure(D2D1_FIGURE_END_CLOSED);
                }
                s.Close()?;
                self.rt.FillGeometry(&g, self.ink(c), None);
                Ok(())
            }
        };
        let _ = go();
    }

    /// A filled shape with straight sides.
    pub fn sharp(&self, points: &[[f32; 2]], c: Rgba) {
        let path: Path = points.iter().enumerate().map(|(i, p)| if i == 0 { Seg::Move(*p) } else { Seg::Line(*p) }).collect();
        self.shape(&path, [0.0; 2], 1.0, c);
    }

    // ------------------------------------------------------------ colours that change

    fn stops(&self, from: Rgba, to: Rgba) -> Result<ID2D1GradientStopCollection> {
        let s = [D2D1_GRADIENT_STOP { position: 0.0, color: colour(from) }, D2D1_GRADIENT_STOP { position: 1.0, color: colour(to) }];
        unsafe { self.rt.CreateGradientStopCollection(&s, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) }
    }

    /// From one colour at `a` to another at `b`.
    pub fn fade(&self, r: Rect, round: f32, a: [f32; 2], b: [f32; 2], from: Rgba, to: Rgba) {
        let go = || -> Result<()> {
            unsafe {
                let b = self.rt.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v2(a), endPoint: v2(b) }, None, &self.stops(from, to)?)?;
                self.rt.FillRoundedRectangle(&rounded(r, round), &b);
                Ok(())
            }
        };
        let _ = go();
    }

    // ------------------------------------------------------------ pictures

    pub fn picture(&self, px: &[u8], w: usize, h: usize) -> Option<Picture> {
        if w == 0 || px.len() != w * h * 4 {
            return None;
        }
        unsafe {
            let p = D2D1_BITMAP_PROPERTIES { pixelFormat: FORMAT, dpiX: 96.0, dpiY: 96.0 };
            let b = self.rt.CreateBitmap(D2D_SIZE_U { width: w as u32, height: h as u32 }, Some(px.as_ptr() as *const c_void), w as u32 * 4, &p).ok()?;
            Some(Picture(b, [w as f32, h as f32]))
        }
    }

    /// Fills `r` with the picture; what does not fit in is cut off.
    pub fn paste(&self, p: &Picture, r: Rect, round: f32, alpha: f32) {
        let (w, h) = (r[2] - r[0], r[3] - r[1]);
        let k = (w / p.1[0]).max(h / p.1[1]);
        let m = Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: r[0] + (w - p.1[0] * k) * 0.5, m32: r[1] + (h - p.1[1] * k) * 0.5 };
        let e = D2D1_EXTEND_MODE_CLAMP;
        let go = || -> Result<()> {
            unsafe {
                let b = self.rt.CreateBitmapBrush(
                    &p.0,
                    Some(&D2D1_BITMAP_BRUSH_PROPERTIES { extendModeX: e, extendModeY: e, interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR }),
                    Some(&D2D1_BRUSH_PROPERTIES { opacity: alpha, transform: m }),
                )?;
                self.rt.FillRoundedRectangle(&rounded(r, round), &b);
                Ok(())
            }
        };
        let _ = go();
    }

    // ------------------------------------------------------------ text

    fn layout(&self, text: &str, wide: f32, high: f32, size: f32, weight: Weight, align: Align) -> Result<IDWriteTextLayout> {
        unsafe {
            let key = ((size * 100.0) as u32, weight, align);
            let known = self.formats.borrow().get(&key).cloned();
            let f = match known {
                Some(f) => f,
                None => {
                    let bold = if weight == Weight::Strong { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
                    let f = self.dw.CreateTextFormat(&self.family, None, bold, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!(""))?;
                    f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                    f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                    f.SetTextAlignment(match align {
                        Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                        Align::Middle => DWRITE_TEXT_ALIGNMENT_CENTER,
                        Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
                    })?;
                    // Text that is too long ends with three dots.
                    let dots = self.dw.CreateEllipsisTrimmingSign(&f)?;
                    f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots)?;
                    self.formats.borrow_mut().insert(key, f.clone());
                    f
                }
            };
            let t: Vec<u16> = text.encode_utf16().collect();
            self.dw.CreateTextLayout(&t, &f, wide.max(0.0), high.max(0.0))
        }
    }

    /// One line of text in the middle of the height of `r`.
    pub fn text(&self, text: &str, r: Rect, size: f32, weight: Weight, align: Align, c: Rgba) {
        if text.trim().is_empty() || c[3] <= 0.003 {
            return;
        }
        if let Ok(l) = self.layout(text, r[2] - r[0], r[3] - r[1], size, weight, align) {
            unsafe { self.rt.DrawTextLayout(v2([r[0], r[1]]), &l, self.ink(c), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) }
        }
    }

    pub fn wide(&self, text: &str, size: f32) -> f32 {
        let mut m = DWRITE_TEXT_METRICS::default();
        self.layout(text, 9000.0, 100.0, size, Weight::Normal, Align::Left)
            .and_then(|l| unsafe { l.GetMetrics(&mut m) })
            .map_or(text.chars().count() as f32 * size * 0.5, |_| m.widthIncludingTrailingWhitespace)
    }
}

impl Drop for Pen {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.before);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bmp.into());
        }
    }
}
