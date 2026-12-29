//! Floating words: upcoming words wait in the distance, fly forward when they
//! are sung, then rush past.

use crate::lyrics::Word;
use crate::scene::*;
use crate::styles::LEAD;

/// 0 = centre stage, 1, 2, 3 = waiting further back, below 0 = flying past.
pub fn queue_slot(words: &[Word], i: usize, t: f64) -> f32 {
    let next = words.partition_point(|w| w.start - LEAD <= t);
    let mut p = -1.0;
    if next > 0 {
        let c = next - 1;
        let began = words[c].start - LEAD;
        let room = words.get(next).map_or(1.0, |n| n.start - words[c].start);
        let f = ((t - began) / (room * 0.85).clamp(0.05, 0.42)).clamp(0.0, 1.0);
        let e = if f < 0.5 { 4.0 * f * f * f } else { 1.0 - (-2.0 * f + 2.0).powi(3) / 2.0 };
        p = c as f64 - 1.0 + e;
        if i <= c {
            // Leave the stage if nothing follows for a while (and stay gone).
            let out = ((t - (words[i].end + 1.6)) / 0.5).clamp(0.0, 1.0);
            return (i as f64 - p - out * out) as f32;
        }
    }
    (i as f64 - p) as f32
}

pub fn draw(st: &mut Stage, words: &[Word], seed: u32) {
    let (v, t, pal) = (st.v, st.t, st.pal);
    let cur = words.partition_point(|w| w.start - LEAD <= t);
    // The queue can hang above or below, and words leave in different directions.
    let m = st.lively;
    let hang = if rnd(seed, 1) < 0.6 { 1.0 } else { -1.0f32 };
    // Far words first, so nearer ones are drawn over them.
    for i in (cur.saturating_sub(3)..(cur + 5).min(words.len())).rev() {
        let w = &words[i];
        let k = queue_slot(words, i, t);
        if !(-1.0..4.0).contains(&k) {
            continue;
        }
        let em = st.fit(&w.text, Face::Sans, v.w * 0.72, v.h * 0.25);
        let Some(s) = st.sp.sprite(&w.text, Face::Sans, em as u32, false) else { continue };
        let side = if i % 2 == 0 { 1.0 } else { -1.0f32 };
        let way = (rnd(seed ^ i as u32, 3) * 3.0) as u32;
        let at = move |t: f64| -> Pose {
            let k = queue_slot(words, i, t);
            let sway = (t * 0.45).sin() as f32 * m;
            let p = if k >= 0.0 {
                let z = 1.0 / (1.0 + 2.0 * k + 0.25 * k * k);
                let x = side * 0.095 * (1.0 - z) * (1.0 - 0.18 * k);
                pose(x * v.w, (-0.26 * (1.0 - z) - 0.024 * k) * v.h * hang).scale(z)
            } else {
                let u = -k;
                let far = u.powf(1.5);
                match way {
                    0 => pose(0.0, 0.75 * far * v.h * hang).scale(1.0 + 2.6 * u),
                    1 => pose(side * 0.9 * far * v.w, 0.2 * far * v.h * hang).scale(1.0 + 1.6 * u).roll(side * 0.5 * far),
                    _ => pose(0.0, 0.0).scale(1.0 + 5.0 * far).roll(side * 0.35 * far),
                }
            };
            let r = p.roll(-0.03 + 0.012 * sway);
            Pose { y: r.y + v.h * 0.03 * hang, yaw: -(0.10 + 0.05 * sway), ..r }
        };
        // Do not tease a word that is still many seconds away.
        let soon = 1.0 - smooth(4.0, 6.0, (w.start - t) as f32);
        let alpha = if k >= 0.0 { smooth(3.9, 2.4, k).mul_add(0.55, 0.45) * smooth(4.0, 3.2, k) } else { 1.0 - smooth(0.05, 0.8, -k) };
        let near = smooth(1.1, 0.1, k.max(0.0));
        let col = mix4(pal.far, pal.near, near);
        let soft = if k < 0.0 { -k * 3.5 } else { 0.0 };
        let cut = st.slices(&s, w, Face::Sans, false);
        st.sung(&s, &cut, 1.0 - 0.62 * near, Look { alpha: alpha * soon, soft, col: (col, mix4(col, pal.spark, 0.18 * near)) }, &at);
    }
}
