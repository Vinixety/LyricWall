pub mod adlibs;
pub mod art;
pub mod clock;
pub mod ears;
pub mod find;
pub mod follow;
pub mod learn;
pub mod lyrics;
pub mod panel;
pub mod pause;
pub mod pictures;
pub mod raster;
pub mod scene;
pub mod share;
pub mod sound;
pub mod sounds;
pub mod state;
pub mod study;
pub mod styles;
pub mod tap;
pub mod theme;
pub mod timing;
pub mod ttf;
pub mod unison;
pub mod update;

#[cfg(windows)]
pub mod desktop;
#[cfg(windows)]
pub mod gfx;
#[cfg(windows)]
pub mod install;
#[cfg(windows)]
pub mod listen;
#[cfg(windows)]
pub mod media;
#[cfg(windows)]
pub mod net;
#[cfg(windows)]
pub mod painter;
#[cfg(windows)]
pub mod pen;
#[cfg(windows)]
pub mod still;
#[cfg(windows)]
pub mod tapwin;
#[cfg(windows)]
pub mod text;
#[cfg(windows)]
pub mod window;

use std::sync::OnceLock;
type LogFn = Box<dyn Fn(&str) + Send + Sync>;
pub static LOGGER: OnceLock<LogFn> = OnceLock::new();
/// Writes to the small local log file (see main.rs).
pub fn log(s: &str) {
    if let Some(f) = LOGGER.get() {
        f(s)
    }
}

/// Does the work of a thread that is always there. A mistake in it ends up in the log and
/// the work starts over, instead of closing the whole wallpaper.
pub fn steady(what: &str, mut work: impl FnMut()) {
    let mut wait = 1;
    loop {
        let begin = std::time::Instant::now();
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(&mut work)).is_ok() {
            return;
        }
        if begin.elapsed().as_secs() > 60 {
            wait = 1;
        }
        log(&format!("{what}: starting over"));
        std::thread::sleep(std::time::Duration::from_secs(wait));
        wait = (wait * 2).min(60);
    }
}

/// Test hook: lets this place fail once if the file `fail-NAME.txt` exists.
#[cfg(all(windows, feature = "dev"))]
pub fn trip(name: &str) {
    let Some(d) = std::env::var_os("LOCALAPPDATA") else { return };
    if std::fs::remove_file(std::path::Path::new(&d).join("LyricWall").join(format!("fail-{name}.txt"))).is_ok() {
        if name == "hard" {
            unsafe { std::ptr::write_volatile(std::hint::black_box(8usize) as *mut u32, 1) }
        }
        panic!("on purpose, in {name}");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_mistake_is_not_the_end() {
        let mut n = 0;
        super::steady("test", || {
            n += 1;
            assert!(n > 1);
        });
        assert_eq!(n, 2);
    }
}
