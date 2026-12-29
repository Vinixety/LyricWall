//! LyricWall: synced lyrics as a live desktop wallpaper.
#![cfg_attr(not(feature = "dev"), windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    eprintln!("LyricWall only runs on Windows.");
}

#[cfg(windows)]
fn main() {
    app::main()
}

#[cfg(windows)]
mod app {
    use lyricwall::clock::Report;
    use lyricwall::desktop::{self, Layer, Monitor};
    use lyricwall::scene::Style;
    use lyricwall::state::{now, Lyrics, Prefs, Screen, Shared};
    use lyricwall::styles::{seed, Show};
    use lyricwall::theme::{bytes, Taste};
    use lyricwall::install::{Outcome, Place};
    use lyricwall::panel::{Act, Button, Facts};
    use lyricwall::{find, learn, listen, log, lyrics, media, painter, still, tapwin, update, window};
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
    use std::sync::{Arc, Mutex};
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::Foundation::*;
    use windows::Win32::System::Diagnostics::Debug::{SetUnhandledExceptionFilter, EXCEPTION_POINTERS};
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows::Win32::System::LibraryLoader::*;
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use windows::Win32::System::Ole::CF_UNICODETEXT;
    use windows::Win32::System::Registry::*;
    use windows::Win32::System::RemoteDesktop::{WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION};
    use windows::Win32::System::Threading::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT};
    use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
    use windows::Win32::UI::Shell::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    const WM_TRAY: u32 = WM_APP + 1;
    const WM_ADOPTED: u32 = WM_APP + 2;
    const WM_STOPPED: u32 = WM_APP + 3;
    /// Looking for a new version has ended. 1 = tell the user how.
    const WM_UPDATE: u32 = WM_APP + 4;
    /// LyricWall was started once more: open the window. Answers 1.
    const WM_OPEN: u32 = WM_APP + 5;
    const T_HEALTH: usize = 1;
    const T_LAYOUT: usize = 2;
    const T_QUIT: usize = 3;
    const T_QUIET: usize = 4;
    const KEY_STUDY: i32 = 1;

    struct App {
        shared: Arc<Shared>,
        main: HWND,
        layer: Option<Layer>,
        monitors: Vec<Monitor>,
        windows: Vec<HWND>,
        /// Replaced windows, kept until the painter has let go of them.
        retired: Vec<(u64, HWND)>,
        /// The study mode shortcut works (no other program uses it).
        key: bool,
    }

    /// How the last look for a new version ended.
    static LOOKED: Mutex<Option<Result<Outcome, String>>> = Mutex::new(None);
    /// The user clicked "Check for updates" and waits for an answer.
    static ASKED: AtomicBool = AtomicBool::new(false);
    /// Start the version in LyricWall's folder once this one has stopped.
    /// 2 = the user asked for it and waits for an answer.
    static HAND_OVER: AtomicU32 = AtomicU32::new(0);

    /// Explorer broadcasts this message after (re)starting.
    static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
    thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

    fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
        APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
    }

    // ------------------------------------------------------------ files

    fn folder() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let d = base.join("LyricWall");
        let _ = std::fs::create_dir_all(&d);
        d
    }

    fn load() -> Prefs {
        let t = std::fs::read_to_string(folder().join("settings.txt")).unwrap_or_default();
        let get = |k: &str| t.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=')).map(|v| v.trim().to_string());
        let yes = |k: &str| get(k).as_deref() != Some("no");
        let show = get("show").and_then(|v| Style::ALL.into_iter().find(|s| s.key() == v)).map_or(Show::All, Show::Only);
        let off = get("offset").and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(0.0);
        let on = |k: &str| get(k).as_deref() == Some("yes");
        Prefs {
            show,
            offset: off.clamp(-10.0, 10.0),
            guess: yes("guess_timing"),
            start_set: on("start_set"),
            hear: yes("hear"),
            study: on("study"),
            update: yes("update"),
            share: yes("share"),
            pause: yes("freeze"),
            taste: Taste::read(get),
        }
    }

    /// The demo leaves the saved settings alone.
    static DEMO: AtomicBool = AtomicBool::new(false);

    fn save(p: Prefs) {
        if DEMO.load(Relaxed) {
            return;
        }
        let show = match p.show {
            Show::All => "all",
            Show::Only(s) => s.key(),
        };
        let yes = |b: bool| if b { "yes" } else { "no" };
        let mut t = format!("show={show}\noffset={:.1}\n", p.offset);
        for (k, v) in [("guess_timing", p.guess), ("start_set", p.start_set), ("hear", p.hear), ("study", p.study), ("update", p.update), ("share", p.share), ("freeze", p.pause)] {
            t += &format!("{k}={}\n", yes(v));
        }
        t += &p.taste.write();
        let _ = std::fs::write(folder().join("settings.txt"), t);
    }

    fn start_log() {
        // The one before tells what happened if LyricWall had to be started again.
        let _ = std::fs::rename(folder().join("log.txt"), folder().join("log-before.txt"));
        let f = std::fs::File::create(folder().join("log.txt")).ok();
        let f = Mutex::new((f, 0));
        let _ = lyricwall::LOGGER.set(Box::new(move |s| {
            #[cfg(feature = "dev")]
            eprintln!("[{:7.2}] {s}", now());
            let mut g = f.lock().unwrap_or_else(|e| e.into_inner());
            g.1 += 1;
            if g.1 < 5000 {
                if let Some(f) = &mut g.0 {
                    let _ = writeln!(f, "[{:9.2}] {s}", now());
                }
            }
        }));
    }

    /// What went wrong goes to the log, with the place in the program.
    fn watch_out() {
        std::panic::set_hook(Box::new(|p| {
            let what = p.payload();
            let what = what.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| what.downcast_ref::<String>().cloned()).unwrap_or_default();
            log(&format!("ERROR at {}: {what}", p.location().map(|l| l.to_string()).unwrap_or_default()));
        }));
        unsafe {
            SetUnhandledExceptionFilter(Some(crashed));
        }
    }

    /// The last thing that runs when Windows ends LyricWall because of an error, for
    /// example in a graphics driver. Starts it again, unless it had only just started.
    unsafe extern "system" fn crashed(e: *const EXCEPTION_POINTERS) -> i32 {
        static ONCE: AtomicU32 = AtomicU32::new(0);
        if ONCE.swap(1, Relaxed) == 0 {
            let r = &*(*e).ExceptionRecord;
            // Where it happened: in which file, and how far into it.
            let mut m = HMODULE::default();
            let at = r.ExceptionAddress as usize;
            let _ = GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, PCWSTR(at as *const u16), &mut m);
            let mut b = [0u16; 512];
            let n = GetModuleFileNameW(Some(m), &mut b) as usize;
            let file = String::from_utf16_lossy(&b[..n]);
            let file = file.rsplit('\\').next().unwrap_or_default();
            log(&format!("CRASH {:#x} in {file} at {:#x}, thread {}", r.ExceptionCode.0, at.wrapping_sub(m.0 as usize), GetCurrentThreadId()));
            if now() > 60.0 && !DEMO.load(Relaxed) {
                if let Ok(me) = std::env::current_exe() {
                    if std::process::Command::new(me).arg("--again").spawn().is_ok() {
                        // Make room for it at once.
                        let _ = TerminateProcess(GetCurrentProcess(), 1);
                    }
                }
            }
        }
        0 // let Windows go on as usual
    }

    // ------------------------------------------------------------ start with Windows

    const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    const NAME: PCWSTR = w!("LyricWall");

    /// What Windows starts when the user signs in, if LyricWall is part of it.
    fn started() -> Option<String> {
        let (mut b, mut n) = ([0u16; 1024], 2048u32);
        unsafe {
            RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as *mut c_void), Some(&mut n)).ok().ok()?;
        }
        Some(String::from_utf16_lossy(&b[..(n as usize / 2).min(1024)]).trim_end_matches('\0').to_string())
    }

    fn autostart() -> bool {
        started().is_some()
    }

    /// The copy that Windows starts. It has a fixed place, so that the download can be
    /// moved or deleted.
    fn home() -> PathBuf {
        Place(folder()).home()
    }

    fn is_me(p: &std::path::Path) -> bool {
        std::env::current_exe().is_ok_and(|me| me.to_string_lossy().eq_ignore_ascii_case(&p.to_string_lossy()))
    }

    /// Puts this version in its fixed place. Returns the file Windows should start.
    fn settle() -> Option<PathBuf> {
        let (me, home) = (std::env::current_exe().ok()?, home());
        if is_me(&home) {
            return Some(home);
        }
        let mine = std::fs::read(&me).ok()?;
        for wait in [0, 300, 1000] {
            // A version that has just quit can hold on to its file for a moment.
            std::thread::sleep(std::time::Duration::from_millis(wait));
            if std::fs::read(&home).is_ok_and(|b| b == mine) || std::fs::write(&home, &mine).is_ok() {
                Place(folder()).set_installed(update::mine());
                return Some(home);
            }
        }
        log("start with Windows: could not make a copy, using this file");
        // Opened from inside a zip file: this file is about to disappear.
        (!me.starts_with(std::env::temp_dir())).then_some(me)
    }

    fn set_autostart(on: bool) {
        unsafe {
            if on {
                let Some(p) = settle() else { return };
                let v: Vec<u16> = format!("\"{}\" --quiet", p.display()).encode_utf16().chain([0]).collect();
                let r = RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(v.as_ptr() as *const c_void), v.len() as u32 * 2);
                log(&format!("start with Windows: on ({r:?})"));
            } else {
                let r = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME);
                log(&format!("start with Windows: off ({r:?})"));
                if !is_me(&home()) {
                    let _ = std::fs::remove_file(home());
                }
            }
        }
    }

    /// Switches "Start with Windows" on the very first time. After that it only makes
    /// sure that the version opened last is the one that starts.
    fn refresh_autostart(p: &mut Prefs) {
        if !p.start_set {
            set_autostart(true);
            if autostart() {
                p.start_set = true;
                save(*p);
            }
        // Up to version 2.2 it was started without --quiet, which opens the window now.
        } else if started().is_some_and(|s| !is_me(&home()) || !s.ends_with("--quiet")) {
            set_autostart(true);
        }
    }

    // ------------------------------------------------------------ updating

    /// An old download was opened although a newer version is installed: start that one.
    fn newer_at_home() -> bool {
        let p = Place(folder());
        !is_me(&p.home()) && p.installed().is_some_and(|v| v > update::mine()) && std::process::Command::new(p.home()).args(std::env::args_os().skip(1)).spawn().is_ok()
    }

    /// Once a day, or when asked, looks for a new version and puts it in place.
    fn look_for_update(main: HWND, asked: bool) {
        static BUSY: AtomicBool = AtomicBool::new(false);
        ASKED.fetch_or(asked, Relaxed);
        if BUSY.swap(true, Relaxed) {
            return;
        }
        let main = main.0 as isize;
        std::thread::spawn(move || {
            let p = Place(folder());
            let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            if ASKED.load(Relaxed) || p.due(unix) {
                let r = p.check();
                match &r {
                    Err(e) => log(&format!("update: {e}")),
                    Ok(_) => p.looked(unix),
                }
                *LOOKED.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
                let asked = ASKED.swap(false, Relaxed);
                unsafe {
                    let _ = PostMessageW(Some(HWND(main as *mut _)), WM_UPDATE, WPARAM(asked as usize), LPARAM(0));
                }
            }
            BUSY.store(false, Relaxed);
        });
    }

    /// Restarts as the new version when nobody would notice.
    fn change_over(main: HWND, at_once: bool) {
        let quiet = with(|a| {
            let s = a.shared.lock();
            !s.active && !s.visible && !window::is_open()
        });
        if at_once || quiet == Some(true) {
            HAND_OVER.store(1 + at_once as u32, Relaxed);
            quit(main);
        }
    }

    /// What became of the LyricWall that was already running.
    enum Other {
        /// It has quit, so this one can go on.
        Gone,
        /// It is the same version. Its (hidden) main window, and its process.
        Same(HWND, u32),
        Stuck,
    }

    /// Another LyricWall is running. If it is a different version, ask it to quit and wait
    /// until it has.
    unsafe fn take_over() -> Other {
        // It may still be starting itself, for example right after signing in.
        let mut found = None;
        for _ in 0..40 {
            found = FindWindowW(w!("LyricWallMain"), None).ok();
            if found.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        let Some(other) = found else { return Other::Stuck };
        let mut pid = 0;
        GetWindowThreadProcessId(other, Some(&mut pid));
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, false, pid) else { return Other::Stuck };
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let read = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, windows::core::PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let theirs = PathBuf::from(String::from_utf16_lossy(&b[..if read { n as usize } else { 0 }]));
        // The installed copy is just as good if it is this version.
        let installed = Place(folder());
        let copy = installed.installed() == Some(update::mine()) && theirs.to_string_lossy().eq_ignore_ascii_case(&installed.home().to_string_lossy());
        let mut state = Other::Same(other, pid);
        if read && !is_me(&theirs) && !copy {
            let _ = PostMessageW(Some(other), WM_CLOSE, WPARAM(0), LPARAM(0));
            state = if WaitForSingleObject(p, 8000) == WAIT_OBJECT_0 { Other::Gone } else { Other::Stuck };
        }
        let _ = CloseHandle(p);
        state
    }

    // ------------------------------------------------------------ wallpaper windows

    impl App {
        /// Makes sure there is one healthy window per monitor.
        fn check(&mut self) {
            let mons = desktop::monitors();
            let fine = self.layer.is_some_and(|l| l.healthy(&self.windows)) && mons == self.monitors;
            if fine || mons.is_empty() {
                return;
            }
            let layer = desktop::find();
            let mut wins = Vec::new();
            if let Some(l) = &layer {
                for m in &mons {
                    if let Some(h) = make_window() {
                        if l.adopt(h, m) {
                            wins.push(h);
                        } else {
                            log(&format!("desktop: could not join ({})", windows::core::Error::from_thread()));
                            unsafe {
                                let _ = DestroyWindow(h);
                            }
                        }
                    }
                }
            }
            if wins.len() != mons.len() {
                for h in wins.drain(..) {
                    unsafe {
                        let _ = DestroyWindow(h);
                    }
                }
                if self.layer.is_some() || self.windows.is_empty() {
                    log("desktop: not ready, will try again");
                }
                self.layer = None;
            } else {
                self.layer = layer;
                log(&format!("desktop: {} monitor(s), {} layout", mons.len(), if layer.unwrap().raised { "24H2+" } else { "classic" }));
            }
            self.monitors = if self.layer.is_some() { mons } else { vec![] };
            let screens = wins
                .iter()
                .zip(&self.monitors)
                .map(|(h, m)| Screen {
                    hwnd: h.0 as isize,
                    full: m.full,
                    work: m.work,
                    size: ((m.full[2] - m.full[0]) as u32, (m.full[3] - m.full[1]) as u32),
                })
                .collect();
            let id = self.shared.edit(|s| {
                s.screens = screens;
                s.screens_id += 1;
                s.screens_id
            });
            let old = std::mem::replace(&mut self.windows, wins);
            self.retired.extend(old.into_iter().map(|h| (id, h)));
        }
    }

    fn make_window() -> Option<HWND> {
        unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("LyricWallScreen"), w!("LyricWall"), WS_POPUP, 0, 0, 16, 16, None, None, Some(instance()), None,
            )
            .ok()
        }
    }

    fn instance() -> HINSTANCE {
        unsafe { GetModuleHandleW(None).unwrap_or_default().into() }
    }

    unsafe extern "system" fn screen_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match m {
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                still::paint(h);
                LRESULT(0)
            }
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            _ => DefWindowProcW(h, m, w, l),
        }
    }

    // ------------------------------------------------------------ tray

    fn tray(main: HWND, add: bool) {
        unsafe {
            let mut n = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: main,
                uID: 1,
                uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
                uCallbackMessage: WM_TRAY,
                ..Default::default()
            };
            n.hIcon = LoadIconW(Some(instance()), PCWSTR(1 as *const u16))
                .or_else(|_| LoadIconW(None, IDI_APPLICATION))
                .unwrap_or_default();
            for (d, s) in n.szTip.iter_mut().zip("LyricWall".encode_utf16()) {
                *d = s;
            }
            let _ = Shell_NotifyIconW(if add { NIM_ADD } else { NIM_DELETE }, &n);
        }
    }

    /// A short message next to the clock. Only used to answer something the user clicked.
    fn say(main: HWND, text: &str) {
        let mut n = NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: main, uID: 1, uFlags: NIF_INFO, dwInfoFlags: NIIF_INFO, ..Default::default() };
        for (d, s) in n.szInfoTitle.iter_mut().zip("LyricWall".encode_utf16()) {
            *d = s;
        }
        for (d, s) in n.szInfo.iter_mut().take(250).zip(text.encode_utf16()) {
            *d = s;
        }
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &n);
        }
    }

    /// Answers something the user clicked: in the window, or next to the clock.
    fn tell(main: HWND, text: &str) {
        if !window::say(text) {
            say(main, text);
        }
    }

    // ------------------------------------------------------------ the window

    fn open(main: HWND, note: &str) {
        if let Some(shared) = with(|a| a.shared.clone()) {
            window::open(window::Hooks { facts: Box::new(facts), act: Box::new(move |a| act(main, a)), shared }, note);
        }
    }

    /// What the window shows.
    fn facts() -> Option<Facts> {
        let autostart = autostart();
        with(|a| {
            let s = a.shared.lock();
            let paused = s.paused_by.as_ref().filter(|_| !s.active).map(|a| format!("Paused while {a} fills the screen"));
            let status = match s.lyrics {
                _ if !s.present => "Play something to begin",
                _ if paused.is_some() => paused.as_ref().unwrap(),
                Lyrics::Idle | Lyrics::Searching => "Looking for lyrics\u{2026}",
                Lyrics::WordSync => "Words timed one by one",
                Lyrics::Learned => "Words timed by listening",
                Lyrics::LineSync => "Timed line by line",
                Lyrics::OtherVersion => "From another version, timing may be off",
                Lyrics::Guessed => "Lyrics without times, timing is a guess",
                Lyrics::Untimed => "Only the words were found, without times",
                Lyrics::Missing => "No lyrics yet. Copy some, then Paste lyrics",
                Lyrics::Offline => "Could not reach the lyrics database",
            }
            .to_string();
            Facts {
                prefs: s.prefs,
                autostart,
                title: if s.present { s.title.clone() } else { "Waiting for Spotify".into() },
                artist: if s.present { s.artist.clone() } else { String::new() },
                status,
                present: s.present,
                playing: s.clock.playing(),
                credit: s.song.credit.as_ref().filter(|_| s.present).map(|c| c.name.clone()),
                tappable: s.present && !s.lines.is_empty() && (cfg!(feature = "dev") || !DEMO.load(Relaxed)),
                learned: s.present && s.lyrics == Lyrics::Learned,
                key: a.key,
                album: [bytes(s.palette.flow[0]), bytes(s.palette.trio[0])],
                checking: ASKED.load(Relaxed),
            }
        })
    }

    /// Changes a setting and remembers it.
    fn edit(f: impl FnOnce(&mut Prefs)) {
        with(|a| {
            let p = a.shared.edit(|s| {
                f(&mut s.prefs);
                s.prefs.offset = ((s.prefs.offset * 10.0).round() / 10.0).clamp(-10.0, 10.0);
                s.prefs
            });
            save(p);
        });
    }

    fn show_file(p: &std::path::Path) {
        unsafe {
            ShellExecuteW(None, w!("open"), &HSTRING::from(p.as_os_str()), None, None, SW_SHOWNORMAL);
        }
    }

    /// The text that was copied last. Only read when "Paste lyrics" is clicked.
    fn copied(main: HWND) -> Option<String> {
        unsafe {
            // Another app may have it open for a moment.
            (0..10).find(|_| OpenClipboard(Some(main)).is_ok() || { std::thread::sleep(std::time::Duration::from_millis(20)); false })?;
            let text = GetClipboardData(CF_UNICODETEXT.0 as u32).ok().and_then(|h| {
                let h = HGLOBAL(h.0);
                let p = GlobalLock(h) as *const u16;
                if p.is_null() {
                    return None;
                }
                let all = std::slice::from_raw_parts(p, GlobalSize(h) / 2);
                let t = String::from_utf16_lossy(&all[..all.iter().position(|c| *c == 0).unwrap_or(all.len())]);
                let _ = GlobalUnlock(h);
                Some(t)
            });
            let _ = CloseClipboard();
            text
        }
    }

    /// Makes the copied text the lyrics of the song that is playing. Returns what to tell the user.
    fn paste(main: HWND) -> String {
        if DEMO.load(Relaxed) && !cfg!(feature = "dev") {
            return "The demo keeps its own lyrics.".into();
        }
        let Some((title, artist)) = with(|a| {
            let s = a.shared.lock();
            s.present.then(|| (s.title.clone(), s.artist.clone()))
        })
        .flatten() else {
            return "Play the song first, then paste its lyrics.".into();
        };
        let Some(text) = copied(main).and_then(|t| lyrics::pasted(&t)) else {
            return "Copy the words of this song first, then click Paste lyrics.".into();
        };
        let d = folder().join("lyrics");
        let file = d.join(find::file_name(&title, &artist));
        // What was there before is kept under another name.
        let save = || {
            std::fs::create_dir_all(&d)?;
            if file.exists() && std::fs::read(&file)? != text.as_bytes() {
                let free = (1..).map(|n| file.with_extension(format!("old{n}"))).find(|f| !f.exists());
                std::fs::rename(&file, free.unwrap_or_default())?;
            }
            std::fs::write(&file, &text)
        };
        if let Err(e) = save() {
            log(&format!("lyrics could not be saved: {e}"));
            return "The lyrics could not be saved.".into();
        }
        log(&format!("lyrics pasted for {artist} - {title}"));
        with(|a| a.shared.edit(|s| s.reload += 1));
        format!("These are now the lyrics of \u{201c}{title}\u{201d}.")
    }

    /// Does what was clicked in the window.
    fn act(main: HWND, a: Act) {
        match a {
            Act::Prefs(p, true) => edit(|old| *old = Prefs { start_set: old.start_set, ..p }),
            Act::Prefs(p, false) => {
                with(|a| a.shared.edit(|s| s.prefs = Prefs { start_set: s.prefs.start_set, ..p }));
            }
            Act::Autostart(on) => set_autostart(on),
            Act::Song(b) if DEMO.load(Relaxed) => {
                with(|a| {
                    a.shared.edit(|s| {
                        let (position, playing) = (s.clock.position(now()), s.clock.playing());
                        let position = if b == Button::Play { position } else { 0.0 };
                        s.clock.update(Report { position, reported_at: Some(now()), stamp: (now() * 1e3) as i64, playing: playing != (b == Button::Play), duration: s.duration }, now());
                    })
                });
            }
            Act::Song(b) => media::press(b),
            Act::Tap => {
                if let Some(shared) = with(|a| a.shared.clone()) {
                    let s = shared.clone();
                    let seek: Box<dyn Fn(f64)> = if DEMO.load(Relaxed) {
                        Box::new(move |to| {
                            s.edit(|s| {
                                let r = Report { position: to, reported_at: Some(now()), stamp: (now() * 1e3) as i64, playing: true, duration: s.duration };
                                s.clock.update(r, now());
                            })
                        })
                    } else {
                        Box::new(move |to| media::seek(&s, to))
                    };
                    tapwin::open(&shared, folder().join("lyrics"), seek);
                }
            }
            Act::Again => {
                with(|a| {
                    let (title, artist) = {
                        let s = a.shared.lock();
                        (s.title.clone(), s.artist.clone())
                    };
                    learn::forget(&folder().join("times"), &title, &artist);
                    a.shared.edit(|s| s.reload += 1);
                });
                tell(main, "LyricWall listens to this song again and learns its timing.");
            }
            Act::Thanks(person) => {
                let to = with(|a| a.shared.lock().song.credit.clone()).flatten().map(|c| if person { c.person } else { c.song });
                // Never open anything but Unison's own pages.
                if let Some(to) = to.filter(|t| t.starts_with("https://unison.betterlyrics.org")) {
                    unsafe {
                        ShellExecuteW(None, w!("open"), &HSTRING::from(to), None, None, SW_SHOWNORMAL);
                    }
                }
            }
            Act::Check => look_for_update(main, true),
            Act::Paste => {
                let answer = paste(main);
                tell(main, &answer);
            }
            Act::Own => {
                let d = folder().join("lyrics");
                let _ = std::fs::create_dir_all(&d);
                show_file(&d);
            }
            Act::Log => show_file(&folder().join("log.txt")),
            Act::Quit => {
                window::close();
                quit(main);
            }
            Act::Small | Act::Close => {}
        }
    }

    /// Test hook: things to click, by number.
    #[cfg(feature = "dev")]
    fn poke(main: HWND, id: usize) {
        match id {
            10 => edit(|p| p.show = Show::All),
            20 => edit(|p| p.offset += 0.1),
            21 => edit(|p| p.offset -= 0.1),
            22 => edit(|p| p.offset = 0.0),
            23 => act(main, Act::Tap),
            24 => edit(|p| p.guess = !p.guess),
            25 => act(main, Act::Again),
            26 => act(main, Act::Paste),
            30 => act(main, Act::Autostart(!autostart())),
            33 => edit(|p| p.study = !p.study),
            34 => edit(|p| p.hear = !p.hear),
            35 => edit(|p| p.update = !p.update),
            36 => act(main, Act::Check),
            37 => edit(|p| p.share = !p.share),
            40 => act(main, Act::Quit),
            50 => open(main, ""),
            51 => window::close(),
            _ if (100..100 + Style::ALL.len()).contains(&id) => edit(|p| p.show = Show::Only(Style::ALL[id - 100])),
            _ => {}
        }
    }

    fn quit(main: HWND) {
        with(|a| a.shared.edit(|s| s.quit = true));
        unsafe {
            SetTimer(Some(main), T_QUIT, 3000, None); // in case the painter is stuck
        }
    }

    unsafe extern "system" fn main_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match m {
            WM_TRAY => {
                if matches!(l.0 as u32 & 0xffff, WM_RBUTTONUP | WM_LBUTTONUP) {
                    open(h, "");
                }
            }
            WM_OPEN => {
                open(h, "");
                return LRESULT(1);
            }
            WM_TIMER if w.0 == T_QUIT => PostQuitMessage(0),
            WM_STOPPED => PostQuitMessage(0),
            WM_HOTKEY if w.0 as i32 == KEY_STUDY => edit(|p| p.study = !p.study),
            WM_UPDATE => {
                let r = LOOKED.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let asked = w.0 == 1;
                match r {
                    Some(Ok(Outcome::Ready(_))) => change_over(h, asked),
                    Some(Ok(Outcome::Newest)) if asked => tell(h, &format!("You have the newest version ({}).", env!("CARGO_PKG_VERSION"))),
                    Some(Err(e)) if asked => tell(h, &format!("Could not update: {e}.")),
                    _ => {}
                }
            }
            WM_TIMER if w.0 == T_QUIET => {
                SetTimer(Some(h), T_QUIET, 60_000, None);
                if with(|a| a.shared.lock().prefs.update) == Some(true) && (cfg!(feature = "dev") || !DEMO.load(Relaxed)) {
                    let ready = matches!(*LOOKED.lock().unwrap_or_else(|e| e.into_inner()), Some(Ok(Outcome::Ready(_))));
                    if ready {
                        change_over(h, false);
                    } else {
                        look_for_update(h, false);
                    }
                }
            }
            WM_TIMER => {
                if w.0 == T_LAYOUT {
                    let _ = KillTimer(Some(h), T_LAYOUT);
                }
                with(|a| a.check());
            }
            WM_ADOPTED => {
                with(|a| {
                    a.retired.retain(|(id, win)| {
                        let done = *id <= w.0 as u64;
                        if done {
                            let _ = DestroyWindow(*win);
                        }
                        !done
                    })
                });
            }
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                // These come in bursts; act once things settle down.
                SetTimer(Some(h), T_LAYOUT, 700, None);
            }
            WM_WTSSESSION_CHANGE => {
                let lock = match w.0 as u32 {
                    WTS_SESSION_LOCK | WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT => Some(true),
                    WTS_SESSION_UNLOCK | WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT => Some(false),
                    _ => None,
                };
                if let Some(v) = lock {
                    with(|a| a.shared.edit(|s| s.locked = v));
                }
            }
            WM_CLOSE => quit(h),
            #[cfg(feature = "dev")]
            WM_COMMAND => poke(h, w.0),
            _ => {
                if m != 0 && m == TASKBAR_CREATED.load(Relaxed) {
                    log("Explorer restarted");
                    tray(h, true);
                    SetTimer(Some(h), T_LAYOUT, 700, None);
                }
                return DefWindowProcW(h, m, w, l);
            }
        }
        LRESULT(0)
    }

    // ------------------------------------------------------------ demo

    /// `LyricWall.exe --demo` shows all styles without needing Spotify.
    fn demo(shared: &Arc<Shared>) {
        const LENGTH: f64 = 76.0;
        let song = lyrics::parse_lrc(include_str!("../tests/data/demo.lrc"), LENGTH).unwrap();
        let full = lyrics::with_title(Some(&song), "LyricWall", "Demo", LENGTH);
        let s = shared.clone();
        #[cfg(feature = "dev")]
        if let Ok(length) = std::env::var("LYRICWALL_TEST_SONG") {
            return test_song(s, length.parse().unwrap());
        }
        std::thread::spawn(move || loop {
            s.edit(|s| {
                s.track += 1;
                s.title = "LyricWall".into();
                s.artist = "Demo".into();
                s.present = true;
                s.lyrics = Lyrics::LineSync;
                s.duration = LENGTH;
                s.lines = Arc::new(song.lines.iter().map(|l| l.text()).collect());
                s.set_song(full.clone());
                s.seed = seed("LyricWall", "Demo").wrapping_add(s.track as u32);
                s.paint(lyricwall::art::invented(s.seed), s.art_id + 1, None, s.track);
                s.clock.new_track(Report { position: 0.0, reported_at: Some(now()), stamp: s.track as i64, playing: true, duration: LENGTH }, now());
            });
            #[cfg(feature = "dev")]
            if std::env::var("LYRICWALL_TEST_PAUSE").is_ok_and(|v| v == "gone") {
                std::thread::sleep(std::time::Duration::from_secs(8));
                s.edit(|s| s.clock.update(Report { position: 8.0, reported_at: None, stamp: 0, playing: false, duration: LENGTH }, now()));
                std::thread::sleep(std::time::Duration::from_secs(8));
                s.edit(|s| s.present = false);
                std::thread::sleep(std::time::Duration::from_secs(600));
            }
            #[cfg(feature = "dev")]
            if std::env::var("LYRICWALL_TEST_PAUSE").is_ok() {
                for (wait, playing) in [(6, false), (16, true)] {
                    std::thread::sleep(std::time::Duration::from_secs(wait));
                    s.edit(|s| s.clock.update(Report { position: 0.0, reported_at: None, stamp: s.track as i64, playing, duration: LENGTH }, now()));
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(LENGTH as u64 - 1));
        });
    }

    /// Plays a song of the given length twice; the lyrics come from the test server and the
    /// sound from a stand-in for Windows' sound service, which reads the starting time.
    #[cfg(feature = "dev")]
    fn test_song(s: Arc<Shared>, length: f64) {
        use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
        std::thread::spawn(move || {
            for round in 0..3 {
                let (mut c, mut f) = (0i64, 0i64);
                unsafe {
                    let _ = QueryPerformanceCounter(&mut c);
                    let _ = QueryPerformanceFrequency(&mut f);
                }
                let _ = std::fs::write(folder().join("test-start.txt"), format!("{:.6}", c as f64 / f as f64));
                s.edit(|s| {
                    let r = Report { position: 0.0, reported_at: Some(now()), stamp: round, playing: true, duration: length };
                    if round == 0 {
                        (s.track, s.title, s.artist, s.present, s.duration) = (1, "LyricWall".into(), "Demo".into(), true, length);
                        s.lyrics = Lyrics::Searching;
                        s.seed = seed("LyricWall", "Demo");
                        s.set_song(lyrics::with_title(None, "LyricWall", "Demo", length));
                        s.clock.new_track(r, now());
                    } else {
                        s.clock.update(r, now());
                    }
                });
                std::thread::sleep(std::time::Duration::from_secs_f64(length));
            }
        });
    }

    pub fn main() {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let given = |s: &str| std::env::args().any(|a| a == s);
            let (is_demo, updated, again) = (given("--demo"), given("--updated"), given("--again"));
            if !is_demo && !updated && !again && newer_at_home() {
                return;
            }
            let mut one = CreateMutexW(None, false, w!("LyricWall.single"));
            let mut running = GetLastError() == ERROR_ALREADY_EXISTS;
            for _ in 0..if updated || again { 40 } else { 0 } {
                // The version before is just closing.
                if !running {
                    break;
                }
                if let Ok(o) = one {
                    let _ = CloseHandle(o);
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
                one = CreateMutexW(None, false, w!("LyricWall.single"));
                running = GetLastError() == ERROR_ALREADY_EXISTS;
            }
            // Started by hand, not by Windows or by LyricWall itself.
            let by_hand = !given("--quiet") && !updated && !again;
            let replaced = match running.then(|| take_over()) {
                None => false,
                Some(Other::Gone) => true,
                Some(Other::Same(..)) if !by_hand => return,
                Some(Other::Same(main, pid)) => {
                    // The one that runs opens its window.
                    let _ = AllowSetForegroundWindow(pid);
                    let mut answer = 0;
                    SendMessageTimeoutW(main, WM_OPEN, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 5000, Some(&mut answer));
                    if answer != 1 {
                        MessageBoxW(None, w!("LyricWall is already running. Look for its icon near the clock."), w!("LyricWall"), MB_ICONINFORMATION);
                    }
                    return;
                }
                Some(Other::Stuck) => {
                    MessageBoxW(None, w!("Another LyricWall is running and does not answer. Please restart the computer."), w!("LyricWall"), MB_ICONINFORMATION);
                    return;
                }
            };
            start_log();
            watch_out();
            if again {
                log("started again after an error, see log-before.txt");
            }
            TASKBAR_CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Relaxed);
            log(concat!("LyricWall ", env!("CARGO_PKG_VERSION")));
            if replaced {
                log("took over from the copy that was running");
            }
            let mut prefs = load();
            if is_demo {
                DEMO.store(true, Relaxed);
                prefs.show = Show::All;
            }
            if !is_demo {
                refresh_autostart(&mut prefs);
            }
            let shared = Shared::new(prefs);

            for (name, f) in [(w!("LyricWallMain"), main_proc as unsafe extern "system" fn(_, _, _, _) -> _), (w!("LyricWallScreen"), screen_proc)] {
                RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(f), hInstance: instance(), lpszClassName: name, ..Default::default() });
            }
            // An ordinary (never shown) window, because message-only windows do not
            // hear about display changes or Explorer restarts.
            let Ok(main) = CreateWindowExW(WS_EX_TOOLWINDOW, w!("LyricWallMain"), w!("LyricWall"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance()), None)
            else {
                return;
            };
            let _ = WTSRegisterSessionNotification(main, NOTIFY_FOR_THIS_SESSION);
            APP.with(|a| {
                *a.borrow_mut() = Some(App {
                    shared: shared.clone(),
                    main,
                    layer: None,
                    monitors: vec![],
                    windows: vec![],
                    retired: vec![],
                    key: RegisterHotKey(Some(main), KEY_STUDY, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 'S' as u32).is_ok(),
                })
            });
            if with(|a| a.key) == Some(false) {
                log("study mode: another program already uses Ctrl+Alt+S");
            }
            tray(main, true);
            with(|a| a.check());
            SetTimer(Some(main), T_HEALTH, 2000, None);
            // Not right after signing in: Windows has enough to do then.
            SetTimer(Some(main), T_QUIET, 45_000, None);

            let addr = main.0 as isize;
            let post = move |msg: u32, w: u64| {
                let _ = PostMessageW(Some(HWND(addr as *mut _)), msg, WPARAM(w as usize), LPARAM(0));
            };
            let live = std::sync::Arc::new(learn::Live::default());
            let (s, l) = (shared.clone(), live.clone());
            std::thread::spawn(move || {
                // A new version, or a new start after an error, brings the picture back.
                let mut before = updated || again;
                lyricwall::steady("painter", || painter::run(s.clone(), l.clone(), std::mem::replace(&mut before, true), |id| post(WM_ADOPTED, id)));
                post(WM_STOPPED, 0);
            });
            if is_demo {
                demo(&shared);
                #[cfg(feature = "dev")]
                listen::start(shared.clone(), listen::learner(shared.clone(), live, folder().join("times")));
                #[cfg(feature = "dev")]
                if std::env::var("LYRICWALL_TEST_PORT").is_ok() {
                    std::thread::sleep(std::time::Duration::from_millis(300));
                    media::lyrics_only(&shared, 1, "LyricWall", "Demo");
                }
            } else {
                media::start(shared.clone());
                listen::start(shared.clone(), listen::learner(shared.clone(), live, folder().join("times")));
            }
            if updated {
                // This version runs, so the one before is no longer needed.
                std::thread::spawn(|| {
                    std::thread::sleep(std::time::Duration::from_secs(20));
                    Place(folder()).tidy();
                });
            }

            if by_hand {
                open(main, "");
            } else if given("--tell") {
                open(main, concat!("LyricWall is now version ", env!("CARGO_PKG_VERSION"), "."));
            }

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            window::close();
            with(|a| {
                tray(a.main, false);
                let _ = UnregisterHotKey(Some(a.main), KEY_STUDY);
                for h in a.windows.drain(..).chain(a.retired.drain(..).map(|r| r.1)) {
                    let _ = DestroyWindow(h);
                }
            });
            log("bye");
            if HAND_OVER.load(Relaxed) > 0 {
                if let Ok(o) = one {
                    let _ = CloseHandle(o);
                }
                Place(folder()).hand_over(HAND_OVER.load(Relaxed) == 2);
            }
        }
    }
}
