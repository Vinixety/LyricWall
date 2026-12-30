//! Turns "song + playback time" into textured quads. Everything here is a pure
//! function of time, so seeking, pausing and resuming can never get out of step.

use crate::lyrics::{is_mark, Word};
use crate::raster::Shape;
use crate::sound::Sound;
use crate::styles::LEAD;
use std::rc::Rc;

pub type Rgba = [f32; 4];

/// Ways to show the lyrics.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Style {
    Pop,
    Float,
    Tower,
    Playful,
    Typed,
    Wall,
    Spiral,
    Book,
    Marker,
    Loud,
    Stack,
    Neon,
    Stars,
    Shatter,
    Chat,
}

impl Style {
    pub const ALL: [Style; 15] = [
        Style::Pop, Style::Float, Style::Tower, Style::Playful, Style::Typed, Style::Wall, Style::Spiral, Style::Book, Style::Marker,
        Style::Loud, Style::Stack, Style::Neon, Style::Stars, Style::Shatter, Style::Chat,
    ];

    /// These sit on a light background in the song's colour.
    pub fn light(self) -> bool {
        matches!(self, Style::Playful | Style::Typed | Style::Book | Style::Marker | Style::Loud)
    }
    /// Short name for the settings file.
    pub fn key(self) -> &'static str {
        ["pop", "float", "tower", "playful", "typed", "wall", "spiral", "book", "marker", "loud", "stack", "neon", "stars", "shatter", "chat"][self as usize]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Face {
    Sans,
    Serif,
    Script,
    Picture,
    /// Ordinary book letters.
    Book,
    /// Letters as on a phone.
    Chat,
}

/// Colours taken from the album art.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub lead: Rgba,
    pub big_a: Rgba,
    pub big_b: Rgba,
    pub near: Rgba,
    pub far: Rgba,
    pub shadow: Rgba,
    /// Text on the light background, and a second colour for the current word.
    pub ink: Rgba,
    pub ink2: Rgba,
    /// The coloured page that swings over the light background.
    pub panel: Rgba,
    /// A strong flat page, the text on it, and a paler version of the page.
    pub loud: [Rgba; 3],
    /// The highlighter.
    pub pen: Rgba,
    /// Three colours that glow on black: strong, almost white, and another one.
    pub trio: [Rgba; 3],
    /// A strong block and the text on it.
    pub mark: [Rgba; 2],
    /// Fresh words flash up in this colour.
    pub spark: Rgba,
    /// The middle of the screen when the colours only glow at the edges.
    pub deep: Rgba,
    /// 1 = the user chose the background, so every look stands on it. 0 = the looks have
    /// backgrounds of their own in the cover's colours.
    pub own: f32,
    /// 1 = the chosen background is a light one.
    pub day: f32,
    /// Moving background colours: dark, main, bright, and two others from the cover.
    pub flow: [Rgba; 5],
    pub light: [Rgba; 5],
}

impl Palette {
    pub fn mix(&self, o: &Palette, t: f32) -> Palette {
        let m = |a: Rgba, b: Rgba| mix4(a, b, t);
        Palette {
            lead: m(self.lead, o.lead),
            big_a: m(self.big_a, o.big_a),
            big_b: m(self.big_b, o.big_b),
            near: m(self.near, o.near),
            far: m(self.far, o.far),
            shadow: m(self.shadow, o.shadow),
            ink: m(self.ink, o.ink),
            ink2: m(self.ink2, o.ink2),
            panel: m(self.panel, o.panel),
            pen: m(self.pen, o.pen),
            loud: std::array::from_fn(|i| m(self.loud[i], o.loud[i])),
            trio: std::array::from_fn(|i| m(self.trio[i], o.trio[i])),
            mark: std::array::from_fn(|i| m(self.mark[i], o.mark[i])),
            spark: m(self.spark, o.spark),
            deep: m(self.deep, o.deep),
            own: self.own + (o.own - self.own) * t,
            day: self.day + (o.day - self.day) * t,
            flow: std::array::from_fn(|i| m(self.flow[i], o.flow[i])),
            light: std::array::from_fn(|i| m(self.light[i], o.light[i])),
        }
    }
}

/// One letter (or a whole word) inside a text texture, in texture pixels.
#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    pub tex_x: f32,
    pub tex_w: f32,
    /// Where that rectangle's left edge sits when the word is laid out.
    pub x: f32,
}

/// One word of a text that is drawn as one piece.
#[derive(Clone, Copy, Debug)]
pub struct Slice {
    pub g: Glyph,
    /// Where it begins in the whole piece.
    pub dx: f32,
    pub start: f64,
}

impl Slice {
    /// `wait` before it is sung, then 1.
    pub fn strength(&self, t: f64, wait: f32) -> f32 {
        wait + (1.0 - wait) * smooth(-LEAD as f32, 0.03, (t - self.start) as f32)
    }
}

#[derive(Debug)]
pub struct Sprite {
    pub id: usize,
    pub w: f32,
    pub h: f32,
    /// Layout width of the text itself, without padding.
    pub advance: f32,
    /// Distance from the texture's top to the middle of a capital letter.
    pub mid: f32,
    pub glyphs: Vec<Glyph>,
}

/// Supplies text textures. The real one asks Windows for letter shapes, tests use a fake.
pub trait Sprites {
    /// Width of `text` when the font size is 1.
    fn measure(&mut self, text: &str, face: Face) -> f32;
    fn sprite(&mut self, text: &str, face: Face, em: u32, split: bool) -> Option<Rc<Sprite>>;
    fn shape(&mut self, shape: Shape, size: u32) -> Option<Rc<Sprite>>;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fill {
    Text,
    Solid,
    Disc,
    /// A rectangle with completely round ends.
    Round,
    /// A piece of a glowing line. Pieces share their ends, so the line has no seams.
    Ribbon,
    /// The uneven stripe of a highlighter pen.
    Pen,
    /// Text in splinters: some are filled, of the others only the edge can be seen.
    Shards,
    /// A rectangle with rounded corners.
    Card,
    /// The album cover, with rounded corners as well.
    Cover,
    /// A vinyl record with light on it.
    Record,
}

impl Fill {
    pub fn is_text(self) -> bool {
        matches!(self, Fill::Text | Fill::Shards)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Quad {
    pub sprite: usize,
    pub fill: Fill,
    /// Size of the rectangle in pixels before it is placed.
    pub size: [f32; 2],
    pub pos: [[f32; 4]; 4],
    /// Texture rectangle: u0, v0, u1, v1.
    pub uv: [f32; 4],
    /// How far the quad extends past its rectangle, to leave room for blur.
    pub margin: [f32; 2],
    /// Motion blur at each corner, in rectangle units.
    pub blur: [[f32; 2]; 4],
    pub col_a: Rgba,
    pub col_b: Rgba,
    pub alpha: f32,
    /// Extra softness: a blur of 2^soft texture pixels. Shards: how far apart they are.
    pub soft: f32,
    /// Text: how torn it looks. Ribbon: how much of it is core instead of glow.
    /// Pen: which stripe it is. Card and cover: how round the corners are, 1 = completely.
    /// Record: how strong the light on it is. Shards: which ones, and how many are filled.
    pub extra: f32,
}

// ---------------------------------------------------------------- helpers

pub(crate) fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub(crate) fn mix4(a: Rgba, b: Rgba, t: f32) -> Rgba {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// Cheap repeatable randomness in 0..1.
pub(crate) fn rnd(seed: u32, salt: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

#[derive(Clone, Copy)]
pub struct View {
    pub w: f32,
    pub h: f32,
}

impl View {
    /// Pixels from screen centre (y down, z away from the viewer) to clip space.
    fn project(&self, p: [f32; 3]) -> [f32; 4] {
        let w = (1.0 + p[2] / (1.6 * self.h)).max(0.15);
        [p[0] * 2.0 / self.w, -p[1] * 2.0 / self.h, 0.5 * w, w]
    }
    fn px(&self, c: [f32; 4]) -> [f32; 2] {
        [c[0] / c[3] * self.w * 0.5, -c[1] / c[3] * self.h * 0.5]
    }
}

const FRAME: f64 = 1.0 / 60.0;

/// Builds a quad for a rectangle whose placement is `at(time, x, y)`, deriving
/// motion blur from how far each corner travelled during the last 1/60 second.
#[allow(clippy::too_many_arguments)]
pub(crate) fn quad(
    v: &View, sp: &Sprite, g: &Glyph, t: f64, soft: f32, alpha: f32, col: (Rgba, Rgba),
    at: &dyn Fn(f64, f32, f32) -> [f32; 3],
) -> Option<Quad> {
    build_quad(v, sp.id, Fill::Text, [g.tex_w, sp.h], [g.tex_x / sp.w, 0.0, (g.tex_x + g.tex_w) / sp.w, 1.0], t, soft, alpha, col, at)
}

#[allow(clippy::too_many_arguments)]
fn build_quad(
    v: &View, sprite: usize, fill: Fill, size: [f32; 2], uv: [f32; 4], t: f64, soft: f32, alpha: f32, col: (Rgba, Rgba),
    at: &dyn Fn(f64, f32, f32) -> [f32; 3],
) -> Option<Quad> {
    if alpha <= 0.004 {
        return None;
    }
    let corner = |time: f64, q: [f32; 2]| v.project(at(time, q[0] * size[0], q[1] * size[1]));
    const Q: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    let now = Q.map(|q| v.px(corner(t, q)));
    let was = Q.map(|q| v.px(corner(t - FRAME, q)));
    let ex = [now[1][0] - now[0][0], now[1][1] - now[0][1]];
    let ey = [now[2][0] - now[0][0], now[2][1] - now[0][1]];
    let det = ex[0] * ey[1] - ex[1] * ey[0];
    if !det.is_finite() || det.abs() < 0.5 {
        return None;
    }
    let mut blur = [[0f32; 2]; 4];
    for i in 0..4 {
        let d = [now[i][0] - was[i][0], now[i][1] - was[i][1]];
        blur[i] = [
            ((d[0] * ey[1] - d[1] * ey[0]) / det).clamp(-1.6, 1.6),
            ((ex[0] * d[1] - ex[1] * d[0]) / det).clamp(-1.6, 1.6),
        ];
    }
    let reach = |k: usize| blur.iter().fold(0f32, |m, b| m.max(b[k].abs())) * 0.5 + 0.01;
    // Drawn shapes need room for their own smooth edge as well.
    let edge = match fill {
        Fill::Text => 0.0,
        Fill::Shards => soft * size[1],
        _ => 1.5 + if soft > 0.05 { soft.exp2() } else { 0.0 },
    };
    let m = [reach(0) + edge / ex[0].hypot(ex[1]).max(0.5), reach(1) + edge / ey[0].hypot(ey[1]).max(0.5)];
    let pos = Q.map(|q| {
        corner(t, [
            if q[0] > 0.5 { 1.0 + m[0] } else { -m[0] },
            if q[1] > 0.5 { 1.0 + m[1] } else { -m[1] },
        ])
    });
    Some(Quad {
        sprite,
        fill,
        size,
        pos,
        uv,
        margin: m,
        blur,
        col_a: col.0,
        col_b: col.1,
        alpha: alpha.min(1.0),
        soft,
        extra: 0.0,
    })
}

// ---------------------------------------------------------------- stage

/// Where something is placed: position, size, and turns around the three axes.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub sx: f32,
    pub sy: f32,
    /// Leans the shape like italics.
    pub skew: f32,
    pub roll: f32,
    /// Turns like a door, and like a cat flap.
    pub yaw: f32,
    pub pitch: f32,
}

pub fn pose(x: f32, y: f32) -> Pose {
    Pose { x, y, z: 0.0, sx: 1.0, sy: 1.0, skew: 0.0, roll: 0.0, yaw: 0.0, pitch: 0.0 }
}

impl Pose {
    pub fn scale(self, s: f32) -> Pose {
        Pose { sx: self.sx * s, sy: self.sy * s, ..self }
    }
    pub fn roll(self, a: f32) -> Pose {
        Pose { roll: self.roll + a, ..self }
    }
    pub(crate) fn point(&self, x: f32, y: f32) -> [f32; 3] {
        let (x, y) = (x * self.sx - y * self.sy * self.skew, y * self.sy);
        let (s, c) = self.roll.sin_cos();
        let (x, y) = (x * c - y * s, x * s + y * c);
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        [self.x + x * cy, self.y + y * cp, self.z + x * sy + y * sp]
    }
}

#[derive(Clone, Copy)]
pub struct Look {
    pub alpha: f32,
    pub soft: f32,
    pub col: (Rgba, Rgba),
}

/// How a text is broken into splinters.
#[derive(Clone, Copy)]
pub struct Splinters {
    pub seed: u32,
    /// How many of them are filled, 0 to 1. Of the others only the letters' edges are
    /// there, in the look's second colour.
    pub full: f32,
    /// The place (0 = left, 1 = right) around which they are filled last.
    pub gap: f32,
    /// How far they are from where they belong, in text heights.
    pub apart: f32,
}

pub fn ink(col: Rgba) -> Look {
    Look { alpha: 1.0, soft: 0.0, col: (col, col) }
}

impl Look {
    pub fn alpha(self, a: f32) -> Look {
        Look { alpha: self.alpha * a, ..self }
    }
    pub fn soft(self, soft: f32) -> Look {
        Look { soft, ..self }
    }
}

/// The time and the day, written the way Windows writes them, for the lock screen.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Today {
    pub time: String,
    pub date: String,
    /// Fades before the picture is frozen, because then it would be wrong soon.
    pub alpha: f32,
}

/// For whoever does not show the time.
pub static NEVER: Today = Today { time: String::new(), date: String::new(), alpha: 0.0 };

/// Collects one frame's quads for one monitor.
pub struct Stage<'a> {
    pub v: View,
    /// Position in the song.
    pub t: f64,
    pub pal: Palette,
    pub sp: &'a mut dyn Sprites,
    /// What the music sounds like at this moment.
    pub sound: Sound,
    /// How large the lyrics are and how lively they move; 1 = as usual.
    pub size: f32,
    pub lively: f32,
    pub today: &'a Today,
    pub out: Vec<Quad>,
}

impl Stage<'_> {
    /// Text height for `text` that would usually fit into `w` by `h` pixels. Larger or
    /// smaller if the user wants that, but never larger than the screen.
    pub fn fit(&mut self, text: &str, face: Face, w: f32, h: f32) -> f32 {
        let k = self.size;
        let (w, h) = if k > 1.0 {
            ((w * (0.5 + 0.5 * k)).min((self.v.w * 0.94).max(w)), (h * k).min((self.v.h * 0.80).max(h)))
        } else {
            (w * k, h * k)
        };
        self.fit_in(text, face, w, h)
    }

    /// Text height that fits `text` into `w` by `h` pixels.
    pub fn fit_in(&mut self, text: &str, face: Face, w: f32, h: f32) -> f32 {
        (w / self.sp.measure(text, face).max(0.2)).min(h).max(10.0)
    }

    pub fn text(&mut self, text: &str, face: Face, em: f32) -> Option<Rc<Sprite>> {
        self.sp.sprite(text, face, em as u32, splittable(text))
    }

    /// Draws letter `i`; `at` says where the middle of that letter is at any time.
    pub fn letter(&mut self, s: &Sprite, i: usize, l: Look, at: &dyn Fn(f64) -> Pose) {
        let Some(g) = s.glyphs.get(i).copied() else { return };
        let mid = s.mid;
        let f = move |t: f64, x: f32, y: f32| at(t).point(x - g.tex_w * 0.5, y - mid);
        self.out.extend(quad(&self.v, s, &g, self.t, l.soft, l.alpha, l.col, &f));
    }

    /// Cuts a text that is one piece into its words, so that each can appear when it is sung.
    pub fn slices(&mut self, s: &Sprite, w: &Word, face: Face, upper: bool) -> Vec<Slice> {
        let Some(g) = s.glyphs.first().copied() else { return vec![] };
        if w.more.is_empty() || s.glyphs.len() > 1 {
            return vec![Slice { g, dx: 0.0, start: w.start }];
        }
        let mut wide = |t: &str| if upper { self.sp.measure(&t.to_uppercase(), face) } else { self.sp.measure(t, face) };
        let all = wide(&w.text).max(1e-6);
        // In the middle of the space between two words.
        let mut cuts: Vec<(f32, f64)> = vec![(0.0, w.start)];
        for (i, start) in &w.more {
            let (a, b) = (wide(w.text[..*i].trim_end()), wide(&w.text[..*i]));
            cuts.push(((a + b) * 0.5 / all * s.advance - g.x, *start));
        }
        (0..cuts.len())
            .map(|i| {
                let from = cuts[i].0.clamp(0.0, g.tex_w);
                let to = cuts.get(i + 1).map_or(g.tex_w, |c| c.0).clamp(from, g.tex_w);
                Slice { g: Glyph { tex_x: g.tex_x + from, tex_w: to - from, x: g.x + from }, dx: from, start: cuts[i].1 }
            })
            .collect()
    }

    /// Like `letter` for a text that is one piece. Words in it that are not sung yet only
    /// have `wait` of their strength.
    pub fn sung(&mut self, s: &Sprite, cut: &[Slice], wait: f32, l: Look, at: &dyn Fn(f64) -> Pose) {
        let Some(full) = s.glyphs.first().copied() else { return };
        for c in cut {
            let f = |t: f64, x: f32, y: f32| at(t).point(c.dx + x - full.tex_w * 0.5, y - s.mid);
            let alpha = l.alpha * c.strength(self.t, wait);
            self.out.extend(quad(&self.v, s, &c.g, self.t, l.soft, alpha, l.col, &f));
        }
    }

    /// Draws a whole word (or shape) as one piece around its middle.
    pub fn whole(&mut self, s: &Sprite, l: Look, at: &dyn Fn(f64) -> Pose) {
        for i in 0..s.glyphs.len() {
            let dx = middle(s, i) - s.advance * 0.5;
            self.letter(s, i, l, &|t| {
                let p = at(t);
                let [x, y, z] = p.point(dx, 0.0);
                Pose { x, y, z, ..p }
            });
        }
    }

    /// A plain rectangle or disc of `w` by `h` pixels.
    pub fn block(&mut self, fill: Fill, w: f32, h: f32, l: Look, at: &dyn Fn(f64) -> Pose) {
        let f = |t: f64, x: f32, y: f32| at(t).point(x - w * 0.5, y - h * 0.5);
        self.out.extend(build_quad(&self.v, 0, fill, [w, h], [0.0, 0.0, 1.0, 1.0], self.t, l.soft, l.alpha, l.col, &f));
    }

    /// Like `block`, with one more number for its shape.
    pub fn form(&mut self, fill: Fill, w: f32, h: f32, extra: f32, l: Look, at: &dyn Fn(f64) -> Pose) {
        let n = self.out.len();
        self.block(fill, w, h, l, at);
        self.out[n..].iter_mut().for_each(|q| q.extra = extra);
    }

    /// Draws a text that is one piece in splinters.
    pub fn shards(&mut self, s: &Sprite, b: Splinters, l: Look, at: &dyn Fn(f64) -> Pose) {
        let Some(g) = s.glyphs.first().copied() else { return };
        let f = |t: f64, x: f32, y: f32| at(t).point(x - g.tex_w * 0.5, y - s.mid);
        let uv = [g.tex_x / s.w, 0.0, (g.tex_x + g.tex_w) / s.w, 1.0];
        let q = build_quad(&self.v, s.id, Fill::Shards, [g.tex_w, s.h], uv, self.t, b.apart.max(0.0), l.alpha, l.col, &f);
        self.out.extend(q.map(|q| Quad { col_b: clear(q.col_b, b.gap.clamp(0.0, 1.0)), extra: (b.seed % 64) as f32 + b.full.clamp(0.0, 0.999), ..q }));
    }

    /// Like `sung`, but only the part between two heights (0 = top of the picture, 1 = bottom).
    pub fn strip(&mut self, s: &Sprite, cut: &[Slice], wait: f32, [from, to]: [f32; 2], l: Look, at: &dyn Fn(f64) -> Pose) {
        let Some(full) = s.glyphs.first().copied() else { return };
        for c in cut {
            let f = |t: f64, x: f32, y: f32| at(t).point(c.dx + x - full.tex_w * 0.5, y + from * s.h - s.mid);
            let uv = [c.g.tex_x / s.w, from, (c.g.tex_x + c.g.tex_w) / s.w, to];
            let alpha = l.alpha * c.strength(self.t, wait);
            self.out.extend(build_quad(&self.v, s.id, Fill::Text, [c.g.tex_w, (to - from) * s.h], uv, self.t, l.soft, alpha, l.col, &f));
        }
    }

    /// A glowing line through the given points: `core` pixels thick, with a glow that
    /// reaches `glow` pixels to each side. The colour runs from one end to the other.
    pub fn ribbon(&mut self, pts: &[[f32; 2]], core: f32, glow: f32, l: Look) {
        let n = pts.len();
        if n < 2 || l.alpha <= 0.004 {
            return;
        }
        let half = core * 0.5 + glow;
        // The line's two edges at every point, square to the line.
        let side = |i: usize| -> [f32; 2] {
            let (a, b) = (pts[i.saturating_sub(1)], pts[(i + 1).min(n - 1)]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let len = d[0].hypot(d[1]).max(0.01);
            [-d[1] / len * half, d[0] / len * half]
        };
        for i in 0..n - 1 {
            let (p, q, sp, sq) = (pts[i], pts[i + 1], side(i), side(i + 1));
            let at = |c: [f32; 2], s: [f32; 2], k: f32| self.v.project([c[0] + s[0] * k, c[1] + s[1] * k, 0.0]);
            let (f0, f1) = (i as f32 / (n - 1) as f32, (i + 1) as f32 / (n - 1) as f32);
            self.out.push(Quad {
                sprite: 0,
                fill: Fill::Ribbon,
                size: [(q[0] - p[0]).hypot(q[1] - p[1]).max(0.01), half * 2.0],
                pos: [at(p, sp, -1.0), at(q, sq, -1.0), at(p, sp, 1.0), at(q, sq, 1.0)],
                uv: [0.0, 0.0, 1.0, 1.0],
                margin: [0.0; 2],
                blur: [[0.0; 2]; 4],
                col_a: mix4(l.col.0, l.col.1, f0),
                col_b: mix4(l.col.0, l.col.1, f1),
                alpha: l.alpha.min(1.0),
                soft: 0.0,
                extra: core * 0.5 / half,
            });
        }
    }

    /// A pen stroke through the given points.
    pub fn stroke(&mut self, pts: &[[f32; 2]], width: f32, l: Look) {
        for p in pts.windows(2) {
            let (a, b) = (p[0], p[1]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let n = d[0].hypot(d[1]);
            if n > 0.01 {
                let at = pose((a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5).roll(d[1].atan2(d[0]));
                self.block(Fill::Solid, n + width * 0.35, width, l, &|_| at);
            }
        }
    }
}

/// The same colour, but see-through.
pub fn clear(c: Rgba, a: f32) -> Rgba {
    [c[0], c[1], c[2], a]
}

/// Middle of letter `i`, measured from the left end of the word.
pub fn middle(s: &Sprite, i: usize) -> f32 {
    s.glyphs[i].x + s.glyphs[i].tex_w * 0.5
}

/// Text shaping matters for scripts such as Arabic, so those stay in one piece.
pub fn splittable(s: &str) -> bool {
    s.chars().all(|c| !is_mark(c) && !matches!(c as u32, 0x0590..=0x0dff | 0x0e00..=0x109f | 0x1780..=0x17ff))
}

// ---------------------------------------------------------------- motion

/// 0 before `from`, then 1 after `secs` seconds, slowing down gently.
pub fn ease(t: f64, from: f64, secs: f64) -> f32 {
    let u = 1.0 - ((t - from) / secs).clamp(0.0, 1.0) as f32;
    1.0 - u * u * u
}

/// Starts at 1 and swings around 0 while it dies out.
pub fn ring(age: f64, speed: f32) -> f32 {
    let a = age.max(0.0) as f32 * speed;
    (-a).exp() * (a * 1.3).cos()
}

/// Seconds since `from`.
pub fn age(t: f64, from: f64) -> f32 {
    (t - from) as f32
}

