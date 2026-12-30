//! Picks the wallpaper's colours from the album cover. The cover itself is never
//! shown and is thrown away as soon as its colours are known.

use crate::scene::{Palette, Rgba};

#[derive(Clone)]
pub struct Image {
    pub w: usize,
    pub h: usize,
    /// RGBA, 8 bits each.
    pub px: Vec<u8>,
}

/// Some Spotify versions hand Windows a 300x300 picture holding a 234x234 cover
/// with blank sides and a Spotify logo underneath. Keep only the cover.
pub fn unframe(img: Image) -> Image {
    if img.w != 300 || img.h != 300 {
        return img;
    }
    let at = |x: usize, y: usize| -> [u8; 4] { img.px[(y * 300 + x) * 4..][..4].try_into().unwrap() };
    let corner = at(0, 0);
    let blank = |p: [u8; 4]| p == corner || (p[3] < 16 && corner[3] < 16);
    let sides = (0..300).all(|y| (0..30).chain(270..300).all(|x| blank(at(x, y))));
    let logo = (236..300).any(|y| (30..270).any(|x| !blank(at(x, y))));
    if !sides || !logo {
        return img;
    }
    let (x0, y0, n) = (34, 1, 232);
    let mut px = Vec::with_capacity(n * n * 4);
    for y in y0..y0 + n {
        px.extend_from_slice(&img.px[(y * 300 + x0) * 4..(y * 300 + x0 + n) * 4]);
    }
    Image { w: n, h: n, px }
}

// ---------------------------------------------------------------- colour

/// Perceptual lightness, chroma and hue (OKLCH), so "same colour but lighter"
/// actually looks like that.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lch {
    pub l: f32,
    pub c: f32,
    pub h: f32,
}

fn to_linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

pub(crate) fn to_lab(r: f32, g: f32, b: f32) -> [f32; 3] {
    let (r, g, b) = (to_linear(r), to_linear(g), to_linear(b));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

pub(crate) fn lch(lab: [f32; 3]) -> Lch {
    Lch { l: lab[0], c: lab[1].hypot(lab[2]), h: lab[2].atan2(lab[1]) }
}

pub(crate) fn rgb(x: Lch) -> Rgba {
    // Reduce saturation until the colour exists on a normal monitor.
    let mut c = x.c;
    loop {
        let (a, b) = (c * x.h.cos(), c * x.h.sin());
        let l = (x.l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
        let m = (x.l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
        let s = (x.l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
        let lin = [
            4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
            -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
            -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
        ];
        if c < 0.004 || lin.iter().all(|v| (-0.001..=1.001).contains(v)) {
            let g = lin.map(|v| {
                let v = v.clamp(0.0, 1.0);
                if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
            });
            return [g[0], g[1], g[2], 1.0];
        }
        c *= 0.96;
    }
}

/// `seed` picks the glow for covers without any colour of their own.
pub fn palette(img: &Image, seed: u32) -> Palette {
    // Average the cover down to a small grid, then group similar colours.
    const N: usize = 40;
    let mut pts = Vec::with_capacity(N * N);
    for gy in 0..N {
        for gx in 0..N {
            let (x0, x1) = (gx * img.w / N, ((gx + 1) * img.w / N).max(gx * img.w / N + 1));
            let (y0, y1) = (gy * img.h / N, ((gy + 1) * img.h / N).max(gy * img.h / N + 1));
            let mut s = [0f32; 3];
            let mut n = 0.0;
            for y in y0..y1.min(img.h) {
                for x in x0..x1.min(img.w) {
                    let p = &img.px[(y * img.w + x) * 4..];
                    for c in 0..3 {
                        s[c] += p[c] as f32 / 255.0;
                    }
                    n += 1.0;
                }
            }
            if n > 0.0 {
                pts.push(to_lab(s[0] / n, s[1] / n, s[2] / n));
            }
        }
    }
    if pts.is_empty() {
        pts.push([0.3, 0.05, -0.1]);
    }

    const K: usize = 6;
    let mut order: Vec<usize> = (0..pts.len()).collect();
    order.sort_by(|&a, &b| pts[a][0].total_cmp(&pts[b][0]));
    let mut centre: Vec<[f32; 3]> = (0..K).map(|k| pts[order[(2 * k + 1) * (pts.len() - 1) / (2 * K)]]).collect();
    let mut count = [0f32; K];
    for _ in 0..12 {
        let mut sum = [[0f32; 3]; K];
        count = [0.0; K];
        for p in &pts {
            let d = |c: &[f32; 3]| (0..3).map(|i| (p[i] - c[i]).powi(2) * if i == 0 { 0.4 } else { 1.0 }).sum::<f32>();
            let k = (0..K).min_by(|&a, &b| d(&centre[a]).total_cmp(&d(&centre[b]))).unwrap();
            for i in 0..3 {
                sum[k][i] += p[i];
            }
            count[k] += 1.0;
        }
        for k in 0..K {
            if count[k] > 0.0 {
                centre[k] = sum[k].map(|v| v / count[k]);
            }
        }
    }
    let mut groups: Vec<(f32, Lch)> = (0..K).map(|k| (count[k] / pts.len() as f32, lch(centre[k]))).collect();
    // Colourful and common wins.
    let rank = |g: &(f32, Lch)| g.0.sqrt() * (g.1.c + 0.01);
    groups.sort_by(|a, b| rank(b).total_cmp(&rank(a)));
    let deg = |d: f32| d.to_radians();
    let turn = |a: f32, b: f32| {
        let d = (a - b).rem_euclid(std::f32::consts::TAU);
        d.min(std::f32::consts::TAU - d)
    };

    // Black, white or grey covers: dark, with a single neon colour. A small patch of
    // real colour decides which one, otherwise the song does.
    let vivid = |c: &[f32; 3]| c[1].hypot(c[2]);
    let coloured: Vec<&[f32; 3]> = pts.iter().filter(|p| vivid(p) > 0.05 && p[0] > 0.22).collect();
    let share = coloured.len() as f32 / pts.len() as f32;
    if share < 0.10 {
        let hue = if share > 0.008 {
            let s = coloured.iter().fold([0f32; 2], |s, p| [s[0] + p[1], s[1] + p[2]]);
            s[1].atan2(s[0])
        } else {
            const NEON: [f32; 9] = [350.0, 330.0, 310.0, 292.0, 264.0, 215.0, 178.0, 146.0, 24.0];
            deg(NEON[seed as usize % NEON.len()])
        };
        return neon(hue);
    }

    // Judge by what is colourful; the greys in a cover say little.
    let main = groups.iter().map(|g| g.1).find(|c| c.c > 0.04 && c.l > 0.2).unwrap_or(groups[0].1);

    // Up to two more colours that are clearly different from the main one.
    let mut others: Vec<Lch> = Vec::new();
    for g in &groups {
        if g.0 > 0.015 && g.1.c > 0.045 && others.iter().chain([&main]).all(|o| turn(g.1.h, o.h) > 0.5) {
            others.push(g.1);
        }
    }
    // Keep the hues, but bring lightness into a range where text stays readable.
    let tone = |x: Lch, l: f32, lo: f32, hi: f32| rgb(Lch { l, c: x.c.clamp(lo, hi), h: x.h });
    // Dark yellow is brown, so keep yellows brighter than the other colours.
    let warm = |x: Lch, l: f32| l + 0.12 * (1.0 - turn(x.h, deg(98.0)) / 0.45).clamp(0.0, 1.0);
    let with = |h: f32| Lch { h, ..main };

    // The cover's own colours stay, unless they fight each other. A one-colour cover
    // stays in its family instead of getting invented colours.
    others.retain(|o| !clash(o.h, main.h));
    if others.len() > 1 && clash(others[0].h, others[1].h) {
        others.truncate(1);
    }
    let base = tone(main, warm(main, 0.50), 0.17, 0.26);
    let kin = partners(main.h, base, |h| tone(with(h), warm(with(h), 0.55), 0.15, 0.23), &[(28.0, 0.0), (-28.0, 0.0), (50.0, 0.0), (-50.0, 0.0)]);
    // Bright yellow would swallow the text, unless the whole cover is yellow.
    let calm = |k: &(f32, f32)| warm(with(k.1), 0.0) <= warm(main, 0.0) + 0.05;
    let kin: Vec<_> = kin.iter().copied().filter(calm).chain([(0.0, main.h)]).collect();
    let first = others.first().copied().unwrap_or(with(kin[0].1));
    let second = others.get(1).copied().unwrap_or_else(|| {
        let free = kin.iter().find(|k| turn(k.1, first.h) > 0.3 && !clash(k.1, first.h));
        with(free.map_or(main.h, |k| k.1))
    });
    let flow = [
        tone(main, 0.31, 0.11, 0.17),
        tone(main, warm(main, 0.50), 0.17, 0.26),
        tone(main, 0.63, 0.13, 0.20),
        tone(first, warm(first, 0.55), 0.15, 0.23),
        tone(second, warm(second, 0.51), 0.15, 0.23),
    ];
    let light = [
        tone(main, 0.945, 0.03, 0.035),
        tone(main, 0.905, 0.055, 0.075),
        tone(main, 0.965, 0.015, 0.02),
        tone(first, 0.915, 0.06, 0.085),
        tone(second, 0.925, 0.05, 0.075),
    ];
    // The page behind dark text: another colour of the cover if the two go well
    // together, otherwise one of the best matches.
    let ink = tone(main, 0.34, 0.16, 0.26);
    let page_tone = |h: f32| rgb(Lch { l: 0.86, c: 0.155, h });
    let pages = partners(main.h, ink, page_tone, &WHEEL.map(|d| (d, if d == 0.0 { -0.12 } else { 0.0 })));
    let page = others.iter().copied().find(|o| harmony(ink, page_tone(o.h)) > pages[0].0 - 0.35).unwrap_or(with(choose(&pages, 0.30, seed)));
    // Bright text on the song's colour. A third of the way around the wheel is
    // favoured, which for a purple cover gives cyan plus lavender.
    let texts = partners(main.h, base, |h| rgb(Lch { l: 0.90, c: 0.12, h }), &WHEEL.map(|d| (d, match d as i32 { -130 => 0.22, 130 | 180 => 0.05, 0 => -0.05, _ => 0.0 })));
    let bright = choose(&texts, 0.12, seed / 7);
    // Highlighters come in yellow, orange, pink, green and blue. Yellow if it fits.
    let pen_tone = |h: f32| rgb(Lch { l: 0.90, c: 0.19, h });
    let pens = [(103.0f32, 0.30), (70.0, 0.05), (350.0, 0.0), (140.0, 0.0), (205.0, 0.0)].map(|(h, plus)| (h - main.h.to_degrees(), plus));
    let pen = pen_tone(partners(main.h, ink, pen_tone, &pens)[0].1);
    let text = |l: f32, c: f32, d: f32| rgb(Lch { l, c, h: main.h - deg(d) });
    Palette {
        lead: rgb(Lch { l: 0.90, c: 0.14, h: bright }),
        big_a: text(0.95, 0.035, 28.0),
        big_b: text(0.86, 0.085, 32.0),
        near: text(0.95, 0.04, 40.0),
        far: rgb(Lch { l: 0.84, c: 0.06, h: bright }),
        shadow: rgb(Lch { l: 0.16, c: main.c.min(0.07), h: main.h }),
        ink,
        ink2: tone(page, 0.50, 0.17, 0.25),
        panel: tone(page, 0.86, 0.13, 0.18),
        pen,
        loud: [tone(page, 0.87, 0.17, 0.24), ink, tone(page, 0.94, 0.09, 0.14)],
        trio: [tone(main, 0.74, 0.16, 0.24), tone(main, 0.94, 0.025, 0.04), rgb(Lch { l: 0.80, c: 0.13, h: bright })],
        mark: [pen, ink],
        spark: [1.0; 4],
        deep: flow[0].map(|v| v * 0.10),
        own: 0.0,
        day: 0.0,
        flow,
        light,
    }
}

/// How well two colours can be told apart: from 1 to 21, text needs about 3 or more.
pub(crate) fn contrast(a: Rgba, b: Rgba) -> f32 {
    let luma = |c: Rgba| 0.2126 * to_linear(c[0]) + 0.7152 * to_linear(c[1]) + 0.0722 * to_linear(c[2]);
    let (x, y) = (luma(a) + 0.05, luma(b) + 0.05);
    x.max(y) / x.min(y)
}

/// A second colour that goes well with this one. Different songs get different ones.
pub fn matching(c: Rgba, seed: u32) -> Rgba {
    let x = lch(to_lab(c[0], c[1], c[2]));
    if x.c < 0.03 {
        // Anything goes with white, grey and black.
        const ANY: [f32; 6] = [262.0, 305.0, 350.0, 25.0, 75.0, 195.0];
        return rgb(Lch { l: 0.68, c: 0.17, h: ANY[seed as usize % ANY.len()].to_radians() });
    }
    let tone = |h: f32| rgb(Lch { l: 0.70, c: 0.16, h });
    let turns: Vec<(f32, f32)> = WHEEL.iter().filter(|d| d.abs() > 30.0).map(|d| (*d, if d.abs() > 60.0 { 0.10 } else { 0.0 })).collect();
    tone(choose(&partners(x.h, c, tone, &turns), 0.15, seed / 7))
}

// ---------------------------------------------------------------- colour theory

/// Turns around the colour wheel worth trying: relatives, thirds and opposites.
const WHEEL: [f32; 12] = [0.0, 25.0, -25.0, 50.0, -50.0, 90.0, -90.0, 130.0, -130.0, 150.0, -150.0, 180.0];

/// Bright green next to red, maroon or pink fights whatever the numbers say.
fn clash(a: f32, b: f32) -> bool {
    let d = |h: f32| h.to_degrees().rem_euclid(360.0);
    let green = |h: f32| (100.0..=165.0).contains(&d(h));
    let red = |h: f32| d(h) >= 325.0 || d(h) <= 52.0;
    (green(a) && red(b)) || (green(b) && red(a))
}

/// How well two colours go together, about -1 to 1. This is the model Ou and Luo
/// fitted to what people said about more than a thousand pairs (2006).
fn harmony(a: Rgba, b: Rgba) -> f32 {
    let ((l1, a1, b1), (l2, a2, b2)) = (cielab(a), cielab(b));
    let (c1, c2) = (a1.hypot(b1), a2.hypot(b2));
    let dc = c1 - c2;
    let dh2 = ((a1 - a2).powi(2) + (b1 - b2).powi(2) - dc * dc).max(0.0);
    let apart = (dh2 + (dc / 1.46).powi(2)).sqrt();
    let chroma = 0.04 + 0.53 * (0.8 - 0.045 * apart).tanh();
    let light = 0.28 + 0.54 * (-3.88 + 0.029 * (l1 + l2)).tanh() + 0.14 + 0.15 * (-2.0 + 0.2 * (l1 - l2).abs()).tanh();
    let hue = |l: f32, a: f32, b: f32, c: f32| {
        let h = b.atan2(a).to_degrees().rem_euclid(360.0);
        let strength = 0.5 + 0.5 * (-2.0 + 0.5 * c).tanh();
        let likes = -0.08 - 0.14 * (h + 50.0).to_radians().sin() - 0.07 * (2.0 * h + 90.0).to_radians().sin();
        let k = (90.0 - h) / 10.0;
        strength * (likes + (0.22 * l - 12.8) / 10.0 * (k - k.exp()).exp())
    };
    chroma + light + hue(l1, a1, b1, c1) + hue(l2, a2, b2, c2)
}

fn cielab(c: Rgba) -> (f32, f32, f32) {
    let [r, g, b] = [c[0], c[1], c[2]].map(to_linear);
    let f = |t: f32| if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 };
    let x = f((0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047);
    let y = f(0.2126729 * r + 0.7151522 * g + 0.0721750 * b);
    let z = f((0.0193339 * r + 0.1191920 * g + 0.9503041 * b) / 1.08883);
    (116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z))
}

/// Hues that go well with `h`, best first. Each turn has a head start of its own.
fn partners(h: f32, with: Rgba, tone: impl Fn(f32) -> Rgba, turns: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let mut out: Vec<(f32, f32)> = turns
        .iter()
        .map(|(d, plus)| (h + d.to_radians(), plus))
        .filter(|(o, _)| !clash(h, *o))
        .map(|(o, plus)| (harmony(with, tone(o)) + plus, o))
        .collect();
    if out.is_empty() {
        out.push((0.0, h));
    }
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out
}

/// One of the best three, so that songs differ, but never one much worse than the best.
fn choose(p: &[(f32, f32)], within: f32, seed: u32) -> f32 {
    let n = p.iter().take(3).filter(|x| x.0 >= p[0].0 - within).count();
    p[seed as usize % n].1
}

/// Dark, with one strong glowing colour.
fn neon(h: f32) -> Palette {
    let c = |l: f32, c: f32, d: f32| rgb(Lch { l, c, h: h + d.to_radians() });
    // Dark orange and yellow turn into brown, so those glow brighter on plain black.
    let earthy = (1.0 - ((h.to_degrees() - 78.0 + 180.0).rem_euclid(360.0) - 180.0).abs() / 42.0).clamp(0.0, 1.0);
    let base = 1.0 - 0.8 * earthy;
    // Blue glows best when dark, green and cyan when bright.
    let strong = |c: Rgba| lch(to_lab(c[0], c[1], c[2])).c;
    let glow = (50..=66).map(|l| l as f32 / 100.0).max_by(|a, b| strong(c(*a, 0.3, 0.0)).total_cmp(&strong(c(*b, 0.3, 0.0)))).unwrap();
    Palette {
        lead: c(0.88, 0.17, 0.0),
        big_a: c(0.97, 0.02, 0.0),
        big_b: c(0.88, 0.12, 0.0),
        near: c(0.96, 0.035, 0.0),
        far: c(0.80, 0.14, 0.0),
        shadow: c(0.10, 0.03, 0.0),
        ink: c(0.96, 0.03, 0.0),
        ink2: c(0.82, 0.18, 0.0),
        panel: c(0.47, 0.22, 0.0),
        pen: c(0.47, 0.22, 0.0),
        loud: [c(0.23, 0.11 * base, 0.0), c(0.88, 0.17, 0.0), c(0.33, 0.16 * base, 0.0)],
        trio: [c(0.78, 0.21, 0.0), c(0.96, 0.03, 0.0), c(0.66, 0.15, 0.0)],
        mark: [c(0.47, 0.22, 0.0), c(0.96, 0.03, 0.0)],
        spark: [1.0; 4],
        deep: c(0.16, 0.05 * base, 0.0).map(|v| v * 0.10),
        own: 0.0,
        day: 0.0,
        flow: [c(0.16, 0.05 * base, 0.0), c(0.24, 0.10 * base, 0.0), c(glow, 0.27, 0.0), c(glow - 0.07, 0.25, 0.0), c(0.34, 0.17, 14.0)],
        // "Light" pages stay dark for these songs, with glowing text on them.
        light: [c(0.19, 0.06 * base, 0.0), c(0.28, 0.12 * base, 0.0), c(0.42, 0.20, 0.0), c(0.36, 0.17, 0.0), c(0.23, 0.09, 14.0)],
    }
}

/// A plain picture in the colours of the song, for study mode and the looks that show the
/// cover when there is none.
pub fn stand_in(p: &Palette) -> Image {
    const N: usize = 64;
    let (a, b) = (p.flow[1], p.flow[3]);
    let mut px = Vec::with_capacity(N * N * 4);
    for i in 0..N * N {
        let t = crate::scene::smooth(0.1, 1.2, (i % N + i / N) as f32 / (2 * N) as f32);
        px.extend(a.iter().zip(&b).take(3).map(|(a, b)| ((a + (b - a) * t).clamp(0.0, 1.0) * 255.0) as u8));
        px.push(255);
    }
    Image { w: N, h: N, px }
}

/// Colours for songs without a cover.
pub fn invented(seed: u32) -> Palette {
    let h = seed.wrapping_mul(0x9E37_79B9) as f32 / u32::MAX as f32 * std::f32::consts::TAU;
    let px = (0..64 * 64)
        .flat_map(|i| {
            let c = rgb(Lch { l: 0.5, c: 0.2, h: h + if i % 5 < 2 { 1.2 } else { 0.0 } });
            [(c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8, 255]
        })
        .collect();
    palette(&Image { w: 64, h: 64, px }, seed)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn flat(r: u8, g: u8, b: u8) -> Image {
        Image { w: 50, h: 50, px: [r, g, b, 255].repeat(2500) }
    }

    #[test]
    fn colour_round_trip() {
        for c in [[0.9, 0.1, 0.4], [0.2, 0.7, 0.3], [0.5, 0.5, 0.5]] {
            let r = rgb(lch(to_lab(c[0], c[1], c[2])));
            for i in 0..3 {
                assert!((r[i] - c[i]).abs() < 0.01, "{c:?} {r:?}");
            }
        }
    }

    #[test]
    fn text_is_readable_on_any_cover() {
        for (r, g, b) in [(0, 0, 0), (255, 255, 255), (128, 128, 128), (180, 30, 170), (250, 220, 40), (20, 40, 160), (200, 20, 30), (30, 160, 70), (235, 235, 225)] {
            let p = palette(&flat(r, g, b), 7);
            for bg in p.flow {
                for t in [p.big_a, p.big_b, p.lead, p.near] {
                    assert!(contrast(t, bg) > 2.0, "{r},{g},{b}: {:.2} {t:?} on {bg:?}", contrast(t, bg));
                }
            }
            assert!(contrast(p.near, p.flow[0]) > 6.0 && contrast(p.near, p.flow[1]) > 3.0);
            // Text on the light page and on the coloured one.
            for bg in p.light.iter().chain([&p.panel]) {
                assert!(contrast(p.ink, *bg) > 3.8, "{r},{g},{b}: {:.2} ink on {bg:?}", contrast(p.ink, *bg));
                assert!(contrast(p.ink2, *bg) > 1.9, "{r},{g},{b}: {:.2} ink2 on {bg:?}", contrast(p.ink2, *bg));
            }
            assert!(contrast(p.loud[1], p.loud[0]) > 4.0 && contrast(p.loud[1], p.loud[2]) > 4.0, "{r},{g},{b}: loud {:.2} {:.2}", contrast(p.loud[1], p.loud[0]), contrast(p.loud[1], p.loud[2]));
            assert!(p.trio.iter().all(|c| contrast(*c, [0.02, 0.02, 0.03, 1.0]) > 5.0));
            assert!(p.flow.iter().chain(&p.light).flatten().all(|v| (0.0..=1.0).contains(v)));
        }
    }

    #[test]
    fn purple_cover_gives_cyan_and_lavender() {
        let p = palette(&flat(175, 30, 185), 1);
        assert!(p.lead[2] > 0.8 && p.lead[1] > 0.8 && p.lead[0] < 0.6, "{:?}", p.lead);
        assert!(p.big_b[2] > p.big_b[1] && p.big_b[0] > 0.55, "{:?}", p.big_b);
    }

    #[test]
    fn green_never_meets_red() {
        let green = |c: Rgba| { let x = lch(to_lab(c[0], c[1], c[2])); x.c > 0.07 && (103.0..=162.0).contains(&x.h.to_degrees().rem_euclid(360.0)) };
        let red = |c: Rgba| { let h = hue(c); lch(to_lab(c[0], c[1], c[2])).c > 0.07 && !(49.0..=328.0).contains(&h) };
        let both = |a: [u8; 3], b: [u8; 3], share: usize| -> Image {
            Image { w: 50, h: 50, px: (0..2500).flat_map(|i| { let c = if i < share { a } else { b }; [c[0], c[1], c[2], 255] }).collect() }
        };
        for seed in 0..40 {
            for (img, name) in [
                (flat(110, 15, 40), "maroon"),
                (flat(150, 20, 30), "red"),
                (flat(200, 60, 110), "pink"),
                (flat(40, 200, 40), "green"),
                (both([110, 15, 40], [90, 240, 60], 1500), "maroon with green"),
                (both([110, 15, 40], [90, 240, 60], 600), "green with maroon"),
            ] {
                let p = palette(&img, seed);
                let all: Vec<Rgba> = p.flow.into_iter().chain(p.light).chain(p.loud).chain(p.trio).chain([p.lead, p.far, p.ink, p.ink2, p.panel]).collect();
                assert!(!(all.iter().any(|c| green(*c)) && all.iter().any(|c| red(*c))), "{name} {seed}: {:?}", all.iter().map(|c| hue(*c) as i32).collect::<Vec<_>>());
            }
        }
        // The model itself: rose suits maroon, neon green does not.
        let c = |l: f32, c: f32, h: f32| rgb(Lch { l, c, h: h.to_radians() });
        assert!(harmony(c(0.34, 0.2, 20.0), c(0.86, 0.155, 45.0)) > harmony(c(0.34, 0.2, 20.0), c(0.86, 0.155, 140.0)) + 0.2);
        assert!((harmony(c(0.34, 0.2, 0.0), c(0.86, 0.155, 120.0)) + 0.56).abs() < 0.03);
    }

    #[test]
    fn songs_do_not_all_get_the_same_match() {
        for cover in [(110, 15, 40), (30, 60, 180), (120, 40, 190), (30, 140, 90)] {
            let pages: std::collections::HashSet<i32> = (0..30).map(|s| hue(palette(&flat(cover.0, cover.1, cover.2), s).panel) as i32 / 8).collect();
            assert!(pages.len() >= 2, "{cover:?}: {pages:?}");
        }
    }

    #[test]
    fn spotify_frame_is_removed_only_when_present() {
        let mut framed = Image { w: 300, h: 300, px: vec![0; 300 * 300 * 4] };
        for y in 0..300 {
            for x in 0..300 {
                if (33..267).contains(&x) && y < 234 || (100..200).contains(&x) && (250..280).contains(&y) {
                    framed.px[(y * 300 + x) * 4..][..4].copy_from_slice(&[200, 40, 90, 255]);
                }
            }
        }
        let out = unframe(framed);
        assert_eq!((out.w, out.h), (232, 232));
        assert!(out.px.chunks(4).all(|p| p == [200, 40, 90, 255]));
        let plain: Vec<u8> = (0..300 * 300u32).flat_map(|i| [(i % 300) as u8, (i / 300) as u8, 9, 255]).collect();
        assert_eq!(unframe(Image { w: 300, h: 300, px: plain }).w, 300);
        assert_eq!(unframe(Image { w: 300, h: 300, px: [9, 9, 9, 255].repeat(90000) }).w, 300);
    }

    /// Hue of a colour in degrees, for comparing with what went in.
    fn hue(c: Rgba) -> f32 {
        lch(to_lab(c[0], c[1], c[2])).h.to_degrees().rem_euclid(360.0)
    }

    #[test]
    fn gradient_uses_the_covers_own_colours() {
        // Half teal, a third orange, the rest crimson.
        let cover = [[20u8, 140, 150], [240, 130, 30], [190, 20, 60]];
        let px = (0..2500).flat_map(|i| { let c = cover[if i < 1250 { 0 } else if i < 2100 { 1 } else { 2 }]; [c[0], c[1], c[2], 255] }).collect();
        let p = palette(&Image { w: 50, h: 50, px }, 1);
        for c in cover {
            let want = hue([c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, 1.0]);
            let off = p.flow[1..].iter().map(|f| { let d = (hue(*f) - want).abs(); d.min(360.0 - d) }).fold(360.0, f32::min);
            assert!(off < 14.0, "{c:?} is missing (off by {off:.0} degrees)");
        }
    }

    #[test]
    fn grey_covers_glow_in_one_neon_colour() {
        let sat = |c: Rgba| lch(to_lab(c[0], c[1], c[2]));
        let mut hues = std::collections::HashSet::new();
        for (n, v) in [0u8, 40, 128, 200, 255].into_iter().enumerate() {
            let p = palette(&flat(v, v, v), n as u32);
            assert!(sat(p.flow[2]).c > 0.10 && sat(p.flow[3]).c > 0.09, "no glow for {v}");
            assert!(sat(p.flow[0]).l < 0.2 && sat(p.flow[1]).l < 0.27, "not dark for {v}");
            hues.insert(hue(p.flow[2]) as i32 / 10);
            assert_eq!(p, palette(&flat(v, v, v), n as u32)); // same song, same colour
        }
        assert!(hues.len() >= 4, "songs should differ: {hues:?}");
        // A black cover with a small red mark glows red.
        let mut img = flat(8, 8, 8);
        for y in 20..28 {
            for x in 20..28 {
                img.px[(y * 50 + x) * 4..][..4].copy_from_slice(&[220, 20, 30, 255]);
            }
        }
        let h = hue(palette(&img, 3).flow[2]);
        assert!(!(45.0..=345.0).contains(&h), "expected red, got hue {h}");
    }

    #[test]
    fn coloured_covers_have_no_black_corner() {
        for c in [(180, 30, 170), (20, 40, 160), (30, 160, 70), (90, 20, 20)] {
            for f in palette(&flat(c.0, c.1, c.2), 1).flow {
                let f = lch(to_lab(f[0], f[1], f[2]));
                assert!(f.l > 0.28 && f.c > 0.06, "{c:?} {f:?}");
            }
        }
    }

    #[test]
    fn odd_sizes_work() {
        for (w, h) in [(1, 1), (300, 300), (64, 40), (3, 900)] {
            palette(&Image { w, h, px: vec![90; w * h * 4] }, 5);
        }
        for s in 0..40 {
            let p = invented(s);
            assert!(lch(to_lab(p.flow[1][0], p.flow[1][1], p.flow[1][2])).c > 0.09);
        }
    }
}
