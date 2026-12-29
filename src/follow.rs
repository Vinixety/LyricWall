//! Follows the singer through the lyrics. `Follower` does it live and decides when the
//! next word should appear; `align` finds the exact times of all words once the song
//! has been heard. Both get their information from src/ears.rs.

use crate::ears::{CLASSES, NOTHING, STEP};
use crate::lyrics::Song;
use crate::sounds::{languages, sounds, GAP};

/// How surprising "nothing new" and every sound are in general.
const PRIOR: f32 = 0.7;
/// Words may be sung this much before their line's time and after the next line's.
const EARLY: f64 = 0.7;
const LATE: f64 = 1.5;
const LAST: f64 = 30.0;

/// The lyrics as a row of sounds.
#[derive(Clone, Debug, Default)]
pub struct Script {
    sounds: Vec<u8>,
    /// The first sound of every word.
    starts: Vec<usize>,
    /// The line of every word, and the first word of every line.
    line: Vec<usize>,
    first: Vec<usize>,
    /// When every word is expected.
    pub expected: Vec<f64>,
}

impl Script {
    /// `None` if the lyrics are in letters that cannot be read aloud here.
    pub fn new(song: &Song) -> Option<Script> {
        let lines: Vec<Vec<String>> = song.lines.iter().map(|l| l.words.iter().map(|w| w.text.clone()).collect()).collect();
        let spoken: Option<Vec<Vec<Vec<u8>>>> =
            lines.iter().zip(languages(&lines)).map(|(l, lang)| l.iter().map(|w| sounds(w, lang)).collect()).collect();
        let times = song.lines.iter().flat_map(|l| &l.words).map(|w| w.start).collect();
        Script::from_sounds(&spoken?, times)
    }

    pub fn from_sounds(lines: &[Vec<Vec<u8>>], expected: Vec<f64>) -> Option<Script> {
        let mut s = Script { expected, ..Default::default() };
        for l in lines.iter().filter(|l| !l.is_empty()) {
            s.first.push(s.starts.len());
            for w in l {
                if !s.sounds.is_empty() {
                    s.sounds.push(GAP);
                }
                s.starts.push(s.sounds.len());
                s.line.push(s.first.len() - 1);
                s.sounds.extend(w);
            }
        }
        (s.starts.len() == s.expected.len() && s.starts.len() >= 2).then_some(s)
    }

    /// One line per word: number of the line, expected time, sounds.
    #[cfg(feature = "dev")]
    pub fn listing(&self) -> String {
        let end = |w: usize| self.starts.get(w + 1).map_or(self.sounds.len(), |k| k - 1);
        let sounds = |w: usize| self.sounds[self.starts[w]..end(w)].iter().map(|s| format!(" {s}")).collect::<String>();
        (0..self.words()).map(|w| format!("{} {:.4}{}\n", self.line[w], self.expected[w], sounds(w))).collect()
    }

    pub fn words(&self) -> usize {
        self.starts.len()
    }

    /// Only the lines that are over by the moment `t`. `None` = nearly nothing is.
    pub fn until(&self, t: f64) -> Option<Script> {
        // The last line is over when nobody knows, so give it a few seconds.
        let over = |l: usize| self.first.get(l + 1).map_or(self.expected[self.words() - 1] + 1.0, |w| self.expected[*w]) <= t;
        let lines = (0..self.first.len()).take_while(|l| over(*l)).count();
        let Some(words) = self.first.get(lines).copied() else { return Some(self.clone()) };
        (words >= 2).then(|| Script {
            sounds: self.sounds[..self.starts[words] - 1].to_vec(),
            starts: self.starts[..words].to_vec(),
            line: self.line[..words].to_vec(),
            first: self.first[..lines].to_vec(),
            expected: self.expected[..words].to_vec(),
        })
    }

    /// When each sound can be sung if the lines' times are about right.
    fn limits(&self) -> (Vec<f64>, Vec<f64>) {
        let line = |l: usize| self.first.get(l).map(|w| self.expected[*w]);
        let (mut from, mut to) = (vec![0.0; self.sounds.len()], vec![0.0; self.sounds.len()]);
        for w in 0..self.words() {
            let l = self.line[w];
            let (a, b) = (line(l).unwrap(), line(l + 1).unwrap_or(line(l).unwrap() + LAST));
            let begin = self.starts[w].saturating_sub(1);
            let end = self.starts.get(w + 1).map_or(self.sounds.len(), |s| s - 1);
            from[begin..end].fill(a - EARLY);
            to[begin..end].fill(b + LATE);
        }
        for k in 1..from.len() {
            from[k] = from[k].max(from[k - 1]);
        }
        for k in (0..to.len().max(1) - 1).rev() {
            to[k] = to[k].min(to[k + 1]);
        }
        (from, to)
    }
}

// ---------------------------------------------------------------- live

/// What the decision "does the next word begin now?" is based on.
pub const FACTS: usize = 11;

struct Judge {
    prior: Vec<f32>,
    /// From the facts to `HIDDEN` values to one.
    a: Vec<f32>,
    b: Vec<f32>,
    c: Vec<f32>,
    d: f32,
}
const HIDDEN: usize = 16;

impl Judge {
    fn load() -> Judge {
        let table: std::borrow::Cow<[u8]> = include_bytes!("../assets/follow.bin").into();
        // Trying out another table without building again.
        #[cfg(feature = "dev")]
        let table = std::env::var("LYRICWALL_TEST_JUDGE").ok().and_then(|p| std::fs::read(p).ok()).map_or(table, |t| t.into());
        let v: Vec<f32> = table.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        let (prior, v) = v.split_at(CLASSES);
        let (a, v) = v.split_at(FACTS * HIDDEN);
        let (b, v) = v.split_at(HIDDEN);
        Judge { prior: prior.into(), a: a.into(), b: b.into(), c: v[..HIDDEN].into(), d: v[HIDDEN] }
    }
    fn decide(&self, x: &[f32; FACTS]) -> f32 {
        let hidden = |h: usize| (self.b[h] + (0..FACTS).map(|i| x[i] * self.a[i * HIDDEN + h]).sum::<f32>()).tanh();
        self.d + (0..HIDDEN).map(|h| self.c[h] * hidden(h)).sum::<f32>()
    }
}

/// When a word appears although nobody was heard singing it, in seconds after its
/// expected time: in a song where the singer is hard to hear, and where it goes well.
const PATIENCE: [f64; 2] = [0.6, 1.6];

/// A word is noticed this much after its exact time, see `lag`.
const USUAL: f64 = 0.025;
/// How much that may differ from word to word to be believed.
const STRAY: f64 = 0.12;

pub struct Follower {
    script: Script,
    judge: Judge,
    from: Vec<f64>,
    to: Vec<f64>,
    /// How likely the singer is at each place: between two sounds, or on one.
    at: Vec<f64>,
    band: (usize, usize),
    last: f64,
    /// When each word was heard to begin.
    heard: Vec<f64>,
    /// How much slower than expected the words come.
    pace: f64,
    /// How sure it is that each word has begun: now, and at the two moments before.
    begun: [Vec<f32>; 3],
    /// How sure it is that the word is at its last sound or over.
    ending: Vec<f32>,
    /// How often the words were really heard lately, and up to which word that was counted.
    trust: f64,
    counted: usize,
    /// So many words are shown.
    pub shown: usize,
    /// The first word after the last jump.
    fresh: usize,
}

impl Follower {
    pub fn new(script: Script) -> Follower {
        let (from, to) = script.limits();
        let w = script.words();
        let places = 2 * script.sounds.len() + 1;
        Follower {
            script,
            judge: Judge::load(),
            from,
            to,
            at: vec![0.0; places],
            band: (0, 0),
            last: f64::MIN,
            heard: vec![f64::MAX; w],
            pace: 1.0,
            begun: [vec![0.0; w], vec![0.0; w], vec![0.0; w]],
            ending: vec![0.0; w],
            trust: 0.5,
            counted: 0,
            shown: 0,
            fresh: 0,
        }
    }

    /// The moment that was heard last.
    pub fn heard_until(&self) -> f64 {
        self.last
    }

    pub fn script(&self) -> &Script {
        &self.script
    }

    /// Somewhere else in the song: believe the clock and start listening afresh.
    fn jump(&mut self, t: f64) {
        self.at.fill(0.0);
        let words = self.script.expected.partition_point(|e| *e < t - 0.1);
        let place = if words == 0 { 0 } else { self.script.starts.get(words).map_or(self.at.len() - 1, |s| 2 * s) };
        self.at[place] = 1.0;
        self.band = (place, place);
        self.heard.iter_mut().zip(&self.script.expected).for_each(|(h, e)| *h = if *e < t - 0.1 { *e } else { f64::MAX });
        for b in &mut self.begun {
            b.iter_mut().enumerate().for_each(|(w, b)| *b = (w < words) as u32 as f32);
        }
        self.pace = 1.0;
        self.shown = words;
        self.counted = words;
        self.fresh = words;
    }

    /// `r` is what the net made of the moment `t` of the song.
    pub fn hear(&mut self, t: f64, r: &[f32; CLASSES]) {
        if (t - self.last - STEP).abs() > 2.5 * STEP {
            self.jump(t);
        }
        self.last = t;
        let s = &self.script;
        let n = s.sounds.len();
        // Only places that are possible by now, or that somebody already is at.
        let low = 2 * self.to.partition_point(|b| *b < t);
        let high = (2 * self.from.partition_point(|a| *a <= t)).min(2 * n);
        let (a, b) = (low.saturating_sub(1).max(self.band.0.saturating_sub(0)).min(high), high.max(low.saturating_sub(1)));
        let p = |c: usize| ((r[c] - PRIOR * self.judge.prior[c]) as f64).exp();
        let nothing = p(NOTHING);
        let mut new = vec![0.0; b - a + 1];
        let mut word = s.starts.partition_point(|k| 2 * k + 1 < a);
        let old = |j: usize| self.at[j];
        for j in a..=b {
            let stay = old(j);
            new[j - a] = if j % 2 == 0 {
                (stay + if j > 0 { old(j - 1) } else { 0.0 }) * nothing
            } else {
                let k = j / 2;
                while word < s.starts.len() && s.starts[word] < k {
                    word += 1;
                }
                if t < self.from[k] || t > self.to[k] {
                    continue;
                }
                let g = if s.starts.get(word) == Some(&k) { (-0.5 * ((t - s.expected[word]) / 0.5).powi(2).min(9.0)).exp() } else { 1.0 };
                let skip = if j > 1 && s.sounds[k] != s.sounds[k - 1] { old(j - 2) } else { 0.0 };
                (stay + g * (old(j - 1) + skip)) * p(s.sounds[k] as usize)
            };
        }
        let sum: f64 = new.iter().sum();
        self.at[self.band.0.min(a)..=self.band.1.max(b)].fill(0.0);
        if sum > 0.0 {
            self.at[a..=b].iter_mut().zip(&new).for_each(|(x, v)| *x = v / sum);
        } else {
            self.at[a] = 1.0;
        }
        self.band = (a, b);
        // How far is the singer?
        self.begun.rotate_right(1);
        let mut tail = 0.0;
        let mut j = b + 1;
        for w in (0..s.words()).rev() {
            let place = 2 * s.starts[w] + 1;
            // The last sound of this word; the gap after it is the next one.
            let end = 2 * s.starts.get(w + 1).map_or(n - 1, |k| k - 2) + 1;
            while j > a && j > end.max(a) {
                j -= 1;
                tail += self.at[j];
            }
            self.ending[w] = if end < a { 1.0 } else { tail as f32 };
            while j > a && j > place.max(a) {
                j -= 1;
                tail += self.at[j];
            }
            self.begun[0][w] = if place < a { 1.0 } else if place > b { 0.0 } else { tail as f32 };
        }
        for w in 0..s.words() {
            if self.heard[w] == f64::MAX && self.begun[0][w] > 0.5 {
                self.heard[w] = t;
                if w >= 1 && s.line[w] == s.line[w - 1] && self.heard[w - 1] < f64::MAX {
                    let (is, was) = ((t - self.heard[w - 1]).clamp(0.03, 2.0), (s.expected[w] - s.expected[w - 1]).max(0.08));
                    self.pace = 0.75 * self.pace + 0.25 * (is / was).clamp(0.4, 2.5);
                }
            }
        }
    }

    /// Words that should be over by now: were they heard?
    fn count(&mut self) {
        while self.counted < self.script.words() && self.script.expected[self.counted] + 1.0 < self.last {
            let good = self.heard[self.counted] < self.script.expected[self.counted] + 1.0;
            self.trust += ((good as u32 as f64) - self.trust) * 0.08;
            self.counted += 1;
        }
    }

    /// The facts about word `w` at the moment `now`, which is a little after the moment
    /// that was heard last.
    pub fn facts(&self, w: usize, now: f64) -> [f32; FACTS] {
        let s = &self.script;
        let same = w > 0 && s.line[w] == s.line[w - 1];
        let pace = if same { self.pace } else { 1.0 };
        let since = |v: usize| self.heard[v] + (s.expected[w] - s.expected[v]) * pace;
        let guess = match w {
            1.. if self.heard[w - 1] < f64::MAX => since(w - 1),
            2.. if self.heard[w - 2] < f64::MAX => since(w - 2),
            _ => s.expected[w],
        };
        let (a, b) = ((now - guess) as f32, (now - s.expected[w]) as f32);
        let before = |v: &Vec<f32>| if w > 0 { v[w - 1] } else { 1.0 };
        [
            self.begun[0][w],
            self.begun[2][w],
            before(&self.begun[0]),
            (a / 0.1).tanh(),
            (a / 0.4).tanh(),
            (b / 0.15).tanh(),
            (b / 0.6).tanh(),
            same as u32 as f32,
            before(&self.ending),
            (w > 0 && self.heard[w - 1] < f64::MAX) as u32 as f32,
            if w > 0 { (s.expected[w] - s.expected[w - 1]).min(2.0) as f32 } else { 0.0 },
        ]
    }

    /// For words whose times are exact: how much later than that they are sung, because the
    /// player's clock is a little off, and how many words say so. `None` if it is not clear.
    pub fn lag(&self) -> Option<(f64, usize)> {
        let heard = self.heard[self.fresh..].iter().zip(&self.script.expected[self.fresh..]).filter(|h| *h.0 < f64::MAX);
        let mut d: Vec<f64> = heard.rev().take(40).map(|(h, e)| h - e).collect();
        if d.len() < 8 {
            return None;
        }
        let middle = |d: &mut [f64]| {
            d.sort_by(f64::total_cmp);
            (d[(d.len() - 1) / 2] + d[d.len() / 2]) * 0.5
        };
        let m = middle(&mut d);
        // Finer than one step of the net.
        let near: Vec<f64> = d.iter().copied().filter(|d| (d - m).abs() < 0.1).collect();
        let fine = near.iter().sum::<f64>() / near.len().max(1) as f64 - USUAL;
        d.iter_mut().for_each(|d| *d = (*d - m).abs());
        (middle(&mut d) < STRAY).then_some((fine, d.len()))
    }

    /// Shows the words that begin now.
    pub fn show(&mut self, now: f64) {
        self.count();
        while self.shown < self.script.words() {
            let w = self.shown;
            let wait = now - self.script.expected[w];
            let patience = PATIENCE[0] + (PATIENCE[1] - PATIENCE[0]) * ((self.trust - 0.6) / 0.3).clamp(0.0, 1.0);
            if wait < -1.3 || wait < patience && self.judge.decide(&self.facts(w, now)) < 0.0 {
                break;
            }
            self.shown += 1;
        }
    }
}

// ---------------------------------------------------------------- afterwards

/// Everything the net said about a song, by time. A few hundred kilobytes, only in memory.
#[derive(Default)]
pub struct Heard {
    /// Logarithms, 16 steps per unit.
    rows: Vec<[u8; CLASSES]>,
    known: Vec<bool>,
}

const FINE: f32 = 16.0;

impl Heard {
    pub fn add(&mut self, t: f64, r: &[f32; CLASSES]) {
        let i = (t / STEP).round();
        if !(0.0..40_000.0).contains(&i) {
            return;
        }
        let i = i as usize;
        while self.rows.len() <= i {
            let mut quiet = [160; CLASSES];
            quiet[NOTHING] = 0;
            self.rows.push(quiet);
            self.known.push(false);
        }
        self.rows[i] = std::array::from_fn(|c| (-r[c] * FINE).round().clamp(0.0, 255.0) as u8);
        self.known[i] = true;
    }

    /// The song was heard up to here.
    pub fn end(&self) -> f64 {
        self.rows.len() as f64 * STEP
    }

    /// How much of the time between two moments was heard, 0 to 1.
    pub fn share(&self, from: f64, to: f64) -> f64 {
        let (a, b) = ((from.max(0.0) / STEP) as usize, (to / STEP) as usize);
        if b <= a {
            return 0.0;
        }
        self.known.iter().take(b).skip(a).filter(|k| **k).count() as f64 / (b - a) as f64
    }

    fn at(&self, t: usize, c: u8) -> f32 {
        -(self.rows[t][c as usize] as f32) / FINE
    }
}

/// The best way through the song: the first and last moment of every sound. `near` = the
/// lines' times are about right, otherwise only the order of the words is used.
fn path(s: &Script, h: &Heard, near: bool) -> Option<Vec<(usize, usize)>> {
    const NO: f32 = f32::MIN / 4.0;
    let (n, len) = (s.sounds.len(), h.rows.len());
    let places = 2 * n + 1;
    if len < 2 * n + 2 {
        return None;
    }
    let (from, to) = if near { s.limits() } else { (vec![f64::MIN; n], vec![f64::MAX; n]) };
    // Where each line begins, for a gentle pull towards its time.
    let mut pull = vec![f64::NAN; n];
    if near {
        s.first.iter().for_each(|w| pull[s.starts[*w]] = s.expected[*w]);
    }
    let mut score = vec![NO; places];
    let mut next = vec![NO; places];
    // Two bits per step: stay, one place on, two places on.
    let width = places / 4 + 1;
    let mut moves = vec![0u8; width * len];
    score[0] = h.at(0, NOTHING as u8);
    for t in 1..len {
        let time = t as f64 * STEP;
        let low = (2 * to.partition_point(|b| *b < time - STEP)).saturating_sub(1);
        let high = (2 * from.partition_point(|a| *a <= time)).min(places - 1).min(2 * t + 1);
        if low > high {
            return None;
        }
        // Everything still has to fit in after this moment.
        let low = low.max(places.saturating_sub(2 * (len - t) + 2));
        if low > high {
            return None;
        }
        next[low.saturating_sub(8)..(high + 9).min(places)].fill(NO);
        let quiet = h.at(t, NOTHING as u8);
        for j in low..=high {
            let (mut best, mut how) = (score[j], 0u8);
            let said;
            if j % 2 == 0 {
                said = quiet;
                if j > 0 && score[j - 1] > best {
                    (best, how) = (score[j - 1], 1);
                }
            } else {
                let k = j / 2;
                if time < from[k] || time > to[k] {
                    continue;
                }
                said = h.at(t, s.sounds[k]);
                let cost = if pull[k].is_nan() { 0.0 } else { ((time - pull[k]) / 0.5).powi(2).min(9.0) as f32 };
                if score[j - 1] - cost > best {
                    (best, how) = (score[j - 1] - cost, 1);
                }
                if j > 1 && s.sounds[k] != s.sounds[k - 1] && score[j - 2] - cost > best {
                    (best, how) = (score[j - 2] - cost, 2);
                }
            }
            if best > NO / 2.0 {
                next[j] = best + said;
                moves[t * width + j / 4] |= how << (j % 4 * 2);
            }
        }
        std::mem::swap(&mut score, &mut next);
    }
    let mut j = if score[places - 1] >= score[places - 2] { places - 1 } else { places - 2 };
    if score[j] <= NO / 2.0 {
        return None;
    }
    let mut out = vec![(0, 0); n];
    for t in (0..len).rev() {
        if j % 2 == 1 {
            let o = &mut out[j / 2];
            if o.1 == 0 {
                o.1 = t;
            }
            o.0 = t;
        }
        j -= ((moves[t * width + j / 4] >> (j % 4 * 2)) & 3) as usize;
    }
    Some(out)
}

/// How much of what was heard these sounds explain, and how much that is for each sound.
fn explained(s: &Script, h: &Heard, p: &[(usize, usize)]) -> (f32, f32) {
    let e = |t: usize, c: u8| h.at(t, c).exp();
    let got: f32 = p.iter().zip(&s.sounds).filter(|(_, c)| **c != GAP).map(|(r, c)| (r.0..=r.1).map(|t| e(t, *c)).sum::<f32>()).sum();
    let all: f32 = (0..h.rows.len()).map(|t| 1.0 - e(t, NOTHING as u8) - e(t, GAP)).sum();
    (got / all.max(1e-3), got / s.sounds.len() as f32)
}

/// Right lyrics explain at least this much more than the same lyrics backwards.
const SURE: f32 = 1.38;

pub struct Found {
    /// When every word begins and ends.
    pub words: Vec<(f64, f64)>,
    /// How well the lyrics fit to what was sung; wrong ones hardly ever get more than 1.
    pub fit: f32,
    /// How clearly the singing was heard.
    pub clear: f32,
}

/// The exact times of all words, if these lyrics are what was sung.
pub fn align(s: &Script, h: &Heard, near: bool) -> Option<Found> {
    let mut backwards = s.clone();
    backwards.sounds.reverse();
    let free = path(s, h, false)?;
    let chance = path(&backwards, h, false).map_or(1.0, |p| explained(&backwards, h, &p).0);
    let (much, clear) = explained(s, h, &free);
    let fit = much / chance.max(1e-3) / SURE;
    let best = if near { path(s, h, true).unwrap_or(free) } else { free };
    let words = (0..s.words())
        .map(|w| {
            let last = s.starts.get(w + 1).map_or(s.sounds.len(), |k| k - 1) - 1;
            let (a, b) = (best[s.starts[w]].0 as f64 * STEP, (best[last].1 + 1) as f64 * STEP);
            // The last sound can go on for a while after it was recognised.
            let next = s.starts.get(w + 1).map_or(f64::MAX, |k| best[*k].0 as f64 * STEP);
            (a, (b + 0.45).min(next).max(a + 0.05))
        })
        .collect();
    Some(Found { words, fit, clear })
}
