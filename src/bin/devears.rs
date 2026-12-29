//! Development only: listens to raw sound (16 bit, mono, 44100 Hz) and writes what the
//! net makes of it (32-bit numbers, 72 per step).
//!     devears SOUND.s16 QUICK OUT.f32 CAREFUL OUT.f32
use lyricwall::ears::Ears;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let s: Vec<f32> = std::fs::read(&a[1]).unwrap().chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
    let mut e = Ears::new();
    e.ahead = [a[2].parse().unwrap(), a[4].parse().unwrap()];
    let mut o = [vec![], vec![]];
    let t = std::time::Instant::now();
    for c in s.chunks(441) {
        e.push(c.iter().copied(), |careful, _, r| o[careful as usize].extend(r.iter().flat_map(|v| v.to_le_bytes())));
    }
    eprintln!("{:.1} s of music in {:.2} s", s.len() as f32 / 44100.0, t.elapsed().as_secs_f32());
    std::fs::write(&a[3], &o[0]).unwrap();
    std::fs::write(&a[5], &o[1]).unwrap();
}
