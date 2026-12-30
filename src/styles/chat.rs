//! Lock screen chat: the time and the day as on a phone, a line of light around the whole
//! screen, and below them the lyrics as messages. Some are plain, some are bubbles in the
//! accent colour, and some come with the song that is playing.

use super::LEAD;
use crate::lyrics::{is_cjk, Line, Song, Word};
use crate::pictures;
use crate::scene::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Text at the left.
    Plain,
    /// A bubble at the right.
    Bubble,
    /// The song that is playing, with the words underneath.
    Song,
}

pub struct Message {
    pub words: Vec<Word>,
    pub kind: Kind,
    /// The message that this one answers, small above it.
    quote: Option<String>,
    /// Somebody likes it.
    heart: bool,
}

impl Message {
    /// The bubble is there a moment before its first word.
    fn begin(&self) -> f64 {
        self.words[0].start - LEAD - 0.15
    }

    fn end(&self) -> f64 {
        self.words.last().unwrap().end
    }
}

pub struct Talk {
    pub messages: Vec<Message>,
    title: String,
    artist: String,
    length: f64,
}

fn text(words: &[Word]) -> String {
    let mut out = String::new();
    for w in words {
        if gap(out.chars().last(), w.text.chars().next()) {
            out.push(' ');
        }
        out.push_str(&w.text);
    }
    out
}

/// Is there a space between these two letters?
fn gap(a: Option<char>, b: Option<char>) -> bool {
    a.zip(b).is_some_and(|(a, b)| !(is_cjk(a) && is_cjk(b)))
}

impl Talk {
    pub fn new(lines: &[Line], song: &Song, seed: u32) -> Talk {
        let mut parts: Vec<Vec<Word>> = Vec::new();
        for l in lines.iter().filter(|l| !l.words.is_empty()) {
            // Long lines become several messages of about the same length.
            let all: usize = l.words.iter().map(|w| w.text.chars().count() + 1).sum();
            let most = all.div_ceil(all.div_ceil(46).max(1)) + 4;
            let mut len = 0;
            parts.push(vec![]);
            for w in &l.words {
                let n = w.text.chars().count() + 1;
                if len > 0 && len + n > most {
                    parts.push(vec![]);
                    len = 0;
                }
                len += n;
                parts.last_mut().unwrap().push(w.clone());
            }
        }
        let title = song.title.first().cloned().unwrap_or_default();
        // Both sides take turns, one or two messages each, and now and then there is the song.
        const TURNS: [Kind; 4] = [Kind::Plain, Kind::Bubble, Kind::Song, Kind::Bubble];
        let mut turn = (rnd(seed, 1) * 4.0) as usize;
        let mut left = 0;
        let mut messages: Vec<Message> = Vec::new();
        for (i, words) in parts.into_iter().enumerate() {
            let r = |k: u32| rnd(seed, 10 + i as u32 * 4 + k);
            if left == 0 {
                turn += (i > 0) as usize;
                if TURNS[turn % 4] == Kind::Song && title.is_empty() {
                    turn += 2;
                }
                left = match TURNS[turn % 4] {
                    Kind::Song => 1,
                    _ => 1 + (r(0) < 0.62) as usize,
                };
            }
            left -= 1;
            let kind = TURNS[turn % 4];
            let before = messages.last().filter(|m| kind == Kind::Bubble && m.kind != Kind::Bubble && r(1) < 0.75);
            let quote = before.map(|m| text(&m.words));
            messages.push(Message { words, kind, quote, heart: kind == Kind::Plain && r(2) < 0.55 });
        }
        Talk { messages, title, artist: song.title.get(1).cloned().unwrap_or_default(), length: song.length }
    }
}

/// How large a message is, and where its words are.
struct Block {
    w: f32,
    h: f32,
    /// Where the bubble or the text begins: something may be above it.
    top: f32,
    /// Middle of every word, from the left end of the text and from the top of the block.
    at: Vec<[f32; 2]>,
    /// Where the last row ends.
    end: f32,
}

/// Sizes that all messages share.
struct Sizes {
    em: f32,
    wide: f32,
    space: f32,
}

const ROW: f32 = 1.27;
const PAD: [f32; 2] = [0.66, 0.36];

fn block(st: &mut Stage, m: &Message, z: &Sizes) -> Block {
    let em = z.em;
    let most = z.wide * if m.kind == Kind::Song { 0.76 } else { 0.80 } - 2.0 * PAD[0] * em;
    let mut at = Vec::with_capacity(m.words.len());
    let (mut x, mut row, mut widest) = (0.0f32, 0, 0.0f32);
    let mut last = None;
    for w in &m.words {
        let n = st.sp.measure(&w.text, Face::Chat) * em;
        let space = if gap(last, w.text.chars().next()) { z.space } else { 0.0 };
        if x > 0.0 && x + space + n > most {
            (x, row) = (0.0, row + 1);
        } else {
            x += space;
        }
        at.push([x + n * 0.5, row as f32]);
        x += n;
        widest = widest.max(x);
        last = w.text.chars().last();
    }
    let rows = (row + 1) as f32 * ROW * em;
    let (top, h, w) = match m.kind {
        Kind::Plain => (0.0, rows + 0.10 * em, widest),
        Kind::Bubble => {
            let top = if m.quote.is_some() { 1.02 * em } else { 0.0 };
            (top, top + rows - (ROW - 1.0) * em * 0.6 + 2.0 * PAD[1] * em, widest + 2.0 * PAD[0] * em)
        }
        Kind::Song => (2.55 * em, 2.55 * em + rows + 0.34 * em, z.wide * 0.76),
    };
    let first = match m.kind {
        Kind::Plain => 0.5 * ROW * em,
        Kind::Bubble => top + PAD[1] * em + 0.5 * em,
        Kind::Song => top + 0.5 * ROW * em,
    };
    let left = if m.kind == Kind::Plain { 0.0 } else { PAD[0] * em };
    at.iter_mut().for_each(|p| *p = [p[0] + left, first + p[1] * ROW * em]);
    Block { w, h, top, at, end: x + left }
}

pub fn draw(st: &mut Stage, talk: &Talk, seed: u32) {
    let (v, t) = (st.v, st.t);
    let all = &talk.messages;
    let Some(first) = all.first() else { return };
    let wide = (v.w * 0.52).min(v.h * 0.98).max(v.w.min(v.h) * 0.88);
    let em = ((v.h * 0.043).min(wide * 0.055) * st.size).floor();
    let z = Sizes { em, wide, space: em * 0.25 };
    let come = first.begin();
    clock(st, come);

    // From below the clock to the bottom. The newest message is the last one there.
    let (top, bottom) = (-v.h * 0.085, v.h * 0.425);
    let n = all.partition_point(|m| m.begin() <= t);
    let open = |t: f64, i: usize| ease(t, all[i].begin(), 0.34);
    let between = |i: usize| em * if i > 0 && all[i - 1].kind != all[i].kind { 0.62 } else { 0.30 };
    let mut list: Vec<(usize, Block)> = Vec::new();
    let mut filled = 0.0;
    for i in (0..n).rev() {
        if filled > bottom - top + v.h * 0.1 {
            break;
        }
        let b = block(st, &all[i], &z);
        filled += b.h + between(i);
        list.push((i, b));
    }
    // Where everything ends: right below the last message, but never too low.
    let whole = list.last().is_some_and(|l| l.0 == 0);
    let ends = |t: f64| {
        let sum: f32 = list.iter().map(|(i, b)| (b.h + between(*i)) * open(t, *i)).sum();
        if whole { (top + sum).min(bottom) } else { bottom }
    };
    // Top edge of the message that is number `k` in the list, from below.
    let place = |t: f64, k: usize| ends(t) - list[..=k].iter().map(|(i, b)| (b.h + between(*i)) * open(t, *i)).sum::<f32>() + between(list[k].0) * open(t, list[k].0);
    for (k, (i, b)) in list.iter().enumerate() {
        let y = place(t, k);
        let shown = smooth(top - em * 0.9, top - em * 0.1, y) * smooth(0.0, 0.5, open(t, *i));
        if shown > 0.0 {
            // How many newer ones there are.
            let old: f32 = list[..k].iter().map(|(j, _)| open(t, *j)).sum();
            message(st, talk, *i, b, &z, [shown, old], &|t| place(t, k), seed);
        }
    }
    // Somebody is typing.
    let since = if n > 0 { all[n - 1].end() + 0.6 } else { f64::MAX };
    if let Some(next) = all.get(n).filter(|m| t > since && m.begin() - since > 1.1) {
        let a = smooth(0.0, 0.2, age(t, since)) * smooth(0.0, 0.16, age(next.begin(), t));
        let right = next.kind == Kind::Bubble;
        let y = ends(t) + em * 0.95;
        let x = if right { wide * 0.5 - em * 1.5 } else { -wide * 0.5 + em * 1.0 };
        let col = st.pal.trio[1];
        for k in 0..3 {
            let m = st.lively;
            let hop = move |t: f64| (0.5 + 0.5 * (t * 6.0 - k as f64 * 0.9).sin() as f32) * m;
            let glow = 0.35 + 0.45 * hop(t).min(1.0);
            st.block(Fill::Disc, em * 0.27, em * 0.27, ink(col).alpha(a * glow), &move |t| pose(x + (k as f32 - 0.5) * em * 0.42, y - em * 0.13 * hop(t)));
        }
    }
}

/// What the small cards are made of.
fn ground(pal: &Palette) -> Rgba {
    mix4([0.0, 0.0, 0.0, 1.0], clear(pal.deep, 1.0), pal.own)
}

/// The colour of the bubbles and of the text on them. It is the same colour as that of the
/// light around the screen, also when it comes from the album.
pub fn bubble(pal: &Palette) -> [Rgba; 2] {
    [mix4(pal.trio[0], pal.mark[0], pal.own), mix4(clear(pal.deep, 1.0), pal.mark[1], pal.own)]
}

/// How much an old bubble sinks back into the background.
pub const SUNK: f32 = 0.42;

/// Draws one message. `y` gives its top edge at any time.
#[allow(clippy::too_many_arguments)]
fn message(st: &mut Stage, talk: &Talk, i: usize, b: &Block, z: &Sizes, [shown, old]: [f32; 2], y: &dyn Fn(f64) -> f32, seed: u32) {
    let (t, em) = (st.t, z.em);
    let m = &talk.messages[i];
    let [hot, pale, _] = st.pal.trio;
    let ground = ground(&st.pal);
    let [fill, on] = bubble(&st.pal);
    let left = if m.kind == Kind::Bubble { z.wide * 0.5 - b.w } else { -z.wide * 0.5 };
    let from = m.begin();
    // Bubbles pop out of their corner.
    let anchor = [if m.kind == Kind::Bubble { b.w } else { 0.0 }, b.h];
    let swing = if m.kind == Kind::Plain { 0.0 } else { 0.14 + 0.21 * st.lively };
    let size = |t: f64| 1.0 - swing * ring(t - from, 9.0);
    let at = |t: f64, x: f32, dy: f32| {
        let k = size(t);
        pose(left + anchor[0] + (x - anchor[0]) * k, y(t) + anchor[1] + (dy - anchor[1]) * k).scale(k)
    };
    let mut words = (pale, 1.0 - 0.60 * smooth(0.4, 2.2, old));
    match m.kind {
        Kind::Plain => {
            if m.heart {
                // Comes once the message is finished.
                let from = (m.end() + 0.35).max(m.begin() + 0.8);
                if let Some(s) = pictures::find("love").filter(|_| t > from).and_then(|c| st.sp.sprite(&c.to_string(), Face::Picture, (em * 0.62) as u32, false)) {
                    let (x, tilt) = (b.end.max(em) + em * 0.55, 0.25 * (rnd(seed, i as u32) - 0.2));
                    let last = b.at.last().map_or(0.0, |p| p[1]);
                    st.letter(&s, 0, ink(hot).alpha(shown * (1.0 - 0.35 * smooth(0.6, 2.4, old))), &|t| at(t, x, last - em * 0.52).scale((1.0 - ring(t - from, 8.0)).max(0.0)).roll(tilt));
                }
            }
        }
        Kind::Bubble => {
            words = (on, 1.0);
            // The newest one is exactly in the accent colour, older ones sink back.
            let col = mix4(fill, ground, SUNK * (0.7 * smooth(0.0, 1.0, old) + 0.3 * smooth(1.0, 3.0, old)));
            let h = b.h - b.top;
            let round = (em * 0.86 / (h.min(b.w) * 0.5)).min(1.0);
            let mid = [b.w * 0.5, b.top + h * 0.5];
            let glow = 0.42 * (1.0 - smooth(0.0, 1.4, old)) + 0.10;
            st.form(Fill::Card, b.w + em * 0.5, h + em * 0.5, 0.9, ink(fill).alpha(shown * glow * (1.0 - 0.6 * st.pal.day)).soft((em * 0.9).log2()), &|t| at(t, mid[0], mid[1]));
            // The last one of several has the tail.
            let tail = talk.messages.get(i + 1).is_none_or(|n| n.kind != Kind::Bubble || t < n.begin());
            let look = Look { alpha: shown, soft: 0.0, col: (mix4(col, [1.0; 4], 0.07 * (1.0 - st.pal.day)), col) };
            st.form(Fill::Card, b.w, h, round.min(0.999) + if tail { 2.0 } else { 0.0 }, look, &|t| at(t, mid[0], mid[1]));
            if let Some(q) = &m.quote {
                let small = em * 0.47;
                let w = (st.sp.measure(q, Face::Chat) * small + small * 1.3).min(b.w.max(z.wide * 0.42));
                let fit = ((w - small * 1.3) / st.sp.measure(q, Face::Chat).max(0.1)).min(small);
                let (x, y, h) = (b.w - w * 0.5 - em * 0.55, em * 0.44, em * 0.74);
                st.form(Fill::Card, w, h, 1.0, ink(mix4(ground, pale, 0.10)).alpha(shown * 0.85), &|t| at(t, x, y));
                if let Some(s) = st.sp.sprite(q, Face::Chat, fit as u32, false) {
                    st.letter(&s, 0, ink(pale).alpha(shown * 0.62), &|t| at(t, x, y));
                }
                // A little hook joins it to its answer.
                let p = |a: f32| at(t, b.w - em * 0.50 + em * 0.28 * a.sin(), y + em * (0.40 - 0.28 * a.cos()));
                let hook: Vec<[f32; 2]> = (0..7).map(|k| p(k as f32 * 0.26)).map(|p| [p.x, p.y]).collect();
                st.ribbon(&hook, (em * 0.045).max(1.2), em * 0.03, ink(pale).alpha(shown * 0.45));
            }
        }
        Kind::Song => song(st, talk, b, z, shown, &at),
    }
    let (col, strength) = words;
    for (w, p) in m.words.iter().zip(&b.at) {
        let from = w.start - LEAD;
        if t < from {
            break;
        }
        let Some(s) = st.sp.sprite(&w.text, Face::Chat, em as u32, false) else { continue };
        let a = age(t, from);
        // Like being typed: from the left, soft at first.
        let place = |t: f64| at(t, p[0] - em * 0.16 * (1.0 - ease(t, from, 0.18)), p[1]);
        st.letter(&s, 0, Look { alpha: shown * strength * smooth(0.0, 0.11, a), soft: 2.6 * (1.0 - smooth(0.0, 0.16, a)), col: (col, col) }, &place);
    }
}

/// The card with the song that is playing.
fn song(st: &mut Stage, talk: &Talk, b: &Block, z: &Sizes, shown: f32, at: &dyn Fn(f64, f32, f32) -> Pose) {
    let (t, em) = (st.t, z.em);
    let [hot, pale, _] = st.pal.trio;
    let day = st.pal.day;
    let ground = ground(&st.pal);
    let round = |r: f32, w: f32, h: f32| (r / (w.min(h) * 0.5)).min(1.0);
    let mid = [b.w * 0.5, b.h * 0.5];
    let shadow = ink([0.0, 0.0, 0.0, 1.0]).alpha(shown * (0.50 - 0.30 * day)).soft((em * 0.9).log2());
    st.form(Fill::Card, b.w + em * 0.3, b.h + em * 0.3, round(em, b.w, b.h), shadow, &|t| at(t, mid[0], mid[1] + em * 0.18));
    let page = mix4(ground, mix4(pale, hot, 0.25), 0.075 + 0.02 * day);
    st.form(Fill::Card, b.w, b.h, round(em * 0.75, b.w, b.h), Look { alpha: shown * 0.96, soft: 0.0, col: (mix4(page, pale, 0.035), page) }, &|t| at(t, mid[0], mid[1]));
    let side = em * 1.72;
    let c = [PAD[0] * em + side * 0.5, em * 0.52 + side * 0.5];
    st.form(Fill::Card, side + em * 0.2, side + em * 0.2, 0.4, ink(hot).alpha(shown * 0.35 * (1.0 - 0.6 * day)).soft((em * 0.5).log2()), &|t| at(t, c[0], c[1]));
    st.form(Fill::Card, side * 0.99, side * 0.99, 0.28, ink(mix4(hot, ground, 0.3)).alpha(shown), &|t| at(t, c[0], c[1]));
    st.form(Fill::Cover, side, side, 0.28, ink([1.0; 4]).alpha(shown), &|t| at(t, c[0], c[1]));
    let x = c[0] + side * 0.5 + em * 0.5;
    let room = b.w - x - em * 2.0;
    for (text, size, y, alpha) in [(&talk.title, 0.60, 0.80, 1.0), (&talk.artist, 0.47, 1.50, 0.62)] {
        if text.is_empty() {
            continue;
        }
        let size = (em * size).min(room / st.sp.measure(text, Face::Chat).max(0.1));
        if let Some(s) = st.sp.sprite(text, Face::Chat, size as u32, false) {
            st.letter(&s, 0, ink(pale).alpha(shown * alpha), &|t| at(t, x + s.advance * 0.5, y * em));
        }
    }
    // The line below shows how far the song is.
    let (len, y, thick) = (b.w - x - PAD[0] * em, em * 2.06, (em * 0.055).max(1.5));
    st.form(Fill::Round, len, thick, 0.0, ink(pale).alpha(shown * 0.22), &|t| at(t, x + len * 0.5, y));
    let done = if talk.length > 1.0 { (t / talk.length).clamp(0.0, 1.0) as f32 * len } else { 0.0 };
    if done > thick {
        st.form(Fill::Round, done, thick, 0.0, ink(hot).alpha(shown), &|t| at(t, x + done * 0.5, y));
    }
    // Four little bars that dance to the music.
    let s = st.sound;
    for k in 0..4usize {
        let band = s.bands[(k * 5 + 2).min(s.bands.len() - 1)];
        let (w, h) = (em * 0.10, em * (0.14 + 0.46 * band.clamp(0.0, 1.0)));
        let bx = b.w - PAD[0] * em - em * 0.17 * (3 - k) as f32 - w * 0.5;
        st.form(Fill::Round, w, h, 0.0, ink(hot).alpha(shown * 0.9), &|t| at(t, bx, em * 0.80));
    }
}

/// The day and, large below it, the time.
fn clock(st: &mut Stage, from: f64) {
    let (v, t) = (st.v, st.t);
    // Prepared all the time, so that no digit is missing when the minute changes.
    let em = (v.h * 0.215).min(v.w * 0.30);
    let digits: Vec<_> = "0123456789".chars().map(|c| (c, st.sp.sprite(&c.to_string(), Face::Chat, em as u32, false))).collect();
    let day = st.today;
    let alpha = day.alpha * smooth(0.0, 0.4, age(t, from));
    if day.time.is_empty() || alpha <= 0.0 {
        return;
    }
    let col = st.pal.trio[1];
    let drop = move |t: f64| -v.h * 0.03 * (1.0 - ease(t, from, 0.6));
    let small = (v.h * 0.034).min(v.w * 0.05);
    if let Some(s) = st.sp.sprite(&day.date, Face::Chat, small as u32, false) {
        st.letter(&s, 0, ink(col).alpha(alpha * 0.95), &|t| pose(0.0, -v.h * 0.385 + drop(t)));
    }
    // Digits stand closer than in a text, and the colon a little higher.
    let near = 0.96;
    let wide: Vec<f32> = day.time.chars().map(|c| st.sp.measure(&c.to_string(), Face::Chat) * em * near).collect();
    let mut x = -wide.iter().sum::<f32>() * 0.5;
    for (c, w) in day.time.chars().zip(&wide) {
        let s = digits.iter().find(|d| d.0 == c).map(|d| d.1.clone()).unwrap_or_else(|| st.sp.sprite(&c.to_string(), Face::Chat, em as u32, false));
        if let Some(s) = s {
            let (mx, up) = (x + w * 0.5, if c == ':' { em * 0.075 } else { 0.0 });
            // The middle of the ink, not of the letter with its margins.
            st.letter(&s, 0, ink(col).alpha(alpha), &|t| pose(mx, -v.h * 0.262 - up + drop(t)));
        }
        x += w;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::{parse_lrc, with_title};

    #[test]
    fn messages_keep_every_word() {
        let song = with_title(Some(&parse_lrc(include_str!("../../tests/data/demo.lrc"), 76.0).unwrap()), "Title", "Artist", 76.0);
        let all: Vec<&str> = song.lines.iter().flat_map(|l| &l.words).map(|w| w.text.as_str()).collect();
        let mut kinds = std::collections::HashSet::new();
        for seed in 0..40 {
            let t = Talk::new(&song.lines, &song, seed);
            assert_eq!(t.messages.iter().flat_map(|m| &m.words).map(|w| w.text.as_str()).collect::<Vec<_>>(), all);
            assert!(t.messages.iter().all(|m| !m.words.is_empty() && text(&m.words).chars().count() < 60));
            // Never more than two of a kind, and the song only once in a while.
            assert!(t.messages.windows(3).all(|w| w[0].kind != w[1].kind || w[1].kind != w[2].kind));
            assert!(t.messages.windows(4).all(|w| w.iter().filter(|m| m.kind == Kind::Song).count() <= 1));
            assert!(t.messages.iter().any(|m| m.quote.is_some()) && t.messages.iter().any(|m| m.heart));
            kinds.insert(t.messages[0].kind as u8);
        }
        assert_eq!(kinds.len(), 3);
        // Without a title there is nothing to put on the card.
        let bare = Song { title: vec![], ..song.clone() };
        assert!((0..40).all(|s| Talk::new(&song.lines, &bare, s).messages.iter().all(|m| m.kind != Kind::Song)));
    }
}
