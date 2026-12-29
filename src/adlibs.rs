//! Tells the main words of a song from the ad-libs, which are written in brackets:
//! `Counting all the stars (yeah, yeah)`. This is only about what is shown. The song
//! itself keeps every word, because learning and sharing its times depend on that.

use crate::lyrics::{Line, Song, Word};

pub struct Apart {
    pub main: Vec<Line>,
    pub asides: Vec<Line>,
}

/// Not words, only remarks about the song.
const REMARKS: &[&str] = &[
    "chorus", "verse", "bridge", "hook", "intro", "outro", "pre-chorus", "post-chorus", "refrain", "repeat", "instrumental", "interlude", "solo",
    "guitar solo", "break", "drop", "ad-libs", "ad libs", "fade out",
];

fn remark(s: &str) -> bool {
    let s = s.to_lowercase();
    let s = s.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ');
    REMARKS.contains(&s) || matches!(s, "x" | "") || (s.starts_with(|c: char| c.is_ascii_digit()) && s.trim_start_matches(|c: char| c.is_ascii_digit()) == "x")
}

const OPEN: [char; 4] = ['(', '[', '\u{ff08}', '\u{ff3b}'];
const CLOSE: [char; 4] = [')', ']', '\u{ff09}', '\u{ff3d}'];

/// For every word: 0 = a main word, otherwise the number of the bracket it is in.
fn brackets(raw: &str, words: &[Word]) -> Vec<u32> {
    let first = raw.chars().find(|c| OPEN.contains(c) || CLOSE.contains(c));
    let Some(first) = first else { return vec![0; words.len()] };
    // A bracket that was opened in an earlier line.
    let mut depth = CLOSE.contains(&first) as u32;
    let mut group = depth;
    let mut at = 0;
    let mut out = Vec::with_capacity(words.len());
    let mut walk = |s: &str, depth: &mut u32| {
        for c in s.chars() {
            if OPEN.contains(&c) {
                if *depth == 0 {
                    group += 1;
                }
                *depth += 1;
            } else if CLOSE.contains(&c) {
                *depth = depth.saturating_sub(1);
            }
        }
        group
    };
    for w in words {
        let mut group = walk("", &mut depth);
        if let Some(i) = raw[at..].find(w.text.as_str()) {
            group = walk(&raw[at..at + i], &mut depth);
            at += i;
        }
        out.push(if depth > 0 { group } else { 0 });
        if raw[at..].starts_with(w.text.as_str()) {
            walk(&w.text, &mut depth);
            at += w.text.len();
        }
    }
    out
}

/// Ad-libs that follow each other faster than this are shown as one.
const TOGETHER: f64 = 0.45;

pub fn apart(song: &Song) -> Apart {
    let all = || Apart { main: song.lines.clone(), asides: vec![] };
    let marks: Vec<Vec<u32>> = song.lines.iter().enumerate().map(|(n, l)| song.raw.get(n).map_or(vec![0; l.words.len()], |r| brackets(r, &l.words))).collect();
    let words = marks.iter().flatten().count();
    let inside = marks.iter().flatten().filter(|m| **m > 0).count();
    // Somebody who puts half of the song into brackets means something else.
    if inside == 0 || inside * 2 > words {
        return all();
    }
    let mut out = Apart { main: vec![], asides: vec![] };
    for (l, m) in song.lines.iter().zip(&marks) {
        let main: Vec<Word> = l.words.iter().zip(m).filter(|w| *w.1 == 0).map(|w| w.0.clone()).collect();
        if !main.is_empty() {
            out.main.push(Line { words: main });
        }
        let mut i = 0;
        while i < m.len() {
            let n = m[i..].iter().take_while(|x| **x == m[i]).count();
            let words = l.words[i..i + n].to_vec();
            if m[i] > 0 && !remark(&Line { words: words.clone() }.text()) {
                match out.asides.last_mut() {
                    Some(a) if words[0].start - a.words[0].start < TOGETHER && a.words.len() + n <= 6 => a.words.extend(words),
                    _ => out.asides.push(Line { words }),
                }
            }
            i += n;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::parse_lrc;

    fn split(src: &str) -> (Vec<String>, Vec<String>) {
        let a = apart(&parse_lrc(src, 60.0).unwrap());
        let text = |l: &[Line]| l.iter().map(|l| l.text()).collect();
        (text(&a.main), text(&a.asides))
    }

    #[test]
    fn brackets_go_to_the_side() {
        let (main, asides) = split("[00:01.00]Counting all the stars (yeah, yeah)\n[00:05.00](Let's go) on and on (on) again\n[00:09.00](Ooh)\n[00:12.00]Home");
        assert_eq!(main, ["Counting all the stars", "on and on again", "Home"]);
        assert_eq!(asides, ["yeah yeah", "Let's go", "on", "Ooh"]);
    }

    #[test]
    fn the_times_stay() {
        let song = parse_lrc("[00:01.00]Paper boats (oh no) on the water\n[00:05.00]Again", 9.0).unwrap();
        let a = apart(&song);
        let all: Vec<&Word> = song.lines.iter().flat_map(|l| &l.words).collect();
        for w in a.main.iter().chain(&a.asides).flat_map(|l| &l.words) {
            assert!(all.contains(&w));
        }
        assert_eq!(a.main.iter().chain(&a.asides).map(|l| l.words.len()).sum::<usize>(), all.len());
    }

    #[test]
    fn odd_brackets_do_no_harm() {
        // Open over two lines, never closed, the same word outside and inside, full-width.
        let (main, asides) = split("[00:01.00]one two three (four\n[00:05.00]five) six seven eight\n[00:09.00]yeah (yeah) nine ten\n[00:13.00]\u{591c}\u{7a7a}\u{306b}\u{5149}\u{308b}\u{661f}\u{ff08}\u{591c}\u{ff09}\n[00:17.00]so it goes (and");
        assert_eq!(main[..3], ["one two three", "six seven eight", "yeah nine ten"]);
        assert_eq!(asides[..3], ["four", "five", "yeah"]);
        assert!(asides[3] == "\u{591c}" && asides[4] == "and", "{asides:?}");
        // Remarks are not sung at all.
        let (main, asides) = split("[00:01.00](Verse 1)\n[00:03.00]Down by the river we go (x2)\n[00:09.00](Chorus)\n[00:11.00]All the way home tonight (hey)");
        assert_eq!((main, asides), (vec!["Down by the river we go".into(), "All the way home tonight".into()], vec!["hey".into()]));
    }

    #[test]
    fn a_song_in_brackets_stays_a_song() {
        let (main, asides) = split("[00:01.00](We were chasing lanterns)\n[00:05.00](Over the water)\n[00:09.00]Home");
        assert_eq!((main.len(), asides.len()), (3, 0));
        let (main, asides) = split("[00:01.00]No brackets here");
        assert_eq!((main.len(), asides.len()), (1, 0));
    }

    #[test]
    fn fast_ones_stay_together() {
        let (_, asides) = split("[00:01.00]Running through the city all night long (go) (go) (go)\n[00:04.00]And we never stop\n[00:07.00]Home");
        assert!(asides.len() < 3 && asides.iter().map(|a| a.split(' ').count()).sum::<usize>() == 3, "{asides:?}");
    }
}
