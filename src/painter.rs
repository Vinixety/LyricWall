//! The drawing loop. Runs on its own thread so Explorer never waits for us.
//! When there is nothing to show it gives everything back and just waits.

use crate::gfx::{Frame, Moment, Renderer, Surface, PATIENCE};
use crate::pause::{blocks, Gate, COOLDOWN};
use crate::learn::{Live, Pace};
use crate::scene::Today;
use crate::sound::Sound;
use crate::state::{now, Screen, Shared};
use crate::styles::{Plan, Show};
use crate::theme::Taste;
use crate::{desktop, listen, log, scene, still, study};
use std::sync::Arc;
use std::time::Duration;
use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::Graphics::Direct3D11::ID3D11ShaderResourceView;
use windows::Win32::Graphics::Dwm::{DwmGetCompositionTimingInfo, DWM_TIMING_INFO};
use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Spotify is gone for this long: hand the desktop back to the normal wallpaper. Between
/// two songs it can also be gone for a moment.
const GONE: f64 = 4.0;
/// How often to look whether Spotify is still open when it no longer tells anything.
const ASK_EVERY: f64 = 5.0;
/// Something changed while the picture was frozen: move for so long, then freeze again.
const STIR: f64 = 3.0;
/// The movement comes to rest within this time.
const SLOW: f64 = 1.5;
/// How long the frozen picture takes to turn into the moving one.
const MELT: f64 = 0.5;
const FADE_IN: f64 = 0.8;
const FADE_OUT: f64 = 0.35;
/// How often to look for maximised apps.
const LOOK_EVERY: f64 = 0.35;
/// Frozen or hidden everywhere for this long: let go of the graphics card.
const RELEASE_AFTER: f64 = 1.5;

/// What a picture was made for: the song, the look, study mode, the cover, and colours,
/// size and movement.
type Made = (u64, Show, bool, u64, Taste);

/// One monitor's wallpaper. It moves, or it is frozen: then `still.rs` shows a plain image.
struct Pane {
    screen: Screen,
    gate: Gate,
    /// The app that fills the screen, or did last.
    by: Option<String>,
    want: bool,
    live: bool,
    /// Since when the picture stands still.
    frozen: Option<f64>,
    /// The frozen picture lies over the moving one for a moment.
    melt: Option<(ID3D11ShaderResourceView, f64)>,
    made: Option<Made>,
    /// 0 = hidden, 1 = fully shown
    level: f64,
    sent: i32,
    surface: Option<Surface>,
    /// Which styles play when, and what it was made for.
    plan: Option<((u64, Show), Plan)>,
}

impl Pane {
    /// `before` = what was in its place; its picture goes on until there is a new one.
    fn new(screen: Screen, before: Option<&Pane>) -> Pane {
        let old = before.filter(|b| b.level > 0.0).and_then(|b| still::get(b.screen.hwnd));
        let (frozen, level) = (old.is_some().then(now), if old.is_some() { 1.0 } else { 0.0 });
        still::set(screen.hwnd, old);
        Pane { screen, gate: Gate::default(), by: None, want: false, live: false, frozen, melt: None, made: None, level, sent: -1, surface: None, plan: None }
    }

    fn freeze(&mut self, s: Option<still::Still>) {
        self.frozen = Some(now());
        still::set(self.screen.hwnd, s.map(Arc::new));
    }

    fn unfreeze(&mut self) {
        self.frozen = None;
        still::set(self.screen.hwnd, None);
    }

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

/// `before` = there was a picture until just now, so there should be one again, also while
/// no music plays.
pub fn run(shared: Arc<Shared>, live: Arc<Live>, mut before: bool, adopted: impl Fn(u64)) {
    // Needed for opening study mode's pictures.
    unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
    }
    let mut panes: Vec<Pane> = Vec::new();
    let mut screens_id = 0;
    let mut gpu: Option<Renderer> = None;
    let (mut art_id, mut taste) = (0, Taste::default());
    let mut last = now();
    let mut busy = f64::MIN; // last time music was playing
    let lookout = desktop::Lookout::default();
    // When the open windows were asked for, and whether an answer has come since the music began.
    let (mut looked, mut known) = (f64::MIN, false);
    let mut late = Late::default();
    // When Spotify was last there, when we last looked for it, and whether it was open.
    let (mut here, mut searched, mut open) = (f64::MIN, f64::MIN, false);
    // There is something to see since Spotify was opened.
    let mut begun = false;
    let (mut stir, mut drawn_at) = (f64::MIN, f64::MIN);
    // Runs like a clock, but comes to rest before the picture is frozen.
    let mut flow = now();
    let mut reason: Option<String> = None;
    let mut ears = Ears::default();
    let mut desk = Desk::default();
    let mut pace = Pace::default();
    // The time and the day, and when Windows was asked for them.
    let (mut today, mut told) = (Today::default(), f64::MIN);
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
            let old = std::mem::take(&mut panes);
            panes = s.screens.iter().enumerate().map(|(i, s)| Pane::new(*s, old.get(i))).collect();
            for p in old.iter().filter(|p| s.screens.iter().all(|n| n.hwnd != p.screen.hwnd)) {
                still::set(p.screen.hwnd, None);
            }
            (looked, known) = (f64::MIN, false);
            drop(s);
            adopted(screens_id); // the old windows may be destroyed now
            continue;
        }
        if s.present && s.clock.playing() {
            busy = begin;
        }
        if s.present {
            here = begin;
        }
        // Between two songs Spotify can be gone for a moment.
        let left = busy + if s.present { COOLDOWN } else { GONE } - begin;
        let (present, locked) = (s.present, s.locked);
        let music = !locked && left > 0.0;
        let (cur_art, prefs, seed) = (s.art_id, s.prefs, s.seed);
        let (palette, song, song_id) = (s.palette, s.song.clone(), s.song_id);
        let at = s.clock.position(begin);
        let through = if s.duration > 1.0 { (at / s.duration).clamp(0.0, 1.0) } else { 0.0 };
        let playing = s.clock.playing();
        let cover = s.cover.clone();
        drop(s);

        // Once there is a picture, it stays for as long as Spotify is open.
        let mut there = begin - here < GONE;
        if !there && begun {
            if begin - searched > ASK_EVERY {
                (searched, open) = (begin, listen::spotify().is_some());
            }
            there = open;
        }
        begun = (begun || (before && present)) && there;
        before &= !begun;

        let key: Made = (song_id, prefs.show, prefs.study && !no_desk, cur_art, prefs.taste);
        let stale = begun && !locked && panes.iter().any(|p| p.made != Some(key));
        let looking = music || stale;
        if looking && begin - looked > LOOK_EVERY {
            looked = begin;
            lookout.ask();
        }
        known &= looking;
        if let Some(apps) = lookout.answer().filter(|_| looking) {
            for p in &mut panes {
                if !known {
                    p.gate = Gate::default();
                }
                let hit = apps.iter().filter(|_| prefs.pause).find(|a| blocks(&a.rect, a.maximised, &p.screen.full, &p.screen.work));
                p.gate.update(hit.is_some(), begin);
                if hit.is_none() && p.frozen.is_some() {
                    still::again(p.screen.hwnd); // just uncovered
                }
                p.by = hit.map(|a| a.exe.clone()).or(p.by.take());
            }
            known = true;
            let why = panes.iter().filter(|p| p.gate.blocked()).find_map(|p| p.by.clone());
            if why != reason {
                log(&match &why {
                    Some(w) => format!("paused by {w}"),
                    None => "nothing in the way".into(),
                });
                reason = why.clone();
                shared.edit(|s| s.paused_by = why);
            }
        }
        if known && stale && begin > stir && panes.iter().any(|p| !p.gate.blocked() && p.made != Some(key)) {
            stir = begin + STIR;
        }

        let mut active = false;
        for p in &mut panes {
            p.live = known && !locked && !p.gate.blocked() && (music || (begun && begin < stir));
            begun |= p.live;
            active |= p.live;
        }
        let mut moving = false;
        for p in &mut panes {
            p.want = begun;
            if p.live || p.frozen.is_some() || p.surface.is_some() || !p.want {
                p.level = (p.level + if p.want { dt / FADE_IN } else { -dt / FADE_OUT }).clamp(0.0, 1.0);
                moving |= p.level != p.want as u32 as f64;
            }
            if p.level <= 0.0 && !p.want {
                p.apply(1.0);
                p.unfreeze();
                (p.surface, p.melt, p.made, p.live) = (None, None, None, false);
            }
        }
        let visible = !locked && panes.iter().any(|p| p.level > 0.0 && !(known && p.gate.blocked()));
        let s = shared.lock();
        let same = (s.active, s.visible) == (active, visible);
        drop(s);
        if !same {
            shared.edit(|s| (s.active, s.visible) = (active, visible));
        }
        // The frozen picture is painted before the moving one goes, or there would be a flash.
        for p in panes.iter_mut().filter(|p| !p.live && p.surface.is_some()) {
            if p.frozen.is_some_and(|t| begin - t > 0.3 || still::shown(p.screen.hwnd)) {
                (p.surface, p.melt) = (None, None);
                gpu.iter().for_each(|r| r.flush());
            }
        }
        // A pane that stops gets one last picture, and so does one that has none yet.
        if !panes.iter().any(|p| p.live || p.surface.is_some() || (p.want && known && p.frozen.is_none())) {
            panes.iter_mut().filter(|p| p.frozen.is_some()).for_each(|p| p.apply(1.0));
            late.before = None;
            if moving {
                std::thread::sleep(Duration::from_millis(12));
                continue;
            }
            if gpu.is_some() && begin - drawn_at > RELEASE_AFTER {
                gpu = None;
                log("idle: graphics released");
                // Tell Windows it can have the leftover memory pages as well.
                unsafe {
                    let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
                }
            }
            if panes.iter().all(|p| p.frozen.is_none()) {
                (study_on, dip) = (prefs.study && !no_desk, 1.0);
            }
            shared.wait(if looking && !known { 10 } else if music || gpu.is_some() { 400 } else { 1000 });
            continue;
        }
        drawn_at = begin;
        late.step(begin);
        let ease = scene::smooth(0.0, SLOW as f32, left.max(stir - begin) as f32) as f64;
        flow += dt * ease * prefs.taste.pace();

        if gpu.is_none() {
            (art_id, taste) = (cur_art, prefs.taste);
            match Renderer::new(taste.colours(&palette, seed)) {
                Ok(r) => gpu = Some(r),
                Err(e) => {
                    log(&format!("graphics: {e}; retrying"));
                    shared.wait(1500);
                    continue;
                }
            }
        }
        let r = gpu.as_mut().unwrap();
        if (cur_art, prefs.taste) != (art_id, taste) {
            // The colours only fade when they really change, not with every step of a slider.
            let colours = prefs.taste.colours(&palette, seed);
            if colours != r.palette() {
                r.set_palette(colours, begin);
            }
            (art_id, taste) = (cur_art, prefs.taste);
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
        if let Some((track, img)) = cover.as_ref().filter(|_| prefs.study) {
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
        if begin - told > 0.5 {
            told = begin;
            (today.time, today.date) = desktop::today();
        }
        let sound = ears.step(begin, dt * ease, playing, prefs.hear);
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
            if !p.live && (p.frozen.is_some() || (p.surface.is_none() && !p.want)) {
                p.apply(1.0);
                continue;
            }
            r.patience = Duration::from_millis(PATIENCE);
            if p.surface.is_none() {
                // The first picture has to be complete.
                r.patience = Duration::from_millis(400);
                match r.window_surface(HWND(p.screen.hwnd as *mut _), p.screen.size.0, p.screen.size.1) {
                    Ok(s) => {
                        p.surface = Some(s);
                        p.melt = still::get(p.screen.hwnd).and_then(|s| r.thaw(&s).ok()).map(|v| (v, 0.0));
                    }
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
                    clock: flow,
                    now: begin,
                    through: desk.arm as f32,
                    spin: [desk.angle as f32, (desk.speed * dt) as f32],
                    cover: desk.pile.now(begin),
                    adlibs: prefs.taste.adlibs,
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
                // A picture that stands still must not show the time.
                today.alpha = if p.live { ease as f32 } else { 0.0 };
                let cover = cover.as_ref().map(|c| (cur_art, &*c.1));
                r.draw(s, &Frame { plan, pos, clock: flow, now: begin, sound, taste, today: &today, cover });
            }
            p.melt = p.melt.take().filter(|m| p.live && m.1 < 1.0);
            if let Some((v, e)) = &mut p.melt {
                r.lay_over(s, v, 1.0 - scene::smooth(0.0, 1.0, *e as f32));
                *e += dt / MELT;
            }
            let mut last = None;
            if !p.live {
                match r.capture(s) {
                    Ok(l) => last = Some(l),
                    // The window keeps what it showed last, only it cannot be painted again.
                    Err(e) if r.fine() => log(&format!("frozen picture: {e}")),
                    Err(e) => {
                        ok = Err(e);
                        break;
                    }
                }
            }
            drawn = now();
            // Pace on one monitor only, or several monitors would add up.
            ok = r.present(s, first as u32);
            first = false;
            if ok.is_err() {
                break;
            }
            if !p.live {
                p.freeze(last);
            } else if p.frozen.is_some() {
                p.unfreeze();
            }
            // A picture from the middle of a change does not count.
            p.made = (p.live || (study == study_on && dip >= 1.0)).then_some(key);
            p.apply(dip * dip * (3.0 - 2.0 * dip));
        }
        r.end_frame();
        if let Err(e) = ok {
            log(&format!("graphics: {e}; starting over"));
            panes.iter_mut().for_each(|p| (p.surface, p.melt) = (None, None));
            gpu = None;
            shared.wait(1000);
            continue;
        }

        late.before = Some([begin, drawn, now()]);
        rest(begin);
    }
}
