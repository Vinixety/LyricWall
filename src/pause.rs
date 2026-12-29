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

/// An app has to fill the screen for this long before the picture is frozen, and the music
/// has to be off for this long. Looking something up quickly does not stop anything.
pub const COOLDOWN: f64 = 3.0;

/// Remembers whether a monitor is blocked. Blocks after the cooldown, and unblocks after a
/// moment, so that going from one app to the next does not start the wallpaper.
#[derive(Clone, Copy)]
pub struct Gate {
    blocked: bool,
    /// When this app, or the one before it, came.
    since: f64,
    seen: f64,
    /// It was there the last time we looked. Looking can take a while.
    there: bool,
}

const SETTLE: f64 = 0.7;

impl Default for Gate {
    /// Nothing is known yet: an app that is there from the beginning blocks at once.
    fn default() -> Self {
        Gate { blocked: true, since: f64::MIN, seen: f64::MIN, there: false }
    }
}

impl Gate {
    pub fn update(&mut self, blocked_now: bool, now: f64) {
        let gone = now - self.seen > SETTLE;
        if blocked_now {
            if gone && !self.there && !self.blocked {
                self.since = now;
            }
            self.seen = now;
            self.blocked |= now - self.since >= COOLDOWN;
        } else if gone {
            self.blocked = false;
        }
        self.there = blocked_now;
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
    fn gate_waits_before_it_blocks() {
        let mut g = Gate::default();
        assert!(g.blocked());
        g.update(false, 1.0);
        assert!(!g.blocked()); // nothing open at start: show straight away
        g.update(true, 2.0);
        g.update(true, 4.9);
        assert!(!g.blocked());
        g.update(true, 5.0);
        assert!(g.blocked());
        g.update(false, 5.4); // between two apps
        g.update(true, 5.5);
        g.update(false, 6.0);
        assert!(g.blocked());
        g.update(false, 6.3);
        assert!(!g.blocked());
    }

    #[test]
    fn a_short_look_at_an_app_stops_nothing() {
        let mut g = Gate::default();
        g.update(false, 1.0);
        for n in 0..5 {
            let t = 10.0 * n as f64;
            (0..8).for_each(|k| g.update(true, t + 2.0 + 0.35 * k as f64)); // 2.45 s
            assert!(!g.blocked());
            (0..8).for_each(|k| g.update(false, t + 5.0 + 0.35 * k as f64));
        }
        // Two apps one after the other count as one.
        g.update(true, 60.0);
        g.update(true, 61.5);
        g.update(false, 61.8);
        g.update(true, 62.1);
        assert!(!g.blocked());
        g.update(true, 63.0);
        assert!(g.blocked());
    }

    #[test]
    fn what_is_open_from_the_beginning_blocks_at_once() {
        let mut g = Gate::default();
        g.update(true, 5.0);
        assert!(g.blocked());
        g.update(true, 5.4);
        assert!(g.blocked());
        g.update(false, 6.2);
        assert!(!g.blocked());
    }
}
