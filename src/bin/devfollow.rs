//! Development only: runs the follower or the aligner on what the net made of a song.
//!     devfollow facts|show|near|free SONG.txt HEARD.f32 [DELAY]
//!     devfollow lag SONG.txt HEARD.f32 CLOCK    prints what the clock's error is thought to be
//! SONG.txt: one line per word: number of the line, expected time, sounds.
use lyricwall::ears::{CLASSES, DELAY, STEP};
use lyricwall::follow::{align, Follower, Heard, Script};
use std::io::Write;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let text = std::fs::read_to_string(&a[2]).unwrap();
    if a[1] == "words" {
        // devfollow words SONG.lrc DURATION
        let song = lyricwall::lyrics::parse_lrc(&text, a[3].parse().unwrap()).unwrap();
        print!("{}", Script::new(&song).unwrap().listing());
        return;
    }
    let (mut lines, mut times): (Vec<Vec<Vec<u8>>>, Vec<f64>) = (vec![], vec![]);
    for l in text.lines() {
        let mut f = l.split(' ');
        let n: usize = f.next().unwrap().parse().unwrap();
        lines.resize(lines.len().max(n + 1), vec![]);
        times.push(f.next().unwrap().parse().unwrap());
        lines[n].push(f.map(|v| v.parse().unwrap()).collect());
    }
    let script = Script::from_sounds(&lines, times).unwrap();
    let raw = std::fs::read(&a[3]).unwrap();
    let rows: Vec<[f32; CLASSES]> = raw
        .chunks_exact(CLASSES * 4)
        .map(|r| std::array::from_fn(|i| f32::from_le_bytes(r[i * 4..i * 4 + 4].try_into().unwrap())))
        .collect();
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    if a[1] == "near" || a[1] == "free" {
        let mut h = Heard::default();
        rows.iter().enumerate().for_each(|(i, r)| h.add(i as f64 * STEP, r));
        let f = align(&script, &h, a[1] == "near").unwrap();
        writeln!(out, "{} {}", f.fit, f.clear).unwrap();
        f.words.iter().for_each(|w| writeln!(out, "{:.3} {:.3}", w.0, w.1).unwrap());
        return;
    }
    if a[1] == "lag" {
        let wrong: f64 = a[4].parse().unwrap();
        let mut f = Follower::new(script);
        let mut last = 0;
        for (i, r) in rows.iter().enumerate() {
            f.hear(i as f64 * STEP + wrong, r);
            let n = f.lag().map_or(last, |l| l.1);
            if n != last {
                writeln!(out, "{:.2} {n} {:.3}", i as f64 * STEP, f.lag().unwrap().0).unwrap();
                last = n;
            }
            if n == 40 {
                break;
            }
        }
        return;
    }
    let delay = a.get(4).map_or(DELAY + 0.025, |d| d.parse().unwrap());
    let mut f = Follower::new(script);
    let words = f.script().words();
    let mut shown = vec![0.0; words];
    for (i, r) in rows.iter().enumerate() {
        let t = i as f64 * STEP;
        f.hear(t, r);
        let now = t + delay;
        if a[1] == "facts" {
            for w in 0..words {
                if (-1.3..2.0).contains(&(now - f.script().expected[w])) {
                    out.write_all(&(w as f32).to_le_bytes()).unwrap();
                    out.write_all(&(now as f32).to_le_bytes()).unwrap();
                    f.facts(w, now).iter().for_each(|v| out.write_all(&v.to_le_bytes()).unwrap());
                }
            }
        } else {
            let n = f.shown;
            f.show(now);
            shown[n..f.shown].fill(now);
        }
    }
    if a[1] == "show" {
        shown.iter().for_each(|s| writeln!(out, "{s:.3}").unwrap());
    }
}
