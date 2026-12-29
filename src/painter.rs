//! The drawing loop. Runs on its own thread so Explorer never waits for us.
//! When there is nothing to show it gives everything back and just waits.

use crate::gfx::{Frame, Renderer, Surface};
use crate::pause::{blocks, Gate};
use crate::state::{now, Screen, Shared};
use crate::styles::{Plan, Show};
use crate::{desktop, log};
use std::sync::Arc;
use std::time::Duration;
use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Music paused for this long: hand the desktop back to the normal wallpaper.
const LINGER: f64 = 8.0;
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
    fn apply(&mut self) {
        let l = self.level;
        let a = (l * l * (3.0 - 2.0 * l) * 255.0).round() as i32;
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

pub fn run(shared: Arc<Shared>, adopted: impl Fn(u64)) {
    let mut panes: Vec<Pane> = Vec::new();
    let mut screens_id = 0;
    let mut gpu: Option<Renderer> = None;
    let mut art_id = 0;
    let mut last = now();
    let mut busy = f64::MIN; // last time music was playing
    let mut looked = f64::MIN;
    let mut hidden_since = f64::MIN;
    let mut reason: Option<String> = None;

    loop {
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
            looked = f64::MIN;
            drop(s);
            adopted(screens_id); // the old windows may be destroyed now
            continue;
        }
        if s.present && s.clock.playing() {
            busy = begin;
        }
        let music = s.present && !s.locked && begin - busy < LINGER;
        let (cur_art, prefs, seed) = (s.art_id, s.prefs, s.seed);
        let (palette, song, song_id) = (s.palette, s.song.clone(), s.song_id);
        let pos = s.clock.position(begin) + prefs.offset;
        drop(s);

        if music && begin - looked > LOOK_EVERY {
            looked = begin;
            let apps = desktop::apps();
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
            p.want = music && !p.gate.blocked();
            p.level = (p.level + if p.want { dt / FADE_IN } else { -dt / FADE_OUT }).clamp(0.0, 1.0);
            if p.level <= 0.0 && !p.want {
                p.apply();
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
            shared.wait(if music { 400 } else { 1000 });
            continue;
        }
        hidden_since = f64::MIN;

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

        let mut ok = Ok(());
        let mut first = true;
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
            let want = (song_id, prefs.show);
            if p.plan.as_ref().is_none_or(|x| x.0 != want) {
                p.plan = Some((want, Plan::for_monitor(&song, seed, prefs.show, i)));
            }
            r.draw(s, &Frame { plan: &p.plan.as_ref().unwrap().1, pos, clock: begin });
            // Pace on one monitor only, or several monitors would add up.
            ok = r.present(s, first as u32);
            first = false;
            if ok.is_err() {
                break;
            }
            p.apply();
        }
        r.end_frame();
        if let Err(e) = ok {
            log(&format!("graphics: {e}; starting over"));
            panes.iter_mut().for_each(|p| p.surface = None);
            gpu = None;
            shared.wait(1000);
            continue;
        }

        // Roughly 60 frames a second is plenty, also on 144 Hz and faster screens.
        let spent = now() - begin;
        if spent < 1.0 / 75.0 {
            std::thread::sleep(Duration::from_secs_f64(1.0 / 75.0 - spent));
        }
    }
}
