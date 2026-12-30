//! What is in the LyricWall window, where it is, and what clicks and keys do. Nothing here
//! knows about Windows; `window.rs` draws it.

use crate::art::Image;
use crate::scene::Style;
use crate::state::Prefs;
use crate::styles::Show;
use crate::theme::{Ground, SIZES};

/// Size of the window at 100% scaling.
pub const SIZE: [f32; 2] = [760.0, 664.0];

/// Left, top, right, bottom.
pub type Rect = [f32; 4];

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Button {
    Back,
    Play,
    Next,
}

/// The lines of the checklist.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Tick {
    Hear,
    Share,
    AdLibs,
    Guess,
    Freeze,
    Start,
    Update,
}

impl Tick {
    pub const ALL: [Tick; 7] = [Tick::Hear, Tick::Share, Tick::AdLibs, Tick::Guess, Tick::Freeze, Tick::Start, Tick::Update];

    pub fn text(self) -> &'static str {
        match self {
            Tick::Hear => "Follow Spotify\u{2019}s sound",
            Tick::Share => "Share learned word times (public)",
            Tick::AdLibs => "Show ad-libs at the side",
            Tick::Guess => "Show lyrics that have no timing",
            Tick::Freeze => "Freeze when an app fills the screen",
            Tick::Start => "Start with Windows",
            Tick::Update => "Update by itself",
        }
    }
}

/// What a picked colour is used for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Role {
    Accent,
    Primary,
}

/// Everything that can be clicked.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Id {
    Small,
    Close,
    Song(Button),
    /// Links to who made the lyrics: the song's page, and the person's.
    Thanks(bool),
    Study,
    Tick(Tick),
    Look,
    /// A line in the list of looks. The first one ticks everything.
    Choice(usize),
    /// "Only this one", at the end of such a line.
    Just(usize),
    /// Closes the list.
    Done,
    Earlier,
    OnTime,
    Later,
    Wheel,
    Bright,
    Swatch(usize),
    Use(Role),
    Album,
    Ground(usize),
    /// Only the accent colour, or a matching one as well.
    Pair(bool),
    Gradient(bool),
    Size,
    Motion,
    Paste,
    Own,
    Tap,
    Again,
    Check,
    Log,
    Quit,
}

pub const SWATCHES: [(&str, [u8; 3]); 8] = [
    ("Blue", [47, 107, 255]),
    ("White", [255, 255, 255]),
    ("Green", [34, 197, 94]),
    ("Red", [239, 68, 68]),
    ("Purple", [168, 85, 247]),
    ("Orange", [249, 115, 22]),
    ("Pink", [236, 72, 153]),
    ("Yellow", [250, 204, 21]),
];

pub const GROUNDS: [Ground; 5] = [Ground::White, Ground::Creme, Ground::Navy, Ground::Black, Ground::Cover];

/// "Everything", then one entry per look.
pub const LOOKS: usize = Style::ALL.len() + 1;

/// The look on line `i`; none on the first.
pub fn look(i: usize) -> Option<Style> {
    Style::ALL.get(i.checked_sub(1)?).copied()
}

/// What the closed list says.
pub fn look_text(show: Show) -> String {
    match show.count() {
        n if n == Style::ALL.len() => "Everything, always changing".into(),
        1 => show.styles().map(label).collect(),
        n => format!("{n} of {} looks, taking turns", Style::ALL.len()),
    }
}

pub fn label(s: Style) -> &'static str {
    match s {
        Style::Pop => "Big pop words",
        Style::Float => "Floating words",
        Style::Tower => "Word tower",
        Style::Playful => "Playful letters",
        Style::Typed => "Typewriter and doodles",
        Style::Wall => "Word wall",
        Style::Spiral => "Spiral",
        Style::Book => "Book page",
        Style::Marker => "Marked paragraph",
        Style::Loud => "Loud cards",
        Style::Stack => "Stacked lines",
        Style::Neon => "Neon sentences",
        Style::Stars => "Constellations",
        Style::Shatter => "Shattered words",
        Style::Chat => "Lock screen chat",
    }
}

/// What the rest of LyricWall tells the window.
#[derive(Clone, PartialEq, Debug)]
pub struct Facts {
    pub prefs: Prefs,
    pub autostart: bool,
    pub title: String,
    pub artist: String,
    pub status: String,
    /// Spotify has a song.
    pub present: bool,
    pub playing: bool,
    /// Who sent the lyrics to Unison; empty = no name.
    pub credit: Option<String>,
    pub tappable: bool,
    pub learned: bool,
    /// The study mode shortcut works.
    pub key: bool,
    /// The album's own colours: background and accent.
    pub album: [[u8; 3]; 2],
    /// Looking for a new version right now.
    pub checking: bool,
}

/// What LyricWall should do.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    /// New settings. They are written to disk when the mouse is let go.
    Prefs(Prefs, bool),
    Autostart(bool),
    Song(Button),
    Thanks(bool),
    /// The text that was copied last is the lyrics of this song.
    Paste,
    Own,
    Tap,
    Again,
    Check,
    Log,
    Quit,
    Small,
    Close,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Tab,
    BackTab,
    Left,
    Right,
    Up,
    Down,
    Enter,
    Escape,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Item {
    pub id: Id,
    pub r: Rect,
    /// Can be used now.
    pub on: bool,
}

// ---------------------------------------------------------------- places

const LEFT: [f32; 2] = [28.0, 368.0];
const RIGHT: [f32; 2] = [396.0, 732.0];
pub const HEAD: f32 = 52.0;
pub const COVER: Rect = [28.0, 58.0, 84.0, 114.0];
pub const STUDY: Rect = [28.0, 128.0, 368.0, 256.0];
const LIST: f32 = 264.0;
pub const LINE: f32 = 34.0;
pub const WHEEL: Rect = [396.0, 58.0, 580.0, 242.0];
pub const QUESTION: Rect = [396.0, 252.0, 732.0, 272.0];
pub const BACKGROUND: Rect = [396.0, 356.0, 732.0, 374.0];
pub const LOOK_LABEL: Rect = [28.0, 516.0, 100.0, 550.0];
pub const TIME_LABEL: Rect = [28.0, 562.0, 100.0, 596.0];
pub const SIZE_LABEL: Rect = [396.0, 516.0, 480.0, 550.0];
pub const MOTION_LABEL: Rect = [396.0, 562.0, 480.0, 596.0];
/// The line above the links.
pub const FOOT: f32 = 612.0;
/// The size of the links' letters.
pub const SMALL: f32 = 12.5;
/// The list of looks: "Everything", two columns, and a last line.
pub const CHOICES: Rect = [28.0, 160.0, 504.0, 510.0];
/// Where the two lines across it are.
pub const RULES: [f32; 2] = [208.0, 456.0];
const CHOICE: f32 = 29.0;
/// The sentence at the bottom of the list.
pub const HINT: Rect = [44.0, 460.0, 390.0, 506.0];
/// How far the knob of a slider stays away from its ends.
pub const KNOB: f32 = 8.0;

/// Where the artist and the state of the lyrics are.
pub const TITLE: Rect = [98.0, 57.0, 254.0, 77.0];
pub const ARTIST: Rect = [98.0, 77.0, 254.0, 95.0];
pub const STATUS: Rect = [98.0, 96.0, 368.0, 114.0];

fn inside(r: &Rect, x: f32, y: f32) -> bool {
    x >= r[0] && x < r[2] && y >= r[1] && y < r[3]
}

pub fn credit_text(name: &str) -> String {
    if name.is_empty() { String::new() } else { format!("by {name}") }
}

/// The links at the bottom, from the left.
pub fn link(id: Id, f: &Facts) -> Option<&'static str> {
    Some(match id {
        Id::Paste => "Paste lyrics",
        Id::Own => "Lyrics folder",
        Id::Tap => "Time by tapping",
        Id::Again if f.learned => "Learn again",
        Id::Check if f.checking => "Checking\u{2026}",
        Id::Check => "Check for updates",
        Id::Log => "Open log",
        Id::Quit => "Quit",
        _ => return None,
    })
}

// ---------------------------------------------------------------- the window

pub struct Panel {
    pub f: Facts,
    /// A colour that was picked but is not used for anything yet: hue, saturation, brightness.
    pub pick: Option<[f32; 3]>,
    /// Which of the two colours the wheel shows.
    pub role: Role,
    /// The list of looks is open.
    pub list: bool,
    pub hot: Option<Id>,
    pub held: Option<Id>,
    /// Where the keyboard is. Only shown once a key was used.
    pub focus: Option<Id>,
    /// The accent colour from before the album's was used.
    last: Option<[u8; 3]>,
}

impl Panel {
    pub fn new(f: Facts) -> Panel {
        let last = f.prefs.taste.accent;
        Panel { f, pick: None, role: Role::Accent, list: false, hot: None, held: None, focus: None, last }
    }

    /// The colour that `role` has now.
    pub fn colour(&self, role: Role) -> [u8; 3] {
        let t = &self.f.prefs.taste;
        match role {
            Role::Primary => t.ground.colour().unwrap_or(self.f.album[0]),
            Role::Accent => t.accent.unwrap_or(self.f.album[1]),
        }
    }

    /// The colour that the wheel shows: hue, saturation, brightness.
    pub fn shown(&self) -> [f32; 3] {
        self.pick.unwrap_or_else(|| hsv(self.colour(self.role)))
    }

    /// Is line `i` of the list of looks ticked?
    pub fn chosen(&self, i: usize) -> bool {
        let show = self.f.prefs.show;
        look(i).map_or(show == Show::ALL, |s| show.has(s))
    }

    pub fn ticked(&self, t: Tick) -> bool {
        let p = &self.f.prefs;
        match t {
            Tick::Hear => p.hear,
            Tick::Share => p.share && p.hear,
            Tick::AdLibs => p.taste.adlibs,
            Tick::Guess => p.guess,
            Tick::Freeze => p.pause,
            Tick::Start => self.f.autostart,
            Tick::Update => p.update,
        }
    }

    /// Everything that can be clicked, in the order of the Tab key. `wide` measures text.
    pub fn items(&self, wide: &dyn Fn(&str, f32) -> f32) -> Vec<Item> {
        let f = &self.f;
        let mut out = Vec::with_capacity(64);
        let mut add = |id: Id, r: Rect, on: bool| out.push(Item { id, r, on });
        if self.list {
            let (x0, x1, half) = (CHOICES[0] + 8.0, CHOICES[2] - 8.0, (LOOKS - 1).div_ceil(2));
            add(Id::Choice(0), [x0, CHOICES[1] + 7.0, x1, RULES[0] - 5.0], true);
            let wide = (x1 - x0) * 0.5;
            for i in 1..LOOKS {
                let (x, y) = (x0 + ((i - 1) / half) as f32 * wide, RULES[0] + 8.0 + ((i - 1) % half) as f32 * CHOICE);
                add(Id::Choice(i), [x, y, x + wide - 44.0, y + CHOICE], true);
                add(Id::Just(i), [x + wide - 44.0, y, x + wide - 2.0, y + CHOICE], true);
            }
            add(Id::Done, [x1 - 80.0, RULES[1] + 10.0, x1 - 4.0, RULES[1] + 44.0], true);
            return out;
        }
        for (i, b) in [Button::Back, Button::Play, Button::Next].into_iter().enumerate() {
            let x = 264.0 + i as f32 * 36.0;
            add(Id::Song(b), [x, 60.0, x + 32.0, 92.0], f.present);
        }
        if let Some(name) = &f.credit {
            let x = STATUS[0] + wide(&f.status, 12.0) + 12.0;
            let end = (x + wide("Unison", 12.0)).min(STATUS[2]);
            add(Id::Thanks(false), [x, STATUS[1], end, STATUS[3]], true);
            let name = credit_text(name);
            if !name.is_empty() && end + 40.0 < STATUS[2] {
                add(Id::Thanks(true), [end + 5.0, STATUS[1], (end + 5.0 + wide(&name, 12.0)).min(STATUS[2]), STATUS[3]], true);
            }
        }
        add(Id::Study, STUDY, true);
        for (i, t) in Tick::ALL.into_iter().enumerate() {
            let y = LIST + i as f32 * LINE;
            add(Id::Tick(t), [LEFT[0], y, LEFT[1], y + LINE], t != Tick::Share || f.prefs.hear);
        }
        add(Id::Look, [100.0, LOOK_LABEL[1], LEFT[1], LOOK_LABEL[3]], true);
        let (a, b) = (TIME_LABEL[1], TIME_LABEL[3]);
        add(Id::Earlier, [100.0, a, 172.0, b], f.prefs.offset < 9.95);
        add(Id::OnTime, [176.0, a, 296.0, b], f.prefs.offset.abs() > 0.01);
        add(Id::Later, [300.0, a, 368.0, b], f.prefs.offset > -9.95);

        add(Id::Wheel, WHEEL, true);
        add(Id::Bright, [596.0, WHEEL[1], 612.0, WHEEL[3]], true);
        for i in 0..SWATCHES.len() {
            let (x, y) = (646.0 + (i % 2) as f32 * 52.0, WHEEL[1] + (i / 2) as f32 * 50.0);
            add(Id::Swatch(i), [x, y, x + 34.0, y + 34.0], true);
        }
        add(Id::Use(Role::Accent), [RIGHT[0], 276.0, 564.0, 310.0], true);
        add(Id::Use(Role::Primary), [564.0, 276.0, RIGHT[1], 310.0], true);
        add(Id::Album, [RIGHT[0], 318.0, RIGHT[1], 350.0], true);
        for i in 0..GROUNDS.len() {
            let x = RIGHT[0] + i as f32 * 69.2;
            add(Id::Ground(i), [x, 378.0, x + 59.2, 440.0], true);
        }
        let (a, b) = (460.0, 494.0);
        add(Id::Pair(false), [396.0, a, 505.0, b], true);
        add(Id::Pair(true), [505.0, a, 605.0, b], true);
        add(Id::Gradient(false), [613.0, a, 663.0, b], true);
        add(Id::Gradient(true), [663.0, a, 732.0, b], true);
        add(Id::Size, [484.0, SIZE_LABEL[1], 676.0, SIZE_LABEL[3]], true);
        add(Id::Motion, [484.0, MOTION_LABEL[1], 676.0, MOTION_LABEL[3]], true);

        let (a, b) = (FOOT + 6.0, FOOT + 42.0);
        let mut x = LEFT[0];
        for id in [Id::Paste, Id::Own, Id::Tap, Id::Again, Id::Check, Id::Log] {
            if id == Id::Again && !f.learned {
                continue;
            }
            let w = wide(link(id, f).unwrap_or_default(), SMALL);
            add(id, [x - 8.0, a, x + w + 8.0, b], id != Id::Tap || f.tappable);
            x += w + 22.0;
        }
        let w = wide("Quit", SMALL);
        add(Id::Quit, [RIGHT[1] - w - 8.0, a, RIGHT[1] + 8.0, b], true);
        add(Id::Small, [664.0, 12.0, 696.0, 40.0], true);
        add(Id::Close, [702.0, 12.0, 734.0, 40.0], true);
        out
    }

    /// The item at this place, if it can be used.
    pub fn at(&self, items: &[Item], x: f32, y: f32) -> Option<Id> {
        items.iter().find(|i| i.on && inside(&i.r, x, y) && (i.id != Id::Wheel || on_wheel(x, y))).map(|i| i.id)
    }

    /// The window can be moved by holding this place.
    pub fn handle(&self, items: &[Item], x: f32, y: f32) -> bool {
        y < HEAD && !self.list && self.at(items, x, y).is_none()
    }

    pub fn press(&mut self, items: &[Item], x: f32, y: f32) -> Option<Act> {
        self.focus = None;
        let id = self.at(items, x, y);
        self.held = id;
        if self.list && id.is_none() {
            self.list = false;
            return None;
        }
        self.drag(items, x, y)
    }

    /// The mouse moved to `x`, `y`; things that are dragged follow.
    pub fn drag(&mut self, items: &[Item], x: f32, y: f32) -> Option<Act> {
        self.hot = self.at(items, x, y);
        let r = items.iter().find(|i| Some(i.id) == self.held)?.r;
        let along = ((x - r[0] - KNOB) / (r[2] - r[0] - 2.0 * KNOB)).clamp(0.0, 1.0);
        match self.held? {
            Id::Wheel => {
                let v = self.shown()[2];
                let (dx, dy) = (x - (WHEEL[0] + WHEEL[2]) * 0.5, y - (WHEEL[1] + WHEEL[3]) * 0.5);
                let s = (dx.hypot(dy) / ((WHEEL[2] - WHEEL[0]) * 0.5)).min(1.0);
                // The very middle is easy to miss.
                let s = ((s - 0.04) / 0.96).max(0.0);
                // On black every colour would be the same black.
                self.pick = Some([(dy.atan2(dx) / std::f32::consts::TAU).rem_euclid(1.0), s, if v < 0.12 { 1.0 } else { v }]);
                None
            }
            Id::Bright => {
                let [h, s, _] = self.shown();
                self.pick = Some([h, s, 1.0 - ((y - r[1] - KNOB) / (r[3] - r[1] - 2.0 * KNOB)).clamp(0.0, 1.0)]);
                None
            }
            Id::Size => self.taste(false, |t| t.size = step(SIZES.0 as f32 + along * (SIZES.1 - SIZES.0) as f32)),
            Id::Motion => self.taste(false, |t| t.motion = step(along * 100.0)),
            _ => None,
        }
    }

    /// The mouse button was let go.
    pub fn release(&mut self, items: &[Item], x: f32, y: f32) -> Option<Act> {
        let held = self.held.take()?;
        if matches!(held, Id::Size | Id::Motion) {
            return Some(Act::Prefs(self.f.prefs, true));
        }
        (self.at(items, x, y) == Some(held)).then(|| self.click(held)).flatten()
    }

    fn prefs(&mut self, save: bool, f: impl FnOnce(&mut Prefs)) -> Option<Act> {
        let mut p = self.f.prefs;
        f(&mut p);
        let changed = p != self.f.prefs;
        self.f.prefs = p;
        changed.then_some(Act::Prefs(p, save))
    }

    fn taste(&mut self, save: bool, f: impl FnOnce(&mut crate::theme::Taste)) -> Option<Act> {
        self.prefs(save, |p| f(&mut p.taste))
    }

    fn accent(&mut self, c: Option<[u8; 3]>) -> Option<Act> {
        self.last = c.or(self.f.prefs.taste.accent).or(self.last);
        self.taste(true, |t| t.accent = c)
    }

    pub fn click(&mut self, id: Id) -> Option<Act> {
        match id {
            Id::Small => Some(Act::Small),
            Id::Close => Some(Act::Close),
            Id::Song(b) => Some(Act::Song(b)),
            Id::Thanks(person) => Some(Act::Thanks(person)),
            Id::Study => self.prefs(true, |p| p.study = !p.study),
            Id::Tick(Tick::Start) => {
                self.f.autostart = !self.f.autostart;
                Some(Act::Autostart(self.f.autostart))
            }
            Id::Tick(t) => self.prefs(true, |p| {
                let v = match t {
                    Tick::Hear => &mut p.hear,
                    Tick::Share => &mut p.share,
                    Tick::AdLibs => &mut p.taste.adlibs,
                    Tick::Guess => &mut p.guess,
                    Tick::Freeze => &mut p.pause,
                    _ => &mut p.update,
                };
                *v = !*v;
            }),
            Id::Look => {
                self.list = true;
                if self.focus.is_some() {
                    self.focus = Some(Id::Choice(0));
                }
                None
            }
            Id::Choice(i) => self.prefs(true, |p| p.show = look(i).map_or(Show::ALL, |s| p.show.flip(s))),
            // Study mode would hide the look that was asked for.
            Id::Just(i) => look(i).and_then(|s| self.prefs(true, |p| (p.show, p.study) = (Show::only(s), false))),
            Id::Done => {
                self.close();
                None
            }
            Id::Earlier => self.offset(0.1),
            Id::Later => self.offset(-0.1),
            Id::OnTime => self.prefs(true, |p| p.offset = 0.0),
            Id::Wheel | Id::Bright | Id::Size | Id::Motion => None,
            Id::Swatch(i) => {
                self.pick = Some(hsv(SWATCHES[i].1));
                None
            }
            Id::Use(role) => {
                self.role = role;
                let c = rgb(self.pick.take()?);
                match role {
                    Role::Accent => self.accent(Some(c)),
                    Role::Primary => self.taste(true, |t| t.ground = GROUNDS.into_iter().find(|g| g.colour() == Some(c)).unwrap_or(Ground::Own(c))),
                }
            }
            Id::Album => {
                (self.pick, self.role) = (None, Role::Accent);
                let own = self.last.unwrap_or(self.f.album[1]);
                let c = if self.f.prefs.taste.accent.is_some() { None } else { Some(own) };
                self.accent(c)
            }
            Id::Ground(i) => {
                if self.pick.is_none() && self.role == Role::Primary {
                    self.role = Role::Accent;
                }
                self.taste(true, |t| t.ground = GROUNDS[i])
            }
            Id::Pair(v) => self.taste(true, |t| t.pair = v),
            Id::Gradient(v) => self.taste(true, |t| t.gradient = v),
            Id::Paste => Some(Act::Paste),
            Id::Own => Some(Act::Own),
            Id::Tap => Some(Act::Tap),
            Id::Again => Some(Act::Again),
            Id::Check => (!self.f.checking).then_some(Act::Check),
            Id::Log => Some(Act::Log),
            Id::Quit => Some(Act::Quit),
        }
    }

    /// Closes the list of looks.
    fn close(&mut self) {
        self.list = false;
        if self.focus.is_some() {
            self.focus = Some(Id::Look);
        }
    }

    fn offset(&mut self, by: f64) -> Option<Act> {
        self.prefs(true, |p| p.offset = ((p.offset + by) * 10.0).round().clamp(-100.0, 100.0) / 10.0)
    }

    pub fn key(&mut self, items: &[Item], k: Key) -> Option<Act> {
        let usable: Vec<Id> = items.iter().filter(|i| i.on).map(|i| i.id).collect();
        // Up and down go from line to line in the list of looks, Tab goes everywhere.
        let lines = self.list && matches!(k, Key::Up | Key::Down);
        let usable: Vec<Id> = usable.into_iter().filter(|i| !lines || !matches!(i, Id::Just(_))).collect();
        if let (true, Some(Id::Just(i))) = (lines, self.focus) {
            self.focus = Some(Id::Choice(i));
        }
        let at = usable.iter().position(|i| Some(*i) == self.focus);
        let go = |by: isize| {
            let n = usable.len() as isize;
            let i = match at {
                Some(i) => i as isize + by,
                None if by > 0 => 0,
                None => n - 1,
            };
            usable.get(i.rem_euclid(n.max(1)) as usize).copied()
        };
        let by = match k {
            Key::Right | Key::Up => 1.0,
            Key::Left | Key::Down => -1.0,
            _ => 0.0,
        };
        match (k, self.focus) {
            (Key::Escape, _) if self.list => {
                self.focus = Some(Id::Look);
                self.close();
            }
            (Key::Escape, _) if self.pick.is_some() => self.pick = None,
            (Key::Escape, _) => return Some(Act::Close),
            (Key::Down, _) if self.list => self.focus = go(1),
            (Key::Up, _) if self.list => self.focus = go(-1),
            (Key::Tab, _) => self.focus = go(1),
            (Key::BackTab, _) => self.focus = go(-1),
            (Key::Enter, Some(id)) if at.is_some() => return self.click(id),
            (_, Some(Id::Size)) if by != 0.0 => return self.taste(true, |t| t.size = step((t.size as f32 + by * 5.0).clamp(SIZES.0 as f32, SIZES.1 as f32))),
            (_, Some(Id::Motion)) if by != 0.0 => return self.taste(true, |t| t.motion = step((t.motion as f32 + by * 5.0).clamp(0.0, 100.0))),
            (_, Some(Id::Bright)) if by != 0.0 => {
                let [h, s, v] = self.shown();
                self.pick = Some([h, s, (v + by * 0.05).clamp(0.0, 1.0)]);
            }
            (_, Some(Id::Wheel)) if by != 0.0 => {
                let [h, s, v] = self.shown();
                let turn = matches!(k, Key::Left | Key::Right);
                self.pick = Some(if turn { [(h + by / 48.0).rem_euclid(1.0), s, v] } else { [h, (s + by * 0.05).clamp(0.0, 1.0), v] });
            }
            _ if by != 0.0 => self.focus = go(if matches!(k, Key::Right | Key::Down) { 1 } else { -1 }),
            _ => {}
        }
        None
    }

    /// The sentence between the wheel and the two pills.
    pub fn question(&self) -> &'static str {
        match (self.pick, self.role) {
            (Some(_), _) => "Use this color as accent or primary?",
            (_, Role::Accent) => "Your accent color. Pick a new one above.",
            (_, Role::Primary) => "Your primary color. Pick a new one above.",
        }
    }

    pub fn time_text(&self) -> String {
        match self.f.prefs.offset {
            o if o.abs() < 0.01 => "On time".into(),
            o => format!("{:.1} s {}", o.abs(), if o > 0.0 { "earlier" } else { "later" }),
        }
    }

    pub fn motion_text(&self) -> &'static str {
        match self.f.prefs.taste.motion {
            0..=15 => "Calm",
            16..=40 => "Soft",
            41..=60 => "Usual",
            61..=85 => "Lively",
            _ => "Wild",
        }
    }
}

/// Sliders move in steps of 5.
fn step(v: f32) -> u8 {
    ((v / 5.0).round() * 5.0).clamp(0.0, 255.0) as u8
}

fn on_wheel(x: f32, y: f32) -> bool {
    let (dx, dy) = (x - (WHEEL[0] + WHEEL[2]) * 0.5, y - (WHEEL[1] + WHEEL[3]) * 0.5);
    dx.hypot(dy) <= (WHEEL[2] - WHEEL[0]) * 0.5 + 3.0
}

/// Where the colour `c` is on the wheel.
pub fn on_the_wheel(c: [f32; 3]) -> [f32; 2] {
    let r = (WHEEL[2] - WHEEL[0]) * 0.5 * if c[1] > 0.0 { 0.04 + 0.96 * c[1] } else { 0.0 };
    let (sin, cos) = (c[0] * std::f32::consts::TAU).sin_cos();
    [(WHEEL[0] + WHEEL[2]) * 0.5 + cos * r, (WHEEL[1] + WHEEL[3]) * 0.5 + sin * r]
}

// ---------------------------------------------------------------- colours and pictures

/// Hue (0 to 1), saturation, brightness.
pub fn hsv(c: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = c.map(|v| v as f32 / 255.0);
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    let d = hi - lo;
    let h = if d <= 0.0 {
        0.0
    } else if hi == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if hi == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    [h / 6.0, if hi > 0.0 { d / hi } else { 0.0 }, hi]
}

pub fn rgb([h, s, v]: [f32; 3]) -> [u8; 3] {
    let f = |n: f32| {
        let k = (n + h * 6.0).rem_euclid(6.0);
        v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
    };
    [f(5.0), f(3.0), f(1.0)].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// The colour wheel, `d` pixels wide, at full brightness; blue, green, red, alpha.
pub fn wheel(d: usize) -> Vec<u8> {
    let r = d as f32 * 0.5;
    let mut px = Vec::with_capacity(d * d * 4);
    for y in 0..d {
        for x in 0..d {
            let (dx, dy) = (x as f32 + 0.5 - r, y as f32 + 0.5 - r);
            let s = dx.hypot(dy) / r;
            let c = rgb([(dy.atan2(dx) / std::f32::consts::TAU).rem_euclid(1.0), ((s - 0.04) / 0.96).clamp(0.0, 1.0), 1.0]);
            px.extend([c[2], c[1], c[0], 255]);
        }
    }
    px
}

/// The part `from` (left, top, width, height in parts of the picture) at `w` x `h` pixels;
/// blue, green, red, alpha. Every pixel is the average of what it covers.
pub fn shrink(img: &Image, from: [f32; 4], w: usize, h: usize) -> Vec<u8> {
    let (iw, ih) = (img.w as f32, img.h as f32);
    // How much of which pixels goes into each new one.
    let parts = |n: usize, start: f32, len: f32, most: usize| -> Vec<Vec<(usize, f32)>> {
        (0..n)
            .map(|i| {
                let a = start + len * i as f32 / n as f32;
                let b = start + len * (i + 1) as f32 / n as f32;
                // At least one whole pixel, so that enlarged pictures become smooth.
                let (a, b) = if b - a < 1.0 { ((a + b) * 0.5 - 0.5, (a + b) * 0.5 + 0.5) } else { (a, b) };
                (a.floor() as i64..=b.ceil() as i64)
                    .filter_map(|k| {
                        let part = (b.min(k as f32 + 1.0) - a.max(k as f32)).max(0.0) / (b - a);
                        (part > 0.0).then_some((k.clamp(0, most as i64 - 1) as usize, part))
                    })
                    .collect()
            })
            .collect()
    };
    if img.w == 0 || img.h == 0 || img.px.len() < img.w * img.h * 4 {
        return vec![0; w * h * 4];
    }
    let (xs, ys) = (parts(w, from[0] * iw, from[2] * iw, img.w), parts(h, from[1] * ih, from[3] * ih, img.h));
    let mut out = Vec::with_capacity(w * h * 4);
    for row in &ys {
        for col in &xs {
            let mut sum = [0f32; 3];
            for (y, wy) in row {
                for (x, wx) in col {
                    let p = &img.px[(y * img.w + x) * 4..][..3];
                    (0..3).for_each(|c| sum[c] += p[c] as f32 * wx * wy);
                }
            }
            out.extend([sum[2], sum[1], sum[0], 255.0].map(|v| v.round() as u8));
        }
    }
    out
}

/// The window's background: the primary colour, with soft light of two others if `flow` is
/// more than 0. `much` = how much of the desktop it hides. Small, to be drawn much larger;
/// blue, green, red, alpha, already multiplied by alpha.
pub fn ground(back: [f32; 4], one: [f32; 4], two: [f32; 4], flow: f32, much: f32) -> (usize, usize, Vec<u8>) {
    let (w, h) = (SIZE[0] as usize / 5, SIZE[1] as usize / 5);
    let mut px = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let (x, y) = ((x as f32 + 0.5) * 5.0, (y as f32 + 0.5) * 5.0);
            let light = |at: [f32; 2], r: [f32; 2]| {
                let d = 1.0 - ((x - at[0]) / r[0]).hypot((y - at[1]) / r[1]).min(1.0);
                d * d * (3.0 - 2.0 * d) * flow
            };
            let (a, b) = (light([40.0, -20.0], [470.0, 360.0]), light([SIZE[0] - 20.0, SIZE[1] + 30.0], [500.0, 400.0]));
            let c: [f32; 3] = std::array::from_fn(|i| {
                let v = back[i] + (one[i] - back[i]) * a;
                (v + (two[i] - v) * b).clamp(0.0, 1.0) * much
            });
            px.extend([c[2], c[1], c[0], much].map(|v| (v * 255.0).round() as u8));
        }
    }
    (w, h, px)
}

/// Makes the study photo darker towards the left, where the words are.
pub fn darken(px: &mut [u8], w: usize) {
    for (i, p) in px.chunks_exact_mut(4).enumerate() {
        let x = (i % w) as f32 / w as f32;
        let k = 0.88 - 0.84 * (x / 0.92).min(1.0);
        for (v, to) in p.iter_mut().zip([4.0, 9.0, 20.0]) {
            *v = (*v as f32 + (to - *v as f32) * k).round() as u8;
        }
    }
}

/// How much smaller than wished the window has to be to fit into `space` (width, height in
/// pixels), and its size there.
pub fn fit(scale: f32, space: [f32; 2]) -> (f32, [i32; 2]) {
    let s = scale.min((space[0] - 16.0) / SIZE[0]).min((space[1] - 16.0) / SIZE[1]).max(0.5);
    (s, SIZE.map(|v| (v * s).round() as i32))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts {
            prefs: Prefs::default(),
            autostart: true,
            title: "A song".into(),
            artist: "Somebody".into(),
            status: "Words timed one by one".into(),
            present: true,
            playing: true,
            credit: Some("somebody_else".into()),
            tappable: true,
            learned: true,
            key: true,
            album: [[20, 30, 40], [200, 100, 50]],
            checking: false,
        }
    }

    fn wide(s: &str, em: f32) -> f32 {
        s.chars().count() as f32 * em * 0.53
    }

    fn middle(items: &[Item], id: Id) -> [f32; 2] {
        let r = items.iter().find(|i| i.id == id).unwrap_or_else(|| panic!("{id:?} is missing")).r;
        [(r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5]
    }

    fn click(p: &mut Panel, id: Id) -> Option<Act> {
        let items = p.items(&wide);
        let [x, y] = middle(&items, id);
        let a = p.press(&items, x, y);
        p.release(&items, x, y).or(a)
    }

    #[test]
    fn nothing_overlaps_and_all_is_inside() {
        for learned in [true, false] {
            for list in [true, false] {
                let mut p = Panel::new(Facts { learned, ..facts() });
                p.list = list;
                let items = p.items(&wide);
                assert_eq!(items.len(), if list { 2 * LOOKS } else { 49 + learned as usize });
                for (i, a) in items.iter().enumerate() {
                    assert!(a.r[0] >= 10.0 && a.r[1] >= 10.0 && a.r[2] <= SIZE[0] - 10.0 && a.r[3] <= SIZE[1] - 8.0, "{a:?}");
                    assert!(a.r[2] - a.r[0] >= 16.0 && a.r[3] - a.r[1] >= 16.0, "{a:?}");
                    for b in &items[i + 1..] {
                        let apart = a.r[2] <= b.r[0] + 0.01 || b.r[2] <= a.r[0] + 0.01 || a.r[3] <= b.r[1] + 0.01 || b.r[3] <= a.r[1] + 0.01;
                        assert!(apart, "{a:?} and {b:?}");
                    }
                    // A click in the middle finds it.
                    let [x, y] = middle(&items, a.id);
                    assert_eq!(p.at(&items, x, y), a.on.then_some(a.id), "{a:?}");
                }
            }
        }
    }

    #[test]
    fn a_new_colour_asks_where_it_goes() {
        let mut p = Panel::new(facts());
        let before = p.f.prefs;
        // Nothing changes by picking, on the wheel or a ready one.
        let items = p.items(&wide);
        assert_eq!(p.press(&items, WHEEL[2] - 6.0, 150.0), None);
        assert_eq!(p.drag(&items, WHEEL[0] + 92.0, WHEEL[3] + 60.0), None);
        assert_eq!(p.release(&items, 0.0, 0.0), None);
        let [h, s, v] = p.pick.unwrap();
        assert!((h - 0.25).abs() < 0.01 && s == 1.0 && v > 0.1, "{h} {s} {v}");
        assert_eq!(click(&mut p, Id::Swatch(4)), None);
        assert_eq!((p.f.prefs, rgb(p.pick.unwrap())), (before, SWATCHES[4].1));
        assert!(p.question().ends_with('?'));
        // Only the answer does.
        let Some(Act::Prefs(new, true)) = click(&mut p, Id::Use(Role::Accent)) else { panic!() };
        assert_eq!((new.taste.accent, new.taste.ground), (Some(SWATCHES[4].1), before.taste.ground));
        assert!(p.pick.is_none() && !p.question().ends_with('?'));
        click(&mut p, Id::Swatch(3));
        let Some(Act::Prefs(new, true)) = click(&mut p, Id::Use(Role::Primary)) else { panic!() };
        assert_eq!((new.taste.accent, new.taste.ground), (Some(SWATCHES[4].1), Ground::Own(SWATCHES[3].1)));
        // Without a new colour the pills only show the one in use.
        assert_eq!(click(&mut p, Id::Use(Role::Accent)), None);
        assert_eq!(rgb(p.shown()), SWATCHES[4].1);
        // White as the primary colour is the white background.
        click(&mut p, Id::Swatch(1));
        click(&mut p, Id::Use(Role::Primary));
        assert_eq!(p.f.prefs.taste.ground, Ground::White);
        // The album's colour and back again.
        click(&mut p, Id::Album);
        assert_eq!((p.f.prefs.taste.accent, p.colour(Role::Accent)), (None, [200, 100, 50]));
        click(&mut p, Id::Album);
        assert_eq!(p.f.prefs.taste.accent, Some(SWATCHES[4].1));
    }

    #[test]
    fn everything_does_what_it_says() {
        let mut p = Panel::new(facts());
        for t in Tick::ALL {
            let was = p.ticked(t);
            assert!(click(&mut p, Id::Tick(t)).is_some());
            assert_eq!(p.ticked(t), !was, "{t:?}");
            click(&mut p, Id::Tick(t));
            assert_eq!(p.ticked(t), was, "{t:?}");
        }
        click(&mut p, Id::Tick(Tick::Hear));
        assert!(!p.ticked(Tick::Share) && !p.items(&wide).iter().any(|i| i.id == Id::Tick(Tick::Share) && i.on));
        click(&mut p, Id::Study);
        assert!(p.f.prefs.study);
        // The list of looks stays open while looks are ticked and unticked.
        assert_eq!(p.f.prefs.show, Show::ALL);
        assert_eq!(click(&mut p, Id::Look), None);
        for i in [3, 8, 15] {
            assert!(p.chosen(0) && p.chosen(i) || i != 3);
            assert!(matches!(click(&mut p, Id::Choice(i)), Some(Act::Prefs(_, true))));
            assert!(p.list && !p.chosen(0) && !p.chosen(i) && p.chosen(4));
        }
        assert!(p.f.prefs.study && look_text(p.f.prefs.show).starts_with("12 of 15"));
        // Everything is on again with one click.
        click(&mut p, Id::Choice(0));
        assert!((0..LOOKS).all(|i| p.chosen(i)));
        assert_eq!(click(&mut p, Id::Choice(0)), None);
        // Only one, which also leaves study mode; the last tick cannot go.
        click(&mut p, Id::Just(8));
        assert_eq!((p.f.prefs.show, p.f.prefs.study, p.list), (Show::only(Style::ALL[7]), false, true));
        assert_eq!(click(&mut p, Id::Choice(8)), None);
        assert!(p.chosen(8) && look_text(p.f.prefs.show) == label(Style::ALL[7]));
        click(&mut p, Id::Choice(1));
        assert_eq!(p.f.prefs.show, Show::only(Style::ALL[7]).flip(Style::ALL[0]));
        click(&mut p, Id::Done);
        assert!(!p.list);
        click(&mut p, Id::Look);
        let items = p.items(&wide);
        assert_eq!(p.press(&items, 700.0, 630.0), None);
        assert!(!p.list && p.release(&items, 700.0, 630.0).is_none());
        // Timing.
        for _ in 0..3 {
            click(&mut p, Id::Earlier);
        }
        assert_eq!(p.time_text(), "0.3 s earlier");
        click(&mut p, Id::OnTime);
        click(&mut p, Id::Later);
        assert_eq!((p.time_text().as_str(), p.f.prefs.offset), ("0.1 s later", -0.1));
        // Sliders follow the mouse and are saved at the end.
        let items = p.items(&wide);
        assert!(matches!(p.press(&items, 675.0, 530.0), Some(Act::Prefs(n, false)) if n.taste.size == SIZES.1));
        assert!(matches!(p.drag(&items, 100.0, 0.0), Some(Act::Prefs(n, false)) if n.taste.size == SIZES.0));
        assert!(matches!(p.release(&items, 100.0, 0.0), Some(Act::Prefs(n, true)) if n.taste.size == SIZES.0));
        for (id, act) in [
            (Id::Paste, Act::Paste), (Id::Own, Act::Own), (Id::Tap, Act::Tap), (Id::Again, Act::Again), (Id::Check, Act::Check), (Id::Log, Act::Log), (Id::Quit, Act::Quit),
            (Id::Small, Act::Small), (Id::Close, Act::Close), (Id::Song(Button::Next), Act::Song(Button::Next)), (Id::Thanks(true), Act::Thanks(true)),
        ] {
            assert_eq!(click(&mut p, id), Some(act));
        }
        for (i, g) in GROUNDS.into_iter().enumerate() {
            click(&mut p, Id::Ground(i));
            assert_eq!(p.f.prefs.taste.ground, g);
        }
        for v in [false, true] {
            click(&mut p, Id::Pair(v));
            click(&mut p, Id::Gradient(v));
            assert_eq!((p.f.prefs.taste.pair, p.f.prefs.taste.gradient), (v, v));
        }
        // Letting go somewhere else does nothing.
        let items = p.items(&wide);
        let [x, y] = middle(&items, Id::Quit);
        p.press(&items, x, y);
        assert_eq!(p.release(&items, 300.0, 300.0), None);
    }

    #[test]
    fn the_keyboard_reaches_everything() {
        let mut p = Panel::new(facts());
        let items = p.items(&wide);
        let mut seen = std::collections::HashSet::new();
        for _ in 0..items.len() {
            p.key(&items, Key::Tab);
            seen.insert(p.focus.unwrap());
        }
        assert_eq!(seen.len(), items.iter().filter(|i| i.on).count());
        p.focus = Some(Id::Look);
        p.key(&items, Key::Enter);
        assert_eq!((p.list, p.focus), (true, Some(Id::Choice(0))));
        let items = p.items(&wide);
        p.key(&items, Key::Down);
        p.key(&items, Key::Down);
        assert!(p.key(&items, Key::Enter).is_some());
        assert_eq!((p.chosen(2), p.focus, p.list), (false, Some(Id::Choice(2)), true));
        p.key(&items, Key::Tab);
        assert_eq!(p.focus, Some(Id::Just(2)));
        p.key(&items, Key::Enter);
        assert_eq!(p.f.prefs.show, Show::only(Style::ALL[1]));
        p.key(&items, Key::Up);
        assert_eq!(p.focus, Some(Id::Choice(1)));
        p.key(&items, Key::Up);
        p.key(&items, Key::Up);
        assert_eq!(p.focus, Some(Id::Done));
        p.key(&items, Key::Escape);
        assert_eq!((p.focus, p.list), (Some(Id::Look), false));
        let items = p.items(&wide);
        p.focus = Some(Id::Size);
        p.key(&items, Key::Right);
        assert_eq!(p.f.prefs.taste.size, 105);
        p.focus = Some(Id::Wheel);
        p.key(&items, Key::Right);
        assert!(p.pick.is_some());
        assert_eq!(p.key(&items, Key::Escape), None);
        assert!(p.pick.is_none());
        assert_eq!(p.key(&items, Key::Escape), Some(Act::Close));
    }

    #[test]
    fn colours_survive_the_wheel() {
        for r in (0..=255).step_by(15) {
            for g in (0..=255).step_by(15) {
                for b in (0..=255).step_by(15) {
                    let c = [r as u8, g as u8, b as u8];
                    let x = hsv(c);
                    assert_eq!(rgb(x), c, "{x:?}");
                }
            }
        }
        // What the mark points at is the colour that a click there gives.
        let mut p = Panel::new(facts());
        let items = p.items(&wide);
        for (_, c) in SWATCHES {
            p.pick = None;
            p.f.prefs.taste.accent = Some(c);
            let [x, y] = on_the_wheel(p.shown());
            p.press(&items, x, y);
            let got = rgb(p.pick.unwrap());
            assert!((0..3).all(|i| got[i].abs_diff(c[i]) <= 2), "{c:?} {got:?}");
        }
    }

    #[test]
    fn pictures_shrink_evenly() {
        let img = Image { w: 400, h: 200, px: (0..400 * 200).flat_map(|i| [(i % 400 / 2) as u8, 77, 200, 255]).collect() };
        let s = shrink(&img, [0.0, 0.0, 1.0, 1.0], 40, 20);
        assert_eq!(s.len(), 40 * 20 * 4);
        for x in 0..40 {
            let p = &s[(7 * 40 + x) * 4..][..4];
            assert!(p[0] == 200 && p[1] == 77 && p[3] == 255 && (p[2] as i32 - (x as i32 * 5 + 2)).abs() <= 1, "{x}: {p:?}");
        }
        // Larger than the picture works as well, and broken ones do no harm.
        assert_eq!(shrink(&img, [0.0, 0.0, 0.1, 0.1], 300, 100).len(), 300 * 100 * 4);
        assert_eq!(shrink(&Image { w: 9, h: 9, px: vec![] }, [0.0, 0.0, 1.0, 1.0], 5, 5).len(), 100);
        assert_eq!(wheel(50).len(), 50 * 50 * 4);
        let (w, h, px) = ground([0.5, 0.4, 0.3, 1.0], [1.0; 4], [0.0, 0.0, 0.0, 1.0], 0.5, 0.8);
        assert!(px.len() == w * h * 4 && px.chunks(4).all(|p| p[3] == 204 && p[..3].iter().all(|v| *v <= 204)));
        let mut p = vec![200u8; 40 * 4];
        darken(&mut p, 40);
        assert!(p[0] < 60 && p[39 * 4] > 180);
    }

    #[test]
    fn it_fits_on_small_screens() {
        assert_eq!(fit(1.0, [2560.0, 1392.0]), (1.0, [760, 664]));
        let (s, [w, h]) = fit(1.75, [1920.0, 1032.0]);
        assert!(s < 1.75 && h <= 1032 && w <= 1920);
        let (_, [w, h]) = fit(1.25, [1024.0, 560.0]);
        assert!(h <= 560 && w <= 1024);
    }
}
