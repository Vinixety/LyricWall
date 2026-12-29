//! Loud cards: one word at a time on a flat, strong colour, and each word arrives with
//! another trick.

use super::{chunks, filler};
use crate::lyrics::{Line, Word};
use crate::pictures;
use crate::scene::*;
use crate::styles::LEAD;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trick {
    /// Falls onto the page.
    Slam,
    /// A letter is repeated for as long as the word is sung.
    Stretch,
    /// The page shrinks into a frame.
    Inset,
    /// The letters are torn like paper.
    Torn,
    /// Music notes hop in the corners.
    Notes,
    /// Two halves slide together.
    Halves,
    /// Pale copies spread out behind the word.
    Echo,
}

#[derive(Clone, Debug)]
pub struct Card {
    pub word: Word,
    pub trick: Trick,
    pub start: f64,
    pub end: f64,
    /// Page and text swap their colours.
    pub swap: bool,
    /// So many letters are added when it is stretched.
    more: usize,
}

pub fn cards(lines: &[Line], seed: u32) -> Vec<Card> {
    use Trick::*;
    let words = chunks(lines, 0.32);
    let mut out: Vec<Card> = Vec::new();
    let mut swapped = f64::MIN;
    for (i, w) in words.iter().enumerate() {
        let k = i as u32;
        let (start, hold) = (w.start - LEAD, w.end + 2.2);
        let end = words.get(i + 1).map_or(hold, |n| (n.start - LEAD).min(hold)).max(start + 0.1);
        let len = w.text.chars().count();
        let mut can = vec![Slam, Halves];
        if end - start > 0.45 {
            can.extend([Notes, Echo, Torn, Inset]);
        }
        if end - start > 0.5 && stretch(&w.text, 3).is_some() && !filler(&w.text) {
            can.extend([Stretch, Stretch]);
        }
        if len > 9 {
            can.retain(|t| !matches!(t, Notes));
        }
        let last = [out.last().map(|c| c.trick), out.len().checked_sub(2).map(|n| out[n].trick)];
        can.retain(|t| !last.contains(&Some(*t)));
        let trick = if can.is_empty() { Torn } else { can[(rnd(seed, k) * can.len() as f32) as usize % can.len()] };
        let mut swap = out.last().is_some_and(|c| c.swap);
        // Never often enough to flicker.
        if start - swapped > 2.4 && rnd(seed ^ 77, k) < 0.55 {
            swapped = start;
            swap = !swap;
        }
        out.push(Card { word: w.clone(), trick, start, end, swap, more: (((end - start) / 0.13) as usize).clamp(3, 6) });
    }
    out
}

/// "I'ma" becomes "I'mmmma": returns the text and which letters are the extra ones.
fn stretch(text: &str, more: usize) -> Option<(String, std::ops::Range<usize>)> {
    let c: Vec<char> = text.chars().collect();
    if !(2..=8).contains(&c.len()) || !c.iter().all(|c| c.is_alphabetic() || *c == '\'' || *c == '\u{2019}') || !splittable(text) {
        return None;
    }
    let good = |c: char| "aeiouymnlrsаеиоуъюямнлрс".contains(c);
    // The last one that sounds, but not the last letter if there is a choice.
    let i = (1..c.len()).rev().filter(|i| good(c[*i])).min_by_key(|i| (*i + 1 == c.len()) as u8)?;
    let s = c[..=i].iter().copied().chain(std::iter::repeat_n(c[i], more)).chain(c[i + 1..].iter().copied()).collect();
    Some((s, i + 1..i + 1 + more))
}

const WIPE: f64 = 0.17;
/// How strongly a word on the card shows before it is sung.
const WAIT: f32 = 0.16;

pub fn draw(st: &mut Stage, cards: &[Card], seed: u32) {
    let (v, t, pal) = (st.v, st.t, st.pal);
    let n = cards.partition_point(|c| c.start <= t);
    let Some(i) = n.checked_sub(1) else { return };
    let c = &cards[i];
    let k = i as u32 ^ seed.rotate_left(9);
    let was = i > 0 && cards[i - 1].swap;
    // The other colour slides over the page and away again.
    if c.swap || (was && t < c.start + WIPE) {
        let (from, coming) = (c.start, c.swap && !was);
        let side = if rnd(k, 1) < 0.5 { -1.0 } else { 1.0f32 };
        let at = move |t: f64| {
            let e = ease(t, from, WIPE);
            let x = if coming { 1.0 - e } else if c.swap { 0.0 } else { e };
            pose(side * x * v.w * 1.03, 0.0)
        };
        st.block(Fill::Solid, v.w * 1.02, v.h * 1.02, ink(pal.loud[1]), &at);
    }
    let (page, word, pale) = if c.swap { (pal.loud[1], pal.loud[0], mix4(pal.loud[1], pal.loud[0], 0.20)) } else { (pal.loud[0], pal.loud[1], pal.loud[2]) };
    let (start, end) = (c.start, c.end);
    let gone = 1.0 - smooth(-0.02, 0.10, age(t, end));
    if gone <= 0.0 {
        return;
    }
    let text = c.word.text.as_str();
    let look = ink(word).alpha(gone);
    let m = st.lively;
    let lean = 0.07 * m * (rnd(k, 2) - 0.5);
    let up = rnd(k, 3) < 0.35;
    // Some words are pulled off the page just before the next one.
    let exit = move |t: f64, p: Pose| -> Pose {
        let e = if up { smooth(-0.10, 0.02, age(t, end)) } else { 0.0 };
        Pose { y: p.y - v.h * 0.95 * e * e, ..p }
    };
    let beat = move |t: f64| m * (-(t - start).max(0.0) as f32 * 15.0).exp();
    let creep = move |t: f64| 1.0 + 0.020 * age(t, start).clamp(0.0, 4.0);

    match c.trick {
        Trick::Slam | Trick::Torn | Trick::Notes => {
            let (w, h) = match c.trick {
                Trick::Slam => (0.90, 0.72),
                Trick::Torn => (0.72, 0.50),
                _ => (0.76, 0.50),
            };
            let em = st.fit(text, Face::Sans, v.w * w, v.h * h);
            let Some(s) = st.sp.sprite(text, Face::Sans, em as u32, false) else { return };
            let kick = if c.trick == Trick::Slam { 0.75 } else { 0.30 };
            let first = st.out.len();
            let at = move |t: f64| exit(t, pose(0.0, 0.0).scale((1.0 + kick * beat(t)) * creep(t)).roll(lean));
            let cut = st.slices(&s, &c.word, Face::Sans, false);
            st.sung(&s, &cut, WAIT, look.alpha(smooth(0.0, 0.05, age(t, start))), &at);
            if c.trick == Trick::Torn {
                // Another tear several times a second.
                let turn = ((t - start) * 8.0) as u32 % 7;
                st.out[first..].iter_mut().for_each(|q| q.extra = 1.0 + turn as f32 + 0.07 + 0.10 * rnd(k, 50 + turn));
            }
            if c.trick == Trick::Notes {
                if let Some(p) = pictures::find("music") {
                    let size = v.h.min(v.w) * 0.13;
                    for q in 0..4u32 {
                        let (sx, sy) = ([-1.0, 1.0][q as usize % 2], [-1.0, 1.0][q as usize / 2]);
                        let hop = v.h * 0.02 * ((t - start) * 9.0 + q as f64 * 1.6).sin().abs() as f32;
                        pictures::draw(st, p, sx * v.w * 0.42, sy * v.h * 0.37 - hop, size, sx * 0.25, start + 0.05 * q as f64, end, word);
                    }
                }
            }
        }
        Trick::Stretch => {
            let more = c.more;
            let Some((long, extra)) = stretch(text, more) else { return };
            let em = st.fit(&long, Face::Sans, v.w * 0.86, v.h * 0.60);
            let Some(s) = st.sp.sprite(&long, Face::Sans, em as u32, true) else { return };
            let n = s.glyphs.len();
            let span = ((end - start) * 0.62).min(more as f64 * 0.16);
            let open = |t: f64, g: usize| if extra.contains(&g) { ease(t, start + 0.10 + span * (g - extra.start) as f64 / more as f64, 0.13) } else { 1.0 };
            // Every letter's own width.
            let wide: Vec<f32> = (0..n).map(|g| s.glyphs.get(g + 1).map_or(s.advance + s.glyphs[0].x, |b| b.x) - s.glyphs[g].x).map(|w| w.max(em * 0.1)).collect();
            let total = |t: f64| (0..n).map(|g| wide[g] * open(t, g)).sum::<f32>();
            for g in 0..n {
                let o = open(t, g);
                if o < 0.03 {
                    continue;
                }
                let at = |t: f64| {
                    let left = (0..g).map(|j| wide[j] * open(t, j)).sum::<f32>();
                    exit(t, Pose { sx: open(t, g).max(0.05), ..pose(left + wide[g] * open(t, g) * 0.5 - total(t) * 0.5, 0.0) })
                };
                st.letter(&s, g, look, &at);
            }
        }
        Trick::Inset => {
            let step = |t: f64, from: f64| ease(t, start + from, 0.22);
            for (from, size, col) in [(0.0, 0.86, mix4(page, pale, 0.55)), (0.13, 0.70, pale)] {
                let (w, h) = (v.w * (1.02 - (1.02 - size) * step(t, from)), v.h * (1.02 - (1.02 - size) * step(t, from)));
                st.block(Fill::Solid, w, h, ink(col).alpha(gone), &|_| pose(0.0, 0.0));
            }
            let em = st.fit(text, Face::Sans, v.w * 0.54, v.h * 0.30);
            let Some(s) = st.sp.sprite(text, Face::Sans, em as u32, false) else { return };
            let cut = st.slices(&s, &c.word, Face::Sans, false);
            st.sung(&s, &cut, WAIT, look, &move |t| exit(t, pose(0.0, 0.0).scale(1.0 + 0.45 * beat(t))));
        }
        Trick::Halves => {
            let em = st.fit(text, Face::Sans, v.w * 0.84, v.h * 0.60);
            let Some(s) = st.sp.sprite(text, Face::Sans, em as u32, false) else { return };
            let words = st.slices(&s, &c.word, Face::Sans, false);
            let cut = (s.mid / s.h).clamp(0.2, 0.8);
            for (part, side) in [([0.0, cut], -1.0f32), ([cut, 1.0], 1.0)] {
                let at = move |t: f64| {
                    let e = 1.0 - ease(t, start, 0.20);
                    // They never quite line up again.
                    exit(t, pose(side * (v.w * 0.75 * e * e + em * 0.022), 0.0).scale(creep(t)).roll(lean))
                };
                st.strip(&s, &words, WAIT, part, look, &at);
            }
        }
        Trick::Echo => {
            let em = st.fit(text, Face::Sans, v.w * 0.66, v.h * 0.40);
            let Some(s) = st.sp.sprite(text, Face::Sans, em as u32, false) else { return };
            let cut = st.slices(&s, &c.word, Face::Sans, false);
            for j in (0..=3).rev() {
                let far = j as f32;
                let col = if j == 0 { word } else { mix4(pale, page, 0.22 * (far - 1.0)) };
                let at = move |t: f64| {
                    let e = ease(t, start + 0.04 * j as f64, 0.45);
                    exit(t, pose(0.0, -far * v.h * 0.115 * e).scale((1.0 + 0.16 * far * e) * (1.0 + 0.3 * beat(t))).roll(lean))
                };
                // The copies behind only spread out once the word is sung.
                st.sung(&s, &cut, if j == 0 { WAIT } else { 0.0 }, ink(col).alpha(gone), &at);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_are_repeated_in_the_right_place() {
        assert_eq!(stretch("I'ma", 3).unwrap(), ("I'mmmma".to_string(), 3..6));
        assert_eq!(stretch("mind", 3).unwrap().0, "minnnnd");
        assert_eq!(stretch("no", 2).unwrap().0, "nooo");
        for no in ["a", "24/7", "is fallin'", "supercalifragilistic", "नमस्ते", "夜空", ""] {
            assert!(stretch(no, 3).is_none(), "{no}");
        }
    }
}
