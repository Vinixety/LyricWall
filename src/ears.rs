//! Recognises which sounds of speech are being sung, 29 times a second. A small neural
//! net does this on the computer itself; nothing is stored or sent. The net is the
//! "Baseline" model of LyricsAlignment-Multilingual by Jiawen Huang and Emmanouil Benetos
//! (MIT licence, see assets/ears-LICENSE.txt), trained further on whole songs; see
//! tools/ears.

use crate::sound::fft;
use std::f32::consts::TAU;

/// Samples per second that the net wants. It throws the upper half away.
pub const RATE: usize = 44_100;
/// Samples between two looks at the sound, and how many are looked at together.
const HOP: usize = 512;
const LOOK: usize = 1024;
/// Three looks give one result.
pub const STEP: f64 = (3 * HOP) as f64 / RATE as f64;
/// How many steps of the future the net gets to hear before it decides. Every moment is
/// judged twice: quickly, to show words in time, and carefully, to remember their times.
pub const QUICK: usize = 1;
pub const CAREFUL: usize = 7;
/// From the moment a quick result is about until it is there, in seconds.
pub const DELAY: f64 = ((3 * QUICK + 5) * HOP + LOOK / 2) as f64 / RATE as f64;
/// The sounds of `sounds::SOUNDS`, one that is unused, and "nothing new".
pub const CLASSES: usize = 72;
pub const NOTHING: usize = 71;

const MEL: usize = 128;
const CH: usize = 32;
const H: usize = 256;
/// The usual loudness of the songs that the net learned from.
const USUAL: f32 = 2037.0;

/// A table of weights, row after row.
struct Table {
    w: Vec<f32>,
    cols: usize,
    bias: Vec<f32>,
}

struct Conv {
    /// [out][in][pitch][time]
    w: Vec<f32>,
    bias: Vec<f32>,
    ins: usize,
}

struct Net {
    conv: [Conv; 3],
    norm: [(Vec<f32>, Vec<f32>); 2],
    join: Table,
    /// Forwards and backwards in time: from the input, and from the state before.
    time: [(Table, Table); 2],
    deep: [[Table; 2]; 2],
    last: Table,
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn plain(&mut self, n: usize) -> Vec<f32> {
        let (a, b) = self.0.split_at(n * 4);
        self.0 = b;
        a.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
    }
    fn table(&mut self, rows: usize, cols: usize) -> Table {
        let scale = self.plain(rows);
        let (a, b) = self.0.split_at(rows * cols);
        self.0 = b;
        let w = a.chunks_exact(cols).zip(&scale).flat_map(|(r, s)| r.iter().map(move |v| *v as i8 as f32 * s)).collect();
        Table { w, cols, bias: vec![0.0; rows] }
    }
    fn with_bias(&mut self, rows: usize, cols: usize) -> Table {
        let mut t = self.table(rows, cols);
        t.bias = self.plain(rows);
        t
    }
    fn conv(&mut self, ins: usize) -> Conv {
        Conv { w: self.plain(CH * ins * 9), bias: self.plain(CH), ins }
    }
}

impl Net {
    fn load() -> Net {
        let file: std::borrow::Cow<[u8]> = include_bytes!("../assets/ears.bin").into();
        // Trying out other weights without building again.
        #[cfg(feature = "dev")]
        let file = std::env::var("LYRICWALL_TEST_EARS").ok().and_then(|p| std::fs::read(p).ok()).map_or(file, |f| f.into());
        let mut r = Reader(&file);
        let c0 = r.conv(1);
        let n0 = (r.plain(MEL), r.plain(MEL));
        let c1 = r.conv(CH);
        let n1 = (r.plain(MEL), r.plain(MEL));
        let c2 = r.conv(CH);
        let join = r.with_bias(H, CH * MEL / 2);
        let mut time = || {
            let (a, mut b) = (r.table(4 * H, H), r.table(4 * H, H));
            b.bias = r.plain(4 * H);
            (a, b)
        };
        let time = [time(), time()];
        let mut deep = || [r.with_bias(3 * H, 2 * H), r.with_bias(3 * H, 2 * H)];
        let deep = [deep(), deep()];
        Net { conv: [c0, c1, c2], norm: [n0, n1], join, time, deep, last: r.with_bias(CLASSES, 2 * H) }
    }
}

/// Runs the same code with the wide arithmetic of newer processors, if this one has it.
macro_rules! fast {
    ($(#[$doc:meta])* $name:ident = $plain:ident($($a:ident: $t:ty),*)) => {
        $(#[$doc])*
        fn $name($($a: $t),*) {
            #[cfg(target_arch = "x86_64")]
            {
                #[target_feature(enable = "avx2,fma")]
                unsafe fn wide($($a: $t),*) {
                    $plain($($a),*)
                }
                if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") {
                    return unsafe { wide($($a),*) };
                }
            }
            $plain($($a),*)
        }
    };
}
fast!(/** y = table * x + bias */ mul = mul_plain(t: &Table, x: &[f32], y: &mut [f32]));
fast!(/** The middle one of three neighbouring moments, each `ins` x MEL. */ conv = conv_plain(c: &Conv, x: [&[f32]; 3], y: &mut [f32]));

#[inline(always)]
fn mul_plain(t: &Table, x: &[f32], y: &mut [f32]) {
    for ((y, row), b) in y.iter_mut().zip(t.w.chunks_exact(t.cols)).zip(&t.bias) {
        let mut sum = [0.0f32; 16];
        for (r, x) in row.chunks_exact(16).zip(x.chunks_exact(16)) {
            for i in 0..16 {
                sum[i] += r[i] * x[i];
            }
        }
        *y = b + sum.iter().sum::<f32>();
    }
}

#[inline(always)]
fn conv_plain(c: &Conv, x: [&[f32]; 3], y: &mut [f32]) {
    for (o, y) in y.chunks_exact_mut(MEL).enumerate() {
        y.fill(c.bias[o]);
        for i in 0..c.ins {
            let w = &c.w[(o * c.ins + i) * 9..][..9];
            for t in 0..3 {
                let x: &[f32; MEL] = x[t][i * MEL..][..MEL].try_into().unwrap();
                let (a, b, d) = (w[t], w[3 + t], w[6 + t]);
                y[0] += b * x[0] + d * x[1];
                y[MEL - 1] += a * x[MEL - 2] + b * x[MEL - 1];
                for ((y, l), (m, r)) in y[1..MEL - 1].iter_mut().zip(&x[..MEL - 2]).zip(x[1..MEL - 1].iter().zip(&x[2..])) {
                    *y += a * l + b * m + d * r;
                }
            }
        }
    }
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

/// x * P(a normally distributed number is below x)
fn gelu(x: f32) -> f32 {
    let z = x.abs() * std::f32::consts::FRAC_1_SQRT_2;
    let t = 1.0 / (1.0 + 0.327_591_1 * z);
    let p = t * (0.254_829_6 + t * (-0.284_496_72 + t * (1.421_413_8 + t * (-1.453_152 + t * 1.061_405_4))));
    let erf = 1.0 - p * (-z * z).exp();
    0.5 * x * (1.0 + erf.copysign(x))
}

fn norm(n: &(Vec<f32>, Vec<f32>), x: &[f32], y: &mut [f32]) {
    for (x, y) in x.chunks_exact(MEL).zip(y.chunks_exact_mut(MEL)) {
        let m = x.iter().sum::<f32>() / MEL as f32;
        let v = x.iter().map(|x| (x - m) * (x - m)).sum::<f32>() / MEL as f32;
        let k = 1.0 / (v + 1e-5).sqrt();
        for i in 0..MEL {
            y[i] = gelu((x[i] - m) * k * n.0[i] + n.1[i]);
        }
    }
}

/// Keeps the newest three of something.
struct Three([Vec<f32>; 3]);

impl Three {
    fn new(n: usize) -> Self {
        Three([vec![0.0; n], vec![0.0; n], vec![0.0; n]])
    }
    /// Room for a new one; the oldest is forgotten.
    fn next(&mut self) -> &mut Vec<f32> {
        self.0.rotate_left(1);
        &mut self.0[2]
    }
    fn all(&self) -> [&[f32]; 3] {
        [&self.0[0], &self.0[1], &self.0[2]]
    }
}

struct Memory {
    h: Vec<f32>,
    c: Vec<f32>,
}

impl Memory {
    fn new() -> Self {
        Memory { h: vec![0.0; H], c: vec![0.0; H] }
    }
    /// One moment further; `from` is what the input contributes.
    fn step(&mut self, t: &Table, from: &[f32], z: &mut [f32]) {
        mul(t, &self.h, z);
        for i in 0..H {
            let [a, f, g, o] = [0, 1, 2, 3].map(|k| z[k * H + i] + from[k * H + i]);
            self.c[i] = sigmoid(f) * self.c[i] + sigmoid(a) * g.tanh();
            self.h[i] = sigmoid(o) * self.c[i].tanh();
        }
    }
}

/// Listens to one song. Give it all samples in order.
pub struct Ears {
    net: Net,
    window: Vec<f32>,
    /// For every pitch: the first line of the spectrum and how much each line counts.
    bank: Vec<(usize, Vec<f32>)>,
    heard: Vec<f32>,
    loud: f32,
    /// How many looks the loudness is based on.
    known: f32,
    looks: usize,
    mel: Three,
    first: Three,
    mid: [Three; 2],
    pool: Vec<f32>,
    fore: Memory,
    /// The newest moments: what they contribute forwards and backwards, and what the net
    /// remembered of everything before.
    queue: std::collections::VecDeque<[Vec<f32>; 3]>,
    /// So many moments came in.
    moments: usize,
    /// QUICK and CAREFUL.
    pub ahead: [usize; 2],
}

impl Default for Ears {
    fn default() -> Self {
        Self::new()
    }
}

impl Ears {
    pub fn new() -> Self {
        let mel = |f: f32| 2595.0 * (1.0 + f / 700.0).log10();
        let top = mel(RATE as f32 / 4.0);
        let edge = |i: usize| 700.0 * (10f32.powf(top * i as f32 / (MEL + 1) as f32 / 2595.0) - 1.0);
        let line = RATE as f32 / LOOK as f32;
        let bank = (0..MEL)
            .map(|m| {
                let (a, b, c) = (edge(m), edge(m + 1), edge(m + 2));
                let k: Vec<f32> = (0..=LOOK / 4).map(|i| ((i as f32 * line - a) / (b - a)).min((c - i as f32 * line) / (c - b)).max(0.0)).collect();
                let from = k.iter().position(|v| *v > 0.0).unwrap_or(0);
                let to = k.iter().rposition(|v| *v > 0.0).map_or(from, |i| i + 1);
                (from, k[from..to].to_vec())
            })
            .collect();
        Ears {
            net: Net::load(),
            window: (0..LOOK).map(|i| 0.5 - 0.5 * (TAU * i as f32 / LOOK as f32).cos()).collect(),
            bank,
            // The first look is centred on the first sample.
            heard: vec![0.0; LOOK / 2],
            loud: 0.0,
            known: 0.0,
            looks: 0,
            mel: Three::new(MEL),
            first: Three::new(CH * MEL),
            mid: [Three::new(CH * MEL), Three::new(CH * MEL)],
            pool: vec![f32::MIN; CH * MEL / 2],
            fore: Memory::new(),
            queue: Default::default(),
            moments: 0,
            ahead: [QUICK, CAREFUL],
        }
    }

    /// Forgets what it heard, but not how loud it was.
    pub fn restart(&mut self) {
        self.heard.clear();
        self.heard.resize(LOOK / 2, 0.0);
        for m in self.mid.iter_mut().chain([&mut self.mel, &mut self.first]) {
            m.0.iter_mut().for_each(|v| v.fill(0.0));
        }
        self.pool.fill(f32::MIN);
        self.fore = Memory::new();
        self.queue.clear();
        (self.looks, self.moments) = (0, 0);
    }

    /// Calls `out` with how likely every sound is (as logarithms) at the moment n * STEP
    /// after the first sample; `true` = the careful judgement, which comes later.
    pub fn push(&mut self, samples: impl Iterator<Item = f32>, mut out: impl FnMut(bool, usize, &[f32; CLASSES])) {
        self.heard.extend(samples);
        let mut from = 0;
        while from + LOOK <= self.heard.len() {
            self.look(from);
            self.think(&mut out);
            from += HOP;
        }
        self.heard.drain(..from);
    }

    fn look(&mut self, from: usize) {
        let mut re = [0.0f32; LOOK];
        let mut im = [0.0f32; LOOK];
        for i in 0..LOOK {
            re[i] = self.heard[from + i] * self.window[i];
        }
        fft(&mut re, &mut im);
        let mel = self.mel.next();
        for (m, (at, k)) in mel.iter_mut().zip(&self.bank) {
            // A look twice as long sees four times the power.
            *m = k.iter().enumerate().map(|(i, k)| k * (re[at + i] * re[at + i] + im[at + i] * im[at + i])).sum::<f32>() * 0.25;
        }
        // Spotify's volume does not matter.
        let p = mel.iter().sum::<f32>();
        self.looks += 1;
        self.known = (self.known + 1.0).min(2600.0);
        self.loud += (p - self.loud) / self.known;
        let gain = USUAL / self.loud.max(p * 0.02).max(1e-3);
        mel.iter_mut().for_each(|m| *m *= gain);
    }

    fn think(&mut self, out: &mut impl FnMut(bool, usize, &[f32; CLASSES])) {
        let n = &self.net;
        let mut a = vec![0.0; CH * MEL];
        conv(&n.conv[0], self.mel.all(), &mut a);
        a.iter_mut().for_each(|v| *v = v.max(0.0));
        norm(&n.norm[0], &a, self.mid[0].next());
        *self.first.next() = a;
        let mut a = vec![0.0; CH * MEL];
        conv(&n.conv[1], self.mid[0].all(), &mut a);
        norm(&n.norm[1], &a, self.mid[1].next());
        conv(&n.conv[2], self.mid[1].all(), &mut a);
        // These are about the look three before the newest one.
        if self.looks < 4 {
            return;
        }
        for (a, f) in a.iter_mut().zip(&self.first.0[0]) {
            *a += f;
        }
        for (p, a) in self.pool.iter_mut().zip(a.chunks_exact(2)) {
            *p = p.max(a[0]).max(a[1]);
        }
        if (self.looks - 4) % 3 != 2 {
            return;
        }
        let mut x = vec![0.0; H];
        mul(&n.join, &self.pool, &mut x);
        self.pool.fill(f32::MIN);
        let both = [0, 1].map(|i| {
            let mut y = vec![0.0; 4 * H];
            mul(&n.time[i].0, &x, &mut y);
            y
        });
        let [fore, back] = both;
        self.queue.push_back([fore, back, vec![]]);
        self.moments += 1;
        let mut z = vec![0.0; 4 * H];
        let [quick, careful] = self.ahead;
        if let Some(i) = self.queue.len().checked_sub(quick + 1) {
            self.fore.step(&n.time[0].1, &self.queue[i][0], &mut z);
            self.queue[i][2] = self.fore.h.clone();
            out(false, self.moments - 1 - quick, &self.judge(i));
        }
        if self.queue.len() > careful {
            out(true, self.moments - 1 - careful, &self.judge(0));
            self.queue.pop_front();
        }
    }

    /// What is sung at the queue's moment `i`, knowing everything that came in so far.
    fn judge(&self, i: usize) -> [f32; CLASSES] {
        let n = &self.net;
        let mut z = vec![0.0; 4 * H];
        let mut back = Memory::new();
        for q in self.queue.iter().skip(i).rev() {
            back.step(&n.time[1].1, &q[1], &mut z);
        }
        let mut y = [&self.queue[i][2][..], &back.h[..]].concat();
        for pair in &n.deep {
            let mut o = Vec::with_capacity(2 * H);
            for t in pair {
                mul(t, &y, &mut z);
                o.extend((0..H).map(|i| sigmoid(z[2 * H + i]) * (sigmoid(z[i]) * z[H + i].tanh()).tanh()));
            }
            y = o;
        }
        let mut r = [0.0; CLASSES];
        mul(&n.last, &y, &mut r);
        let top = r.iter().fold(f32::MIN, |a, b| a.max(*b));
        let sum = r.iter().map(|v| (v - top).exp()).sum::<f32>().ln() + top;
        r.iter_mut().for_each(|v| *v -= sum);
        r
    }
}
