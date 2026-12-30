//! LyricWall's window. What is in it is in `panel.rs`; here it is drawn and gets clicks
//! and keys. It only exists while it is open.

use crate::art::Image;
use crate::panel::{self, Act, Button, Facts, Id, Item, Key, Panel, Rect, Role, Tick};
use crate::pen::{Align, Pen, Picture, Weight};
use crate::raster::{Path, Seg};
use crate::scene::{mix4, Rgba};
use crate::state::{now, Shared};
use crate::theme::{float, Ground, Skin, SIZES};
use crate::ttf::Ttf;
use crate::log;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
use windows::Win32::UI::Controls::{SetWindowThemeAttribute, MARGINS, WM_MOUSELEAVE, WTA_NONCLIENT, WTA_OPTIONS, WTNCA_NODRAWCAPTION, WTNCA_NODRAWICON};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// How the window talks to the rest of LyricWall.
pub struct Hooks {
    pub facts: Box<dyn Fn() -> Option<Facts>>,
    pub act: Box<dyn Fn(Act)>,
    pub shared: Arc<Shared>,
}

const T_LOOK: usize = 1;
const T_MOVE: usize = 2;
/// The study photo is ready.
const WM_PHOTO: u32 = WM_APP + 1;

/// The study photo, small: width, height, pixels.
static PHOTO: Mutex<Option<(usize, usize, Vec<u8>)>> = Mutex::new(None);

/// Everything that is needed to draw.
struct View {
    panel: Panel,
    skin: Skin,
    /// How far things that change have come: under the mouse, and switched on.
    live: HashMap<Id, [f32; 2]>,
    /// The list of looks, from closed to open.
    list: f32,
    /// How visible the message at the bottom is.
    shown: f32,
    note: String,
    /// The desktop shines through.
    clear: bool,
    heavy: Ttf,
    /// The cover, the study photo and the colour wheel, for the pen that is used now.
    art: [Option<Picture>; 3],
}

struct Win {
    hwnd: HWND,
    hooks: Rc<Hooks>,
    pen: Option<Pen>,
    view: View,
    goal: Skin,
    /// The cover that is shown.
    cover: usize,
    /// When the message goes away.
    until: f64,
    last: f64,
    moving: bool,
    tracked: bool,
    /// The mouse button is being let go, so losing the mouse is as it should be.
    letting: bool,
}

thread_local!(static WIN: RefCell<Option<Win>> = const { RefCell::new(None) });

fn with<R>(f: impl FnOnce(&mut Win) -> R) -> Option<R> {
    WIN.with(|w| w.try_borrow_mut().ok().and_then(|mut w| w.as_mut().map(f)))
}

// ---------------------------------------------------------------- opening

/// Windows 11 blurs what is behind a window since this version.
fn blur() -> bool {
    let (mut b, mut n) = ([0u16; 16], 32u32);
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE, w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"), w!("CurrentBuildNumber"),
            RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as *mut c_void), Some(&mut n),
        )
    };
    let s: String = String::from_utf16_lossy(&b).chars().take_while(|c| c.is_ascii_digit()).collect();
    r.is_ok() && s.parse::<u32>().is_ok_and(|v| v >= 22621)
}

/// Scale, place and size of the window on the monitor that has this point.
unsafe fn place(m: HMONITOR) -> (f32, [i32; 4]) {
    let (mut dx, mut dy) = (96, 96);
    let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(m, &mut i);
    let a = i.rcWork;
    let (scale, [w, h]) = panel::fit(dx.max(96) as f32 / 96.0, [(a.right - a.left) as f32, (a.bottom - a.top) as f32]);
    (scale, [(a.left + a.right - w) / 2, (a.top + a.bottom - h) / 2, w, h])
}

/// Opens the window, or brings it to the front. `note` is shown for a moment.
pub fn open(hooks: Hooks, note: &str) {
    unsafe {
        if let Some(h) = with(|w| w.hwnd) {
            if IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            }
            let _ = SetForegroundWindow(h);
            say(note);
            return;
        }
        let Some(facts) = (hooks.facts)() else { return };
        let inst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        // Registering twice is harmless.
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: inst,
            lpszClassName: w!("LyricWallWindow"),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hIcon: LoadIconW(Some(inst), PCWSTR(1 as *const u16)).unwrap_or_default(),
            ..Default::default()
        });
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let (scale, [x, y, ww, wh]) = place(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST));
        // Without WS_SYSMENU, or Windows would show its own buttons through ours.
        let style = WS_OVERLAPPED | WS_CAPTION | WS_MINIMIZEBOX;
        let Ok(h) = CreateWindowExW(WS_EX_APPWINDOW, w!("LyricWallWindow"), w!("LyricWall"), style, x, y, ww, wh, None, None, Some(inst), None) else {
            log(&format!("window: {}", windows::core::Error::from_thread()));
            return;
        };
        // Nor its own title and icon.
        let bare = WTA_OPTIONS { dwFlags: WTNCA_NODRAWCAPTION | WTNCA_NODRAWICON, dwMask: WTNCA_NODRAWCAPTION | WTNCA_NODRAWICON };
        let _ = SetWindowThemeAttribute(h, WTA_NONCLIENT, &bare as *const WTA_OPTIONS as *const c_void, std::mem::size_of::<WTA_OPTIONS>() as u32);
        let clear = blur() && {
            // Acrylic: the blurred desktop, also while another window is in front.
            let kind = 3i32;
            DwmExtendFrameIntoClientArea(h, &MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 }).is_ok()
                && DwmSetWindowAttribute(h, DWMWINDOWATTRIBUTE(38), &kind as *const i32 as *const c_void, 4).is_ok()
        };
        let round = 2i32;
        let _ = DwmSetWindowAttribute(h, DWMWINDOWATTRIBUTE(33), &round as *const i32 as *const c_void, 4);
        let Some(view) = View::new(facts, clear, skin(&hooks.shared)) else { return };
        let goal = view.skin;
        WIN.with(|w| {
            *w.borrow_mut() = Some(Win { hwnd: h, hooks: Rc::new(hooks), pen: None, view, goal, cover: 0, until: 0.0, last: now(), moving: false, tracked: false, letting: false })
        });
        // Leaves out Windows' own title bar.
        let _ = SetWindowPos(h, None, x, y, ww, wh, SWP_NOZORDER | SWP_FRAMECHANGED | SWP_NOACTIVATE);
        with(|w| w.renew(scale, [ww, wh]));
        shade(h, goal.night > 0.5);
        photo(h, scale);
        say(note);
        let _ = ShowWindow(h, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(h);
        SetTimer(Some(h), T_LOOK, 120, None);
        log(if clear { "window: opened" } else { "window: opened, without the blur" });
    }
}

pub fn is_open() -> bool {
    with(|_| ()).is_some()
}

/// Shows a short message in the window. False if it is not open.
pub fn say(note: &str) -> bool {
    with(|w| {
        if !note.is_empty() {
            w.view.note = note.to_string();
            w.until = now() + 3.0 + note.len() as f64 * 0.05;
            w.stir();
        }
    })
    .is_some()
}

pub fn close() {
    // Forgotten first, so that it can be opened again while Windows is still closing it.
    let old = WIN.with(|w| w.try_borrow_mut().ok().and_then(|mut w| w.take()));
    if let Some(w) = old {
        unsafe {
            let _ = DestroyWindow(w.hwnd);
        }
    }
}

fn skin(shared: &Shared) -> Skin {
    let s = shared.lock();
    s.prefs.taste.skin(&s.palette, s.seed)
}

/// Tells Windows whether the blur should be dark or light.
fn shade(h: HWND, night: bool) {
    let v = night as i32;
    unsafe {
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &v as *const i32 as *const c_void, 4);
    }
}

/// Which part of the photo is on the button.
fn cut(image: &Image) -> [f32; 4] {
    let r = panel::STUDY;
    let wide = 0.62f32;
    let high = wide * image.w as f32 / image.h.max(1) as f32 * (r[3] - r[1]) / (r[2] - r[0]);
    [0.265, (0.90 - high).max(0.0), wide, high.min(1.0)]
}

/// Prepares the study photo on another thread, because it is large.
fn photo(h: HWND, scale: f32) {
    let r = panel::STUDY;
    let (w, high) = (((r[2] - r[0]) * scale).ceil() as usize, ((r[3] - r[1]) * scale).ceil() as usize);
    if PHOTO.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|p| (p.0, p.1) == (w, high)) {
        return;
    }
    let to = h.0 as isize;
    std::thread::spawn(move || unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
        match crate::media::decode(crate::gfx::photo()) {
            Ok(i) => {
                let mut px = panel::shrink(&i, cut(&i), w, high);
                panel::darken(&mut px, w);
                *PHOTO.lock().unwrap_or_else(|e| e.into_inner()) = Some((w, high, px));
            }
            Err(e) => log(&format!("window: the photo could not be read: {e}")),
        }
        let _ = PostMessageW(Some(HWND(to as *mut c_void)), WM_PHOTO, WPARAM(0), LPARAM(0));
    });
}

// ---------------------------------------------------------------- keeping it up to date

impl Win {
    /// A new size.
    fn renew(&mut self, scale: f32, size: [i32; 2]) {
        self.view.art = [None, None, None];
        self.cover = 0;
        self.pen = Pen::new(size, scale).map_err(|e| log(&format!("window: cannot draw: {e}"))).ok();
        if let Some(p) = &self.pen {
            self.view.wheel(p);
        }
        self.photo();
        self.redraw();
    }

    fn photo(&mut self) {
        let photo = PHOTO.lock().unwrap_or_else(|e| e.into_inner());
        if let (Some(p), Some((w, h, px))) = (&self.pen, &*photo) {
            self.view.art[1] = p.picture(px, *w, *h);
        }
    }

    fn redraw(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    /// Something changes, so pictures are needed until it is where it should be.
    fn stir(&mut self) {
        if !self.moving {
            self.moving = true;
            self.last = now();
            unsafe {
                SetTimer(Some(self.hwnd), T_MOVE, 15, None);
            }
        }
        self.redraw();
    }

    /// Looks at what has changed in the rest of LyricWall.
    fn look(&mut self) {
        let Some(mut f) = (self.hooks.facts)() else { return };
        if self.view.panel.held.is_some() {
            f.prefs = self.view.panel.f.prefs; // still being changed here
        }
        if f != self.view.panel.f {
            self.view.panel.f = f;
            self.stir();
        }
        let goal = skin(&self.hooks.shared);
        if goal != self.goal {
            if (goal.night > 0.5) != (self.goal.night > 0.5) {
                shade(self.hwnd, goal.night > 0.5);
            }
            self.goal = goal;
            self.stir();
        }
        let cover = {
            let s = self.hooks.shared.lock();
            s.cover.as_ref().filter(|_| s.present).map(|c| c.1.clone())
        };
        let id = cover.as_ref().map_or(1, |c| Arc::as_ptr(c) as usize);
        if id != self.cover {
            self.cover = id;
            if let Some(p) = &self.pen {
                self.view.cover(p, cover.as_deref());
            }
            self.redraw();
        }
        if self.until > 0.0 && now() > self.until {
            self.until = 0.0;
            self.stir();
        }
    }

    /// One step of everything that moves.
    fn step(&mut self) {
        let dt = (now() - self.last).clamp(0.0, 0.1) as f32;
        self.last = now();
        let k = 1.0 - (-dt * 18.0).exp();
        let mut busy = false;
        let mut go = |v: &mut f32, to: f32, k: f32| {
            *v += (to - *v) * k;
            if (to - *v).abs() < 0.004 {
                *v = to;
            } else {
                busy = true;
            }
        };
        let note = self.until > 0.0;
        go(&mut self.view.shown, note as u8 as f32, k * 0.6);
        go(&mut self.view.list, self.view.panel.list as u8 as f32, k * 1.4);
        for (id, to) in self.view.goals() {
            let v = self.view.live.entry(id).or_insert(to);
            go(&mut v[0], to[0], k);
            go(&mut v[1], to[1], k);
        }
        let mut far = if self.view.skin == self.goal { 0.0 } else { 1.0 };
        go(&mut far, 0.0, k * 0.6);
        self.view.skin = if far == 0.0 { self.goal } else { self.view.skin.mix(&self.goal, k * 0.6) };
        if close_to(&self.view.skin, &self.goal) {
            self.view.skin = self.goal;
        } else {
            busy = true;
        }
        if !busy {
            self.moving = false;
            unsafe {
                let _ = KillTimer(Some(self.hwnd), T_MOVE);
            }
        }
        self.redraw();
    }

    fn items(&self) -> Vec<Item> {
        self.view.items(self.pen.as_ref())
    }

    /// From pixels in the window to the panel's own measure.
    fn spot(&self, l: LPARAM) -> [f32; 2] {
        let k = self.pen.as_ref().map_or(1.0, |p| p.scale);
        [(l.0 & 0xffff) as u16 as i16 as f32 / k, ((l.0 >> 16) & 0xffff) as u16 as i16 as f32 / k]
    }
}

fn close_to(a: &Skin, b: &Skin) -> bool {
    let near = |a: Rgba, b: Rgba| (0..3).all(|i| (a[i] - b[i]).abs() < 0.003);
    near(a.ground, b.ground) && near(a.ink, b.ink) && near(a.block[0], b.block[0]) && near(a.block[1], b.block[1]) && near(a.second, b.second) && near(a.bright, b.bright) && (a.flow - b.flow).abs() < 0.01
}

// ---------------------------------------------------------------- drawing

fn al(c: Rgba, a: f32) -> Rgba {
    [c[0], c[1], c[2], c[3] * a.clamp(0.0, 1.0)]
}

fn grow(r: Rect, by: f32) -> Rect {
    [r[0] - by, r[1] - by, r[2] + by, r[3] + by]
}

fn centre(r: Rect) -> [f32; 2] {
    [(r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5]
}

impl View {
    fn new(facts: Facts, clear: bool, skin: Skin) -> Option<View> {
        let heavy = Ttf::new(include_bytes!("../assets/LyricWallSans.ttf"))?;
        let mut v = View { panel: Panel::new(facts), skin, live: HashMap::new(), list: 0.0, shown: 0.0, note: String::new(), clear, heavy, art: [None, None, None] };
        v.live = v.goals().into_iter().collect();
        Some(v)
    }

    fn items(&self, pen: Option<&Pen>) -> Vec<Item> {
        self.panel.items(&|t, em| pen.map_or(t.len() as f32 * em * 0.5, |p| p.wide(t, em)))
    }

    /// Where everything that changes is heading: under the mouse, and switched on.
    fn goals(&self) -> Vec<(Id, [f32; 2])> {
        let p = &self.panel;
        let t = &p.f.prefs.taste;
        let mut out: Vec<(Id, bool)> = Tick::ALL.map(|t| (Id::Tick(t), p.ticked(t))).to_vec();
        out.extend([Role::Accent, Role::Primary].map(|r| (Id::Use(r), p.pick.is_none() && p.role == r)));
        out.extend((0..panel::GROUNDS.len()).map(|i| (Id::Ground(i), panel::GROUNDS[i] == t.ground)));
        let shown = panel::rgb(p.shown());
        out.extend((0..panel::SWATCHES.len()).map(|i| (Id::Swatch(i), panel::SWATCHES[i].1 == shown)));
        out.extend((0..panel::LOOKS).flat_map(|i| [(Id::Choice(i), p.chosen(i)), (Id::Just(i), false)]));
        for v in [false, true] {
            out.extend([(Id::Pair(v), t.pair == v), (Id::Gradient(v), t.gradient == v)]);
        }
        out.extend([(Id::Study, p.f.prefs.study), (Id::Album, t.accent.is_none())]);
        let rest = [
            Id::Small, Id::Close, Id::Look, Id::Done, Id::Earlier, Id::OnTime, Id::Later, Id::Size, Id::Motion, Id::Paste, Id::Own, Id::Tap, Id::Again, Id::Check, Id::Log, Id::Quit,
            Id::Thanks(false), Id::Thanks(true), Id::Song(Button::Back), Id::Song(Button::Play), Id::Song(Button::Next),
        ];
        out.extend(rest.map(|i| (i, false)));
        out.into_iter().map(|(id, on)| (id, [(p.hot == Some(id)) as u8 as f32, on as u8 as f32])).collect()
    }

    fn wheel(&mut self, p: &Pen) {
        let d = ((panel::WHEEL[2] - panel::WHEEL[0]) * p.scale).ceil() as usize;
        self.art[2] = p.picture(&panel::wheel(d), d, d);
    }

    fn cover(&mut self, p: &Pen, image: Option<&Image>) {
        let d = ((panel::COVER[2] - panel::COVER[0]) * p.scale).ceil() as usize;
        self.art[0] = image.and_then(|i| p.picture(&panel::shrink(i, [0.0, 0.0, 1.0, 1.0], d, d), d, d));
    }

    /// How strong the less important text is: on colours in between it has to be stronger.
    fn soft(&self) -> f32 {
        if crate::art::contrast(self.skin.ink, self.skin.ground) < 7.0 { 0.90 } else { 0.70 }
    }

    /// A word in the lyrics' own heavy letters. `at` = its left end on the baseline.
    fn heavy(&self, p: &Pen, text: &str, at: [f32; 2], em: f32, c: Rgba) {
        let mut x = 0.0;
        let mut path = Path::new();
        let mv = |q: [f32; 2], x: f32| [q[0] + x, q[1]];
        for l in text.chars() {
            path.extend(self.heavy.letter(l).into_iter().map(|s| match s {
                Seg::Move(a) => Seg::Move(mv(a, x)),
                Seg::Line(a) => Seg::Line(mv(a, x)),
                Seg::Curve(a, b, c) => Seg::Curve(mv(a, x), mv(b, x), mv(c, x)),
            }));
            x += self.heavy.width(l);
        }
        p.shape(&path, at, em, c);
    }

    fn draw(&self, p: &Pen) {
        let items = self.items(Some(p));
        let s = &self.skin;
        let (ink, ground) = (s.ink, s.ground);
        let all = [0.0, 0.0, panel::SIZE[0], panel::SIZE[1]];
        // Just enough of the background colour that everything can be read on it.
        let much = if self.clear { 0.80 - 0.02 * s.night } else { 1.0 };
        let (w, h, px) = panel::ground(ground, s.block[0], s.second, s.flow * (0.24 + 0.08 * s.night), much);
        match p.picture(&px, w, h) {
            Some(b) => p.paste(&b, all, 0.0, 1.0),
            None => p.fill(all, 0.0, al(ground, much)),
        }
        self.head(p);
        // The list covers other things, so those are drawn as if it were closed.
        let below;
        let shown = if self.panel.list {
            below = self.closed(p);
            &below
        } else {
            &items
        };
        for i in shown {
            self.item(p, i);
        }
        self.words(p, shown);
        if self.panel.list {
            self.choices(p, &items);
        } else if self.list > 0.0 {
            // Just closed, and fading away.
            let mut open = Panel::new(self.panel.f.clone());
            open.list = true;
            self.choices(p, &open.items(&|t, em| p.wide(t, em)));
        }
        if let Some(i) = items.iter().find(|i| Some(i.id) == self.panel.focus) {
            let round = match i.id {
                Id::Wheel => 99.0,
                Id::Swatch(_) | Id::Song(_) | Id::Use(_) | Id::Pair(_) | Id::Gradient(_) | Id::Just(_) | Id::Done => 99.0,
                _ => 10.0,
            };
            p.frame(grow(i.r, 3.0), round, 2.0, ink);
        }
        self.message(p);
        // A fine edge, for backgrounds in the same colour.
        p.frame(all, if self.clear { 8.0 } else { 0.0 }, 1.0, al(ink, 0.10));
    }

    /// The items while the list of looks is closed.
    fn closed(&self, p: &Pen) -> Vec<Item> {
        Panel::new(self.panel.f.clone()).items(&|t, em| p.wide(t, em))
    }

    fn head(&self, p: &Pen) {
        let s = &self.skin;
        p.fill([28.0, 19.0, 44.0, 35.0], 4.5, s.block[0]);
        self.heavy(p, "LyricWall", [54.0, 32.8], 16.5, s.ink);
        let hot = self.live.get(&Id::Close).map_or(0.0, |v| v[0]);
        p.text("The wallpaper keeps running", [380.0, 12.0, 652.0, 40.0], 12.0, Weight::Normal, Align::Right, al(s.ink, 0.62 * hot));
        for r in [Id::Small, Id::Close] {
            let v = self.live.get(&r).map_or(0.0, |v| v[0]);
            let x = if r == Id::Small { 680.0 } else { 718.0 };
            p.fill([x - 16.0, 12.0, x + 16.0, 40.0], 7.0, al(s.ink, 0.11 * v));
            let c = al(s.ink, 0.60 + 0.35 * v);
            if r == Id::Small {
                p.line(&[[x - 4.6, 26.5], [x + 4.6, 26.5]], 1.3, c);
            } else {
                p.line(&[[x - 4.3, 21.7], [x + 4.3, 30.3]], 1.3, c);
                p.line(&[[x + 4.3, 21.7], [x - 4.3, 30.3]], 1.3, c);
            }
        }
    }

    /// Labels, and the text that belongs to the song.
    fn words(&self, p: &Pen, items: &[Item]) {
        let s = &self.skin;
        let f = &self.panel.f;
        let soft = al(s.ink, self.soft());
        let left = |t: &str, r: Rect, size: f32, w: Weight, c: Rgba| p.text(t, r, size, w, Align::Left, c);
        let r = panel::COVER;
        match &self.art[0] {
            Some(c) => p.paste(c, r, 9.0, 1.0),
            None => {
                p.fill(r, 9.0, al(s.ink, 0.08));
                // A note, while there is no song.
                let c = centre(r);
                p.disc([c[0] - 5.0, c[1] + 9.0], 4.6, al(s.ink, 0.45));
                p.line(&[[c[0] - 1.2, c[1] + 8.0], [c[0] - 1.2, c[1] - 12.0], [c[0] + 8.0, c[1] - 8.5]], 2.4, al(s.ink, 0.45));
            }
        }
        p.frame(r, 9.0, 1.0, al(s.ink, 0.10));
        left(&f.title, panel::TITLE, 14.0, Weight::Strong, s.ink);
        left(&f.artist, panel::ARTIST, 12.5, Weight::Normal, al(s.ink, 0.85));
        let end = items.iter().find(|i| i.id == Id::Thanks(false)).map_or(panel::STATUS[2], |i| i.r[0] - 4.0);
        // Without a song there is no artist, so the line below moves up.
        let r = if f.artist.is_empty() { panel::ARTIST } else { panel::STATUS };
        left(&f.status, [r[0], r[1], end, r[3]], 12.0, Weight::Normal, soft);

        let new = self.panel.pick.is_some();
        left(self.panel.question(), panel::QUESTION, 12.5, if new { Weight::Strong } else { Weight::Normal }, if new { s.ink } else { soft });
        left("Background", panel::BACKGROUND, 12.5, Weight::Normal, soft);
        left("Look", panel::LOOK_LABEL, 13.0, Weight::Normal, s.ink);
        left("Timing", panel::TIME_LABEL, 13.0, Weight::Normal, s.ink);
        left("Lyric size", panel::SIZE_LABEL, 13.0, Weight::Normal, s.ink);
        left("Movement", panel::MOTION_LABEL, 13.0, Weight::Normal, s.ink);
        let right = |t: &str, r: Rect| p.text(t, [684.0, r[1], 732.0, r[3]], 12.5, Weight::Normal, Align::Right, soft);
        right(&format!("{} %", f.prefs.taste.size), panel::SIZE_LABEL);
        right(self.panel.motion_text(), panel::MOTION_LABEL);
        p.line(&[[28.0, panel::FOOT], [732.0, panel::FOOT]], 1.0, al(s.ink, 0.13));
        let quit = items.iter().find(|i| i.id == Id::Quit).map_or(700.0, |i| i.r[0]);
        p.text(env!("CARGO_PKG_VERSION"), [quit - 80.0, panel::FOOT + 6.0, quit - 6.0, panel::FOOT + 42.0], panel::SMALL, Weight::Normal, Align::Right, al(s.ink, 0.42));
    }

    fn item(&self, p: &Pen, i: &Item) {
        let s = &self.skin;
        let ink = s.ink;
        let [hot, on] = self.live.get(&i.id).copied().unwrap_or([0.0; 2]);
        let hot = if i.on { hot } else { 0.0 };
        let dim = if i.on { 1.0 } else { 0.38 };
        let (r, c) = (i.r, centre(i.r));
        let t = &self.panel.f.prefs.taste;
        // A field that can be pressed.
        let field = |r: Rect, round: f32| {
            p.fill(r, round, al(ink, (0.055 + 0.055 * hot) * dim));
            p.frame(r, round, 1.0, al(ink, (0.13 + 0.10 * hot) * dim));
        };
        // One half of a choice between two.
        let half = |text: &str, dot: Option<Rgba>, second: bool, around: Rect| {
            if !second {
                p.fill(around, 99.0, al(ink, 0.075));
                p.frame(around, 99.0, 1.0, al(ink, 0.10));
            }
            p.fill(grow(r, -3.0), 99.0, al(ink, 0.06 * hot * (1.0 - on)));
            p.fill(grow(r, -3.0), 99.0, al(s.block[0], on));
            let c = mix4(al(ink, 0.80 + 0.2 * hot), s.block[1], on);
            let mut at = r;
            if let Some(d) = dot {
                let w = p.wide(text, 12.5) + 18.0;
                let x = centre(r)[0] - w * 0.5;
                p.disc([x + 5.5, centre(r)[1]], 5.5, d);
                p.ring([x + 5.5, centre(r)[1]], 5.5, 1.2, al(c, 0.55));
                at = [x + 18.0, r[1], r[2], r[3]];
            }
            p.text(text, at, 12.5, Weight::Normal, if dot.is_some() { Align::Left } else { Align::Middle }, c);
        };
        match i.id {
            Id::Small | Id::Close => {}
            Id::Song(b) => {
                p.disc(c, 16.0, al(ink, 0.10 * hot));
                let col = al(ink, (0.78 + 0.22 * hot) * dim);
                let q = |dx: f32, dy: f32| [c[0] + dx, c[1] + dy];
                match b {
                    Button::Play if self.panel.f.playing => {
                        p.fill([c[0] - 5.4, c[1] - 6.6, c[0] - 1.6, c[1] + 6.6], 1.2, col);
                        p.fill([c[0] + 1.6, c[1] - 6.6, c[0] + 5.4, c[1] + 6.6], 1.2, col);
                    }
                    Button::Play => p.sharp(&[q(-4.6, -7.2), q(7.4, 0.0), q(-4.6, 7.2)], col),
                    _ => {
                        let m = if b == Button::Next { 1.0 } else { -1.0 };
                        p.sharp(&[q(-5.2 * m, -5.6), q(3.6 * m, 0.0), q(-5.2 * m, 5.6)], col);
                        p.line(&[q(4.9 * m, -4.8), q(4.9 * m, 4.8)], 1.7, col);
                    }
                }
            }
            Id::Thanks(person) => {
                let name = self.panel.f.credit.as_deref().unwrap_or_default();
                let text = if person { panel::credit_text(name) } else { "Unison".into() };
                p.text(&text, grow(r, 1.0), 12.0, Weight::Normal, Align::Left, al(ink, self.soft() + (1.0 - self.soft()) * hot));
                p.line(&[[r[0] + 1.0, r[3] - 2.0], [r[2] - 1.0, r[3] - 2.0]], 0.8, al(ink, 0.25 + 0.5 * hot));
            }
            Id::Study => {
                let white = |a: f32| [1.0, 1.0, 1.0, a];
                match &self.art[1] {
                    Some(photo) => p.paste(photo, r, 12.0, 1.0),
                    None => p.fill(r, 12.0, [0.16, 0.09, 0.06, 1.0]),
                }
                p.fill(r, 12.0, white(0.07 * hot));
                self.heavy(p, "Study mode", [r[0] + 18.0, r[3] - 40.0], 25.0, white(1.0));
                let text = if self.panel.f.key { "A record player on a quiet desk  \u{b7}  Ctrl+Alt+S" } else { "A record player on a quiet desk" };
                p.text(text, [r[0] + 18.5, r[3] - 33.0, r[2] - 10.0, r[3] - 13.0], 12.5, Weight::Normal, Align::Left, white(0.86));
                // A switch, because it stays on until it is pressed again.
                let k = [r[2] - 54.0, r[1] + 14.0, r[2] - 14.0, r[1] + 36.0];
                p.fill(k, 99.0, mix4([0.05, 0.02, 0.01, 0.72], s.block[0], on));
                p.frame(k, 99.0, 1.2, white(0.55 - 0.25 * on));
                p.disc([k[0] + 11.0 + 18.0 * on, k[1] + 11.0], 7.0, mix4(white(0.92), s.block[1], on));
                p.frame(grow(r, 2.5 * on), 12.0 + 2.5 * on, 1.0 + 1.5 * on, mix4(al(ink, 0.10), s.block[0], on));
            }
            Id::Tick(what) => {
                p.fill([r[0] - 6.0, r[1] + 1.0, r[2] + 6.0, r[3] - 1.0], 8.0, al(ink, 0.055 * hot));
                if what != Tick::Update {
                    p.line(&[[r[0] + 32.0, r[3]], [r[2], r[3]]], 1.0, al(ink, 0.085));
                }
                self.tick(p, r, what.text(), [hot, on], dim);
            }
            Id::Look => {
                field(r, 9.0);
                p.text(&panel::look_text(self.panel.f.prefs.show), [r[0] + 14.0, r[1], r[2] - 34.0, r[3]], 13.0, Weight::Normal, Align::Left, ink);
                let (x, y) = (r[2] - 19.0, c[1] + 0.6);
                p.line(&[[x - 4.6, y - 2.4], [x, y + 2.2], [x + 4.6, y - 2.4]], 1.5, al(ink, 0.7));
            }
            Id::Earlier | Id::Later => {
                field(r, 9.0);
                let text = if i.id == Id::Earlier { "Earlier" } else { "Later" };
                p.text(text, r, 12.5, Weight::Normal, Align::Middle, al(ink, 0.9 * dim));
            }
            Id::OnTime => {
                let text = self.panel.time_text();
                p.fill(r, 9.0, al(ink, 0.08 * hot));
                p.text(&text, r, 13.0, Weight::Normal, Align::Middle, al(ink, 1.0 - hot));
                p.text("Reset", r, 13.0, Weight::Normal, Align::Middle, al(ink, hot));
            }
            Id::Wheel => {
                let radius = (r[2] - r[0]) * 0.5;
                let shown = self.panel.shown();
                if let Some(w) = &self.art[2] {
                    p.paste(w, r, 999.0, 1.0);
                }
                p.disc(c, radius, [0.0, 0.0, 0.0, 1.0 - shown[2]]);
                p.ring(c, radius - 0.5, 1.0, al(ink, 0.18));
                let at = panel::on_the_wheel(shown);
                p.ring(at, 11.0, 1.2, [0.0, 0.0, 0.0, 0.35]);
                p.disc(at, 10.4, [1.0; 4]);
                p.disc(at, 7.6, float(panel::rgb(shown)));
            }
            Id::Bright => {
                let [h, sat, v] = self.panel.shown();
                p.fade(r, 99.0, [0.0, r[1] + 8.0], [0.0, r[3] - 8.0], float(panel::rgb([h, sat, 1.0])), [0.0, 0.0, 0.0, 1.0]);
                p.frame(r, 99.0, 1.0, al(ink, 0.18));
                let at = [c[0], r[1] + panel::KNOB + (1.0 - v) * (r[3] - r[1] - 2.0 * panel::KNOB)];
                p.ring(at, 9.8, 1.2, [0.0, 0.0, 0.0, 0.35]);
                p.disc(at, 9.2, [1.0; 4]);
                p.disc(at, 6.4, float(panel::rgb([h, sat, v])));
            }
            Id::Swatch(k) => {
                p.disc(c, 15.5 + 1.2 * hot, float(panel::SWATCHES[k].1));
                p.ring(c, 15.0 + 1.2 * hot, 1.0, al(ink, 0.16));
                p.ring(c, 19.0, 2.0, al(ink, on));
            }
            Id::Use(role) => {
                let around = [r[0].min(396.0), r[1], 732.0, r[3]];
                let picked = self.panel.pick.map(panel::rgb);
                half(if role == Role::Accent { "Accent" } else { "Primary" }, Some(float(picked.unwrap_or(self.panel.colour(role)))), role == Role::Primary, around);
                if picked.is_some() {
                    // Waiting for an answer.
                    p.frame(grow(r, -3.0), 99.0, 1.6, s.bright);
                }
            }
            Id::Album => {
                p.fill([r[0] - 6.0, r[1] + 1.0, r[2] + 6.0, r[3] - 1.0], 8.0, al(ink, 0.055 * hot));
                self.tick(p, r, "Take the accent from the album cover", [hot, on], dim);
            }
            Id::Ground(k) => {
                let g = panel::GROUNDS[k];
                let b = [r[0], r[1], r[2], r[1] + 42.0];
                p.frame(grow(b, 3.6), 12.0, 2.0, al(ink, on.max(0.28 * hot)));
                let [back, own] = self.panel.f.album;
                let base = float(g.colour().unwrap_or(back));
                p.fill(b, 9.0, base);
                if g == Ground::Cover {
                    match &self.art[0] {
                        Some(a) => p.paste(a, b, 9.0, 1.0),
                        None => p.fade(b, 9.0, [b[0], b[1]], [b[2], b[3]], float(back), float(own)),
                    }
                } else {
                    let grey = if crate::art::contrast([1.0; 4], base) > 3.0 { [0.62, 0.63, 0.67, 1.0] } else { [0.45, 0.45, 0.46, 1.0] };
                    let own = crate::theme::Taste { ground: g, ..*t }.skin(&crate::art::invented(1), 1).bright;
                    let own = if t.accent.is_some() { own } else { s.bright };
                    let w = self.heavy.width('A') + self.heavy.width('a');
                    self.heavy(p, "Aa", [centre(b)[0] - w * 8.5, centre(b)[1] + 6.0], 17.0, mix4(grey, own, on));
                }
                p.frame(b, 9.0, 1.0, al(ink, 0.15));
                p.text(g.name(), [r[0] - 6.0, r[1] + 45.0, r[2] + 6.0, r[3] + 2.0], 11.5, Weight::Normal, Align::Middle, al(ink, self.soft() + (1.0 - self.soft()) * on));
            }
            Id::Pair(v) => half(if v { "Plus a match" } else { "Only this color" }, None, v, [396.0, r[1], 605.0, r[3]]),
            Id::Gradient(v) => half(if v { "Gradient" } else { "Solid" }, None, v, [613.0, r[1], 732.0, r[3]]),
            Id::Size | Id::Motion => {
                let f = if i.id == Id::Size { (t.size.max(SIZES.0) - SIZES.0) as f32 / (SIZES.1 - SIZES.0) as f32 } else { t.motion as f32 / 100.0 };
                let (a, b) = (r[0] + panel::KNOB, r[2] - panel::KNOB);
                let x = a + (b - a) * f;
                p.fill([a - 2.0, c[1] - 2.0, b + 2.0, c[1] + 2.0], 2.0, al(ink, 0.17));
                p.fill([a - 2.0, c[1] - 2.0, x, c[1] + 2.0], 2.0, s.block[0]);
                p.disc([x, c[1]], 8.2 + hot, s.block[0]);
                p.disc([x, c[1]], 3.0 + 0.6 * hot, s.block[1]);
                p.ring([x, c[1]], 8.2 + hot, 1.0, al(ink, 0.14));
            }
            Id::Paste | Id::Own | Id::Tap | Id::Again | Id::Check | Id::Log | Id::Quit => {
                let text = panel::link(i.id, &self.panel.f).unwrap_or_default();
                p.fill([r[0], r[1] + 4.0, r[2], r[3] - 4.0], 7.0, al(ink, 0.08 * hot));
                p.text(text, [r[0] - 4.0, r[1], r[2] + 4.0, r[3]], panel::SMALL, Weight::Normal, Align::Middle, al(ink, (0.80 + 0.20 * hot) * dim));
            }
            Id::Choice(_) | Id::Just(_) | Id::Done => {}
        }
    }

    /// The list of looks, on top of everything.
    fn choices(&self, p: &Pen, items: &[Item]) {
        let s = &self.skin;
        let k = self.list;
        let y = 10.0 * (1.0 - k);
        p.fill([0.0, 0.0, panel::SIZE[0], panel::SIZE[1]], 0.0, al(s.ground, 0.42 * k));
        let b = panel::CHOICES;
        let r = [b[0], b[1] + y, b[2], b[3] + y];
        for i in 1..=7 {
            p.fill([r[0] - i as f32, r[1] + 2.0 - i as f32 * 0.5, r[2] + i as f32, r[3] + 2.0 + i as f32 * 1.4], 11.0 + i as f32, [0.0, 0.0, 0.0, 0.028 * k]);
        }
        p.fill(r, 11.0, al(mix4(s.ground, s.ink, 0.035), k));
        p.frame(r, 11.0, 1.0, al(s.ink, 0.17 * k));
        for y in panel::RULES.map(|v| v + y) {
            p.line(&[[r[0] + 14.0, y], [r[2] - 14.0, y]], 1.0, al(s.ink, 0.11 * k));
        }
        let (count, soft) = (self.panel.f.prefs.show.count(), al(s.ink, self.soft() * k));
        for i in items {
            let [hot, on] = self.live.get(&i.id).copied().unwrap_or([0.0; 2]);
            let r = [i.r[0], i.r[1] + y, i.r[2], i.r[3] + y];
            match i.id {
                Id::Choice(n) => {
                    // The line lights up as a whole, together with its "only".
                    let just = self.live.get(&Id::Just(n)).map_or(0.0, |l| l[0]);
                    let end = if n == 0 { r[2] } else { r[2] + 42.0 };
                    p.fill([r[0], r[1] + 1.0, end, r[3] - 1.0], 7.0, al(s.ink, 0.06 * hot.max(just) * k));
                    let text = panel::look(n).map_or("Everything", panel::label);
                    self.tick(p, [r[0] + 8.0, r[1], r[2] + 8.0, r[3]], text, [hot, on], k);
                    if n == 0 {
                        // Some, but not all.
                        let c = [r[0] + 19.0, (r[1] + r[3]) * 0.5];
                        p.line(&[[c[0] - 4.2, c[1]], [c[0] + 4.2, c[1]]], 1.9, al(s.ink, 0.75 * (1.0 - on) * k));
                        p.text(&format!("{count} of {} on", panel::LOOKS - 1), [r[0], r[1], r[2] - 12.0, r[3]], 12.5, Weight::Normal, Align::Right, soft);
                    }
                }
                Id::Just(n) => {
                    // Comes up while the mouse or the keyboard is on the line.
                    let near = self.live.get(&Id::Choice(n)).map_or(0.0, |l| l[0]).max(hot).max((self.panel.focus == Some(i.id)) as u8 as f32);
                    p.fill([r[0] + 2.0, r[1] + 4.0, r[2] - 3.0, r[3] - 4.0], 99.0, al(s.ink, 0.10 * hot * k));
                    p.text("Only", r, 12.0, Weight::Normal, Align::Middle, al(s.ink, near * (0.72 + 0.28 * hot) * k));
                }
                Id::Done => {
                    p.fill(r, 99.0, al(mix4(s.block[0], s.block[1], 0.12 * hot), k));
                    p.text("Done", r, 13.0, Weight::Normal, Align::Middle, al(s.block[1], k));
                }
                _ => {}
            }
        }
        let h = panel::HINT;
        let text = if count == 1 { "This look stays on. Tick more and they take turns." } else { "The ticked looks take turns, a new one every few lines." };
        p.text(text, [h[0], h[1] + y, h[2], h[3] + y], 12.0, Weight::Normal, Align::Left, soft);
    }

    /// A line of a checklist with its round box.
    fn tick(&self, p: &Pen, r: Rect, text: &str, [hot, on]: [f32; 2], dim: f32) {
        let s = &self.skin;
        let at = [r[0] + 11.0, centre(r)[1]];
        p.ring(at, 9.6, 1.3, al(s.ink, (0.36 + 0.3 * hot) * dim * (1.0 - on)));
        if on > 0.0 {
            p.disc(at, 10.4 * (0.55 + 0.45 * on), al(s.block[0], on * dim));
            let q = |dx: f32, dy: f32| [at[0] + dx * on, at[1] + dy * on];
            p.line(&[q(-4.4, 0.4), q(-1.4, 3.4), q(4.6, -3.2)], 1.9, al(s.block[1], on * dim));
        }
        p.text(text, [r[0] + 32.0, r[1], r[2], r[3]], 13.5, Weight::Normal, Align::Left, al(s.ink, dim));
    }

    /// The message at the bottom.
    fn message(&self, p: &Pen) {
        let k = self.shown;
        if k <= 0.0 {
            return;
        }
        let s = &self.skin;
        let w = (p.wide(&self.note, 13.0) + 40.0).min(660.0) * 0.5;
        let y = 616.0 + 10.0 * (1.0 - k);
        let r = [panel::SIZE[0] * 0.5 - w, y, panel::SIZE[0] * 0.5 + w, y + 36.0];
        for i in 1..=5 {
            p.fill(grow(r, i as f32), 99.0, [0.0, 0.0, 0.0, 0.03 * k]);
        }
        p.fill(r, 99.0, al(s.ink, k));
        p.text(&self.note, [r[0] + 14.0, r[1], r[2] - 14.0, r[3]], 13.0, Weight::Normal, Align::Middle, al(s.ground, k));
    }
}

// ---------------------------------------------------------------- messages

/// Does what was clicked. The window may be gone afterwards.
fn perform(act: Option<Act>) {
    let Some(a) = act else { return };
    let Some((h, hooks)) = with(|w| (w.hwnd, w.hooks.clone())) else { return };
    unsafe {
        match a {
            Act::Close => close(),
            Act::Small => {
                let _ = ShowWindow(h, SW_MINIMIZE);
            }
            a => (hooks.act)(a),
        }
    }
}

/// Lets the window handle something, then does what follows from it.
fn event(f: impl FnOnce(&mut Panel, &[Item]) -> Option<Act>) {
    let act = with(|w| {
        w.look();
        let items = w.items();
        let before = (w.view.panel.hot, w.view.panel.held, w.view.panel.focus, w.view.panel.list, w.view.panel.pick, w.view.panel.role);
        let a = f(&mut w.view.panel, &items);
        let p = &w.view.panel;
        if a.is_some() || before != (p.hot, p.held, p.focus, p.list, p.pick, p.role) {
            w.stir();
        }
        a
    });
    perform(act.flatten());
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        // The whole window is ours, without Windows' title bar.
        WM_NCCALCSIZE => return LRESULT(0),
        // Always "in front", or the blur would turn into a plain colour.
        WM_NCACTIVATE => return DefWindowProcW(h, m, WPARAM(1), LPARAM(-1)),
        WM_NCHITTEST => {
            let mut p = POINT { x: (lp.0 & 0xffff) as u16 as i16 as i32, y: ((lp.0 >> 16) & 0xffff) as u16 as i16 as i32 };
            let _ = ScreenToClient(h, &mut p);
            let grip = with(|w| {
                let k = w.pen.as_ref().map_or(1.0, |p| p.scale);
                w.view.panel.handle(&w.items(), p.x as f32 / k, p.y as f32 / k)
            });
            return LRESULT(if grip == Some(true) { HTCAPTION } else { HTCLIENT } as isize);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let ok = with(|w| {
                let Some(p) = &w.pen else { return true };
                let ok = p.draw(|p| w.view.draw(p));
                if let Err(e) = &ok {
                    log(&format!("window: {e}"));
                }
                p.show(dc);
                ok.is_ok()
            });
            let _ = EndPaint(h, &ps);
            if ok == Some(false) {
                // Begin again with a new pen, but not all the time.
                with(|w| w.pen = None);
                SetTimer(Some(h), T_LOOK, 1000, None);
            }
        }
        WM_MOUSEMOVE => {
            with(|w| {
                if !std::mem::replace(&mut w.tracked, true) {
                    let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut t);
                }
            });
            if let Some([x, y]) = with(|w| w.spot(lp)) {
                event(|p, i| p.drag(i, x, y));
            }
        }
        WM_MOUSELEAVE => {
            with(|w| {
                w.tracked = false;
                w.view.panel.hot = None;
                w.stir();
            });
        }
        WM_LBUTTONDOWN => {
            SetCapture(h);
            if let Some([x, y]) = with(|w| w.spot(lp)) {
                event(|p, i| p.press(i, x, y));
            }
        }
        WM_LBUTTONUP => {
            // This sends WM_CAPTURECHANGED at once.
            with(|w| w.letting = true);
            let _ = ReleaseCapture();
            with(|w| w.letting = false);
            if let Some([x, y]) = with(|w| w.spot(lp)) {
                event(|p, i| p.release(i, x, y));
            }
        }
        WM_CAPTURECHANGED => {
            // Something else took the mouse; the click does not count.
            if lp.0 != h.0 as isize && with(|w| w.letting) == Some(false) {
                let changed = with(|w| w.view.panel.held.take().map(|i| (i, w.view.panel.f.prefs))).flatten();
                if let Some((Id::Size | Id::Motion, p)) = changed {
                    perform(Some(Act::Prefs(p, true)));
                }
            }
        }
        WM_KEYDOWN => {
            let k = match VIRTUAL_KEY(wp.0 as u16) {
                VK_TAB if GetKeyState(VK_SHIFT.0 as i32) < 0 => Key::BackTab,
                VK_TAB => Key::Tab,
                VK_LEFT => Key::Left,
                VK_RIGHT => Key::Right,
                VK_UP => Key::Up,
                VK_DOWN => Key::Down,
                VK_RETURN | VK_SPACE => Key::Enter,
                VK_ESCAPE => Key::Escape,
                _ => return LRESULT(0),
            };
            // Holding Enter down must not switch things on and off.
            if k != Key::Enter || lp.0 & (1 << 30) == 0 {
                event(|p, i| p.key(i, k));
            }
        }
        WM_TIMER if wp.0 == T_MOVE => {
            with(|w| w.step());
        }
        WM_TIMER => {
            with(|w| {
                if w.pen.is_none() {
                    let (scale, [_, _, ww, wh]) = place(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST));
                    w.renew(scale, [ww, wh]);
                    SetTimer(Some(h), T_LOOK, 120, None);
                }
                w.look()
            });
        }
        WM_PHOTO => {
            with(|w| {
                w.photo();
                w.redraw();
            });
        }
        WM_DPICHANGED | WM_DISPLAYCHANGE => {
            let (scale, [x, y, ww, wh]) = place(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST));
            let mut r = RECT::default();
            let _ = GetWindowRect(h, &mut r);
            if m == WM_DPICHANGED {
                let to = *(lp.0 as *const RECT);
                let _ = SetWindowPos(h, None, to.left, to.top, ww, wh, SWP_NOZORDER | SWP_NOACTIVATE);
            } else if (r.right - r.left, r.bottom - r.top) != (ww, wh) {
                let _ = SetWindowPos(h, None, x, y, ww, wh, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            if with(|w| w.pen.as_ref().is_none_or(|p| p.scale != scale)) == Some(true) {
                with(|w| w.renew(scale, [ww, wh]));
                photo(h, scale);
            }
        }
        WM_CLOSE => close(),
        WM_DESTROY => {
            let mine = with(|w| w.hwnd == h);
            if mine == Some(true) {
                WIN.with(|w| w.try_borrow_mut().map(|mut w| *w = None)).ok();
            }
            if mine != Some(false) {
                *PHOTO.lock().unwrap_or_else(|e| e.into_inner()) = None;
            }
            log("window: closed");
        }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}

/// Draws the window without opening it: what `change` makes of it, at this scale.
#[cfg(feature = "dev")]
pub fn picture(facts: Facts, cover: &Image, palette: &crate::scene::Palette, scale: f32, clear: bool, change: impl FnOnce(&mut Panel), note: &str) -> Option<([i32; 2], Vec<u8>)> {
    let skin = facts.prefs.taste.skin(palette, 1);
    let mut v = View::new(facts, clear, skin)?;
    let size = panel::SIZE.map(|s| (s * scale).round() as i32);
    let pen = Pen::new(size, scale).map_err(|e| eprintln!("{e}")).ok()?;
    v.wheel(&pen);
    v.cover(&pen, Some(cover));
    let i = crate::media::decode(crate::gfx::photo()).ok()?;
    let (w, h) = (((368.0 - 28.0) * scale).ceil() as usize, (128.0 * scale).ceil() as usize);
    let mut px = panel::shrink(&i, cut(&i), w, h);
    panel::darken(&mut px, w);
    v.art[1] = pen.picture(&px, w, h);
    change(&mut v.panel);
    v.skin = v.panel.f.prefs.taste.skin(palette, 1);
    v.live = v.goals().into_iter().collect();
    v.list = v.panel.list as u8 as f32;
    (v.note, v.shown) = (note.to_string(), !note.is_empty() as u8 as f32);
    for _ in 0..3 {
        let t = std::time::Instant::now();
        pen.draw(|p| v.draw(p)).map_err(|e| eprintln!("{e}")).ok()?;
        eprintln!("drawn in {:?}", t.elapsed());
    }
    Some((size, pen.pixels().to_vec()))
}
