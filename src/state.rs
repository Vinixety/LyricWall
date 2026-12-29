//! What the threads share.

use crate::scene::Palette;
use crate::clock::Clock;
use crate::lyrics::Song;
use crate::styles::Show;
use crate::theme::Taste;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// What the window can change; saved in settings.txt.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Prefs {
    pub show: Show,
    pub offset: f64,
    /// Also show lyrics without times, with guessed timing.
    pub guess: bool,
    /// "Start with Windows" was switched on once. After that it is up to the user.
    pub start_set: bool,
    /// Follow Spotify's sound: the beat, and when words are sung.
    pub hear: bool,
    /// The desk with the record player instead of the moving lyrics.
    pub study: bool,
    /// Look for new versions once a day.
    pub update: bool,
    /// Give learned word times to LRCLIB, for everybody.
    pub share: bool,
    /// Freeze the wallpaper while an app fills the screen.
    pub pause: bool,
    /// Colours, size and movement.
    pub taste: Taste,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { show: Show::All, offset: 0.0, guess: true, start_set: false, hear: true, study: false, update: true, share: true, pause: true, taste: Taste::default() }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lyrics {
    Idle,
    Searching,
    WordSync,
    /// Word by word, worked out by listening to the song earlier.
    Learned,
    LineSync,
    /// Timed for a version of another length.
    OtherVersion,
    Guessed,
    /// Only the words exist and the user does not want guessed timing.
    Untimed,
    Missing,
    Offline,
}

/// A wallpaper window waiting to be drawn into.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Screen {
    pub hwnd: isize,
    /// Where the monitor is, with and without the taskbar.
    pub full: [i32; 4],
    pub work: [i32; 4],
    pub size: (u32, u32),
}

pub struct State {
    /// Counts songs; anything fetched for an older number is discarded.
    pub track: u64,
    pub title: String,
    pub artist: String,
    pub duration: f64,
    pub present: bool,
    pub clock: Clock,
    pub palette: Palette,
    pub art_id: u64,
    /// The cover itself and the song it belongs to, for study mode.
    pub cover: Option<(u64, Arc<crate::art::Image>)>,
    pub song: Arc<Song>,
    /// The lyrics as plain lines, for timing them by hand.
    pub lines: Arc<Vec<String>>,
    /// Goes up when the user's own lyrics folder should be read again.
    pub reload: u64,
    /// Goes up whenever `song` changes.
    pub song_id: u64,
    /// Decides the order of the styles and other choices for this song.
    pub seed: u32,
    pub lyrics: Lyrics,
    pub prefs: Prefs,
    /// The app that is keeping the wallpaper paused, if any.
    pub paused_by: Option<String>,
    /// True while the wallpaper moves on some monitor.
    pub active: bool,
    /// True while somebody can see it, moving or frozen.
    pub visible: bool,
    pub locked: bool,
    pub screens: Vec<Screen>,
    pub screens_id: u64,
    pub quit: bool,
}

pub struct Shared {
    m: Mutex<State>,
    cv: Condvar,
}

impl State {
    /// New colours, and the cover they came from (if there is one) for song `track`.
    pub fn paint(&mut self, p: Palette, art: u64, cover: Option<crate::art::Image>, track: u64) {
        self.palette = p;
        self.art_id = art;
        self.cover = Some((track, Arc::new(cover.unwrap_or_else(|| crate::art::stand_in(&p)))));
    }

    pub fn set_song(&mut self, song: Song) {
        self.song = Arc::new(song);
        self.song_id += 1;
    }
}

impl Shared {
    pub fn new(prefs: Prefs) -> Arc<Self> {
        Arc::new(Shared {
            m: Mutex::new(State {
                track: 0,
                title: String::new(),
                artist: String::new(),
                duration: 0.0,
                present: false,
                clock: Clock::default(),
                palette: crate::art::invented(3),
                art_id: 0,
                cover: None,
                song: Arc::default(),
                lines: Arc::default(),
                reload: 0,
                song_id: 0,
                seed: 0,
                lyrics: Lyrics::Idle,
                prefs,
                paused_by: None,
                visible: false,
                active: false,
                locked: false,
                screens: vec![],
                screens_id: 0,
                quit: false,
            }),
            cv: Condvar::new(),
        })
    }

    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.m.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Changes something and wakes whoever is waiting.
    pub fn edit<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        let r = f(&mut self.lock());
        self.cv.notify_all();
        r
    }

    pub fn wait(&self, ms: u64) {
        let g = self.lock();
        if !g.quit {
            let _ = self.cv.wait_timeout(g, Duration::from_millis(ms));
        }
    }
}

/// Seconds since the program started.
pub fn now() -> f64 {
    static T0: OnceLock<Instant> = OnceLock::new();
    T0.get_or_init(Instant::now).elapsed().as_secs_f64() + 1.0
}
