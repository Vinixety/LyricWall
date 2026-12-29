//! Development only: reads lyrics from standard input and prints the sounds of each line,
//! words separated by "|". Used by tools/ears.
use lyricwall::sounds::{languages, sounds};
use std::io::Read;

fn main() {
    let mut t = String::new();
    std::io::stdin().read_to_string(&mut t).unwrap();
    let lines: Vec<Vec<String>> = t.lines().map(|l| l.split_whitespace().map(str::to_string).collect()).collect();
    for (l, lang) in lines.iter().zip(languages(&lines)) {
        let w: Vec<String> = l.iter().map(|w| sounds(w, lang).unwrap_or(vec![48]).iter().map(|s| s.to_string()).collect::<Vec<_>>().join(" ")).collect();
        println!("{}", w.join("|"));
    }
}
