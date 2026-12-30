//! Plans which style plays when, and draws the current one.

pub mod aside;
pub mod book;
pub mod chat;
pub mod float;
pub mod loud;
pub mod marker;
pub mod neon;
pub mod playful;
pub mod pop;
pub mod shatter;
pub mod solo;
pub mod spiral;
pub mod stack;
pub mod stars;
pub mod tower;
pub mod typed;
pub mod wall;

use crate::adlibs::apart;
use crate::lyrics::{is_cjk, Break, Line, Song, Word};
use crate::scene::*;
use crate::timing::{Kind, Timing};
use std::cell::RefCell;
use std::collections::HashMap;

const FILLER: &[&str] = &[
    "a", "an", "the", "and", "but", "or", "so", "if", "of", "to", "in", "on", "at", "by", "for", "from", "with",
    "as", "is", "am", "are", "was", "were", "be", "been", "it", "it's", "its", "i", "i'm", "i'll", "i've", "i'd",
    "me", "my", "you", "you're", "your", "we", "we're", "our", "he", "she", "he's", "she's", "his", "her", "him",
    "they", "them", "their", "that", "that's", "this", "these", "those", "there", "do", "don't", "does", "did",
    "didn't", "can", "can't", "could", "will", "won't", "would", "when", "what", "who", "how", "than", "then",
    "not", "no", "oh", "ooh", "uh", "just", "got", "get", "gonna", "wanna", "have", "has", "had", "let", "let's",
    "de", "la", "el", "que", "y", "en", "un", "una", "te", "mi", "tu", "se", "lo", "le", "les", "et", "je",
];

pub(crate) fn filler(w: &str) -> bool {
    let l = w.to_lowercase().replace('\u{2019}', "'");
    FILLER.contains(&l.trim_matches(|c: char| !c.is_alphanumeric()))
}

/// Words begin to appear this much before they are sung, because it takes the eye a
/// moment to read them. src/learn.rs relies on it too.
pub const LEAD: f64 = 0.05;

/// Joins words that would only flash by, so there is always time to read.
pub fn chunks(lines: &[Line], least: f64) -> Vec<Word> {
    let mut out: Vec<Word> = Vec::new();
    for (n, l) in lines.iter().enumerate() {
        let next_line = lines.get(n + 1).and_then(|l| l.words.first()).map_or(f64::MAX, |w| w.start);
        let begin = out.len();
        for w in &l.words {
            match out[begin..].last_mut() {
                Some(c) if w.start - c.start < least && c.text.chars().count() + w.text.chars().count() < 16 => join(c, w),
                _ => out.push(w.clone()),
            }
        }
        // The same for a short word at the very end of a line.
        if out.len() > begin + 1 && next_line - out.last().unwrap().start < least {
            let w = out.pop().unwrap();
            if out.last().unwrap().text.chars().count() + w.text.chars().count() < 18 {
                join(out.last_mut().unwrap(), &w);
            } else {
                out.push(w);
            }
        }
    }
    out
}

fn join(a: &mut Word, b: &Word) {
    let cjk = |c: Option<char>| c.is_some_and(is_cjk);
    if !(cjk(a.text.chars().last()) && cjk(b.text.chars().next())) {
        a.text.push(' ');
    }
    let from = a.text.len();
    a.more.push((from, b.start));
    a.more.extend(b.more.iter().map(|m| (from + m.0, m.1)));
    a.text.push_str(&b.text);
    a.end = b.end;
}

/// The looks that are ticked in the window; at least one. Several take turns.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Show(u32);

impl Show {
    pub const ALL: Show = Show((1 << Style::ALL.len()) - 1);

    pub fn only(s: Style) -> Show {
        Show(1 << s as u32)
    }

    pub fn has(self, s: Style) -> bool {
        self.0 & (1 << s as u32) != 0
    }

    /// Ticks or unticks a look. The last one stays.
    pub fn flip(self, s: Style) -> Show {
        let new = Show(self.0 ^ Show::only(s).0);
        if new.0 == 0 { self } else { new }
    }

    pub fn styles(self) -> impl Iterator<Item = Style> {
        Style::ALL.into_iter().filter(move |s| self.has(*s))
    }

    pub fn count(self) -> usize {
        self.0.count_ones() as usize
    }

    /// Whoever turned off only a few looks also gets the new ones of later versions, so
    /// then those few are written down instead.
    pub fn write(self) -> String {
        let list = |on: bool| Style::ALL.into_iter().filter(|s| self.has(*s) == on).map(Style::key).collect::<Vec<_>>().join(",");
        match Style::ALL.len() - self.count() {
            0 => "all".into(),
            off if off < self.count() => format!("all but {}", list(false)),
            _ => list(true),
        }
    }

    pub fn read(text: &str) -> Show {
        let (all, list) = text.trim().strip_prefix("all but ").map_or((false, text), |l| (true, l));
        let named = list.split(',').filter_map(|k| Style::ALL.into_iter().find(|s| s.key() == k.trim())).fold(0, |b, s| b | Show::only(s).0);
        match if all { Show::ALL.0 & !named } else { named } {
            0 => Show::ALL,
            b => Show(b),
        }
    }
}

enum Data {
    Pop(Vec<pop::Shot>),
    Words(Vec<Word>),
    Cards(Vec<playful::Card>),
    Lines(Vec<Line>),
    Loud(Vec<loud::Card>),
    Screens(Vec<stack::Screen>),
    Skies(Vec<stars::Sky>),
    Talk(chat::Talk),
    Solo(solo::Solo),
}

type Visit<'a> = &'a mut dyn FnMut(&mut f64, Kind);

impl Word {
    fn times(&mut self, f: Visit) {
        f(&mut self.start, Kind::Start);
        self.more.iter_mut().for_each(|m| f(&mut m.1, Kind::Start));
        f(&mut self.end, Kind::End);
    }
}

impl Data {
    /// Every moment in here, always in the same order.
    fn times(&mut self, f: Visit) {
        let both = |a: &mut f64, b: &mut f64, f: Visit| {
            f(a, Kind::Start);
            f(b, Kind::Start);
        };
        match self {
            Data::Pop(s) => s.iter_mut().for_each(|s| {
                both(&mut s.start, &mut s.end, f);
                s.lead.iter_mut().chain([&mut s.big]).for_each(|w| w.times(f));
            }),
            Data::Words(w) => w.iter_mut().for_each(|w| w.times(f)),
            Data::Cards(c) => c.iter_mut().for_each(|c| {
                both(&mut c.start, &mut c.end, f);
                c.words.iter_mut().for_each(|w| w.times(f));
            }),
            Data::Lines(l) => l.iter_mut().flat_map(|l| &mut l.words).for_each(|w| w.times(f)),
            Data::Loud(c) => c.iter_mut().for_each(|c| {
                both(&mut c.start, &mut c.end, f);
                c.word.times(f);
            }),
            Data::Screens(s) => s.iter_mut().for_each(|s| {
                both(&mut s.start, &mut s.end, f);
                s.rows.iter_mut().flatten().for_each(|w| w.times(f));
            }),
            Data::Skies(s) => s.iter_mut().flat_map(|s| &mut s.words).for_each(|w| w.times(f)),
            Data::Talk(c) => c.messages.iter_mut().flat_map(|m| &mut m.words).for_each(|w| w.times(f)),
            Data::Solo(s) => both(&mut s.start, &mut s.end, f),
        }
    }
}

pub struct Part {
    /// How the lyrics look, or nothing while nobody sings.
    pub style: Option<Style>,
    pub start: f64,
    seed: u32,
    data: Data,
    /// The start and all moments in `data` as they were written.
    written: (f64, Vec<f64>),
}

impl Part {
    fn new(style: Option<Style>, start: f64, seed: u32, mut data: Data) -> Part {
        let mut all = Vec::new();
        data.times(&mut |t, _| all.push(*t));
        Part { style, start, seed, data, written: (start, all) }
    }

    /// So long before a word something may begin that leads up to it.
    fn early(&self) -> f64 {
        match self.style {
            Some(Style::Book) => 0.36,
            Some(Style::Pop | Style::Chat) => 0.21,
            Some(Style::Loud) => 0.16,
            Some(Style::Typed) => 0.13,
            Some(Style::Playful) => 0.11,
            _ => 0.07,
        }
    }

    fn retime(&mut self, x: &Timing) {
        let early = self.early();
        let mut all = self.written.1.iter();
        self.data.times(&mut |t, k| {
            let w = *all.next().unwrap();
            *t = if x.active() { x.at(w, k, early) } else { w };
        });
    }
}

/// The whole song, divided over styles.
pub struct Plan {
    pub parts: Vec<Part>,
    /// The ad-libs and their moments as they were written.
    asides: Vec<(aside::Aside, Vec<f64>)>,
    /// Where the ad-libs are, for a screen and a size of text.
    spots: RefCell<(View, f32, HashMap<usize, aside::Spot>)>,
    /// Not all moments are the written ones.
    moved: bool,
}

/// How long one style gives way to the next.
const CHANGE: f64 = 0.45;

/// What should be behind the text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Back {
    pub colours: [Rgba; 5],
    /// 0 = drifting pools of colour, 1 = a fade from top to bottom.
    pub fade: f32,
    /// 1 on light backgrounds.
    pub light: f32,
    /// 1 = black in the middle, colours only glow at the edges.
    pub edge: f32,
    /// 1 = much darker towards the edges.
    pub shade: f32,
    /// How bright the line of light around the screen is, and 1 = the same all around.
    pub rim: f32,
    pub even: f32,
    /// The middle if only the edges glow, and how strongly they do.
    pub deep: Rgba,
    pub lift: f32,
    /// How bright the top of the fade is.
    pub top: f32,
}

impl Plan {
    pub fn new(song: &Song, seed: u32, show: Show) -> Plan {
        Self::for_monitor(song, seed, show, 0)
    }

    /// Each monitor starts at another place in the same order, so that two screens
    /// rarely show the same style at once.
    pub fn for_monitor(song: &Song, seed: u32, show: Show, monitor: usize) -> Plan {
        let apart = apart(song);
        let lines = &apart.main;
        let groups = split(lines, &song.breaks, show.count() > 1);
        let order = order(show, groups.len() + monitor * 3, seed).split_off(monitor * 3);
        let salt = seed;
        let seed = seed ^ (monitor as u32).wrapping_mul(0x51D7_348D);
        let mut parts = Vec::new();
        for (n, g) in groups.into_iter().enumerate() {
            let l: Vec<Line> = lines[g].iter().filter(|l| !l.words.is_empty()).cloned().collect();
            let Some(first) = l.first() else { continue };
            let style = order[n];
            let seed = (rnd(seed, 1000 + n as u32) * 1e6) as u32;
            let start = first.words[0].start - LEAD;
            let data = match style {
                Style::Pop => Data::Pop(pop::shots(&l)),
                Style::Float => Data::Words(chunks(&l, 0.34)),
                Style::Tower => Data::Words(chunks(&l, 0.30)),
                Style::Wall => Data::Words(chunks(&l, 0.42)),
                Style::Marker => Data::Words(chunks(&l, 0.34)),
                Style::Playful => Data::Cards(playful::cards(&l, seed)),
                Style::Loud => Data::Loud(loud::cards(&l, seed)),
                Style::Stack => Data::Screens(stack::screens(&l, 14, 3, seed)),
                Style::Neon => Data::Screens(neon::marked(stack::screens(&l, 19, 2, u32::MAX), seed)),
                Style::Stars => Data::Skies(stars::skies(&l, seed)),
                Style::Shatter => Data::Screens(shatter::phrases(&l)),
                Style::Chat => Data::Talk(chat::Talk::new(&l, song, seed)),
                Style::Typed | Style::Spiral | Style::Book => Data::Lines(l),
            };
            parts.push(Part::new(Some(style), start, seed, data));
        }
        for (n, b) in song.breaks.iter().enumerate() {
            let data = Data::Solo(solo::Solo::new(b, &song.title, n + monitor, salt));
            // Nothing comes before the start of the song.
            let start = if b.start <= 0.0 { -1e6 } else { b.start };
            parts.push(Part::new(None, start, (rnd(seed, 5000 + n as u32) * 1e6) as u32, data));
        }
        parts.sort_by(|a, b| a.start.total_cmp(&b.start));
        let asides = aside::asides(&apart.asides, seed).into_iter().map(|mut a| {
            let mut written = Vec::new();
            a.times(&mut |t, _| written.push(*t));
            (a, written)
        });
        let none = (View { w: 0.0, h: 0.0 }, 0.0, HashMap::new());
        Plan { parts, asides: asides.collect(), spots: RefCell::new(none), moved: false }
    }

    /// Moves everything to when the words are really sung, around the moment `t`.
    pub fn follow(&mut self, x: &Timing, t: f64) {
        if !x.active() && !self.moved {
            return;
        }
        for p in &mut self.parts {
            p.start = if x.active() { x.at(p.written.0, Kind::Start, p.early()) } else { p.written.0 };
        }
        let n = self.at(t);
        let near = if x.active() { n.saturating_sub(3)..(n + 2).min(self.parts.len()) } else { 0..self.parts.len() };
        self.parts[near].iter_mut().for_each(|p| p.retime(x));
        for (a, written) in &mut self.asides {
            // Only those that are near, unless everything goes back.
            if !x.active() || (written[0] - t).abs() < 30.0 {
                let mut all = written.iter();
                a.times(&mut |t, k| {
                    let w = *all.next().unwrap();
                    *t = if x.active() { x.at(w, k, 0.07) } else { w };
                });
            }
        }
        self.moved = x.active();
    }

    fn at(&self, t: f64) -> usize {
        self.parts.partition_point(|p| p.start <= t)
    }

    /// Nobody sings at this moment, so the picture follows the music.
    pub fn solo(&self, t: f64) -> bool {
        self.at(t).checked_sub(1).is_some_and(|i| self.parts[i].style.is_none())
    }

    /// Draws the moment `st.t` and says which background belongs to it.
    pub fn draw(&self, st: &mut Stage) -> Back {
        let n = self.at(st.t);
        if n == 0 {
            return self.parts.first().map_or(Back::plain(&st.pal), |p| p.back(&st.pal));
        }
        let (part, prev) = (&self.parts[n - 1], n.checked_sub(2).map(|i| &self.parts[i]));
        let new = part.back(&st.pal);
        let u = ((st.t - part.start) / CHANGE) as f32;
        let Some(prev) = prev.filter(|_| u < 1.0) else {
            part.draw(st);
            return new;
        };
        let old = prev.back(&st.pal);
        let from = st.out.len();
        prev.draw(st);
        leave(&mut st.out[from..], u, part.seed % 5);
        part.draw(st);
        old.mix(&new, smooth(0.0, 0.8, u))
    }

    /// Draws the ad-libs of this moment over it.
    pub fn draw_asides(&self, st: &mut Stage, back: &Back) {
        for (i, (a, _)) in self.asides.iter().enumerate() {
            if (a.start..a.end + 1.0).contains(&st.t) {
                let spot = self.spot(st, i);
                let n = self.at(st.t).max(1) - 1;
                let flat = self.parts.get(n).is_some_and(|p| p.style == Some(Style::Loud));
                aside::draw(st, a, &spot, back, flat);
            }
        }
    }

    /// Where ad-lib `i` is. It is looked for once and then stays there.
    fn spot(&self, st: &mut Stage, i: usize) -> aside::Spot {
        let mut spots = self.spots.borrow_mut();
        if (spots.0.w, spots.0.h, spots.1) != (st.v.w, st.v.h, st.size) {
            *spots = (st.v, st.size, HashMap::new());
        }
        if let Some(s) = spots.2.get(&i) {
            return *s;
        }
        let a = &self.asides[i].0;
        let mut taken = Vec::new();
        for f in [0.06, 0.2, 0.35, 0.5, 0.65, 0.8, 0.95] {
            let t = a.start + (a.end - a.start) * f;
            let mut ghosts = aside::Ghosts(&mut *st.sp);
            let mut main = Stage { v: st.v, t, pal: st.pal, sp: &mut ghosts, sound: st.sound, size: st.size, lively: st.lively, today: st.today, out: vec![] };
            self.draw(&mut main);
            // Of a wall of words only the bright row counts.
            let wall = self.parts.get(self.at(t).max(1) - 1).is_some_and(|p| p.style == Some(Style::Wall));
            taken.push(aside::taken(&main.out, st.v, if wall { 0.45 } else { 0.15 }));
        }
        let before: Vec<aside::Spot> = (i.saturating_sub(2)..i).filter_map(|k| spots.2.get(&k).copied()).collect();
        let n = self.at(a.start).max(1) - 1;
        let near = self.parts[n.min(self.parts.len().max(1) - 1)..].iter().take_while(|p| p.start < a.end);
        // These fill the whole screen with words or with pages of colour.
        let full = near.into_iter().any(|p| matches!(p.style, Some(Style::Loud | Style::Wall | Style::Book)));
        let s = aside::spot(st.sp, st.v, st.size, a, &taken, &before, full);
        spots.2.insert(i, s);
        s
    }
}

impl aside::Aside {
    fn times(&mut self, f: Visit) {
        f(&mut self.start, Kind::Start);
        self.words.iter_mut().for_each(|w| w.times(f));
        f(&mut self.end, Kind::End);
    }
}

impl Back {
    fn plain(pal: &Palette) -> Back {
        Back { colours: pal.flow, fade: 0.0, light: pal.day, edge: 0.0, shade: 0.0, rim: 0.0, even: 0.0, deep: pal.deep, lift: 1.15 - 0.15 * pal.own, top: 0.72 + 0.28 * pal.own }
    }

    fn mix(&self, o: &Back, t: f32) -> Back {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Back {
            colours: std::array::from_fn(|i| mix4(self.colours[i], o.colours[i], t)),
            fade: m(self.fade, o.fade),
            light: m(self.light, o.light),
            edge: m(self.edge, o.edge),
            shade: m(self.shade, o.shade),
            rim: m(self.rim, o.rim),
            even: m(self.even, o.even),
            deep: mix4(self.deep, o.deep, t),
            lift: m(self.lift, o.lift),
            top: m(self.top, o.top),
        }
    }
}

impl Part {
    fn back(&self, pal: &Palette) -> Back {
        const BLACK: Rgba = [0.0, 0.0, 0.0, 1.0];
        let b = Back::plain(pal);
        // Quiet backgrounds: almost black, or closer to the colour that the user chose.
        let own = pal.own;
        let dim = |c: [Rgba; 5], k: f32| c.map(|c| mix4(mix4(c, BLACK, k), mix4(c, pal.deep, k * 0.55), own));
        // Darker edges would spoil a light background.
        let shade = |k: f32| k * (1.0 - own * (0.65 + 0.35 * pal.day));
        let light = 1.0 + (pal.day - 1.0) * own;
        // A page of one colour, with only a breath of the others.
        let page = |c: Rgba, k: f32| pal.light.map(|l| mix4(c, l, k));
        match self.style {
            None => match &self.data {
                Data::Solo(solo::Solo { kind: solo::Kind::Space, .. }) => Back { colours: dim(pal.flow, 0.80), shade: shade(0.5), ..b },
                _ => Back { colours: dim(pal.flow, 0.62), shade: shade(0.4), ..b },
            },
            Some(Style::Tower) => Back { fade: 1.0, ..b },
            Some(Style::Stack) => Back { edge: 1.0, ..b },
            Some(Style::Neon | Style::Stars) => Back { colours: dim(pal.flow, 0.93), rim: 1.0, ..b },
            Some(Style::Chat) => Back { colours: dim(pal.flow, 0.88).map(|c| mix4(c, clear(pal.deep, 1.0), 0.40 * own)), rim: 0.9, even: 1.0, ..b },
            Some(Style::Shatter) => Back { colours: dim(pal.flow, 0.70), shade: shade(0.35), ..b },
            Some(Style::Book) => Back { colours: page(pal.light[0], 0.45), light, shade: shade(0.35), ..b },
            Some(Style::Marker) => Back { colours: page(pal.light[1], 0.5), light, shade: shade(1.0), ..b },
            Some(Style::Loud) => Back { colours: pal.flow.map(|c| mix4(pal.loud[0], c, own)), light, ..b },
            Some(Style::Playful | Style::Typed) => Back { colours: pal.light, light, ..b },
            Some(Style::Pop | Style::Float | Style::Wall | Style::Spiral) => b,
        }
    }

    fn draw(&self, st: &mut Stage) {
        let style = self.style.unwrap_or(Style::Pop);
        match (&self.data, style) {
            (Data::Solo(s), _) => solo::draw(st, s, self.seed),
            (Data::Pop(s), _) => pop::draw(st, s, self.seed),
            (Data::Cards(c), _) => playful::draw(st, c, self.seed),
            (Data::Loud(c), _) => loud::draw(st, c, self.seed),
            (Data::Screens(s), Style::Neon) => neon::draw(st, s, self.seed),
            (Data::Screens(s), Style::Shatter) => shatter::draw(st, s, self.seed),
            (Data::Screens(s), _) => stack::draw(st, s, self.seed),
            (Data::Skies(s), _) => stars::draw(st, s, self.seed),
            (Data::Talk(c), _) => chat::draw(st, c, self.seed),
            (Data::Words(w), Style::Tower) => tower::draw(st, w, self.seed),
            (Data::Words(w), Style::Wall) => wall::draw(st, w, self.seed),
            (Data::Words(w), Style::Marker) => marker::draw(st, w, self.seed),
            (Data::Words(w), _) => float::draw(st, w, self.seed),
            (Data::Lines(l), Style::Typed) => typed::draw(st, l, self.seed),
            (Data::Lines(l), Style::Book) => book::draw(st, l, self.seed),
            (Data::Lines(l), _) => spiral::draw(st, l, self.seed),
        }
    }
}

/// Moves everything of the old style off the screen.
fn leave(quads: &mut [Quad], u: f32, kind: u32) {
    let u = (u / 0.8).min(1.0);
    let e = u * u * u;
    for q in quads {
        let (mut k, mut dx, mut dy) = (1.0, 0.0, 0.0);
        match kind {
            0 => k = 1.0 + 1.6 * e,
            1 => k = 1.0 - 0.6 * e,
            2 => dx = -2.4 * e,
            3 => dy = 2.4 * e,
            _ => dx = 2.4 * e,
        }
        for p in &mut q.pos {
            p[0] = p[0] * k + dx * p[3];
            p[1] = p[1] * k + dy * p[3];
        }
        match q.fill {
            Fill::Text => q.soft = q.soft.max(4.0 * e),
            Fill::Shards => q.soft += 0.4 * e,
            _ => {}
        }
        q.alpha *= 1.0 - smooth(0.2, 1.0, u);
    }
}

/// Cuts the song into pieces wherever nobody sings and, for a change of style, also
/// every few lines, at natural pauses.
fn split(lines: &[Line], breaks: &[Break], often: bool) -> Vec<std::ops::Range<usize>> {
    let start = |i: usize| lines[i].words.first().map_or(0.0, |w| w.start);
    let end = |i: usize| lines[i].words.last().map_or(0.0, |w| w.end);
    let mut out = Vec::new();
    let mut from = 0;
    for i in 0..lines.len() {
        let last = i + 1 == lines.len();
        let long = if last { 0.0 } else { start(i + 1) - start(from) };
        let pause = if last { 0.0 } else { start(i + 1) - end(i) };
        let count = i + 1 - from;
        let solo = !last && breaks.iter().any(|b| b.start < start(i + 1) && b.end >= start(i + 1) && b.start > start(from));
        let change = long >= 16.0 || pause > 4.0 || (count >= 4 && long >= 5.0) || (count >= 2 && long >= 9.0) || (count >= 2 && long >= 6.0 && pause > 1.0);
        if last || solo || (often && change) {
            out.push(from..i + 1);
            from = i + 1;
        }
    }
    out
}

/// A shuffled order: never the same style twice in a row, never two light backgrounds in
/// a row, and everything comes by before anything repeats. With only a few looks some of
/// that is impossible; then it is as good as it gets.
fn order(show: Show, n: usize, seed: u32) -> Vec<Style> {
    let mut out: Vec<Style> = Vec::new();
    let mut salt = 0;
    let mut shuffle = |v: &mut Vec<Style>| {
        for i in (1..v.len()).rev() {
            salt += 1;
            let j = (rnd(seed ^ 0xBEEF, salt) * (i + 1) as f32) as usize;
            v.swap(i, j.min(i));
        }
    };
    let black = |s: Style| matches!(s, Style::Stack | Style::Neon | Style::Stars | Style::Chat);
    // The black ones look alike, so they stay apart.
    let alike = |a: Style, b: Style| if a == b { 100 } else { (black(a) && black(b)) as u32 };
    let (light, dark): (Vec<_>, Vec<_>) = show.styles().partition(|s| s.light());
    let (mut few, mut many) = if light.len() <= dark.len() { (light, dark) } else { (dark, light) };
    while out.len() < n {
        shuffle(&mut few);
        let mut best = (u32::MAX, vec![]);
        for _ in 0..60 {
            shuffle(&mut many);
            let bad = out.last().iter().map(|l| alike(**l, many[0])).chain(many.windows(2).map(|p| alike(p[0], p[1]))).sum();
            if bad < best.0 {
                best = (bad, many.clone());
            }
            if bad == 0 {
                break;
            }
        }
        // Every one of the fewer kind goes in front of one of the other kind, so rounds
        // always end with that.
        let mut slots = best.1.clone();
        shuffle(&mut slots);
        slots.truncate(few.len());
        let mut rest = few.iter();
        for s in best.1 {
            if slots.contains(&s) {
                out.extend(rest.next());
            }
            out.push(s);
        }
    }
    out.truncate(n);
    out
}

/// The same song always gets the same look.
pub fn seed(title: &str, artist: &str) -> u32 {
    title.bytes().chain([0]).chain(artist.bytes()).fold(0x811C_9DC5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art;
    use crate::lyrics::{parse_lrc, with_title};
    use crate::raster::Shape;
    use std::rc::Rc;

    /// Stands in for the Windows font code: every letter is 0.65 em wide.
    struct Fake(usize);
    const PAD: f32 = 0.2;
    impl Sprites for Fake {
        fn measure(&mut self, t: &str, _: Face) -> f32 {
            t.chars().count() as f32 * 0.65
        }
        fn sprite(&mut self, t: &str, f: Face, em: u32, split: bool) -> Option<Rc<Sprite>> {
            self.0 += 1;
            let em = em as f32;
            let (n, pad) = (if split { t.chars().count() } else { 1 }, em * PAD);
            let adv = self.measure(t, f) * em;
            let cell = adv / n as f32;
            let glyphs = (0..n).map(|i| Glyph { tex_x: i as f32 * (cell + 2.0 * pad), tex_w: cell + 2.0 * pad, x: i as f32 * cell - pad }).collect();
            Some(Rc::new(Sprite { id: self.0, w: n as f32 * (cell + 2.0 * pad), h: em * 1.6, advance: adv, mid: em * 0.8, glyphs }))
        }
        fn shape(&mut self, _: Shape, size: u32) -> Option<Rc<Sprite>> {
            let s = self.sprite("x", Face::Picture, size, false)?;
            Some(Rc::new(Sprite { id: aside::SHAPE, glyphs: s.glyphs.clone(), ..*s }))
        }
    }

    static DAY: std::sync::LazyLock<Today> = std::sync::LazyLock::new(|| Today { time: "23:58".into(), date: "Wednesday, September 30".into(), alpha: 1.0 });

    fn demo() -> Song {
        with_title(Some(&parse_lrc(include_str!("../../tests/data/demo.lrc"), 76.0).unwrap()), "Paper Lanterns", "Someone", 76.0)
    }
    fn frame(p: &Plan, t: f64, v: View) -> (Vec<Quad>, Back) {
        frame_with(p, t, v, 1.0, 1.0)
    }
    fn frame_with(p: &Plan, t: f64, v: View, size: f32, lively: f32) -> (Vec<Quad>, Back) {
        static PAL: std::sync::OnceLock<Palette> = std::sync::OnceLock::new();
        let mut sp = Fake(0);
        let sound = crate::sound::Sound { beat: 0.7, travel: t.max(0.0), ..crate::sound::Sound::calm(t.max(0.0)) };
        let mut st = Stage { v, t, pal: *PAL.get_or_init(|| art::invented(4)), sp: &mut sp, sound, size, lively, today: &DAY, out: vec![] };
        let b = p.draw(&mut st);
        p.draw_asides(&mut st, &b);
        (st.out, b)
    }

    fn check_bounds(show: Show) {
        let odd = parse_lrc("[00:01.00]a\n[00:01.05]the extraordinarily supercalifragilisticexpialidocious\n[00:01.10]no no no no no no no no no no no no\n[00:09.00]夜空に光る星\n[00:12.00]Пак и пак \u{1f525} 24/7 नमस्ते\n[00:40.00]stars", 60.0).unwrap();
        {
            for (song, end) in [(&with_adlibs(), 80.0), (&odd, 45.0), (&with_title(None, "Big (feat. X)", "Y", 60.0), 62.0), (&Song::default(), 3.0)] {
                for (seed, size, lively) in [(1, 0.7, 1.8), (77, 1.4, 0.2)] {
                    let p = Plan::new(song, seed, show);
                    for (w, h) in [(2560.0, 1440.0), (3440.0, 1440.0), (1080.0, 1920.0)] {
                        let mut t = -0.5;
                        while t < end {
                            let (quads, back) = frame_with(&p, t, View { w, h }, size, lively);
                            assert!(quads.len() < 1000, "{show:?} {t}: {}", quads.len());
                            assert!(back.colours.iter().flatten().all(|c| (0.0..=1.0).contains(c)));
                            for q in quads {
                                assert!(q.pos.iter().flatten().chain(q.blur.iter().flatten()).chain(&q.margin).all(|x| x.is_finite()), "{show:?} {t}");
                                assert!((0.0..=1.0).contains(&q.alpha) && q.soft >= 0.0 && q.pos.iter().all(|p| p[3] > 0.0), "{show:?} {t} {q:?}");
                            }
                            t += 0.0731;
                        }
                    }
                }
            }
        }
    }

    macro_rules! bounded {
        ($($name:ident: $show:expr,)*) => { $(#[test] fn $name() { check_bounds($show) })* };
    }
    bounded! {
        pop_is_bounded: Show::only(Style::Pop),
        float_is_bounded: Show::only(Style::Float),
        tower_is_bounded: Show::only(Style::Tower),
        playful_is_bounded: Show::only(Style::Playful),
        typed_is_bounded: Show::only(Style::Typed),
        wall_is_bounded: Show::only(Style::Wall),
        spiral_is_bounded: Show::only(Style::Spiral),
        book_is_bounded: Show::only(Style::Book),
        marker_is_bounded: Show::only(Style::Marker),
        loud_is_bounded: Show::only(Style::Loud),
        stack_is_bounded: Show::only(Style::Stack),
        neon_is_bounded: Show::only(Style::Neon),
        stars_is_bounded: Show::only(Style::Stars),
        shatter_is_bounded: Show::only(Style::Shatter),
        chat_is_bounded: Show::only(Style::Chat),
        mixed_is_bounded: Show::ALL,
    }

    #[test]
    fn something_is_always_on_screen_while_someone_sings() {
        let song = demo();
        for show in Style::ALL.into_iter().map(Show::only).chain([Show::ALL]) {
            let p = Plan::new(&song, 5, show);
            for l in &song.lines {
                for w in &l.words {
                    // By the time a word has been sung it must be up there.
                    let seen = [0.2, 0.3].iter().any(|d| {
                        let (q, _) = frame(&p, w.start + d, View { w: 2560.0, h: 1440.0 });
                        q.iter().any(|q| q.fill.is_text() && q.alpha * q.col_a[3] > 0.5 && on_screen(q))
                    });
                    assert!(seen, "{show:?}: nothing for {w:?}");
                }
            }
        }
    }

    fn on_screen(q: &Quad) -> bool {
        let c = |k: usize| q.pos.iter().map(|p| p[k] / p[3]).sum::<f32>() / 4.0;
        c(0).abs() < 0.95 && c(1).abs() < 0.95
    }

    /// How far the text moves from one picture to the next. `None` = something came or went.
    fn far(a: &[Quad], b: &[Quad]) -> Option<f32> {
        let at = |q: &Quad, i: usize, k: usize| q.pos[i][k] / q.pos[i][3];
        let one = |a: &Quad, b: &Quad| (0..4).map(|i| (at(a, i, 0) - at(b, i, 0)).abs().max((at(a, i, 1) - at(b, i, 1)).abs())).fold(0.0, f32::max);
        let pairs = a.iter().zip(b).filter(|(a, b)| a.alpha > 0.1 && b.alpha > 0.1 && a.fill.is_text() && b.fill.is_text() && (a.size[0] - b.size[0]).abs() < 1.0);
        (a.len() == b.len()).then(|| pairs.map(|(a, b)| one(a, b)).fold(0.0, f32::max))
    }

    /// The singer pauses for 1.6 s before every sixth word, and is half a second late.
    /// While a word is awaited, nothing may jump.
    fn wait(show: Show, seed: u32) {
        let song = demo();
        let words: Vec<f64> = song.lines.iter().flat_map(|l| &l.words).map(|w| w.start).collect();
        let mut late = 0.5;
        let sung: Vec<f64> = words.iter().enumerate().map(|(i, w)| { late += if i % 6 == 5 { 1.6 } else { 0.0 }; w + late }).collect();
        let v = View { w: 2560.0, h: 1440.0 };
        let mut p = Plan::new(&song, seed, show);
        let mut x = Timing::new(&words, 0.0);
        let (mut before, mut speed, mut n): (Option<Vec<Quad>>, f32, u32) = (None, 0.0, 0);
        for i in 0..90 * 60 {
            let t = i as f64 / 60.0;
            x.step(t, 1.0 / 60.0, Some(sung.iter().filter(|s| **s - LEAD <= t).count()));
            p.follow(&x, t);
            assert!(p.parts.windows(2).all(|w| w[0].start <= w[1].start), "{show:?} {t}: out of order");
            let shown = x.count();
            // Long enough after the last word for everything to have settled.
            let quiet = shown > 0 && shown < sung.len() && t - sung[shown - 1] > 1.0 && t < sung[shown] - LEAD && !p.solo(t) && !p.solo(t - 1.0);
            if !quiet {
                (before, speed) = (None, 0.0);
                continue;
            }
            let (q, _) = frame(&p, t, v);
            if let Some(b) = &before {
                n += 1;
                let most = far(&q, b).unwrap_or(0.0);
                // Words fly past faster and faster, and the typewriter hops from letter to letter.
                let fast = if p.parts[p.at(t).max(1) - 1].style == Some(Style::Typed) { 0.4 } else { 0.1 };
                assert!(most < speed + fast, "{show:?} seed {seed} jumps by {most} at {t}");
                speed = most;
                assert!(q.len().abs_diff(b.len()) < 26, "{show:?} seed {seed} at {t}: {} pieces, then {}", b.len(), q.len());
            }
            before = Some(q);
        }
        assert!(n > 200, "{show:?}: {n}");
    }

    fn wait_all(from: usize) {
        for (i, show) in Style::ALL.into_iter().map(Show::only).chain([Show::ALL]).enumerate() {
            if i % 4 == from {
                [3, 8].iter().for_each(|seed| wait(show, *seed));
            }
        }
    }

    #[test]
    fn nothing_jumps_while_a_word_is_awaited_a() {
        wait_all(0);
    }
    #[test]
    fn nothing_jumps_while_a_word_is_awaited_b() {
        wait_all(1);
    }
    #[test]
    fn nothing_jumps_while_a_word_is_awaited_c() {
        wait_all(2);
    }
    #[test]
    fn nothing_jumps_while_a_word_is_awaited_d() {
        wait_all(3);
    }

    /// The demo song with an ad-lib after most lines.
    fn with_adlibs() -> Song {
        const ADD: [&str; 9] = ["yeah", "oh no", "", "skrrt", "all the stars", "hey", "every single one of them", "boom, boom", "ooh"];
        let src = include_str!("../../tests/data/demo.lrc");
        let src: String = src.lines().enumerate().map(|(i, l)| match ADD[i % ADD.len()] {
            "" => format!("{l}\n"),
            a => format!("{l} ({a})\n"),
        }).collect();
        with_title(Some(&parse_lrc(&src, 76.0).unwrap()), "Paper Lanterns", "Someone", 76.0)
    }

    #[test]
    fn adlibs_keep_clear_of_the_lyrics() {
        let song = with_adlibs();
        let v = View { w: 2560.0, h: 1440.0 };
        for style in Style::ALL {
            let (mut over, mut all, mut worst) = (0.0f32, 0.0f32, (0.0, String::new()));
            for seed in [1, 2] {
                let p = Plan::new(&song, seed, Show::only(style));
                assert!(p.asides.len() > 15);
                let mut sp = Fake(0);
                for i in 0..p.asides.len() {
                    let a = &p.asides[i].0;
                    let (mut mine, mut n) = (0.0f32, 0.0f32);
                    for k in 1..7 {
                        let t = a.start + (a.end - a.start) * k as f64 / 7.0;
                        let mut st = Stage { v, t, pal: art::invented(4), sp: &mut sp, sound: Default::default(), size: 1.0, lively: 1.0, today: &DAY, out: vec![] };
                        let spot = p.spot(&mut st, i);
                        assert!(spot.rect()[0] > -v.w * 0.52 && spot.rect()[2] < v.w * 0.52 && spot.rect()[1] > -v.h * 0.5 && spot.rect()[3] < v.h * 0.5, "{style:?} {spot:?}");
                        let mut ghosts = aside::Ghosts(&mut *st.sp);
                        let mut st = Stage { v, t, pal: st.pal, sp: &mut ghosts, sound: st.sound, size: 1.0, lively: 1.0, today: &DAY, out: vec![] };
                        p.draw(&mut st);
                        let r = spot.rect();
                        let cut = |o: &[f32; 4]| (r[2].min(o[2]) - r[0].max(o[0])).max(0.0) * (r[3].min(o[3]) - r[1].max(o[1])).max(0.0) / (spot.w * spot.h);
                        mine += aside::taken(&st.out, v, if style == Style::Wall { 0.45 } else { 0.15 }).iter().map(cut).sum::<f32>().min(1.0);
                        n += 1.0;
                    }
                    if mine / n > worst.0 {
                        worst = (mine / n, format!("{:?} at {:.1} s, seed {seed}", p.spots.borrow().2[&i], a.start));
                    }
                    (over, all) = (over + mine, all + n);
                }
            }
            println!("{style:?}: {:.3} covered, worst {:.2} {}", over / all, worst.0, worst.1);
            // Words that fly off the screen pass by them.
            let most = if style == Style::Pop { 0.09 } else { 0.06 };
            assert!(over / all <= most, "{style:?}: {:.3} covered, worst {:.2} {}", over / all, worst.0, worst.1);
        }
    }

    #[test]
    fn adlibs_come_in_many_ways() {
        let lines = with_adlibs();
        let lines = apart(&lines).asides;
        let mut seen = std::collections::HashSet::new();
        for seed in 0..40 {
            let all = aside::asides(&lines, seed);
            assert_eq!(all.len(), lines.len());
            for w in all.windows(2) {
                assert!(w[0].way != w[1].way, "twice in a row");
            }
            for w in all.windows(3) {
                assert!(w[0].end <= w[2].start + 1e-9 || w[0].end - w[0].start <= 0.21, "three at once");
            }
            let first: std::collections::HashSet<_> = all[..8].iter().map(|a| a.way).collect();
            assert!(first.len() >= 6, "{seed}: {first:?}");
            seen.extend(all.iter().map(|a| a.way));
        }
        assert_eq!(seen.len(), aside::Way::ALL.len());
    }

    #[test]
    fn styles_take_turns() {
        let n = Style::ALL.len();
        let mut firsts = std::collections::HashSet::new();
        for seed in 0..300 {
            let o = order(Show::ALL, 4 * n, seed);
            for p in o.windows(2) {
                assert!(p[0] != p[1] && !(p[0].light() && p[1].light()), "{seed}: {o:?}");
            }
            for s in Style::ALL {
                assert!(o[..2 * n].iter().filter(|x| **x == s).count() == 2, "{s:?} is missing");
            }
            // The start of the song looks the same before and after the lyrics arrive.
            assert_eq!(order(Show::ALL, 3, seed), o[..3]);
            firsts.insert(o[0]);
            // Neighbouring monitors.
            let same = o[..3 * n].iter().zip(&o[3..]).filter(|(a, b)| a == b).count();
            assert!(same <= 6, "{seed}: {same}");
        }
        assert!(firsts.len() >= n - 1, "{firsts:?}");
    }

    #[test]
    fn only_ticked_styles_take_turns() {
        for seed in 1..3000u32 {
            let show = (0..Style::ALL.len()).filter(|i| rnd(seed, *i as u32) < rnd(seed, 99)).fold(None, |s: Option<Show>, i| {
                Some(s.map_or(Show::only(Style::ALL[i]), |s| s.flip(Style::ALL[i])))
            });
            let Some(show) = show else { continue };
            let n = show.count();
            let o = order(show, 3 * n + 2, seed);
            assert_eq!(o.len(), 3 * n + 2);
            for round in o.chunks_exact(n) {
                assert!(show.styles().all(|s| round.contains(&s)), "{o:?}");
            }
            assert!(n == 1 || o.windows(2).all(|p| p[0] != p[1]), "twice in a row: {o:?}");
            let light = show.styles().filter(|s| s.light()).count();
            assert!(2 * light > n || o.windows(2).all(|p| !(p[0].light() && p[1].light())), "two light ones: {o:?}");
        }
    }

    #[test]
    fn ticks_are_remembered() {
        for s in Style::ALL {
            // As older versions wrote it.
            assert_eq!(Show::read(s.key()), Show::only(s));
            // The last one cannot be turned off.
            assert_eq!(Show::only(s).flip(s), Show::only(s));
            assert_eq!(Show::ALL.flip(s).flip(s), Show::ALL);
            assert!(!Show::ALL.flip(s).has(s) && Show::ALL.flip(s).count() == Style::ALL.len() - 1);
        }
        for bits in 1..=Show::ALL.0 {
            assert_eq!(Show::read(&Show(bits).write()), Show(bits));
        }
        assert_eq!(Show::ALL.write(), "all");
        assert_eq!(Show::ALL.flip(Style::Neon).flip(Style::Loud).write(), "all but loud,neon");
        assert_eq!(Show::only(Style::Pop).flip(Style::Stars).write(), "pop,stars");
        for odd in ["", "all", "nonsense", "all but ", "all but nonsense"] {
            assert_eq!(Show::read(odd), Show::ALL, "{odd}");
        }
        assert_eq!(Show::read("nonsense, wall "), Show::only(Style::Wall));
    }

    #[test]
    fn parts_cover_the_song_and_change_often() {
        let song = demo();
        let p = Plan::new(&song, 9, Show::ALL);
        assert!((6..=14).contains(&p.parts.len()), "{}", p.parts.len());
        for w in p.parts.windows(2).filter(|w| w[0].start > 0.0) {
            assert!((3.0..17.0).contains(&(w[1].start - w[0].start)));
        }
        // Lines that never pause still get cut.
        let fast: String = (0..60).map(|i| format!("[{:02}:{:02}.00]one two three four\n", i / 60, i % 60)).collect();
        assert!(Plan::new(&parse_lrc(&fast, 62.0).unwrap(), 1, Show::ALL).parts.len() >= 7);
        let only = Plan::new(&song, 9, Show::only(Style::Wall));
        assert!(only.parts.iter().all(|p| p.style.is_none_or(|s| s == Style::Wall)));
        assert_eq!(only.parts.len(), 2 * song.breaks.len() - only.parts[0].style.is_none() as usize);
        assert!(Plan::new(&Song::default(), 9, Show::ALL).parts.is_empty());
    }

    #[test]
    fn instrumentals_take_turns_and_never_change_halfway() {
        let line = |t: usize| format!("[{:02}:{:02}.00]words to sing\n", t / 60, t % 60);
        let src: String = (0..8).map(|i| line(20 + i * 24) + &line(23 + i * 24)).collect();
        let song = with_title(Some(&parse_lrc(&src, 230.0).unwrap()), "Title", "Artist", 230.0);
        assert_eq!(song.breaks.len(), 9);
        let mut seen = std::collections::HashSet::new();
        for seed in 0..12 {
            for monitor in 0..2 {
                let p = Plan::for_monitor(&song, seed, Show::ALL, monitor);
                let kinds: Vec<solo::Kind> = p.parts.iter().filter_map(|p| if let Data::Solo(s) = &p.data { Some(s.kind) } else { None }).collect();
                assert_eq!(kinds.len(), 9);
                for w in kinds.windows(2) {
                    assert!((w[0] == solo::Kind::Space) != (w[1] == solo::Kind::Space), "{kinds:?}");
                }
                seen.extend(kinds);
                assert!(p.solo(5.0) && !p.solo(21.0) && p.solo(35.0) && p.solo(229.0));
            }
        }
        assert_eq!(seen.len(), 4);
        // Until the lyrics arrive the whole song counts as one instrumental, and the
        // start must look the same before and after.
        let before = Plan::new(&with_title(None, "Title", "Artist", 230.0), 5, Show::ALL);
        let after = Plan::new(&song, 5, Show::ALL);
        let v = View { w: 2560.0, h: 1440.0 };
        let (a, b) = (frame(&before, 2.0, v), frame(&after, 2.0, v));
        assert_eq!(a.1, b.1);
        assert_eq!(a.0.len(), b.0.len());
        assert!(a.0.iter().zip(&b.0).all(|(a, b)| a.pos == b.pos && a.alpha == b.alpha));
    }

    #[test]
    fn something_moves_while_nobody_sings() {
        let song = with_title(None, "Somebody That I Used to Know", "Gotye", 230.0);
        for seed in 0..8 {
            let p = Plan::new(&song, seed, Show::ALL);
            for t in [0.6, 3.0, 7.0, 49.0, 53.0, 120.0, 229.0] {
                let (q, _) = frame(&p, t, View { w: 2560.0, h: 1440.0 });
                assert!(q.iter().filter(|q| q.alpha > 0.15 && on_screen(q)).count() > 10, "{seed} {t}");
            }
        }
    }

    #[test]
    fn quick_words_are_grouped() {
        let l = parse_lrc("[00:10.00]I said we were running out of time tonight baby\n[00:12.00]slow words", 20.0).unwrap().lines;
        let c = chunks(&l, 0.42);
        let seen: Vec<String> = c.iter().flat_map(|w| w.text.split(' ').map(str::to_string).collect::<Vec<_>>()).collect();
        let all: Vec<String> = l.iter().flat_map(|l| l.words.iter().map(|w| w.text.clone())).collect();
        assert_eq!(seen, all);
        let first: Vec<_> = c.iter().filter(|w| w.start < 12.0).collect();
        for w in first.windows(2) {
            assert!(w[1].start - w[0].start >= 0.3, "{first:?}");
        }
    }

    #[test]
    fn pop_and_playful_keep_every_word() {
        let song = demo();
        let all: Vec<_> = song.lines.iter().flat_map(|l| &l.words).map(|w| w.text.clone()).collect();
        let s = pop::shots(&song.lines);
        assert_eq!(s.iter().flat_map(|s| s.lead.iter().chain([&s.big])).map(|w| w.text.clone()).collect::<Vec<_>>(), all);
        let mut tricks = std::collections::HashSet::new();
        for seed in 0..40 {
            let c = playful::cards(&song.lines, seed);
            assert_eq!(c.iter().flat_map(|c| &c.words).map(|w| w.text.clone()).collect::<Vec<_>>(), all);
            assert!(c.windows(2).all(|w| w[0].end <= w[1].start + 1e-9 && w[0].end > w[0].start));
            tricks.extend(c.iter().map(|c| format!("{:?}", c.trick)));
        }
        assert_eq!(tricks.len(), 6, "{tricks:?}");
    }

    #[test]
    fn floating_queue_moves_forward() {
        let w = chunks(&demo().lines, 0.34);
        let mut last = f32::MAX;
        for i in 0..4000 {
            let s = float::queue_slot(&w, 10, i as f64 * 0.01);
            assert!(s <= last + 1e-4);
            last = s;
        }
    }
}
