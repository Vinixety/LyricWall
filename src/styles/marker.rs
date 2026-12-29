//! Marked paragraph: the words being sung sit in a bright box in the middle of a small
//! paragraph that scrolls on with every word.

use crate::lyrics::Word;
use crate::scene::*;
use crate::styles::LEAD;

pub fn draw(st: &mut Stage, words: &[Word], _seed: u32) {
    let (v, t, pal) = (st.v, st.t, st.pal);
    let n = words.partition_point(|w| w.start - LEAD <= t);
    let Some(i) = n.checked_sub(1) else { return };
    let from = words[i].start - LEAD;
    let unit = v.h.min(v.w * 0.74);

    // The whole paragraph, a row at a time.
    let mut rows: Vec<String> = vec![String::new()];
    for w in words {
        if rows.last().unwrap().chars().count() + w.text.chars().count() > 34 {
            rows.push(String::new());
        }
        let r = rows.last_mut().unwrap();
        if !r.is_empty() {
            r.push(' ');
        }
        r.push_str(&w.text);
    }
    let small = unit * 0.047;
    let pitch = unit * 0.074;
    let wide = v.w * 0.58;
    let scroll = move |t: f64| 2.0 * (i as f32 - if i > 0 { 1.0 - ease(t, from, 0.32) } else { 0.0 });
    let s = scroll(t);
    for r in s.floor() as i32 - 4..=s.ceil() as i32 + 4 {
        let text = &rows[r.rem_euclid(rows.len() as i32) as usize];
        let d = r as f32 - s;
        // Rows jump over the box in the middle, unseen.
        let near = (d + 0.5).abs() - 0.5;
        let alpha = 0.92 * smooth(-0.42, 0.0, near) * (1.0 - smooth(1.3, 3.0, near));
        if alpha < 0.01 {
            continue;
        }
        let em = st.fit(text, Face::Sans, wide, small);
        let Some(sp) = st.sp.sprite(text, Face::Sans, em as u32, false) else { continue };
        let half = sp.advance * 0.5;
        let at = move |t: f64| {
            let d = r as f32 - scroll(t);
            pose(-wide * 0.5 + half, (d + 0.5) * pitch + unit * (-0.088 + 0.176 * smooth(-1.0, 0.0, d)))
        };
        st.letter(&sp, 0, ink(pal.ink).alpha(alpha).soft(0.5 + 1.5 * near.max(0.0)), &at);
    }

    // The box, with the words around it.
    let size = |st: &mut Stage, w: &Word| -> (f32, f32) {
        let em = st.fit(&w.text, Face::Sans, v.w * 0.50, unit * 0.150);
        (em, st.sp.measure(&w.text, Face::Sans) * em + em * 0.36)
    };
    let (em, w1) = size(st, &words[i]);
    let w0 = if i > 0 { size(st, &words[i - 1]).1 } else { w1 * 0.3 };
    let grow = move |t: f64| w0 + (w1 - w0) * ease(t, from, 0.16);
    let kick = move |t: f64| 1.0 + 0.10 * (-(t - from).max(0.0) as f32 * 13.0).exp();
    let little = unit * 0.056;
    for (k, side) in [(i.checked_sub(1), -1.0f32), (Some(i + 1), 1.0)] {
        let Some(w) = k.and_then(|k| words.get(k)) else { continue };
        let em = st.fit(&w.text, Face::Sans, v.w * 0.22, little);
        let Some(s) = st.sp.sprite(&w.text, Face::Sans, em as u32, false) else { continue };
        let half = s.advance * 0.5;
        let at = move |t: f64| pose(side * (grow(t) * 0.5 + unit * 0.022 + half) + unit * 0.12 * (1.0 - ease(t, from, 0.24)), em * 0.02);
        st.letter(&s, 0, ink(pal.ink).alpha(smooth(0.0, 0.14, age(t, from))), &at);
    }
    let bw = grow(t);
    st.block(Fill::Solid, bw, em * 1.10, ink(pal.pen), &move |t| pose(0.0, 0.0).scale(kick(t)));
    if let Some(s) = st.sp.sprite(&words[i].text, Face::Sans, em as u32, false) {
        let col = mix4(pal.ink, pal.ink2, if pal.night() { 0.0 } else { 0.25 });
        let cut = st.slices(&s, &words[i], Face::Sans, false);
        st.sung(&s, &cut, 0.22, ink(col).alpha(smooth(0.0, 0.05, age(t, from))), &move |t| pose(0.0, 0.0).scale(kick(t)));
    }
}
