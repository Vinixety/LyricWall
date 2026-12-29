//! Constellations: every word is a star, and a thin line joins it to the one before, so
//! the lyrics draw a picture in the sky. Strong words are big before they settle.

use super::{chunks, filler};
use crate::lyrics::{Line, Word};
use crate::raster::Shape;
use crate::scene::*;
use std::f32::consts::TAU;

/// Words that are on the screen together.
pub struct Sky {
    pub words: Vec<Word>,
    /// These are written large.
    strong: Vec<bool>,
}

/// Divides the words into skies.
pub fn skies(lines: &[Line], seed: u32) -> Vec<Sky> {
    let skies = divide(lines);
    let ends: Vec<f64> = (0..skies.len()).map(|i| end(&skies[i], skies.get(i + 1).map(|s| s.as_slice()))).collect();
    let strong = |i: usize, words: &[Word]| {
        let mut since = 3;
        let mut strong = |(k, w): (usize, &Word)| {
            let next = words.get(k + 1).map_or(f64::MAX, |n| n.start - EARLY);
            let long = next.min(ends[i]) - (w.start - EARLY) > 0.42;
            let s = w.text.chars().count() >= 4 && w.text.split(' ').any(|w| !filler(w)) && long && since >= 3 && rnd(own(seed, i), 60 + k as u32) < 0.75;
            since = if s { 0 } else { since + 1 };
            s
        };
        words.iter().enumerate().map(&mut strong).collect()
    };
    skies.into_iter().enumerate().map(|(i, words)| Sky { strong: strong(i, &words), words }).collect()
}

fn own(seed: u32, i: usize) -> u32 {
    seed ^ (i as u32).rotate_left(17)
}

/// When a sky makes room for the next one.
fn end(words: &[Word], next: Option<&[Word]>) -> f64 {
    next.map_or(f64::MAX, |s| s[0].start - EARLY).min(words.last().unwrap().end + 3.0)
}

fn divide(lines: &[Line]) -> Vec<Vec<Word>> {
    const MOST: usize = 13;
    let mut out: Vec<Vec<Word>> = vec![vec![]];
    for l in lines {
        let words = chunks(std::slice::from_ref(l), 0.26);
        for (i, w) in words.iter().enumerate() {
            let sky = out.last().unwrap();
            // A new sky for a new line, unless this one is still quite empty.
            if sky.len() >= MOST || (i == 0 && sky.len() + words.len() > MOST && sky.len() >= 4) {
                out.push(vec![]);
            }
            out.last_mut().unwrap().push(w.clone());
        }
    }
    out.retain(|s| !s.is_empty());
    out
}

/// Where the stars are: not too far from the last one, and away from all others.
fn places(n: usize, v: View, seed: u32) -> Vec<[f32; 2]> {
    let unit = v.h.min(v.w * 0.8);
    let (bx, by) = (v.w * 0.385, v.h * 0.315);
    let mut out: Vec<[f32; 2]> = Vec::with_capacity(n);
    for i in 0..n {
        let r = |k: u32| rnd(seed ^ (i as u32 + 1).wrapping_mul(977), k);
        if i == 0 {
            out.push([bx * 1.2 * (r(1) - 0.5), by * 1.0 * (r(2) - 0.5)]);
            continue;
        }
        let last = out[i - 1];
        let mut best = ([0.0, 0.0], f32::MIN);
        for k in 0..36 {
            let (a, d) = (r(k * 3 + 10) * TAU, unit * (0.19 + 0.24 * r(k * 3 + 11)));
            let p = [last[0] + a.cos() * d * 1.25, last[1] + a.sin() * d];
            let (ox, oy) = ((p[0].abs() - bx).max(0.0), (p[1].abs() - by).max(0.0));
            // Labels are wide, so neighbours need more room sideways.
            let gap = out.iter().map(|q| ((p[0] - q[0]) / 1.55).hypot(p[1] - q[1])).fold(f32::MAX, f32::min);
            let score = gap.min(unit * 0.17) + unit * 0.03 * r(k * 3 + 12) - 20.0 * (ox + oy);
            if score > best.1 {
                best = (p, score);
            }
        }
        out.push([best.0[0].clamp(-bx, bx), best.0[1].clamp(-by, by)]);
    }
    out
}

const EARLY: f64 = super::LEAD;

pub fn draw(st: &mut Stage, skies: &[Sky], seed: u32) {
    let n = skies.partition_point(|s| s.words[0].start - EARLY <= st.t);
    for i in n.saturating_sub(2)..n {
        let end = end(&skies[i].words, skies.get(i + 1).map(|s| s.words.as_slice()));
        if st.t < end + 0.4 {
            sky(st, &skies[i], end, own(seed, i));
        }
    }
}

fn sky(st: &mut Stage, Sky { words, strong }: &Sky, end: f64, seed: u32) {
    let (v, t) = (st.v, st.t);
    let unit = v.h.min(v.w * 0.8);
    let [hot, pale, _] = st.pal.trio;
    let begin = words[0].start - EARLY;
    let at = places(words.len(), v, seed);
    let gone = smooth(0.0, 0.38, age(t, end));
    // The whole sky drifts a little, and floats away at the end.
    let m = st.lively;
    let turn = 0.05 * (rnd(seed, 3) - 0.5) * m;
    let view = move |t: f64, p: [f32; 2]| -> [f32; 2] {
        let a = age(t, begin);
        let e = smooth(0.0, 0.38, age(t, end));
        let k = 1.05 - 0.006 * a.clamp(0.0, 14.0) + 0.22 * e;
        let (s, c) = (turn * (a * 0.25).sin()).sin_cos();
        [(p[0] * c - p[1] * s) * k + unit * 0.006 * (a * 0.5).sin(), (p[0] * s + p[1] * c) * k + unit * 0.006 * (a * 0.37).cos()]
    };
    let shown = words.partition_point(|w| w.start - EARLY <= t);
    let star = st.sp.shape(Shape::Spark, (unit * 0.075) as u32);
    let thin = (unit * 0.0016).max(1.2);

    // Lines first, so that everything else lies on top.
    for i in 1..shown {
        let e = ease(t, words[i].start - EARLY, 0.24);
        let (a, b) = (view(t, at[i - 1]), view(t, at[i]));
        let tip = [a[0] + (b[0] - a[0]) * e, a[1] + (b[1] - a[1]) * e];
        let fresh = 1.0 - smooth(0.2, 1.4, words.get(i + 1).map_or(0.0, |n| age(t, n.start)).max(0.0));
        let col = mix4(mix4(hot, pale, 0.35), pale, fresh);
        st.ribbon(&[a, tip], thin * (1.0 + 0.5 * fresh), unit * 0.005, ink(col).alpha((0.42 + 0.50 * fresh) * (1.0 - gone)));
    }
    for (i, w) in words.iter().enumerate().take(shown) {
        let from = w.start - EARLY;
        let next = words.get(i + 1).map_or(f64::MAX, |n| n.start - EARLY);
        let strong = strong[i];

        let land = from + if i > 0 { 0.16 } else { 0.0 };
        let p = at[i];
        if let (Some(s), true) = (&star, t > land) {
            let size = if strong { 1.0 } else { 0.62 };
            let pop = move |t: f64| (1.0 - ring(t - land, 9.0)).max(0.0);
            let twinkle = move |t: f64| 1.0 + 0.14 * m * (t * 2.3 + i as f64 * 1.9).sin() as f32;
            let place = move |t: f64| {
                let [x, y] = view(t, p);
                pose(x, y).scale(size * pop(t) * twinkle(t))
            };
            st.letter(s, 0, ink(hot).alpha(0.5 * (1.0 - gone)).soft(3.6), &move |t| place(t).scale(1.5));
            st.letter(s, 0, ink(pale).alpha(1.0 - gone), &place);
        }

        // The word: big (or at least readable), then a small label beside its star.
        let label = unit * 0.034 * st.size;
        let full = if strong { st.fit(&w.text, Face::Sans, v.w * 0.42, unit * 0.150) } else { st.fit(&w.text, Face::Sans, v.w * 0.30, unit * 0.066) };
        let rest = if strong { label * 1.45 } else { label };
        let Some(s) = st.sp.sprite(&w.text, Face::Sans, full as u32, false) else { continue };
        // On the side where the line does not leave.
        let next_y = at.get(i + 1).map_or(p[1] - 1.0, |n| n[1]);
        let mut side = if next_y > p[1] { -1.0 } else { 1.0f32 };
        if p[1] * side > v.h * 0.27 {
            side = -side;
        }
        let shrink = move |t: f64| ease(t, next, 0.34);
        let half = s.advance * 0.5;
        let place = move |t: f64| {
            let k = 1.0 + (rest / full - 1.0) * shrink(t);
            let [x, y] = view(t, p);
            let room = (v.w * 0.485 - half * k).max(0.0);
            pose(x.clamp(-room, room), y + side * (unit * 0.026 + full * k * 0.52)).scale(k * (0.82 + 0.18 * ease(t, from, 0.16)))
        };
        let settled = shrink(t);
        let col = mix4(mix4(pale, hot, 0.15), mix4(pale, hot, 0.45), settled);
        let alpha = smooth(0.0, 0.10, age(t, from)) * (1.0 - 0.28 * settled) * (1.0 - gone);
        if settled < 0.9 {
            st.letter(&s, 0, ink(hot).alpha(0.40 * alpha * (1.0 - settled)).soft(4.4), &place);
        }
        st.letter(&s, 0, Look { alpha, soft: 2.5 * (1.0 - smooth(0.0, 0.14, age(t, from))), col: (col, col) }, &place);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stars_keep_their_distance() {
        for (w, h) in [(2560.0, 1440.0), (3440.0, 1440.0), (1080.0, 1920.0)] {
            let unit = f32::min(h, w * 0.8);
            for seed in 0..60 {
                let p = places(13, View { w, h }, seed * 7919);
                for (i, a) in p.iter().enumerate() {
                    assert!(a[0].abs() < w * 0.4 && a[1].abs() < h * 0.33, "{seed}: {a:?}");
                    for b in &p[..i] {
                        assert!(((a[0] - b[0]) / 1.55).hypot(a[1] - b[1]) > unit * 0.055, "{seed} {w}x{h}: {a:?} {b:?}");
                    }
                }
            }
        }
    }
}
