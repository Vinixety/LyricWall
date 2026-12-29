//! Decides when an app should pause the wallpaper. Kept free of Windows calls so
//! it can be tested anywhere.

pub type Rect = [i32; 4];

/// Does this window hide the wallpaper on this monitor? Only maximised and
/// full-screen windows do; everything smaller leaves the lyrics running.
/// `full` is the whole monitor, `work` is the part without the taskbar.
pub fn blocks(window: &Rect, maximised: bool, full: &Rect, work: &Rect) -> bool {
    let covers = window[0] <= work[0] && window[1] <= work[1] && window[2] >= work[2] && window[3] >= work[3];
    // A maximised window can be a few pixels short, for example beside a taskbar
    // that hides itself. It belongs to the monitor its middle is on.
    let (x, y) = ((window[0] + window[2]) / 2, (window[1] + window[3]) / 2);
    covers || (maximised && x >= full[0] && x < full[2] && y >= full[1] && y < full[3])
}

/// Remembers whether a monitor is blocked. Blocks at once, but only unblocks after
/// a moment, so switching between apps does not make the wallpaper flicker on.
#[derive(Clone, Copy)]
pub struct Gate {
    blocked: bool,
    seen: f64,
}

const SETTLE: f64 = 0.7;

impl Default for Gate {
    fn default() -> Self {
        Gate { blocked: true, seen: f64::MIN }
    }
}

impl Gate {
    pub fn update(&mut self, blocked_now: bool, now: f64) {
        if blocked_now {
            *self = Gate { blocked: true, seen: now };
        } else if now - self.seen > SETTLE {
            self.blocked = false;
        }
    }
    pub fn blocked(&self) -> bool {
        self.blocked
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const LEFT: (Rect, Rect) = ([0, 0, 1920, 1080], [0, 0, 1920, 1032]);
    const RIGHT: (Rect, Rect) = ([1920, 0, 4480, 1440], [1920, 0, 4480, 1392]);
    fn on(w: Rect, maximised: bool) -> (bool, bool) {
        (blocks(&w, maximised, &LEFT.0, &LEFT.1), blocks(&w, maximised, &RIGHT.0, &RIGHT.1))
    }

    #[test]
    fn ordinary_windows_never_pause() {
        assert_eq!(on([200, 200, 700, 600], false), (false, false));
        assert_eq!(on([1500, 200, 2500, 600], false), (false, false));
        // Snapped to one half, and a big window that is not quite maximised.
        assert_eq!(on([0, 0, 960, 1032], false), (false, false));
        assert_eq!(on([0, 10, 1920, 1032], false), (false, false));
        // Parked off screen.
        assert_eq!(on([-32000, -32000, -31000, -31000], true), (false, false));
    }

    #[test]
    fn maximised_and_full_screen_pause_their_own_monitor() {
        assert_eq!(on([0, 0, 1920, 1032], true), (true, false));
        assert_eq!(on([-8, -8, 1928, 1040], true), (true, false));
        assert_eq!(on([1920, 0, 4480, 1392], true), (false, true));
        // Two pixels short, next to a taskbar that hides itself.
        assert_eq!(on([0, 0, 1920, 1030], true), (true, false));
        // Full-screen games are not "maximised" but cover everything.
        assert_eq!(on([0, 0, 1920, 1080], false), (true, false));
        // One window stretched over both monitors.
        assert_eq!(on([0, 0, 4480, 1440], false), (true, true));
    }

    #[test]
    fn gate_blocks_at_once_and_reopens_after_a_moment() {
        let mut g = Gate::default();
        assert!(g.blocked());
        g.update(false, 1.0);
        assert!(!g.blocked()); // nothing open at start: show straight away
        g.update(true, 2.0);
        assert!(g.blocked());
        g.update(false, 2.4); // between two apps
        assert!(g.blocked());
        g.update(true, 2.5);
        g.update(false, 3.0);
        assert!(g.blocked());
        g.update(false, 3.3);
        assert!(!g.blocked());
    }
}
