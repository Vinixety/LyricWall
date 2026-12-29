//! Reads our own fonts directly. The letters and little pictures that come with the
//! program then look the same on every computer, whatever Windows makes of a font.

use crate::raster::{Path, Seg};
use std::collections::HashMap;

pub struct Ttf {
    data: &'static [u8],
    glyf: usize,
    /// Where every glyph begins and ends inside `glyf`.
    loca: Vec<usize>,
    /// Widths at font size 1.
    wide: Vec<f32>,
    unit: f32,
    chars: HashMap<char, u16>,
}

fn u16_at(d: &[u8], i: usize) -> Option<usize> {
    Some(u16::from_be_bytes([*d.get(i)?, *d.get(i + 1)?]) as usize)
}
fn i16_at(d: &[u8], i: usize) -> Option<f32> {
    Some(u16_at(d, i)? as u16 as i16 as f32)
}
fn u32_at(d: &[u8], i: usize) -> Option<usize> {
    Some(u16_at(d, i)? << 16 | u16_at(d, i + 2)?)
}

impl Ttf {
    pub fn new(data: &'static [u8]) -> Option<Ttf> {
        let table = |tag: &[u8; 4]| {
            (0..u16_at(data, 4)?).map(|i| 12 + i * 16).find(|&e| data.get(e..e + 4) == Some(tag)).and_then(|e| u32_at(data, e + 8))
        };
        let (head, maxp, hhea, hmtx, glyf) = (table(b"head")?, table(b"maxp")?, table(b"hhea")?, table(b"hmtx")?, table(b"glyf")?);
        let unit = u16_at(data, head + 18)? as f32;
        let long = u16_at(data, head + 50)? != 0;
        let count = u16_at(data, maxp + 4)?;
        let at = table(b"loca")?;
        let loca = (0..=count).map(|i| if long { u32_at(data, at + i * 4) } else { Some(u16_at(data, at + i * 2)? * 2) }).collect::<Option<_>>()?;
        let given = u16_at(data, hhea + 34)?.max(1);
        let wide = (0..count).map(|i| Some(u16_at(data, hmtx + i.min(given - 1) * 4)? as f32 / unit)).collect::<Option<_>>()?;
        Some(Ttf { data, glyf, loca, wide, unit, chars: Self::cmap(data, table(b"cmap")?)? })
    }

    /// Which glyph belongs to which character (table format 4).
    fn cmap(d: &[u8], at: usize) -> Option<HashMap<char, u16>> {
        let sub = (0..u16_at(d, at + 2)?).filter_map(|i| Some(at + u32_at(d, at + 4 + i * 8 + 4)?)).find(|&s| u16_at(d, s) == Some(4))?;
        let two = u16_at(d, sub + 6)?;
        let mut out = HashMap::new();
        for s in (0..two).step_by(2) {
            let (end, start) = (u16_at(d, sub + 14 + s)?, u16_at(d, sub + 16 + two + s)?);
            let (delta, slot) = (u16_at(d, sub + 16 + 2 * two + s)?, sub + 16 + 3 * two + s);
            let range = u16_at(d, slot)?;
            for c in start..=end.min(0xfffe) {
                let g = match range {
                    0 => c + delta,
                    _ => match u16_at(d, slot + range + (c - start) * 2)? {
                        0 => 0,
                        g => g + delta,
                    },
                } & 0xffff;
                if let (Some(c), true) = (char::from_u32(c as u32), g > 0) {
                    out.insert(c, g as u16);
                }
            }
        }
        Some(out)
    }

    pub fn has(&self, c: char) -> bool {
        self.chars.contains_key(&c)
    }

    /// How far the next letter is from this one at font size 1.
    pub fn width(&self, c: char) -> f32 {
        self.chars.get(&c).and_then(|g| self.wide.get(*g as usize)).copied().unwrap_or(0.0)
    }

    /// The outline at font size 1, with the baseline at y = 0 and y pointing down.
    pub fn letter(&self, c: char) -> Path {
        let mut out = Path::new();
        if let Some(g) = self.chars.get(&c) {
            let k = 1.0 / self.unit;
            self.glyph(*g as usize, [k, 0.0, 0.0, -k, 0.0, 0.0], 0, &mut out);
        }
        out
    }

    /// `m` turns font units into the final position.
    fn glyph(&self, g: usize, m: [f32; 6], deep: u32, out: &mut Path) -> Option<()> {
        let (from, to) = (*self.loca.get(g)?, *self.loca.get(g + 1)?);
        if to <= from || deep > 4 {
            return None;
        }
        let d = self.data.get(self.glyf + from..self.glyf + to)?;
        let n = i16_at(d, 0)?;
        if n < 0.0 {
            return self.parts(d, m, deep, out);
        }
        let n = n as usize;
        let ends: Vec<usize> = (0..n).map(|i| u16_at(d, 10 + i * 2)).collect::<Option<_>>()?;
        let count = ends.last()? + 1;
        let mut i = 12 + n * 2 + u16_at(d, 10 + n * 2)?;
        let mut flags = Vec::with_capacity(count);
        while flags.len() < count {
            let f = *d.get(i)?;
            i += 1;
            flags.push(f);
            if f & 8 != 0 {
                flags.extend(std::iter::repeat_n(f, *d.get(i)? as usize));
                i += 1;
            }
        }
        // Differences to the point before, first all x and then all y.
        let mut read = |short: u8, same: u8| -> Option<Vec<f32>> {
            let mut v = 0.0;
            flags[..count]
                .iter()
                .map(|f| {
                    if f & short != 0 {
                        v += *d.get(i)? as f32 * if f & same != 0 { 1.0 } else { -1.0 };
                        i += 1;
                    } else if f & same == 0 {
                        v += i16_at(d, i)?;
                        i += 2;
                    }
                    Some(v)
                })
                .collect()
        };
        let (xs, ys) = (read(2, 16)?, read(4, 32)?);
        let at = |k: usize| [xs[k] * m[0] + ys[k] * m[2] + m[4], xs[k] * m[1] + ys[k] * m[3] + m[5]];
        let mut first = 0;
        for end in ends {
            if end < first {
                continue;
            }
            let pts: Vec<([f32; 2], bool)> = (first..=end).map(|k| (at(k), flags[k] & 1 != 0)).collect();
            first = end + 1;
            outline(&pts, out);
        }
        Some(())
    }

    /// A glyph made of other glyphs, such as a letter and its accent.
    fn parts(&self, d: &[u8], m: [f32; 6], deep: u32, out: &mut Path) -> Option<()> {
        let mut i = 10;
        loop {
            let (f, g) = (u16_at(d, i)?, u16_at(d, i + 2)?);
            i += 4;
            let (dx, dy) = if f & 1 != 0 { (i16_at(d, i)?, i16_at(d, i + 2)?) } else { (*d.get(i)? as i8 as f32, *d.get(i + 1)? as i8 as f32) };
            i += if f & 1 != 0 { 4 } else { 2 };
            let (dx, dy) = if f & 2 != 0 { (dx, dy) } else { (0.0, 0.0) };
            let mut k = || {
                i += 2;
                Some(i16_at(d, i - 2)? / 16384.0)
            };
            let [a, b, c, e] = if f & 8 != 0 {
                let s = k()?;
                [s, 0.0, 0.0, s]
            } else if f & 0x40 != 0 {
                [k()?, 0.0, 0.0, k()?]
            } else if f & 0x80 != 0 {
                [k()?, k()?, k()?, k()?]
            } else {
                [1.0, 0.0, 0.0, 1.0]
            };
            let new = [
                a * m[0] + b * m[2], a * m[1] + b * m[3],
                c * m[0] + e * m[2], c * m[1] + e * m[3],
                dx * m[0] + dy * m[2] + m[4], dx * m[1] + dy * m[3] + m[5],
            ];
            self.glyph(g, new, deep + 1, out);
            if f & 0x20 == 0 {
                return Some(());
            }
        }
    }
}

/// One closed line. Points that are not on it pull the curve towards them.
fn outline(p: &[([f32; 2], bool)], out: &mut Path) {
    let half = |a: [f32; 2], b: [f32; 2]| [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
    let n = p.len();
    if n < 2 {
        return;
    }
    // Begin at a point on the line, or between two that are not.
    let (skip, start) = match p.iter().position(|p| p.1) {
        Some(i) => (i + 1, p[i].0),
        None => (0, half(p[n - 1].0, p[0].0)),
    };
    out.push(Seg::Move(start));
    let mut cur = start;
    let mut pull: Option<[f32; 2]> = None;
    let bend = |cur: &mut [f32; 2], q: [f32; 2], to: [f32; 2], out: &mut Path| {
        let third = |a: [f32; 2]| [a[0] + (q[0] - a[0]) * 2.0 / 3.0, a[1] + (q[1] - a[1]) * 2.0 / 3.0];
        out.push(Seg::Curve(third(*cur), third(to), to));
        *cur = to;
    };
    for k in 0..n {
        let (q, on) = p[(skip + k) % n];
        match (pull.take(), on) {
            (Some(a), true) => bend(&mut cur, a, q, out),
            (Some(a), false) => {
                bend(&mut cur, a, half(a, q), out);
                pull = Some(q);
            }
            (None, true) => {
                out.push(Seg::Line(q));
                cur = q;
            }
            (None, false) => pull = Some(q),
        }
    }
    if let Some(a) = pull {
        bend(&mut cur, a, start, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::{bounds, Canvas};

    fn ink(f: &Ttf, c: char) -> f32 {
        let mut a = Canvas::new(300, 300);
        a.fill(&f.letter(c), 200.0, 30.0, 220.0);
        a.finish().iter().map(|v| *v as f32 / 255.0).sum::<f32>() / 40_000.0
    }

    #[test]
    fn letters_have_the_right_shape() {
        let f = Ttf::new(include_bytes!("../assets/LyricWallSans.ttf")).unwrap();
        for c in ('a'..='z').chain('A'..='Z').chain("éüñŁ0123456789!?&'’".chars()) {
            let b = bounds(&f.letter(c)).unwrap_or_else(|| panic!("{c} is missing"));
            assert!(b[0] > -0.2 && b[2] < 1.4 && b[1] > -1.2 && b[3] < 0.4, "{c}: {b:?}");
            assert!((0.05..1.3).contains(&f.width(c)), "{c}");
            assert!((0.01..0.7).contains(&ink(&f, c)), "{c}: {}", ink(&f, c));
        }
        // A hole must stay a hole, and an accent must be on top of its letter.
        assert!(ink(&f, 'O') < 0.75 * f.width('O') * 0.73);
        let (e, accent) = (bounds(&f.letter('e')).unwrap(), bounds(&f.letter('é')).unwrap());
        assert!(accent[1] < e[1] - 0.05 && (accent[3] - e[3]).abs() < 0.02);
        assert!(!f.has('夜') && f.letter('夜').is_empty() && f.width('夜') == 0.0);
    }

    #[test]
    fn broken_fonts_do_no_harm() {
        let good: &'static [u8] = include_bytes!("../assets/Pictures.ttf");
        assert!(Ttf::new(&good[..200]).is_none() && Ttf::new(b"").is_none());
        // Cut off in the middle of the drawings.
        if let Some(f) = Ttf::new(&good[..good.len() / 2]) {
            for i in 0..200 {
                f.letter(char::from_u32(0xE000 + i).unwrap());
            }
        }
    }

    #[test]
    fn no_picture_is_just_a_box() {
        let f = Ttf::new(include_bytes!("../assets/Pictures.ttf")).unwrap();
        for (i, l) in include_str!("../assets/pictures.txt").lines().enumerate() {
            let c = char::from_u32(0xE000 + i as u32).unwrap();
            let p = f.letter(c);
            assert!(f.has(c) && p.len() > 8, "{l}");
            let b = bounds(&p).unwrap();
            // How much of the outermost edge is drawn? A frame has all of it.
            let (w, h) = (b[2] - b[0], b[3] - b[1]);
            let mut a = Canvas::new(104, 104);
            let k = 100.0 / w.max(h);
            a.fill(&p, k, 2.0 - b[0] * k, 2.0 - b[1] * k);
            let px = a.finish();
            let (right, bottom) = ((w * k) as usize, (h * k) as usize);
            let on = |x: usize, y: usize| (px[(y + 2) * 104 + x + 2] > 90) as usize;
            let edge = |n: usize, f: &dyn Fn(usize) -> usize| (0..n).map(f).sum::<usize>() as f32 / n as f32;
            let sides = [edge(right, &|x| on(x, 2)), edge(right, &|x| on(x, bottom - 3)), edge(bottom, &|y| on(2, y)), edge(bottom, &|y| on(right - 3, y))];
            // An envelope may look like one.
            assert!(sides.iter().filter(|s| **s > 0.95).count() < 4 || l.contains(" letter "), "{l}: {sides:?}");
        }
    }
}
