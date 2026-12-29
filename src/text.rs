//! Asks Windows for the outlines of letters and draws them with `raster`.

use crate::lyrics::is_cjk;
use crate::raster::{self, Canvas, Path, Seg, Shape};
use crate::scene::{splittable, Face, Glyph};
use std::collections::HashMap;
use std::ffi::c_void;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{POINT, SIZE};
use windows::Win32::Graphics::Gdi::*;

/// Private to this process; nothing gets installed.
static FONTS: [&[u8]; 5] = [
    include_bytes!("../assets/LyricWallSans.ttf"),
    include_bytes!("../assets/LyricWallSerif.ttf"),
    include_bytes!("../assets/PinyonScript-Latin.ttf"),
    include_bytes!("../assets/Pictures.ttf"),
    include_bytes!("../assets/LyricWallBook.ttf"),
];

type Font = (&'static str, i32);

/// Fonts that ship with Windows, tried in order when ours lack a letter.
const REST: [Font; 9] = [
    ("Segoe UI Black", 900),
    ("Yu Gothic UI", 700),
    ("Malgun Gothic", 700),
    ("Microsoft YaHei UI", 700),
    ("Microsoft JhengHei UI", 700),
    ("Nirmala UI", 700),
    ("Leelawadee UI", 700),
    ("Segoe UI", 700),
    ("Ebrima", 700),
];
const CHINESE: [Font; 2] = [("Microsoft YaHei UI", 700), ("Microsoft JhengHei UI", 700)];

fn first_choice(f: Face) -> &'static [Font] {
    match f {
        Face::Sans => &[("LyricWall Sans", 400)],
        Face::Serif => &[("LyricWall Serif", 400), ("Georgia", 700)],
        Face::Script => &[("Pinyon Script", 400), ("Segoe Script", 400)],
        Face::Picture => &[("LyricWall Pictures", 400)],
        Face::Book => &[("LyricWall Book", 400), ("Georgia", 400), ("Segoe UI", 400)],
    }
}

/// Outlines are read at this size and then scaled, which keeps them precise.
const UNITS: i32 = 2048;

pub struct Bitmap {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
    pub advance: f32,
    pub mid: f32,
    pub glyphs: Vec<Glyph>,
}

/// A text's outlines at font size 1, with the baseline at y = 0.
struct Outline {
    parts: Vec<(Path, f32)>,
    advance: f32,
}

pub struct Fonts {
    dc: HDC,
    mem: Vec<windows::Win32::Foundation::HANDLE>,
    chosen: HashMap<(Face, String), Font>,
}

struct Selected {
    dc: HDC,
    old: HGDIOBJ,
    font: HFONT,
}

impl Drop for Selected {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.font.into());
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

impl Fonts {
    pub fn new() -> Self {
        unsafe {
            let mem = FONTS
                .iter()
                .map(|f| {
                    let n = 0u32;
                    AddFontMemResourceEx(f.as_ptr() as *const c_void, f.len() as u32, None, &n)
                })
                .collect();
            let dc = CreateCompatibleDC(None);
            SetBkMode(dc, TRANSPARENT);
            SetTextAlign(dc, TA_BASELINE | TA_LEFT);
            Fonts { dc, mem, chosen: HashMap::new() }
        }
    }

    fn select(&self, font: Font) -> Selected {
        let mut lf = LOGFONTW {
            lfHeight: -UNITS,
            lfWeight: font.1,
            lfCharSet: DEFAULT_CHARSET,
            lfOutPrecision: OUT_TT_ONLY_PRECIS,
            ..Default::default()
        };
        for (d, s) in lf.lfFaceName.iter_mut().zip(font.0.encode_utf16().take(31)) {
            *d = s;
        }
        unsafe {
            let font = CreateFontIndirectW(&lf);
            Selected { dc: self.dc, old: SelectObject(self.dc, font.into()), font }
        }
    }

    fn has_all(&self, font: Font, text: &str) -> bool {
        let _s = self.select(font);
        unsafe {
            let mut name = [0u16; 64];
            let n = GetTextFaceW(self.dc, Some(&mut name)) as usize;
            let got = String::from_utf16_lossy(&name[..n.min(64)]);
            if got.trim_end_matches('\0') != font.0 {
                return false; // Windows substituted something else
            }
            let u: Vec<u16> = text.chars().filter(|c| (*c as u32) < 0x10000).collect::<String>().encode_utf16().collect();
            let mut idx = vec![0u16; u.len() + 1];
            let z: Vec<u16> = u.iter().copied().chain([0]).collect();
            GetGlyphIndicesW(self.dc, PCWSTR(z.as_ptr()), u.len() as i32, idx.as_mut_ptr(), GGI_MARK_NONEXISTING_GLYPHS);
            idx[..u.len()].iter().all(|&g| g != 0xffff)
        }
    }

    fn font(&mut self, text: &str, face: Face) -> Font {
        let key = (face, text.to_string());
        if let Some(f) = self.chosen.get(&key) {
            return *f;
        }
        // Without any kana it is more likely Chinese, so prefer Chinese shapes.
        let kana = text.chars().any(|c| (0x3040..=0x30ff).contains(&(c as u32)));
        let chinese: &[Font] = if text.chars().any(is_cjk) && !kana { &CHINESE } else { &[] };
        let f = [chinese, first_choice(face), &REST]
            .into_iter()
            .flatten()
            .find(|f| self.has_all(**f, text))
            .copied()
            .unwrap_or(("Segoe UI", 700));
        if self.chosen.len() > 3000 {
            self.chosen.clear();
        }
        self.chosen.insert(key, f);
        f
    }

    /// Text width at font size 1.
    pub fn measure(&mut self, text: &str, face: Face) -> f32 {
        let font = self.font(text, face);
        let _s = self.select(font);
        self.width(&wide(text))
    }

    fn width(&self, u: &[u16]) -> f32 {
        let mut s = SIZE::default();
        unsafe {
            let _ = GetTextExtentPoint32W(self.dc, u, &mut s);
        }
        s.cx as f32 / UNITS as f32
    }

    fn outline(&mut self, text: &str, face: Face, split: bool) -> Outline {
        let font = self.font(text, face);
        let _s = self.select(font);
        // Joined scripts must be shaped as a whole; everything else goes letter by letter.
        if !splittable(text) {
            let u = wide(text);
            return Outline { parts: vec![(self.shaped(&u), 0.0)], advance: self.width(&u) };
        }
        let mut x = 0.0;
        let mut parts: Vec<(Path, f32)> = Vec::new();
        for c in text.chars() {
            let u = wide(&c.to_string());
            let p = if u.len() == 1 { self.letter(u[0]) } else { self.shaped(&u) };
            if split || parts.is_empty() {
                parts.push((p, x));
            } else {
                let go = |a: [f32; 2]| [a[0] + x, a[1]];
                parts[0].0.extend(p.into_iter().map(|s| match s {
                    Seg::Move(a) => Seg::Move(go(a)),
                    Seg::Line(a) => Seg::Line(go(a)),
                    Seg::Curve(a, b, c) => Seg::Curve(go(a), go(b), go(c)),
                }));
            }
            x += self.width(&u);
        }
        Outline { parts, advance: x }
    }

    /// The curves of one letter exactly as the font defines them.
    fn letter(&self, c: u16) -> Path {
        let one = FIXED { fract: 0, value: 1 };
        let same = MAT2 { eM11: one, eM22: one, ..Default::default() };
        let mut m = GLYPHMETRICS::default();
        let kind = GET_GLYPH_OUTLINE_FORMAT(GGO_NATIVE.0 | GGO_UNHINTED.0);
        unsafe {
            let n = GetGlyphOutlineW(self.dc, c as u32, kind, &mut m, 0, None, &same);
            if n == u32::MAX {
                return self.shaped(&[c]);
            }
            let mut buf = vec![0u8; n as usize];
            if n > 0 && GetGlyphOutlineW(self.dc, c as u32, kind, &mut m, n, Some(buf.as_mut_ptr() as *mut c_void), &same) == u32::MAX {
                return Path::new();
            }
            raster::native(&buf, UNITS as f32)
        }
    }

    fn shaped(&self, text: &[u16]) -> Path {
        let mut out = Path::new();
        unsafe {
            if !BeginPath(self.dc).as_bool() {
                return out;
            }
            let _ = ExtTextOutW(self.dc, 0, 0, ETO_OPTIONS(0), None, PCWSTR(text.as_ptr()), text.len() as u32, None);
            let _ = EndPath(self.dc);
            let n = GetPath(self.dc, None, None, 0);
            if n <= 0 {
                let _ = AbortPath(self.dc);
                return out;
            }
            let mut pts = vec![POINT::default(); n as usize];
            let mut kind = vec![0u8; n as usize];
            GetPath(self.dc, Some(pts.as_mut_ptr()), Some(kind.as_mut_ptr()), n);
            let _ = AbortPath(self.dc);
            let at = |i: usize| pts.get(i).map(|p| [p.x as f32 / UNITS as f32, p.y as f32 / UNITS as f32]);
            let mut i = 0;
            while let Some(p) = at(i) {
                let k = PEN_POINT_TYPE_BITS & kind[i];
                if k == PT_MOVETO as u8 {
                    out.push(Seg::Move(p));
                } else if k == PT_BEZIERTO as u8 {
                    let (Some(b), Some(c)) = (at(i + 1), at(i + 2)) else { break };
                    out.push(Seg::Curve(p, b, c));
                    i += 2;
                } else {
                    out.push(Seg::Line(p));
                }
                i += 1;
            }
        }
        out
    }

    pub fn draw(&mut self, text: &str, face: Face, em: u32, split: bool) -> Option<Bitmap> {
        let o = self.outline(text, face, split);
        let em = em as f32;
        // Room around the ink for soft shadows and blurs.
        let pad = (em * 0.10).ceil() + 3.0;
        let ink: Vec<Option<[f32; 4]>> = o.parts.iter().map(|p| raster::bounds(&p.0)).collect();
        let top = ink.iter().flatten().fold(f32::MAX, |m, b| m.min(b[1])) * em;
        let bottom = ink.iter().flatten().fold(f32::MIN, |m, b| m.max(b[3])) * em;
        if top > bottom {
            return None;
        }
        let base = pad - top.floor();
        let h = (base + bottom + pad).ceil() as usize;
        // Letters sit side by side; blanks take no room.
        let mut cells = Vec::new();
        let mut w = 0usize;
        for (b, (_, x)) in ink.iter().zip(&o.parts) {
            let (left, cw) = match b {
                Some(b) => (pad - (b[0] * em).floor(), ((b[2] - b[0]) * em + 2.0 * pad + 1.0).ceil()),
                None => (0.0, 0.0),
            };
            cells.push((w as f32 + left, Glyph { tex_x: w as f32, tex_w: cw, x: x * em - left }));
            w += cw as usize;
        }
        if w == 0 || h == 0 || w > 16000 || h > 6000 {
            return None;
        }
        let mut c = Canvas::new(w, h);
        for ((path, _), (x, _)) in o.parts.iter().zip(&cells) {
            c.fill(path, em, *x, base);
        }
        Some(Bitmap {
            w,
            h,
            px: c.finish(),
            advance: o.advance * em,
            mid: base - em * 0.35,
            glyphs: cells.into_iter().map(|c| c.1).collect(),
        })
    }
}

/// A drawn shape, `size` pixels across.
pub fn draw_shape(s: Shape, size: u32) -> Bitmap {
    let size = size as f32;
    let pad = (size * 0.12).ceil() + 3.0;
    let n = (size + 2.0 * pad).ceil();
    let mut c = Canvas::new(n as usize, n as usize);
    c.fill(&raster::shape(s), size, n * 0.5, n * 0.5);
    Bitmap {
        w: n as usize,
        h: n as usize,
        px: c.finish(),
        advance: size,
        mid: n * 0.5,
        glyphs: vec![Glyph { tex_x: 0.0, tex_w: n, x: -pad }],
    }
}

const PEN_POINT_TYPE_BITS: u8 = 0x06;

impl Drop for Fonts {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            for m in &self.mem {
                let _ = RemoveFontMemResourceEx(*m);
            }
        }
    }
}
