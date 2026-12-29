pub mod art;
pub mod clock;
pub mod find;
pub mod lyrics;
pub mod pause;
pub mod pictures;
pub mod raster;
pub mod scene;
pub mod styles;
pub mod tap;

#[cfg(windows)]
pub mod desktop;
#[cfg(windows)]
pub mod gfx;
#[cfg(windows)]
pub mod media;
#[cfg(windows)]
pub mod net;
#[cfg(windows)]
pub mod painter;
#[cfg(windows)]
pub mod state;
#[cfg(windows)]
pub mod tapwin;
#[cfg(windows)]
pub mod text;

use std::sync::OnceLock;
type LogFn = Box<dyn Fn(&str) + Send + Sync>;
pub static LOGGER: OnceLock<LogFn> = OnceLock::new();
/// Writes to the small local log file (see main.rs).
pub fn log(s: &str) {
    if let Some(f) = LOGGER.get() {
        f(s)
    }
}
