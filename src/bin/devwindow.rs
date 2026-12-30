//! Draws LyricWall's window into a file, without opening it.
//! devwindow OUT.bgra SCALE clear|solid "settings" COVER.ppm none|pick|list|note|hover [TITLE ARTIST]

#[cfg(windows)]
fn main() {
    use lyricwall::panel::{Facts, Id, Role, SWATCHES};
    use lyricwall::state::Prefs;
    use lyricwall::theme::{bytes, Taste};
    let a: Vec<String> = std::env::args().collect();
    unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
    }
    let taste = Taste::read(|k| a[4].split(';').find_map(|p| p.strip_prefix(k)?.strip_prefix('=')).map(String::from));
    let raw = std::fs::read(&a[5]).unwrap();
    // P6, width, height, 255.
    let mut at = 0;
    let head: Vec<usize> = (0..4)
        .map(|_| {
            let s: String = raw[at..].iter().take_while(|b| !b.is_ascii_whitespace()).map(|b| *b as char).collect();
            at += s.len() + 1;
            s.trim_start_matches('P').parse().unwrap()
        })
        .collect();
    let cover = lyricwall::art::Image { w: head[1], h: head[2], px: raw[at..].chunks(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect() };
    let palette = lyricwall::art::palette(&cover, 1);
    let facts = Facts {
        prefs: Prefs { taste, study: a[6] == "study", ..Default::default() },
        autostart: true,
        title: a.get(7).cloned().unwrap_or("Paper Lanterns".into()),
        artist: a.get(8).cloned().unwrap_or("The Test Pattern".into()),
        status: "Words timed one by one".into(),
        present: a[6] != "empty",
        playing: a[6] != "hover",
        credit: (a[6] == "note").then(|| "somebody".to_string()),
        tappable: a[6] != "empty",
        learned: a[6] == "note",
        key: true,
        album: [bytes(palette.flow[0]), bytes(palette.trio[0])],
        checking: false,
    };
    let kind = a[6].clone();
    let change = |p: &mut lyricwall::panel::Panel| match kind.as_str() {
        "pick" => {
            p.click(Id::Swatch(4));
        }
        "primary" => {
            p.click(Id::Use(Role::Primary));
        }
        "own" => {
            p.pick = Some(lyricwall::panel::hsv(SWATCHES[3].1));
            p.click(Id::Use(Role::Primary));
        }
        "list" => {
            p.click(Id::Look);
            [3, 5, 8, 12].iter().for_each(|i| p.click(Id::Choice(*i)).map_or((), |_| ()));
            p.hot = Some(Id::Choice(4));
        }
        "one" => {
            p.click(Id::Look);
            p.click(Id::Just(15));
            p.hot = Some(Id::Just(6));
        }
        "hover" => {
            p.hot = Some(Id::Close);
            p.focus = Some(Id::Size);
        }
        _ => {}
    };
    let note = if kind == "note" { "You have the newest version (2.4.0)." } else { "" };
    let (size, px) = lyricwall::window::picture(facts, &cover, &palette, a[2].parse().unwrap(), a[3] == "clear", change, note).expect("no picture");
    std::fs::write(&a[1], px).unwrap();
    println!("{} {}", size[0], size[1]);
}

#[cfg(not(windows))]
fn main() {}
