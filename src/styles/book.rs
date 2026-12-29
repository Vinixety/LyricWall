//! Book page: the line being sung stands in bold in the middle of a printed page and a
//! highlighter follows the singer. For every line the page whips to another place.

use crate::lyrics::Line;
use crate::scene::*;
use crate::styles::LEAD;
use std::sync::OnceLock;

// Written for this app, so there is no book that could mind.
const PROSE: &str = "The lamp by the window had been burning since noon, and nobody had thought to turn it down. \
Outside, the last tram rolled past the bakery and took its small yellow light around the corner. She folded the map \
along its oldest crease and set it beside the cup. There were eleven stairs to the landing, and the seventh one \
always answered back. He counted them anyway, the way other people count sheep. In the evenings the harbour smelled \
of rope and oranges, and the gulls argued over nothing until the bells began. Someone had left a blue umbrella \
leaning on the gate, still open, as though the rain might return for it. The letter was short and said only that \
the garden was doing well. By the time the kettle sang, the whole street had gone quiet, and the snow had started \
to cover the footprints one by one. They spoke about trains, and summers, and the price of apples, and never once \
about the reason they had come. It was enough to sit there and listen to the clock being patient.";

const PROSE_BG: &str = "Лампата до прозореца светеше от обяд и никой не се беше сетил да я намали. Навън последният \
трамвай мина покрай фурната и отнесе малката си жълта светлина зад ъгъла. Тя сгъна картата по най-старата ѝ гънка и \
я остави до чашата. До площадката имаше единадесет стъпала и седмото винаги скърцаше в отговор. Вечер пристанището \
ухаеше на въжета и портокали, а чайките спореха за нищо, докато не забият камбаните. Някой беше забравил син чадър \
до портата, още отворен, сякаш дъждът щеше да се върне за него. Писмото беше кратко и казваше само, че градината е \
добре. Докато чайникът запее, цялата улица беше утихнала, а снегът покриваше стъпките една по една. Говориха за \
влакове, за лета и за цената на ябълките, но нито веднъж за причината, поради която бяха дошли. Стигаше им да седят \
там и да слушат търпеливия часовник.";

/// A few words at a time, so that pages can share their pictures.
fn prose(cyrillic: bool) -> &'static [String] {
    static TEXT: OnceLock<[Vec<String>; 2]> = OnceLock::new();
    let cut = |s: &str| s.split_whitespace().collect::<Vec<_>>().chunks(4).map(|c| c.join(" ")).collect();
    &TEXT.get_or_init(|| [cut(PROSE), cut(PROSE_BG)])[cyrillic as usize]
}

const WHIP: f64 = 0.38;

/// When the camera arrives at line `i`.
fn arrive(lines: &[Line], i: usize) -> f64 {
    lines[i].words[0].start + 0.03
}

pub fn draw(st: &mut Stage, lines: &[Line], seed: u32) {
    let t = st.t;
    // In the middle of a whip everything is a blur, and that is where pages change.
    let i = (1..lines.len()).take_while(|&i| arrive(lines, i) - WHIP * 0.5 <= t).last().unwrap_or(0);
    let v = st.v;
    let em = (v.h * 0.098).min(v.w * 0.088) * st.size;
    let pitch = em * 1.44;
    let bold = em * 0.93;
    let space = em * 0.27;
    let cyrillic = lines.iter().flat_map(|l| &l.words).any(|w| w.text.chars().any(|c| matches!(c, '\u{0400}'..='\u{04ff}')));
    let text = prose(cyrillic);
    let words = &lines[i].words;

    let mut x = 0.0;
    let place: Vec<(f32, f32)> = words
        .iter()
        .map(|w| {
            let n = st.sp.measure(&w.text, Face::Sans) * bold;
            let p = (x, n);
            x += n + space;
            p
        })
        .collect();
    let long = x - space;
    // How far the highlighter has come.
    let head = |t: f64| -> f32 {
        let mut h = 0f32;
        for (w, p) in words.iter().zip(&place) {
            if t >= w.start - LEAD {
                let f = ((t - w.start + LEAD) / (w.end - w.start).clamp(0.10, 1.2)) as f32;
                h = h.max(p.0 + p.1 * f.min(1.0));
            }
        }
        h
    };
    let at0 = [-v.w * (0.22 + 0.10 * rnd(seed, 60 + i as u32)), v.h * (-0.10 + 0.14 * rnd(seed, 80 + i as u32))];
    let begin = arrive(lines, i);
    // The camera looks at the average of what is about to be sung.
    let pan = |t: f64| -> f32 {
        let soon = (0..8).map(|k| head(t - 0.3 + k as f64 * 0.2)).sum::<f32>() / 8.0;
        (soon + at0[0] - v.w * 0.02).clamp(0.0, (long + at0[0] - v.w * 0.30).max(0.0)) + v.w * 0.012 * age(t, begin).clamp(-1.0, 9.0)
    };
    let whip = |k: usize, t: f64| -> f32 {
        let u = ((t - arrive(lines, k)) / WHIP + 1.0).clamp(0.0, 1.0) as f32;
        u * u * u * (u * (u * 6.0 - 15.0) + 10.0)
    };
    let way = |k: usize| {
        let a = 0.35 + 0.75 * rnd(seed, 40 + k as u32) + if k % 2 == 0 { std::f32::consts::PI } else { 0.0 };
        [a.cos() * v.w * 1.9, a.sin() * v.h * 1.7]
    };
    let camera = |t: f64| -> [f32; 2] {
        let mut c = [at0[0] - pan(t), at0[1]];
        if i > 0 {
            let (e, d) = (1.0 - whip(i, t), way(i));
            c = [c[0] + d[0] * e, c[1] + d[1] * e];
        }
        if i + 1 < lines.len() {
            let (e, d) = (whip(i + 1, t), way(i + 1));
            c = [c[0] - d[0] * e, c[1] - d[1] * e];
        }
        c
    };
    // Everything on the page moves alike, so two moments are all we need.
    const BACK: f64 = 0.02;
    let (now, was) = (camera(t), camera(t - BACK));
    let tilt = 0.045 * (rnd(seed, 20 + i as u32) - 0.5);
    let on_page = move |time: f64, x: f32, y: f32| -> Pose {
        let f = ((t - time) / BACK) as f32;
        let (sn, cs) = tilt.sin_cos();
        let (x, y) = (x + now[0] + (was[0] - now[0]) * f, y + now[1] + (was[1] - now[1]) * f);
        pose(x * cs - y * sn, x * sn + y * cs).roll(tilt)
    };

    let h = head(t);
    if h > 0.0 {
        let (w, tall) = (h + em * 0.24, em * 1.16);
        let n = st.out.len();
        st.block(Fill::Pen, w, tall, ink(st.pal.pen), &|t| on_page(t, w * 0.5 - em * 0.12, 0.0));
        st.out[n..].iter_mut().for_each(|q| q.extra = rnd(seed, 100 + i as u32));
    }

    let (left, right) = (-v.w * 0.54 - now[0], v.w * 0.54 - now[0]);
    let body = ink(mix4(st.pal.ink, st.pal.light[0], 0.16));
    let base = i * 7 + (rnd(seed, 9) * text.len() as f32) as usize;
    let piece = |st: &mut Stage, g: usize, x: f32, y: f32| -> f32 {
        let s = &text[g % text.len()];
        let n = st.sp.measure(s, Face::Book) * em;
        if x < right && x + n > left {
            if let Some(sp) = st.sp.sprite(s, Face::Book, em as u32, false) {
                st.letter(&sp, 0, body, &|t| on_page(t, x + n * 0.5, y));
            }
        }
        n + space
    };
    let row = |y: f32| ((y - now[1]) / pitch) as i32;
    for r in row(-v.h * 0.60) - 1..=row(v.h * 0.60) + 1 {
        let y = r as f32 * pitch;
        if r == 0 {
            // Around the lyrics the text runs on in both directions.
            let (mut x, mut g) = (long + space, base);
            while x < right {
                x += piece(st, g, x, y);
                g += 1;
            }
            let (mut x, mut g) = (0.0, base + text.len() * 50);
            while x > left {
                g -= 1;
                x -= st.sp.measure(&text[g % text.len()], Face::Book) * em + space;
                piece(st, g, x, y);
            }
            continue;
        }
        let mut g = (base as i32 + r * 11).rem_euclid(text.len() as i32) as usize;
        let mut x = -v.w * (2.6 + 0.4 * rnd(seed ^ i as u32, (r + 500) as u32));
        while x < right {
            x += piece(st, g, x, y);
            g += 1;
        }
    }
    for (w, p) in words.iter().zip(&place) {
        if p.0 > right || p.0 + p.1 < left {
            continue;
        }
        if let Some(s) = st.sp.sprite(&w.text, Face::Sans, bold as u32, false) {
            st.letter(&s, 0, ink(st.pal.ink), &|t| on_page(t, p.0 + p.1 * 0.5, 0.0));
        }
    }
}
