//! What the user chose for the wallpaper's looks: the background (the primary colour),
//! the accent colour, how large the lyrics are and how lively everything moves.

use crate::art::{contrast, lch, matching, rgb, to_lab, Lch};
use crate::scene::{mix4, Palette, Rgba};

/// The primary colour: what everything stands on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ground {
    White,
    Creme,
    Navy,
    Black,
    /// From the album cover.
    Cover,
    /// Picked on the colour wheel.
    Own([u8; 3]),
}

impl Ground {
    pub const FOUR: [Ground; 4] = [Ground::White, Ground::Creme, Ground::Navy, Ground::Black];

    pub fn name(self) -> &'static str {
        match self {
            Ground::White => "White",
            Ground::Creme => "Creme",
            Ground::Navy => "Navy",
            Ground::Black => "Black",
            Ground::Cover => "Album",
            Ground::Own(_) => "Own",
        }
    }

    /// `None` = it depends on the song.
    pub fn colour(self) -> Option<[u8; 3]> {
        Some(match self {
            Ground::White => [255, 255, 255],
            Ground::Creme => [250, 241, 221],
            Ground::Navy => [10, 19, 48],
            Ground::Black => [0, 0, 0],
            Ground::Own(c) => c,
            Ground::Cover => return None,
        })
    }
}

/// Everything about the looks that can be set in the window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Taste {
    pub ground: Ground,
    /// `None` = the song's own colour, from the album cover.
    pub accent: Option<[u8; 3]>,
    /// A second colour that goes well with the accent may join in.
    pub pair: bool,
    /// The background flows between the colours instead of being plain.
    pub gradient: bool,
    /// How large the lyrics are, in percent.
    pub size: u8,
    /// 0 = calm, 50 = as usual, 100 = lively.
    pub motion: u8,
    /// Show ad-libs, at the side.
    pub adlibs: bool,
}

pub const SIZES: (u8, u8) = (70, 140);

impl Default for Taste {
    fn default() -> Self {
        Taste { ground: Ground::Navy, accent: None, pair: true, gradient: true, size: 100, motion: 50, adlibs: true }
    }
}

pub fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

pub fn from_hex(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().strip_prefix('#')?;
    if s.len() != 6 || !s.is_ascii() {
        return None;
    }
    let n = u32::from_str_radix(s, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

pub fn float(c: [u8; 3]) -> Rgba {
    [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, 1.0]
}

pub fn bytes(c: Rgba) -> [u8; 3] {
    [c[0], c[1], c[2]].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
}

impl Taste {
    /// Reads the lines of the settings file.
    pub fn read(get: impl Fn(&str) -> Option<String>) -> Taste {
        let d = Taste::default();
        let ground = get("background").and_then(|v| {
            let named = Ground::FOUR.into_iter().chain([Ground::Cover]).find(|g| g.name().eq_ignore_ascii_case(&v));
            named.or_else(|| from_hex(&v).map(Ground::Own))
        });
        let yes = |k: &str, d: bool| get(k).map_or(d, |v| v == "yes");
        let num = |k: &str, d: u8, lo: u8, hi: u8| get(k).and_then(|v| v.parse::<u8>().ok()).map_or(d, |v| v.clamp(lo, hi));
        Taste {
            ground: ground.unwrap_or(d.ground),
            accent: get("accent").and_then(|v| from_hex(&v)),
            pair: yes("match", d.pair),
            gradient: yes("gradient", d.gradient),
            size: num("lyric_size", d.size, SIZES.0, SIZES.1),
            motion: num("movement", d.motion, 0, 100),
            adlibs: yes("adlibs", d.adlibs),
        }
    }

    pub fn write(&self) -> String {
        let ground = match self.ground {
            Ground::Own(c) => hex(c),
            g => g.name().to_lowercase(),
        };
        let accent = self.accent.map_or("album".to_string(), hex);
        let yes = |b: bool| if b { "yes" } else { "no" };
        format!(
            "background={ground}\naccent={accent}\nmatch={}\ngradient={}\nlyric_size={}\nmovement={}\nadlibs={}\n",
            yes(self.pair), yes(self.gradient), self.size, self.motion, yes(self.adlibs)
        )
    }

    /// 1 = as usual.
    pub fn text_size(&self) -> f32 {
        self.size as f32 / 100.0
    }

    /// How far things swing and jump; 1 = as usual.
    pub fn lively(&self) -> f32 {
        let x = self.motion.min(100) as f32 / 50.0 - 1.0;
        1.0 + 0.8 * x
    }

    /// How fast the background drifts; 1 = as usual.
    pub fn pace(&self) -> f64 {
        let x = self.motion.min(100) as f64 / 50.0 - 1.0;
        if x < 0.0 { 1.0 + 0.85 * x } else { 1.0 + 1.6 * x }
    }

    /// The background as a plain colour, for a song with this cover.
    pub fn primary(&self, cover: &Palette) -> Rgba {
        self.ground.colour().map_or(cover.flow[0], float)
    }

    pub fn accent(&self, cover: &Palette) -> Rgba {
        self.accent.map_or(cover.trio[0], float)
    }

    /// The colours for a song whose cover gave the palette `cover`.
    pub fn colours(&self, cover: &Palette, seed: u32) -> Palette {
        if self.ground == Ground::Cover && self.accent.is_none() && self.pair && self.gradient {
            return *cover; // each look has its own mixture of the cover's colours
        }
        let accent = self.accent(cover);
        let other = self.pair.then(|| if self.accent.is_none() { cover.trio[2] } else { matching(accent, seed) });
        themed(self.primary(cover), accent, other, self.gradient)
    }
}

/// The colours of LyricWall's own windows.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Skin {
    pub ground: Rgba,
    /// Text on it.
    pub ink: Rgba,
    /// The accent colour as text, and as a block with text on it.
    pub bright: Rgba,
    pub block: [Rgba; 2],
    /// The colour that goes with it.
    pub second: Rgba,
    /// 1 = light text on a dark background.
    pub night: f32,
    /// 1 = the background flows between the colours.
    pub flow: f32,
}

impl Taste {
    pub fn skin(&self, cover: &Palette, seed: u32) -> Skin {
        let (ground, accent) = (self.primary(cover), self.accent(cover));
        let other = self.pair.then(|| if self.accent.is_none() { cover.trio[2] } else { matching(accent, seed) });
        let p = themed(ground, accent, other, false);
        Skin { ground, ink: p.ink, bright: p.big_a, block: p.mark, second: p.trio[2], night: 1.0 - p.day, flow: self.gradient as u8 as f32 }
    }
}

impl Skin {
    pub fn mix(&self, o: &Skin, t: f32) -> Skin {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Skin {
            ground: mix4(self.ground, o.ground, t),
            ink: mix4(self.ink, o.ink, t),
            bright: mix4(self.bright, o.bright, t),
            block: [mix4(self.block[0], o.block[0], t), mix4(self.block[1], o.block[1], t)],
            second: mix4(self.second, o.second, t),
            night: m(self.night, o.night),
            flow: m(self.flow, o.flow),
        }
    }
}

fn of(c: Rgba) -> Lch {
    lch(to_lab(c[0], c[1], c[2]))
}

const WHITE: Rgba = [1.0; 4];
/// White text is fine on this.
fn dark(c: Rgba) -> bool {
    contrast(WHITE, c) >= 2.9
}

/// The same colour, lighter or darker until it stands out on every colour of `on`.
fn readable(c: Rgba, on: &[Rgba], least: f32, up: bool, or: Rgba) -> Rgba {
    let x = of(c);
    let fine = |c: Rgba| on.iter().all(|o| contrast(c, *o) >= least);
    if fine(c) {
        return c;
    }
    let step = if up { 0.01 } else { -0.01 };
    (1..=100).map(|i| Lch { l: x.l + step * i as f32, ..x }).take_while(|x| (0.0..=1.0).contains(&x.l)).map(rgb).find(|c| fine(*c)).unwrap_or(or)
}

/// Every look on one background colour. `other` = the second colour that may join in.
pub fn themed(ground: Rgba, accent: Rgba, other: Option<Rgba>, gradient: bool) -> Palette {
    let night = dark(ground);
    let (g, a) = (of(ground), of(accent));
    let colourful = |x: Lch| x.c > 0.03;
    let tint = if colourful(a) { 1.0 } else { 0.0 };
    // Ordinary text.
    let plain = rgb(if night { Lch { l: 0.97, c: 0.018 * tint, h: a.h } } else { Lch { l: 0.21, c: 0.05 * tint, h: a.h } });

    // What the background flows into: near the primary colour, so that text stays readable.
    let pool = |x: Lch| {
        let l = match (night, g.l) {
            (true, l) if l < 0.36 => 0.375,
            (true, l) => l - 0.13,
            (false, l) if l > 0.80 => 0.885,
            (false, l) => l + 0.11,
        };
        let c = x.c.min(if night { 0.19 } else { 0.095 });
        rgb(if colourful(x) { Lch { l, c, h: x.h } } else { Lch { l: if night { l - 0.05 } else { l }, c: g.c * 0.7, h: g.h } })
    };
    let b = other.map_or(Lch { l: a.l, c: a.c * 0.75, h: a.h }, of);
    let (pa, pb) = (pool(a), pool(b));
    let flow = if gradient { [ground, mix4(ground, pa, 0.55), pa, pb, mix4(ground, pb, 0.75)] } else { [ground; 5] };

    let bright = readable(accent, &flow, 3.0, night, plain);
    let away = |x: Lch, d: f32| rgb(Lch { l: (x.l + if night { d } else { -d }).clamp(0.12, 0.96), ..x });
    let second = match other {
        Some(o) => readable(o, &flow, 3.0, night, plain),
        // Only one colour: a lighter or darker one of the same kind.
        None => readable(away(of(bright), 0.13), &flow, 3.0, night, plain),
    };
    // Long words change a little from their first letter to the last.
    let last = if gradient {
        let x = of(bright);
        let turn = match other {
            Some(o) if colourful(of(o)) => {
                let d = (of(o).h - x.h + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                d.clamp(-0.45, 0.45)
            }
            _ => 0.0,
        };
        readable(away(Lch { h: x.h + turn, ..x }, 0.08), &flow, 3.0, night, plain)
    } else {
        bright
    };
    // Pages and pens under ordinary text.
    let under = |x: Lch, l: [f32; 2], c: [f32; 2]| rgb(if night { Lch { l: l[0], c: x.c.min(c[0]), h: x.h } } else { Lch { l: l[1], c: x.c.min(c[1]), h: x.h } });
    let panel = under(b, [0.43, 0.87], [0.20, 0.13]);
    let pen = under(a, [0.47, 0.88], [0.22, 0.16]);
    let all = [flow[0], flow[2], flow[3], panel];
    // A block in exactly the picked colour, unless it would vanish.
    let block = readable(accent, &flow[..1], 1.6, night, bright);
    let on_block = if dark(block) { WHITE } else { rgb(Lch { l: 0.17, c: 0.03 * tint, h: a.h }) };
    Palette {
        lead: if other.is_some() { second } else { plain },
        big_a: bright,
        big_b: last,
        near: plain,
        far: bright,
        shadow: rgb(if night { Lch { l: g.l * 0.45, ..g } } else { Lch { l: g.l - 0.24, c: g.c + 0.02 * tint, h: if colourful(g) { g.h } else { a.h } } }),
        ink: plain,
        ink2: readable(accent, &all, 2.4, night, plain),
        panel,
        pen,
        loud: [ground, bright, mix4(ground, bright, 0.20)],
        trio: [bright, plain, second],
        mark: [block, on_block],
        spark: if night { WHITE } else { plain },
        deep: ground,
        own: 1.0,
        day: if night { 0.0 } else { 1.0 },
        flow,
        light: flow,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::invented;

    /// Common colours and difficult ones.
    const PICKS: [[u8; 3]; 14] = [
        [47, 107, 255], [255, 255, 255], [34, 197, 94], [239, 68, 68], [168, 85, 247], [249, 115, 22], [236, 72, 153], [250, 204, 21],
        [0, 0, 0], [128, 128, 128], [0, 0, 128], [255, 0, 255], [0, 255, 255], [128, 0, 0],
    ];

    fn every(mut f: impl FnMut(Taste, Palette)) {
        let grounds = Ground::FOUR.into_iter().chain([Ground::Cover, Ground::Own([239, 68, 68]), Ground::Own([34, 197, 94]), Ground::Own([120, 120, 120])]);
        for ground in grounds {
            for accent in PICKS.map(Some).into_iter().chain([None]) {
                for (pair, gradient) in [(false, false), (true, false), (false, true), (true, true)] {
                    for seed in [1, 5, 9] {
                        let t = Taste { ground, accent, pair, gradient, ..Default::default() };
                        f(t, t.colours(&invented(seed), seed));
                    }
                }
            }
        }
    }

    #[test]
    fn the_window_can_be_read_in_every_colour() {
        every(|t, _| {
            let s = t.skin(&invented(5), 5);
            assert!(contrast(s.ink, s.ground) >= 3.0, "{t:?}");
            assert!(contrast(s.bright, s.ground) >= 2.9, "{t:?}");
            assert!(contrast(s.block[0], s.ground) >= 1.5, "{t:?}");
            assert!(contrast(s.block[1], s.block[0]) >= 2.8, "{t:?}");
        });
    }

    #[test]
    fn messages_can_be_read_in_every_colour() {
        use crate::styles::chat::{bubble, SUNK};
        every(|t, p| {
            let [fill, on] = bubble(&p);
            assert!(on[3] > 0.99 && fill[3] > 0.99);
            assert!(contrast(fill, on) >= 2.8, "{t:?}: {:.2} {on:?} on {fill:?}", contrast(fill, on));
            // Old ones too, although less so.
            let old = crate::scene::mix4(fill, crate::scene::mix4([0.0, 0.0, 0.0, 1.0], p.deep, p.own), SUNK);
            assert!(contrast(old, on) >= 1.8, "{t:?}: old {:.2} {on:?} on {old:?}", contrast(old, on));
        });
    }

    #[test]
    fn everything_can_be_read_on_every_background() {
        every(|t, p| {
            if p.own < 0.5 {
                return; // tested in art.rs
            }
            for on in p.flow.iter().chain(&p.light) {
                for (what, c, least) in [("plain", p.ink, 2.89), ("near", p.near, 2.89), ("big", p.big_a, 2.89), ("end", p.big_b, 2.89), ("lead", p.lead, 2.89), ("far", p.far, 2.89), ("trio", p.trio[0], 2.89), ("other", p.trio[2], 2.89), ("second", p.ink2, 2.3)] {
                    assert!(contrast(c, *on) >= least, "{t:?}: {what} {:.2} {c:?} on {on:?}", contrast(c, *on));
                }
            }
            assert!(contrast(p.ink, p.panel) > 4.0 && contrast(p.ink, p.pen) > 3.4, "{t:?}: {:.2} {:.2}", contrast(p.ink, p.panel), contrast(p.ink, p.pen));
            assert!(contrast(p.mark[0], p.mark[1]) > 2.89 && contrast(p.mark[0], p.flow[0]) >= 1.5, "{t:?}");
            let all = p.flow.iter().chain(&p.light).chain(&p.loud).chain(&p.trio).chain([&p.lead, &p.big_a, &p.big_b, &p.shadow, &p.panel, &p.pen]);
            assert!(all.flatten().all(|v| (0.0..=1.0).contains(v)), "{t:?}");
        });
    }

    #[test]
    fn the_primary_colour_is_the_background() {
        every(|t, p| {
            if let Some(c) = t.ground.colour() {
                assert_eq!(bytes(p.flow[0]), c);
                assert_eq!(bytes(p.deep), c);
                if !t.gradient {
                    assert!(p.flow.iter().chain(&p.light).all(|f| bytes(*f) == c));
                }
            }
        });
    }

    #[test]
    fn a_picked_colour_stays_as_it_is_where_it_can_be_seen() {
        let with = |ground, accent, gradient| Taste { ground, accent: Some(accent), pair: false, gradient, ..Default::default() }.colours(&invented(1), 1);
        for (ground, c) in [(Ground::Navy, [250, 204, 21]), (Ground::Black, [239, 68, 68]), (Ground::White, [47, 107, 255]), (Ground::Creme, [168, 85, 247]), (Ground::Black, [255, 255, 255])] {
            let p = with(ground, c, false);
            assert_eq!(bytes(p.big_a), c);
            assert_eq!(bytes(p.mark[0]), c);
        }
        // White on white becomes a grey that shows, blue on navy a lighter blue.
        assert!(contrast(with(Ground::White, [255; 3], false).big_a, WHITE) >= 3.0);
        let blue = of(with(Ground::Navy, [47, 107, 255], true).big_a);
        assert!((240.0..290.0).contains(&blue.h.to_degrees().rem_euclid(360.0)) && blue.c > 0.1, "{blue:?}");
    }

    #[test]
    fn only_this_colour_means_only_this_colour() {
        for ground in Ground::FOUR {
            let t = Taste { ground, accent: Some([34, 197, 94]), pair: false, gradient: true, ..Default::default() };
            let p = t.colours(&invented(2), 2);
            for c in [p.lead, p.big_a, p.big_b, p.near, p.far, p.ink, p.ink2, p.panel, p.pen, p.loud[1], p.trio[0], p.trio[1], p.trio[2], p.mark[0], p.flow[2], p.flow[3]] {
                let x = of(c);
                assert!(x.c < 0.055 || (130.0..170.0).contains(&x.h.to_degrees().rem_euclid(360.0)), "{ground:?} {c:?} {x:?}");
            }
        }
    }

    #[test]
    fn settings_are_read_back() {
        let get = |text: String| move |k: &str| text.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=')).map(|v| v.to_string());
        every(|t, _| {
            let t = Taste { size: 85, motion: 90, adlibs: t.pair, ..t };
            assert_eq!(Taste::read(get(t.write())), t);
        });
        assert_eq!(Taste::read(|_| None), Taste::default());
        assert_eq!(Taste::read(get("background=pink\naccent=#12\nlyric_size=250\nmovement=x\n".into())), Taste { size: 140, ..Default::default() });
        assert_eq!((from_hex("#0a1330"), from_hex("#\u{e9}abcd"), from_hex("0a1330")), (Some([10, 19, 48]), None, None));
    }

    #[test]
    fn usual_means_unchanged() {
        let t = Taste::default();
        assert_eq!((t.text_size(), t.lively(), t.pace()), (1.0, 1.0, 1.0));
        assert!(Taste { motion: 0, ..t }.pace() > 0.1 && Taste { motion: 0, ..t }.lively() > 0.1);
    }
}
