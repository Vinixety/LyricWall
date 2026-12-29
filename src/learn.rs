//! Learns when the words of a song are sung. The first time a song plays, `Pupil`
//! listens along: `Live` knows which words have begun, and `Pace` makes the words wait
//! for the singer. Afterwards the exact time of every word is worked out and remembered
//! in a small text file, so that the song is right from its first second the next time.
//! What is remembered are words and times, never sound.

use crate::ears::{Ears, RATE, STEP};
use crate::find::file_name;
use crate::follow::{align, Follower, Heard, Script};
use crate::lyrics::{parse_lyricsfile, Line, Song};
use crate::share;
use crate::styles::LEAD;
use crate::timing::Timing;
use crate::unison::Credit;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

// ---------------------------------------------------------------- while it plays

struct Now {
    song_id: u64,
    /// The words' times are exact, so only the player's clock can be wrong.
    exact: bool,
    follower: Follower,
}

/// The follower of the current song: the listening thread feeds it, the drawing loop asks.
#[derive(Default)]
pub struct Live(Mutex<Option<Now>>);

impl Live {
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Now>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The time by which the lyrics are drawn, and when each word is really shown. Lyrics
/// whose times are exact are only moved as a whole, slowly, when the player's clock turns
/// out to be off.
#[derive(Default)]
pub struct Pace {
    song_id: u64,
    last: f64,
    /// How far the player's clock is ahead of the singer.
    ahead: f64,
    pub timing: Timing,
}

/// So long the last moments before a word take once it is sung (see timing.rs).
const CATCH_UP: f64 = 0.03;

/// The player's clock is only corrected if it is off by more than this. Less may just be
/// how a singer pronounces the words.
const LEAST: f64 = 0.07;

impl Pace {
    /// `real` is where the song is now. The user wants the words `offset` earlier.
    pub fn step(&mut self, live: &Live, song_id: u64, real: f64, offset: f64, dt: f64) -> f64 {
        // Words can always come later than they are sung. Earlier only if they are expected.
        let (pos, late) = (real + offset.max(0.0), offset.min(0.0));
        let moved = pos - self.last;
        self.last = pos;
        let new = song_id != self.song_id;
        if new {
            *self = Pace { song_id, last: pos, ..Default::default() };
        }
        let mut l = live.lock();
        let now = l.as_mut().filter(|n| n.song_id == song_id);
        let Some(Now { exact, follower: f, .. }) = now else {
            self.timing = Timing::default();
            return pos + late;
        };
        if *exact {
            let lag = f.lag().map_or(self.ahead, |l| if l.0.abs() < LEAST { 0.0 } else { l.0 });
            self.ahead += (lag - self.ahead).clamp(-0.12 * dt, 0.12 * dt);
            return pos - self.ahead + late;
        }
        if !(-0.3..0.7).contains(&moved) || !self.timing.active() {
            self.timing = Timing::new(&f.script().expected, pos);
        }
        // Only while there is something fresh to go by.
        let fresh = (0.0..0.6).contains(&(real - f.heard_until()));
        let sung = fresh.then(|| {
            // A word needs a moment to appear, so decide that much earlier.
            f.show(pos + LEAD + CATCH_UP);
            f.shown
        });
        self.timing.step(pos, dt, sung);
        pos + late
    }
}

// ---------------------------------------------------------------- listening

/// A song to learn.
#[derive(Clone)]
pub struct Task {
    pub song: Arc<Song>,
    pub title: String,
    pub artist: String,
    pub duration: f64,
    /// The times of the lines are about right.
    pub near: bool,
    /// Learned already: only find out if the player's clock is right.
    pub known: bool,
}

struct Lesson {
    song_id: u64,
    task: Task,
    script: Script,
}

/// Quieter than this and nothing can be recognised.
const FAINT: f32 = 2e-4;
/// This much of the song must have been heard.
const ENOUGH: f64 = 0.97;

/// Lyrics that fit less than this are not what was sung. (On songs the net had never
/// heard, 104 wrong lyrics scored at most 1.03 and 19 of 20 right ones at least 1.29.)
const FITS: f32 = 1.1;
/// Less than this heard for every written sound is only noise.
const CLEAR: f32 = 0.02;

/// Times are only given to others if the lyrics fit at least this well, if the singing was
/// heard this clearly, and if the lines begin about where they did before: usually within
/// this many seconds, and nearly none somewhere else. On 20 songs the net had never heard
/// this let 13 pass, with 83 to 98 % of their words in the right place, and held back
/// every one below that.
const SURE: (f32, f32, f64, f64) = (1.3, 0.06, 0.15, 0.03);

/// So many words are enough to know how right the player's clock is.
const CERTAIN: usize = 30;

/// Everything heard about a song, ready to be worked out.
pub struct Homework {
    task: Task,
    script: Script,
    heard: Heard,
}

pub struct Pupil {
    live: Arc<Live>,
    ears: Option<Ears>,
    /// Where in the song the first sample was that the ears got.
    start: f64,
    samples: usize,
    loud: f32,
    song_id: u64,
    track: u64,
    lesson: Option<Lesson>,
    heard: Heard,
    done: bool,
    /// It is known how right the player's clock is.
    sure: bool,
}

impl Pupil {
    pub fn new(live: Arc<Live>) -> Self {
        Pupil { live, ears: None, start: 0.0, samples: 0, loud: 0.0, song_id: 0, track: 0, lesson: None, heard: Heard::default(), done: false, sure: false }
    }

    /// Call this whenever the song or its lyrics change. `None` = there is nothing to learn.
    /// `maybe` = the lyrics are still being looked for. Returns what was learned from the
    /// song before.
    pub fn turn(&mut self, track: u64, song_id: u64, task: Option<Task>, maybe: bool) -> Option<Homework> {
        if self.knows(track, song_id) {
            return None;
        }
        let before = self.finish();
        if track != self.track {
            self.heard = Heard::default();
        }
        (self.track, self.song_id) = (track, song_id);
        (self.done, self.sure) = (false, false);
        self.lesson = task.and_then(|task| Some(Lesson { song_id, script: Script::new(&task.song)?, task }));
        *self.live.lock() = self
            .lesson
            .as_ref()
            .filter(|l| l.task.near)
            .map(|l| Now { song_id: l.song_id, exact: l.task.song.word_synced, follower: Follower::new(l.script.clone()) });
        if self.lesson.is_none() && !maybe {
            self.ears = None;
            self.heard = Heard::default();
        } else if self.ears.is_none() {
            self.ears = Some(Ears::new());
            self.samples = 0;
        }
        before
    }

    pub fn knows(&self, track: u64, song_id: u64) -> bool {
        (track, song_id) == (self.track, self.song_id)
    }

    pub fn wants(&self) -> bool {
        self.ears.is_some()
    }

    /// Everything that was heard, once it is enough.
    fn finish(&mut self) -> Option<Homework> {
        let l = self.lesson.as_ref().filter(|l| !self.done && !l.task.known)?;
        let e = &l.script.expected;
        let (from, to) = if l.task.near { (e[0] - 0.5, e[e.len() - 1] + 1.0) } else { (1.0, l.task.duration - 6.0) };
        if self.heard.share(from, to) < ENOUGH {
            return None;
        }
        self.done = true;
        Some(Homework { task: l.task.clone(), script: l.script.clone(), heard: std::mem::take(&mut self.heard) })
    }

    /// Mono sound whose first sample belongs to the moment `pos` of the song.
    pub fn hear(&mut self, sound: &[f32], pos: f64) -> Option<Homework> {
        let ears = self.ears.as_mut()?;
        if sound.is_empty() {
            return None;
        }
        let level = sound.iter().map(|s| s * s).sum::<f32>() / sound.len() as f32;
        self.loud += (level - self.loud) * (sound.len() as f32 / (2.0 * RATE as f32)).min(1.0);
        let start = pos - self.samples as f64 / RATE as f64;
        let off = start - self.start;
        if self.samples == 0 || off.abs() > 0.25 {
            // Another place in the song.
            ears.restart();
            (self.start, self.samples) = (pos, 0);
            self.sure = false;
        } else {
            // The clock is corrected a little now and then.
            self.start += off * 0.02;
        }
        if self.sure {
            // Nothing more to find out, so save the work.
            self.samples += sound.len();
            return None;
        }
        let first = self.start;
        let faint = self.loud.sqrt() < FAINT;
        let (heard, live) = (&mut self.heard, &self.live);
        ears.push(sound.iter().copied(), |careful, n, r| {
            let t = first + n as f64 * STEP;
            if t < 0.0 || faint {
                return;
            }
            if careful {
                heard.add(t, r);
            } else if let Some(n) = live.lock().as_mut() {
                n.follower.hear(t, r);
            }
        });
        self.samples += sound.len();
        let known = self.lesson.as_ref().is_some_and(|l| l.task.known);
        self.sure = known && self.live.lock().as_ref().is_some_and(|n| n.follower.lag().is_some_and(|l| l.1 >= CERTAIN));
        // Work it out during the last seconds of the song.
        let l = self.lesson.as_ref()?;
        let last = l.script.expected.last()?;
        let end = l.task.duration - if *last > l.task.duration - 6.0 { 1.0 } else { 3.0 };
        if pos > if l.task.near { end.min(last + 12.0) } else { end } { self.finish() } else { None }
    }
}

/// What came out of it.
pub struct Learned {
    pub song: Song,
    /// These times are good enough for everybody else, and nobody has made any before.
    pub sure: bool,
    /// By how much all lines moved. It may be the player's clock on this computer, so it
    /// stays here.
    pub shift: f64,
}

impl Homework {
    /// Works out the times. `None` if these lyrics are not what was sung, or if it was
    /// not possible to tell. Takes about a third of a second.
    pub fn solve(&self) -> Option<Learned> {
        // Lines at the very end that were not heard any more keep their written times.
        let all = &self.script;
        let script = if self.task.near { all.until(self.heard.end())? } else { all.clone() };
        let found = align(&script, &self.heard, self.task.near)?;
        crate::log(&format!("learning: \"{}\" fits {:.2}, clearness {:.2}", self.task.title, found.fit, found.clear));
        if found.fit < FITS || found.clear < CLEAR || script.words() < 12 {
            return None;
        }
        let song = self.timed(script.words(), &found.words)?;
        // How much the lines have moved, apart from all of them being early or late.
        let begin = |s: &Song| s.lines.iter().filter_map(|l| Some(l.words.first()?.start)).collect::<Vec<_>>();
        let mut moved: Vec<f64> = begin(&song).iter().zip(begin(&self.task.song)).map(|(a, b)| a - b).collect();
        moved.sort_by(f64::total_cmp);
        let shift = moved[moved.len() / 2];
        moved.iter_mut().for_each(|d| *d = (*d - shift).abs());
        moved.sort_by(f64::total_cmp);
        let usual = moved[moved.len() / 2];
        let lost = moved.iter().filter(|d| **d > 0.6).count() as f64 / moved.len() as f64;
        crate::log(&format!("learning: the lines moved by {shift:.2} s, and {usual:.2} s from each other, {:.0} % by a lot", lost * 100.0));
        let old = &self.task.song;
        let same_length = old.record.as_ref().is_some_and(|r| (r.duration - self.task.duration).abs() <= 2.0);
        let sure = self.task.near && !old.word_synced && old.credit.is_none() && same_length && shift.abs() < 1.0 && script.words() == all.words()
            && found.fit >= SURE.0 && found.clear >= SURE.1 && usual <= SURE.2 && lost <= SURE.3;
        Some(Learned { song, sure, shift })
    }

    /// The song with these times for its first `heard` words.
    fn timed(&self, heard: usize, times: &[(f64, f64)]) -> Option<Song> {
        let given = &self.script.expected;
        let mut times = times[..heard].to_vec();
        if self.task.song.word_synced {
            // Somebody has timed the words already. Trust that, and only check whether
            // all of it is a little early or late here.
            let mut off: Vec<f64> = times.iter().zip(given).map(|(t, g)| t.0 - g).collect();
            let all = off.clone();
            off.sort_by(f64::total_cmp);
            let shift = off[off.len() / 2];
            let alike = all.iter().filter(|o| (**o - shift).abs() < 0.2).count() as f64 / all.len() as f64;
            if alike > 0.75 && shift.abs() < 1.5 {
                let shift = if shift.abs() < 0.03 { 0.0 } else { shift };
                let words = self.task.song.lines.iter().flat_map(|l| &l.words);
                times = words.map(|w| ((w.start + shift).max(0.0), w.end + shift)).take(heard).collect();
            }
        }
        // The rest is as late as the words before it were.
        let mut off: Vec<f64> = times.iter().zip(given).rev().take(12).map(|(t, g)| t.0 - g).collect();
        off.sort_by(f64::total_cmp);
        let (shift, after) = (off[off.len() / 2], times[times.len() - 1].0);
        for w in self.task.song.lines.iter().flat_map(|l| &l.words).skip(times.len()) {
            let start = (w.start + shift).max(after);
            times.push((start, (w.end + shift).max(start + 0.05)));
        }
        let mut song = (*self.task.song).clone();
        let mut t = times.into_iter();
        for w in song.lines.iter_mut().flat_map(|l| &mut l.words) {
            (w.start, w.end) = t.next()?;
        }
        song.word_synced = true;
        Some(song)
    }

    /// What to send to LRCLIB, unless this song was sent before.
    pub fn message(&self, dir: &Path, l: &Learned) -> Option<String> {
        (l.sure && !self.mark(dir).exists()).then(|| share::message(&l.song, l.shift)).flatten()
    }

    /// This file stands for a song that was sent.
    pub fn mark(&self, dir: &Path) -> PathBuf {
        path(dir, &self.task.title, &self.task.artist).with_extension("shared")
    }

    pub fn save(&self, dir: &Path, song: &Song) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let path = path(dir, &self.task.title, &self.task.artist);
        let new = path.with_extension("new");
        std::fs::write(&new, write(song, &self.task.title, &self.task.artist, self.task.duration))?;
        std::fs::rename(new, path)?;
        tidy(dir);
        Ok(())
    }
}

// ---------------------------------------------------------------- remembering

/// So many songs are remembered.
const MOST: usize = 3000;

fn path(dir: &Path, title: &str, artist: &str) -> PathBuf {
    dir.join(file_name(title, artist)).with_extension("times")
}

/// Forgets the oldest songs when there are very many.
fn tidy(dir: &Path) {
    let Ok(all) = std::fs::read_dir(dir) else { return };
    let mut all: Vec<_> = all
        .flatten()
        .filter(|f| f.path().extension().is_some_and(|e| e == "times"))
        .filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path())))
        .collect();
    all.sort();
    for (_, p) in all.iter().take(all.len().saturating_sub(MOST)) {
        let _ = std::fs::remove_file(p);
    }
}

pub fn forget(dir: &Path, title: &str, artist: &str) -> bool {
    std::fs::remove_file(path(dir, title, artist)).is_ok()
}

/// The song as it was learned earlier, if it is the same recording.
pub fn remembered(dir: &Path, title: &str, artist: &str, duration: f64) -> Option<Song> {
    let p = path(dir, title, artist);
    if std::fs::metadata(&p).ok()?.len() > 2 << 20 {
        return None;
    }
    let text = std::fs::read_to_string(p).ok()?;
    let long = text.lines().find_map(|l| l.trim().strip_prefix("duration_ms: "))?.parse::<f64>().ok()? / 1000.0;
    if (long - duration).abs() > 2.0 {
        return None;
    }
    let value = |k: &str| text.lines().find_map(|l| serde_json::from_str(l.trim().strip_prefix(k)?).ok());
    let credit = value("credit_song: ").map(|song| Credit { song, name: value("credit_name: ").unwrap_or_default(), person: value("credit_person: ").unwrap_or_default() });
    parse_lyricsfile(&text, duration).filter(|s| s.word_synced).map(|s| Song { credit, ..s })
}

/// The words of a line as pieces that put together give exactly the line.
pub(crate) fn pieces(line: &str, words: &[String]) -> Option<Vec<String>> {
    let mut cuts = Vec::new();
    let mut at = 0;
    for w in words {
        let i = at + line[at..].find(w.as_str())?;
        // Brackets and quotes before a word belong to it.
        cuts.push(line[at..i].rfind(char::is_whitespace).map_or(i, |s| at + s + 1));
        at = i + w.len();
    }
    *cuts.first_mut()? = 0;
    cuts.push(line.len());
    Some(cuts.windows(2).map(|c| line[c[0]..c[1]].to_string()).collect())
}

/// The same format that LRCLIB uses for lyrics with a time for every word.
fn write(song: &Song, title: &str, artist: &str, duration: f64) -> String {
    let mut o = format!(
        "version: '1.0'\nmetadata:\n  title: {}\n  artist: {}\n  duration_ms: {}\n  instrumental: false\n",
        quote(title), quote(artist), ms(duration)
    );
    if let Some(c) = &song.credit {
        o += &format!("  credit_name: {}\n  credit_song: {}\n  credit_person: {}\n", quote(&c.name), quote(&c.song), quote(&c.person));
    }
    o += "lines:\n";
    for (n, l) in song.lines.iter().enumerate() {
        let words: Vec<String> = l.words.iter().map(|w| w.text.clone()).collect();
        let shown = l.text();
        let exact = song.raw.get(n).and_then(|raw| Some((raw.clone(), pieces(raw, &words)?)));
        let (text, parts) = exact.or_else(|| pieces(&shown, &words).map(|p| (shown, p))).unwrap_or_default();
        if parts.is_empty() {
            continue;
        }
        o += &entry(l, &text, &parts);
    }
    o
}

pub(crate) fn quote(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

pub(crate) fn ms(t: f64) -> u64 {
    (t * 1000.0).round().max(0.0) as u64
}

/// One line of such a file. `parts` = the words exactly as they are written.
pub(crate) fn entry(l: &Line, text: &str, parts: &[String]) -> String {
    let (start, end) = (l.words.first().map_or(0.0, |w| w.start), l.words.last().map_or(0.0, |w| w.end));
    let mut o = format!("- text: {}\n  start_ms: {}\n  end_ms: {}\n  words:\n", quote(text), ms(start), ms(end));
    for (w, p) in l.words.iter().zip(parts) {
        o += &format!("  - text: {}\n    start_ms: {}\n", quote(p), ms(w.start));
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::parse_lrc;

    const LRC: &str = "[00:10.00] \"Paper boats\", again (on the water)\n[00:14.00]Don't - go...\n[00:20.00]紙の船 が, 行く";

    #[test]
    fn what_is_written_is_read_back() {
        let mut s = parse_lrc(LRC, 60.0).unwrap();
        for (i, w) in s.lines.iter_mut().flat_map(|l| &mut l.words).enumerate() {
            w.start = 10.0 + i as f64 * 0.7 + if i > 3 { 2.0 } else { 0.0 };
            w.end = w.start + 0.5;
        }
        s.credit = Some(Credit { name: "A \"B\": c".into(), song: "https://x/1".into(), person: "https://x/2".into() });
        let text = write(&s, "Boats: \"live\"", "Some, One", 60.2);
        assert!(text.contains("- text: \"\\\"Paper boats\\\", again (on the water)\""), "{text}");
        let dir = std::env::temp_dir().join(format!("lyricwall-learn-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(path(&dir, "Boats: \"live\"", "Some, One"), &text).unwrap();
        let r = remembered(&dir, "Boats: \"live\"", "Some, One", 60.0).unwrap();
        assert!(r.word_synced && r.credit == s.credit);
        let words = |s: &Song| s.lines.iter().map(|l| l.words.iter().map(|w| (w.text.clone(), (w.start * 1000.0).round())).collect::<Vec<_>>()).collect::<Vec<_>>();
        assert_eq!(words(&r), words(&s));
        // Another recording of the same song.
        assert!(remembered(&dir, "Boats: \"live\"", "Some, One", 64.0).is_none());
        assert!(remembered(&dir, "Boats", "Some, One", 60.0).is_none());
        assert!(forget(&dir, "Boats: \"live\"", "Some, One") && !forget(&dir, "Boats: \"live\"", "Some, One"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Songs that are sung until they end, and songs that are cut off (Spotify can blend
    /// into the next one). Working out the times must cope with every end.
    #[test]
    fn a_song_may_end_anywhere() {
        use crate::ears::{CLASSES, NOTHING};
        let mut text: String = (0..20).map(|i| format!("[{:02}:{:02}.00]I was walking down the road\n", (10 + i * 4) / 60, (10 + i * 4) % 60)).collect();
        text += "[01:32.00]and I will never let you go away from me again\n";
        let song = Arc::new(parse_lrc(&text, 100.0).unwrap());
        let words: Vec<_> = song.lines.iter().flat_map(|l| &l.words).cloned().collect();
        let script = Script::new(&song).unwrap();
        for tenth in (780..1000).step_by(4) {
            for near in [true, false] {
                let (end, mut heard, mut x) = (tenth as f64 / 10.0, Heard::default(), 7u32);
                for i in 0..(end / STEP) as usize {
                    let r: [f32; CLASSES] = std::array::from_fn(|c| {
                        x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
                        let v = (x >> 16 & 0x7fff) as f32 / 32768.0;
                        if c == NOTHING { -0.3 * v } else { -2.0 - 8.0 * v }
                    });
                    heard.add(i as f64 * STEP, &r);
                }
                let task = Task { song: song.clone(), title: "T".into(), artist: "A".into(), duration: 100.0, near, known: false };
                let h = Homework { task, script: script.clone(), heard };
                let _ = h.solve();
                // Noise is no singing, so look past the check for that.
                if near {
                    let s = h.timed(h.script.until(end).unwrap().words(), &h.script.until(end).and_then(|s| align(&s, &h.heard, true)).unwrap().words).unwrap();
                    let got: Vec<_> = s.lines.iter().flat_map(|l| &l.words).collect();
                    assert!(got.len() == words.len() && got.windows(2).all(|w| w[0].start <= w[1].start), "{end}");
                    assert!(got.iter().zip(&words).all(|(g, w)| (g.start - w.start).abs() < 6.0 && g.end > g.start), "{end}");
                }
            }
        }
    }

    #[test]
    fn without_listening_the_clock_counts() {
        let (live, mut p) = (Live::default(), Pace::default());
        for i in 0..200 {
            let t = i as f64 / 60.0;
            assert!((p.step(&live, 1, t, 0.0, 1.0 / 60.0) - t).abs() < 1e-9);
        }
        // A jump is followed at once, in both directions.
        assert_eq!(p.step(&live, 1, 90.0, 0.0, 1.0 / 60.0), 90.0);
        assert_eq!(p.step(&live, 1, 20.0, 0.0, 1.0 / 60.0), 20.0);
    }

    #[test]
    fn a_wrong_clock_is_noticed() {
        use crate::ears::{CLASSES, NOTHING};
        // Twenty words with known times, sung 0.3 s later than the player says.
        let sounds: Vec<Vec<u8>> = (0..20u8).map(|w| vec![w % 7 + 1, w % 5 + 10, w % 3 + 20]).collect();
        let times: Vec<f64> = (0..20).map(|w| 5.0 + w as f64 * 0.6).collect();
        let script = Script::from_sounds(&[sounds.clone()], times.clone()).unwrap();
        let live = Live(Mutex::new(Some(Now { song_id: 1, exact: true, follower: Follower::new(script) })));
        let (mut pace, mut next, mut last) = (Pace::default(), 0, -0.11);
        for i in 0..(20.0 * 60.0) as usize {
            let t = i as f64 / 60.0;
            while (next as f64) * STEP + 0.12 < t {
                let at = next as f64 * STEP;
                let mut r = [-9.0f32; CLASSES];
                r[NOTHING] = -0.01;
                for (w, s) in sounds.iter().enumerate() {
                    for (k, c) in s.iter().enumerate() {
                        if (at - (times[w] + 0.3 + 0.12 * k as f64)).abs() <= STEP * 0.5 {
                            (r[*c as usize], r[NOTHING]) = (-0.05, -3.0);
                        }
                    }
                }
                live.lock().as_mut().unwrap().follower.hear(at, &r);
                next += 1;
            }
            let shown = pace.step(&live, 1, t, -0.1, 1.0 / 60.0);
            assert!(shown > last && shown - last < 0.02, "{last} -> {shown}");
            last = shown;
            // The user's own setting of 0.1 s later counts on top.
            if t > 14.0 {
                assert!((t - shown - 0.4).abs() < 0.05, "{t}: {}", t - shown);
            }
        }
        // It is remembered after a jump.
        assert!((pace.step(&live, 1, 8.0, 0.0, 0.016) - 7.7).abs() < 0.05);
    }

    #[test]
    fn the_words_wait_but_the_picture_does_not() {
        // Nobody sings: every word waits as long as it may, then comes anyway.
        let s = Arc::new(parse_lrc("[00:01.00]one two three\n[00:04.00]four five", 10.0).unwrap());
        let live = Arc::new(Live::default());
        let mut pupil = Pupil::new(live.clone());
        let task = Task { song: s.clone(), title: "T".into(), artist: "A".into(), duration: 10.0, near: true, known: false };
        assert!(pupil.turn(1, 1, Some(task), false).is_none() && pupil.wants());
        // Soft hiss, loud enough to be listened to.
        let mut x = 1u32;
        let hiss: Vec<f32> = (0..RATE * 10).map(|_| { x = x.wrapping_mul(1_103_515_245).wrapping_add(12345); ((x >> 16) as f32 / 65536.0 - 0.5) * 0.01 }).collect();
        let (mut pace, mut last, frame) = (Pace::default(), 0, RATE / 60);
        let words: Vec<f64> = s.lines.iter().flat_map(|l| &l.words).map(|w| w.start).collect();
        let mut waited = false;
        for (i, c) in hiss.chunks_exact(frame).enumerate() {
            let t = i as f64 / 60.0;
            assert!(pupil.hear(c, t).is_none_or(|h| h.solve().is_none()));
            let at = pace.step(&live, 1, t, 0.0, 1.0 / 60.0);
            assert!((at - t).abs() < 1e-9, "the picture stands still at {t}");
            let shown = pace.timing.count();
            assert!(shown >= last);
            last = shown;
            waited |= words.iter().filter(|w| **w + 0.2 < t).count() > shown;
            assert!(shown >= words.iter().filter(|w| **w + 0.8 < t).count(), "still waiting at {t}");
        }
        assert!(waited);
    }
}
