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
struct Lch {
    l: f32,
    c: f32,
    h: f32,
}

fn to_linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn to_lab(r: f32, g: f32, b: f32) -> [f32; 3] {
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

fn lch(lab: [f32; 3]) -> Lch {
    Lch { l: lab[0], c: lab[1].hypot(lab[2]), h: lab[2].atan2(lab[1]) }
}

fn rgb(x: Lch) -> Rgba {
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
    // A one-colour cover stays in its family instead of getting invented colours.
    let near = |d: f32| Lch { h: main.h + deg(d), ..main };
    let first = others.first().copied().unwrap_or(near(34.0));
    let second = others.get(1).copied().unwrap_or(near(-30.0));

    // Keep the hues, but bring lightness into a range where text stays readable.
    let tone = |x: Lch, l: f32, lo: f32, hi: f32| rgb(Lch { l, c: x.c.clamp(lo, hi), h: x.h });
    // Dark yellow is brown, so keep yellows brighter than the other colours.
    let warm = |x: Lch, l: f32| l + 0.12 * (1.0 - turn(x.h, deg(98.0)) / 0.45).clamp(0.0, 1.0);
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
    // The page behind playful text: another colour of the cover, or a fresh one.
    let page = if others.is_empty() { near(120.0) } else { first };
    // Text sits at fixed turns around the colour wheel from the art, which for a
    // purple cover gives cyan plus lavender.
    let text = |l: f32, c: f32, d: f32| rgb(Lch { l, c, h: main.h - deg(d) });
    Palette {
        lead: text(0.90, 0.14, 130.0),
        big_a: text(0.95, 0.035, 28.0),
        big_b: text(0.86, 0.085, 32.0),
        near: text(0.95, 0.04, 40.0),
        far: text(0.84, 0.06, 130.0),
        shadow: rgb(Lch { l: 0.16, c: main.c.min(0.07), h: main.h }),
        ink: tone(main, 0.34, 0.16, 0.26),
        ink2: tone(page, 0.50, 0.17, 0.25),
        panel: tone(page, 0.86, 0.13, 0.18),
        flow,
        light,
    }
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
        flow: [c(0.16, 0.05 * base, 0.0), c(0.24, 0.10 * base, 0.0), c(glow, 0.27, 0.0), c(glow - 0.07, 0.25, 0.0), c(0.34, 0.17, 14.0)],
        // "Light" pages stay dark for these songs, with glowing text on them.
        light: [c(0.19, 0.06 * base, 0.0), c(0.28, 0.12 * base, 0.0), c(0.42, 0.20, 0.0), c(0.36, 0.17, 0.0), c(0.23, 0.09, 14.0)],
    }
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
    fn luma(c: Rgba) -> f32 {
        let f = |v: f32| to_linear(v);
        0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
    }
    fn contrast(a: Rgba, b: Rgba) -> f32 {
        let (x, y) = (luma(a) + 0.05, luma(b) + 0.05);
        x.max(y) / x.min(y)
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
