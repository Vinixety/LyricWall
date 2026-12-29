//! When the words of a song are really shown. The written times are often a little early,
//! and a singer may pause where the text does not. `Timing` turns every written moment into
//! the real one: words wait until they are sung, and everything else on the screen simply
//! keeps moving.

use crate::styles::LEAD;

/// What a moment belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Something that happens together with the word that begins then.
    Start,
    /// The end of a word. It stays with its own word.
    End,
}

/// A word that is shown: when that was decided, and when it had been due.
#[derive(Clone, Copy, Debug)]
struct Shown {
    at: f64,
    due: f64,
    /// It was waited for.
    waited: bool,
}

#[derive(Clone, Default, Debug)]
pub struct Timing {
    /// The written time of every word. Empty = the written times are used as they are.
    written: Vec<f64>,
    shown: Vec<Shown>,
    /// How far the singer is behind the written times.
    behind: f64,
    /// The next word is not shown before it is sung.
    waits: bool,
    now: f64,
}

/// How quickly the last moments before a word go by once it is sung: for looks where
/// little happens then, and for those where a lot does.
const HASTE: [f64; 2] = [80.0, 40.0];

impl Timing {
    /// Starts at the moment `now` of a song.
    pub fn new(words: &[f64], now: f64) -> Timing {
        let mut last = f64::MIN;
        let written: Vec<f64> = words.iter().map(|w| { last = w.max(last); last }).collect();
        let n = written.partition_point(|w| w - LEAD <= now);
        let shown = written[..n].iter().map(|w| Shown { at: f64::MIN, due: *w, waited: false }).collect();
        Timing { written, shown, behind: 0.0, waits: false, now }
    }

    /// Does it change anything?
    pub fn active(&self) -> bool {
        !self.written.is_empty()
    }

    /// So many words are shown.
    pub fn count(&self) -> usize {
        self.shown.len()
    }

    /// It is `now`, and `sung` words have begun. `None` = nobody is listening, so the
    /// written times count.
    pub fn step(&mut self, now: f64, dt: f64, sung: Option<usize>) {
        if sung.is_none() {
            self.behind *= (-dt / 0.8).exp();
        }
        while let Some(w) = self.written.get(self.shown.len()) {
            let due = w + self.behind;
            if sung.map_or(due - LEAD > now, |n| self.shown.len() >= n) {
                break;
            }
            self.shown.push(Shown { at: now, due, waited: self.waits });
            if sung.is_some() {
                self.behind = now + LEAD - w;
            }
        }
        (self.now, self.waits) = (now, sung.is_some());
    }

    /// When word `i` is sung, as far as it is known. A word that is waited for is kept
    /// `early` seconds away, so that nothing that leads up to it begins too soon.
    fn word(&self, i: usize, early: f64) -> f64 {
        let Some(s) = self.shown.get(i) else {
            let n = self.shown.len();
            let mut next = self.written[n] + self.behind;
            if self.waits {
                next = next.max(self.now + early);
            }
            return next + self.written[i] - self.written[n];
        };
        if s.at == f64::MIN {
            return s.due;
        }
        let far = if s.waited { (s.due - s.at).max(early) } else { s.due - s.at };
        let extra = far - LEAD;
        if extra <= 0.0 {
            return s.at + far;
        }
        // What is left of the way goes by quickly, but nothing jumps.
        let haste = HASTE[(early > 0.3) as usize];
        let full = 1.0 + haste * extra;
        let since = (self.now - s.at).clamp(0.0, full.ln() / haste);
        s.at + since + LEAD + (full * (-haste * since).exp() - 1.0) / haste
    }

    /// Words never change places.
    fn place(&self, i: usize, early: f64) -> f64 {
        let t = self.word(i, early);
        if i > 0 { t.max(self.word(i - 1, early)) } else { t }
    }

    /// The real moment for the written moment `t`.
    pub fn at(&self, t: f64, kind: Kind, early: f64) -> f64 {
        let lead = if kind == Kind::Start { LEAD } else { 0.0 };
        let n = match kind {
            Kind::Start => self.written.partition_point(|w| w - LEAD <= t + 1e-9),
            Kind::End => self.written.partition_point(|w| *w < t - 1e-9),
        };
        let Some(i) = n.checked_sub(1) else { return t };
        let own = self.place(i, early) + t - self.written[i];
        if n < self.written.len() { own.min(self.place(n, early) - lead) } else { own }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DT: f64 = 1.0 / 60.0;

    /// Plays ten seconds. `sung(t)` = so many words have begun.
    fn play(words: &[f64], sung: &dyn Fn(f64) -> Option<usize>, look: &mut dyn FnMut(f64, &Timing)) {
        let mut x = Timing::new(words, 0.0);
        for i in 0..600 {
            let t = i as f64 * DT;
            x.step(t, DT, sung(t));
            look(t, &x);
        }
    }

    #[test]
    fn without_listening_nothing_changes() {
        let w = [1.0, 1.5, 2.0, 4.0, 4.0, 7.0];
        play(&w, &|_| None, &mut |_, x| {
            for t in [0.0, 0.99, 1.0, 1.7, 2.6, 3.95, 4.0, 5.5, 7.0, 9.0] {
                for k in [Kind::Start, Kind::End] {
                    assert!((x.at(t, k, 0.2) - t).abs() < 1e-9 || w.contains(&t), "{t} -> {}", x.at(t, k, 0.2));
                }
            }
        });
    }

    #[test]
    fn a_word_waits_and_then_comes_at_once() {
        // Written at 1, 2, 3 and 6; the second one is sung at 4, the third at 4.4.
        let w = [1.0, 2.0, 3.0, 6.0];
        let sung = |t: f64| Some([1.0, 4.0, 4.4, 7.2].iter().filter(|s| **s - LEAD <= t).count());
        for early in [0.06, 0.21, 0.36] {
            let mut last = [0.0f64; 4];
            let mut came = [f64::NAN; 4];
            play(&w, &sung, &mut |t, x| {
                for i in 0..4 {
                    let a = x.at(w[i], Kind::Start, early);
                    // As soon as something of it can be seen, it only comes closer smoothly.
                    let left = a - t;
                    assert!(t == 0.0 || last[i].min(early) - left.min(early) < 0.2, "{early} word {i} at {t}: {} -> {left}", last[i]);
                    if left <= LEAD && came[i].is_nan() {
                        came[i] = t;
                    }
                    if came[i] < t - 0.2 {
                        assert!((a - came[i]).abs() < 0.08, "{i} moved to {a} after it was shown at {}", came[i]);
                    }
                    last[i] = left;
                }
                // The first word is over when it is over, however long the second one takes.
                assert!((x.at(1.5, Kind::End, early) - x.at(1.0, Kind::Start, early) - 0.5).abs() < 1e-9);
                if (2.0..3.9).contains(&t) {
                    assert!((x.at(2.0, Kind::Start, early) - t - early).abs() < 1e-9);
                    assert!((x.at(2.0 - LEAD, Kind::Start, early) - t - early + LEAD).abs() < 1e-9);
                }
            });
            for (c, s) in came.iter().zip([1.0, 4.0, 4.4, 7.2]) {
                assert!((c - (s - LEAD)).abs() < 0.10, "{early}: shown at {c}, sung at {s}");
            }
        }
    }

    #[test]
    fn a_singer_who_is_early_is_followed() {
        let w = [1.0, 3.0, 5.0];
        let sung = |t: f64| Some([1.0, 2.0, 2.2].iter().filter(|s| **s - LEAD <= t).count());
        let mut order = true;
        play(&w, &sung, &mut |t, x| {
            let a: Vec<f64> = w.iter().map(|w| x.at(*w, Kind::Start, 0.2)).collect();
            order &= a[0] <= a[1] && a[1] <= a[2];
            if t > 2.6 {
                assert!((a[1] - 2.0).abs() < 0.12 && (a[2] - 2.2).abs() < 0.14, "{a:?}");
            }
        });
        assert!(order);
    }

    #[test]
    fn starting_in_the_middle() {
        let x = Timing::new(&[1.0, 2.0, 3.0], 2.5);
        assert!(x.active() && x.count() == 2 && x.at(1.0, Kind::Start, 0.2) == 1.0);
        assert!(!Timing::default().active());
    }
}
