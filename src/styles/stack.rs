//! Stacked lines: on a black screen with glowing edges the words build up into a few
//! rows. The newest word is hot, its row is pale and older rows cool down.

use super::filler;
use crate::lyrics::{Line, Word};
use crate::scene::*;
use crate::styles::LEAD;

/// One screen full of words.
#[derive(Clone, Debug)]
pub struct Screen {
    pub rows: Vec<Vec<Word>>,
    pub start: f64,
    pub end: f64,
    /// Two words in giant letters.
    pub giant: bool,
    /// The word that gets selected (row and place).
    pub key: Option<(usize, usize)>,
}

/// Fills screens with up to `most` rows of about `wide` letters.
pub fn screens(lines: &[Line], wide: usize, most: usize, seed: u32) -> Vec<Screen> {
    let mut out: Vec<Screen> = Vec::new();
    let new = |rows: Vec<Vec<Word>>, giant: bool| Screen { start: rows[0][0].start - LEAD, end: f64::MAX, rows, giant, key: None };
    for (n, l) in lines.iter().enumerate() {
        let mut left = l.words.as_slice();
        while !left.is_empty() {
            let len = |w: &Word| w.text.chars().count();
            let after = left.get(2).map_or(left.last().unwrap().end + 0.3, |w| w.start);
            let big = |w: &Word| (2..=8).contains(&len(w));
            // Never leaves a single word behind.
            if left.len() >= 2 && left.len() != 3 && big(&left[0]) && big(&left[1]) && !(filler(&left[0].text) && filler(&left[1].text))
                && left[1].start - left[0].start > 0.30 && after - left[1].start > 0.30 && rnd(seed ^ 5, (n * 64 + left.len()) as u32) < 0.34
                && !out.last().is_some_and(|s| s.giant)
            {
                out.push(new(left[..2].iter().map(|w| vec![w.clone()]).collect(), true));
                left = &left[2..];
                continue;
            }
            let mut rows: Vec<Vec<Word>> = vec![vec![]];
            let mut chars = 0;
            let mut used = 0;
            for w in left {
                if chars > 0 && chars + len(w) > wide {
                    if rows.len() == most {
                        break;
                    }
                    rows.push(vec![]);
                    chars = 0;
                }
                chars += len(w) + 1;
                rows.last_mut().unwrap().push(w.clone());
                used += 1;
            }
            out.push(new(rows, false));
            left = &left[used..];
        }
    }
    for i in 0..out.len() {
        let hold = out[i].rows.last().unwrap().last().unwrap().end + 2.4;
        out[i].end = out.get(i + 1).map_or(hold, |n| n.start.min(hold)).max(out[i].start + 0.1);
    }
    out
}

pub fn draw(st: &mut Stage, screens: &[Screen], seed: u32) {
    let n = screens.partition_point(|s| s.start <= st.t);
    for i in n.saturating_sub(2)..n {
        if st.t < screens[i].end + 0.2 {
            screen(st, &screens[i], seed ^ (i as u32).rotate_left(11));
        }
    }
}

fn screen(st: &mut Stage, sc: &Screen, seed: u32) {
    let (v, t) = (st.v, st.t);
    let [hot, pale, cool] = st.pal.trio;
    let text = |r: &[Word]| r.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
    let count = sc.rows.len() as f32;
    let (space, high) = (0.24, if sc.giant { 0.98 } else { 1.10 });
    let mut em = v.h * st.size * if sc.giant { 0.40 } else { 0.150 };
    for r in &sc.rows {
        em = em.min(st.fit_in(&text(r), Face::Sans, v.w * if sc.giant { 0.86 } else { 0.80 }, em));
    }
    em = em.min(v.h * 0.82 / (count * high));
    let pitch = em * high;
    let skew = if sc.giant { 0.17 } else { 0.06 };
    let tilt = 0.05 * (rnd(seed, 1) - 0.5);
    let end = sc.end;
    let gone = smooth(0.0, 0.18, age(t, end));
    // Rows move up as new ones begin.
    let begin: Vec<f64> = sc.rows.iter().map(|r| r[0].start - LEAD).collect();
    let height = |t: f64| 1.0 + begin[1..].iter().map(|b| ease(t, *b, 0.24)).sum::<f32>();
    for (r, row) in sc.rows.iter().enumerate() {
        if t < begin[r] {
            break;
        }
        let wide: Vec<f32> = row.iter().map(|w| st.sp.measure(&w.text, Face::Sans) * em).collect();
        let open = |t: f64, i: usize| ease(t, row[i].start - LEAD, 0.20);
        let total = |t: f64| (0..row.len()).map(|i| (wide[i] + if i > 0 { em * space } else { 0.0 }) * open(t, i)).sum::<f32>();
        let next = begin.get(r + 1).copied().unwrap_or(f64::MAX);
        for (i, w) in row.iter().enumerate() {
            let from = w.start - LEAD;
            if t < from {
                break;
            }
            let Some(s) = st.sp.sprite(&w.text, Face::Sans, em as u32, false) else { continue };
            let later = row.get(i + 1).map_or(next, |n| n.start - LEAD);
            let col = mix4(mix4(hot, pale, smooth(0.0, 0.16, age(t, later))), cool, smooth(0.0, 0.25, age(t, next)));
            let fall = 0.5 * (rnd(seed, (r * 16 + i) as u32 + 40) - 0.5);
            let at = |t: f64| -> Pose {
                let left = (0..i).map(|j| (wide[j] + em * space) * open(t, j)).sum::<f32>();
                let shift = if sc.giant { em * 0.30 * (r as f32 - 0.5) } else { 0.0 };
                let x = left + wide[i] * 0.5 - total(t) * 0.5 + shift;
                let y = (r as f32 - (height(t) - 1.0) * 0.5) * pitch;
                let a = 1.0 - ease(t, from, 0.22);
                let e = smooth(0.0, 0.18, age(t, end));
                let p = pose(x + em * 0.5 * a, y).scale((1.0 - 0.45 * a) * (1.0 - 0.18 * e));
                // Giant words are squeezed at first and snap open.
                let p = if sc.giant { Pose { sx: p.sx * (1.0 - 0.40 * a), sy: p.sy * (1.0 + 0.25 * a), ..p } } else { p };
                let (sn, cs) = (tilt + fall * e * 0.4).sin_cos();
                Pose { x: p.x * cs - p.y * sn, y: p.x * sn + p.y * cs, skew, ..p }.roll(tilt + fall * e)
            };
            let a = age(t, from);
            let look = Look { alpha: smooth(0.0, 0.10, a) * (1.0 - gone), soft: 3.0 * (1.0 - smooth(0.0, 0.14, a)) + 3.0 * gone, col: (col, col) };
            st.letter(&s, 0, look, &at);
        }
    }
}
