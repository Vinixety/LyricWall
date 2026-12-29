//! Typewriter: lines are typed out with a cursor, while doodles play around them:
//! dots that burst into stars, handwritten echoes, scribbled circles and more.

use super::filler;
use crate::lyrics::Line;
use crate::pictures;
use crate::raster::Shape;
use crate::scene::*;
use crate::styles::LEAD;
use std::f32::consts::TAU;

/// Slant of the letters.
const LEAN: f32 = 0.14;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Doodle {
    Ring,
    Echo,
    Scribble,
    Rays,
    Marker,
    Corner,
    Underline,
}

/// Sets of doodles that look good together.
const SETS: [&[Doodle]; 7] = [
    &[Doodle::Ring],
    &[Doodle::Echo, Doodle::Rays, Doodle::Corner],
    &[Doodle::Marker, Doodle::Corner],
    &[Doodle::Scribble, Doodle::Rays],
    &[Doodle::Echo, Doodle::Scribble],
    &[Doodle::Underline, Doodle::Corner, Doodle::Rays],
    &[Doodle::Ring, Doodle::Marker],
];

struct Placed {
    x: f32,
    y: f32,
    w: f32,
}

pub fn draw(st: &mut Stage, lines: &[Line], seed: u32) {
    let now = lines.partition_point(|l| l.words[0].start - LEAD <= st.t);
    for i in now.saturating_sub(2)..now {
        let end = lines.get(i + 1).map_or(f64::MAX, |l| l.words[0].start - LEAD).min(lines[i].words.last().unwrap().end + 2.4);
        if st.t < end + 0.25 {
            line(st, &lines[i], end, i as u32, seed);
        }
    }
}

fn line(st: &mut Stage, l: &Line, end: f64, k: u32, plan: u32) {
    let (v, t, pal) = (st.v, st.t, st.pal);
    let seed = k ^ plan.rotate_left(5);
    let begin = l.words[0].start - LEAD;
    let set = SETS[(k as usize + plan as usize) % SETS.len()];
    let has = |d: Doodle| set.contains(&d);

    // Break into rows, making the text smaller if there are too many.
    let ring = has(Doodle::Ring);
    let max_w = v.w * if ring { 0.58 } else { 0.74 };
    let mut em = v.h * if ring { 0.125 } else { 0.155 };
    let mut rows: Vec<Vec<Placed>>;
    loop {
        rows = vec![vec![]];
        let mut x = 0.0;
        for w in &l.words {
            let n = st.sp.measure(&w.text, Face::Sans) * em;
            if x > 0.0 && x + n > max_w {
                rows.push(vec![]);
                x = 0.0;
            }
            rows.last_mut().unwrap().push(Placed { x, y: 0.0, w: n });
            x += n + em * 0.30;
        }
        let widest = rows.iter().map(|r| r.last().map_or(0.0, |p| p.x + p.w)).fold(0.0, f32::max);
        if (rows.len() <= if ring { 2 } else { 3 } && widest <= max_w) || em < v.h * 0.05 {
            break;
        }
        em *= 0.88;
    }
    let pitch = em * 1.18;
    let count = rows.len() as f32;
    for (r, row) in rows.iter_mut().enumerate() {
        let w = row.last().map_or(0.0, |p| p.x + p.w);
        for p in row {
            p.x -= w * 0.5;
            p.y = (r as f32 - (count - 1.0) * 0.5) * pitch;
        }
    }
    let words: Vec<Placed> = rows.into_iter().flatten().collect();
    let wide = words.iter().fold(0f32, |m, p| m.max(p.x + p.w));
    // Out of the way before the next line begins.
    let gone = 1.0 - smooth(-0.05, 0.06, (t - end) as f32);
    let lift = move |t: f64| -v.h * 0.10 * smooth(-0.07, 0.10, (t - end) as f32);
    let typed = l.words.partition_point(|w| w.start - LEAD <= t);
    let cur = typed.saturating_sub(1);

    // The word that gets the special treatment: the last strong one.
    let star = (0..l.words.len()).rev().find(|&i| !filler(&l.words[i].text)).unwrap_or(l.words.len() - 1);
    let (sp, sw) = (&words[star], &l.words[star]);
    let done = sw.end.max(sw.start + 0.25);

    // ---- behind the text
    if has(Doodle::Corner) {
        if let Some(s) = st.sp.shape(Shape::Spark, (v.h * 0.95) as u32) {
            let side = if rnd(seed, 1) < 0.6 { -1.0 } else { 1.0f32 };
            let at = move |t: f64| {
                let e = 1.0 - ring_out(t - begin, 6.0);
                pose(side * v.w * 0.52, v.h * 0.08).scale(e * (1.0 + 0.04 * (t * 1.7).sin() as f32)).roll(0.08 * (t * 0.8).sin() as f32)
            };
            st.whole(&s, Look { alpha: 0.9 * gone, soft: 0.0, col: (pal.panel, mix4(pal.panel, pal.light[3], 0.6)) }, &at);
        }
    }
    if has(Doodle::Marker) {
        let e = ease(t, done - 0.1, 0.35);
        if e > 0.0 {
            let (x, y, w, h) = (sp.x - em * 0.12, sp.y, (sp.w + em * 0.24) * e, em * 0.84);
            let at = move |t: f64| Pose { skew: LEAN, ..pose(x + w * 0.5, y + lift(t)) }.roll(-0.012);
            st.block(Fill::Solid, w, h, ink(pal.panel).alpha(gone), &at);
        }
    }
    if has(Doodle::Echo) && typed > 0 && l.words[cur].text.chars().count() >= 3 {
        let w = &l.words[cur];
        let p = &words[cur];
        let next = l.words.get(cur + 1).map_or(end, |n| n.start);
        let a = smooth(0.0, 0.12, age(t, w.start)) * (1.0 - smooth(0.7, 1.2, age(t, w.start)).max(smooth(-0.1, 0.02, age(t, next)))) * gone;
        for (dy, size, al, soft) in [(-0.26, 0.24, 0.30, 2.2), (0.20, 0.13, 0.85, 0.0)] {
            let e = v.h * size;
            if let Some(s) = st.sp.sprite(&w.text.to_lowercase(), Face::Script, e as u32, false) {
                let room = (v.w * 0.48 - s.advance * 0.5).max(0.0);
                let x = (p.x + p.w * 0.5 + v.w * 0.02).clamp(-room, room);
                let y = v.h * dy + if dy < 0.0 { -(count - 1.0) * pitch * 0.4 } else { (count - 1.0) * pitch * 0.4 };
                let from = w.start;
                st.letter(&s, 0, ink(pal.ink).alpha(al * a).soft(soft), &move |t| pose(x + v.w * 0.02 * age(t, from), y));
            }
        }
    }

    // ---- text
    for (i, (w, p)) in l.words.iter().zip(&words).enumerate() {
        if i >= typed {
            break;
        }
        let Some(s) = st.text(&w.text, Face::Sans, em) else { continue };
        let n = s.glyphs.len();
        let span = ((w.end - w.start) * 0.7).min(n as f64 * 0.05);
        let col = if i == cur { mix4(pal.ink2, pal.ink, smooth(0.0, 0.3, age(t, w.end + 0.5))) } else { pal.ink };
        let mut head = p.x;
        for g in 0..n {
            let b = w.start - LEAD + span * g as f64 / n as f64;
            if t < b {
                break;
            }
            let x = p.x + middle(&s, g);
            head = p.x + s.glyphs.get(g + 1).map_or(s.advance, |_| (middle(&s, g) + middle(&s, g + 1)) * 0.5);
            let y = p.y;
            let at = move |t: f64| Pose { skew: LEAN, ..pose(x, y + lift(t)) };
            st.letter(&s, g, ink(col).alpha(gone * smooth(0.0, 0.02, age(t, b))), &at);
        }
        if i == cur {
            // A solid block runs ahead while typing, then a thin blinking line waits.
            let busy = t < w.start - LEAD + span;
            let y = p.y;
            if busy {
                let bw = (p.x + p.w - head).min(em * 0.9).max(em * 0.12);
                let at = move |_: f64| Pose { skew: LEAN, ..pose(head + bw * 0.5, y) };
                st.block(Fill::Solid, bw, em * 0.74, ink(pal.ink).alpha(gone), &at);
            } else if (t * 1.6).fract() < 0.6 {
                let at = move |t: f64| Pose { skew: LEAN, ..pose(p.x + p.w + em * 0.12, y + lift(t)) };
                st.block(Fill::Solid, (em * 0.028).max(1.5), em * 0.86, ink(pal.ink).alpha(gone * 0.8), &at);
            }
        }
    }

    // ---- in front of the text
    let line_w = (v.h * 0.0034).max(1.5);
    if has(Doodle::Scribble) && t > done {
        let e = ease(t, done, 0.55);
        let (rx, ry) = (sp.w * 0.5 + em * 0.42, em * 0.66);
        let (cx, cy) = (sp.x + sp.w * 0.5, sp.y + lift(t));
        let steps = (110.0 * e) as usize;
        let wob = rnd(seed, 6) * TAU;
        let pts: Vec<[f32; 2]> = (0..=steps)
            .map(|i| {
                let f = i as f32 / 110.0;
                let a = f * TAU * 2.25 - 2.4;
                let r = 1.0 + 0.10 * (f - 0.5) + 0.035 * (a * 1.5 + wob).sin();
                [cx + rx * r * a.cos(), cy + ry * r * (a + 0.12).sin()]
            })
            .collect();
        st.stroke(&pts, line_w, ink(pal.ink).alpha(gone));
    }
    if has(Doodle::Underline) && t > done {
        let e = ease(t, done, 0.4);
        let steps = (40.0 * e) as usize;
        let y = sp.y + em * 0.56 + lift(t);
        let pts: Vec<[f32; 2]> =
            (0..=steps).map(|i| i as f32 / 40.0).map(|f| [sp.x - em * 0.1 + (sp.w + em * 0.2) * f, y + em * 0.07 * (f * 22.0).sin() - em * 0.05 * f]).collect();
        st.stroke(&pts, line_w * 2.2, ink(pal.ink2).alpha(gone));
    }
    if has(Doodle::Rays) {
        for i in 0..11 {
            let a = (i as f32 + 0.6 * rnd(seed, i + 30)) / 11.0 * TAU;
            let from = begin + 0.25 + 0.5 * rnd(seed, i + 50) as f64;
            // Each stroke darts outwards, over and over.
            let u = ((t - from) * 0.75).max(0.0);
            let f = u.fract() as f32;
            let (r0, r1) = (1.0 + 0.30 * smooth(0.25, 1.0, f), 1.0 + 0.30 * smooth(0.0, 0.6, f));
            if t < from || r1 - r0 < 0.004 {
                continue;
            }
            let dir = [a.cos() * v.w * 0.36, a.sin() * v.h * 0.34];
            let bow = 0.03 * (rnd(seed, i + 70) - 0.5);
            let mid = (r0 + r1) * 0.5;
            let pts = [[dir[0] * r0, dir[1] * r0], [dir[0] * mid - dir[1] * bow, dir[1] * mid + dir[0] * bow], [dir[0] * r1, dir[1] * r1]];
            st.stroke(&pts, line_w, ink(if i % 3 == 0 { pal.ink2 } else { pal.ink }).alpha(gone));
        }
    }
    if ring {
        orbit(st, l, begin, begin + ((end - begin) * 0.42).min(1.7), gone, seed);
    }
    // A picture of the special word next to the text.
    if !ring {
        if let Some((i, p)) = (0..typed).rev().find_map(|i| Some((i, pictures::find(&l.words[i].text)?))) {
            let size = v.h * 0.15;
            let x = (wide + size * 0.9).min(v.w * 0.5 - size * 0.65);
            pictures::draw(st, p, x, -(count - 1.0) * pitch * 0.5 - em * 0.25, size, 0.18, l.words[i].start, end, pal.ink2);
        }
    }
}

fn ring_out(a: f64, speed: f32) -> f32 {
    if a <= 0.0 { 1.0 } else { ring(a, speed) }
}

/// Dots in an oval that burst into stars (or pictures) one after the other.
fn orbit(st: &mut Stage, l: &crate::lyrics::Line, begin: f64, burst: f64, gone: f32, seed: u32) {
    const N: usize = 16;
    let (v, t, pal) = (st.v, st.t, st.pal);
    let first = (rnd(seed, 8) * N as f32) as usize;
    let place = move |t: f64, i: usize| -> (f32, f32, f32) {
        let a = i as f32 / N as f32 * TAU + 0.10 * (t - begin) as f32;
        // Nearer (lower) ones are larger, as if the ring lay flat.
        (v.w * 0.41 * a.cos(), v.h * 0.35 * a.sin(), 0.82 + 0.30 * a.sin())
    };
    let pic = l.words.iter().rev().find_map(|w| pictures::find(&w.text));
    for i in 0..N {
        let order = (i + N - first) % N;
        let when = burst + order as f64 * 0.032;
        let show = begin + 0.02 * order as f64;
        if t < show {
            continue;
        }
        let small = ease(t, show, 0.2) * (1.0 - ease(t, when, 0.10));
        if small > 0.01 {
            let r = v.h * 0.026;
            st.block(Fill::Disc, r, r, ink(pal.ink).alpha(gone), &move |t| {
                let (x, y, k) = place(t, i);
                pose(x, y).scale(k * small)
            });
        }
        if t > when {
            let grow = move |t: f64| (1.0 - ring(t - when, 7.0)).max(0.02);
            let spin = move |t: f64| 0.22 * (t * 1.3 + i as f64 * 1.7).sin() as f32;
            let size = v.h * 0.125;
            if let Some(p) = pic {
                let Some(s) = st.sp.sprite(&p.to_string(), Face::Picture, (size * 0.8) as u32, false) else { continue };
                let col = if i % 2 == 0 { pal.ink } else { pal.ink2 };
                st.letter(&s, 0, ink(col).alpha(gone), &move |t| {
                    let (x, y, k) = place(t, i);
                    pose(x, y).scale(k * grow(t)).roll(spin(t))
                });
            } else if let Some(s) = st.sp.shape(Shape::Star, size as u32) {
                for (k2, col) in [(1.0, pal.ink2), (0.78, pal.panel)] {
                    st.whole(&s, ink(col).alpha(gone), &move |t| {
                        let (x, y, k) = place(t, i);
                        pose(x, y).scale(k * k2 * grow(t)).roll(spin(t))
                    });
                }
            }
        }
    }
    // A little drop runs along the ring until the stars take over.
    if t > begin + 0.3 && t < burst + 0.6 {
        let go = move |t: f64| {
            let a = (first as f32 / N as f32) * TAU - 1.9 * (burst - t) as f32;
            pose(v.w * 0.36 * a.cos(), v.h * 0.27 * a.sin())
        };
        let r = v.h * 0.020;
        let a = smooth(0.3, 0.5, age(t, begin)) * (1.0 - smooth(0.3, 0.6, age(t, burst)));
        for k in 0..5 {
            let f = 1.0 - k as f32 * 0.17;
            st.block(Fill::Disc, r * f, r * f, ink(pal.ink2).alpha(a * f * gone), &move |t| go(t - k as f64 * 0.018));
        }
    }
}
