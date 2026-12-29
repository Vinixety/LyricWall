//! Playful letters: heavy serif words on a light page. Every few words use
//! another trick, and a coloured page swings in behind them now and then.

use super::filler;
use crate::lyrics::{is_cjk, Line, Word};
use crate::pictures;
use crate::raster::Shape;
use crate::scene::*;
use crate::styles::LEAD;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trick {
    /// Letters fade in one after the other.
    Fade,
    /// Letters get bigger (or smaller) along the word.
    Grow,
    /// Letters fly apart and hang on strings.
    Strings,
    /// The word is cut in two rows that fill the screen.
    Fill,
    /// The words bend over a curve.
    Arc,
    /// Letters hop like on a trampoline.
    Hop,
}

/// The coloured page: everything beyond a line at `angle`. `edge` = 1 hides it,
/// 0 covers half the screen, -1 all of it.
#[derive(Clone, Copy, Debug)]
pub struct Page {
    angle: f32,
    edge: f32,
}

#[derive(Clone, Debug)]
pub struct Card {
    pub words: Vec<Word>,
    pub trick: Trick,
    pub start: f64,
    pub end: f64,
    page: Page,
    /// The letters tumble down at the end instead of fading.
    tumble: bool,
}

pub fn cards(lines: &[Line], seed: u32) -> Vec<Card> {
    let mut out: Vec<Card> = Vec::new();
    let mut roll = 0u32;
    for line in lines {
        let ws = &line.words;
        let mut i = 0;
        while i < ws.len() {
            roll += 1;
            let r = rnd(seed, roll);
            let len = |w: &Word| w.text.chars().count();
            let left = &ws[i..];
            let time = |n: usize| left.get(n).map_or(left[n - 1].end + 0.4, |w| w.start) - left[0].start;
            let strong = |w: &Word| !filler(&w.text) && (len(w) >= 3 || w.text.chars().any(is_cjk)) && splittable(&w.text);
            let last = out.last().map(|c| c.trick);
            // How many of the following words fit on a curve.
            let mut arc = 0;
            let mut chars = 0;
            while arc < left.len().min(6) && chars + len(&left[arc]) <= 24 {
                chars += len(&left[arc]) + 1;
                arc += 1;
            }
            let (n, trick) = if left.len() >= 3 && arc >= 3 && r < 0.34 && last != Some(Trick::Arc) {
                // Do not leave a single word behind.
                (if left.len() == arc + 1 { arc - 1 } else { arc }, Trick::Arc)
            } else if strong(&left[0]) && time(1) >= 0.5 {
                let long = len(&left[0]) >= 6;
                let options: &[Trick] = if long { &[Trick::Strings, Trick::Fill, Trick::Hop, Trick::Grow] } else { &[Trick::Grow, Trick::Hop, Trick::Fade] };
                let pick = options[(rnd(seed ^ 11, roll) * options.len() as f32) as usize % options.len()];
                (1, if Some(pick) == last { options[(options.iter().position(|o| *o == pick).unwrap() + 1) % options.len()] } else { pick })
            } else {
                // Gather small words until there is enough time to read them.
                let mut n = 1;
                while n < left.len().min(4) && (time(n) < 0.7 || !strong(&left[n - 1])) {
                    n += 1;
                }
                (n, Trick::Fade)
            };
            out.push(Card {
                words: left[..n].to_vec(),
                trick,
                start: left[0].start - LEAD,
                end: 0.0,
                page: Page { angle: 0.0, edge: 1.0 },
                tumble: rnd(seed ^ 23, roll) < 0.55,
            });
            i += n;
        }
    }
    // Turn the page now and then, but never so often that it flickers.
    let mut page = Page { angle: PI * 0.5 + 0.1, edge: 1.0 };
    let mut turned = f64::MIN;
    for i in 0..out.len() {
        let hold = out[i].words.last().unwrap().end + 1.8;
        out[i].end = out.get(i + 1).map_or(hold, |n| n.start.min(hold)).max(out[i].start + 0.1);
        let fill = out[i].trick == Trick::Fill;
        if out[i].start - turned > 1.4 && (fill || rnd(seed ^ 31, i as u32) < 0.6) {
            turned = out[i].start;
            let swing = (0.6 + 1.3 * rnd(seed ^ 37, i as u32)) * if i % 2 == 0 { 1.0 } else { -1.0 };
            page = if fill {
                Page { angle: page.angle + swing, edge: -1.0 }
            } else if page.edge < 0.9 {
                Page { angle: page.angle + swing, edge: 1.0 }
            } else if rnd(seed ^ 41, i as u32) < 0.6 {
                // Half a page, more or less level, above or below.
                let down = if rnd(seed ^ 43, i as u32) < 0.6 { 1.0 } else { -1.0 };
                Page { angle: down * PI * 0.5 + 0.16 * (rnd(seed ^ 47, i as u32) - 0.5), edge: 0.0 }
            } else {
                Page { angle: page.angle + swing, edge: -1.0 }
            };
        }
        out[i].page = page;
    }
    out
}

pub fn draw(st: &mut Stage, cards: &[Card], seed: u32) {
    let now = cards.partition_point(|c| c.start <= st.t);
    if now == 0 {
        return;
    }
    let (cur, start) = (cards[now - 1].page, cards[now - 1].start);
    let from = if now > 1 { cards[now - 2].page } else { Page { edge: 1.0, ..cur } };
    page(st, from, cur, start - LEAD);
    for i in now.saturating_sub(3)..now {
        card(st, &cards[i], i as u32 ^ seed.rotate_left(7));
    }
}

fn page(st: &mut Stage, a: Page, b: Page, start: f64) {
    if a.edge > 0.99 && b.edge > 0.99 {
        return;
    }
    let v = st.v;
    let size = v.w.hypot(v.h) * 3.0;
    let at = move |t: f64| -> Pose {
        let e = smooth(0.0, 0.5, (t - start) as f32);
        // The short way round.
        let d = (b.angle - a.angle + PI).rem_euclid(TAU) - PI;
        let (angle, edge) = (a.angle + d * e, a.edge + (b.edge - a.edge) * e);
        let (s, c) = angle.sin_cos();
        // 1.04 clears the corners completely.
        let reach = 0.5 * (v.w * c.abs() + v.h * s.abs()) * 1.04;
        let far = edge * reach + size * 0.5;
        pose(c * far, s * far).roll(angle)
    };
    let col = st.pal.panel;
    st.block(Fill::Solid, size, size, ink(col), &at);
}

/// When letter `i` of `n` appears.
fn born(w: &Word, i: usize, n: usize) -> f64 {
    let span = ((w.end - w.start) * 0.75).min(n as f64 * 0.075);
    w.start - LEAD + span * i as f64 / n.max(1) as f64
}

fn card(st: &mut Stage, c: &Card, seed: u32) {
    let (v, t) = (st.v, st.t);
    let after = t - c.end;
    let tumbles = c.tumble && matches!(c.trick, Trick::Fade | Trick::Arc | Trick::Hop | Trick::Grow);
    if after > if tumbles { 0.5 } else { 0.2 } {
        return;
    }
    // Text sits on the half page if there is one.
    let shift = if c.page.edge.abs() < 0.5 { c.page.angle.sin() * 0.21 * v.h } else { (rnd(seed, 1) - 0.5) * 0.10 * v.h };
    let half = c.page.edge.abs() < 0.5;
    let end = c.end;
    let gone = if tumbles { 1.0 - smooth(0.10, 0.45, after as f32) } else { 1.0 - smooth(0.0, 0.18, after as f32) };
    let m = st.lively;
    let lean = (rnd(seed, 2) - 0.5) * 0.10 * m;
    // Adds the exit to a letter's position.
    let exit = move |t: f64, p: Pose, salt: u32| -> Pose {
        let a = (t - end).max(0.0) as f32;
        if !tumbles || a == 0.0 {
            return p;
        }
        let r = rnd(seed ^ 91, salt) - 0.5;
        // Neighbouring letters let go at slightly different moments.
        let a = (a - 0.10 * (r + 0.5)).max(0.0);
        Pose { x: p.x + r * v.w * 0.16 * a, y: p.y + v.h * (0.5 * a + 3.2 * a * a), roll: p.roll + r * 9.0 * a, ..p }
    };
    let pal = st.pal;
    let look = ink(pal.ink).alpha(gone);
    // Letters arrive in the second colour and settle into the first.
    let arrive = move |t: f64, b: f64| -> Look {
        let a = (t - b) as f32;
        let col = mix4(pal.ink2, pal.ink, smooth(0.05, 0.35, a));
        Look { alpha: smooth(0.0, 0.14, a) * gone, soft: 3.5 * (1.0 - smooth(0.0, 0.16, a)), col: (col, col) }
    };

    match c.trick {
        Trick::Fade | Trick::Hop => {
            let all = c.words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
            let em = st.fit(&all, Face::Serif, v.w * 0.74, v.h * if half { 0.27 } else { 0.34 });
            let space = em * 0.24;
            // The row stays centred while it grows.
            let widths: Vec<(f64, f32)> = c.words.iter().map(|w| (w.start - 0.1, st.sp.measure(&w.text, Face::Serif) * em + space)).collect();
            let left = |t: f64| -widths.iter().map(|w| w.1 * ease(t, w.0, 0.35)).sum::<f32>() * 0.5 + space * 0.5;
            let mut x = 0.0;
            for (k, w) in c.words.iter().enumerate() {
                let Some(s) = st.text(&w.text, Face::Serif, em) else { continue };
                let n = s.glyphs.len();
                for i in 0..n {
                    let b = born(w, i, n);
                    if t < b {
                        continue;
                    }
                    let mx = x + middle(&s, i);
                    let hop = c.trick == Trick::Hop;
                    let salt = (k * 32 + i) as u32;
                    let at = |t: f64| -> Pose {
                        let a = (t - b).max(0.0);
                        let p = if hop {
                            let wave = (t * 7.0 - i as f64 * 0.9).sin().max(0.0) as f32 * 0.13 * m;
                            let r = 0.5 * ring(a, 10.0) * if i % 2 == 0 { 1.0 } else { -1.0 };
                            pose(left(t) + mx, shift - em * wave + em * 1.2 * ring(a, 11.0)).roll(r)
                        } else {
                            pose(left(t) + mx + em * 0.14 * (-a as f32 * 12.0).exp(), shift)
                        };
                        let (sn, cs) = lean.sin_cos();
                        let p = Pose { x: p.x * cs - (p.y - shift) * sn, y: shift + p.x * sn + (p.y - shift) * cs, ..p }.roll(lean);
                        exit(t, p, salt)
                    };
                    st.letter(&s, i, arrive(t, b), &at);
                }
                x += s.advance + space;
            }
            // Pictures left and right of the word they belong to.
            if let Some((p, w)) = c.words.iter().find_map(|w| Some((pictures::find(&w.text)?, w))) {
                let half_w = widths.iter().map(|w| w.1).sum::<f32>() * 0.5;
                let size = (em * 0.5).clamp(v.h * 0.10, v.h * 0.17);
                let x = (half_w + size * 0.75).min(v.w * 0.5 - size * 0.6);
                pictures::draw(st, p, -x, shift - em * 0.12, size, -0.35, w.start, c.end, pal.ink);
                pictures::draw(st, p, x, shift - em * 0.30, size, 0.35, w.start + 0.10, c.end, pal.ink);
            }
        }
        Trick::Grow => {
            let w = &c.words[0];
            let n = w.text.chars().count();
            let up = rnd(seed, 3) < 0.7;
            let size = |i: usize| {
                let f = if n > 1 { i as f32 / (n - 1) as f32 } else { 1.0 };
                let f = if up { f } else { 1.0 - f };
                0.48 + 0.52 * f * f.sqrt()
            };
            // Measure letter by letter, since every one has its own size.
            let wide: Vec<f32> = w.text.chars().map(|c| st.sp.measure(&c.to_string(), Face::Serif)).collect();
            let total: f32 = wide.iter().enumerate().map(|(i, a)| a * size(i)).sum();
            let em = (v.w * 0.80 / total.max(0.3)).min(v.h * if half { 0.42 } else { 0.70 }) * st.size.min(1.08);
            let Some(s) = st.text(&w.text, Face::Serif, em) else { return };
            let n = s.glyphs.len();
            let mut x = -total * em * 0.5;
            for i in 0..n {
                let (k, adv) = (size(i), wide.get(i).copied().unwrap_or(0.5) * em * size(i));
                let b = born(w, i, n);
                let mx = x + adv * 0.5;
                x += adv;
                if t < b {
                    continue;
                }
                // Same baseline for all sizes.
                let my = shift + em * 0.24 - em * 0.35 * k;
                let at = |late: f64| {
                    move |t: f64| -> Pose {
                        let a = (t - late - b).max(0.0);
                        let r = 0.35 * ring(a, 10.0);
                        exit(t, pose(mx, my).scale(k * (1.0 - 0.9 * ring(a, 11.0)).max(0.05)).roll(r), i as u32)
                    }
                };
                // Two pale copies trail behind while a letter lands.
                let a = (t - b) as f32;
                for (late, al) in [(0.06, 0.18), (0.03, 0.35)] {
                    st.letter(&s, i, look.alpha(al * (1.0 - smooth(0.15, 0.4, a))), &at(late));
                }
                st.letter(&s, i, arrive(t, b).soft(0.0), &at(0.0));
            }
            if let Some(p) = pictures::find(&w.text) {
                let size = v.h * 0.15;
                pictures::draw(st, p, if up { -1.0 } else { 1.0 } * total * em * 0.30, shift - em * 0.42, size, 0.1, w.start + 0.15, c.end, pal.ink);
            }
        }
        Trick::Strings => {
            let w = &c.words[0];
            let em = st.fit(&w.text, Face::Serif, v.w * 0.62, v.h * 0.26);
            let Some(s) = st.text(&w.text, Face::Serif, em) else { return };
            let n = s.glyphs.len();
            // First the plain word, then the letters jump apart.
            let burst = w.start + ((c.end - w.start) * 0.35).clamp(0.22, 0.8);
            let tall = if half { 0.13 } else { 0.24 };
            let spot = |t: f64, i: usize| -> Pose {
                let u = i as u32;
                let up = if i % 2 == 0 { -1.0 } else { 1.0f32 };
                let e = 1.0 - ring(t - burst, 7.0);
                let e = if t < burst { 0.0 } else { e };
                let home = middle(&s, i) - s.advance * 0.5;
                let f = if n > 1 { i as f32 / (n - 1) as f32 - 0.5 } else { 0.0 };
                let to = [f * v.w * 0.70 + (rnd(seed, u + 40) - 0.5) * v.w * 0.03, up * v.h * (tall + 0.08 * (rnd(seed, u + 60) - 0.5))];
                let sway = (t * 1.3 + i as f64).sin() as f32;
                pose(home + (to[0] - home) * e, shift + (to[1] + sway * v.h * 0.008) * e).roll(((rnd(seed, u + 80) - 0.5) * 0.7 + 0.05 * sway) * e)
            };
            let tied = ease(t, burst + 0.08, 0.3);
            if tied > 0.0 {
                let pen = ink(pal.ink).alpha(0.75 * gone);
                for i in 1..n {
                    let (a, b) = (spot(t, i - 1), spot(t, i));
                    let d = em * 0.30;
                    let (ya, yb) = (a.y + d * (b.y - a.y).signum(), b.y - d * (b.y - a.y).signum());
                    for strand in [-1.0, 1.0f32] {
                        let bow = strand * v.w * (0.012 + 0.014 * rnd(seed, i as u32 + 100));
                        let pts: Vec<[f32; 2]> = (0..=10)
                            .map(|k| {
                                let f = k as f32 / 10.0 * tied;
                                let bulge = 4.0 * f * (1.0 - f) * bow;
                                [a.x + (b.x - a.x) * f + bulge, ya + (yb - ya) * f + bulge * 0.4]
                            })
                            .collect();
                        st.stroke(&pts, (v.h * 0.0018).max(1.2), pen);
                    }
                }
            }
            for i in 0..n {
                let b = born(w, i, n);
                if t >= b {
                    st.letter(&s, i, arrive(t, b), &|t| exit(t, spot(t, i), i as u32));
                }
            }
        }
        Trick::Fill => {
            let w = &c.words[0];
            let chars: Vec<char> = w.text.chars().collect();
            let cut = chars.len().div_ceil(2);
            let rows: [String; 2] = [chars[..cut].iter().collect(), chars[cut..].iter().collect()];
            // Letters such as g and y need room below.
            let tail = rows[1].contains(['g', 'j', 'p', 'q', 'y', 'р', 'у', 'ц', 'щ']);
            let tall = v.h * st.size.min(1.0) * if tail { 0.52 } else { 0.57 };
            let em = st.fit_in(&rows[0], Face::Serif, v.w * 0.90, tall).min(st.fit_in(&rows[1], Face::Serif, v.w * 0.90, tall));
            for (r, text) in rows.iter().enumerate() {
                let Some(s) = st.text(text, Face::Serif, em) else { continue };
                let n = s.glyphs.len();
                let y = (r as f32 - 0.5) * em * 0.82 + em * if tail { -0.07 } else { 0.02 };
                for i in 0..n {
                    let b = born(w, r * cut + i, chars.len());
                    if t < b {
                        continue;
                    }
                    let x = middle(&s, i) - s.advance * 0.5;
                    let at = move |t: f64| {
                        let a = t - b;
                        pose(x, y + em * 0.10 * ring(a, 12.0)).scale(1.0 + 0.16 * ring(a, 12.0) + 0.02 * a.min(2.0) as f32)
                    };
                    st.letter(&s, i, arrive(t, b).soft(0.0), &at);
                }
            }
        }
        Trick::Arc => {
            let all = c.words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
            let em = st.fit(&all, Face::Serif, v.w * 0.70, v.h * if half { 0.17 } else { 0.21 });
            let Some(s) = st.text(&all, Face::Serif, em) else { return };
            let radius = v.w * 0.42;
            let bend = if rnd(seed, 4) < 0.75 { 1.0 } else { -1.0f32 };
            let mut i = 0;
            for w in &c.words {
                let n = if s.glyphs.len() == 1 { 1 } else { w.text.chars().count() };
                for k in 0..n {
                    if i >= s.glyphs.len() {
                        break;
                    }
                    let b = born(w, k, n);
                    if t >= b {
                        let g = i;
                        let x = middle(&s, g) - s.advance * 0.5;
                        let at = |t: f64| {
                            let a = x / radius + 0.02 * (t * 1.1).sin() as f32;
                            let y = shift + bend * (radius * (1.0 - a.cos()) - s.advance.powi(2) / radius * 0.06);
                            let drop = em * 0.5 * (-(t - b).max(0.0) as f32 * 11.0).exp() * bend;
                            exit(t, pose(radius * a.sin(), y - drop).roll(a * bend), g as u32)
                        };
                        st.letter(&s, g, arrive(t, b), &at);
                    }
                    i += 1;
                }
                i += 1; // the space
                if s.glyphs.len() == 1 {
                    break;
                }
            }
            // Turning asterisks in the corners, or pictures if a word has one.
            let pic = c.words.iter().find_map(|w| pictures::find(&w.text));
            for (k, (x, y, size)) in [(-0.33, -0.30, 0.20), (-0.37, 0.27, 0.12), (0.33, 0.29, 0.25)].into_iter().enumerate() {
                let from = c.start + 0.06 * k as f64;
                let y = if half { y * 0.42 * v.h + shift } else { y * v.h };
                let (x, size) = (x * v.w, size * v.h * if half { 0.6 } else { 1.0 });
                if let Some(p) = pic {
                    pictures::draw(st, p, x, y, size * 0.9, [-0.2, 0.15, 0.2][k], from, c.end, pal.ink);
                } else if let Some(a) = st.sp.shape(Shape::Asterisk, size as u32) {
                    let at = move |t: f64| pose(x, y).scale((1.0 - ring(t - from, 8.0)).max(0.02)).roll((t - from) as f32 * 0.8 * if k == 1 { -1.0 } else { 1.0 });
                    if t > from {
                        st.whole(&a, look.alpha(1.0 - smooth(0.0, 0.15, after as f32)), &at);
                    }
                }
            }
        }
    }
}
