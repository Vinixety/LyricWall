//! Developer tool: starts and releases the graphics repeatedly, to look for leaks.
#[cfg(not(windows))]
fn main() {}
#[cfg(windows)]
fn main() {
    use lyricwall::styles::{Plan, Show};
    use lyricwall::{art, gfx, lyrics};
    let song = lyrics::parse_lrc(include_str!("../../tests/data/demo.lrc"), 76.0).unwrap();
    let plan = Plan::new(&song, 5, Show::ALL);
    let cover = art::stand_in(&art::invented(1));
    for n in 0..std::env::args().nth(1).unwrap().parse::<u32>().unwrap() {
        let mut r = gfx::Renderer::new(art::invented(1)).unwrap();
        let dev = r.device();
        let s = r.image_surface(1280, 720).unwrap();
        for f in 0..34 {
            r.draw(&s, &gfx::Frame { plan: &plan, pos: 2.0 + f as f64 * 2.0, clock: f as f64, now: f as f64, sound: lyricwall::sound::Sound::calm(f as f64), taste: Default::default(), today: &lyricwall::scene::NEVER, cover: Some((1, &cover)) });
            r.end_frame();
        }
        drop(s);
        drop(r);
        // Only our own handle should be left; anything above 1 would be a leak.
        println!("cycle {n}: device references left = {}", gfx::references(&dev));
        drop(dev);
        std::thread::sleep(std::time::Duration::from_millis(400));
    }
}
