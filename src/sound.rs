//! What the music sounds like right now: how loud each pitch range is, how big the
//! music gets, and when a beat hits. Nothing here is ever stored: the newest 46
//! milliseconds are looked at and then overwritten.

use std::f32::consts::{PI, TAU};

pub const BANDS: usize = 32;

/// Everything is between 0 and 1 except `travel`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sound {
    /// From deep bass to bright treble.
    pub bands: [f32; BANDS],
    /// The recent height of each band, falling slowly.
    pub peaks: [f32; BANDS],
    pub level: f32,
    /// Jumps to 1 on a beat and dies out.
    pub beat: f32,
    /// How far we have flown; grows faster when the music gets bigger.
    pub travel: f64,
}

impl Default for Sound {
    fn default() -> Self {
        Sound { bands: [0.0; BANDS], peaks: [0.0; BANDS], level: 0.0, beat: 0.0, travel: 0.0 }
    }
}

impl Sound {
    /// Gentle waves for when the music cannot be heard.
    pub fn calm(t: f64) -> Sound {
        let at = |k: f64| ((t * k) % std::f64::consts::TAU) as f32;
        let (a, b, c) = (at(1.3), at(0.83), at(2.1));
        let bands = std::array::from_fn(|i| {
            let x = i as f32 / BANDS as f32;
            let hill = 0.5 + 0.5 * (x * 7.0 - a).sin();
            let other = 0.5 + 0.5 * (x * 13.0 + b).sin();
            let quick = 0.5 + 0.5 * (x * 29.0 - c).sin();
            (0.10 + 0.34 * hill * other + 0.14 * quick * hill) * (1.0 - 0.35 * x)
        });
        Sound { bands, peaks: bands.map(|b| (b + 0.05f32).min(1.0)), level: 0.34 + 0.10 * b.sin(), beat: 0.0, travel: 0.0 }
    }

    /// `t` = 0 is `self`, 1 is `o`.
    pub fn mix(&self, o: &Sound, t: f32) -> Sound {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Sound {
            bands: std::array::from_fn(|i| m(self.bands[i], o.bands[i])),
            peaks: std::array::from_fn(|i| m(self.peaks[i], o.peaks[i])),
            level: m(self.level, o.level),
            beat: m(self.beat, o.beat),
            travel: self.travel,
        }
    }

    /// Height at any place between the bands, 0 = bass, 1 = treble.
    pub fn at(&self, x: f32) -> f32 {
        between(&self.bands, x)
    }
    pub fn peak(&self, x: f32) -> f32 {
        between(&self.peaks, x)
    }
    /// How fast we fly.
    pub fn speed(&self) -> f64 {
        (0.30 + 1.1 * self.level * self.level + 0.5 * self.beat) as f64
    }
}

fn between(v: &[f32; BANDS], x: f32) -> f32 {
    let p = x.clamp(0.0, 1.0) * (BANDS - 1) as f32;
    let i = (p as usize).min(BANDS - 2);
    v[i] + (v[i + 1] - v[i]) * (p - i as f32)
}

/// How many samples are looked at together, and how often.
const LOOK: usize = 2048;
const HOP: usize = 512;

pub struct Analyser {
    rate: f32,
    ring: Vec<f32>,
    at: usize,
    fresh: usize,
    window: Vec<f32>,
    /// Lower end, middle and upper end of each band in steps of the spectrum.
    edges: Vec<[f32; 3]>,
    /// The loudest each band and the whole has been lately, in decibels.
    top: [f32; BANDS],
    top_all: f32,
    before: [[f32; 2]; 2],
    /// How much usually changes from one look to the next.
    usual: f32,
    /// The hardest hit lately; much softer ones are not the beat.
    hardest: f32,
    since: f32,
    pub now: Sound,
}

/// Quieter than this counts as silence.
const FLOOR: f32 = -96.0;

impl Analyser {
    pub fn new(rate: f32) -> Self {
        let (low, high) = (42.0f32, 13_000.0f32.min(rate * 0.46));
        let step = (high / low).powf(1.0 / BANDS as f32);
        let bin = LOOK as f32 / rate;
        let edges = (0..BANDS)
            .map(|i| {
                let a = low * step.powi(i as i32);
                [a * bin, a * step.sqrt() * bin, a * step * bin]
            })
            .collect();
        Analyser {
            rate,
            ring: vec![0.0; LOOK],
            at: 0,
            fresh: 0,
            window: (0..LOOK).map(|i| 0.5 - 0.5 * (TAU * i as f32 / LOOK as f32).cos()).collect(),
            edges,
            top: [FLOOR; BANDS],
            top_all: FLOOR,
            before: [[FLOOR; 2]; 2],
            usual: 1.5,
            hardest: 0.0,
            since: 1.0,
            now: Sound::default(),
        }
    }

    /// Takes in sound; returns true if there is something new to show.
    pub fn push(&mut self, samples: impl Iterator<Item = f32>) -> bool {
        let mut new = false;
        for s in samples {
            self.ring[self.at] = if s.is_finite() { s } else { 0.0 };
            self.at = (self.at + 1) % LOOK;
            self.fresh += 1;
            if self.fresh == HOP {
                self.fresh = 0;
                self.look();
                new = true;
            }
        }
        new
    }

    /// Nothing is playing: everything sinks.
    pub fn silence(&mut self, secs: f32) {
        self.push(std::iter::repeat_n(0.0, (secs * self.rate).min(self.rate) as usize));
    }

    fn look(&mut self) {
        let dt = HOP as f32 / self.rate;
        let mut re: Vec<f32> = (0..LOOK).map(|i| self.ring[(self.at + i) % LOOK] * self.window[i]).collect();
        let mut im = vec![0.0; LOOK];
        fft(&mut re, &mut im);
        // A full-scale tone gives 0 dB.
        let power: Vec<f32> = (0..LOOK / 2).map(|i| (re[i] * re[i] + im[i] * im[i]) * (4.0 / LOOK as f32).powi(2)).collect();
        let db = |p: f32| (10.0 * p.max(1e-12).log10()).max(FLOOR);
        let mut all = 0.0;
        let loud: [f32; BANDS] = std::array::from_fn(|b| {
            let [a, m, z] = self.edges[b];
            // Bass bands are narrower than one step, so read between the steps.
            let k = (m as usize).min(LOOK / 2 - 2);
            let mut p = power[k] + (power[k + 1] - power[k]) * (m - k as f32);
            let (from, to) = (a.ceil() as usize, (z as usize).min(LOOK / 2 - 1));
            if to > from {
                p = p.max(power[from..=to].iter().sum());
            }
            all += p;
            // Treble is always weaker; lift it so that it takes part.
            let d = db(p);
            if d <= FLOOR { d } else { d + 0.32 * b as f32 }
        });

        let slow = 1.3 * dt;
        let highest = self.top.iter().fold(FLOOR, |m, t| m.max(*t));
        for b in 0..BANDS {
            self.top[b] = (self.top[b] - slow).max(loud[b]).max(FLOOR);
            // Partly its own loudness, but mostly that of the loudest band.
            let full = (0.38 * self.top[b] + 0.62 * highest).max(-62.0);
            let want = ((loud[b] - (full - 34.0)) / 34.0).clamp(0.0, 1.0).powf(1.25);
            let v = &mut self.now.bands[b];
            *v += (want - *v) * if want > *v { 0.62 } else { 1.0 - (-dt / 0.085).exp() };
            let p = &mut self.now.peaks[b];
            *p = (*p - 0.42 * dt).max(*v);
        }
        let all = db(all);
        self.top_all = (self.top_all - 0.6 * dt).max(all);
        let want = ((all - (self.top_all.max(-55.0) - 22.0)) / 22.0).clamp(0.0, 1.0);
        self.now.level += (want - self.now.level) * (1.0 - (-dt / 0.16).exp());

        // A beat is a sudden rise, mostly in the bass, that stands out from the usual.
        // Neighbouring bass notes swell against each other, so take the bass as a whole.
        let sum = |from: f32, to: f32| {
            let k = |hz: f32| (hz * LOOK as f32 / self.rate) as usize;
            db(power[k(from).max(1)..=k(to)].iter().sum::<f32>())
        };
        let new = [sum(40.0, 160.0), sum(1800.0, 9000.0)];
        let rise = |i: usize| (new[i] - self.before[0][i]).clamp(0.0, 14.0);
        let jump = 0.88 * rise(0) + 0.12 * rise(1);
        self.before = [self.before[1], new];
        self.since += dt;
        self.now.beat *= (-dt / 0.15).exp();
        if jump > 1.8 && jump > self.usual * 2.3 && jump > 0.5 * self.hardest && self.since > 0.24 && all > -70.0 {
            self.now.beat = 1.0;
            self.since = 0.0;
        }
        self.hardest = (self.hardest * (-dt / 3.0).exp()).max(jump);
        self.usual += (jump - self.usual) * (1.0 - (-dt / 1.6).exp());
    }
}

/// Turns a stretch of sound into its pitches.
pub(crate) fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let (ws, wc) = (-2.0 * PI / len as f32).sin_cos();
        for start in (0..n).step_by(len) {
            let (mut c, mut s) = (1.0f32, 0.0f32);
            for k in start..start + len / 2 {
                let m = k + len / 2;
                let (tr, ti) = (re[m] * c - im[m] * s, re[m] * s + im[m] * c);
                re[m] = re[k] - tr;
                im[m] = im[k] - ti;
                re[k] += tr;
                im[k] += ti;
                (c, s) = (c * wc - s * ws, c * ws + s * wc);
            }
        }
        len <<= 1;
    }
}

/// A little made-up tune with drums, for the demo and for trying things out: quiet at
/// first, bigger after `drop` seconds. Returns samples from -1 to 1.
pub fn tune(rate: f32, from: f64, secs: f64, drop: f64) -> Vec<f32> {
    const BEAT: f64 = 60.0 / 112.0;
    const CHORDS: [[f64; 4]; 4] = [[110.0, 220.0, 261.63, 329.63], [87.31, 174.61, 220.0, 261.63], [130.81, 196.0, 261.63, 329.63], [98.0, 196.0, 246.94, 293.66]];
    const MELODY: [f64; 16] = [659.3, 0.0, 587.3, 523.3, 0.0, 523.3, 587.3, 0.0, 659.3, 784.0, 0.0, 659.3, 587.3, 0.0, 523.3, 440.0];
    let wave = |f: f64, t: f64| ((f * t).fract() * std::f64::consts::TAU).sin();
    let mut hiss = 0x1234_5678u32;
    (0..(secs * rate as f64) as usize)
        .map(|i| {
            let t = from + i as f64 / rate as f64;
            let big = if t >= drop { 1.0 } else { 0.0 };
            let (beat, eighth) = (t % BEAT, t % (BEAT / 2.0));
            let chord = CHORDS[(t / (BEAT * 4.0)) as usize % 4];
            hiss = hiss.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (hiss >> 8) as f64 / 8_388_608.0 - 1.0;
            let kick = wave(48.0, beat + 0.028 * (1.0 - (-beat * 34.0).exp())) * (-beat * 8.0).exp() * 0.8;
            let snare = if (t / BEAT) as usize % 2 == 1 { noise * (-beat * 17.0).exp() * 0.30 * big } else { 0.0 };
            let hat = noise * (-eighth * 60.0).exp() * (0.05 + 0.07 * big);
            let bass = wave(chord[0] * 0.5, t) * (0.10 + 0.20 * big) * (1.0 - 0.6 * (-beat * 9.0).exp());
            let pad: f64 = chord[1..].iter().map(|f| wave(*f, t) + 0.4 * wave(f * 2.003, t)).sum::<f64>() * (0.035 + 0.02 * big);
            let note = MELODY[(t / (BEAT / 2.0)) as usize % 16];
            let lead = if note > 0.0 { (wave(note, t) + 0.35 * wave(note * 2.0, t)) * (-eighth * 5.0).exp() * (0.07 + 0.11 * big) } else { 0.0 };
            ((kick * (0.45 + 0.55 * big) + snare + hat + bass + pad + lead) * 0.8).tanh() as f32
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    const RATE: f32 = 44_100.0;

    fn tone(f: f32, gain: f32, secs: f32) -> Vec<f32> {
        (0..(RATE * secs) as usize).map(|i| (TAU * f * i as f32 / RATE).sin() * gain).collect()
    }

    #[test]
    fn a_tone_lights_up_its_own_band() {
        for (f, low, high) in [(60.0, 0, 4), (440.0, 11, 16), (3000.0, 21, 26), (9000.0, 27, 31)] {
            for gain in [0.5, 0.02] {
                let mut a = Analyser::new(RATE);
                assert!(a.push(tone(f, gain, 0.5).into_iter()));
                let s = a.now;
                let top = (0..BANDS).max_by(|x, y| s.bands[*x].total_cmp(&s.bands[*y])).unwrap();
                assert!((low..=high).contains(&top), "{f} Hz shows up in band {top}: {:?}", s.bands);
                // Also when Spotify's own volume is turned down.
                assert!(s.bands[top] > 0.85, "{f} Hz at {gain}: {:?}", s.bands);
                assert!(s.at(1.0 - (top > 15) as u8 as f32) < 0.35);
            }
        }
    }

    #[test]
    fn beats_are_found_where_they_are() {
        // Drums at 112 beats a minute.
        let beat = 60.0 / 112.0;
        let mut a = Analyser::new(RATE);
        let mut hits = Vec::new();
        for (n, c) in tune(RATE, 0.0, 16.0, 8.0).chunks(HOP).enumerate() {
            let was = a.now.beat;
            a.push(c.iter().copied());
            if a.now.beat > was {
                hits.push((n + 1) as f64 * HOP as f64 / RATE as f64);
            }
        }
        let near = |at: f64| hits.iter().filter(|h| ((**h - at * beat + beat * 0.5).rem_euclid(beat) - beat * 0.5).abs() < 0.09).count();
        assert!(near(0.0) >= 25, "{} of {} on the beat: {hits:?}", near(0.0), hits.len());
        // The bass swells back half a beat later; that may count sometimes, nothing else.
        assert!(near(0.5) <= 12 && near(0.0) + near(0.5) == hits.len(), "{hits:?}");
    }

    #[test]
    fn bigger_music_gives_a_higher_level_and_silence_none() {
        let mut a = Analyser::new(RATE);
        let mut mean = |from: f64| {
            let mut m = 0.0;
            for c in tune(RATE, from, 6.0, 100.0).chunks(HOP) {
                a.push(c.iter().map(|s| s * if from > 50.0 { 0.12 } else { 1.0 }));
                m += a.now.level / (6.0 * RATE / HOP as f32);
            }
            m
        };
        let (big, small) = (mean(0.0), mean(60.0));
        assert!(big > small + 0.2, "{big} against {small}");
        a.silence(1.0);
        a.silence(1.0);
        assert!(a.now.level < 0.02 && a.now.bands.iter().all(|b| *b < 0.02) && a.now.beat < 0.01, "{:?}", a.now);
        // Pure silence from the start must not be blown up into something.
        let mut quiet = Analyser::new(RATE);
        quiet.push((0..RATE as usize).map(|i| if i % 2 == 0 { 1e-5 } else { -1e-5 }));
        assert!(quiet.now.bands.iter().all(|b| *b < 0.05) && quiet.now.beat == 0.0);
        quiet.push([f32::NAN, f32::INFINITY].into_iter().cycle().take(5000));
        assert!(quiet.now.bands.iter().all(|b| b.is_finite()));
    }

    #[test]
    fn everything_stays_in_range() {
        let mut a = Analyser::new(48_000.0);
        for c in tune(48_000.0, 0.0, 8.0, 4.0).chunks(300) {
            a.push(c.iter().map(|s| s * 3.0));
            let s = a.now.mix(&Sound::calm(3.0), 0.3);
            assert!(s.bands.iter().chain(&s.peaks).chain([&s.level, &s.beat]).all(|v| (0.0..=1.0).contains(v)), "{s:?}");
        }
        for i in 0..500 {
            let s = Sound::calm(i as f64 * 7.7);
            assert!(s.bands.iter().chain(&s.peaks).chain([&s.level]).all(|v| (0.0..=1.0).contains(v)), "{s:?}");
        }
    }
}
