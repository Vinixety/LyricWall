//! Works out "where in the song are we right now" from Spotify's occasional
//! position reports. All times are seconds on one monotonic timeline.

/// One reading of what Windows says Spotify is doing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Report {
    /// Position Spotify last reported.
    pub position: f64,
    /// When it reported it (same timeline as `now`), or None if unusable.
    pub reported_at: Option<f64>,
    /// The raw timestamp, only used to tell a new report from a repeated one.
    pub stamp: i64,
    pub playing: bool,
    pub duration: f64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Clock {
    base_pos: f64,
    base_at: f64,
    playing: bool,
    duration: f64,
    last: Option<(f64, i64)>,
    /// Leftover small error, bled off gradually so words never visibly jump, and how long
    /// that takes.
    slew: f64,
    over: f64,
}

const SLEW_SECONDS: f64 = 1.5;
/// Bigger errors are not corrected gradually: somebody moved the song.
const JUMP: f64 = 0.9;
/// Meanwhile the lyrics run at most this much faster or slower.
const BEND: f64 = 0.35;

impl Clock {
    pub fn playing(&self) -> bool {
        self.playing
    }

    pub fn position(&self, now: f64) -> f64 {
        if !self.playing {
            return self.base_pos;
        }
        let el = (now - self.base_at).max(0.0);
        let p = self.base_pos + el + self.slew * (el / self.over.max(SLEW_SECONDS)).min(1.0);
        if self.duration > 0.0 { p.min(self.duration) } else { p }
    }

    /// The same without going easy on the eyes: what we believe right now.
    pub fn exact(&self, now: f64) -> f64 {
        let p = self.base_pos + if self.playing { (now - self.base_at).max(0.0) + self.slew } else { 0.0 };
        if self.duration > 0.0 { p.min(self.duration) } else { p }
    }

    fn set(&mut self, pos: f64, now: f64) {
        self.base_pos = pos.max(0.0);
        self.base_at = now;
        self.slew = 0.0;
    }

    /// A different song started. Spotify often announces the new title before it
    /// refreshes the position, so an old position must not leak into the new song.
    pub fn new_track(&mut self, r: Report, now: f64) {
        let key = (r.position, r.stamp);
        let fresh = self.last != Some(key)
            && r.reported_at.is_some_and(|at| now - at < 3.0 || !r.playing);
        self.duration = r.duration;
        self.playing = r.playing;
        self.last = Some(key);
        self.set(if fresh { live(r, now) } else { 0.0 }, now);
    }

    pub fn update(&mut self, r: Report, now: f64) {
        let est = self.position(now);
        let key = (r.position, r.stamp);
        let changed = self.last != Some(key);
        self.last = Some(key);
        if r.duration > 0.0 {
            self.duration = r.duration;
        }
        let resumed = r.playing && !self.playing;
        let paused = !r.playing && self.playing;
        self.playing = r.playing;
        if changed {
            let target = live(r, now);
            let err = target - est;
            if r.playing && !resumed && err.abs() < JUMP {
                self.set(est, now);
                (self.slew, self.over) = (err, err.abs() / BEND);
            } else if paused && err.abs() < JUMP {
                self.set(est, now);
            } else {
                self.set(target, now);
            }
        } else if resumed || paused {
            // State flipped but no new position yet: carry on from our own estimate.
            self.set(est, now);
        }
    }
}

fn live(r: Report, now: f64) -> f64 {
    let age = match r.reported_at {
        Some(at) if r.playing && now - at > 0.0 && now - at < 3600.0 * 3.0 => now - at,
        _ => 0.0,
    };
    let p = r.position + age;
    if r.duration > 0.0 { p.min(r.duration) } else { p }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rep(position: f64, at: f64, playing: bool) -> Report {
        Report { position, reported_at: Some(at), stamp: (at * 1e3) as i64, playing, duration: 200.0 }
    }
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 0.02, "{a} != {b}");
    }

    #[test]
    fn runs_between_reports() {
        let mut c = Clock::default();
        c.new_track(rep(10.0, 100.0, true), 100.5);
        near(c.position(100.5), 10.5);
        near(c.position(104.0), 14.0);
        // The same stale report arriving again must not pull us back.
        c.update(rep(10.0, 100.0, true), 105.0);
        near(c.position(105.0), 15.0);
    }

    #[test]
    fn old_song_position_does_not_leak() {
        let mut c = Clock::default();
        c.new_track(rep(150.0, 100.0, true), 100.0);
        c.update(rep(150.0, 100.0, true), 130.0);
        // New title, but the timeline is still the previous song's.
        c.new_track(rep(150.0, 100.0, true), 131.0);
        near(c.position(131.0), 0.0);
        // Real timeline arrives.
        c.update(rep(0.0, 130.9, true), 131.4);
        near(c.position(133.5), 2.6);
    }

    #[test]
    fn pause_freezes_and_resume_continues() {
        let mut c = Clock::default();
        c.new_track(rep(0.0, 0.0, true), 0.0);
        c.update(rep(0.0, 0.0, false), 10.0);
        near(c.position(10.0), 10.0);
        near(c.position(60.0), 10.0);
        c.update(rep(0.0, 0.0, true), 60.0);
        near(c.position(61.0), 11.0);
    }

    #[test]
    fn resume_with_a_stale_report_ignores_the_pause() {
        // The same old report is converted to our timeline with tiny errors each time.
        let old = |jitter: f64, playing| Report { reported_at: Some(jitter), ..rep(20.0, 0.0, playing) };
        let mut c = Clock::default();
        c.new_track(old(0.0, true), 0.0);
        c.update(old(0.0004, false), 10.0);
        c.update(old(-0.0003, true), 300.0);
        near(c.position(301.0), 31.0);
    }

    #[test]
    fn seek_jumps_small_error_slews() {
        let mut c = Clock::default();
        c.new_track(rep(0.0, 0.0, true), 0.0);
        c.update(rep(90.0, 5.0, true), 5.0);
        near(c.position(5.0), 90.0);
        c.update(rep(95.1, 10.0, true), 10.0);
        near(c.position(10.0), 95.0); // no visible jump
        near(c.position(12.0), 97.1); // but corrected soon after
        near(c.exact(10.0), 95.1);
        c.update(rep(105.8, 20.0, true), 20.0);
        near(c.position(20.0), 105.1);
        near(c.position(23.0), 108.8);
        c.update(rep(120.0, 30.0, true), 30.0);
        near(c.position(30.0), 120.0); // somebody moved the song
    }

    #[test]
    fn slew_never_runs_backwards() {
        let mut c = Clock::default();
        c.new_track(rep(0.0, 0.0, true), 0.0);
        c.update(rep(4.2, 5.0, true), 5.0);
        let mut last = c.position(5.0);
        for i in 1..200 {
            let p = c.position(5.0 + i as f64 / 60.0);
            assert!(p >= last + 0.64 / 60.0);
            last = p;
        }
    }

    #[test]
    fn missing_timestamp_and_end_of_song() {
        let mut c = Clock::default();
        c.new_track(Report { position: 5.0, reported_at: None, stamp: 0, playing: true, duration: 20.0 }, 1.0);
        near(c.position(1.0), 0.0);
        c.update(Report { position: 6.0, reported_at: None, stamp: 0, playing: true, duration: 20.0 }, 2.0);
        near(c.position(2.0), 6.0);
        near(c.position(500.0), 20.0);
    }
}
