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

/// Our own drawing of an emoji, if there is one.
pub fn emoji(c: char) -> Option<char> {
    // The two hearts mean the same.
    let c = if c == '\u{2764}' { '\u{2665}' } else { c };
    let i = LIST.lines().filter(|l| !l.trim().is_empty()).position(|l| l.starts_with(c))?;
    char::from_u32(0xE000 + i as u32)
}

/// Emoji, arrows and invisible helpers. No font is trusted to know them.
pub fn odd(c: char) -> bool {
    matches!(c as u32, 0x200b..=0x200f | 0x202a..=0x202e | 0x2060..=0x206f | 0xfe00..=0xfe0f | 0xfeff | 0xfffc | 0xfffd | 0x20e3
        | 0x2190..=0x21ff | 0x2300..=0x23ff | 0x2460..=0x27bf | 0x2900..=0x297f | 0x2b00..=0x2bff | 0xe000..=0xf8ff | 0x1f000..=0x1faff | 0xe0000..=0x10ffff)
}

/// Text as it can be shown: emoji become our own drawings, and the ones we do not have
/// are left out.
pub fn plain(text: &str) -> String {
    let s: String = text.chars().filter_map(|c| if odd(c) { emoji(c) } else { Some(c) }).filter(|c| !c.is_control() || c.is_whitespace()).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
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
    fn emoji_become_drawings_or_nothing() {
        let heart = find("love").unwrap();
        assert_eq!(plain("Love \u{2764}\u{fe0f} me"), format!("Love {heart} me"));
        assert_eq!(plain("\u{1f525}"), find("fire").unwrap().to_string());
        // A family, a flag, a skin tone and an unknown sign: nothing at all is better than a box.
        assert_eq!(plain("Us \u{1f468}\u{200d}\u{1f467} \u{1f1e7}\u{1f1ec} \u{1f44b}\u{1f3fd} \u{25b6}\u{f8ff}"), format!("Us {}", find("goodbye").unwrap()));
        for same in ["Пак и пак", "夜空に光る星", "नमस्ते", "I'm OK (feat. X) - 24/7 & more…", "Beyoncé"] {
            assert_eq!(plain(same), same);
        }
        assert_eq!(plain("a \u{1f9ff}"), "a");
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
