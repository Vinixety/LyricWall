//! Ad-libs: small words beside the lyrics that come in many ways, each time another one.
//! They look for a free place next to the main words and stay there.

use super::{Back, LEAD};
use crate::lyrics::{Line, Word};
use crate::raster::Shape;
use crate::scene::*;
use std::f32::consts::{FRAC_PI_2, TAU};
use std::rc::Rc;

/// The ways an ad-lib can appear.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Way {
    /// A little crooked, pops in and sways.
    Tilt,
    /// Standing up along the edge of the screen.
    Upright,
    /// A speech bubble.
    Bubble,
    /// Repeats itself towards the edge, smaller each time.
    Echo,
    /// Slammed on like a rubber stamp.
    Stamp,
    /// Letters that hop.
    Hop,
    /// A strip of tape that comes in from the edge.
    Tape,
    /// A sticky note, written by hand.
    Note,
    /// On a small bow.
    Arc,
    /// With rays around it.
    Shout,
    /// A sign that swings on two strings.
    Sign,
}

impl Way {
    pub const ALL: [Way; 11] = [Way::Tilt, Way::Bubble, Way::Upright, Way::Echo, Way::Stamp, Way::Hop, Way::Tape, Way::Note, Way::Arc, Way::Shout, Way::Sign];

    /// It has a ground of its own, so it can be read on top of anything.
    fn plate(self) -> bool {
        matches!(self, Way::Bubble | Way::Tape | Way::Note | Way::Sign)
    }

    /// Longer texts than this do not suit it.
    fn most(self) -> usize {
        match self {
            Way::Hop | Way::Echo | Way::Arc => 12,
            Way::Upright | Way::Stamp | Way::Shout => 15,
            Way::Sign | Way::Tape => 22,
            _ => usize::MAX,
        }
    }
}

pub struct Aside {
    pub words: Vec<Word>,
    pub start: f64,
    pub end: f64,
    pub way: Way,
    seed: u32,
}

/// How long it stays after the last word, and at least.
const STAY: f64 = 0.8;
const LEAST: f64 = 1.3;
const LEAVE: f64 = 0.28;

pub fn asides(lines: &[Line], seed: u32) -> Vec<Aside> {
    let mut out: Vec<Aside> = Vec::new();
    let mut bag: Vec<Way> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let long = l.text().chars().count();
        let own = seed ^ (i as u32 + 1).wrapping_mul(0x9E37_79B9);
        let last = out.last().map(|a| a.way);
        // Every way comes by before one comes again.
        if bag.len() <= 4 {
            let mut more: Vec<Way> = Way::ALL.into_iter().filter(|w| !bag.contains(w)).collect();
            for i in (1..more.len()).rev() {
                more.swap(i, (rnd(own, 20 + i as u32) * (i + 1) as f32) as usize % (i + 1));
            }
            bag.extend(more);
        }
        let pick = bag.iter().position(|w| long <= w.most() && Some(*w) != last).unwrap_or(0);
        let way = bag.remove(pick);
        let start = l.words[0].start - LEAD;
        let end = (l.words.last().unwrap().end + STAY).max(start + LEAST);
        out.push(Aside { words: l.words.clone(), start, end, way, seed: own });
    }
    // Never more than two at once.
    for i in 0..out.len() {
        if let Some(n) = out.get(i + 2) {
            out[i].end = out[i].end.min(n.start).max(out[i].start + 0.2);
        }
    }
    out
}

/// Where an ad-lib is: its middle, the size of its letters, and which side.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    pub em: f32,
    pub w: f32,
    pub h: f32,
    pub side: f32,
    pub way: Way,
}

impl Spot {
    pub fn rect(&self) -> [f32; 4] {
        [self.x - self.w * 0.5, self.y - self.h * 0.5, self.x + self.w * 0.5, self.y + self.h * 0.5]
    }
}

/// Which words are in which row, where their middles are, and how large it all is, in
/// letter heights.
struct Block {
    at: Vec<[f32; 2]>,
    w: f32,
    h: f32,
}

const PITCH: f32 = 1.02;

fn face(way: Way) -> Face {
    if way == Way::Note { Face::Script } else { Face::Sans }
}

/// The word as it is shown.
fn shown(way: Way, w: &Word) -> String {
    if way == Way::Stamp { w.text.to_uppercase() } else { w.text.clone() }
}

fn block(sp: &mut dyn Sprites, a: &Aside, way: Way) -> Block {
    let wide: Vec<f32> = a.words.iter().map(|w| sp.measure(&shown(way, w), face(way))).collect();
    let space = 0.27;
    let all: f32 = wide.iter().sum::<f32>() + space * (wide.len() - 1) as f32;
    // One row, or up to four for long ones.
    let rows = if matches!(way, Way::Upright | Way::Tape | Way::Arc | Way::Hop | Way::Echo) { 1.0 } else { (all / 5.2).ceil().clamp(1.0, 4.0) };
    let most = all / rows * 1.12;
    let mut at: Vec<[f32; 2]> = Vec::new();
    let (mut x, mut row, mut widest) = (0.0f32, 0, 0.0f32);
    let mut begin = 0;
    let centre = |at: &mut Vec<[f32; 2]>, begin: usize, w: f32| at[begin..].iter_mut().for_each(|p| p[0] -= w * 0.5);
    for (i, w) in wide.iter().enumerate() {
        if x > 0.0 && x + space + w > most && rows > 1.0 {
            centre(&mut at, begin, x);
            (row, begin, widest, x) = (row + 1, i, widest.max(x), 0.0);
        }
        let from = if x > 0.0 { x + space } else { 0.0 };
        at.push([from + w * 0.5, row as f32 * PITCH]);
        x = from + w;
    }
    centre(&mut at, begin, x);
    widest = widest.max(x);
    at.iter_mut().for_each(|p| p[1] -= row as f32 * PITCH * 0.5);
    Block { at, w: widest, h: row as f32 * PITCH + 0.78 }
}

/// How much room it needs around the words, in letter heights.
fn room(way: Way) -> [f32; 2] {
    match way {
        Way::Bubble => [1.1, 0.95],
        Way::Tape => [0.8, 0.5],
        Way::Note => [1.0, 1.1],
        Way::Sign => [0.9, 0.7],
        Way::Stamp => [0.7, 0.6],
        Way::Shout => [1.5, 1.5],
        Way::Echo => [1.4, 0.5],
        Way::Hop => [0.2, 0.8],
        Way::Arc => [0.3, 0.7],
        _ => [0.3, 0.3],
    }
}

/// How much of the main words a place may cover before it needs a ground of its own.
const FREE: f32 = 0.06;

/// Finds a place for `a`. `taken` = where the main words are at some moments of its time, and
/// `before` = the ad-libs just before it.
pub fn spot(sp: &mut dyn Sprites, v: View, size: f32, a: &Aside, taken: &[Vec<[f32; 4]>], before: &[Spot], plated: bool) -> Spot {
    let first = place(sp, v, size, a, a.way, taken, before);
    if first.1 <= FREE && (a.way.plate() || !plated) {
        return first.0;
    }
    // No free place: something that can be read on top of other words.
    let long = a.words.iter().map(|w| w.text.chars().count() + 1).sum::<usize>();
    let ways = Way::ALL.into_iter().filter(|w| w.plate() && w.most() >= long && before.last().is_none_or(|b| b.way != *w));
    let all = ways.map(|w| place(sp, v, size, a, w, taken, before)).enumerate();
    let score = |(i, x): &(usize, (Spot, f32))| x.1 + 0.15 * rnd(a.seed, 60 + *i as u32);
    all.min_by(|a, b| score(a).total_cmp(&score(b))).map_or(first.0, |x| x.1 .0)
}

fn place(sp: &mut dyn Sprites, v: View, size: f32, a: &Aside, way: Way, taken: &[Vec<[f32; 4]>], before: &[Spot]) -> (Spot, f32) {
    let b = block(sp, a, way);
    let [px, py] = room(way);
    let unit = v.h.min(v.w * 0.8);
    let tall = v.w < v.h;
    let most = v.w * if tall { 0.42 } else { 0.25 };
    let base = match way {
        Way::Upright | Way::Shout | Way::Echo => 0.080,
        Way::Note => 0.088,
        _ => 0.069,
    };
    let long = a.words.iter().map(|w| w.text.chars().count() + 1).sum::<usize>() as f32;
    let mut em = unit * base * size * (0.92 + 0.22 * rnd(a.seed, 1)) * (14.0 / long).powf(0.45).clamp(0.55, 1.0);
    let (mut w, mut h) = (b.w + px, b.h + py);
    if way == Way::Upright {
        em = em.min(v.h * 0.62 / w);
        (w, h) = (h, w);
    } else {
        em = em.min(most / w).max(unit * 0.022);
    }
    (w, h) = (w * em, h * em);
    let edge = v.w * 0.5 - unit * 0.028;
    // The taskbar covers a little at the bottom.
    let (top, low) = (-v.h * 0.5 + unit * 0.035 + h * 0.5, v.h * 0.5 - unit * 0.075 - h * 0.5);
    let share = |r: [f32; 4], o: &[f32; 4]| ((r[2].min(o[2]) - r[0].max(o[0])).max(0.0) * (r[3].min(o[3]) - r[1].max(o[1])).max(0.0)) / (w * h);
    let mut best: Option<(f32, f32, Spot)> = None;
    let last = before.last().map_or(if rnd(a.seed, 2) < 0.5 { 1.0 } else { -1.0 }, |b| b.side);
    for side in [-1.0f32, 1.0] {
        for row in 0..9 {
            for step in 0..6 {
                // Things that hold on to the edge stay there.
                let fixed = matches!(way, Way::Upright | Way::Tape);
                if fixed && step > 0 {
                    break;
                }
                let x = side * (edge - w * 0.5 - step as f32 * v.w * 0.045);
                let x = if way == Way::Tape { side * (v.w * 0.5 - w * 0.5) } else { x };
                if x * side < v.w * 0.06 {
                    break;
                }
                let mut y = if low > top { top + (low - top) * row as f32 / 8.0 } else { 0.0 };
                if way == Way::Sign {
                    y = top + (low - top).max(0.0) * 0.45 * row as f32 / 8.0;
                }
                let s = Spot { x, y, em, w, h, side, way };
                let r = s.rect();
                let over = taken.iter().map(|m| m.iter().map(|o| share(r, o)).sum::<f32>().min(1.0)).sum::<f32>() / taken.len().max(1) as f32;
                let clash = before.iter().map(|b| share(r, &b.rect())).sum::<f32>();
                let again = before.iter().any(|b| (b.y - y).abs() < v.h * 0.12) as u32 as f32;
                let salt = (row * 6 + step) as u32 + if side > 0.0 { 100 } else { 200 };
                let score = over * 10.0 + clash * 20.0 + if side == last { 0.55 } else { 0.0 } + again * 0.3
                    + 0.5 * rnd(a.seed, salt) + 0.12 * (step as f32 - 1.5).abs()
                    // The singer's words are mostly in the middle.
                    + 1.5 * smooth(0.24, 0.10, y.abs() / v.h);
                if best.as_ref().is_none_or(|b| score < b.0) {
                    best = Some((score, over + clash, s));
                }
            }
        }
    }
    let (_, over, s) = best.unwrap_or((0.0, 1.0, Spot { x: 0.0, y: top, em, w, h, side: 1.0, way }));
    (s, over)
}

/// The colours that can be read here: letters, other letters, and a plate with its text.
struct Tint {
    text: Rgba,
    plain: Rgba,
    plate: [Rgba; 2],
    page: [Rgba; 2],
    line: bool,
}

fn tint(pal: &Palette, back: &Back, k: bool, flat: bool) -> Tint {
    if flat {
        // Whole pages of either colour come and go behind it.
        let p = [pal.loud[0], pal.loud[1]];
        return Tint { text: pal.loud[1], plain: pal.loud[1], plate: p, page: p, line: true };
    }
    // Looks with backgrounds of their own are light or dark.
    let day = if pal.own > 0.5 { 0.0 } else { back.light };
    Tint {
        text: mix4(if k { pal.lead } else { pal.far }, pal.ink2, day),
        plain: mix4(pal.near, pal.ink, day),
        plate: pal.mark,
        page: [pal.panel, pal.ink],
        line: false,
    }
}

/// Something that sits at `dx`, `dy` on a thing that is placed by `p`.
fn on(p: Pose, dx: f32, dy: f32) -> Pose {
    let [x, y, z] = p.point(dx, dy);
    Pose { x, y, z, ..p }
}

pub fn draw(st: &mut Stage, a: &Aside, s: &Spot, back: &Back, flat: bool) {
    let t = st.t;
    if t < a.start || t > a.end + LEAVE {
        return;
    }
    let (v, m, way, em, side) = (st.v, st.lively, s.way, s.em, s.side);
    let (start, end, seed) = (a.start, a.end, a.seed);
    let c = tint(&st.pal, back, rnd(seed, 5) < 0.5, flat);
    let b = block(st.sp, a, way);
    let gone = smooth(0.0, 1.0, age(t, end) / LEAVE as f32);
    let left = 1.0 - gone;
    let e = move |t: f64| smooth(0.0, 1.0, age(t, end) / LEAVE as f32);
    let r = |k: u32| rnd(seed, 40 + k) - 0.5;
    let sway = move |t: f64, k: f64| ((t - start) * k + seed as f64 % 7.0).sin() as f32 * m;
    let pop = move |t: f64, from: f64, speed: f32| (1.0 - ring(t - from, speed)).max(0.02);
    let (x, y) = (s.x, s.y);
    let lean = (0.07 + 0.09 * rnd(seed, 6)) * side * if rnd(seed, 7) < 0.75 { 1.0 } else { -1.0 };

    // Words on something that is placed by `at`, each when it is sung.
    let words = |st: &mut Stage, col: Rgba, alpha: f32, wait: f32, at: &dyn Fn(f64) -> Pose, jump: f32| {
        for (w, p) in a.words.iter().zip(&b.at) {
            let from = w.start - LEAD;
            let k = wait + (1.0 - wait) * smooth(0.0, 0.10, age(t, from));
            let Some(s) = st.sp.sprite(&shown(way, w), face(way), em as u32, false).filter(|_| k > 0.0) else { continue };
            let p = *p;
            st.letter(&s, 0, ink(col).alpha(alpha * k), &|t| on(at(t), p[0] * em, p[1] * em).scale(1.0 + jump * ring((t - from).max(0.0), 9.0) * if t < from { 0.0 } else { 1.0 }));
        }
    };
    let plate = |st: &mut Stage, fill: Fill, w: f32, h: f32, col: [Rgba; 2], alpha: f32, at: &dyn Fn(f64) -> Pose| {
        if c.line {
            let o = em * 0.13;
            st.block(fill, w + o, h + o, ink(col[1]).alpha(alpha), at);
        }
        st.block(fill, w, h, ink(col[0]).alpha(alpha), at);
    };
    let (bw, bh) = (b.w * em, b.h * em);

    match way {
        Way::Tilt => {
            let at = move |t: f64| pose(x + side * v.w * 0.05 * e(t), y + em * 0.10 * sway(t, 1.7)).scale(1.0 + 0.25 * e(t)).roll(lean + 0.035 * sway(t, 1.3));
            words(st, c.text, left, 0.0, &at, 0.55 * m);
        }
        Way::Upright => {
            let turn = -FRAC_PI_2 * if side < 0.0 { 1.0 } else { -1.0 };
            let at = move |t: f64| {
                let i = 1.0 - ease(t, start, 0.45);
                pose(x + side * em * 1.6 * (i * i + e(t)), y + em * 0.12 * sway(t, 1.1)).roll(turn)
            };
            words(st, c.text, left, 0.0, &at, 0.35 * m);
        }
        Way::Bubble => {
            let (w, h) = (bw + em * 1.05, bh + em * 0.72);
            let at = move |t: f64| pose(x, y + em * 0.08 * sway(t, 1.6)).scale(pop(t, start, 8.0) * (1.0 - 0.5 * e(t))).roll(lean * 0.45 + 0.02 * sway(t, 1.2));
            // The tail points to where the singing comes from.
            let (tx, ty) = (-side * w * 0.30, h * 0.5 - em * 0.10);
            plate(st, Fill::Solid, em * 0.52, em * 0.52, c.plate, left, &|t| on(at(t), tx, ty).roll(0.62));
            plate(st, Fill::Round, w, h, c.plate, left, &at);
            if c.line {
                st.block(Fill::Solid, em * 0.46, em * 0.46, ink(c.plate[0]).alpha(left), &|t| on(at(t), tx, ty - em * 0.06).roll(0.62));
            }
            words(st, c.plate[1], left, 0.0, &at, 0.20 * m);
        }
        Way::Echo => {
            for k in (0..4).rev() {
                let far = k as f32;
                let when = start + 0.13 * k as f64;
                let at = move |t: f64| {
                    let o = ease(t, when, 0.35);
                    let size = 1.0 - 0.17 * far;
                    pose(x + side * em * (0.55 * far * o + 0.8 * e(t)) - side * em * 0.5, y - em * 0.62 * far * o * (0.8 + 0.2 * m)).scale(size).roll(lean * 0.6)
                };
                let alpha = [1.0, 0.45, 0.24, 0.12][k] * smooth(0.0, 0.12, age(t, when)) * left;
                words(st, if k == 0 { c.plain } else { c.text }, alpha, 0.0, &at, if k == 0 { 0.4 * m } else { 0.0 });
            }
        }
        Way::Stamp => {
            let tight = move |t: f64| (-(t - start).max(0.0) as f32 * 13.0).exp();
            let shake = move |t: f64| (age(t, start) * 55.0).sin() * (-age(t, start).max(0.0) * 9.0).exp() * m;
            let at = move |t: f64| pose(x + em * 0.10 * shake(t), y).scale(1.0 + 1.5 * tight(t) + 0.10 * e(t)).roll(lean * 1.3);
            let (w, h) = (bw + em * 0.55, bh + em * 0.45);
            let alpha = smooth(0.0, 0.07, age(t, start)) * left;
            let line = em * 0.085;
            for (dx, dy, w, h) in [(0.0, -h * 0.5, w + line, line), (0.0, h * 0.5, w + line, line), (-w * 0.5, 0.0, line, h), (w * 0.5, 0.0, line, h)] {
                st.block(Fill::Solid, w, h, ink(c.text).alpha(alpha * 0.92), &|t| on(at(t), dx, dy));
            }
            words(st, c.text, alpha * 0.92, 0.0, &at, 0.0);
        }
        Way::Hop | Way::Arc => {
            let bow = if way == Way::Arc { (bw * 0.75).max(em * 1.6) } else { 0.0 };
            let up = if rnd(seed, 9) < 0.7 { 1.0 } else { -1.0f32 };
            let mut n = 0;
            for (w, p) in a.words.iter().zip(&b.at) {
                let Some(s) = st.text(&w.text, Face::Sans, em) else { continue };
                let count = s.glyphs.len();
                let span = ((w.end - w.start) * 0.7).min(count as f64 * 0.06);
                for g in 0..count {
                    let from = w.start - LEAD + span * g as f64 / count as f64;
                    let k = n as f64;
                    n += 1;
                    if t < from {
                        continue;
                    }
                    let dx = p[0] * em + middle(&s, g) - s.advance * 0.5;
                    let at = move |t: f64| {
                        let a = (t - from).max(0.0);
                        if bow > 0.0 {
                            let turn = dx / bow + 0.05 * sway(t, 1.5);
                            let p = pose(x + bow * turn.sin(), y + up * bow * (1.0 - turn.cos()) - up * em * 0.3).roll(turn * up);
                            return p.scale(pop(t, from, 9.0) * (1.0 - 0.7 * e(t)));
                        }
                        let wave = ((t - start) * 7.5 - k * 0.8).sin().max(0.0) as f32 * 0.28 * m;
                        let fall = em * 1.6 * ring(a, 8.0) * m.max(0.5);
                        pose(x + dx, y - em * wave - fall + v.h * 0.10 * e(t) * e(t)).roll(0.25 * ring(a, 7.0) * if n % 2 == 0 { 1.0 } else { -1.0 })
                    };
                    let col = if n % 2 == 0 && way == Way::Hop { c.plain } else { c.text };
                    st.letter(&s, g, ink(col).alpha(smooth(0.0, 0.08, age(t, from)) * left), &at);
                }
            }
        }
        Way::Tape => {
            // Comes out of the edge of the screen and goes back in.
            let (w, h) = (bw + em * 0.95, bh + em * 0.42);
            let out = move |t: f64| ease(t, start, 0.28) * (1.0 - e(t));
            let tilt = lean * 0.25;
            let at = move |t: f64| pose(x + side * w * 1.05 * (1.0 - out(t)), y).roll(tilt);
            plate(st, Fill::Solid, w + em * 1.2, h, c.plate, 1.0, &|t| on(at(t), side * em * 0.6, 0.0));
            words(st, c.plate[1], 1.0, 0.0, &|t| on(at(t), -side * em * 0.05, 0.0), 0.18 * m);
        }
        Way::Note => {
            let (w, h) = (bw + em * 0.75, (bh + em * 0.65).max((bw + em * 0.75) * 0.45));
            let at = move |t: f64| {
                let i = 1.0 - ease(t, start, 0.24);
                let o = e(t);
                // Falls off the wall in the end.
                pose(x, y + v.h * 0.10 * o * o).scale(1.0 + 0.5 * i).roll(lean * 0.6 + 0.5 * o * side + 0.015 * sway(t, 1.4))
            };
            let alpha = smooth(0.0, 0.10, age(t, start)) * left;
            st.block(Fill::Solid, w, h, ink([0.0, 0.0, 0.0, 1.0]).alpha(0.22 * alpha).soft((em * 0.16).max(1.0).log2()), &|t| on(at(t), em * 0.06, em * 0.10));
            plate(st, Fill::Solid, w, h, c.page, alpha, &at);
            st.block(Fill::Solid, em * 1.1, em * 0.34, ink(mix4(c.page[0], c.page[1], 0.30)).alpha(0.75 * alpha), &|t| on(at(t), 0.0, -h * 0.5).roll(-0.05));
            words(st, c.page[1], alpha, 0.0, &|t| on(at(t), 0.0, em * 0.04), 0.0);
        }
        Way::Shout => {
            let at = move |t: f64| pose(x, y).scale(1.0 + 0.45 * e(t)).roll(lean * 0.7);
            words(st, c.plain, left, 0.0, &at, 0.75 * m);
            let (rx, ry) = (bw * 0.5 + em * 0.34, bh * 0.5 + em * 0.24);
            for i in 0..11 {
                let turn = (i as f32 + 0.35 * r(i)) / 11.0 * TAU;
                let from = start + 0.03 + 0.012 * i as f64;
                // They shoot out again and again, slower each time.
                let u = age(t, from).max(0.0) * (0.8 + 0.7 * m);
                let f = if u < 1.0 { u } else { (u - 1.0).min(3.0) * 0.7 % 1.0 };
                let (a, z) = (0.62 * smooth(0.35, 1.0, f), 0.62 * smooth(0.0, 0.55, f));
                if t < from || z - a < 0.02 {
                    continue;
                }
                let d = [turn.cos(), turn.sin()];
                let p = |k: f32| [d[0] * (rx + em * k), d[1] * (ry + em * k)];
                let (p, q, now) = (p(a), p(z), at(t));
                let line = |c: [f32; 2]| { let [x, y, _] = now.point(c[0], c[1]); [x, y] };
                st.stroke(&[line(p), line(q)], em * 0.075, ink(c.text).alpha(left));
            }
        }
        Way::Sign => {
            let (w, h) = (bw + em * 0.85, bh + em * 0.60);
            let top = -v.h * 0.52;
            let long = y - top;
            let swing = move |t: f64| {
                let a = age(t, start).max(0.0);
                m * (0.16 * side * (-a * 0.9).exp() * (a * 5.2).cos() + 0.02 * (a * 1.6).sin())
            };
            // Hangs from above the screen.
            let at = move |t: f64| {
                let drop = 1.0 - (1.0 - ring(t - start, 6.5)) + e(t);
                let k = swing(t);
                pose(x - k.sin() * long, top + k.cos() * long - drop.max(-0.08) * (long + h)).roll(k)
            };
            for d in [-0.34f32, 0.34] {
                let (len, wide) = (long, (em * 0.045).max(1.2));
                st.block(Fill::Solid, wide, len, ink(c.plain).alpha(0.75), &|t| on(at(t), d * w, -len * 0.5));
            }
            plate(st, Fill::Solid, w, h, c.plate, 1.0, &at);
            words(st, c.plate[1], 1.0, 0.0, &at, 0.15 * m);
        }
    }
    // A small star now and then.
    if matches!(way, Way::Tilt | Way::Arc | Way::Echo) && rnd(seed, 11) < 0.6 {
        let size = em * 0.62;
        if let Some(star) = st.sp.shape(Shape::Spark, size as u32) {
            let from = start + 0.16;
            let (dx, dy) = (side * (bw * 0.5 + em * 0.35), -bh * 0.5 - em * 0.10);
            if t > from {
                st.whole(&star, ink(c.plain).alpha(left), &move |t| pose(x + dx, y + dy).scale(pop(t, from, 8.0) * (1.0 + 0.12 * sway(t, 5.0))).roll(0.3 * sway(t, 0.9)));
            }
        }
    }
}

/// How shapes such as stars are called while looking for a place.
pub const SHAPE: usize = usize::MAX - 1;

/// Knows how large words are, but never makes a picture of one: for finding out where the
/// main words will be.
pub struct Ghosts<'a>(pub &'a mut dyn Sprites);

impl Sprites for Ghosts<'_> {
    fn measure(&mut self, text: &str, face: Face) -> f32 {
        self.0.measure(text, face)
    }
    fn sprite(&mut self, text: &str, face: Face, em: u32, split: bool) -> Option<Rc<Sprite>> {
        // The page around the lyrics in a book may be covered.
        let id = if face == Face::Book { SHAPE } else { usize::MAX };
        let em = em as f32;
        let adv = self.0.measure(text, face) * em;
        let n = if split { text.chars().count().max(1) } else { 1 };
        let cell = adv / n as f32;
        let glyphs = (0..n).map(|i| Glyph { tex_x: i as f32 * cell, tex_w: cell, x: i as f32 * cell }).collect();
        Some(Rc::new(Sprite { id, w: adv.max(1.0), h: em, advance: adv, mid: em * 0.5, glyphs }))
    }
    fn shape(&mut self, _: Shape, size: u32) -> Option<Rc<Sprite>> {
        let s = size as f32;
        Some(Rc::new(Sprite { id: SHAPE, w: s, h: s, advance: s, mid: s * 0.5, glyphs: vec![Glyph { tex_x: 0.0, tex_w: s, x: 0.0 }] }))
    }
}

/// Where the text of a picture is, in pixels from the middle of the screen. Text that is
/// fainter than `faint` does not count.
pub fn taken(quads: &[Quad], v: View, faint: f32) -> Vec<[f32; 4]> {
    let mut out = Vec::new();
    for q in quads.iter().filter(|q| q.fill == Fill::Text && q.sprite != SHAPE && q.alpha > faint && q.soft < 4.0) {
        let mut r = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for p in &q.pos {
            let (x, y) = (p[0] / p[3] * v.w * 0.5, -p[1] / p[3] * v.h * 0.5);
            r = [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)];
        }
        // Letters do not fill their line completely.
        let (cy, h) = ((r[1] + r[3]) * 0.5, (r[3] - r[1]) * 0.42);
        r = [r[0].max(-v.w * 0.5), (cy - h).max(-v.h * 0.5), r[2].min(v.w * 0.5), (cy + h).min(v.h * 0.5)];
        if r[2] - r[0] > 2.0 && r[3] - r[1] > 2.0 {
            out.push(r);
        }
    }
    out
}
