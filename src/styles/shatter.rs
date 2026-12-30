//! Shattered words: a huge record turns at the bottom of the screen, with the album cover
//! as its label. Above it a few words at a time snap together out of splinters. Small
//! words are in slanted book letters, the others in heavy capitals.

use super::stack::Screen;
use super::{filler, LEAD};
use crate::lyrics::{Line, Word};
use crate::scene::*;

/// Divides the lines into a few words each: a strong word at the end, if possible, and
/// enough time to read them.
pub fn phrases(lines: &[Line]) -> Vec<Screen> {
    let words: Vec<(&Word, bool)> = lines.iter().flat_map(|l| l.words.iter().enumerate().map(|(i, w)| (w, i + 1 == l.words.len()))).collect();
    let mut out: Vec<Vec<Word>> = vec![vec![]];
    let mut chars = 0;
    for (i, (w, last)) in words.iter().enumerate() {
        let now = out.last_mut().unwrap();
        now.push((*w).clone());
        chars += w.text.chars().count() + 1;
        let Some((next, _)) = words.get(i + 1) else { break };
        let (time, more) = (next.start - now[0].start, chars + next.text.chars().count());
        let strong = !filler(&w.text) && w.text.chars().count() >= 3;
        let full = (strong && time >= 0.62) || (more > 18 && time >= 0.42) || more > 28;
        if full || (*last && time >= 0.45) || next.start - w.end > 0.8 {
            out.push(vec![]);
            chars = 0;
        }
    }
    out.retain(|p| !p.is_empty());
    let starts: Vec<f64> = out.iter().map(|p| p[0].start - LEAD).collect();
    out.into_iter()
        .enumerate()
        .map(|(i, p)| {
            let hold = p.last().unwrap().end + 2.6;
            let end = starts.get(i + 1).map_or(hold, |n| n.min(hold)).max(starts[i] + 0.1);
            Screen { rows: vec![p], start: starts[i], end, giant: false, key: None }
        })
        .collect()
}

/// How long the words take to fly apart.
const GONE: f64 = 0.20;

pub fn draw(st: &mut Stage, phrases: &[Screen], seed: u32) {
    let Some(first) = phrases.first() else { return };
    let (v, t) = (st.v, st.t);
    let up = v.h * 0.53;
    let radius = (v.h * 0.50).min(v.w * 0.62);
    record(st, first.start, radius, up);
    // The words are in the middle of what is free above it.
    let y = -v.h * 0.5 + (up - radius + v.h * 0.5) * 0.69;
    let n = phrases.partition_point(|s| s.start <= t);
    for i in n.saturating_sub(2)..n {
        if t < phrases[i].end + GONE {
            phrase(st, &phrases[i], y, seed ^ (i as u32 + 1).rotate_left(9));
        }
    }
}

fn record(st: &mut Stage, from: f64, r: f32, up: f32) {
    let [hot, pale, _] = st.pal.trio;
    let day = st.pal.day;
    let rise = move |t: f64| pose(0.0, up + r * 1.05 * (1.0 - ease(t, from, 0.9)));
    // On a light background it is dark, like a real one.
    let light = mix4(mix4(hot, pale, 0.30), [1.0; 4], 0.35 * day);
    let body = clear(mix4([0.0, 0.0, 0.0, 1.0], st.pal.ink, day * 0.8), 0.42 + 0.50 * day);
    let beat = st.sound.beat * st.lively;
    st.form(Fill::Record, r * 2.0, r * 2.0, 0.85 + 0.45 * beat, Look { alpha: 1.0, soft: 0.0, col: (light, body) }, &rise);
    let turn = move |t: f64| rise(t).roll((t * 0.62).rem_euclid(std::f64::consts::TAU) as f32);
    let label = r * 0.60;
    st.form(Fill::Disc, label * 1.035, label * 1.035, 0.0, ink(clear(light, 1.0)).alpha(0.55), &rise);
    st.form(Fill::Disc, label * 1.02, label * 1.02, 0.0, ink([0.03, 0.03, 0.04, 1.0]), &rise);
    // Seen only if there is no picture at all.
    st.form(Fill::Disc, label * 0.99, label * 0.99, 0.0, ink(mix4(hot, [0.0, 0.0, 0.0, 1.0], 0.25)), &rise);
    st.form(Fill::Cover, label, label, 1.0, ink([1.0; 4]), &turn);
    st.form(Fill::Disc, label * 0.075, label * 0.075, 0.0, ink([0.02, 0.02, 0.03, 1.0]), &rise);
}

fn phrase(st: &mut Stage, p: &Screen, y: f32, seed: u32) {
    let (v, t) = (st.v, st.t);
    let [hot, pale, _] = st.pal.trio;
    let words = &p.rows[0];
    // Without any strong word the last one stands in for it.
    let none = words.iter().all(|w| filler(&w.text));
    let heavy = |i: usize| if none { i + 1 == words.len() } else { !filler(&words[i].text) };
    let texts: Vec<(String, Face, f32)> = (0..words.len())
        .map(|i| if heavy(i) { (words[i].text.to_uppercase(), Face::Sans, 1.0) } else { (words[i].text.to_lowercase(), Face::Book, 1.04) })
        .collect();
    const SPACE: f32 = 0.27;
    let wide: Vec<f32> = texts.iter().map(|(w, f, k)| st.sp.measure(w, *f) * k).collect();
    let all = (wide.iter().sum::<f32>() + SPACE * (wide.len() - 1) as f32).max(0.3);
    let k = st.size;
    let em = (v.h.min(v.w * 0.9) * 0.205 * k).min(v.w * (0.70 * k).clamp(0.5, 0.88) / all).max(12.0).floor();
    let open = |t: f64, i: usize| ease(t, words[i].start - LEAD, 0.24);
    let space = |i: usize| if i > 0 { SPACE } else { 0.0 };
    let total = |t: f64| (0..words.len()).map(|i| (wide[i] + space(i)) * open(t, i)).sum::<f32>();
    let begin = p.start;
    for (i, w) in words.iter().enumerate() {
        let from = w.start - LEAD;
        if t < from {
            break;
        }
        let (text, face, k) = &texts[i];
        let Some(s) = st.sp.sprite(text, *face, (em * k).floor() as u32, false) else { continue };
        let r = |n: u32| rnd(seed, i as u32 * 8 + n);
        let side = if (i as u32 + seed) % 2 == 0 { -1.0 } else { 1.0 };
        let lean = if *face == Face::Book { 0.24 } else { 0.0 };
        let at = |t: f64| {
            let left = (0..i).map(|j| (wide[j] + space(j + 1)) * open(t, j)).sum::<f32>();
            let (e, out) = (1.0 - ease(t, from, 0.22), smooth(0.0, GONE as f32, age(t, p.end)));
            // The whole phrase comes a little closer all the time.
            let near = 0.985 + 0.012 * age(t, begin).clamp(0.0, 5.0);
            let x = left + wide[i] * 0.5 - total(t) * 0.5 + side * 0.85 * e;
            Pose { skew: lean, ..pose(x * em * near, y + em * 0.10 * out).scale(near * (1.0 + 0.10 * e)) }
        };
        let a = age(t, from);
        let gone = smooth(0.0, GONE as f32, age(t, p.end));
        // The last hole wanders through the word and never quite closes.
        let m = st.lively;
        let gap = 0.5 + 0.40 * ((r(0) * 6.3) + a * 0.55 * m).sin();
        // Thin letters need more of themselves to be read.
        let whole = if *face == Face::Book { 0.90 } else { 0.80 };
        let full = whole * smooth(0.02, 0.34, a) + 0.05 * smooth(0.6, 2.4, a) + 0.05 * (a * 1.7 + r(1) * 6.0).sin() * smooth(0.4, 0.9, a);
        let apart = 0.30 * (1.0 - ease(t, from, 0.30)) + 0.012 * st.sound.beat * m + 0.45 * gone;
        let col = if *face == Face::Book { mix4(pale, hot, 0.22) } else { pale };
        let look = Look { alpha: smooth(0.0, 0.05, a) * (1.0 - gone), soft: 0.0, col: (col, mix4(pale, hot, 0.62)) };
        st.shards(&s, Splinters { seed: seed.wrapping_add(i as u32 * 7), full: full * (1.0 - 0.7 * gone), gap, apart }, look, &at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::parse_lrc;

    #[test]
    fn phrases_keep_every_word_and_can_be_read() {
        let song = parse_lrc(include_str!("../../tests/data/demo.lrc"), 76.0).unwrap();
        let p = phrases(&song.lines);
        let all: Vec<&str> = song.lines.iter().flat_map(|l| &l.words).map(|w| w.text.as_str()).collect();
        assert_eq!(p.iter().flat_map(|p| &p.rows[0]).map(|w| w.text.as_str()).collect::<Vec<_>>(), all);
        for w in p.windows(2) {
            assert!(w[0].end <= w[1].start + 1e-9 && w[0].end - w[0].start > 0.35, "{:?}", w[0]);
            assert!(w[0].rows[0].iter().map(|w| w.text.len() + 1).sum::<usize>() < 42);
        }
        assert!(p.iter().filter(|p| p.rows[0].len() > 1).count() > p.len() / 3);
    }
}
