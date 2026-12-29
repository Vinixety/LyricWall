//! Turns outlines (letters, stars, ...) into smooth greyscale pictures.
//!
//! Every pixel gets the exact share of its area that the shape covers, so edges
//! are equally smooth at any size. Windows' own text drawing gives up on
//! smoothing for very large letters, which is why this exists.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Move([f32; 2]),
    Line([f32; 2]),
    Curve([f32; 2], [f32; 2], [f32; 2]),
}

pub type Path = Vec<Seg>;

/// Left, top, right, bottom of the control points (a little generous on curves).
pub fn bounds(p: &[Seg]) -> Option<[f32; 4]> {
    let mut b: Option<[f32; 4]> = None;
    let mut add = |q: &[f32; 2]| {
        let o = b.get_or_insert([q[0], q[1], q[0], q[1]]);
        *o = [o[0].min(q[0]), o[1].min(q[1]), o[2].max(q[0]), o[3].max(q[1])];
    };
    for s in p {
        match s {
            Seg::Move(a) | Seg::Line(a) => add(a),
            Seg::Curve(a, b, c) => [a, b, c].into_iter().for_each(&mut add),
        }
    }
    b
}

/// Reads the exact outline of one letter as Windows stores it (GGO_NATIVE): a list
/// of closed contours made of lines and quadratic curves, with y pointing up.
pub fn native(d: &[u8], unit: f32) -> Path {
    let u16_at = |i: usize| d.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at = |i: usize| d.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    // 16.16 fixed point numbers.
    let point = |i: usize| Some([u32_at(i)? as i32 as f32 / 65536.0 / unit, -(u32_at(i + 4)? as i32 as f32) / 65536.0 / unit]);
    let mut out = Path::new();
    let mut at = 0;
    while let (Some(size), Some(start)) = (u32_at(at), point(at + 8)) {
        if size < 16 {
            break;
        }
        let end = at + size;
        out.push(Seg::Move(start));
        let mut cur = start;
        let mut i = at + 16;
        while i + 4 <= end {
            let (Some(kind), Some(n)) = (u16_at(i), u16_at(i + 2)) else { return out };
            let pts: Vec<[f32; 2]> = (0..n as usize).map_while(|k| point(i + 4 + k * 8)).collect();
            i += 4 + n as usize * 8;
            match kind {
                2 => {
                    // Quadratic: every point but the last pulls the curve towards it.
                    for (k, q) in pts.iter().enumerate().take(pts.len().saturating_sub(1)) {
                        let next = pts[k + 1];
                        let to = if k + 2 == pts.len() { next } else { [(q[0] + next[0]) * 0.5, (q[1] + next[1]) * 0.5] };
                        let third = |a: [f32; 2]| [a[0] + (q[0] - a[0]) * 2.0 / 3.0, a[1] + (q[1] - a[1]) * 2.0 / 3.0];
                        out.push(Seg::Curve(third(cur), third(to), to));
                        cur = to;
                    }
                }
                3 => {
                    for c in pts.chunks_exact(3) {
                        out.push(Seg::Curve(c[0], c[1], c[2]));
                        cur = c[2];
                    }
                }
                _ => {
                    for p in pts {
                        out.push(Seg::Line(p));
                        cur = p;
                    }
                }
            }
        }
        at = end;
    }
    out
}

pub struct Canvas {
    w: usize,
    h: usize,
    /// Change in coverage from the pixel to the left, for every pixel.
    acc: Vec<f32>,
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Self {
        Canvas { w, h, acc: vec![0.0; (w + 2) * h] }
    }

    /// Adds a filled shape, scaled and then moved. Open ends are closed.
    pub fn fill(&mut self, path: &[Seg], scale: f32, dx: f32, dy: f32) {
        let at = |p: [f32; 2]| [p[0] * scale + dx, p[1] * scale + dy];
        let (mut first, mut cur) = ([0.0f32; 2], [0.0f32; 2]);
        for s in path {
            match *s {
                Seg::Move(p) => {
                    self.line(cur, first);
                    first = at(p);
                    cur = first;
                }
                Seg::Line(p) => {
                    self.line(cur, at(p));
                    cur = at(p);
                }
                Seg::Curve(a, b, c) => {
                    let (a, b, c) = (at(a), at(b), at(c));
                    // Enough straight pieces to stay within a hundredth of a pixel.
                    let bend = |p: [f32; 2], q: [f32; 2], r: [f32; 2]| (p[0] - 2.0 * q[0] + r[0]).hypot(p[1] - 2.0 * q[1] + r[1]);
                    let n = ((bend(cur, a, b).max(bend(a, b, c)) * 0.75 / 0.01).sqrt().ceil() as usize).clamp(1, 400);
                    let from = cur;
                    for i in 1..=n {
                        let t = i as f32 / n as f32;
                        let u = 1.0 - t;
                        let k = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                        let p = std::array::from_fn(|j| from[j] * k[0] + a[j] * k[1] + b[j] * k[2] + c[j] * k[3]);
                        self.line(cur, p);
                        cur = p;
                    }
                }
            }
        }
        self.line(cur, first);
    }

    fn line(&mut self, a: [f32; 2], b: [f32; 2]) {
        if a[1] == b[1] || !(a[0] + a[1] + b[0] + b[1]).is_finite() {
            return;
        }
        let (dir, a, b) = if a[1] < b[1] { (1.0, a, b) } else { (-1.0, b, a) };
        let slope = (b[0] - a[0]) / (b[1] - a[1]);
        let mut x = if a[1] < 0.0 { a[0] - a[1] * slope } else { a[0] };
        let wide = self.w as f32;
        for y in (a[1].max(0.0) as usize)..(b[1].ceil().max(0.0) as usize).min(self.h) {
            let row = &mut self.acc[y * (self.w + 2)..][..self.w + 2];
            let dy = ((y + 1) as f32).min(b[1]) - (y as f32).max(a[1]);
            let next = x + slope * dy;
            let d = dy * dir;
            let (x0, x1) = (x.min(next).clamp(0.0, wide), x.max(next).clamp(0.0, wide));
            x = next;
            let (f0, c1) = (x0.floor(), x1.ceil());
            let (i0, i1) = (f0 as usize, c1 as usize);
            if i1 <= i0 + 1 {
                let m = 0.5 * (x0 + x1) - f0;
                row[i0] += d * (1.0 - m);
                row[i0 + 1] += d * m;
                continue;
            }
            // The edge crosses several pixels in this row: share it out.
            let s = 1.0 / (x1 - x0);
            let (e0, e1) = (1.0 - (x0 - f0), 1.0 - (c1 - x1));
            let mut before = 0.0;
            for (i, cell) in row[i0..=i1].iter_mut().enumerate() {
                // Area to the right of the edge, up to and including this pixel.
                let upto = if i == 0 {
                    0.5 * s * e0 * e0
                } else if i0 + i + 1 < i1 {
                    s * (e0 + i as f32 - 0.5)
                } else if i0 + i + 1 == i1 {
                    1.0 - 0.5 * s * e1 * e1
                } else {
                    1.0
                };
                *cell += d * (upto - before);
                before = upto;
            }
        }
    }

    pub fn finish(self) -> Vec<u8> {
        let mut out = vec![0u8; self.w * self.h];
        for (to, from) in out.chunks_exact_mut(self.w).zip(self.acc.chunks_exact(self.w + 2)) {
            let mut sum = 0.0f32;
            for (o, a) in to.iter_mut().zip(from) {
                sum += a;
                *o = (sum.abs().min(1.0) * 255.0 + 0.5) as u8;
            }
        }
        out
    }
}

// ---------------------------------------------------------------- shapes

/// Little drawings, all centred on (0, 0) and one unit across.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Shape {
    Star,
    Spark,
    Asterisk,
}

pub fn shape(s: Shape) -> Path {
    let polar = |r: f32, turn: f32| {
        let a = (turn - 0.25) * std::f32::consts::TAU;
        [r * a.cos(), r * a.sin()]
    };
    let mid = |a: [f32; 2], b: [f32; 2], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
    match s {
        Shape::Star => {
            // Five points with softly rounded corners.
            let p: Vec<[f32; 2]> = (0..10).map(|i| polar(if i % 2 == 0 { 0.54 } else { 0.25 }, i as f32 / 10.0)).collect();
            let mut o = Path::new();
            for i in 0..10 {
                let (a, b, c) = (p[(i + 9) % 10], p[i], p[(i + 1) % 10]);
                let r = if i % 2 == 0 { 0.22 } else { 0.10 };
                let (from, to) = (mid(b, a, r), mid(b, c, r));
                o.push(if i == 0 { Seg::Move(from) } else { Seg::Line(from) });
                o.push(Seg::Curve(mid(from, b, 0.62), mid(to, b, 0.62), to));
            }
            o
        }
        Shape::Spark => {
            // Four points with sides that curve inwards.
            let mut o = vec![Seg::Move(polar(0.5, 0.0))];
            for i in 0..4 {
                let (a, b) = (i as f32 / 4.0, (i + 1) as f32 / 4.0);
                o.push(Seg::Curve(polar(0.13, a), polar(0.13, b), polar(0.5, b)));
            }
            o
        }
        Shape::Asterisk => {
            let mut o = Path::new();
            for i in 0..6 {
                let t = i as f32 / 6.0;
                o.push(Seg::Move([0.0, 0.0]));
                for (r, d) in [(0.10, -0.07), (0.49, -0.040), (0.49, 0.040), (0.10, 0.07)] {
                    o.push(Seg::Line(polar(r, t + d)));
                }
            }
            o
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(px: &[u8]) -> f32 {
        px.iter().map(|&v| v as f32 / 255.0).sum()
    }

    fn circle(r: f32) -> Path {
        let k = 0.552_284_8 * r;
        vec![
            Seg::Move([r, 0.0]),
            Seg::Curve([r, k], [k, r], [0.0, r]),
            Seg::Curve([-k, r], [-r, k], [-r, 0.0]),
            Seg::Curve([-r, -k], [-k, -r], [0.0, -r]),
            Seg::Curve([k, -r], [r, -k], [r, 0.0]),
        ]
    }

    #[test]
    fn covers_the_right_area() {
        for r in [3.3f32, 40.0, 290.7] {
            let n = (r * 2.0 + 6.0) as usize;
            let mut c = Canvas::new(n, n);
            c.fill(&circle(r), 1.0, n as f32 / 2.0 + 0.3, n as f32 / 2.0 - 0.2);
            let (got, want) = (area(&c.finish()), std::f32::consts::PI * r * r);
            assert!((got - want).abs() < want * 0.004 + 0.3, "{r}: {got} instead of {want}");
        }
        // Slanted box, in both directions, and one that sticks out of the picture.
        let slab = |flip: bool| {
            let mut p = [[10.0, 5.0], [90.0, 25.0], [85.0, 45.0], [5.0, 25.0]];
            if flip { p.reverse() }
            p.iter().enumerate().map(|(i, q)| if i == 0 { Seg::Move(*q) } else { Seg::Line(*q) }).collect::<Path>()
        };
        for f in [false, true] {
            let mut c = Canvas::new(100, 50);
            c.fill(&slab(f), 1.0, 0.0, 0.0);
            assert!((area(&c.finish()) - 1700.0).abs() < 1.0);
        }
        let mut c = Canvas::new(60, 20);
        c.fill(&slab(false), 1.0, -40.0, -20.0);
        assert!(area(&c.finish()) > 100.0);
    }

    #[test]
    fn big_slanted_edges_are_smooth() {
        // The complaint this fixes: along a slanted or curved edge, neighbouring
        // rows must step by a fraction of a pixel instead of jumping whole pixels.
        let mut c = Canvas::new(720, 720);
        c.fill(&circle(340.0), 1.0, 360.0, 360.0);
        let px = c.finish();
        let edge = |y: usize| px[y * 720..][..360].iter().map(|&v| 1.0 - v as f32 / 255.0).sum::<f32>();
        for y in 60..300 {
            // A perfect circle bends by less than 0.03 pixels per row here.
            let jump = edge(y + 1) - 2.0 * edge(y) + edge(y - 1);
            assert!(jump.abs() < 0.05, "row {y} jumps by {jump}");
            let want = 360.0 - (340f32.powi(2) - (y as f32 + 0.5 - 360.0).powi(2)).sqrt();
            assert!((edge(y) - want).abs() < 0.25, "row {y}: {} instead of {want}", edge(y));
        }
        let shades: std::collections::HashSet<u8> = px.iter().copied().collect();
        // Windows' own smoothing has 17 shades at best.
        assert!(shades.len() > 150, "only {} shades", shades.len());
    }

    #[test]
    fn holes_stay_open_and_overlaps_stay_solid() {
        let mut hole = circle(20.0);
        let mut inner = circle(10.0);
        // Same direction overlaps...
        let mut c = Canvas::new(50, 50);
        c.fill(&hole, 1.0, 25.0, 25.0);
        c.fill(&inner, 1.0, 25.0, 25.0);
        assert_eq!(c.finish()[25 * 50 + 25], 255);
        // ...the opposite direction cuts out.
        for s in &mut inner {
            let f = |p: [f32; 2]| [p[0], -p[1]];
            *s = match *s { Seg::Move(a) => Seg::Move(f(a)), Seg::Line(a) => Seg::Line(f(a)), Seg::Curve(a, b, c) => Seg::Curve(f(a), f(b), f(c)) };
        }
        hole.extend(inner);
        let mut c = Canvas::new(50, 50);
        c.fill(&hole, 1.0, 25.0, 25.0);
        let px = c.finish();
        assert_eq!((px[25 * 50 + 25], px[25 * 50 + 10]), (0, 255));
    }

    #[test]
    fn shapes_fit_their_box() {
        for s in [Shape::Star, Shape::Spark, Shape::Asterisk] {
            let b = bounds(&shape(s)).unwrap();
            assert!(b.iter().all(|v| v.abs() <= 0.56), "{s:?} {b:?}");
            let mut c = Canvas::new(120, 120);
            c.fill(&shape(s), 100.0, 60.0, 60.0);
            let a = area(&c.finish());
            assert!((1000.0..7000.0).contains(&a), "{s:?} {a}");
        }
    }

    #[test]
    fn reads_the_native_outline_format() {
        // A contour with one line and a run of two linked curves back to the start.
        let mut d: Vec<u8> = Vec::new();
        let pt = |d: &mut Vec<u8>, x: i32, y: i32| {
            d.extend((x << 16).to_le_bytes());
            d.extend((y << 16).to_le_bytes());
        };
        d.extend(((16 + 4 + 8 + 4 + 24) as u32).to_le_bytes());
        d.extend(24u32.to_le_bytes());
        pt(&mut d, 0, 0);
        d.extend([1u16, 1].iter().flat_map(|v| v.to_le_bytes()));
        pt(&mut d, 100, 0);
        d.extend([2u16, 3].iter().flat_map(|v| v.to_le_bytes()));
        pt(&mut d, 100, 60);
        pt(&mut d, 0, 60);
        pt(&mut d, 0, 0);
        let p = native(&d, 100.0);
        assert_eq!(p[..2], [Seg::Move([0.0, 0.0]), Seg::Line([1.0, 0.0])]);
        let Seg::Curve(a, b, c) = p[2] else { panic!() };
        // The curves meet halfway between the two control points, pulled 2/3 towards them.
        assert!((c[0] - 0.5).abs() < 1e-6 && (c[1] + 0.6).abs() < 1e-6, "{c:?}");
        assert!((a[1] + 0.4).abs() < 1e-6 && (b[0] - 5.0 / 6.0).abs() < 1e-6, "{a:?} {b:?}");
        assert!(matches!(p[3], Seg::Curve(_, _, [x, y]) if x == 0.0 && y == 0.0) && p.len() == 4);
        // Cut-off data must not panic.
        for n in 0..d.len() {
            native(&d[..n], 100.0);
        }
    }
}
