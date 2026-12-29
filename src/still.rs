//! The frozen picture. While the wallpaper is paused there is no graphics card at work, only
//! this plain image in the window, which Windows asks for when it needs it.

use std::ffi::c_void;
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

pub struct Still {
    pub w: u32,
    pub h: u32,
    /// Blue, green, red and an unused byte; the top row first.
    pub px: Vec<u8>,
}

/// The window, its picture, and whether it is painted already.
type Entry = (isize, Arc<Still>, bool);

/// One for every window that is frozen.
static ALL: Mutex<Vec<Entry>> = Mutex::new(Vec::new());

fn all() -> std::sync::MutexGuard<'static, Vec<Entry>> {
    ALL.lock().unwrap_or_else(|e| e.into_inner())
}

/// Shows this picture in the window, or lets go of the one that is there.
pub fn set(window: isize, s: Option<Arc<Still>>) {
    let mut l = all();
    l.retain(|x| x.0 != window);
    if let Some(s) = s {
        l.push((window, s, false));
        drop(l);
        again(window);
    }
}

/// Has the picture painted once more.
pub fn again(window: isize) {
    unsafe {
        let _ = InvalidateRect(Some(HWND(window as *mut _)), None, false);
    }
}

pub fn get(window: isize) -> Option<Arc<Still>> {
    all().iter().find(|x| x.0 == window).map(|x| x.1.clone())
}

/// Whether the window shows its picture by now.
pub fn shown(window: isize) -> bool {
    all().iter().any(|x| x.0 == window && x.2)
}

/// The answer to WM_PAINT.
pub fn paint(h: HWND) {
    let s = get(h.0 as isize);
    unsafe {
        let mut p = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut p);
        if let Some(s) = s {
            let mut r = RECT::default();
            let _ = GetClientRect(h, &mut r);
            let head = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: s.w as i32,
                biHeight: -(s.h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            };
            SetStretchBltMode(dc, HALFTONE);
            let info = BITMAPINFO { bmiHeader: head, ..Default::default() };
            StretchDIBits(dc, 0, 0, r.right, r.bottom, 0, 0, s.w as i32, s.h as i32, Some(s.px.as_ptr() as *const c_void), &info, DIB_RGB_COLORS, SRCCOPY);
        }
        let _ = EndPaint(h, &p);
        all().iter_mut().filter(|x| x.0 == h.0 as isize).for_each(|x| x.2 = true);
    }
}
