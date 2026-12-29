//! Little pictures for words that have one. `assets/pictures.txt` lists them; the
//! drawing for line N is character U+E000 + N in our small picture font.

use crate::scene::*;
use std::collections::HashMap;
use std::sync::OnceLock;

const LIST: &str = include_str!("../assets/pictures.txt");

pub fn find(word: &str) -> Option<char> {
    static MAP: OnceLock<HashMap<&'static str, char>> = OnceLock::new();
    let map = MAP.get_or_init(|| {
        let mut m = HashMap::new();
        for (i, l) in LIST.lines().filter(|l| !l.trim().is_empty()).enumerate() {
            let c = char::from_u32(0xE000 + i as u32).unwrap();
            for w in l.split_whitespace().skip(1) {
                m.entry(w).or_insert(c);
            }
        }
        m
    });
    let low = word.to_lowercase().replace('\u{2019}', "'");
    let bare = low.trim_matches(|c: char| !c.is_alphanumeric());
    let bare = bare.strip_suffix("'s").unwrap_or(bare);
    map.get(bare).copied()
}

/// Pops up at `from`, rocks gently, and is gone by `until`.
#[allow(clippy::too_many_arguments)]
pub fn draw(st: &mut Stage, pic: char, x: f32, y: f32, size: f32, tilt: f32, from: f64, until: f64, col: Rgba) {
    if st.t < from || st.t > until {
        return;
    }
    // Pictures are a little larger than the font size says.
    let Some(s) = st.sp.sprite(&pic.to_string(), Face::Picture, (size * 0.82) as u32, false) else { return };
    let grow = move |t: f64| (1.0 - ring(t - from, 9.0)).max(0.0) * (1.0 - ease(t, until - 0.16, 0.16));
    let at = move |t: f64| pose(x, y).scale(grow(t)).roll(tilt + 0.05 * (t * 2.1).sin() as f32);
    st.letter(&s, 0, ink(col), &at);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_words_however_they_are_written() {
        let star = find("stars");
        assert!(star.is_some());
        for w in ["Stars", "STAR", "star's", "star,", "Star!", "estrellas"] {
            assert_eq!(find(w), star, "{w}");
        }
        assert_eq!(find("the"), None);
        assert_eq!(find(""), None);
        assert_ne!(find("shoes"), find("car"));
    }

    #[test]
    fn list_is_tidy() {
        let mut seen = HashMap::new();
        for l in LIST.lines() {
            assert!(l.split_whitespace().count() >= 2, "{l}");
            for w in l.split_whitespace().skip(1) {
                assert_eq!(w, w.to_lowercase());
                if let Some(o) = seen.insert(w, l) {
                    panic!("{w} is listed under both {o} and {l}");
                }
            }
        }
    }
}
