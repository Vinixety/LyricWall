//! Places windows between the desktop wallpaper and the desktop icons.
//!
//! Explorer keeps the icons in a window called SHELLDLL_DefView. After receiving
//! message 0x052C it also makes a "WorkerW" window that sits behind them.
//!  * Older layout: that WorkerW is a top-level window and we go inside it.
//!  * Windows 11 24H2 and later: both live inside "Progman", and we become a
//!    layered sibling directly under the icons and above the WorkerW.

use std::sync::mpsc::{channel, Receiver, Sender};
use windows::core::{w, BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, COLORREF, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, MapWindowPoints, HDC, HMONITOR, MONITORINFO};
use windows::Win32::Globalization::{GetDateFormatEx, GetTimeFormatEx, DATE_MONTHDAY, ENUM_DATE_FORMATS_FLAGS, TIME_NOSECONDS, TIME_NOTIMEMARKER};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    parent: HWND,
    icons: HWND,
    worker: HWND,
    pub raised: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Monitor {
    pub full: [i32; 4],
    pub work: [i32; 4],
}

/// The time and the day in the way and the language that are set in Windows, for example
/// "3:27" and "Sunday, December 20".
pub fn today() -> (String, String) {
    let text = |n: i32, b: &[u16]| String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize]).trim().to_string();
    let date = |flags: ENUM_DATE_FORMATS_FLAGS, form: windows::core::PCWSTR| {
        let mut b = [0u16; 80];
        text(unsafe { GetDateFormatEx(None, flags, None, form, Some(&mut b), None) }, &b)
    };
    let mut b = [0u16; 80];
    let time = text(unsafe { GetTimeFormatEx(None, TIME_NOSECONDS | TIME_NOTIMEMARKER, None, None, Some(&mut b)) }, &b);
    let day = date(DATE_MONTHDAY, windows::core::PCWSTR::null());
    let day = if day.is_empty() { date(Default::default(), w!("d MMMM")) } else { day };
    let mut name = date(Default::default(), w!("dddd"));
    if let Some(c) = name.chars().next() {
        name.replace_range(..c.len_utf8(), &c.to_uppercase().to_string());
    }
    (time, format!("{name}, {day}"))
}

fn child(parent: Option<HWND>, after: Option<HWND>, class: windows::core::PCWSTR) -> HWND {
    unsafe { FindWindowExW(parent, after, class, None).unwrap_or_default() }
}

fn alive(h: HWND) -> bool {
    unsafe { !h.is_invalid() && IsWindow(Some(h)).as_bool() }
}

pub fn find() -> Option<Layer> {
    unsafe {
        let progman = FindWindowW(w!("Progman"), None).ok()?;
        SendMessageTimeoutW(progman, 0x052C, WPARAM(0xD), LPARAM(1), SMTO_NORMAL, 1000, None);
        let raised = GetWindowLongPtrW(progman, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP.0 != 0;
        if raised {
            let icons = child(Some(progman), None, w!("SHELLDLL_DefView"));
            let worker = child(Some(progman), None, w!("WorkerW"));
            return alive(icons).then_some(Layer { parent: progman, icons, worker, raised });
        }
        // Find whichever top-level window holds the icons; the WorkerW we want is
        // the next one behind it.
        unsafe extern "system" fn look(top: HWND, out: LPARAM) -> BOOL {
            let icons = child(Some(top), None, w!("SHELLDLL_DefView"));
            if icons.is_invalid() {
                return true.into();
            }
            *(out.0 as *mut (HWND, HWND)) = (icons, child(None, Some(top), w!("WorkerW")));
            false.into()
        }
        let mut hit = (HWND::default(), HWND::default());
        let _ = EnumWindows(Some(look), LPARAM(&mut hit as *mut _ as isize));
        alive(hit.1).then_some(Layer { parent: hit.1, icons: hit.0, worker: hit.1, raised })
    }
}

impl Layer {
    /// Moves an existing, hidden window into the layer, covering `m`.
    pub fn adopt(&self, hwnd: HWND, m: &Monitor) -> bool {
        unsafe {
            SetWindowLongPtrW(hwnd, GWL_STYLE, (WS_CHILD | WS_CLIPSIBLINGS).0 as isize);
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA);
            if SetParent(hwnd, Some(self.parent)).is_err() {
                return false;
            }
            let mut p = [POINT { x: m.full[0], y: m.full[1] }];
            MapWindowPoints(None, Some(self.parent), &mut p);
            let (w, h) = (m.full[2] - m.full[0], m.full[3] - m.full[1]);
            SetWindowPos(hwnd, Some(self.above()), p[0].x, p[0].y, w, h, SWP_NOACTIVATE).is_ok()
        }
    }

    /// Our windows go right below this one.
    fn above(&self) -> HWND {
        if self.raised { self.icons } else { HWND_TOP }
    }

    /// False if Explorer restarted or threw our windows away. Also repairs the
    /// stacking order, which Explorer sometimes changes with the wallpaper.
    pub fn healthy(&self, ours: &[HWND]) -> bool {
        unsafe {
            if !alive(self.parent) || !alive(self.icons) {
                return false;
            }
            if ours.iter().any(|h| !alive(*h) || GetAncestor(*h, GA_PARENT) != self.parent) {
                return false;
            }
            if self.raised {
                let mut seen = 0;
                let mut h = GetWindow(self.icons, GW_HWNDNEXT).unwrap_or_default();
                while !h.is_invalid() && ours.contains(&h) {
                    seen += 1;
                    h = GetWindow(h, GW_HWNDNEXT).unwrap_or_default();
                }
                if seen != ours.len() {
                    crate::log("desktop: restoring window order");
                    for h in ours {
                        let _ = SetWindowPos(*h, Some(self.icons), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                    }
                }
            }
            true
        }
    }
}

pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn add(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(m, &mut i).as_bool() {
            let r = |r: RECT| [r.left, r.top, r.right, r.bottom];
            (*(out.0 as *mut Vec<Monitor>)).push(Monitor { full: r(i.rcMonitor), work: r(i.rcWork) });
        }
        true.into()
    }
    let mut v: Vec<Monitor> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&mut v as *mut _ as isize));
    }
    v.retain(|m| m.full[2] > m.full[0] && m.full[3] > m.full[1]);
    // Test hook: pretend one screen is two side by side.
    #[cfg(feature = "dev")]
    if let (1, Ok(_)) = (v.len(), std::env::var("LYRICWALL_TEST_SPLIT")) {
        let [l, t, r, b] = v[0].full;
        let mid = (l + r) / 2;
        v = [[l, t, mid, b], [mid, t, r, b]].map(|full| Monitor { full, work: full }).to_vec();
    }
    v.sort_by_key(|m| (m.full[0], m.full[1]));
    v
}

/// An app window that is on screen right now.
#[derive(Clone, Debug, PartialEq)]
pub struct AppWindow {
    pub rect: [i32; 4],
    pub maximised: bool,
    /// Program file name, such as "chrome.exe".
    pub exe: String,
}

/// Looks at the open windows in its own thread, because Windows sometimes takes a while
/// to answer and the picture must not wait for that.
pub struct Lookout {
    ask: Sender<()>,
    found: Receiver<Vec<AppWindow>>,
}

impl Default for Lookout {
    fn default() -> Self {
        let (ask, asked) = channel::<()>();
        let (tx, found) = channel();
        std::thread::spawn(move || {
            crate::steady("windows", || {
                while asked.recv().is_ok() {
                    while asked.try_recv().is_ok() {}
                    if tx.send(apps()).is_err() {
                        return;
                    }
                }
            })
        });
        Lookout { ask, found }
    }
}

impl Lookout {
    pub fn ask(&self) {
        let _ = self.ask.send(());
    }
    /// The newest answer, if there is a new one.
    pub fn answer(&self) -> Option<Vec<AppWindow>> {
        self.found.try_iter().last()
    }
}

/// Every open app window: roughly what Alt+Tab lists, minus minimised ones.
pub fn apps() -> Vec<AppWindow> {
    unsafe extern "system" fn add(h: HWND, out: LPARAM) -> BOOL {
        if let Some(w) = app_window(h) {
            (*(out.0 as *mut Vec<AppWindow>)).push(w);
        }
        true.into()
    }
    let mut v: Vec<AppWindow> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(add), LPARAM(&mut v as *mut _ as isize));
    }
    v
}

unsafe fn app_window(h: HWND) -> Option<AppWindow> {
    if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || GetWindowTextLengthW(h) == 0 {
        return None;
    }
    let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32);
    // Click-through overlays (game recorders, FPS counters) and helper windows are
    // always "open" but are not apps anyone is using.
    if ex.contains(WS_EX_TRANSPARENT) || (!ex.contains(WS_EX_APPWINDOW) && (ex.contains(WS_EX_TOOLWINDOW) || ex.contains(WS_EX_NOACTIVATE))) {
        return None;
    }
    let mut name = [0u16; 64];
    let n = GetClassNameW(h, &mut name) as usize;
    // The desktop, the taskbar, and Start / Search / touch keyboard (CoreWindow).
    let shell = ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Windows.UI.Core.CoreWindow", "XamlExplorerHostIslandWindow"];
    if shell.contains(&String::from_utf16_lossy(&name[..n]).as_str()) {
        return None;
    }
    // Windows on other virtual desktops count as visible but are "cloaked".
    let mut cloak = 0u32;
    let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloak as *mut u32 as *mut _, 4);
    if cloak != 0 {
        return None;
    }
    if ex.contains(WS_EX_LAYERED) {
        let (mut alpha, mut flags) = (255u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
        if GetLayeredWindowAttributes(h, None, Some(&mut alpha), Some(&mut flags)).is_ok() && flags.contains(LWA_ALPHA) && alpha == 0 {
            return None;
        }
    }
    let mut pid = 0;
    GetWindowThreadProcessId(h, Some(&mut pid));
    if pid == GetCurrentProcessId() {
        return None;
    }
    // Without the invisible resize border, which would spill onto the next monitor.
    let mut r = RECT::default();
    if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut RECT as *mut _, 16).is_err() || r == RECT::default() {
        GetWindowRect(h, &mut r).ok()?;
    }
    Some(AppWindow { rect: [r.left, r.top, r.right, r.bottom], maximised: IsZoomed(h).as_bool(), exe: exe_name(pid) })
}

unsafe fn exe_name(pid: u32) -> String {
    let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return "an app".into() };
    let mut b = [0u16; 512];
    let mut n = b.len() as u32;
    let r = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
    let _ = CloseHandle(p);
    let full = String::from_utf16_lossy(&b[..if r.is_ok() { n as usize } else { 0 }]);
    match full.rsplit('\\').next() {
        Some(f) if !f.is_empty() => f.to_string(),
        _ => "an app".into(),
    }
}
