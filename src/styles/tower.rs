//! Word tower: words stack up on the two sides of a corner. Every new word is
//! the biggest and lands at the bottom, while the camera swings to face it.

use crate::lyrics::Word;
use crate::scene::*;
use crate::styles::LEAD;

/// Each word is this much bigger than the one before, so older ones shrink away.
const GROWTH: f64 = 1.17;
const ROW: f32 = 0.83;
const FACING: f32 = 0.34;
const EDGE_ON: f32 = 0.98;

struct Brick {
    em: f32,
    /// Middle of the row, in the scale of the word itself.
    y: f64,
    unit: f64,
    side: f32,
    width: f32,
}

#[derive(Clone, Copy)]
struct Camera {
    y: f64,
    zoom: f64,
    corner: f32,
    /// 1 = facing the right-hand wall, -1 = the left-hand one.
    turn: f32,
}

pub fn draw(st: &mut Stage, words: &[Word], seed: u32) {
    let (v, t, pal) = (st.v, st.t, st.pal);
    let now = words.partition_point(|w| w.start - LEAD <= t);
    if now == 0 {
        return;
    }
    let cur = now - 1;
    // Far enough back that nothing still visible depends on where we begin.
    let first = cur.saturating_sub(70);
    let mut bricks: Vec<Brick> = Vec::new();
    let mut texts = Vec::new();
    let (mut bottom, mut top) = ([0f64; 2], 0f64);
    let mut run = 0;
    let mut side = 1.0f32;
    for (i, w) in words.iter().enumerate().take(cur + 1).skip(first) {
        let text = w.text.to_uppercase();
        let em = st.fit(&text, Face::Serif, v.w * 0.58, v.h * 0.40);
        // Usually alternate, sometimes stay for two in a row.
        let pick = if rnd(seed ^ 5, i as u32) < 0.72 { -side } else { side };
        let pick = if pick == side && run >= 1 { -side } else { pick };
        run = if pick == side { run + 1 } else { 0 };
        side = pick;
        let k = (side > 0.0) as usize;
        let unit = GROWTH.powi((i - first) as i32);
        let row = (em * ROW) as f64 * unit;
        let y0 = bottom[k].max(top);
        top = y0 + row * 0.3;
        bottom[k] = y0 + row;
        bricks.push(Brick { em, y: y0 + row * 0.5, unit, side, width: st.sp.measure(&text, Face::Serif) * em });
        texts.push(text);
    }
    let see = |b: &Brick| Camera {
        y: b.y,
        zoom: 1.0 / b.unit,
        corner: -b.side * (b.width * 0.5 * FACING.cos()).min(v.w * 0.30),
        turn: b.side,
    };
    let last = bricks.len() - 1;
    let to = see(&bricks[last]);
    let from = if last > 0 { see(&bricks[last - 1]) } else { Camera { zoom: to.zoom * 0.6, ..to } };
    let start = words[cur].start - LEAD;
    let gap = words.get(cur + 1).map_or(1.0, |n| n.start - words[cur].start);
    let swing = (gap * 0.7).clamp(0.10, 0.34);
    let camera = move |t: f64| {
        let e = ease(t, start, swing);
        let l = |a: f32, b: f32| a + (b - a) * e;
        Camera {
            y: from.y + (to.y - from.y) * e as f64,
            zoom: (from.zoom.ln() + (to.zoom.ln() - from.zoom.ln()) * e as f64).exp(),
            corner: l(from.corner, to.corner),
            turn: l(from.turn, to.turn),
        }
    };
    let m = st.lively;
    let gone = move |t: f64| ease(t, words[cur].end + 2.2, 0.6);

    for (n, (b, text)) in bricks.iter().zip(&texts).enumerate() {
        let shown = b.em * (b.unit * camera(t).zoom) as f32;
        if shown < v.h * 0.012 {
            continue;
        }
        let Some(s) = st.sp.sprite(text, Face::Serif, b.em as u32, false) else { continue };
        let fresh = n == last;
        let (sy, sside, unit, em, adv, mid) = (b.y, b.side, b.unit, b.em, s.advance, s.mid);
        let at = move |t: f64, x: f32, y: f32, g: Glyph| -> [f32; 3] {
            let c = camera(t);
            let k = (unit * c.zoom) as f32;
            // Along the wall, away from the corner; a small gap keeps the edge clean.
            let along = if sside > 0.0 { g.x + x } else { adv - (g.x + x) } * k + v.h * 0.012;
            let slam = if fresh { em * 0.9 * m.min(1.3) * (-(t - start).max(0.0) as f32 * 15.0).exp() } else { 0.0 };
            let y = ((sy - c.y) * c.zoom) as f32 + (y - mid) * k + slam;
            let turned = (c.turn * sside + 1.0) * 0.5;
            let a = EDGE_ON + (FACING - EDGE_ON) * turned;
            let deep = along * a.sin() * 1.25 + (-y).max(0.0) * 0.32;
            let x = c.corner + sside * along * a.cos();
            let drift = 0.012 * m * ((t * 0.5).sin() as f32);
            let r = -0.045 * c.turn + drift;
            [x * r.cos() - y * r.sin(), x * r.sin() + y * r.cos() + v.h * 0.13 - v.h * 0.4 * gone(t), deep]
        };
        let alpha = if fresh { smooth(0.0, 0.08, (t - start) as f32) } else { smooth(v.h * 0.012, v.h * 0.035, shown) };
        let old = ((last - n) as f32 * 0.09).min(0.45);
        let flash = if fresh { (-(t - start) as f32 * 5.0).exp() * 0.7 } else { 0.0 };
        let col = mix4(mix4(pal.lead, pal.flow[2], old), pal.spark, flash);
        for c in st.slices(&s, &words[first + n], Face::Serif, true) {
            let q = quad(&v, &s, &c.g, t, 0.0, alpha * (1.0 - gone(t)) * c.strength(t, 0.12), (col, col), &|t, x, y| at(t, x, y, c.g));
            st.out.extend(q);
        }
    }
}
