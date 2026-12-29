//! Plans which style plays when, and draws the current one.

pub mod float;
pub mod playful;
pub mod pop;
pub mod spiral;
pub mod tower;
pub mod typed;
pub mod wall;

use crate::lyrics::{is_cjk, Line, Song, Word};
use crate::scene::*;

const FILLER: &[&str] = &[
    "a", "an", "the", "and", "but", "or", "so", "if", "of", "to", "in", "on", "at", "by", "for", "from", "with",
    "as", "is", "am", "are", "was", "were", "be", "been", "it", "it's", "its", "i", "i'm", "i'll", "i've", "i'd",
    "me", "my", "you", "you're", "your", "we", "we're", "our", "he", "she", "he's", "she's", "his", "her", "him",
    "they", "them", "their", "that", "that's", "this", "these", "those", "there", "do", "don't", "does", "did",
    "didn't", "can", "can't", "could", "will", "won't", "would", "when", "what", "who", "how", "than", "then",
    "not", "no", "oh", "ooh", "uh", "just", "got", "get", "gonna", "wanna", "have", "has", "had", "let", "let's",
    "de", "la", "el", "que", "y", "en", "un", "una", "te", "mi", "tu", "se", "lo", "le", "les", "et", "je",
];

pub(crate) fn filler(w: &str) -> bool {
    let l = w.to_lowercase().replace('\u{2019}', "'");
    FILLER.contains(&l.trim_matches(|c: char| !c.is_alphanumeric()))
}

/// Joins words that would only flash by, so there is always time to read.
pub fn chunks(lines: &[Line], least: f64) -> Vec<Word> {
    let mut out: Vec<Word> = Vec::new();
    for (n, l) in lines.iter().enumerate() {
        let next_line = lines.get(n + 1).and_then(|l| l.words.first()).map_or(f64::MAX, |w| w.start);
        let begin = out.len();
        for w in &l.words {
            match out[begin..].last_mut() {
                Some(c) if w.start - c.start < least && c.text.chars().count() + w.text.chars().count() < 16 => join(c, w),
                _ => out.push(w.clone()),
            }
        }
        // The same for a short word at the very end of a line.
        if out.len() > begin + 1 && next_line - out.last().unwrap().start < least {
            let w = out.pop().unwrap();
            if out.last().unwrap().text.chars().count() + w.text.chars().count() < 18 {
                join(out.last_mut().unwrap(), &w);
            } else {
                out.push(w);
            }
        }
    }
    out
}

fn join(a: &mut Word, b: &Word) {
    let cjk = |c: Option<char>| c.is_some_and(is_cjk);
    if !(cjk(a.text.chars().last()) && cjk(b.text.chars().next())) {
        a.text.push(' ');
    }
    a.text.push_str(&b.text);
    a.end = b.end;
}

/// What the user picked in the menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Show {
    /// All styles, changing every few lines.
    All,
    Only(Style),
}

enum Data {
    Pop(Vec<pop::Shot>),
    Words(Vec<Word>),
    Cards(Vec<playful::Card>),
    Lines(Vec<Line>),
}

pub struct Part {
    pub style: Style,
    pub start: f64,
    seed: u32,
    data: Data,
}

/// The whole song, divided over styles.
pub struct Plan {
    pub parts: Vec<Part>,
}

/// How long one style gives way to the next.
const CHANGE: f64 = 0.45;

/// What should be behind the text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Back {
    pub colours: [Rgba; 5],
    /// 0 = drifting pools of colour, 1 = a fade from top to bottom.
    pub fade: f32,
    /// 1 on light backgrounds.
    pub light: f32,
}

impl Plan {
    pub fn new(song: &Song, seed: u32, show: Show) -> Plan {
        Self::for_monitor(song, seed, show, 0)
    }

    /// Each monitor starts at another place in the same order, so that two screens
    /// rarely show the same style at once.
    pub fn for_monitor(song: &Song, seed: u32, show: Show, monitor: usize) -> Plan {
        let lines = &song.lines;
        let groups = match show {
            Show::All => split(lines, song.card),
            Show::Only(_) => vec![0..lines.len()],
        };
        let order = order(groups.len() + monitor * 3, seed).split_off(monitor * 3);
        let seed = seed ^ (monitor as u32).wrapping_mul(0x51D7_348D);
        let mut parts = Vec::new();
        for (n, g) in groups.into_iter().enumerate() {
            let l: Vec<Line> = lines[g].iter().filter(|l| !l.words.is_empty()).cloned().collect();
            let Some(first) = l.first() else { continue };
            let style = if let Show::Only(s) = show { s } else { order[n] };
            let seed = (rnd(seed, 1000 + n as u32) * 1e6) as u32;
            let start = first.words[0].start - 0.15;
            let data = match style {
                Style::Pop => Data::Pop(pop::shots(&l)),
                Style::Float => Data::Words(chunks(&l, 0.34)),
                Style::Tower => Data::Words(chunks(&l, 0.30)),
                Style::Wall => Data::Words(chunks(&l, 0.42)),
                Style::Playful => Data::Cards(playful::cards(&l, seed)),
                Style::Typed | Style::Spiral => Data::Lines(l),
            };
            parts.push(Part { style, start, seed, data });
        }
        Plan { parts }
    }

    fn at(&self, t: f64) -> usize {
        self.parts.partition_point(|p| p.start <= t)
    }

    /// Draws the moment `st.t` and says which background belongs to it.
    pub fn draw(&self, st: &mut Stage) -> Back {
        let n = self.at(st.t);
        let back = |style: Style| Back {
            colours: if style.light() { st.pal.light } else { st.pal.flow },
            fade: (style == Style::Tower) as u8 as f32,
            light: style.light() as u8 as f32,
        };
        if n == 0 {
            return back(self.parts.first().map_or(Style::Pop, |p| p.style));
        }
        let (part, prev) = (&self.parts[n - 1], n.checked_sub(2).map(|i| &self.parts[i]));
        let new = back(part.style);
        let u = ((st.t - part.start) / CHANGE) as f32;
        let Some(prev) = prev.filter(|_| u < 1.0) else {
            part.draw(st);
            return new;
        };
        let old = back(prev.style);
        let from = st.out.len();
        prev.draw(st);
        leave(&mut st.out[from..], u, part.seed % 5);
        part.draw(st);
        let e = smooth(0.0, 0.8, u);
        Back {
            colours: std::array::from_fn(|i| mix4(old.colours[i], new.colours[i], e)),
            fade: old.fade + (new.fade - old.fade) * e,
            light: old.light + (new.light - old.light) * e,
        }
    }
}

impl Part {
    fn draw(&self, st: &mut Stage) {
        match (&self.data, self.style) {
            (Data::Pop(s), _) => pop::draw(st, s, self.seed),
            (Data::Cards(c), _) => playful::draw(st, c, self.seed),
            (Data::Words(w), Style::Tower) => tower::draw(st, w, self.seed),
            (Data::Words(w), Style::Wall) => wall::draw(st, w, self.seed),
            (Data::Words(w), _) => float::draw(st, w, self.seed),
            (Data::Lines(l), Style::Typed) => typed::draw(st, l, self.seed),
            (Data::Lines(l), _) => spiral::draw(st, l, self.seed),
        }
    }
}

/// Moves everything of the old style off the screen.
fn leave(quads: &mut [Quad], u: f32, kind: u32) {
    let u = (u / 0.8).min(1.0);
    let e = u * u * u;
    for q in quads {
        let (mut k, mut dx, mut dy) = (1.0, 0.0, 0.0);
        match kind {
            0 => k = 1.0 + 1.6 * e,
            1 => k = 1.0 - 0.6 * e,
            2 => dx = -2.4 * e,
            3 => dy = 2.4 * e,
            _ => dx = 2.4 * e,
        }
        for p in &mut q.pos {
            p[0] = p[0] * k + dx * p[3];
            p[1] = p[1] * k + dy * p[3];
        }
        if q.fill == Fill::Text {
            q.soft = q.soft.max(4.0 * e);
        }
        q.alpha *= 1.0 - smooth(0.2, 1.0, u);
    }
}

/// Cuts the song into pieces of a few lines, at natural pauses.
fn split(lines: &[Line], card: usize) -> Vec<std::ops::Range<usize>> {
    let start = |i: usize| lines[i].words.first().map_or(0.0, |w| w.start);
    let end = |i: usize| lines[i].words.last().map_or(0.0, |w| w.end);
    let mut out = Vec::new();
    let mut from = 0;
    for i in 0..lines.len() {
        let last = i + 1 == lines.len();
        let long = if last { 0.0 } else { start(i + 1) - start(from) };
        let pause = if last { 0.0 } else { start(i + 1) - end(i) };
        let count = i + 1 - from;
        let cut = last || i + 1 == card || long >= 16.0 || pause > 4.0 || (count >= 4 && long >= 5.0) || (count >= 2 && long >= 9.0) || (count >= 2 && long >= 6.0 && pause > 1.0);
        if cut {
            out.push(from..i + 1);
            from = i + 1;
        }
    }
    out
}

/// A shuffled order: never the same style twice in a row, never two light
/// backgrounds in a row, and everything comes by before anything repeats.
fn order(n: usize, seed: u32) -> Vec<Style> {
    let mut out: Vec<Style> = Vec::new();
    let mut round = 0;
    while out.len() < n {
        for attempt in 0..60 {
            let mut bag = Style::ALL;
            for i in (1..bag.len()).rev() {
                let j = (rnd(seed ^ 0xBEEF, round * 1000 + attempt * 10 + i as u32) * (i + 1) as f32) as usize;
                bag.swap(i, j.min(i));
            }
            let clash = |a: Style, b: Style| a == b || (a.light() && b.light());
            let fine = bag.windows(2).all(|p| !clash(p[0], p[1])) && out.last().is_none_or(|l| !clash(*l, bag[0]));
            if fine || attempt == 59 {
                out.extend(bag);
                break;
            }
        }
        round += 1;
    }
    out.truncate(n);
    out
}

/// The same song always gets the same look.
pub fn seed(title: &str, artist: &str) -> u32 {
    title.bytes().chain([0]).chain(artist.bytes()).fold(0x811C_9DC5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art;
    use crate::lyrics::{parse_lrc, with_title};
    use crate::raster::Shape;
    use std::rc::Rc;

    /// Stands in for the Windows font code: every letter is 0.65 em wide.
    struct Fake(usize);
    const PAD: f32 = 0.2;
    impl Sprites for Fake {
        fn measure(&mut self, t: &str, _: Face) -> f32 {
            t.chars().count() as f32 * 0.65
        }
        fn sprite(&mut self, t: &str, f: Face, em: u32, split: bool) -> Option<Rc<Sprite>> {
            self.0 += 1;
            let em = em as f32;
            let (n, pad) = (if split { t.chars().count() } else { 1 }, em * PAD);
            let adv = self.measure(t, f) * em;
            let cell = adv / n as f32;
            let glyphs = (0..n).map(|i| Glyph { tex_x: i as f32 * (cell + 2.0 * pad), tex_w: cell + 2.0 * pad, x: i as f32 * cell - pad }).collect();
            Some(Rc::new(Sprite { id: self.0, w: n as f32 * (cell + 2.0 * pad), h: em * 1.6, advance: adv, mid: em * 0.8, glyphs }))
        }
        fn shape(&mut self, _: Shape, size: u32) -> Option<Rc<Sprite>> {
            self.sprite("x", Face::Picture, size, false)
        }
    }

    fn demo() -> Song {
        with_title(Some(&parse_lrc(include_str!("../../tests/data/demo.lrc"), 76.0).unwrap()), "Paper Lanterns", "Someone", 76.0)
    }
    fn frame(p: &Plan, t: f64, v: View) -> (Vec<Quad>, Back) {
        static PAL: std::sync::OnceLock<Palette> = std::sync::OnceLock::new();
        let mut sp = Fake(0);
        let mut st = Stage { v, t, pal: *PAL.get_or_init(|| art::invented(4)), sp: &mut sp, out: vec![] };
        let b = p.draw(&mut st);
        (st.out, b)
    }

    fn check_bounds(show: Show) {
        let odd = parse_lrc("[00:01.00]a\n[00:01.05]the extraordinarily supercalifragilisticexpialidocious\n[00:01.10]no no no no no no no no no no no no\n[00:09.00]夜空に光る星\n[00:12.00]Пак и пак \u{1f525} 24/7 नमस्ते\n[00:40.00]stars", 60.0).unwrap();
        {
            for (song, end) in [(&demo(), 80.0), (&odd, 45.0), (&with_title(None, "Big (feat. X)", "Y", 60.0), 62.0), (&Song::default(), 3.0)] {
                for seed in [1, 77] {
                    let p = Plan::new(song, seed, show);
                    for (w, h) in [(2560.0, 1440.0), (3440.0, 1440.0), (1080.0, 1920.0)] {
                        let mut t = -0.5;
                        while t < end {
                            let (quads, back) = frame(&p, t, View { w, h });
                            assert!(quads.len() < 900, "{show:?} {t}: {}", quads.len());
                            assert!(back.colours.iter().flatten().all(|c| (0.0..=1.0).contains(c)));
                            for q in quads {
                                assert!(q.pos.iter().flatten().chain(q.blur.iter().flatten()).chain(&q.margin).all(|x| x.is_finite()), "{show:?} {t}");
                                assert!((0.0..=1.0).contains(&q.alpha) && q.soft >= 0.0 && q.pos.iter().all(|p| p[3] > 0.0), "{show:?} {t} {q:?}");
                            }
                            t += 0.0731;
                        }
                    }
                }
            }
        }
    }

    macro_rules! bounded {
        ($($name:ident: $show:expr,)*) => { $(#[test] fn $name() { check_bounds($show) })* };
    }
    bounded! {
        pop_is_bounded: Show::Only(Style::Pop),
        float_is_bounded: Show::Only(Style::Float),
        tower_is_bounded: Show::Only(Style::Tower),
        playful_is_bounded: Show::Only(Style::Playful),
        typed_is_bounded: Show::Only(Style::Typed),
        wall_is_bounded: Show::Only(Style::Wall),
        spiral_is_bounded: Show::Only(Style::Spiral),
        mixed_is_bounded: Show::All,
    }

    #[test]
    fn something_is_always_on_screen_while_someone_sings() {
        let song = demo();
        for show in Style::ALL.into_iter().map(Show::Only).chain([Show::All]) {
            let p = Plan::new(&song, 5, show);
            for l in &song.lines {
                for w in &l.words {
                    // By the time a word has been sung it must be up there.
                    let (q, _) = frame(&p, w.end.max(w.start + 0.2), View { w: 2560.0, h: 1440.0 });
                    let seen = q.iter().filter(|q| q.fill == Fill::Text && q.alpha > 0.5 && on_screen(q)).count();
                    assert!(seen > 0, "{show:?}: nothing for {w:?}");
                }
            }
        }
    }

    fn on_screen(q: &Quad) -> bool {
        let c = |k: usize| q.pos.iter().map(|p| p[k] / p[3]).sum::<f32>() / 4.0;
        c(0).abs() < 0.95 && c(1).abs() < 0.95
    }

    #[test]
    fn styles_take_turns() {
        let mut firsts = std::collections::HashSet::new();
        for seed in 0..300 {
            let o = order(24, seed);
            for p in o.windows(2) {
                assert!(p[0] != p[1] && !(p[0].light() && p[1].light()), "{seed}: {o:?}");
            }
            for s in Style::ALL {
                assert!(o[..14].iter().filter(|x| **x == s).count() == 2, "{s:?} is missing");
            }
            // The start of the song looks the same before and after the lyrics arrive.
            assert_eq!(order(3, seed), o[..3]);
            firsts.insert(o[0]);
            // Neighbouring monitors.
            let same = o[..21].iter().zip(&o[3..]).filter(|(a, b)| a == b).count();
            assert!(same <= 6, "{seed}: {same}");
        }
        assert_eq!(firsts.len(), 7);
    }

    #[test]
    fn parts_cover_the_song_and_change_often() {
        let song = demo();
        let p = Plan::new(&song, 9, Show::All);
        assert!((6..=12).contains(&p.parts.len()), "{}", p.parts.len());
        for w in p.parts.windows(2) {
            assert!((3.0..17.0).contains(&(w[1].start - w[0].start)));
        }
        // Lines that never pause still get cut.
        let fast: String = (0..60).map(|i| format!("[{:02}:{:02}.00]one two three four\n", i / 60, i % 60)).collect();
        assert!(Plan::new(&parse_lrc(&fast, 62.0).unwrap(), 1, Show::All).parts.len() >= 7);
        assert_eq!(Plan::new(&song, 9, Show::Only(Style::Wall)).parts.len(), 1);
        assert!(Plan::new(&Song::default(), 9, Show::All).parts.is_empty());
    }

    #[test]
    fn quick_words_are_grouped() {
        let l = parse_lrc("[00:10.00]I said we were running out of time tonight baby\n[00:12.00]slow words", 20.0).unwrap().lines;
        let c = chunks(&l, 0.42);
        let seen: Vec<String> = c.iter().flat_map(|w| w.text.split(' ').map(str::to_string).collect::<Vec<_>>()).collect();
        let all: Vec<String> = l.iter().flat_map(|l| l.words.iter().map(|w| w.text.clone())).collect();
        assert_eq!(seen, all);
        let first: Vec<_> = c.iter().filter(|w| w.start < 12.0).collect();
        for w in first.windows(2) {
            assert!(w[1].start - w[0].start >= 0.3, "{first:?}");
        }
    }

    #[test]
    fn pop_and_playful_keep_every_word() {
        let song = demo();
        let all: Vec<_> = song.lines.iter().flat_map(|l| &l.words).map(|w| w.text.clone()).collect();
        let s = pop::shots(&song.lines);
        assert_eq!(s.iter().flat_map(|s| s.lead.iter().chain([&s.big])).map(|w| w.text.clone()).collect::<Vec<_>>(), all);
        let mut tricks = std::collections::HashSet::new();
        for seed in 0..40 {
            let c = playful::cards(&song.lines, seed);
            assert_eq!(c.iter().flat_map(|c| &c.words).map(|w| w.text.clone()).collect::<Vec<_>>(), all);
            assert!(c.windows(2).all(|w| w[0].end <= w[1].start + 1e-9 && w[0].end > w[0].start));
            tricks.extend(c.iter().map(|c| format!("{:?}", c.trick)));
        }
        assert_eq!(tricks.len(), 6, "{tricks:?}");
    }

    #[test]
    fn floating_queue_moves_forward() {
        let w = chunks(&demo().lines, 0.34);
        let mut last = f32::MAX;
        for i in 0..4000 {
            let s = float::queue_slot(&w, 10, i as f64 * 0.01);
            assert!(s <= last + 1e-4);
            last = s;
        }
    }
}
