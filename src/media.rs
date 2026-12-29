//! Reads what Spotify is playing from Windows itself (the same source as the
//! media popup next to the volume slider). No Spotify login, no API key.

use crate::art::{self, Image};
use crate::clock::Report;
use crate::find::{self, Fit};
use crate::state::{now, Lyrics, Shared};
use crate::{learn, log, lyrics, net, styles, unison};
use std::collections::VecDeque;
use std::hash::{Hash, Hasher};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionMediaProperties as Props,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
use windows::Win32::UI::Shell::SHCreateMemStream;

pub fn start(shared: Arc<Shared>) {
    let (tx, rx) = channel();
    let s = shared.clone();
    std::thread::spawn(move || crate::steady("lyrics", || lyrics_thread(s.clone(), &rx)));
    std::thread::spawn(move || {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        crate::steady("media", || loop {
            if let Err(e) = watch(&shared, &tx) {
                log(&format!("media: {e}; retrying"));
            }
            shared.edit(|s| s.present = false);
            std::thread::sleep(Duration::from_secs(3));
        });
    });
}

fn is_spotify(s: &Session) -> bool {
    // "Spotify.exe" for the normal installer, "SpotifyAB.SpotifyMusic_..." from the Store.
    s.SourceAppUserModelId().is_ok_and(|id| id.to_string_lossy().to_lowercase().contains("spotify"))
}

/// Moves the song in Spotify to `to` seconds and plays it.
pub fn seek(shared: &Arc<Shared>, to: f64) {
    let at = shared.lock().clock.position(now());
    std::thread::spawn(move || {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        let go = || -> Result<bool> {
            let all = Manager::RequestAsync()?.join()?.GetSessions()?;
            let Some(s) = all.into_iter().find(is_spotify) else { return Ok(false) };
            let mut ok = s.TryChangePlaybackPositionAsync((to * 1e7) as i64).and_then(|r| r.join()).unwrap_or(false);
            // "Previous" also starts a song over, but near the start it would go to
            // the song before.
            if !ok && to == 0.0 && at > 5.0 {
                ok = s.TrySkipPreviousAsync()?.join()?;
            }
            let _ = s.TryPlayAsync()?.join()?;
            Ok(ok)
        };
        log(&format!("timing: moving the song to {to:.1} s: {:?}", go()));
    });
}

/// The song buttons in LyricWall's window. Only called when the user clicks one.
pub fn press(b: crate::panel::Button) {
    use crate::panel::Button::*;
    std::thread::spawn(move || {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        let go = || -> Result<bool> {
            let all = Manager::RequestAsync()?.join()?.GetSessions()?;
            let Some(s) = all.into_iter().find(is_spotify) else { return Ok(false) };
            match b {
                Back => s.TrySkipPreviousAsync()?,
                Play => s.TryTogglePlayPauseAsync()?,
                Next => s.TrySkipNextAsync()?,
            }
            .join()
        };
        log(&format!("button {b:?}: {:?}", go()));
    });
}

struct Watch {
    session: Session,
    tokens: [i64; 3],
}

impl Watch {
    fn new(session: Session, tx: &Sender<()>) -> Result<Self> {
        let (a, b, c) = (tx.clone(), tx.clone(), tx.clone());
        let tokens = [
            session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                let _ = a.send(());
                Ok(())
            }))?,
            session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                let _ = b.send(());
                Ok(())
            }))?,
            session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                let _ = c.send(());
                Ok(())
            }))?,
        ];
        Ok(Watch { session, tokens })
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.tokens[0]);
        let _ = self.session.RemovePlaybackInfoChanged(self.tokens[1]);
        let _ = self.session.RemoveTimelinePropertiesChanged(self.tokens[2]);
    }
}

fn watch(shared: &Arc<Shared>, lyr: &Sender<Ask>) -> Result<()> {
    let mgr = Manager::RequestAsync()?.join()?;
    let (tx, rx) = channel::<()>();
    let (tx2, rx2) = channel::<()>();
    let _token = mgr.SessionsChanged(&TypedEventHandler::new({
        let tx = tx.clone();
        move |_, _| {
            let _ = tx2.send(());
            let _ = tx.send(());
            Ok(())
        }
    }))?;
    log("media: connected to Windows media controls");
    let mut current: Option<Watch> = None;
    let mut key = (String::new(), String::new(), String::new());
    let mut art_due: VecDeque<Instant> = VecDeque::new();
    let mut art_hash = 0u64;
    let mut art_seq = shared.lock().art_id;
    loop {
        if shared.lock().quit {
            return Ok(());
        }
        let changed = rx2.try_iter().count() > 0;
        if changed || current.is_none() {
            let found = mgr.GetSessions()?.into_iter().find(is_spotify);
            let had = current.is_some();
            current = found.and_then(|s| Watch::new(s, &tx).ok());
            if had != current.is_some() {
                log(if current.is_some() { "media: Spotify found" } else { "media: Spotify gone" });
            }
        }
        if let Some(w) = &current {
            match read(&w.session) {
                Ok((props, rep)) => {
                    let k = (
                        props.Title().unwrap_or_default().to_string_lossy(),
                        props.Artist().unwrap_or_default().to_string_lossy(),
                        props.AlbumTitle().unwrap_or_default().to_string_lossy(),
                    );
                    if k.0.is_empty() {
                        // Between songs Spotify briefly reports nothing.
                    } else if k != key {
                        key = k;
                        log(&format!("song: {} / {} ({:.0} s)", key.0, key.1, rep.duration));
                        let id = shared.edit(|s| {
                            s.track += 1;
                            s.title = key.0.clone();
                            s.artist = key.1.clone();
                            s.duration = rep.duration;
                            s.present = true;
                            s.clock.new_track(rep, now());
                            s.lyrics = Lyrics::Searching;
                            s.seed = styles::seed(&key.0, &key.1);
                            s.set_song(lyrics::with_title(None, &key.0, &key.1, rep.duration));
                            s.lines = Arc::default();
                            s.track
                        });
                        let _ = lyr.send(Ask::Song { id, title: key.0.clone(), artist: key.1.clone() });
                        // The cover often arrives a little after the title does.
                        let t = Instant::now();
                        art_due = [0, 700, 2000, 5000].map(|ms| t + Duration::from_millis(ms)).into();
                    } else {
                        shared.edit(|s| {
                            s.present = true;
                            s.clock.update(rep, now());
                            s.duration = rep.duration;
                        });
                    }
                    if art_due.front().is_some_and(|t| *t <= Instant::now()) {
                        art_due.pop_front();
                        let seed = styles::seed(&key.0, &key.1);
                        match cover_bytes(&props) {
                            Ok(b) => {
                                let mut h = std::collections::hash_map::DefaultHasher::new();
                                (seed, &b).hash(&mut h);
                                if h.finish() != art_hash {
                                    art_hash = h.finish();
                                    art_seq += 1;
                                    let track = shared.lock().track;
                                    load_art(shared.clone(), b, art_seq, track, seed);
                                }
                            }
                            Err(e) if art_due.is_empty() => {
                                log(&format!("cover: {e}"));
                                art_seq += 1;
                                art_hash = 0;
                                shared.edit(|s| s.paint(art::invented(seed), art_seq, None, s.track));
                            }
                            Err(_) => {}
                        }
                    }
                }
                Err(e) => {
                    log(&format!("media: {e}"));
                    current = None;
                }
            }
        }
        if current.is_none() {
            shared.edit(|s| s.present = false);
        }
        let wait = match (art_due.front(), &current) {
            (Some(t), _) => t.saturating_duration_since(Instant::now()).max(Duration::from_millis(20)),
            // Changes are announced; this is only a safety net, so relax when hidden.
            (None, Some(_)) => Duration::from_millis(if shared.lock().active { 1000 } else { 5000 }),
            (None, None) => Duration::from_millis(1500),
        };
        let _ = rx.recv_timeout(wait);
        // Several notifications tend to arrive together; one read covers them all.
        std::thread::sleep(Duration::from_millis(15));
        while rx.try_recv().is_ok() {}
    }
}

fn read(s: &Session) -> Result<(Props, Report)> {
    let props = s.TryGetMediaPropertiesAsync()?.join()?;
    let t = s.GetTimelineProperties()?;
    let playing = s.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing;
    let sec = |d: windows::Foundation::TimeSpan| d.duration as f64 / 1e7;
    let start = sec(t.StartTime()?);
    let ft = unsafe { GetSystemTimePreciseAsFileTime() };
    let wall = ((ft.dwHighDateTime as i64) << 32) | ft.dwLowDateTime as i64;
    let stamp = t.LastUpdatedTime()?.universal_time;
    let age = (wall - stamp) as f64 / 1e7;
    Ok((
        props,
        Report {
            position: (sec(t.Position()?) - start).max(0.0),
            // A blank timestamp shows up as the year 1601.
            reported_at: (-5.0..86400.0).contains(&age).then(|| now() - age),
            stamp,
            playing,
            duration: (sec(t.EndTime()?) - start).max(0.0),
        },
    ))
}

fn cover_bytes(p: &Props) -> Result<Vec<u8>> {
    let s = p.Thumbnail()?.OpenReadAsync()?.join()?;
    let n = s.Size()?.min(20 << 20) as u32;
    let r = DataReader::CreateDataReader(&s.GetInputStreamAt(0)?)?;
    let n = r.LoadAsync(n)?.join()?;
    let mut b = vec![0u8; n as usize];
    r.ReadBytes(&mut b)?;
    Ok(b)
}

fn load_art(shared: Arc<Shared>, bytes: Vec<u8>, seq: u64, track: u64, seed: u32) {
    std::thread::spawn(move || {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        match decode(&bytes) {
            Ok(img) => {
                log(&format!("cover: {}x{}", img.w, img.h));
                let img = art::unframe(img);
                let colours = art::palette(&img, seed);
                shared.edit(|s| {
                    // An older, slower cover must not replace a newer one.
                    if seq > s.art_id {
                        s.paint(colours, seq, Some(img), track);
                    }
                });
            }
            Err(e) => log(&format!("cover: {e}")),
        }
    });
}

pub fn decode(bytes: &[u8]) -> Result<Image> {
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let s = SHCreateMemStream(Some(bytes)).ok_or_else(windows::core::Error::from_thread)?;
        let d = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let c = f.CreateFormatConverter()?;
        c.Initialize(&d.GetFrame(0)?, &GUID_WICPixelFormat32bppRGBA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let (mut w, mut h) = (0, 0);
        c.GetSize(&mut w, &mut h)?;
        if w == 0 || h == 0 || w > 4096 || h > 4096 {
            return Err(windows::Win32::Foundation::E_INVALIDARG.into());
        }
        let mut px = vec![0u8; (w * h * 4) as usize];
        c.CopyPixels(std::ptr::null(), w * 4, &mut px)?;
        Ok(Image { w: w as usize, h: h as usize, px })
    }
}

// ---------------------------------------------------------------- lyrics

/// Test hook: only the lyrics search, for a song named by the caller.
#[cfg(feature = "dev")]
pub fn lyrics_only(shared: &Arc<Shared>, id: u64, title: &str, artist: &str) {
    let (tx, rx) = channel();
    let s = shared.clone();
    let _ = tx.send(Ask::Song { id, title: title.into(), artist: artist.into() });
    std::thread::spawn(move || {
        crate::steady("lyrics", || lyrics_thread(s.clone(), &rx));
        drop(tx);
    });
}

pub enum Ask {
    Song { id: u64, title: String, artist: String },
}

fn lyrics_thread(shared: Arc<Shared>, rx: &Receiver<Ask>) {
    struct Job {
        id: u64,
        title: String,
        artist: String,
        since: Instant,
        /// A file the user put in the lyrics folder.
        own: Option<String>,
        left: VecDeque<find::Query>,
        replies: Vec<String>,
        /// What Unison answered, once it was asked.
        extra: Option<String>,
        tries: u32,
        /// The song length and settings the current choice was made for.
        used: Option<(f64, bool)>,
        reload: u64,
        /// A search has failed: go on with the others later.
        again: bool,
    }
    type Found = (VecDeque<find::Query>, Vec<String>, Option<String>);
    let mut job: Option<Job> = None;
    let mut cache: VecDeque<((String, String), Found)> = VecDeque::new();
    loop {
        #[cfg(feature = "dev")]
        crate::trip("lyrics");
        match rx.recv_timeout(Duration::from_millis(if job.is_some() { 400 } else { 60_000 })) {
            Ok(Ask::Song { id, title, artist }) => {
                let key = (title.clone(), artist.clone());
                let (left, replies, extra) = cache
                    .iter()
                    .find(|c| c.0 == key)
                    .map(|c| c.1.clone())
                    .unwrap_or_else(|| (find::queries(&title, &artist).into(), vec![], None));
                let own = own_file(&title, &artist);
                job = Some(Job { id, title, artist, since: Instant::now(), own, left, replies, extra, tries: 0, used: None, reload: shared.lock().reload, again: false });
                // Skipping through songs quickly should not send a request for each.
                std::thread::sleep(Duration::from_millis(350));
                continue;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let Some(j) = &mut job else { continue };
        let (active, duration, guess, reload) = {
            let s = shared.lock();
            // Spotify may still report the previous song's length for a moment.
            (s.active, s.duration, s.prefs.guess, s.reload)
        };
        if reload != j.reload {
            j.reload = reload;
            j.own = own_file(&j.title, &j.artist);
            j.used = None;
        }
        // Nobody can see the lyrics behind a maximised app, so do not fetch any.
        let ready = active && j.since.elapsed() >= Duration::from_secs([0, 5, 20, 60][j.tries.min(3) as usize]);
        if j.used.is_some_and(|u| (u.0 - duration).abs() < 1.0 && u.1 == guess) && !(j.again && ready) {
            continue;
        }
        let pick = |r: &[String]| find::pick(r, &j.title, &j.artist, duration);
        let words = |s: &lyrics::Song| s.lines.iter().map(|l| l.text()).collect::<Vec<_>>();
        let mut own_words = false;
        let mut found = match &j.own {
            Some(t) => {
                let timed = lyrics::parse_lrc(t, duration);
                own_words = timed.is_none();
                timed.or_else(|| lyrics::untimed(t, duration)).map(|s| (s, Fit::Good))
            }
            None => pick(&j.replies),
        };
        // Learned earlier by listening. The user's own file still decides about the words.
        let known = folder("times").and_then(|d| learn::remembered(&d, &j.title, &j.artist, duration));
        let known = known.filter(|k| j.own.is_none() || found.as_ref().is_some_and(|f| words(&f.0) == words(k)));
        let learned = known.is_some();
        if let Some(k) = known {
            found = Some((k, Fit::Good));
            own_words = false;
        }
        // Keep searching in other ways until something fits this recording.
        j.again = !matches!(found, Some((_, Fit::Good))) && !j.left.is_empty();
        // What there is so far is shown, also when the rest can only be asked for later.
        if j.again && !ready && found.is_none() {
            continue;
        }
        if j.again && ready {
            let mut failed = None;
            while let Some(q) = j.left.front() {
                match net::search(q) {
                    Ok(r) => {
                        j.replies.push(r);
                        j.left.pop_front();
                        found = pick(&j.replies);
                        if matches!(found, Some((_, Fit::Good))) || shared.lock().track != j.id {
                            break;
                        }
                    }
                    Err(e) => {
                        failed = Some(e);
                        break;
                    }
                }
            }
            if let Some(e) = failed {
                log(&format!("lyrics: {e}"));
                j.tries += 1;
                if j.tries > 3 {
                    j.left.clear();
                    j.again = false;
                } else if found.is_none() {
                    let id = j.id;
                    shared.edit(|s| {
                        if s.track == id && s.lyrics == Lyrics::Searching {
                            s.lyrics = Lyrics::Offline
                        }
                    });
                    continue;
                }
            } else {
                j.again = false;
                let key = (j.title.clone(), j.artist.clone());
                cache.retain(|c| c.0 != key);
                cache.push_front((key, (j.left.clone(), j.replies.clone(), j.extra.clone())));
                cache.truncate(30);
            }
        }
        // Unison's are better if they are timed word by word, or if there is nothing else.
        let exact = matches!(&found, Some((s, Fit::Good)) if s.word_synced);
        let better = |answer: &str, found: &Option<(lyrics::Song, Fit)>| {
            unison::parse(answer, &j.title, &j.artist, duration).filter(|s| s.word_synced || !matches!(found, Some((_, Fit::Good))))
        };
        let more = j.own.is_none() && !learned && !exact;
        if let Some(s) = j.extra.as_ref().filter(|_| more).and_then(|e| better(e, &found)) {
            found = Some((s, Fit::Good));
        }
        // The other searches brought nothing new: leave the picture alone.
        let before = j.used.replace((duration, guess)).is_some_and(|u| (u.0 - duration).abs() < 1.0 && u.1 == guess);
        let lines: Arc<Vec<String>> = Arc::new(found.iter().flat_map(|f| &f.0.lines).map(|l| l.text()).collect());
        let hidden = !guess && matches!(found, Some((_, Fit::Guessed)));
        let found = found.filter(|_| !hidden);
        let status = match &found {
            None if hidden => Lyrics::Untimed,
            Some(_) if own_words => Lyrics::Guessed,
            Some((_, Fit::Guessed)) => Lyrics::Guessed,
            Some((_, Fit::Near)) => Lyrics::OtherVersion,
            Some(_) if learned => Lyrics::Learned,
            Some((s, _)) if s.word_synced => Lyrics::WordSync,
            Some(_) => Lyrics::LineSync,
            None if j.tries > 3 => Lyrics::Offline,
            None => Lyrics::Missing,
        };
        let song = lyrics::with_title(found.as_ref().map(|f| &f.0), &j.title, &j.artist, duration);
        let id = j.id;
        let shown = shared.edit(|s| {
            let starts = |s: &lyrics::Song| s.lines.iter().flat_map(|l| &l.words).map(|w| w.start).collect::<Vec<_>>();
            if s.track == id && !(before && s.lyrics == status && s.lines == lines && starts(&s.song) == starts(&song)) {
                s.set_song(song);
                s.lyrics = status;
                s.lines = lines;
            }
            s.track == id
        });
        if shown {
            log(&format!("lyrics: {status:?} after {} searches (song length {duration:.0} s)", j.replies.len()));
        }
        if shown && more && j.extra.is_none() && active && duration > 0.0 {
            // The song already shows what there is; this may bring something better.
            let answer = net::unison(&j.title, &j.artist, duration).unwrap_or_else(|e| {
                log(&format!("lyrics: Unison: {e}"));
                String::new()
            });
            if better(&answer, &found).is_some() {
                j.used = None;
            }
            for c in cache.iter_mut().filter(|c| c.0 .0 == j.title && c.0 .1 == j.artist) {
                c.1 .2 = Some(answer.clone());
            }
            j.extra = Some(answer);
        }
    }
}

fn folder(name: &str) -> Option<std::path::PathBuf> {
    Some(std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("LyricWall").join(name))
}

/// `%LOCALAPPDATA%\LyricWall\lyrics\Artist - Title.lrc` (or .txt) comes before anything else.
fn own_file(title: &str, artist: &str) -> Option<String> {
    let text = find::own_file(&folder("lyrics")?, title, artist)?;
    log("lyrics: using the file from your lyrics folder");
    Some(text)
}
