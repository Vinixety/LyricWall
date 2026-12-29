//! Big pop words: a small lead-in and one giant word, letter by letter. There
//! are six ways in, five ways out and two layouts, so it stays surprising.

use super::filler;
use crate::lyrics::{is_cjk, Line, Word};
use crate::pictures;
use crate::scene::*;
use crate::styles::LEAD;
use std::rc::Rc;

/// A small lead-in ("SHE DON'T") and the word that gets the spotlight.
#[derive(Clone, Debug)]
pub struct Shot {
    pub lead: Vec<Word>,
    pub big: Word,
    pub start: f64,
    pub end: f64,
}

pub fn shots(lines: &[Line]) -> Vec<Shot> {
    let mut out: Vec<Shot> = Vec::new();
    for line in lines {
        let mut cur: Vec<Word> = Vec::new();
        let n = line.words.len();
        for (i, w) in line.words.iter().enumerate() {
            cur.push(w.clone());
            let len = w.text.chars().count();
            let strong = !filler(&w.text) && (len >= 3 || w.text.chars().any(is_cjk));
            let long_enough = w.end - cur[0].start >= 0.7;
            // Avoid leaving one lonely filler word behind for its own shot.
            let strands = i + 2 == n && filler(&line.words[i + 1].text);
            if i + 1 == n || cur.len() >= 5 || (strong && long_enough && !strands) {
                let big = cur.pop().unwrap();
                out.push(Shot { start: cur.first().unwrap_or(&big).start - LEAD, lead: std::mem::take(&mut cur), end: 0.0, big });
            }
        }
    }
    for i in 0..out.len() {
        let hold = out[i].big.end + 1.6;
        out[i].end = out.get(i + 1).map_or(hold, |n| n.start.min(hold)).max(out[i].start + 0.05);
    }
    out
}

const EXIT: f64 = 0.26;

pub fn draw(st: &mut Stage, shots: &[Shot], seed: u32) {
    let i = shots.partition_point(|s| s.start <= st.t);
    for k in i.saturating_sub(2)..i {
        let s = &shots[k];
        if st.t < s.end + EXIT * 0.4 {
            shot(st, s, k as u32, seed);
        }
    }
}

fn shot(st: &mut Stage, s: &Shot, k: u32, plan: u32) {
    let v = st.v;
    let t = st.t;
    let seed = k ^ plan.rotate_left(9);
    let big_text = s.big.text.to_uppercase();
    let lead_text = s.lead.iter().map(|w| w.text.to_uppercase()).collect::<Vec<_>>().join(" ");
    let big_em = st.fit(&big_text, Face::Sans, v.w * 0.76, v.h * 0.48);
    let m = st.lively;
    let side = if rnd(seed, 1) < 0.65 { 1.0 } else { -1.0f32 };
    let yaw = (0.20 + 0.12 * rnd(seed, 3)) * side * (0.5 + 0.5 * m);
    // The near end of the word looks larger; it stays on the screen all the same.
    let (sin, cos) = (yaw.abs() + 0.05).sin_cos();
    let reach = v.w * 0.475;
    let widest = 2.0 * reach / (cos + reach * sin / (1.6 * v.h)) / 1.07;
    let big_em = big_em.min(st.fit_in(&big_text, Face::Sans, widest, f32::MAX));
    let lead_em = if lead_text.is_empty() { 0.0 } else { st.fit(&lead_text, Face::Sans, v.w * 0.62, (v.h * 0.17).min(big_em * 0.6)) };
    let Some(big) = st.text(&big_text, Face::Sans, big_em) else { return };
    let lead = if lead_text.is_empty() { None } else { st.text(&lead_text, Face::Sans, lead_em) };

    // Neighbouring shots always differ.
    let enter = (k * 5 + plan) % 6;
    let leave = (k * 3 + plan / 7) % 5;
    let below = rnd(seed, 5) < 0.3;
    let tilt = -(0.075 + 0.055 * rnd(seed, 2)) * side * (0.5 + 0.5 * m);
    let away = if k % 2 == 0 { -1.0 } else { 1.0f32 };
    let life = (s.end - s.start).max(0.3);
    let (sin, cos) = tilt.sin_cos();
    let out = move |t: f64| (((t - (s.end - EXIT * 0.6)) / EXIT).clamp(0.0, 1.0)) as f32;

    // Where a point on the flat poster ends up in the room at time `t`.
    let place = move |t: f64, x: f32, y: f32| -> [f32; 3] {
        let age = (t - s.start) as f32;
        let mut k = 1.0 + 0.045 * (age / life.max(2.0) as f32).min(1.5);
        let yaw = yaw + 0.05 * (age * 0.5).min(1.0) * side;
        let e = out(t).powi(3);
        let (mut dx, mut dy) = (0.0, 0.0);
        match leave {
            0 => dx = away * v.w * 1.7 * e,
            1 => dy = v.h * 1.5 * e,
            2 => k *= 1.0 + 2.4 * e,
            3 => k *= 1.0 - 0.8 * e,
            _ => {}
        }
        let (x, y) = ((x * cos - y * sin) * k, (x * sin + y * cos) * k);
        [x * yaw.cos() + dx, y + dy, -x * yaw.sin()]
    };
    let fade = if leave >= 2 { 1.0 - smooth(0.35, 1.0, out(t)) } else { 1.0 };

    // Lay out the two rows around the middle of the screen.
    let cap = 0.70;
    let gap = big_em * 0.24;
    let block = big_em * cap + if lead.is_some() { lead_em * cap + gap } else { 0.0 };
    let flip = if below { -1.0 } else { 1.0 };
    let big_y = (block * 0.5 - big_em * cap * 0.5) * flip;
    let lead_y = (-block * 0.5 + lead_em * cap * 0.5) * flip;
    let big_x = -big.advance * 0.5;
    let shift = 0.08 + if below { 0.6 } else { 0.0 } + 0.3 * rnd(seed, 4);
    let lead_x = lead.as_ref().map_or(0.0, |ld| big_x + (big.advance - ld.advance).max(-0.1 * v.w) * shift);

    // When each letter lands.
    let mut lead_at: Vec<f64> = Vec::new();
    for (n, w) in s.lead.iter().enumerate() {
        let c = w.text.to_uppercase().chars().count().max(1);
        let span = ((w.end - w.start) * 0.6).min(c as f64 * 0.055);
        if n > 0 {
            lead_at.push(w.start);
        }
        lead_at.extend((0..c).map(|i| w.start + span * i as f64 / c as f64));
    }
    let c = big.glyphs.len().max(1);
    let span = ((s.big.end - s.big.start) * 0.7).min(c as f64 * 0.075);
    let big_at: Vec<f64> = (0..c).map(|i| s.big.start + span * i as f64 / c as f64).collect();

    let pal = st.pal;
    let row = |st: &mut Stage, sprite: &Rc<Sprite>, x0: f32, y0: f32, em: f32, at: &[f64], ca: Rgba, cb: Rgba| {
        let n = sprite.glyphs.len();
        let blur = (em * 0.022).max(1.0).log2();
        for shadow in [true, false] {
            for (i, g) in sprite.glyphs.iter().enumerate() {
                let born = at.get(i).copied().unwrap_or(s.start + LEAD) - LEAD;
                let age = (t - born) as f32;
                if age <= 0.0 {
                    continue;
                }
                let alpha = smooth(0.0, 0.07, age) * fade;
                let gw = g.tex_w;
                let drop = if shadow { em * 0.055 } else { 0.0 };
                let mid = sprite.mid;
                let r = |salt: u32| rnd(seed ^ 77, i as u32 * 8 + salt) - 0.5;
                let (r1, r2, r3) = (r(1), r(2), r(3));
                let at = move |t: f64, x: f32, y: f32| -> [f32; 3] {
                    let a = (t - born).max(0.0);
                    let swing = ring(a, 13.0) * m;
                    let settle = (-a as f32 * 12.0).exp() * m;
                    let (mut z, mut wide, mut roll, mut dx, mut dy) = (1.0, 1.0, 0.0, 0.0, 0.0);
                    match enter {
                        // Slams in slightly too big, overshoots, then settles.
                        0 => (z, roll) = (1.0 + 0.75 * swing, r1 * 0.5 * settle),
                        // Falls from above and bounces.
                        1 => (dy, roll) = (-v.h * 0.45 * ring(a, 9.0) * m, r1 * 0.3 * settle),
                        // Swings up from below like a door on its corner.
                        2 => (dy, roll) = (v.h * 0.38 * settle, side * 1.1 * ring(a, 9.0) * m),
                        // Whips in from the side.
                        3 => dx = away * v.w * 0.45 * settle,
                        // Flips around like a sign.
                        4 => (wide, z) = ((std::f32::consts::FRAC_PI_2 * ring(a, 7.0) * m.min(1.0)).cos(), 1.0 + 0.2 * settle),
                        // Flies together from everywhere.
                        _ => (dx, dy, roll) = (r2 * v.w * 0.9 * settle, r3 * v.h * 1.1 * settle, r1 * 5.0 * settle),
                    }
                    if leave == 4 {
                        // The letters burst apart.
                        let e = out(t).powi(2);
                        dx += (r2 * 0.5 + (x0 + g.x) / v.w * 0.6) * v.w * e;
                        dy += r3 * v.h * 1.2 * e;
                        roll += r1 * 4.0 * e;
                    }
                    let (px, py) = ((x - gw * 0.5) * z * wide, (y - mid) * z);
                    let (px, py) = (px * roll.cos() - py * roll.sin(), px * roll.sin() + py * roll.cos());
                    place(t, x0 + g.x + gw * 0.5 + px + dx + drop, y0 + py + dy + drop * 1.3)
                };
                let (fa, fb) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
                let flash = (-age * 5.0).exp() * 0.8;
                let col = |f: f32| mix4(mix4(ca, cb, f), pal.spark, flash);
                let q = if shadow {
                    quad(&v, sprite, g, t, blur, alpha * 0.5, (pal.shadow, pal.shadow), &at)
                } else {
                    quad(&v, sprite, g, t, 0.0, alpha, (col(fa), col(fb)), &at)
                };
                st.out.extend(q);
            }
        }
    };
    if let Some(ld) = &lead {
        row(st, ld, lead_x, lead_y, lead_em, &lead_at, pal.lead, pal.lead);
    }
    row(st, &big, big_x, big_y, big_em, &big_at, pal.big_a, pal.big_b);

    // A little picture of the big word, if there is one, in the free corner.
    if let Some(p) = pictures::find(&s.big.text) {
        let right = big.advance * 0.5 - v.h * 0.05;
        let size = v.h * 0.17;
        let y = if below { big_y - big_em * 0.5 - size * 0.62 } else { big_y - big_em * 0.42 - size * 0.62 };
        let at = [place(t, right, y)[0], place(t, right, y)[1]];
        pictures::draw(st, p, at[0], at[1], size, 0.12 * side, s.big.start + 0.12, s.end - 0.1, pal.lead);
    }
}
