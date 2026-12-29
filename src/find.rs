//! Finding the right lyrics: which searches to try, and which hit is this song.
//!
//! Every search contains the song title and/or artist and nothing else.

use crate::lyrics::{lrc_lines, parse_lrc, parse_lyricsfile, untimed, Song};
use crate::share::Record;

/// One search on LRCLIB.
#[derive(Clone, Debug, PartialEq)]
pub enum Query {
    Fields { title: String, artist: String },
    Words(String),
}

/// How well the lyrics fit the recording.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fit {
    /// Timed for a recording of the same length.
    Good,
    /// Timed for a slightly longer or shorter version.
    Near,
    /// Only the words exist; the timing is a guess.
    Guessed,
}

/// The searches worth trying, best first. Later ones are only used while nothing
/// fitting has been found.
pub fn queries(title: &str, artist: &str) -> Vec<Query> {
    let (t, a) = (simple_title(title), first_artist(artist));
    if title.is_empty() || a.is_empty() || a == "Spotify" {
        return vec![]; // adverts and announcements
    }
    let fields = |t: &str, a: &str| Query::Fields { title: t.to_string(), artist: a.to_string() };
    let mut out = vec![fields(title, artist), fields(&t, &a)];
    // The same title in the other alphabet: "Pak i pak" is also filed as "Пак и пак".
    let cyrillic = |s: &str| s.chars().any(is_cyrillic);
    if cyrillic(&t) || cyrillic(&a) {
        out.push(fields(&latin(&t), &latin(&a)));
        out.push(fields(&t, &latin(&a)));
    } else if t.is_ascii() && t.chars().any(|c| c.is_alphabetic()) {
        out.push(fields(&to_cyrillic(&t), &a));
        out.push(fields(&to_cyrillic(&t), &to_cyrillic(&a)));
    }
    // Any order, any field: finds "Artist - Title" uploads.
    out.push(Query::Words(format!("{t} {a}")));
    // Everything by this artist, for titles that are spelled differently.
    out.push(Query::Words(a));
    let mut seen: Vec<Query> = Vec::new();
    for q in out {
        if !seen.contains(&q) {
            seen.push(q);
        }
    }
    seen
}

/// Chooses the best hit from everything found so far.
pub fn pick<S: AsRef<str>>(replies: &[S], title: &str, artist: &str, duration: f64) -> Option<(Song, Fit)> {
    let mut best: Option<(Fit, f64, Song)> = None;
    for r in replies {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(r.as_ref()) else { continue };
        for hit in v.as_array().into_iter().flatten() {
            let text = |k: &str| hit[k].as_str().filter(|s| !s.trim().is_empty());
            let (name, by) = (text("trackName").unwrap_or(""), text("artistName").unwrap_or(""));
            if hit["instrumental"].as_bool() == Some(true) || !same_song(name, by, title, artist) {
                continue;
            }
            let d = hit["duration"].as_f64().unwrap_or(0.0);
            let off = if duration > 0.0 && d > 0.0 { (d - duration).abs() } else { 3.0 };
            let mut score = off;
            if fold(name) != fold(title) {
                score += if fold(name) == fold(&simple_title(title)) { 1.0 } else { 2.0 };
            }
            let mut found = None;
            if off <= 15.0 {
                if let Some(s) = text("lyricsfile").and_then(|y| parse_lyricsfile(y, duration)).filter(|s| s.word_synced) {
                    score -= 3.0;
                    found = Some(s);
                }
                found = found.or_else(|| text("syncedLyrics").and_then(|s| parse_lrc(s, duration)));
            }
            // A different length means a different edit, so its times may be off.
            let mut fit = if off <= 6.0 { Fit::Good } else { Fit::Near };
            if found.is_none() {
                fit = Fit::Guessed;
                let plain = text("plainLyrics").map(str::to_string).or_else(|| text("syncedLyrics").map(without_stamps));
                found = plain.and_then(|p| untimed(&p, duration));
            }
            let Some(song) = found else { continue };
            if best.as_ref().is_none_or(|b| (fit, score) < (b.0, b.1)) {
                let lines = text("syncedLyrics").map(lrc_lines).unwrap_or_default().into_iter().map(|l| (l.start, l.text)).collect();
                let is = |k: &str| hit[k].as_str().unwrap_or("").to_string();
                let record = Record { title: is("trackName"), artist: is("artistName"), album: is("albumName"), duration: d, plain: text("plainLyrics").map(str::to_string), lines };
                best = Some((fit, score, Song { record: Some(record), ..song }));
            }
        }
    }
    best.map(|b| (b.2, b.0))
}

fn without_stamps(s: &str) -> String {
    s.lines().map(|l| l.rsplit_once(']').map_or(l, |x| x.1)).collect::<Vec<_>>().join("\n")
}

/// Is this hit really the song that is playing?
pub(crate) fn same_song(name: &str, by: &str, title: &str, artist: &str) -> bool {
    let (want, have) = (plain(&simple_title(title)), plain(&simple_title(name)));
    let (me, them) = (plain(&first_artist(artist)), plain(by));
    if want.is_empty() || have.is_empty() || me.is_empty() || them.is_empty() {
        return false;
    }
    let alike = |a: &str, b: &str| {
        // One wrong letter in every five is only another spelling.
        a == b || (a.len().min(b.len()) >= 4 && distance(a, b) * 5 <= a.chars().count().max(b.chars().count()))
    };
    // Some uploads put the artist in the title: "Duper - Pak i pak".
    let full = plain(name);
    let inside = full.contains(&want) && full.contains(&me);
    let artist_ok = them.contains(&me) || me.contains(&them) || alike(&me, &them);
    (artist_ok && alike(&want, &have)) || inside
}

/// Does a file called `stem` belong to this song? ("Artist - Title")
pub fn names(stem: &str, title: &str, artist: &str) -> bool {
    let s = plain(stem);
    let t = plain(&simple_title(title));
    !t.is_empty() && (s == plain(&first_artist(artist)) + &t || s == plain(artist) + &t)
}

fn fold(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

/// Letters and digits only, in simple Latin letters, so spellings can be compared.
fn plain(s: &str) -> String {
    fold(&latin(s))
}

/// Number of letters to change, add or remove to get from one to the other.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut diag = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let next = (diag + (x != *y) as usize).min(row[j] + 1).min(row[j + 1] + 1);
            diag = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

fn is_cyrillic(c: char) -> bool {
    ('\u{0400}'..='\u{052f}').contains(&c)
}

/// Cyrillic and accented letters written with plain Latin ones.
fn latin(s: &str) -> String {
    const CYR: [(char, &str); 47] = [
        ('а', "a"), ('б', "b"), ('в', "v"), ('г', "g"), ('д', "d"), ('е', "e"), ('ж', "zh"), ('з', "z"),
        ('и', "i"), ('й', "y"), ('к', "k"), ('л', "l"), ('м', "m"), ('н', "n"), ('о', "o"), ('п', "p"),
        ('р', "r"), ('с', "s"), ('т', "t"), ('у', "u"), ('ф', "f"), ('х', "h"), ('ц', "ts"), ('ч', "ch"),
        ('ш', "sh"), ('щ', "sht"), ('ъ', "a"), ('ы', "y"), ('ь', ""), ('э', "e"), ('ю', "yu"), ('я', "ya"),
        ('ё', "yo"), ('є', "ye"), ('і', "i"), ('ї', "yi"), ('ґ', "g"), ('ђ', "dj"), ('ј', "j"), ('љ', "lj"),
        ('њ', "nj"), ('ћ', "c"), ('џ', "dz"), ('ѓ', "gj"), ('ќ', "kj"), ('ѕ', "dz"), ('ў', "u"),
    ];
    const ACCENTS: [(char, &str); 13] = [
        ('a', "àáâãäåāăą"), ('c', "çćĉċč"), ('d', "ďđð"), ('e', "èéêëēĕėęě"), ('g', "ĝğġģ"), ('i', "ìíîïĩīĭįı"),
        ('l', "ĺļľŀł"), ('n', "ñńņňŉ"), ('o', "òóôõöøōŏő"), ('r', "ŕŗř"), ('s', "śŝşšș"), ('u', "ùúûüũūŭůűų"), ('z', "źżž"),
    ];
    let mut out = String::new();
    for c in s.chars() {
        let low = c.to_lowercase().next().unwrap_or(c);
        let new = CYR.iter().find(|m| m.0 == low).map(|m| m.1.to_string()).or_else(|| {
            let more = match low { 't' => "", 'ț' | 'ţ' | 'ť' => "t", 'ý' | 'ÿ' => "y", 'ß' => "ss", 'æ' => "ae", 'œ' => "oe", 'þ' => "th", _ => "" };
            if more.is_empty() { ACCENTS.iter().find(|m| m.1.contains(low)).map(|m| m.0.to_string()) } else { Some(more.to_string()) }
        });
        match new {
            Some(n) if c != low => {
                let mut it = n.chars();
                out.extend(it.next().into_iter().flat_map(|c| c.to_uppercase()));
                out.extend(it);
            }
            Some(n) => out.push_str(&n),
            None => out.push(c),
        }
    }
    out
}

/// Latin letters written in Cyrillic, the way Bulgarian titles are.
fn to_cyrillic(s: &str) -> String {
    const MAP: [(&str, &str); 37] = [
        ("sht", "щ"), ("zh", "ж"), ("ch", "ч"), ("sh", "ш"), ("ts", "ц"), ("yu", "ю"), ("ya", "я"), ("ia", "ия"), ("yo", "йо"), ("iu", "ю"),
        ("a", "а"), ("b", "б"), ("c", "ц"), ("d", "д"), ("e", "е"), ("f", "ф"), ("g", "г"), ("h", "х"), ("i", "и"), ("j", "дж"),
        ("k", "к"), ("l", "л"), ("m", "м"), ("n", "н"), ("o", "о"), ("p", "п"), ("q", "я"), ("r", "р"), ("s", "с"), ("t", "т"),
        ("u", "у"), ("v", "в"), ("w", "в"), ("x", "кс"), ("y", "й"), ("z", "з"), ("4", "ч"),
    ];
    let low = s.to_lowercase();
    let mut rest = low.as_str();
    let mut out = String::new();
    while let Some(c) = rest.chars().next() {
        // Digits are only letters when they stand inside a word ("4asa").
        let hit = MAP.iter().find(|m| rest.starts_with(m.0) && (m.0 != "4" || rest[1..].starts_with(|c: char| c.is_alphabetic())));
        match hit {
            Some(m) => {
                out.push_str(m.1);
                rest = &rest[m.0.len()..];
            }
            None => {
                out.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    out
}

/// "Song - Remastered 2011" / "Song (feat. X)" -> "Song".
pub fn simple_title(t: &str) -> String {
    let mut s = t.to_string();
    if let Some(i) = s.find(" - ").filter(|i| *i > 0) {
        s.truncate(i);
    }
    for open in ['(', '['] {
        if let Some(i) = s.find(open).filter(|i| *i > 0) {
            s.truncate(i);
        }
    }
    // "Song feat. X" without brackets.
    let low = s.to_ascii_lowercase();
    for f in [" feat. ", " feat ", " ft. ", " ft "] {
        if let Some(i) = low.find(f).filter(|i| *i > 0) {
            s.truncate(i);
            break;
        }
    }
    s.trim().to_string()
}

pub fn first_artist(a: &str) -> String {
    a.split([',', ';']).next().unwrap_or(a).trim().to_string()
}


/// What a lyrics file for this song is called: "Artist - Title.lrc", without the
/// characters Windows does not allow.
pub fn file_name(title: &str, artist: &str) -> String {
    let ok = |s: &str| -> String {
        let s: String = s.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).take(100).collect();
        s.trim().to_string()
    };
    format!("{} - {}.lrc", ok(artist), ok(title))
}

/// Lyrics the user has put in their own folder for this song.
pub fn own_file(dir: &std::path::Path, title: &str, artist: &str) -> Option<String> {
    let kind = |p: &std::path::Path| p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let exact = dir.join(file_name(title, artist));
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|f| f.metadata().is_ok_and(|m| m.is_file() && m.len() < 1 << 20))
        .map(|f| f.path())
        .filter(|p| *p == exact || (matches!(kind(p).as_str(), "lrc" | "txt") && names(&p.file_stem().unwrap_or_default().to_string_lossy(), title, artist)))
        .collect();
    // The exact name first, then files with times, then plain words.
    files.sort_by_key(|p| (*p != exact, kind(p) != "lrc", p.clone()));
    let text = String::from_utf8_lossy(&std::fs::read(files.first()?).ok()?).into_owned();
    // Some editors put an invisible mark at the start.
    Some(text.trim_start_matches('\u{feff}').to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(name: &str, by: &str, d: f64, synced: Option<&str>, plain: Option<&str>) -> String {
        serde_json::json!([{ "trackName": name, "artistName": by, "duration": d, "instrumental": false, "syncedLyrics": synced, "plainLyrics": plain }]).to_string()
    }
    const LRC: &str = "[00:10.00]paper boats again\n[00:14.00]on the water";

    #[test]
    fn other_alphabets_are_searched_and_recognised() {
        let q = queries("Pak I Pak", "Duper");
        assert_eq!(q[0], Query::Fields { title: "Pak I Pak".into(), artist: "Duper".into() });
        assert!(q.contains(&Query::Fields { title: "пак и пак".into(), artist: "Duper".into() }), "{q:?}");
        assert!(q.contains(&Query::Words("Duper".into())));
        for (name, by) in [("Пак и Пак", "Duper"), ("Пак и пак", "Дупер"), ("Pak i pak", "DUPER & Friend"), ("Pak-I-Pak", "Duper"), ("Duper - Pak I Pak", "uploader"), ("Pak i pak (Official Video)", "Duper")] {
            let r = pick(&[hit(name, by, 152.0, Some(LRC), None)], "Pak I Pak", "DUPER", 152.5);
            assert!(matches!(r, Some((_, Fit::Good))), "{name} / {by}");
        }
        let back = queries("Пак и пак", "Дупер");
        assert!(back.contains(&Query::Fields { title: "Pak i pak".into(), artist: "Duper".into() }), "{back:?}");
    }

    #[test]
    fn other_songs_are_refused() {
        for (name, by) in [("Pak I Pak", "Teodora"), ("Patnik", "Duper"), ("Na pola pat", "Duper"), ("Duper zvezda", "Duper"), ("Pak", "Duper"), ("", ""), ("Pak i pak", "")] {
            assert!(pick(&[hit(name, by, 152.0, Some(LRC), Some("words"))], "Pak I Pak", "Duper", 152.5).is_none(), "{name} / {by}");
        }
        assert!(pick(&["not json", "{}", "[]", "[1,null,{}]"], "A", "B", 1.0).is_none());
    }

    #[test]
    fn best_fit_wins() {
        let get = |r: &[String]| pick(r, "Boats", "Someone", 200.0).map(|p| p.1);
        let good = hit("Boats", "Someone", 201.0, Some(LRC), None);
        let near = hit("Boats", "Someone", 211.0, Some(LRC), None);
        let words = hit("Boats", "Someone", 200.0, None, Some("paper boats again\n\non the water"));
        let far = hit("Boats", "Someone", 300.0, Some(LRC), None);
        assert_eq!(get(&[words.clone(), near.clone(), good]), Some(Fit::Good));
        assert_eq!(get(&[words.clone(), near]), Some(Fit::Near));
        assert_eq!(get(&[words]), Some(Fit::Guessed));
        // A much longer version: its words are right, its times are not.
        let (song, fit) = pick(&[far], "Boats", "Someone", 200.0).unwrap();
        assert_eq!(fit, Fit::Guessed);
        assert_eq!(song.lines[0].words[0].text, "paper");
        assert_eq!(get(&[hit("Boats", "Someone", 200.0, None, None)]), None);
    }

    #[test]
    fn nothing_but_title_and_artist_is_sent() {
        for q in queries("Song - Remastered 2011", "One, Two") {
            let t = format!("{q:?}");
            assert!(t.contains("One") || t.contains("оне"), "{t}");
        }
        assert!(queries("Advertisement", "Spotify").is_empty());
        assert!(queries("", "X").is_empty());
        assert!(queries("Title", "").is_empty());
    }

    #[test]
    fn titles_and_files() {
        assert_eq!(simple_title("Song - Remastered 2011"), "Song");
        assert_eq!(simple_title("Song (feat. X) [Live]"), "Song");
        assert_eq!(simple_title("Song feat. X"), "Song");
        assert_eq!(simple_title("(Intro)"), "(Intro)");
        assert_eq!(first_artist("A, B"), "A");
        assert!(names("Duper - Pak i pak", "Pak I Pak", "DUPER"));
        assert!(names("дупер - пак и пак", "Pak I Pak", "DUPER"));
        assert!(!names("Duper - Patnik", "Pak I Pak", "DUPER"));
        assert_eq!(distance("kitten", "sitting"), 3);
    }

    #[test]
    fn own_files_are_found_by_name() {
        let dir = std::env::temp_dir().join(format!("lyricwall-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Someone - Paper Boats.lrc"), "\u{feff}[00:01.00]First\n[00:03.00]Second").unwrap();
        std::fs::write(dir.join("notes.pdf"), "x").unwrap();
        let t = own_file(&dir, "Paper Boats", "Someone");
        let other = own_file(&dir, "Another Song", "Someone");
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(parse_lrc(&t.unwrap(), 20.0).unwrap().lines.len(), 2);
        assert!(other.is_none());
        assert!(own_file(&dir, "Paper Boats", "Someone").is_none());
    }
}
