//! Unison (https://unison.betterlyrics.org), a second free database with lyrics that people
//! have timed word by word. Asked once for songs that LRCLIB does not have word by word.
//! Its lyrics belong to the people who submitted them: the title card and the window say
//! who, and LyricWall never passes them on.

use crate::find::{first_artist, same_song, simple_title, Query};
use crate::lyrics::{build, parse_lrc, RawLine, Song};

pub const HOST: &str = "unison.betterlyrics.org";

/// Who has to be thanked for the lyrics, and where to find them.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Credit {
    pub name: String,
    pub song: String,
    pub person: String,
}

impl Credit {
    /// As it is written on the wallpaper.
    pub fn text(&self) -> String {
        if self.name.is_empty() { "Lyrics from Unison".into() } else { format!("Lyrics from Unison, submitted by {}", self.name) }
    }
}

/// What to ask for a song, or nothing for adverts and the like.
pub fn query(title: &str, artist: &str) -> Option<Query> {
    let (title, artist) = (simple_title(title), first_artist(artist));
    (!title.is_empty() && !artist.is_empty() && artist != "Spotify").then_some(Query::Fields { title, artist })
}

/// Words that make a title another version of the song.
const VERSIONS: [&str; 14] =
    ["with", "remix", "mix", "live", "acoustic", "edit", "version", "sped", "slowed", "instrumental", "karaoke", "cover", "demo", "unplugged"];

/// Is `found` a remix, a live version or the like, while `title` is not?
fn other_version(found: &str, title: &str) -> bool {
    let words = |s: &str| -> Vec<String> { s.to_lowercase().split(|c: char| !c.is_alphanumeric()).map(str::to_string).collect() };
    let (found, title) = (words(found), words(title));
    VERSIONS.iter().any(|v| found.iter().any(|w| w == v) && !title.iter().any(|w| w == v))
}

/// Lyrics with times from an answer, if they are for this song.
pub fn parse(json: &str, title: &str, artist: &str, duration: f64) -> Option<Song> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let d = &v["data"];
    let text = |k: &str| d[k].as_str().map(str::trim).filter(|s| !s.is_empty());
    let (name, lyrics) = (text("song")?, text("lyrics")?);
    if !same_song(name, text("artist")?, title, artist) || other_version(name, title) || text("syncType")? == "plain" {
        return None;
    }
    // How long the recording is stands at the beginning of the lyrics, if anywhere.
    let body = lyrics.find("<body").and_then(|i| lyrics[i..].split('>').next());
    let long = body.and_then(|b| attribute(b, "dur")).and_then(|d| time(&d)).filter(|d| *d > 30.0);
    if long.is_some_and(|l| duration > 0.0 && (l - duration).abs() > 5.0) {
        return None;
    }
    let mut song = match text("format")? {
        "ttml" => build(ttml(lyrics), duration),
        "lrc" => parse_lrc(lyrics, duration),
        _ => None,
    }?;
    // Only simple addresses, since the window opens them.
    let id = |s: Option<&str>| s.filter(|s| s.len() < 100 && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))).map(str::to_string);
    let page = |kind: &str, s: Option<&str>| id(s).map_or(format!("https://{HOST}"), |i| format!("https://{HOST}/{kind}/{i}"));
    let name: String = d["submitter"]["displayName"].as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(40).collect();
    song.credit = Some(Credit { name: name.trim().into(), song: page("song", text("videoId")), person: page("curator", d["submitter"]["keyId"].as_str()) });
    Some(song)
}

// ---------------------------------------------------------------- TTML

/// "1:02:03.45", "02:03.45", "123.45", "123.45s" or "123450ms".
fn time(s: &str) -> Option<f64> {
    let s = s.trim();
    let t = if let Some(ms) = s.strip_suffix("ms") {
        ms.parse::<f64>().ok()? / 1000.0
    } else {
        s.trim_end_matches('s').split(':').try_fold(0.0, |t, p| p.parse::<f64>().ok().map(|p| t * 60.0 + p))?
    };
    (t.is_finite() && t >= 0.0).then_some(t)
}

/// &amp; and friends.
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.find(';').filter(|e| *e < 12);
        let c = end.and_then(|e| match &rest[1..e] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            n => {
                let n = n.strip_prefix('#')?;
                char::from_u32(n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())?)
            }
        });
        out.push(c.unwrap_or('&'));
        rest = &rest[if c.is_some() { end.unwrap() + 1 } else { 1 }..];
    }
    out + rest
}

/// The value of an attribute in the inside of a tag.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let mut rest = tag;
    loop {
        let i = rest.find(name)?;
        let before = rest[..i].chars().last();
        let after = rest[i + name.len()..].trim_start();
        if let (true, Some(v)) = (before.is_some_and(char::is_whitespace), after.strip_prefix('=')) {
            let v = v.trim_start();
            let q = v.chars().next().filter(|c| "\"'".contains(*c))?;
            return v[1..].split(q).next().map(plain);
        }
        rest = &rest[i + name.len()..];
    }
}

/// The lines of a TTML file: a `p` for each, with a `span` for every timed piece.
/// Translations and spellings in other letters are left out.
fn ttml(src: &str) -> Vec<RawLine> {
    let mut out = Vec::new();
    let mut line: Option<RawLine> = None;
    // For every open span: when it starts, and whether it is not part of the words.
    let mut open: Vec<(Option<f64>, bool)> = Vec::new();
    // Where the background vocals began: which span, and how much there was before.
    let mut behind: Option<(usize, usize, usize)> = None;
    let mut rest = src;
    while !rest.is_empty() {
        let text = rest.find('<').unwrap_or(rest.len());
        if let (Some(l), true) = (&mut line, text > 0) {
            if !open.iter().any(|o| o.1) {
                // Line breaks and indentation are only the file's layout.
                let t = plain(&rest[..text]);
                let layout = t.trim().is_empty() && t.contains('\n');
                if !layout {
                    l.text.push_str(&t);
                    match open.iter().rev().find_map(|o| o.0) {
                        Some(at) if !t.trim().is_empty() => l.words.push((t, at)),
                        _ => {
                            // The space between two spans ends the word before it.
                            if let Some(w) = l.words.last_mut() {
                                w.0.push_str(&t);
                            }
                        }
                    }
                }
            }
        }
        rest = &rest[text..];
        if rest.starts_with("<!--") {
            rest = rest.find("-->").map_or("", |e| &rest[e + 3..]);
            continue;
        }
        let Some(end) = rest.find('>') else { break };
        let tag = &rest[1..end.max(1)];
        rest = &rest[end + 1..];
        let name = tag.trim_start_matches('/').split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("").rsplit(':').next().unwrap_or("");
        let begin = || attribute(tag, "begin").and_then(|b| time(&b));
        match (name, tag.starts_with('/'), tag.ends_with('/')) {
            ("p", false, false) => {
                open.clear();
                behind = None;
                line = begin().map(|start| RawLine { start, end: attribute(tag, "end").and_then(|e| time(&e)), text: String::new(), words: vec![] });
            }
            ("p", true, _) => out.extend(line.take().filter(|l| !l.text.trim().is_empty())),
            ("span", false, false) => {
                let other = attribute(tag, "ttm:role").or_else(|| attribute(tag, "role")).is_some_and(|r| r.contains("translation") || r.contains("roman"));
                open.push((begin(), other));
                if let (Some(l), true, None) = (&line, attribute(tag, "ttm:role").is_some_and(|r| r == "x-bg"), behind) {
                    behind = Some((open.len(), l.text.len(), l.words.len()));
                }
            }
            ("span", true, _) => {
                if let (Some(l), Some((n, text, words))) = (&mut line, behind) {
                    if n == open.len() {
                        behind = None;
                        bracket(l, text, words);
                    }
                }
                open.pop();
            }
            ("br", ..) => {
                if let Some(l) = &mut line {
                    l.text.push(' ');
                }
            }
            _ => {}
        }
    }
    out
}

/// Puts brackets around background vocals that have none, as everywhere else.
fn bracket(l: &mut RawLine, text: usize, words: usize) {
    let added = &l.text[text..];
    if added.trim().is_empty() || added.contains(['(', ')']) {
        return;
    }
    let ends = |s: &str| (s.len() - s.trim_start().len(), s.trim_end().len());
    let wrap = |s: &mut String, from: usize| {
        let (a, b) = ends(&s[from..]);
        s.insert(from + b, ')');
        s.insert(from + a, '(');
    };
    wrap(&mut l.text, text);
    match &mut l.words[words..] {
        [] => {}
        [one] => wrap(&mut one.0, 0),
        [first, .., last] => {
            first.0.insert(ends(&first.0).0, '(');
            last.0.insert(ends(&last.0).1, ')');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TTML: &str = r#"<?xml version="1.0"?><tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttm="http://www.w3.org/ns/ttml#metadata"><head><metadata><ttm:agent type="person" xml:id="v1"/></metadata></head>
<body dur="1:02.500"><div begin="12.5" end="20"><p begin="12.500" end="15.1" ttm:agent="v1"><span begin="12.500" end="12.9">Paper</span> <span begin="13.4" end="13.8">be</span><span begin="13.8" end="14.2">lievers</span> <span ttm:role="x-bg"><span begin="14.3" end="14.8">(oh</span> <span begin="14.8" end="15.1">oh)</span></span><span ttm:role="x-translation" xml:lang="de">Papier</span></p>
  <p begin="0:16.000" end="0:18.000">Rock &amp; roll &#39;n&#x27; such</p></div></body></tt>"#;

    fn answer(lyrics: &str, format: &str, sync: &str, artist: &str) -> String {
        serde_json::json!({"success": true, "data": {"id": 1, "videoId": "Ugr4KKK_SqY", "song": "Boats", "artist": artist, "lyrics": lyrics, "format": format, "syncType": sync, "submitter": {"displayName": "Some \u{7}One", "keyId": "ab12"}}}).to_string()
    }

    #[test]
    fn words_with_times_and_credit() {
        let s = parse(&answer(TTML, "ttml", "richsync", "Someone, Other"), "Boats (feat. X)", "Someone", 60.0).unwrap();
        assert!(s.word_synced);
        let w: Vec<(&str, f64)> = s.lines[0].words.iter().map(|w| (w.text.as_str(), w.start)).collect();
        assert_eq!(w, [("Paper", 12.5), ("believers", 13.4), ("oh", 14.3), ("oh", 14.8)]);
        assert_eq!(s.lines[1].text(), "Rock & roll 'n' such");
        let c = s.credit.unwrap();
        assert_eq!((c.name.as_str(), c.song.as_str(), c.person.as_str()), ("Some One", "https://unison.betterlyrics.org/song/Ugr4KKK_SqY", "https://unison.betterlyrics.org/curator/ab12"));
    }

    #[test]
    fn background_vocals_are_in_brackets() {
        let p = |bg: &str| {
            let t = format!(r#"<tt><p begin="1" end="9"><span begin="1" end="2">Paper</span> <span begin="2" end="3">boats</span> <span ttm:role="x-bg">{bg}</span></p><p begin="10" end="12">All the way home</p></tt>"#);
            let s = crate::lyrics::build(ttml(&t), 20.0).unwrap();
            let a = crate::adlibs::apart(&s);
            (a.main[0].text(), a.asides.iter().map(|l| l.text()).collect::<Vec<_>>())
        };
        for bg in [r#"<span begin="4" end="5">oh</span> <span begin="5" end="6">no</span>"#, r#"<span begin="4" end="5">(oh</span> <span begin="5" end="6">no)</span>"#, r#"<span begin="4" end="6">oh no</span>"#] {
            assert_eq!(p(bg), ("Paper boats".to_string(), vec!["oh no".to_string()]), "{bg}");
        }
        assert_eq!(p("").1.len(), 0);
    }

    #[test]
    fn other_songs_and_nonsense_are_refused() {
        assert!(parse(&answer(TTML, "ttml", "richsync", "Nobody"), "Boats", "Someone", 60.0).is_none());
        // The same song from another recording.
        assert!(parse(&answer(TTML, "ttml", "richsync", "Someone"), "Boats", "Someone", 70.0).is_none());
        assert!(other_version("bad guy (with Justin Bieber)", "bad guy") && other_version("Boats - Live", "Boats"));
        assert!(!other_version("Boats (feat. X)", "Boats") && !other_version("Boats - Live at Y", "Boats (Live)") && !other_version("Stay With Me", "Stay With Me"));
        assert!(parse(&answer("words only", "plain", "plain", "Someone"), "Boats", "Someone", 60.0).is_none());
        assert!(parse(&answer("[00:10.00]Paper boats", "lrc", "linesync", "Someone"), "Boats", "Someone", 60.0).is_some_and(|s| !s.word_synced));
        for bad in ["", "{}", "null", r#"{"success":false,"error":"x","code":"NOT_FOUND"}"#] {
            assert!(parse(bad, "Boats", "Someone", 60.0).is_none());
        }
        for bad in ["<p begin='1'><span begin=", "<p begin=\"x\">a</p>", "<<<>>>", "<p begin=\"1\">a&b&#xFFFFFFFF;</p>", "</span></p>", "<p begin='1'>\u{e9}<"] {
            let _ = ttml(bad);
        }
        assert_eq!(time("1:02:03.5"), Some(3723.5));
        assert_eq!(time("1500ms"), Some(1.5));
        assert_eq!(time("2.5s"), Some(2.5));
        assert_eq!(time("abc"), None);
    }

    #[test]
    fn only_title_and_artist_are_asked_for() {
        assert_eq!(query("Boats (feat. X) - Live", "Someone, Other"), Some(Query::Fields { title: "Boats".into(), artist: "Someone".into() }));
        assert!(query("Advertisement", "Spotify").is_none());
    }
}
