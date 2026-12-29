//! Development only: plays a song to the learning part of LyricWall, faster than real
//! time, and writes when each word was shown the first time and the second time.
//!     devlearn SOUND.s16 SONG.lrc near|free SECONDS [CLOCK] > "written shown learned again" per word
//! CLOCK: the player's clock is this wrong the second time.
//! SOUND.s16: 16 bit, mono, 44100 Hz.
use lyricwall::learn::{Live, Pace, Pupil, Task};
use lyricwall::lyrics::parse_lrc;
use lyricwall::styles::LEAD;
use lyricwall::timing::Kind;
use std::sync::Arc;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let _ = lyricwall::LOGGER.set(Box::new(|s| eprintln!("{s}")));
    let duration: f64 = a[4].parse().unwrap();
    let mut song = parse_lrc(&std::fs::read_to_string(&a[2]).unwrap(), duration).unwrap();
    song.record = Some(lyricwall::share::Record { duration, ..Default::default() });
    let song = Arc::new(song);
    let sound: Vec<f32> = std::fs::read(&a[1]).unwrap().chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
    // Looks differ in how early something has to begin before a word.
    let early: f64 = std::env::var("EARLY").map_or(0.12, |v| v.parse().unwrap());
    let live = Arc::new(Live::default());
    let mut pupil = Pupil::new(live.clone());
    let task = Task { song: song.clone(), title: "T".into(), artist: "A".into(), duration, near: a[3] == "near", known: false };
    pupil.turn(1, 1, None, true);
    let words: Vec<f64> = song.lines.iter().flat_map(|l| &l.words).map(|w| w.start).collect();
    let mut shown = vec![f64::NAN; words.len()];
    let (mut pace, mut n, mut learned, mut heard) = (Pace::default(), 0, None, 0);
    let mut worked = std::time::Duration::ZERO;
    for f in 0..(duration * 60.0) as usize {
        // The lyrics arrive a second after the song has begun.
        if f == 60 {
            pupil.turn(1, 2, Some(task.clone()), false);
        }
        let t = f as f64 / 60.0;
        // Windows hands over pieces of 10 ms, about 10 ms after they were played.
        let t0 = std::time::Instant::now();
        while (heard + 441) as f64 / 44100.0 + 0.010 <= t && heard + 441 <= sound.len() {
            if let Some(h) = pupil.hear(&sound[heard..heard + 441], heard as f64 / 44100.0) {
                learned = h.solve().map(|l| {
                    eprintln!("sure {}", l.sure);
                    l.song
                });
            }
            heard += 441;
        }
        worked += t0.elapsed();
        let at = pace.step(&live, 2 - (f < 60) as u64, t, 0.0, 1.0 / 60.0);
        let place = |w: f64| if pace.timing.active() { pace.timing.at(w, Kind::Start, early) } else { w };
        while n < words.len() && at >= place(words[n]) - LEAD {
            shown[n] = t + LEAD;
            n += 1;
        }
    }
    eprintln!("{duration:.0} s of music took {:.1} s", worked.as_secs_f64());
    let again = learned.as_ref().map(|s| second(s, &sound, duration, a.get(5).map_or(0.0, |v| v.parse().unwrap())));
    let learned: Vec<f64> = learned.iter().flat_map(|s| &s.lines).flat_map(|l| &l.words).map(|w| w.start).collect();
    for (i, w) in words.iter().enumerate() {
        println!("{w:.3} {:.3} {:.3} {:.3}", shown[i], learned.get(i).copied().unwrap_or(f64::NAN), again.as_ref().map_or(f64::NAN, |a| a[i]));
    }
}

/// The song again, now with the times that were learned: when is each word shown?
fn second(song: &lyricwall::lyrics::Song, sound: &[f32], duration: f64, wrong: f64) -> Vec<f64> {
    let live = Arc::new(Live::default());
    let mut pupil = Pupil::new(live.clone());
    pupil.turn(1, 1, Some(Task { song: Arc::new(song.clone()), title: "T".into(), artist: "A".into(), duration, near: true, known: true }), false);
    let words: Vec<f64> = song.lines.iter().flat_map(|l| &l.words).map(|w| w.start).collect();
    let mut shown = vec![f64::NAN; words.len()];
    let (mut pace, mut n, mut heard) = (Pace::default(), 0, 0);
    let mut worked = std::time::Duration::ZERO;
    for f in 0..(duration * 60.0) as usize {
        let t = f as f64 / 60.0;
        let t0 = std::time::Instant::now();
        while (heard + 441) as f64 / 44100.0 + 0.010 <= t && heard + 441 <= sound.len() {
            assert!(pupil.hear(&sound[heard..heard + 441], heard as f64 / 44100.0 + wrong).is_none());
            heard += 441;
        }
        worked += t0.elapsed();
        let at = pace.step(&live, 1, t + wrong, 0.0, 1.0 / 60.0);
        while n < words.len() && at >= words[n] - LEAD {
            shown[n] = t + LEAD;
            n += 1;
        }
    }
    eprintln!("second time took {:.1} s", worked.as_secs_f64());
    shown
}
