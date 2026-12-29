//! The drawing loop. Runs on its own thread so Explorer never waits for us.
//! When there is nothing to show it gives everything back and just waits.

use crate::gfx::{Frame, Renderer, Surface};
use crate::pause::{blocks, Gate};
use crate::gfx::Moment;
use crate::learn::{Live, Pace};
use crate::sound::Sound;
use crate::state::{now, Screen, Shared};
use crate::styles::{Plan, Show};
use crate::{desktop, listen, log, study};
use std::sync::Arc;
use std::time::Duration;
use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::Graphics::Dwm::{DwmGetCompositionTimingInfo, DWM_TIMING_INFO};
use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Music paused for this long: hand the desktop back to the normal wallpaper.
const LINGER: f64 = 8.0;
/// Spotify is gone for this long. Between two songs that can also happen for a moment.
const GONE: f64 = 4.0;
const FADE_IN: f64 = 0.8;
const FADE_OUT: f64 = 0.35;
/// How often to look for maximised apps.
const LOOK_EVERY: f64 = 0.35;
/// Hidden everywhere for this long: let go of the graphics card.
const RELEASE_AFTER: f64 = 1.5;

/// One monitor's wallpaper.
struct Pane {
    screen: Screen,
    gate: Gate,
    want: bool,
    /// 0 = hidden, 1 = fully shown
    level: f64,
    sent: i32,
    surface: Option<Surface>,
    /// Which styles play when, and what it was made for.
    plan: Option<((u64, Show), Plan)>,
}

impl Pane {
    /// `dip` is below 1 for a moment while study mode comes or goes.
    fn apply(&mut self, dip: f64) {
        let l = self.level;
        let mut a = (l * l * (3.0 - 2.0 * l) * dip * 255.0).round() as i32;
        if l > 0.0 {
            a = a.max(1); // still there, only see-through
        }
        if a == self.sent {
            return;
        }
        let h = HWND(self.screen.hwnd as *mut _);
        unsafe {
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), a as u8, LWA_ALPHA);
            if a == 0 || self.sent <= 0 {
                let _ = ShowWindowAsync(h, if a == 0 { SW_HIDE } else { SW_SHOWNA });
            }
        }
        self.sent = a;
    }
}

/// What the instrumentals move to: Spotify's own sound, or gentle waves if it cannot be
/// heard. Changes between the two are gradual.
#[derive(Default)]
struct Ears {
    shown: Sound,
    from: Sound,
    source: u8,
    since: f64,
    travel: f64,
}

impl Ears {
    fn step(&mut self, t: f64, dt: f64, playing: bool, hear: bool) -> Sound {
        let (source, new) = match listen::heard(t).filter(|_| hear) {
            _ if !playing => (0, Sound::default()),
            Some(s) => (1, s),
            None => (2, Sound::calm(t)),
        };
        if source != self.source {
            (self.source, self.since, self.from) = (source, t, self.shown);
        }
        self.shown = self.from.mix(&new, ((t - self.since) / 0.5).clamp(0.0, 1.0) as f32);
        self.travel += self.shown.speed() * dt * if playing { 1.0 } else { 0.25 };
        Sound { travel: self.travel, ..self.shown }
    }
}

/// Study mode: the covers on the desk and the turning record.
#[derive(Default)]
struct Desk {
    pile: study::Pile,
    angle: f64,
    speed: f64,
    /// Where the arm is, as a part of the song.
    arm: f64,
    pages: Option<(u64, study::Pages)>,
}

/// 33 1/3 turns a minute.
const TURN: f64 = 3.49;

/// Waits for the moment to begin the next picture. Roughly 60 a second is plenty, also on
/// 144 Hz and faster screens, but they have to come in step with the screen: every second
/// or third time that it shows a new picture. Otherwise all movement looks uneven.
fn rest(begin: f64) {
    let t = match beat() {
        Some((shown, every)) => {
            let n = (1.0 / every / 85.0).ceil().max(1.0);
            // A little after the screen has changed.
            let from = shown + 0.1 * every;
            from + ((begin + (n - 0.5) * every - from) / every).ceil() * every
        }
        None => begin + 1.0 / 75.0,
    };
    let left = t - now();
    if left > 0.0 {
        std::thread::sleep(Duration::from_secs_f64(left.min(0.05)));
    }
}

/// When the screen last showed a new picture, and how many seconds pass between two.
fn beat() -> Option<(f64, f64)> {
    use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
    let mut i = DWM_TIMING_INFO { cbSize: std::mem::size_of::<DWM_TIMING_INFO>() as u32, ..Default::default() };
    let (mut c, mut f) = (0i64, 0i64);
    unsafe {
        DwmGetCompositionTimingInfo(HWND::default(), &mut i).ok()?;
        QueryPerformanceCounter(&mut c).ok()?;
        QueryPerformanceFrequency(&mut f).ok()?;
    }
    let (ago, every) = (c.wrapping_sub(i.qpcVBlank as i64) as f64 / f as f64, i.qpcRefreshPeriod as f64 / f as f64);
    ((0.002..0.05).contains(&every) && (-0.1..1.0).contains(&ago)).then(|| (now() - ago, every))
}

/// Notes in the log when a picture came late, and what took so long.
#[derive(Default)]
struct Late {
    /// When the picture before was begun, drawn and shown.
    before: Option<[f64; 3]>,
    many: u32,
    worst: (f64, String),
    told: f64,
}

impl Late {
    fn step(&mut self, begin: f64) {
        if let Some([a, b, c]) = self.before.take() {
            let all = begin - a;
            if all > 0.050 {
                self.many += 1;
                if all > self.worst.0 {
                    let ms = |t: f64| (t * 1000.0).round();
                    self.worst = (all, format!("{} ms: drawing {}, showing {}, waiting {}", ms(all), ms(b - a), ms(c - b), ms(begin - c)));
                }
            }
        }
        if self.many > 0 && begin - self.told > 20.0 {
            log(&format!("late pictures: {}, the worst after {}", self.many, self.worst.1));
            *self = Late { told: begin, ..Default::default() };
        }
    }
}

pub fn run(shared: Arc<Shared>, live: Arc<Live>, adopted: impl Fn(u64)) {
    // Needed for opening study mode's pictures.
    unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
    }
    let mut panes: Vec<Pane> = Vec::new();
    let mut screens_id = 0;
    let mut gpu: Option<Renderer> = None;
    let mut art_id = 0;
    let mut last = now();
    let mut busy = f64::MIN; // last time music was playing
    let lookout = desktop::Lookout::default();
    // When the open windows were asked for, and whether an answer has come since the music began.
    let (mut looked, mut known) = (f64::MIN, false);
    let mut late = Late::default();
    let mut hidden_since = f64::MIN;
    let mut reason: Option<String> = None;
    let mut ears = Ears::default();
    let mut desk = Desk::default();
    let mut pace = Pace::default();
    // Study mode as it is shown, how far the change has come, and whether it works here.
    let (mut study_on, mut dip, mut no_desk) = (shared.lock().prefs.study, 1.0f64, false);

    loop {
        #[cfg(feature = "dev")]
        ["painter", "hard"].iter().for_each(|n| crate::trip(n));
        let begin = now();
        let dt = (begin - last).min(0.1);
        last = begin;

        let s = shared.lock();
        if s.quit {
            return;
        }
        if s.screens_id != screens_id {
            screens_id = s.screens_id;
            panes = s
                .screens
                .iter()
                .map(|s| Pane { screen: *s, gate: Gate::default(), want: false, level: 0.0, sent: -1, surface: None, plan: None })
                .collect();
            (looked, known) = (f64::MIN, false);
            drop(s);
            adopted(screens_id); // the old windows may be destroyed now
            continue;
        }
        if s.present && s.clock.playing() {
            busy = begin;
        }
        let music = !s.locked && begin - busy < if s.present { LINGER } else { GONE };
        let (cur_art, prefs, seed) = (s.art_id, s.prefs, s.seed);
        let (palette, song, song_id) = (s.palette, s.song.clone(), s.song_id);
        let at = s.clock.position(begin);
        let through = if s.duration > 1.0 { (at / s.duration).clamp(0.0, 1.0) } else { 0.0 };
        let playing = s.clock.playing();
        let cover = s.cover.clone().filter(|_| prefs.study);
        drop(s);

        if music && begin - looked > LOOK_EVERY {
            looked = begin;
            lookout.ask();
        }
        known &= music;
        if let Some(apps) = lookout.answer().filter(|_| music) {
            known = true;
            let mut why = None;
            for p in &mut panes {
                let hit = apps.iter().find(|a| blocks(&a.rect, a.maximised, &p.screen.full, &p.screen.work));
                p.gate.update(hit.is_some(), begin);
                why = why.or(hit.map(|a| a.exe.clone()));
            }
            if why != reason {
                log(&match &why {
                    Some(w) => format!("paused by {w}"),
                    None => "nothing in the way".into(),
                });
                reason = why.clone();
                shared.edit(|s| s.paused_by = why);
            }
        }

        let mut active = false;
        for p in &mut panes {
            p.want = known && !p.gate.blocked();
            p.level = (p.level + if p.want { dt / FADE_IN } else { -dt / FADE_OUT }).clamp(0.0, 1.0);
            if p.level <= 0.0 && !p.want {
                p.apply(1.0);
                p.surface = None;
            } else {
                active = true;
            }
        }
        if shared.lock().active != active {
            shared.edit(|s| s.active = active);
        }
        if !active {
            if gpu.is_some() {
                if hidden_since == f64::MIN {
                    hidden_since = begin;
                } else if begin - hidden_since > RELEASE_AFTER {
                    gpu = None;
                    log("idle: graphics released");
                    // Tell Windows it can have the leftover memory pages as well.
                    unsafe {
                        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
                    }
                }
            }
            (study_on, dip) = (prefs.study && !no_desk, 1.0);
            late.before = None;
            shared.wait(if music && !known { 10 } else if music { 400 } else { 1000 });
            continue;
        }
        hidden_since = f64::MIN;
        late.step(begin);

        if gpu.is_none() {
            art_id = cur_art;
            match Renderer::new(palette) {
                Ok(r) => gpu = Some(r),
                Err(e) => {
                    log(&format!("graphics: {e}; retrying"));
                    shared.wait(1500);
                    continue;
                }
            }
        }
        let r = gpu.as_mut().unwrap();
        if cur_art != art_id {
            art_id = cur_art;
            r.set_palette(palette, begin);
        }

        // Fade out, change over, fade in.
        let study = prefs.study && !no_desk;
        dip = (dip + if study == study_on { dt / 0.6 } else { -dt / 0.25 }).clamp(0.0, 1.0);
        if study != study_on && dip <= 0.0 {
            study_on = study;
            if !study {
                r.leave_desk();
                desk = Desk::default();
            }
        }
        if let Some((track, img)) = &cover {
            desk.pile.show(*track, cur_art, img, begin);
        }
        if study_on {
            desk.speed += ((if playing { TURN } else { 0.0 }) - desk.speed) * (1.0 - (-dt * 2.2).exp());
            desk.angle = (desk.angle + desk.speed * dt) % std::f64::consts::TAU;
            desk.arm += (through - desk.arm) * (1.0 - (-dt * 2.5).exp());
            if desk.pages.as_ref().is_none_or(|p| p.0 != song_id) {
                desk.pages = Some((song_id, study::Pages::new(&song)));
            }
            for (n, art, img) in &desk.pile.covers {
                if !r.holds(*n, *art) {
                    if let Err(e) = r.add_cover(*n, *art, img) {
                        log(&format!("cover: {e}"));
                    }
                }
            }
        }
        let sound = ears.step(begin, dt, playing, prefs.hear);
        // The words wait for the singer.
        let pos = pace.step(&live, song_id, at, prefs.offset, dt);
        if let Some(p) = desk.pages.as_mut().filter(|p| study_on && p.0 == song_id) {
            p.1.follow(&pace.timing);
        }
        #[cfg(feature = "dev")]
        if let Ok(p) = std::env::var("LYRICWALL_TEST_TRACE") {
            use std::io::Write;
            let _ = std::fs::OpenOptions::new().append(true).create(true).open(p).and_then(|mut f| writeln!(f, "{song_id} {at:.3} {pos:.3} {}", pace.timing.count()));
        }
        let mut ok = Ok(());
        let mut first = true;
        let mut drawn = begin;
        for (i, p) in panes.iter_mut().enumerate() {
            if p.level <= 0.0 && !p.want {
                continue;
            }
            if p.surface.is_none() {
                match r.window_surface(HWND(p.screen.hwnd as *mut _), p.screen.size.0, p.screen.size.1) {
                    Ok(s) => p.surface = Some(s),
                    Err(e) => {
                        ok = Err(e);
                        break;
                    }
                }
            }
            let s = p.surface.as_ref().unwrap();
            if study_on {
                let moment = Moment {
                    pages: &desk.pages.as_ref().unwrap().1,
                    pos,
                    clock: begin,
                    through: desk.arm as f32,
                    spin: [desk.angle as f32, (desk.speed * dt) as f32],
                    cover: desk.pile.now(begin),
                };
                if let Err(e) = r.draw_study(s, &moment) {
                    log(&format!("study mode: {e}"));
                    // Either the graphics card is gone, or this will never work.
                    no_desk = r.fine();
                }
            } else {
                let want = (song_id, prefs.show);
                if p.plan.as_ref().is_none_or(|x| x.0 != want) {
                    p.plan = Some((want, Plan::for_monitor(&song, seed, prefs.show, i)));
                }
                let plan = &mut p.plan.as_mut().unwrap().1;
                plan.follow(&pace.timing, pos);
                r.draw(s, &Frame { plan, pos, clock: begin, sound });
            }
            drawn = now();
            // Pace on one monitor only, or several monitors would add up.
            ok = r.present(s, first as u32);
            first = false;
            if ok.is_err() {
                break;
            }
            p.apply(dip * dip * (3.0 - 2.0 * dip));
        }
        r.end_frame();
        if let Err(e) = ok {
            log(&format!("graphics: {e}; starting over"));
            panes.iter_mut().for_each(|p| p.surface = None);
            gpu = None;
            shared.wait(1000);
            continue;
        }

        late.before = Some([begin, drawn, now()]);
        rest(begin);
    }
}
