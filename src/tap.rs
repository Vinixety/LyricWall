//! Timing a song by hand: the user presses a key as each line starts. This is
//! only the bookkeeping; the window is in `tapwin.rs`.

/// People press a moment after they hear the line begin.
const REACTION: f64 = 0.08;
/// Going back this far or more is on purpose, not the clock correcting itself.
const BACK: f64 = 0.6;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    /// Waiting for the user to start the song.
    Ready,
    Running,
    /// The song ended before the lyrics did.
    Over,
    /// Every line has been dealt with.
    Done,
}

pub struct Tap {
    pub title: String,
    pub artist: String,
    pub stage: Stage,
    pub duration: f64,
    lines: Vec<String>,
    /// When each line so far starts, or None if it is not sung.
    marks: Vec<Option<f64>>,
    /// How far the song has got since the first mark.
    furthest: f64,
    /// Since when the song has been behind the last mark.
    behind: Option<f64>,
}

impl Tap {
    pub fn new(title: &str, artist: &str, duration: f64, lines: &[String]) -> Option<Tap> {
        let lines: Vec<String> = lines.iter().filter(|l| !l.trim().is_empty()).cloned().collect();
        (!lines.is_empty()).then(|| Tap {
            title: title.into(),
            artist: artist.into(),
            stage: Stage::Ready,
            duration,
            lines,
            marks: vec![],
            furthest: 0.0,
            behind: None,
        })
    }

    /// The song has been told to start from the beginning.
    pub fn begin(&mut self) {
        self.stage = Stage::Running;
        self.marks.clear();
        self.furthest = 0.0;
        self.behind = None;
    }

    pub fn total(&self) -> usize {
        self.lines.len()
    }

    pub fn done(&self) -> usize {
        self.marks.len()
    }

    /// Lines that got a time.
    pub fn timed(&self) -> usize {
        self.marks.iter().flatten().count()
    }

    /// A line counted from the next one: 0 is next, 1 the one after, -1 the last one.
    pub fn line(&self, from_next: isize) -> Option<&str> {
        self.lines.get(self.marks.len().checked_add_signed(from_next)?).map(|l| l.as_str())
    }

    pub fn last_was_skipped(&self) -> bool {
        matches!(self.marks.last(), Some(None))
    }

    fn last(&self) -> Option<f64> {
        self.marks.iter().rev().flatten().next().copied()
    }

    /// The next line starts now.
    pub fn mark(&mut self, pos: f64) {
        if self.stage != Stage::Running {
            return;
        }
        if self.last().is_some_and(|l| pos < l - BACK) {
            self.drop_after(pos);
        }
        let earliest = self.last().map_or(0.0, |l| l + 0.05);
        self.marks.push(Some((pos - REACTION).max(earliest)));
        self.furthest = self.furthest.max(pos);
        self.finish();
    }

    /// The next line is not sung in this recording.
    pub fn skip(&mut self) {
        if self.stage == Stage::Running {
            self.marks.push(None);
            self.finish();
        }
    }

    fn finish(&mut self) {
        if self.marks.len() == self.lines.len() {
            self.stage = if self.timed() > 0 { Stage::Done } else { Stage::Ready };
        }
    }

    /// Takes the last step back. Returns where the song should jump to, so the line
    /// can be heard again.
    pub fn undo(&mut self) -> Option<f64> {
        if self.stage != Stage::Running {
            return None;
        }
        self.behind = None;
        self.marks.pop()?.map(|t| (t - 3.0).max(0.0))
    }

    fn drop_after(&mut self, pos: f64) {
        while self.last().is_some_and(|l| l > pos) {
            self.marks.pop();
        }
        self.behind = None;
        self.furthest = pos;
    }

    /// Call regularly with the position in the song. `same` is false once another
    /// song plays. Returns true if something changed.
    pub fn follow(&mut self, pos: f64, now: f64, same: bool) -> bool {
        if self.stage != Stage::Running {
            return false;
        }
        let Some(last) = self.last() else {
            // Nothing timed yet: starting the song again changes nothing.
            if !same {
                self.stage = Stage::Ready;
            }
            return !same;
        };
        // On repeat the same song simply starts again; that is an end too.
        let looped = self.duration > 0.0 && self.furthest > self.duration - 5.0 && pos < 5.0;
        if !same || looped {
            self.stage = Stage::Over;
            return true;
        }
        if pos < last - BACK {
            // The user went back in the song: lines after this point are done again.
            // Wait a moment first, in case Spotify only misreported.
            if now - *self.behind.get_or_insert(now) > 0.5 {
                self.drop_after(pos);
                return true;
            }
            return false;
        }
        self.behind = None;
        self.furthest = self.furthest.max(pos);
        false
    }

    /// The finished lyrics file.
    pub fn lrc(&self) -> String {
        let clean = |s: &str| s.replace(['[', ']', '\r', '\n'], " ").trim().to_string();
        let mut o = format!("[ti:{}]\n[ar:{}]\n{MADE_HERE}\n", clean(&self.title), clean(&self.artist));
        for (l, m) in self.lines.iter().zip(&self.marks) {
            if let Some(t) = m {
                let c = (t * 100.0).round() as u64;
                o += &format!("[{:02}:{:02}.{:02}]{}\n", c / 6000, c / 100 % 60, c % 100, l.trim());
            }
        }
        o
    }
}

/// Marks files that this program made and may therefore replace.
const MADE_HERE: &str = "[by:LyricWall]";

/// Saves the lyrics in the user's folder. A file they made themselves is kept as
/// a .bak file next to it.
pub fn save(dir: &std::path::Path, tap: &Tap) -> std::io::Result<std::path::PathBuf> {
    std::fs::create_dir_all(dir)?;
    let to = dir.join(crate::find::file_name(&tap.title, &tap.artist));
    if std::fs::read_to_string(&to).map_or(to.exists(), |t| !t.contains(MADE_HERE)) {
        std::fs::rename(&to, to.with_extension("lrc.bak"))?;
    }
    std::fs::write(&to, tap.lrc())?;
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{find, lyrics};

    fn tap(n: usize) -> Tap {
        let lines: Vec<String> = (0..n).map(|i| format!("Line number {i}")).collect();
        let mut t = Tap::new("Paper Boats", "Someone", 60.0, &lines).unwrap();
        t.begin();
        t
    }

    #[test]
    fn taps_become_line_times() {
        let mut t = tap(4);
        t.mark(5.08);
        t.skip();
        t.mark(9.58);
        assert_eq!((t.done(), t.timed(), t.line(0), t.line(-1)), (3, 2, Some("Line number 3"), Some("Line number 2")));
        assert_eq!((t.line(1), t.line(-9)), (None, None));
        t.mark(20.08);
        assert_eq!(t.stage, Stage::Done);
        let s = lyrics::parse_lrc(&t.lrc(), 60.0).unwrap();
        let got: Vec<(String, f64)> = s.lines.iter().map(|l| (l.text(), l.words[0].start)).collect();
        assert_eq!(got, [("Line number 0".into(), 5.0), ("Line number 2".into(), 9.5), ("Line number 3".into(), 20.0)]);
        // Nothing happens after the end.
        t.mark(30.0);
        t.skip();
        assert_eq!((t.done(), t.undo()), (4, None));
    }

    #[test]
    fn going_back_redoes_lines() {
        let mut t = tap(6);
        for p in [5.0, 10.0, 15.0] {
            t.mark(p);
        }
        // One bad reading is ignored.
        assert!(!t.follow(3.0, 100.0, true));
        assert!(!t.follow(15.5, 100.1, true));
        assert!(!t.follow(3.0, 200.0, true));
        assert_eq!(t.done(), 3);
        // Staying there is not.
        assert!(t.follow(9.0, 200.6, true));
        assert_eq!((t.done(), t.line(0)), (1, Some("Line number 1")));
        t.mark(10.5);
        // The undo key: takes one line away and says where to listen from.
        let to = t.undo().unwrap();
        assert!((to - 7.42).abs() < 0.01, "{to}");
        t.skip();
        assert_eq!((t.undo(), t.done()), (None, 1));
        // Pressing right after going back must not leave times out of order.
        t.mark(12.0);
        t.mark(16.0);
        t.mark(11.0);
        assert_eq!((t.done(), t.timed()), (2, 2));
    }

    #[test]
    fn work_is_never_lost_when_the_song_ends() {
        for (pos, same) in [(1.0, false), (0.5, true)] {
            let mut t = tap(4);
            t.mark(5.0);
            t.mark(30.0);
            assert!(!t.follow(58.0, 1.0, true));
            assert!(t.follow(pos, 1.1, same));
            assert_eq!((t.stage, t.timed()), (Stage::Over, 2));
            assert!(!t.follow(3.0, 9.0, same));
            assert_eq!(lyrics::parse_lrc(&t.lrc(), 60.0).unwrap().lines.len(), 2);
        }
        // Starting near the end of the song is not the end of it.
        let mut t = tap(3);
        assert!(!t.follow(59.0, 1.0, true));
        assert!(!t.follow(0.2, 1.1, true));
        assert_eq!(t.stage, Stage::Running);
        // Another song before the first tap: back to the start screen.
        assert!(t.follow(1.0, 2.0, false));
        assert_eq!(t.stage, Stage::Ready);
    }

    #[test]
    fn times_always_go_up() {
        let mut t = tap(5);
        for p in [0.01, 0.02, 0.02, 5.0, 4.9] {
            t.mark(p);
        }
        let s = lyrics::parse_lrc(&t.lrc(), 60.0).unwrap();
        assert_eq!(s.lines.len(), 5);
        assert!(s.lines.windows(2).all(|w| w[0].words[0].start < w[1].words[0].start));
    }

    #[test]
    fn saved_files_are_found_again() {
        let dir = std::env::temp_dir().join(format!("lyricwall-tap-{}", std::process::id()));
        let long = "very ".repeat(60);
        for (title, artist) in [("Pak I Pak", "DUPER"), ("Пак и пак", "Дупер"), ("What? / \"Who\": <me>*|", "A\\B"), ("???", "..."), (&long, "X"), ("夜空", "星")] {
            let mut t = Tap::new(title, artist, 60.0, &["One [two]".to_string(), "Three".into()]).unwrap();
            t.begin();
            t.mark(5.0);
            t.mark(9.0);
            let p = save(&dir, &t).unwrap();
            assert_eq!(p.parent().unwrap(), dir);
            let s = find::own_file(&dir, title, artist).unwrap_or_else(|| panic!("{title} not found"));
            assert_eq!(lyrics::parse_lrc(&s, 60.0).unwrap().lines.len(), 2, "{s}");
            std::fs::remove_dir_all(&dir).unwrap();
        }
        // A timed file beats a file with only the words, and the user's own file is kept.
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Someone - Paper Boats.txt"), "just words").unwrap();
        std::fs::write(dir.join("Someone - Paper Boats.lrc"), "[00:01.00]by hand").unwrap();
        for at in [7.0, 8.0] {
            let mut t = tap(1);
            t.mark(at);
            save(&dir, &t).unwrap();
        }
        assert!(find::own_file(&dir, "Paper Boats", "Someone").unwrap().contains("[00:07.92]"));
        assert_eq!(std::fs::read_to_string(dir.join("Someone - Paper Boats.lrc.bak")).unwrap(), "[00:01.00]by hand");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
