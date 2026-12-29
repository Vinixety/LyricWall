//! What happens while nobody sings: first the title and artist in big letters, then one
//! picture of the music until the singing starts again: sound bars, or a flight through
//! space. The next instrumental gets the other one.

use crate::lyrics::Break;
use crate::scene::*;
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    /// Equaliser bars with a reflection.
    Bars,
    /// Bars that stand around a circle.
    Ring,
    /// Flowing lines.
    Wave,
    Space,
}

pub struct Solo {
    pub kind: Kind,
    title: Vec<String>,
    pub start: f64,
    pub end: f64,
    /// How long the title shows at first. `None` = until the singing begins.
    first: Option<f64>,
}

/// The title comes back this often in very long instrumentals.
const AGAIN: f64 = 50.0;

impl Solo {
    /// `turn` counts the instrumentals of the song.
    pub fn new(b: &Break, title: &[String], turn: usize, seed: u32) -> Solo {
        let turn = turn + (seed & 1) as usize;
        let forms = [Kind::Bars, Kind::Ring, Kind::Wave];
        let kind = if turn % 2 == 0 { forms[(turn / 2 + (seed >> 1) as usize % 3) % 3] } else { Kind::Space };
        let first = if b.start <= 0.0 { 4.2 } else { 3.0 };
        // Too short for two things: the title may stay.
        let first = (b.end - b.start >= first + 2.2).then_some(first);
        Solo { kind, title: title.to_vec(), start: b.start, end: b.end, first }
    }

    /// When the title shows, counted from the start of the instrumental.
    fn shows(&self, t: f64) -> (f64, f64) {
        let round = ((t - self.start) / AGAIN).floor().max(0.0);
        if round > 0.0 && self.end - (self.start + round * AGAIN) > 8.0 {
            (self.start + round * AGAIN, self.start + round * AGAIN + 5.0)
        } else {
            (self.start, self.first.map_or(self.end, |f| self.start + f))
        }
    }
}

pub fn draw(st: &mut Stage, solo: &Solo, seed: u32) {
    let t = st.t;
    let (from, until) = solo.shows(t);
    let title = if solo.title.is_empty() { 0.0 } else { smooth(-0.2, 0.4, age(t, from)) * (1.0 - smooth(-0.55, 0.15, age(t, until))) };
    // The picture waits behind the title and then comes forward.
    let show = 1.0 - 0.80 * title;
    let grow = 0.72 + 0.28 * show;
    match solo.kind {
        Kind::Bars => bars(st, show, grow),
        Kind::Ring => circle(st, show, grow),
        Kind::Wave => wave(st, show, grow, seed),
        Kind::Space => space(st, show, seed),
    }
    if t < until + 0.5 {
        name(st, &solo.title, from, until, seed);
    }
}

fn unit(v: View) -> f32 {
    v.h.min(v.w * 0.72)
}

/// Colour from bass to treble.
fn shade(pal: &Palette, f: f32) -> Rgba {
    let [hot, _, cool] = pal.trio;
    mix4(hot, cool, smooth(0.05, 0.95, f))
}

fn bars(st: &mut Stage, show: f32, grow: f32) {
    const HALF: usize = 26;
    let (v, pal, s) = (st.v, st.pal, st.sound);
    let step = v.w * 0.86 / (HALF * 2) as f32;
    let (thick, tall) = (step * 0.56, unit(v) * 0.50 * grow);
    let floor = unit(v) * 0.20;
    let kick = 1.0 + 0.05 * s.beat;
    for i in 0..HALF * 2 {
        // Bass in the middle, treble at both ends.
        let side = i as f32 - (HALF as f32 - 0.5);
        let f = (side.abs() - 0.5) / (HALF - 1) as f32;
        let h = (s.at(f) * tall * kick).max(thick);
        let x = side * step;
        let col = shade(&pal, f);
        let top = mix4(col, pal.trio[1], 0.35 + 0.4 * s.at(f));
        // A glow, the bar, its reflection, and a cap that falls slowly.
        st.block(Fill::Round, thick * 1.7, h + thick, ink(col).alpha(0.20 * show * (0.4 + s.at(f))).soft(thick.log2().max(0.0)), &|_| pose(x, floor - h * 0.5));
        let half = h * 0.5;
        // Lying on its side, so that its colour can run from bottom to top.
        st.block(Fill::Round, h, thick, Look { alpha: show, soft: 0.0, col: (col, top) }, &|_| pose(x, floor - half).roll(-TAU / 4.0));
        let mirror = h * 0.34;
        st.block(Fill::Round, thick, mirror.max(thick * 0.6), ink(col).alpha(0.17 * show).soft(1.5), &|_| pose(x, floor + thick * 0.8 + mirror * 0.5));
        let cap = (s.peak(f) * tall * kick).max(thick) + thick * 0.75;
        st.block(Fill::Round, thick, thick * 0.34, ink(pal.trio[1]).alpha(0.85 * show), &|_| pose(x, floor - cap));
    }
}

fn circle(st: &mut Stage, show: f32, grow: f32) {
    const N: usize = 96;
    let (v, pal, s) = (st.v, st.pal, st.sound);
    let u = unit(v);
    let r = u * 0.205 * grow * (1.0 + 0.10 * s.level + 0.07 * s.beat);
    let spin = (s.travel * 0.10 % 1.0) as f32 * TAU;
    let thick = r * TAU / N as f32 * 0.52;
    for i in 0..N {
        // The same on both sides, so it looks like one shape.
        let f = i as f32 / N as f32;
        let q = (f * 4.0 % 2.0 - 1.0).abs();
        let len = u * (0.012 + 0.235 * s.at(q) * grow);
        let (sn, cs) = (f * TAU + spin).sin_cos();
        let mid = r + u * 0.018 + len * 0.5;
        let col = shade(&pal, q);
        let end = mix4(col, pal.trio[1], 0.6);
        st.block(Fill::Round, len.max(thick), thick, Look { alpha: show, soft: 0.0, col: (col, end) }, &|_| pose(cs * mid, sn * mid).roll(f * TAU + spin));
        let far = r + u * (0.018 + 0.012 + 0.235 * s.peak(q) * grow) + thick * 1.6;
        st.block(Fill::Disc, thick * 0.9, thick * 0.9, ink(pal.trio[1]).alpha(0.7 * show), &|_| pose(cs * far, sn * far));
    }
    let line: Vec<[f32; 2]> = (0..=72).map(|i| (i as f32 / 72.0 * TAU).sin_cos()).map(|(sn, cs)| [cs * r, sn * r]).collect();
    st.ribbon(&line, u * (0.004 + 0.004 * s.beat), u * 0.030, ink(mix4(pal.trio[0], pal.trio[1], 0.4)).alpha(show));
}

fn wave(st: &mut Stage, show: f32, grow: f32, seed: u32) {
    const N: usize = 132;
    let (v, pal, s) = (st.v, st.pal, st.sound);
    let u = unit(v);
    let go = s.travel;
    // The bands in eight groups, each driving a wave of its own length.
    let force: [f32; 8] = std::array::from_fn(|k| (0..4).map(|j| s.bands[k * 4 + j]).sum::<f32>() / 4.0);
    for (n, (col, a, core)) in [(pal.trio[2], 0.40, 0.0022), (pal.trio[0], 0.65, 0.0032), (pal.trio[1], 1.0, 0.0046)].into_iter().enumerate() {
        let late = n as f64 * 0.32;
        let pts: Vec<[f32; 2]> = (0..=N)
            .map(|i| {
                let x = i as f32 / N as f32 * 2.0 - 1.0;
                let hill = (x * std::f32::consts::FRAC_PI_2).cos().max(0.0).powi(2);
                let y: f32 = force
                    .iter()
                    .enumerate()
                    .map(|(k, f)| {
                        let k1 = k as f64;
                        let phase = (go * (2.6 + k1 * 0.9) * if k % 2 == 0 { 1.0 } else { -1.0 } + late * (1.0 + k1 * 0.2) + rnd(seed, 30 + k as u32) as f64 * 6.28) % std::f64::consts::TAU;
                        f * (x * (3.4 + k as f32 * 2.9) + phase as f32).sin() / (1.0 + k as f32 * 0.32)
                    })
                    .sum();
                [x * v.w * 0.54, y * hill * u * 0.27 * grow * (1.0 + 0.15 * s.beat)]
            })
            .collect();
        st.ribbon(&pts, u * core * (1.0 + 0.6 * s.beat), u * (0.022 + 0.02 * s.level), ink(col).alpha(a * show));
    }
}

fn space(st: &mut Stage, show: f32, seed: u32) {
    const N: u32 = 230;
    let (v, t, pal, s) = (st.v, st.t, st.pal, st.sound);
    let u = v.w.hypot(v.h) * 0.5;
    // We look around a little while we fly.
    let eye = [v.w * 0.07 * (t * 0.21).sin() as f32, v.h * 0.06 * (t * 0.27).cos() as f32];
    // Light far away: several soft discs on top of each other, so that no edge shows.
    for (k, bright) in [(1.0f32, 0.05), (0.66, 0.06), (0.40, 0.08), (0.20, 0.11), (0.08, 0.14)] {
        let glow = v.h * k * (0.95 + 0.30 * s.level + 0.12 * s.beat);
        let col = mix4(pal.trio[0], pal.trio[1], 0.7 * (1.0 - k));
        st.block(Fill::Disc, glow, glow, ink(col).alpha(bright * (0.6 + 0.8 * s.level) * show).soft((glow * 0.40).log2()), &|_| pose(eye[0], eye[1]));
    }
    let turn = (t * 0.035).sin() as f32 * 0.5;
    let trail = 0.018 + 0.085 * (s.speed() as f32) + 0.05 * s.beat;
    for i in 0..N {
        let r = |k: u32| rnd(seed ^ i.wrapping_mul(131), k);
        let pace = 0.16 + 0.14 * r(1) as f64;
        // 1 = far away, 0 = right in front of us.
        let z = 1.0 - ((r(2) as f64 + s.travel * pace).fract()) as f32;
        let (sn, cs) = (r(3) * TAU + turn).sin_cos();
        let off = 0.035 + 0.34 * r(4);
        let at = |z: f32| {
            let k = off * u / (0.035 + z);
            [eye[0] + cs * k, eye[1] + sn * k]
        };
        let (tip, tail) = (at(z), at((z + trail * (0.35 + 0.65 * r(5))).min(1.05)));
        let out = |p: [f32; 2]| p[0].abs() > v.w * 0.52 || p[1].abs() > v.h * 0.52;
        if out(tail) {
            continue;
        }
        let near = 1.0 - z;
        let col = if i % 5 == 0 { pal.trio[0] } else if i % 7 == 0 { pal.trio[2] } else { pal.trio[1] };
        let thick = v.h * (0.0011 + 0.0046 * near * near) * (0.6 + 0.7 * r(6));
        let bright = smooth(1.0, 0.72, z) * (0.35 + 0.65 * near) * show.max(0.35);
        let look = Look { alpha: bright, soft: 0.0, col: (clear(col, 0.0), mix4(col, pal.trio[1], 0.4 * near)) };
        // Two pieces, because the line gets wider towards us.
        let mid = [tail[0] + (tip[0] - tail[0]) * 0.5, tail[1] + (tip[1] - tail[1]) * 0.5];
        if (tip[0] - tail[0]).hypot(tip[1] - tail[1]) < v.h * 0.004 {
            st.block(Fill::Disc, thick * 1.6, thick * 1.6, ink(col).alpha(bright), &|_| pose(tip[0], tip[1]));
        } else {
            let half = Look { col: (look.col.0, clear(mix4(col, look.col.1, 0.5), 0.5)), ..look };
            st.ribbon(&[tail, mid], thick * 0.6, thick * 1.2, half);
            st.ribbon(&[mid, tip], thick, thick * 1.6, Look { col: (half.col.1, look.col.1), ..look });
        }
    }
}

/// Cuts a title into up to three rows so that it can be as large as possible.
fn rows(st: &mut Stage, text: &str, w: f32, h: f32) -> (Vec<String>, f32) {
    let words: Vec<&str> = text.split(' ').collect();
    let mut best = (vec![text.to_string()], st.fit_in(text, Face::Sans, w, h));
    for n in 2..=words.len().min(3) {
        // The narrowest width that gives n rows.
        let all = st.sp.measure(text, Face::Sans);
        for extra in 0..14 {
            let max = all / n as f32 * (1.0 + extra as f32 * 0.06);
            let mut r: Vec<String> = vec![String::new()];
            for w in &words {
                let l = r.last_mut().unwrap();
                let longer = if l.is_empty() { w.to_string() } else { format!("{l} {w}") };
                if !l.is_empty() && st.sp.measure(&longer, Face::Sans) > max {
                    r.push(w.to_string());
                } else {
                    *l = longer;
                }
            }
            if r.len() <= n {
                let widest = r.iter().map(|x| st.sp.measure(x, Face::Sans)).fold(0.2, f32::max);
                let em = (w / widest).min(h / (r.len() as f32 * 0.98));
                if em > best.1 * 1.12 {
                    best = (r, em);
                }
                break;
            }
        }
    }
    best
}

fn name(st: &mut Stage, title: &[String], from: f64, until: f64, seed: u32) {
    let (v, t, pal) = (st.v, st.t, st.pal);
    let Some(big) = title.first() else { return };
    let (lines, em) = rows(st, big, v.w * 0.84, v.h * 0.44);
    let pitch = em * 0.98;
    let artist = title.get(1);
    let small = artist.map_or(0.0, |a| st.fit_in(a, Face::Sans, v.w * 0.60, (em * 0.34).clamp(v.h * 0.045, v.h * 0.085)));
    let block = lines.len() as f32 * pitch + small * 1.7;
    let top = -block * 0.5;
    let lean = 0.05 * (rnd(seed, 21) - 0.5);
    let beat = 1.0 + 0.035 * st.sound.beat;
    let mut born = from + 0.10;
    let slow = move |t: f64| 1.0 + 0.012 * age(t, from).max(0.0);
    let mut row = |st: &mut Stage, text: &str, em: f32, y: f32, col: (Rgba, Rgba), step: f64, k: u32| {
        let Some(s) = st.text(text, Face::Sans, em) else { return };
        let n = s.glyphs.len();
        let step = step.min(0.9 / n as f64);
        for g in 0..n {
            let b = born + step * g as f64;
            // The letters leave in the order in which they came, past the viewer.
            let leaves = until - 0.30 + 0.25 * g as f64 / n as f64;
            if t < b || t > leaves + 0.34 {
                continue;
            }
            let x = middle(&s, g) - s.advance * 0.5;
            let way = if (g as u32 + k) % 2 == 0 { 1.0 } else { -1.0f32 };
            let at = move |t: f64| {
                let e = 1.0 - ease(t, b, 0.55);
                let o = smooth(0.0, 0.34, age(t, leaves));
                let (sn, cs) = lean.sin_cos();
                let k = beat * slow(t) * (1.0 + 1.5 * o * o);
                let (px, py) = (x * k, y * k + em * 1.5 * e * e * way);
                pose(px * cs - py * sn, px * sn + py * cs).scale(k * (1.0 - 0.45 * e)).roll(lean + 0.9 * e * way)
            };
            let o = smooth(0.0, 0.34, age(t, leaves));
            let look = Look { alpha: smooth(0.0, 0.16, age(t, b)) * (1.0 - o), soft: 3.0 * (1.0 - smooth(0.0, 0.24, age(t, b))) + 4.0 * o, col };
            st.letter(&s, g, look, &at);
        }
        born += step * n as f64 * 0.7;
    };
    for (i, l) in lines.iter().enumerate() {
        row(st, l, em, top + (i as f32 + 0.5) * pitch, (pal.big_a, pal.big_b), 0.045, i as u32);
    }
    if let Some(a) = artist {
        row(st, a, small, top + lines.len() as f32 * pitch + small * 1.05, (pal.lead, pal.lead), 0.030, 7);
    }
    // Who made the lyrics.
    if let Some(c) = title.get(2) {
        let em = st.fit_in(c, Face::Sans, v.w * 0.60, v.h * 0.022);
        row(st, c, em, v.h * 0.40, (pal.lead, pal.lead), 0.012, 8);
    }
}
