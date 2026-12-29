//! Developer tool: runs the searches for one song and shows what would be used.
//! devnet <title> <artist> <seconds> [image]
#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    use lyricwall::{find, media, net};
    let a: Vec<String> = std::env::args().collect();
    let mut replies = Vec::new();
    for q in find::queries(&a[1], &a[2]) {
        match net::search(&q) {
            Ok(j) => {
                println!("{q:?}: {} bytes", j.len());
                replies.push(j);
            }
            Err(e) => println!("{q:?}: {e}"),
        }
        let best = find::pick(&replies, &a[1], &a[2], a[3].parse().unwrap());
        if let Some((s, fit)) = &best {
            println!("  {fit:?}, {} lines, word synced: {}, first word {:?}", s.lines.len(), s.word_synced, s.lines[0].words[0]);
            if *fit == find::Fit::Good {
                break;
            }
        }
    }
    if let Some(f) = a.get(4) {
        unsafe {
            let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
        }
        let i = media::decode(&std::fs::read(f).unwrap()).unwrap();
        println!("image {}x{} first pixel {:?}", i.w, i.h, &i.px[..4]);
    }
}
