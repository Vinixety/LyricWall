//! The small window for timing a song by hand. It only listens to keys while it is
//! in front, so typing in other apps is never touched.

use crate::state::{now, Shared};
use crate::tap::{self, Stage, Tap};
use crate::log;
use crate::scene::{mix4, Rgba};
use crate::theme::{bytes, Skin};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Size of the inside of the window at 100% scaling.
const SIZE: (i32, i32) = (680, 440);
const TICK: usize = 1;
const CLOSE: usize = 2;

/// The colours that were chosen for everything, as 0xBBGGRR.
#[derive(Clone, Copy)]
struct Paint {
    ink: u32,
    soft: u32,
    faint: u32,
    back: u32,
    glow: u32,
    empty: u32,
    trouble: u32,
}

impl Paint {
    fn new(s: &Skin) -> Paint {
        let hex = |c: Rgba| {
            let [r, g, b] = bytes(c).map(|v| v as u32);
            b << 16 | g << 8 | r
        };
        let mix = |k: f32| hex(mix4(s.ink, s.ground, k));
        Paint { ink: hex(s.ink), soft: mix(0.30), faint: mix(0.48), back: hex(s.ground), glow: hex(s.bright), empty: mix(0.84), trouble: if s.night > 0.5 { 0x9090ff } else { 0x1818b0 } }
    }
}

struct Win {
    hwnd: HWND,
    shared: Arc<Shared>,
    track: u64,
    tap: Tap,
    dir: PathBuf,
    /// Moves the song to a position and plays it.
    seek: Box<dyn Fn(f64)>,
    /// What was last drawn that changes by itself.
    shown: (i64, bool),
    saved: bool,
    problem: Option<String>,
    paint: Paint,
}

thread_local!(static WIN: RefCell<Option<Win>> = const { RefCell::new(None) });

fn with<R>(f: impl FnOnce(&mut Win) -> R) -> Option<R> {
    WIN.with(|w| w.try_borrow_mut().ok().and_then(|mut w| w.as_mut().map(f)))
}

/// Opens the window for the current song, or brings it to the front.
pub fn open(shared: &Arc<Shared>, dir: PathBuf, seek: Box<dyn Fn(f64)>) {
    unsafe {
        if let Some(h) = with(|w| w.hwnd) {
            let _ = SetForegroundWindow(h);
            return;
        }
        let (tap, track, skin) = {
            let s = shared.lock();
            (Tap::new(&s.title, &s.artist, s.duration, &s.lines), s.track, s.prefs.taste.skin(&s.palette, s.seed))
        };
        let Some(tap) = tap else { return };
        let inst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        // Registering twice is harmless.
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: inst,
            lpszClassName: w!("LyricWallTap"),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hIcon: LoadIconW(Some(inst), PCWSTR(1 as *const u16)).unwrap_or_default(),
            ..Default::default()
        });
        let (style, ex) = (WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX, WS_EX_TOPMOST);
        let Ok(h) = CreateWindowExW(ex, w!("LyricWallTap"), w!("Time this song"), style, CW_USEDEFAULT, 0, 100, 100, None, None, Some(inst), None) else {
            return;
        };
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &((skin.night > 0.5) as i32) as *const i32 as *const _, 4);
        // Centre it on the monitor it landed on, at that monitor's scaling.
        let dpi = GetDpiForWindow(h).max(96);
        let mut r = RECT { left: 0, top: 0, right: SIZE.0 * dpi as i32 / 96, bottom: SIZE.1 * dpi as i32 / 96 };
        let _ = AdjustWindowRectExForDpi(&mut r, style, false, ex, dpi);
        let (ww, wh) = (r.right - r.left, r.bottom - r.top);
        let mut m = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY), &mut m);
        let a = m.rcWork;
        let _ = SetWindowPos(h, None, (a.left + a.right - ww) / 2, (a.top + a.bottom - wh) / 2, ww, wh, SWP_NOZORDER);
        log("timing: window opened");
        WIN.with(|w| {
            *w.borrow_mut() = Some(Win { hwnd: h, shared: shared.clone(), track, tap, dir, seek, shown: (-1, false), saved: false, problem: None, paint: Paint::new(&skin) })
        });
        let _ = ShowWindow(h, SW_SHOW);
        let _ = SetForegroundWindow(h);
        SetTimer(Some(h), TICK, 60, None);
    }
}

impl Win {
    /// Position in the song the way the wallpaper counts it, and whether it is
    /// still the same song.
    fn time(&self) -> (f64, bool) {
        let s = self.shared.lock();
        (s.clock.position(now()) + s.prefs.offset, s.track == self.track)
    }

    fn finish(&mut self) {
        if self.tap.timed() == 0 || self.saved {
            return;
        }
        match tap::save(&self.dir, &self.tap) {
            Ok(_) => {
                log(&format!("timing: saved {} lines", self.tap.timed()));
                self.saved = true;
                self.problem = None;
                // These times count now, so the song is learned anew from them.
                crate::learn::forget(&self.dir.with_file_name("times"), &self.tap.title, &self.tap.artist);
                self.shared.edit(|s| s.reload += 1);
                unsafe {
                    SetTimer(Some(self.hwnd), CLOSE, 3500, None);
                }
            }
            Err(e) => {
                log(&format!("timing: {e}"));
                self.problem = Some(format!("Could not save the file ({e}). Press Enter to try again."));
            }
        }
    }

    fn key(&mut self, k: VIRTUAL_KEY) {
        let (pos, same) = self.time();
        // Count from the moment the key went down, even if the computer was busy.
        let late = unsafe { GetTickCount().wrapping_sub(GetMessageTime() as u32) };
        let pos = if late < 1000 { pos - late as f64 / 1000.0 } else { pos };
        if self.saved {
            if matches!(k, VK_SPACE | VK_RETURN) {
                unsafe {
                    let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
            return;
        }
        match (self.tap.stage, k) {
            (Stage::Ready, VK_SPACE) if same => {
                self.tap.begin();
                (self.seek)(0.0);
            }
            (Stage::Running, VK_SPACE) if same => self.tap.mark(pos),
            (Stage::Running, VK_RIGHT) => self.tap.skip(),
            (Stage::Running, VK_BACK) if same => {
                if let Some(t) = self.tap.undo() {
                    // The song itself does not know about the timing setting.
                    let offset = self.shared.lock().prefs.offset;
                    (self.seek)((t - offset).max(0.0));
                }
            }
            (Stage::Running | Stage::Over | Stage::Done, VK_RETURN) => self.finish(),
            _ => return,
        }
        if self.tap.stage == Stage::Done {
            self.finish();
        }
    }

    unsafe fn paint(&self, dc: HDC, area: &RECT) {
        let dpi = GetDpiForWindow(self.hwnd).max(96) as i32;
        let px = |v: i32| v * dpi / 96;
        let Paint { ink, soft, faint, back, glow, empty, trouble } = self.paint;
        let bg = CreateSolidBrush(COLORREF(back));
        FillRect(dc, area, bg);
        let _ = DeleteObject(bg.into());
        SetBkMode(dc, TRANSPARENT);
        let text = |s: &str, size: i32, bold: bool, colour: u32, y: (i32, i32), how: DRAW_TEXT_FORMAT| {
            // Drawing an empty text can hang.
            if s.trim().is_empty() {
                return;
            }
            let weight = if bold { FW_BOLD } else { FW_NORMAL }.0 as i32;
            let f = CreateFontW(
                -px(size), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY, DEFAULT_PITCH.0 as u32, w!("Segoe UI"),
            );
            let old = SelectObject(dc, f.into());
            SetTextColor(dc, COLORREF(colour));
            let mut r = RECT { left: px(32), top: px(y.0), right: area.right - px(32), bottom: px(y.1) };
            let mut t: Vec<u16> = s.encode_utf16().collect();
            if how.contains(DT_VCENTER) && !how.contains(DT_SINGLELINE) {
                // DrawText only centres single lines upright.
                let mut need = r;
                DrawTextW(dc, &mut t, &mut need, how | DT_CALCRECT);
                r.top += ((r.bottom - r.top) - (need.bottom - need.top)).max(0) / 2;
            }
            DrawTextW(dc, &mut t, &mut r, how | DT_NOPREFIX);
            SelectObject(dc, old);
            let _ = DeleteObject(f.into());
        };
        let one = DT_SINGLELINE | DT_CENTER | DT_END_ELLIPSIS | DT_VCENTER;
        let many = DT_WORDBREAK | DT_CENTER | DT_VCENTER;
        let t = &self.tap;
        let (pos, same) = self.time();
        let clock = |v: f64| format!("{}:{:02}", v.max(0.0) as u64 / 60, v.max(0.0) as u64 % 60);

        text(&format!("{} \u{2013} {}", t.title, t.artist), 15, false, soft, (18, 42), one);
        // How many lines are done.
        let bar = |to: i32, c: u32| {
            let b = CreateSolidBrush(COLORREF(c));
            FillRect(dc, &RECT { left: px(32), top: px(52), right: px(32) + to, bottom: px(55) }, b);
            let _ = DeleteObject(b.into());
        };
        let wide = area.right - px(64);
        bar(wide, empty);
        bar((wide as i64 * t.done() as i64 / t.total() as i64) as i32, glow);

        if let Some(p) = &self.problem {
            text(p, 18, false, trouble, (120, 300), many);
            return;
        }
        if self.saved {
            text("Saved", 40, true, glow, (130, 200), one);
            text(&format!("{} lines. LyricWall uses your timing for this song from now on.", t.timed()), 18, false, ink, (205, 270), many);
            return;
        }
        match t.stage {
            Stage::Ready if !same => text("The song has changed. Close this window and open it again.", 20, false, ink, (100, 320), many),
            Stage::Ready => {
                text("Press Space to play the song from the start", 26, true, ink, (90, 150), one);
                text("Then press Space again every time a new line starts.", 18, false, soft, (150, 190), one);
                text(&format!("First line:\n{}", t.line(0).unwrap_or_default()), 20, false, glow, (215, 330), many);
            }
            Stage::Running => {
                if t.done() == 0 {
                    let hint = if pos > 8.0 { "If the song did not go back to the start, do that in Spotify now." } else { "Get ready\u{2026}" };
                    text(hint, 16, false, soft, (74, 104), one);
                } else {
                    let mark = if t.last_was_skipped() { "skipped: " } else { "" };
                    text(&format!("{mark}{}", t.line(-1).unwrap_or_default()), 18, false, faint, (74, 104), one);
                }
                text("PRESS SPACE WHEN THIS STARTS", 12, true, glow, (118, 138), one);
                text(t.line(0).unwrap_or_default(), 34, true, ink, (140, 262), many);
                text(t.line(1).unwrap_or("(last line)"), 20, false, soft, (268, 300), one);
                text(t.line(2).unwrap_or_default(), 17, false, faint, (300, 328), one);
            }
            Stage::Over => {
                text("The song is over", 28, true, ink, (90, 150), one);
                let s = format!("You timed {} of {} lines. Press Enter to save them, or Esc to throw them away.", t.timed(), t.total());
                text(&s, 18, false, soft, (155, 260), many);
            }
            Stage::Done => {}
        }
        if t.stage == Stage::Running {
            text(&format!("{} / {}     line {} of {}", clock(pos), clock(t.duration), t.done() + 1, t.total()), 14, false, soft, (340, 362), one);
        }
        let foot = if GetForegroundWindow() != self.hwnd {
            "Click this window first. The keys only work while it is in front."
        } else if t.stage == Stage::Running {
            "Backspace: go back one line      Right arrow: skip a line that is not sung\nEnter: save now      Esc: stop without saving"
        } else {
            "Esc: close"
        };
        text(foot, 14, false, if GetForegroundWindow() != self.hwnd { glow } else { soft }, (376, 428), many);
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let redraw = || {
        let _ = InvalidateRect(Some(h), None, false);
    };
    match m {
        WM_KEYDOWN => {
            // Holding a key down counts once.
            if lp.0 & (1 << 30) == 0 {
                if wp.0 as u16 == VK_ESCAPE.0 {
                    let _ = DestroyWindow(h);
                } else {
                    with(|w| w.key(VIRTUAL_KEY(wp.0 as u16)));
                    redraw();
                }
            }
        }
        // A click that only brings the window to the front is not a tap.
        WM_MOUSEACTIVATE if GetForegroundWindow() != h => return LRESULT(MA_ACTIVATEANDEAT as isize),
        WM_LBUTTONDOWN => {
            with(|w| w.key(VK_SPACE));
            redraw();
        }
        WM_ACTIVATE => redraw(),
        WM_TIMER if wp.0 == CLOSE => {
            let _ = DestroyWindow(h);
        }
        WM_TIMER => {
            let changed = with(|w| {
                let (pos, same) = w.time();
                let moved = w.tap.follow(pos, now(), same);
                let shown = (pos as i64, same);
                moved || std::mem::replace(&mut w.shown, shown) != shown
            });
            if changed == Some(true) {
                redraw();
            }
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let mut p = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut p);
            let mut r = RECT::default();
            let _ = GetClientRect(h, &mut r);
            // Drawn in memory first, so it does not flicker.
            let mem = CreateCompatibleDC(Some(dc));
            let bmp = CreateCompatibleBitmap(dc, r.right.max(1), r.bottom.max(1));
            let old = SelectObject(mem, bmp.into());
            with(|w| w.paint(mem, &r));
            let _ = BitBlt(dc, 0, 0, r.right, r.bottom, Some(mem), 0, 0, SRCCOPY);
            SelectObject(mem, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(mem);
            let _ = EndPaint(h, &p);
        }
        WM_DPICHANGED => {
            let r = *(lp.0 as *const RECT);
            let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            redraw();
        }
        WM_DESTROY => {
            WIN.with(|w| w.try_borrow_mut().map(|mut w| *w = None)).ok();
        }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}
