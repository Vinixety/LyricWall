//! Developer tool: renders frames to raw BGRA files. Not part of the shipped app.
//! devrender <style|all> <w> <h> <song.lrc> <cover.ppm> <out.bgra> <t0> <t1> <fps>
#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    use lyricwall::styles::{seed, Plan, Show};
    use lyricwall::{art, gfx, lyrics};
    use std::io::Write;
    use windows::Win32::Graphics::Direct3D11::*;
    let _ = lyricwall::LOGGER.set(Box::new(|s| eprintln!("{s}")));
    let a: Vec<String> = std::env::args().collect();
    let n = |i: usize| a[i].parse::<f64>().unwrap();
    let show = Show::read(&a[1]);
    let (w, h) = (n(2) as u32, n(3) as u32);
    let mut song = lyrics::parse_lrc(&std::fs::read_to_string(&a[4]).unwrap(), 76.0).unwrap();
    // LRC files with this mark are drawn as if they came from Unison.
    if a[4].contains("credit") {
        song.credit = Some(lyricwall::unison::Credit { name: "Somebody".into(), song: String::new(), person: String::new() });
    }
    let song = lyrics::with_title(Some(&song), "Paper Lanterns", "The Test Pattern", 76.0);
    // An optional tenth argument gives another order of styles.
    let seed = a.get(10).map_or(seed("Paper Lanterns", "The Test Pattern"), |v| v.parse().unwrap());
    let plan = Plan::new(&song, seed, show);
    for p in &plan.parts {
        eprintln!("{:6.2} {:?}", p.start, p.style);
    }

    let ppm = std::fs::read(&a[5]).unwrap();
    let mut it = ppm.splitn(4, |b| *b == b'\n');
    it.next();
    let dims: Vec<usize> = String::from_utf8_lossy(it.next().unwrap()).split(' ').map(|v| v.parse().unwrap()).collect();
    it.next();
    let px = it.next().unwrap().chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    // An eleventh one gives lines of the settings file, for example "background=navy;size=80".
    let settings = a.get(11).cloned().unwrap_or_default();
    let taste = lyricwall::theme::Taste::read(|k| settings.split(';').find_map(|l| l.strip_prefix(k)?.strip_prefix('=')).map(str::to_string));
    let cover = art::Image { w: dims[0], h: dims[1], px };
    let mut r = gfx::Renderer::new(taste.colours(&art::palette(&cover, seed), seed)).unwrap();
    let today = lyricwall::scene::Today { time: "3:27".into(), date: "Sunday, December 20".into(), alpha: 1.0 };
    // Pictures for looking at are complete; for measuring, everything is as in the program.
    if a[6] != "-" {
        r.patience = std::time::Duration::from_secs(10);
    }
    let s = r.image_surface(w, h).unwrap();
    let pages = lyricwall::study::Pages::new(&song);
    if a[1] == "study" {
        unsafe {
            let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
        }
        let dir = std::path::Path::new(&a[5]).parent().unwrap().to_path_buf();
        for n in seed.saturating_sub(7)..=seed + 1 {
            let f = ["k_sunset", "k_grey", "k_green", "k_pastel", "cover"][n as usize % 5];
            let ppm = std::fs::read(dir.join(format!("{f}.ppm"))).unwrap();
            let mut it = ppm.splitn(4, |b| *b == b'\n').skip(1);
            let d: Vec<usize> = String::from_utf8_lossy(it.next().unwrap()).split(' ').map(|v| v.parse().unwrap()).collect();
            let px = it.nth(1).unwrap().chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect();
            r.add_cover(n, 0, &art::Image { w: d[0], h: d[1], px }).unwrap();
        }
    }
    let mut out = (a[6] != "-").then(|| std::fs::File::create(&a[6]).unwrap());
    let mut slow: Vec<(f64, f64)> = Vec::new();
    let (t0, t1, fps) = (n(7), n(8), n(9));
    let staging = unsafe {
        let mut d = D3D11_TEXTURE2D_DESC::default();
        s.target.GetDesc(&mut d);
        d.Usage = D3D11_USAGE_STAGING;
        d.BindFlags = 0;
        d.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        let mut t = None;
        r.dev.CreateTexture2D(&d, None, Some(&mut t)).unwrap();
        t.unwrap()
    };
    // The music for the instrumentals: our own little tune, played at song time.
    let mut ears = lyricwall::sound::Analyser::new(44_100.0);
    let mut heard = (t0 - 3.0).max(0.0);
    let mut travel = 0.0;
    let mut listen = |to: f64| {
        if to > heard {
            ears.push(lyricwall::sound::tune(44_100.0, heard, to - heard, 8.0).into_iter());
            travel += ears.now.speed() * (to - heard);
            heard = to;
        }
        lyricwall::sound::Sound { travel, ..ears.now }
    };
    let (mut worst, mut total, mut worst_at, mut frames) = (std::time::Duration::ZERO, std::time::Duration::ZERO, 0.0, 0);
    for f in 0..=((t1 - t0) * fps).round() as usize {
        let pos = t0 + f as f64 / fps;
        let sound = listen(pos);
        let c = std::time::Instant::now();
        if a[1] == "study" {
            // The song changes at second 6; before that, `tenth argument` covers are done.
            let (n, since) = if pos < 6.0 { (seed, 100.0) } else { (seed + 1, pos - 6.0) };
            let spin = [pos as f32 * 3.49, 3.49 / 60.0];
            r.draw_study(&s, &gfx::Moment { pages: &pages, pos, clock: pos, now: pos, through: (pos / 76.0) as f32, spin, cover: Some((n, n.saturating_sub(7), since)), adlibs: true }).unwrap();
        } else {
            r.draw(&s, &gfx::Frame { plan: &plan, pos, clock: 40.0 + pos * taste.pace(), now: 40.0 + pos, sound, taste, today: &today, cover: Some((1, &cover)) });
        }
        r.end_frame();
        let took = c.elapsed();
        if took > worst {
            worst = took;
            worst_at = pos;
        }
        total += took;
        frames += 1;
        if out.is_none() {
            // Only measuring: wait for the graphics, but keep nothing.
            slow.push((took.as_secs_f64() * 1000.0, pos));
            continue;
        }
        unsafe {
            r.ctx.CopyResource(&staging, &s.target);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            r.ctx.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut m)).unwrap();
            for y in 0..h as usize {
                let row = (m.pData as *const u8).add(y * m.RowPitch as usize);
                out.as_mut().unwrap().write_all(std::slice::from_raw_parts(row, w as usize * 4)).unwrap();
            }
            r.ctx.Unmap(&staging, 0);
        }
    }
    eprintln!("CPU per frame: slowest {worst:?} at {worst_at:.2} s, average {:?}", total / frames);
    slow.sort_by(|a, b| b.0.total_cmp(&a.0));
    if !slow.is_empty() {
        let over = |ms: f64| slow.iter().filter(|s| s.0 > ms).count();
        eprintln!("{} frames, over 8 ms: {}, over 16 ms: {}, worst {:.1?}", slow.len(), over(8.0), over(16.0), &slow[..6.min(slow.len())]);
    }
}
