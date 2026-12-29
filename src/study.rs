//! Study mode: a desk with a record player. The room itself is a picture that was made
//! in advance (tools/room); this file works out where the covers, the record's label and
//! the tonearm go in it, and writes the lyrics on the wall.

use crate::art::Image;
use crate::lyrics::Song;
use crate::scene::*;
use crate::timing::{Kind, Timing};
use std::collections::VecDeque;
use std::sync::Arc;

type V3 = [f32; 3];
/// Turns a point of the picture (x, y, 1) into a point on some flat thing (u, v, w).
pub type Map = [[f32; 3]; 3];

/// How many covers can lie around at once: the pile, the stand, and one in between.
pub const CARDS: usize = 8;
const PILE: usize = 6;
/// Side of a record cover in metres, and what the record looks like.
const COVER: f32 = 0.315;
const DISC: V3 = [-0.052, 0.0, 0.1005];
const DISC_R: f32 = 0.1505;
const LABEL_R: f32 = 0.0505;
const PIVOT: [f32; 2] = [0.150, 0.105];
const REACH: f32 = 0.212;
/// The picture shows the needle at this distance from the middle of the record.
const DRAWN: f32 = 0.105;

/// One of the two pictures: for wide and for upright screens.
pub struct Room {
    pub tall: bool,
    /// Width divided by height.
    pub aspect: f32,
    camera: [[f32; 4]; 3],
    back: [[f32; 4]; 3],
    deck: [f32; 2],
    pile: [f32; 2],
}

const WIDE: Room = Room {
    tall: false,
    aspect: 3440.0 / 1440.0,
    camera: [[2.476_743_9, 0.0, 0.0, 0.0], [0.0, 1.784_447_8, 5.641_160_5, -1.597_371], [0.0, 0.953_435_6, -0.301_596_8, 2.130_636_7]],
    back: [[0.987_688_4, -0.154_508_5, -0.024_471_7, -0.403_748_5], [0.156_434_5, 0.975_528_3, 0.154_508_5, 0.202_098_5], [0.0, -0.156_434_5, 0.987_688_4, 0.0165]],
    deck: [0.035, 0.15],
    pile: [0.470, -0.004],
};
const TALL: Room = Room {
    tall: true,
    aspect: 1440.0 / 2560.0,
    camera: [[8.148_147_6, 0.0, 0.0, 0.0], [0.0, 1.421_828_4, 4.357_217_3, -1.538_787], [0.0, 0.950_665_7, -0.310_217_1, 2.581_507_4]],
    back: [[0.987_688_4, -0.154_508_5, -0.024_471_7, -0.103_748_5], [0.156_434_5, 0.975_528_3, 0.154_508_5, 0.322_098_5], [0.0, -0.156_434_5, 0.987_688_4, 0.0165]],
    deck: [0.012, -0.035],
    pile: [0.03, -0.44],
};

pub fn room(v: View) -> &'static Room {
    if v.w < v.h * 0.9 { &TALL } else { &WIDE }
}

/// A flat thing in the room: a corner and the two edges that start there.
#[derive(Clone, Copy, Debug)]
struct Card {
    at: V3,
    right: V3,
    down: V3,
}

fn add(a: V3, b: V3, k: f32) -> V3 {
    std::array::from_fn(|i| a[i] + b[i] * k)
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn long(a: V3, l: f32) -> V3 {
    let n = dot(a, a).sqrt().max(1e-6);
    a.map(|x| x / n * l)
}

fn inverse(m: Map) -> Map {
    let c = |r: usize, k: usize| {
        let (a, b, d, e) = ((r + 1) % 3, (r + 2) % 3, (k + 1) % 3, (k + 2) % 3);
        m[a][d] * m[b][e] - m[a][e] * m[b][d]
    };
    let det = m[0][0] * c(0, 0) + m[0][1] * c(0, 1) + m[0][2] * c(0, 2);
    let k = if det.abs() < 1e-12 { 0.0 } else { 1.0 / det };
    std::array::from_fn(|r| std::array::from_fn(|q| c(q, r) * k))
}

impl Room {
    /// Where the picture is cut so that it fills the screen: size and start, in parts of it.
    pub fn crop(&self, v: View) -> [f32; 4] {
        let a = v.w / v.h;
        let (w, h) = if a < self.aspect { (a / self.aspect, 1.0) } else { (1.0, self.aspect / a) };
        [w, h, (1.0 - w) * 0.5, (1.0 - h) * 0.5]
    }

    fn see(&self, p: V3) -> V3 {
        std::array::from_fn(|r| {
            let c = self.camera[r];
            c[0] * p[0] + c[1] * p[1] + c[2] * p[2] + c[3]
        })
    }

    /// From the picture to the card, where (0, 0) is its top left and (1, 1) its bottom right.
    fn map(&self, c: &Card) -> Map {
        let o = self.see(c.at);
        let r = self.see(add(c.at, c.right, 1.0));
        let d = self.see(add(c.at, c.down, 1.0));
        inverse(std::array::from_fn(|i| [r[i] - o[i], d[i] - o[i], o[i]]))
    }

    /// Something that lies flat on the deck, `2 r` wide, turned by `turn`.
    fn flat(&self, x: f32, y: f32, z: f32, r: f32, turn: f32) -> Card {
        let (s, c) = turn.sin_cos();
        let (right, down) = ([c * 2.0 * r, s * 2.0 * r, 0.0], [s * 2.0 * r, -c * 2.0 * r, 0.0]);
        Card { at: add(add([x, y, z], right, -0.5), down, -0.5), right, down }
    }

    /// The deck stands slightly askew.
    fn on_deck(&self, p: [f32; 2]) -> [f32; 2] {
        let (s, c) = (-2f32).to_radians().sin_cos();
        [self.deck[0] + p[0] * c - p[1] * s, self.deck[1] + p[0] * s + p[1] * c]
    }

    /// The record; (0.5, 0.5) is its middle.
    pub fn disc(&self) -> Map {
        let [x, y] = self.on_deck([DISC[0], DISC[1]]);
        self.map(&self.flat(x, y, DISC[2], DISC_R, 0.0))
    }

    /// The label's size compared to the record's.
    pub fn label(&self) -> f32 {
        LABEL_R / DISC_R
    }

    /// Turns the drawn tonearm: takes a point of the picture to the point where the
    /// drawing has what belongs there. `h` is the height at which it is turned.
    fn swing(&self, h: f32, angle: f32) -> Map {
        let [x, y] = self.on_deck(PIVOT);
        let drawn = self.flat(x, y, h, 0.5, 0.0);
        let turned = self.flat(x, y, h, 0.5, angle);
        let to_card = self.map(&turned);
        let from_card = inverse(self.map(&drawn));
        std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| from_card[r][k] * to_card[k][c]).sum()))
    }

    /// The tonearm and its shadow for a needle that has come `through` (0 to 1) the record.
    pub fn arm(&self, through: f32) -> [Map; 2] {
        let angle = needle(0.142 - 0.078 * through.clamp(0.0, 1.0)) - needle(DRAWN);
        [self.swing(0.121, angle), self.swing(DISC[2], angle)]
    }

    fn standing(&self) -> Card {
        let b = &self.back;
        let at = |x: f32, z: f32| -> V3 { std::array::from_fn(|r| b[r][0] * x - b[r][1] * 0.0006 + b[r][2] * z + b[r][3]) };
        let (o, r, d) = (at(-COVER * 0.5, COVER), at(COVER * 0.5, COVER), at(-COVER * 0.5, 0.0));
        Card { at: o, right: add(r, o, -1.0), down: add(d, o, -1.0) }
    }

    /// Cover number `n` of the session at height `level` of the pile.
    fn piled(&self, n: u32, level: f32) -> Card {
        let r = |k| rnd(n ^ 0xC0FE, k) - 0.5;
        self.flat(self.pile[0] + 0.030 * r(1), self.pile[1] + 0.026 * r(2), 0.0045 + 0.0042 * level, COVER * 0.5, 0.50 * r(3) - 0.05)
    }
}

/// Angle at the pivot between the needle and the middle of the record.
fn needle(r: f32) -> f32 {
    let (dx, dy) = (DISC[0] - PIVOT[0], DISC[1] - PIVOT[1]);
    let d = dx.hypot(dy);
    ((d * d + REACH * REACH - r * r) / (2.0 * d * REACH)).clamp(-1.0, 1.0).acos()
}

fn between(a: &Card, b: &Card, u: f32) -> Card {
    let mix = |p: V3, q: V3| -> V3 { std::array::from_fn(|i| p[i] + (q[i] - p[i]) * u) };
    let right = long(mix(a.right, b.right), COVER);
    let d = mix(a.down, b.down);
    let down = long(add(d, right, -dot(d, right) / (COVER * COVER)), COVER);
    let mid = |c: &Card| add(add(c.at, c.right, 0.5), c.down, 0.5);
    let mut m = mix(mid(a), mid(b));
    // Up and towards us, over everything that stands on the desk.
    let hop = (u * std::f32::consts::PI).sin();
    m[1] -= 0.16 * hop;
    m[2] += 0.17 * hop;
    Card { at: add(add(m, right, -0.5), down, -0.5), right, down }
}

/// A cover as the renderer needs it.
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    /// Which cover of the session it is.
    pub cover: u32,
    pub map: Map,
    pub alpha: f32,
    /// How strong and how wide its shadow is.
    pub shadow: [f32; 2],
    /// 1 = lit like the spot where it lies in the picture, 0 = held up in the air.
    pub rest: f32,
    /// Flies in front of the tonearm.
    pub front: bool,
}

/// The covers of this session: the finished songs' and the current one.
#[derive(Default)]
pub struct Pile {
    /// Number, picture's id, picture; the current one last.
    pub covers: VecDeque<(u32, u64, Arc<Image>)>,
    next: u32,
    track: u64,
    arrived: f64,
    /// A new song with the same picture as the song before, and since when.
    doubt: Option<(u64, f64)>,
}

impl Pile {
    /// Shows picture `art` as the cover of song `track`.
    pub fn show(&mut self, track: u64, art: u64, img: &Arc<Image>, t: f64) {
        let first = self.covers.is_empty();
        if let Some(last) = self.covers.back_mut() {
            if last.1 == art {
                return;
            }
            if track == self.track {
                // A better picture of the same cover.
                (last.1, last.2) = (art, img.clone());
                return;
            }
            // Just after a song change Spotify can still show the cover before.
            if last.2.px == img.px {
                let since = self.doubt.filter(|d| d.0 == track).map_or(t, |d| d.1);
                self.doubt = Some((track, since));
                if t - since < 2.5 {
                    return;
                }
            }
        }
        self.track = track;
        self.covers.push_back((self.next, art, img.clone()));
        self.next += 1;
        self.arrived = if first { f64::MIN } else { t };
        while self.covers.len() > PILE + 2 {
            self.covers.pop_front();
        }
    }

    /// What `Moment::cover` wants to know.
    pub fn now(&self, t: f64) -> Option<(u32, u32, f64)> {
        Some((self.covers.back()?.0, self.covers.front()?.0, (t - self.arrived).min(1e6)))
    }
}

/// How long a cover takes to get from the stand to the pile.
const FLIGHT: f64 = 1.5;
const ARRIVE: f64 = 0.55;

/// All covers on the desk, `since` seconds after cover `now` arrived. `first` is the oldest
/// cover that still exists. Lowest first. The second value says how much of the stand is taken.
pub fn covers(room: &Room, now: u32, first: u32, since: f64) -> (Vec<Placed>, f32) {
    let u = smooth(0.0, 1.0, (since / FLIGHT) as f32);
    let mut out = Vec::new();
    let done = now.saturating_sub(1);
    // The pile sinks a little when the oldest cover goes.
    let bottom = first.max(now.saturating_sub(PILE as u32 + 1));
    let sink = if now - bottom > PILE as u32 { u } else { 0.0 };
    for n in bottom..now {
        let level = (n - bottom) as f32 - sink;
        let rest = room.piled(n, level.max(0.0));
        let fresh = if n == done { u } else { 1.0 };
        let card = if fresh < 1.0 { between(&room.standing(), &rest, fresh) } else { rest };
        let alpha = if level < 0.0 { 1.0 - u } else { 1.0 };
        let up = (fresh * std::f32::consts::PI).sin();
        out.push(Placed { cover: n, map: room.map(&card), alpha, shadow: [0.62 * (1.0 - up), 0.05 + 0.2 * up], rest: smooth(0.95, 1.0, (2.0 * fresh - 1.0).abs()), front: fresh > 0.02 && fresh < 0.96 });
    }
    let a = ((since - ARRIVE) / 0.9) as f32;
    let taken = if now == first || since > 20.0 { 1.0 } else { smooth(0.0, 0.8, a) };
    if taken > 0.0 {
        let e = (1.0 - a.clamp(0.0, 1.0)).powi(3);
        let mut c = room.standing();
        if now != first && since < 20.0 {
            c.at = add(c.at, c.down, -0.24 * e);
        }
        out.push(Placed { cover: now, map: room.map(&c), alpha: if now == first { 1.0 } else { smooth(0.0, 0.30, a) }, shadow: [0.0, 0.1], rest: smooth(0.35, 0.0, e), front: false });
    }
    // The one in the air passes in front of everything.
    if let Some(i) = out.iter().position(|p| p.cover == done && done < now && u < 1.0) {
        let p = out.remove(i);
        out.push(p);
    }
    (out, taken)
}

// ---------------------------------------------------------------- the words on the wall

/// What stands on the wall at the same time.
pub struct Page {
    start: f64,
    end: f64,
    lines: Vec<Vec<(String, f64, f64)>>,
    /// Ad-libs, small below the rest.
    asides: Vec<Vec<(String, f64, f64)>>,
    /// Song title and artist instead of lyrics.
    title: bool,
}

/// All pages of a song.
pub struct Pages {
    all: Vec<Page>,
    /// Every moment as it was written, and whether another one is used now.
    written: Vec<f64>,
    moved: bool,
}

impl Pages {
    pub fn new(song: &Song) -> Pages {
        let mut p = Pages { all: pages(song), written: vec![], moved: false };
        let mut w = Vec::new();
        p.times(&mut |t, _| w.push(*t));
        Pages { written: w, ..p }
    }

    fn times(&mut self, f: &mut dyn FnMut(&mut f64, Kind)) {
        for p in &mut self.all {
            f(&mut p.start, Kind::Start);
            f(&mut p.end, Kind::Start);
            for w in p.lines.iter_mut().chain(&mut p.asides).flatten() {
                f(&mut w.1, Kind::Start);
                f(&mut w.2, Kind::End);
            }
        }
    }

    /// Moves everything to when the words are really sung.
    pub fn follow(&mut self, x: &Timing) {
        if x.active() || self.moved {
            let written = std::mem::take(&mut self.written);
            let mut all = written.iter();
            self.times(&mut |t, k| {
                let w = *all.next().unwrap();
                *t = if x.active() { x.at(w, k, TURN) } else { w };
            });
            (self.written, self.moved) = (written, x.active());
        }
    }
}

/// A page begins to go this much before the next one.
const TURN: f64 = 0.20;

fn pages(song: &Song) -> Vec<Page> {
    let mut out: Vec<Page> = Vec::new();
    let apart = crate::adlibs::apart(song);
    let words = |l: &crate::lyrics::Line| l.words.iter().map(|w| (w.text.clone(), w.start, w.end)).collect::<Vec<_>>();
    for l in apart.main.iter().filter(|l| !l.words.is_empty()) {
        let words = words(l);
        let start = words[0].1;
        let size = |ls: &[Vec<(String, f64, f64)>]| ls.iter().flatten().map(|w| w.0.chars().count() + 1).sum::<usize>();
        let new = size(std::slice::from_ref(&words));
        let fits = out.last().is_some_and(|p| {
            let quiet = song.breaks.iter().any(|b| b.start < start && b.start > p.start && b.end >= start - 0.5);
            !quiet && start - p.lines.last().and_then(|l| l.last()).map_or(0.0, |w| w.2) < 5.0 && p.lines.len() < 4 && size(&p.lines) + new <= 92
        });
        if fits {
            out.last_mut().unwrap().lines.push(words);
        } else {
            out.push(Page { start, end: f64::INFINITY, lines: vec![words], asides: vec![], title: false });
        }
    }
    for b in &song.breaks {
        let mut at = b.start.max(0.0) + 0.3;
        let lines = song
            .title
            .iter()
            .map(|t| {
                t.split(' ')
                    .map(|w| {
                        let d = (0.07 * w.chars().count() as f64).min(0.7);
                        at += d + 0.07;
                        (w.to_string(), at - d - 0.07, at)
                    })
                    .collect()
            })
            .collect();
        out.push(Page { start: b.start.max(0.0), end: b.end, lines, asides: vec![], title: true });
    }
    out.sort_by(|a, b| a.start.total_cmp(&b.start));
    for i in 0..out.len() {
        let next = out.get(i + 1).map_or(f64::INFINITY, |n| n.start);
        let last = out[i].lines.last().and_then(|l| l.last()).map_or(0.0, |w| w.2);
        out[i].end = next.min(if out[i].title { out[i].end } else { last + 6.0 });
    }
    for a in &apart.asides {
        let n = out.partition_point(|p| p.start <= a.words[0].start);
        if let Some(p) = out.get_mut(n.max(1) - 1) {
            p.asides.push(words(a));
        }
    }
    out
}

/// Brown ink on the wall.
const INK: Rgba = [0.115, 0.052, 0.022, 1.0];

/// The free part of the wall: left, top, width, height, in pixels from the middle.
fn wall(v: View, room: &Room) -> [f32; 4] {
    let [cw, ch, cx, cy] = room.crop(v);
    // In parts of the picture. Free are the wall left of the frame, or all of it above
    // the cover on upright screens.
    let (l, r, t, b) = if room.tall { (0.09, 0.91, 0.085, 0.385) } else { (cx.max(0.0) + cw * 0.055, 0.487, 0.075, 0.315) };
    let x = |u: f32| ((u - cx) / cw - 0.5) * v.w;
    let y = |u: f32| ((u - cy) / ch - 0.5) * v.h;
    let (l, r) = (x(l).max(-0.445 * v.w), x(r).min(0.445 * v.w));
    let (t, b) = (y(t).max(-0.44 * v.h), y(b));
    // Very wide screens would get very long lines.
    let w = (r - l).min((b - t) * 4.2);
    [r - w, t, w, b - t]
}

pub fn write(st: &mut Stage, Pages { all: pages, .. }: &Pages, adlibs: bool) {
    let v = st.v;
    let area = wall(v, room(v));
    let n = pages.partition_point(|p| p.start - 0.1 <= st.t);
    for p in &pages[n.saturating_sub(2)..n] {
        page(st, p, area, adlibs);
    }
}

fn page(st: &mut Stage, p: &Page, [x0, y0, w, h]: [f32; 4], adlibs: bool) {
    let t = st.t;
    let gone = smooth(-TURN as f32, 0.30, age(t, p.end));
    if gone >= 1.0 {
        return;
    }
    let (all, asides) = (h, if adlibs { p.asides.as_slice() } else { &[] });
    // The ad-libs have a small row of their own.
    let h = if asides.is_empty() { h } else { h * 0.84 };
    // As large as possible: try sizes until every row fits.
    let most = if room(st.v).tall { 0.21 } else { 0.27 } * if p.title { 1.35 } else { 1.0 };
    let mut em = h * most;
    let mut rows = Vec::new();
    for _ in 0..14 {
        rows = wrap(st, p, w / em);
        let tall: f32 = rows.iter().map(|r| r.0 * PITCH).sum();
        if tall * em <= h && rows.iter().all(|r| r.2 * r.0 <= w / em * 1.001) {
            break;
        }
        em *= 0.93;
    }
    let mut y = y0;
    for (size, words, _) in rows {
        let em = em * size;
        y += em * PITCH * 0.5;
        let mut x = x0;
        for (text, a, b) in words {
            let (a, b) = (*a, *b);
            let Some(s) = st.text(text, Face::Book, em) else { continue };
            let n = s.glyphs.len();
            // Written as fast as it is sung, but never slower than a calm hand.
            let step = ((b - a) / n as f64).clamp(0.012, 0.085);
            for g in 0..n {
                let born = a + step * g as f64;
                if t < born {
                    break;
                }
                let (cx, cy) = (x + middle(&s, g), y);
                let wet = 1.0 - smooth(0.0, 0.16, age(t, born));
                let look = ink(INK).alpha(0.90 * (1.0 - gone) * smooth(0.0, 0.10, age(t, born))).soft(1.6 * wet + 2.5 * gone);
                st.letter(&s, g, look, &|_| pose(cx, cy).scale(1.0 + 0.10 * wet));
            }
            x += s.advance + em * SPACE;
        }
        y += em * PITCH * 0.5;
    }
    for (i, a) in asides.iter().enumerate() {
        // Each stays until the next one, or for a moment.
        let last = a.last().map_or(0.0, |w| w.2) + 2.5;
        let end = asides.get(i + 1).map_or(last, |n| last.min(n[0].1));
        let alpha = (1.0 - gone) * (1.0 - smooth(-0.25, 0.0, age(t, end)));
        if t < a[0].1 || alpha <= 0.0 {
            continue;
        }
        let text = a.iter().map(|w| w.0.as_str()).collect::<Vec<_>>().join(" ");
        let em = st.fit_in(&text, Face::Script, w * 0.7, all * 0.15);
        let long = st.sp.measure(&text, Face::Script) * em;
        // Now on the left, now on the right, a little crooked.
        let (left, lean) = if i % 2 == 0 { (x0 + w * 0.04, -0.035f32) } else { (x0 + w * 0.96 - long, 0.03) };
        let mut x = 0.0;
        for (text, a, _) in a {
            let Some(s) = st.sp.sprite(text, Face::Script, em as u32, false) else { continue };
            let dx = x + s.advance * 0.5;
            let at = pose(left + dx, y0 + all * 0.95 + (dx - long * 0.5) * lean).roll(lean);
            let wet = 1.0 - smooth(0.0, 0.25, age(t, *a));
            st.letter(&s, 0, ink(INK).alpha(0.72 * alpha * smooth(0.0, 0.2, age(t, *a))).soft(2.0 * wet), &|_| at);
            x += s.advance + em * SPACE;
        }
    }
}

const PITCH: f32 = 1.22;
const SPACE: f32 = 0.27;

type Row<'a> = (f32, Vec<&'a (String, f64, f64)>, f32);

/// Rows of at most `max` (in letter heights): how large, which words, how wide.
fn wrap<'a>(st: &mut Stage, p: &'a Page, max: f32) -> Vec<Row<'a>> {
    let mut rows: Vec<Row> = Vec::new();
    for (i, l) in p.lines.iter().enumerate() {
        // The artist stands smaller below the title.
        let size = if p.title { [1.0, 0.62, 0.36][i.min(2)] } else { 1.0 };
        let mut row: Row = (size, vec![], 0.0);
        for w in l {
            let wide = st.sp.measure(&w.0, Face::Book);
            if !row.1.is_empty() && (row.2 + SPACE + wide) * size > max {
                rows.push(std::mem::replace(&mut row, (size, vec![], 0.0)));
            }
            row.2 += wide + if row.1.is_empty() { 0.0 } else { SPACE };
            row.1.push(w);
        }
        rows.push(row);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::{parse_lrc, with_title};

    fn through(m: &Map, p: [f32; 2]) -> [f32; 2] {
        let q: V3 = std::array::from_fn(|r| m[r][0] * p[0] + m[r][1] * p[1] + m[r][2]);
        [q[0] / q[2], q[1] / q[2]]
    }

    #[test]
    fn covers_go_to_the_pile_once() {
        let pic = |v: u8| Arc::new(Image { w: 1, h: 1, px: vec![v, v, v, 255] });
        let numbers = |p: &Pile| p.covers.iter().map(|c| (c.0, c.1)).collect::<Vec<_>>();
        let mut p = Pile::default();
        assert!(p.now(1.0).is_none());
        p.show(1, 1, &pic(1), 10.0);
        assert!(p.now(10.0).unwrap().2 > 1000.0, "the first cover is simply there");
        p.show(1, 2, &pic(2), 11.0); // a better picture of the same song
        assert_eq!(numbers(&p), [(0, 2)]);
        // The next song first comes with the old cover, then with its own.
        for i in 0..40 {
            p.show(2, 3, &pic(2), 50.0 + i as f64 / 60.0);
        }
        assert_eq!(numbers(&p), [(0, 2)]);
        p.show(2, 4, &pic(3), 50.7);
        assert_eq!(numbers(&p), [(0, 2), (1, 4)]);
        assert_eq!(p.now(51.7), Some((1, 0, 1.0)));
        // Another song from the same album has the same cover for real.
        for i in 0..200 {
            p.show(3, 5, &pic(3), 90.0 + i as f64 / 60.0);
        }
        assert_eq!(numbers(&p), [(0, 2), (1, 4), (2, 5)]);
        for n in 4..30 {
            p.show(n, n + 2, &pic(n as u8), 100.0 * n as f64);
        }
        assert_eq!(p.covers.len(), PILE + 2);
        assert!(p.covers.len() <= CARDS);
        let (now, first, since) = p.now(2900.5).unwrap();
        assert!(now - first == PILE as u32 + 1 && since == 0.5);
    }

    #[test]
    fn maps_lead_back_to_the_corners() {
        for r in [&WIDE, &TALL] {
            for c in [r.standing(), r.piled(3, 2.0), r.flat(0.1, 0.1, 0.1, 0.1, 0.4)] {
                let m = r.map(&c);
                for (u, v) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0), (0.3, 0.8)] {
                    let s = r.see(add(add(c.at, c.right, u), c.down, v));
                    let q = through(&m, [s[0] / s[2], s[1] / s[2]]);
                    assert!((q[0] - u).abs() < 2e-3 && (q[1] - v).abs() < 2e-3, "{q:?} instead of {u} {v}");
                }
            }
        }
    }

    #[test]
    fn the_cover_stands_where_it_was_drawn() {
        // Corners measured in the finished picture (2560 x 1440 cut from the middle).
        let c = WIDE.standing();
        for (p, want) in [(c.at, [207.0, 511.0]), (add(c.at, c.right, 1.0), [805.0, 487.0])] {
            let s = WIDE.see(p);
            let got = [(s[0] / s[2] * 0.5 + 0.5) * 3440.0 - 440.0, (0.5 - s[1] / s[2] * 0.5) * 1440.0];
            assert!((got[0] - want[0]).abs() < 4.0 && (got[1] - want[1]).abs() < 4.0, "{got:?} {want:?}");
        }
    }

    #[test]
    fn the_arm_moves_inwards() {
        for r in [&WIDE, &TALL] {
            // Turning by nothing changes nothing.
            let same = r.swing(0.12, 0.0);
            let q = through(&same, [0.2, -0.1]);
            assert!((q[0] - 0.2).abs() < 1e-3 && (q[1] + 0.1).abs() < 1e-3);
        }
        assert!(needle(0.142) > needle(0.105) && needle(0.105) > needle(0.064));
    }

    #[test]
    fn covers_travel_from_the_stand_to_the_pile() {
        for now in 0..12u32 {
            for since in [0.0, 0.3, 0.8, 1.2, 5.0, 100.0] {
                let (c, taken) = covers(&WIDE, now, 0, since);
                assert!(c.len() <= CARDS, "{}", c.len());
                assert!(c.iter().all(|p| p.map.iter().flatten().all(|v| v.is_finite()) && (0.0..=1.0).contains(&p.alpha)));
                assert!((0.0..=1.0).contains(&taken));
                if since > 2.0 {
                    assert_eq!(c.len(), (now as usize).min(PILE + 1) + 1 );
                    assert!(c.last().unwrap().cover == now && taken == 1.0);
                }
            }
        }
    }

    #[test]
    fn everything_is_written_on_the_wall() {
        let src = "[00:10.00]one two three four five six seven\n[00:13.00]and a second line\n[00:15.00]a third line that is quite a bit longer than the others are\n[00:19.00]the last\n";
        let song = with_title(Some(&parse_lrc(src, 60.0).unwrap()), "The Title", "Artist", 60.0);
        let p = pages(&song);
        assert!(p[0].title && p.last().unwrap().title);
        let words: usize = p.iter().filter(|p| !p.title).flat_map(|p| p.lines.iter().chain(&p.asides)).map(|l| l.len()).sum();
        assert_eq!(words, song.lines.iter().map(|l| l.words.len()).sum::<usize>());
        assert!(p.windows(2).all(|w| w[0].end <= w[1].start && w[0].start < w[1].start));
        // All of it stays on the free part of the wall.
        for v in [View { w: 2560.0, h: 1440.0 }, View { w: 3440.0, h: 1440.0 }, View { w: 1440.0, h: 2560.0 }, View { w: 1920.0, h: 1200.0 }] {
            let a = wall(v, room(v));
            assert!(a[2] > 0.25 * v.w && a[3] > 0.15 * v.h && a[0] >= -0.45 * v.w && a[1] >= -0.45 * v.h, "{a:?}");
        }
    }
}
