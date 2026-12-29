//! Spiral: the lyrics form one long ribbon wound around an invisible column. It
//! turns so that the current word is always in front.

use crate::lyrics::Line;
use crate::scene::*;
use crate::styles::LEAD;

pub fn draw(st: &mut Stage, lines: &[Line], seed: u32) {
    let (v, t, pal) = (st.v, st.t, st.pal);
    let radius = v.h * 0.62;
    let em = v.h * 0.21 * st.size;
    let climb = v.h * 0.40 * st.size.max(1.0); // per full turn
    let way = if rnd(seed, 1) < 0.65 { 1.0 } else { -1.0f32 };

    // Place every word along the ribbon.
    struct Bead<'a> {
        text: &'a str,
        start: f64,
        em: f32,
        x: f32,
        w: f32,
    }
    let mut beads: Vec<Bead> = Vec::new();
    let mut x = 0.0;
    for l in lines {
        for w in &l.words {
            let em = st.fit_in(&w.text, Face::Sans, radius * 1.9, em);
            let width = st.sp.measure(&w.text, Face::Sans) * em;
            beads.push(Bead { text: &w.text, start: w.start, em, x: x + width * 0.5, w: width });
            x += width + em * 0.34;
        }
        x += em * 0.7;
    }
    let now = beads.partition_point(|b| b.start - LEAD <= t);
    let pos: Vec<(f64, f32)> = beads.iter().map(|b| (b.start - LEAD, b.x)).collect();
    let last_end = lines.last().and_then(|l| l.words.last()).map_or(0.0, |w| w.end);
    let front = move |t: f64| -> f32 {
        let n = pos.partition_point(|p| p.0 <= t);
        if n == 0 {
            // Arrive from a little further back.
            return pos.first().map_or(0.0, |p| p.1 - radius * 0.9 * (p.0 - t).min(1.0) as f32);
        }
        let (at, to) = pos[n - 1];
        let from = if n > 1 { pos[n - 2].1 } else { to };
        let gap = pos.get(n).map_or(1.0, |p| p.0 - at);
        from + (to - from) * ease(t, at, (gap * 0.95).clamp(0.12, 0.5))
    };
    let here = front(t);
    let m = st.lively;
    let out = ease(t, last_end + 2.2, 0.8);

    // Far side first, so the front is drawn on top.
    let mut order: Vec<usize> = (0..beads.len()).filter(|&i| ((beads[i].x - here) / radius).abs() < 8.2).collect();
    let depth = |i: usize| 1.0 - ((beads[i].x - here) / radius).cos();
    order.sort_by(|&a, &b| depth(b).total_cmp(&depth(a)));
    for i in order {
        let b = &beads[i];
        let Some(s) = st.text(b.text, Face::Sans, b.em) else { continue };
        let current = i + 1 == now;
        let sung = i < now;
        for g in 0..s.glyphs.len() {
            let along = b.x - b.w * 0.5 + middle(&s, g);
            let turn = (along - here) / radius;
            if turn.abs() > 8.0 {
                continue;
            }
            // Facing us = 1, far side = -1 (and mirrored, as if made of glass).
            let face = turn.cos();
            let glow = if current { smooth(0.0, 0.18, (t - b.start + LEAD) as f32) } else { 0.0 };
            let base = if sung { 0.62 } else { 0.34 };
            let alpha = (base + (1.0 - base) * glow) * (0.10 + 0.90 * smooth(-0.35, 0.6, face)) * (1.0 - smooth(4.5, 8.0, turn.abs()));
            let front = &front;
            let at = move |t: f64| -> Pose {
                let a = (along - front(t)) / radius;
                let pop = if current { 0.10 * m * ring(t - b.start + LEAD, 8.0).max(0.0) } else { 0.0 };
                let p = pose(radius * 1.12 * a.sin(), way * climb * a / std::f32::consts::TAU).scale(1.0 + pop);
                let r = 0.10 * way;
                let (x, y) = (p.x * r.cos() - p.y * r.sin(), p.x * r.sin() + p.y * r.cos());
                Pose { x, y: y + out * v.h * 0.5 * way, z: radius * (1.0 - a.cos()) * 1.25, yaw: a, roll: r, ..p }
            };
            let col = mix4(if sung { pal.near } else { pal.far }, pal.big_a, glow);
            let col = mix4(pal.flow[1], col, 0.35 + 0.65 * smooth(-0.6, 0.5, face));
            let soft = if face < 0.0 { 1.0 - face } else { 0.0 };
            st.letter(&s, g, Look { alpha: alpha * (1.0 - out), soft, col: (col, col) }, &at);
        }
    }
}
