//! Neon sentences: black screen with a line of light around it. Letters curve up into
//! place, words that have a picture bring it along inside the sentence, and one word
//! gets selected like with a mouse.

use super::filler;
use super::stack::Screen;
use crate::lyrics::Word;
use crate::pictures;
use crate::scene::*;
use crate::styles::LEAD;

/// The picture that stands in front of a word.
fn icon(w: &str) -> Option<char> {
    let low = w.to_lowercase();
    match low.trim_matches(|c: char| !c.is_alphanumeric()) {
        "you" | "your" | "yours" | "you're" | "you\u{2019}re" | "you'll" | "you\u{2019}ll" | "ти" | "теб" | "tú" | "du" | "toi" => pictures::find("person"),
        w => pictures::find(w),
    }
}

/// The word that gets selected: a strong one that is held for a while.
fn key(sc: &Screen, seed: u32) -> Option<(usize, usize)> {
    let mut best = None;
    let mut top = 0.0;
    for (r, row) in sc.rows.iter().enumerate() {
        for (i, w) in row.iter().enumerate() {
            let len = w.text.chars().count();
            if len >= 3 && !filler(&w.text) {
                let s = len.min(9) as f32 * 0.15 + (w.end - w.start).min(1.5) as f32 + rnd(seed, (r * 16 + i) as u32);
                if s > top {
                    (top, best) = (s, Some((r, i)));
                }
            }
        }
    }
    best
}

/// Settles which word of every screen gets selected. There must be time for it.
pub fn marked(mut screens: Vec<Screen>, seed: u32) -> Vec<Screen> {
    for (i, sc) in screens.iter_mut().enumerate() {
        let at = |w: &Word| (w.end + 0.05).min(sc.end - 0.5).max(w.start + 0.35);
        sc.key = key(sc, own(seed, i)).filter(|(r, k)| at(&sc.rows[*r][*k]) + 0.4 <= sc.end);
    }
    screens
}

fn own(seed: u32, i: usize) -> u32 {
    seed ^ (i as u32).rotate_left(13)
}

pub fn draw(st: &mut Stage, screens: &[Screen], seed: u32) {
    let n = screens.partition_point(|s| s.start <= st.t);
    for i in n.saturating_sub(2)..n {
        if st.t < screens[i].end + 0.25 {
            screen(st, &screens[i], own(seed, i));
        }
    }
}

fn screen(st: &mut Stage, sc: &Screen, seed: u32) {
    let (v, t) = (st.v, st.t);
    let [hot, pale, _] = st.pal.trio;
    let text = mix4(hot, pale, 0.42);
    let dark = mix4([0.03, 0.025, 0.04, 1.0], st.pal.mark[1], st.pal.own);
    let rows = &sc.rows;
    // Pictures: never two in a row, and none twice.
    let mut used: Vec<char> = Vec::new();
    let mut pics: Vec<Vec<Option<char>>> = Vec::new();
    let mut free = true;
    for r in rows {
        pics.push(
            r.iter()
                .map(|w| {
                    let p = icon(&w.text).filter(|p| free && !used.contains(p));
                    free = p.is_none();
                    used.extend(p);
                    p
                })
                .collect(),
        );
    }
    const SPACE: f32 = 0.25;
    const PIC: f32 = 1.02;
    let mut em = v.h * 0.112 * st.size;
    for (r, p) in rows.iter().zip(&pics) {
        let w: f32 = r.iter().zip(p).map(|(w, p)| st.sp.measure(&w.text, Face::Sans) + SPACE + if p.is_some() { PIC + 0.08 } else { 0.0 }).sum();
        em = em.min(v.w * 0.82 / w.max(0.5));
    }
    let pitch = em * 1.32;
    let end = sc.end;
    let begin: Vec<f64> = rows.iter().map(|r| r[0].start - LEAD).collect();
    let height = |t: f64| 1.0 + begin[1..].iter().map(|b| ease(t, *b, 0.3)).sum::<f32>();
    for (r, row) in rows.iter().enumerate() {
        if t < begin[r] {
            break;
        }
        // Width of every word including its picture, and how far it has opened.
        let wide: Vec<(f32, f32)> = row.iter().zip(&pics[r]).map(|(w, p)| (if p.is_some() { em * (PIC + 0.08) } else { 0.0 }, st.sp.measure(&w.text, Face::Sans) * em)).collect();
        let open = |t: f64, i: usize| ease(t, row[i].start - LEAD, 0.26);
        let total = |t: f64| (0..row.len()).map(|i| (wide[i].0 + wide[i].1 + if i > 0 { em * SPACE } else { 0.0 }) * open(t, i)).sum::<f32>();
        let left = |t: f64, i: usize| (0..i).map(|j| (wide[j].0 + wide[j].1 + em * SPACE) * open(t, j)).sum::<f32>() - total(t) * 0.5;
        let y = |t: f64| (r as f32 - (height(t) - 1.0) * 0.5) * pitch;
        for (i, w) in row.iter().enumerate() {
            let from = w.start - LEAD;
            if t < from {
                break;
            }
            // Everything fades out letter by letter, in no particular order.
            let fade = |salt: u32| 1.0 - smooth(0.0, 0.10, age(t, end) - 0.12 * rnd(seed, 200 + r as u32 * 100 + i as u32 * 20 + salt));
            if let Some(p) = pics[r][i] {
                let size = em * PIC;
                if let Some(s) = st.sp.sprite(&p.to_string(), Face::Picture, (size * 0.84) as u32, false) {
                    let at = |t: f64| pose(left(t, i) + size * 0.5, y(t)).scale((1.0 - ring(t - from, 10.0)).max(0.0));
                    st.letter(&s, 0, ink(mix4(hot, pale, 0.12)).alpha(fade(19)), &at);
                }
            }
            let Some(s) = st.text(&w.text, Face::Sans, em) else { continue };
            let chosen = sc.key == Some((r, i));
            // The selection runs backwards from the end of the word.
            let sel = if chosen { selection(w, sc, t) } else { 0.0 };
            let (pad, x1) = (em * 0.07, |t: f64| left(t, i) + wide[i].0 + wide[i].1);
            let reach = (wide[i].1 + 2.0 * pad) * sel;
            if sel > 0.0 {
                st.block(Fill::Solid, reach.max(1.0), em * 1.16, ink(mix4(mix4(hot, pale, 0.55), st.pal.mark[0], st.pal.own)).alpha(fade(18)), &|t| pose(x1(t) + pad - reach * 0.5, y(t)));
            }
            let n = s.glyphs.len();
            let span = ((w.end - w.start) * 0.6).min(n as f64 * 0.055);
            for g in 0..n {
                let b = from + 0.03 + span * g as f64 / n as f64;
                if t < b {
                    break;
                }
                let mx = wide[i].0 + middle(&s, g);
                let at = |t: f64| {
                    let e = 1.0 - ease(t, b, 0.30);
                    pose(left(t, i) + mx - em * 0.12 * e, y(t) + em * 0.62 * e * e).roll(0.55 * e)
                };
                let a = age(t, b);
                let inside = sel > 0.0 && wide[i].1 + pad - reach < middle(&s, g);
                let col = if inside { dark } else { text };
                if !inside {
                    st.letter(&s, g, ink(hot).alpha(0.34 * smooth(0.0, 0.2, a) * fade(g as u32)).soft(4.2), &at);
                }
                st.letter(&s, g, Look { alpha: smooth(0.0, 0.12, a) * fade(g as u32), soft: 2.6 * (1.0 - smooth(0.0, 0.20, a)), col: (col, col) }, &at);
            }
        }
    }
}

/// How much of the word is selected, 0 to 1.
fn selection(w: &Word, sc: &Screen, t: f64) -> f32 {
    let from = (w.end + 0.05).min(sc.end - 0.5).max(w.start + 0.35);
    // Stepwise, a bit like a real hand.
    smooth(0.0, 0.30, age(t, from))
}
