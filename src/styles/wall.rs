//! Word wall: the word being sung fills the whole screen in rows that slide past
//! each other, with one bright row in the middle.

use crate::lyrics::Word;
use crate::scene::*;
use crate::styles::LEAD;

/// So many rows above and below the middle at the usual size.
const ROWS: f32 = 3.0;

pub fn draw(st: &mut Stage, words: &[Word], seed: u32) {
    let (v, t, pal) = (st.v, st.t, st.pal);
    let tilt = if rnd(seed, 1) < 0.5 { -0.11 } else { 0.09f32 };
    let pitch = v.h * 0.205 * st.size;
    let m = st.lively;
    let rows = (ROWS / st.size).ceil() as i32;
    for r in -rows..=rows {
        // The change ripples outwards from the middle row.
        let late = r.unsigned_abs() as f64 * 0.045 - LEAD;
        let i = words.partition_point(|w| w.start + late <= t);
        for k in i.saturating_sub(2)..i {
            let w = &words[k];
            let born = w.start + late;
            let next = words.get(k + 1).map_or(f64::MAX, |n| n.start + late);
            let dies = next.min(w.end + 2.0 + late);
            const TURN: f64 = 0.17;
            if t > dies + TURN {
                continue;
            }
            let text = w.text.to_uppercase();
            let em = st.fit_in(&text, Face::Sans, v.w * 0.8, pitch / 0.80);
            let Some(s) = st.sp.sprite(&text, Face::Sans, em as u32, false) else { continue };
            let centre = r == 0;
            let cut = st.slices(&s, w, Face::Sans, true);
            let step = s.advance + em * 0.42;
            let n = ((v.w * 1.35 / step).ceil() as i32 + 2).min(26);
            let speed = v.w * (0.045 + 0.02 * rnd(seed ^ 3, (r + 9) as u32)) * m * if (r & 1) == 0 { 1.0 } else { -1.0 };
            let start = rnd(seed ^ k as u32, (r + 20) as u32) * step;
            let alpha = if centre { 1.0 } else { (0.42 - 0.09 * r.abs() as f32).max(0.08) };
            let (a, b) = if centre { (pal.big_a, pal.big_b) } else { (pal.lead, pal.lead) };
            for c in 0..n {
                // One copy sits still in the middle of the bright row.
                let still = centre && c == n / 2;
                let at = move |t: f64| -> Pose {
                    let span = step * n as f32;
                    let x = if centre {
                        (c - n / 2) as f32 * step
                    } else {
                        (c as f32 * step + start + speed * t as f32).rem_euclid(span) - span * 0.5
                    };
                    let open = ease(t, born, TURN) * (1.0 - ease(t, dies, TURN));
                    let kick = (-(t - born).max(0.0) as f32 * 8.0).exp() * m;
                    let shove = kick * v.w * 0.12 * if (r & 1) == 0 { 1.0 } else { -1.0 };
                    let grow = if centre { 1.0 + 0.10 * kick } else { 1.0 };
                    let x = x + shove;
                    let y = r as f32 * pitch * (1.0 + 0.05 * kick);
                    let (sn, cs) = tilt.sin_cos();
                    let p = pose(x * cs - y * sn, x * sn + y * cs).scale(grow).roll(tilt);
                    Pose { sy: p.sy * open.max(0.02), ..p }
                };
                if at(t).x.abs() > v.w * 0.5 + s.advance {
                    continue;
                }
                let open = ease(t, born, TURN) * (1.0 - ease(t, dies, TURN));
                let look = Look { alpha: if centre && !still { 0.5 } else { alpha } * smooth(0.05, 0.6, open), soft: 0.0, col: (a, b) };
                st.sung(&s, &cut, 0.25, look, &at);
            }
        }
    }
}
