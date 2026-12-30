//! Lyric parsing and per-word timing.
//!
//! LRCLIB gives either classic LRC text (one timestamp per line) or, for some
//! songs, a "lyricsfile" with a timestamp per word. Real word times are used
//! when present; otherwise they are estimated from syllable counts.

use crate::find::{first_artist, simple_title};
use crate::pictures::{odd, plain};
use crate::share::Record;
use crate::unison::Credit;
use yaml_rust2::{Yaml, YamlLoader};

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub start: f64,
    pub end: f64,
    /// If several words were joined: where in `text` each further one begins, and when.
    pub more: Vec<(usize, f64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub words: Vec<Word>,
}

impl Line {
    /// The line as it is shown. Japanese and Chinese words are not separated.
    pub fn text(&self) -> String {
        let mut o = String::new();
        for w in &self.words {
            if !o.is_empty() && !(o.ends_with(is_cjk) && w.text.starts_with(is_cjk)) {
                o.push(' ');
            }
            o += &w.text;
        }
        o
    }
}

/// A part of the song where nobody sings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Break {
    pub start: f64,
    /// When the next words begin; infinite at the end of the song.
    pub end: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub lines: Vec<Line>,
    pub word_synced: bool,
    /// Title and artist as they are shown.
    pub title: Vec<String>,
    /// How long the song is, or 0.
    pub length: f64,
    pub breaks: Vec<Break>,
    /// Every line exactly as it is written.
    pub raw: Vec<String>,
    /// Who has to be named when these lyrics are shown.
    pub credit: Option<Credit>,
    /// The entry at LRCLIB that they came from.
    pub record: Option<Record>,
}

pub(crate) struct RawLine {
    pub start: f64,
    pub end: Option<f64>,
    pub text: String,
    /// Timed pieces; a space at the end or start of a piece separates words.
    pub words: Vec<(String, f64)>,
}

// ---------------------------------------------------------------- formats

fn stamp(s: &str) -> Option<f64> {
    let (m, sec) = s.split_once(':')?;
    let m: f64 = m.trim().parse().ok()?;
    let sec: f64 = sec.trim().replace(':', ".").parse().ok()?;
    let t = m * 60.0 + sec;
    (t.is_finite() && t >= 0.0).then_some(t)
}

pub fn parse_lrc(src: &str, duration: f64) -> Option<Song> {
    build(lrc_lines(src), duration)
}

/// All lines with their times, also empty ones.
pub(crate) fn lrc_lines(src: &str) -> Vec<RawLine> {
    let mut raw = Vec::new();
    let mut offset = 0.0;
    for l in src.lines() {
        let mut rest = l.trim_start_matches('\u{feff}').trim();
        let mut starts = Vec::new();
        while let Some(r) = rest.strip_prefix('[') {
            let Some((tag, after)) = r.split_once(']') else { break };
            if let Some(t) = stamp(tag) {
                starts.push(t);
            } else if let Some(o) = tag.strip_prefix("offset:") {
                offset = o.trim().parse::<f64>().unwrap_or(0.0) / 1000.0;
            } else if starts.is_empty() {
                // Some other header such as [ar:...]
            } else {
                break;
            }
            rest = after.trim_start();
        }
        let (text, words) = inline_words(rest);
        for (i, &t) in starts.iter().enumerate() {
            raw.push(RawLine {
                start: t,
                end: None,
                text: text.clone(),
                // Inline word times only make sense for the first timestamp.
                words: if i == 0 { words.clone() } else { vec![] },
            });
        }
    }
    for r in &mut raw {
        r.start = (r.start - offset).max(0.0);
        for w in &mut r.words {
            w.1 = (w.1 - offset).max(0.0);
        }
    }
    raw.sort_by(|a, b| a.start.total_cmp(&b.start));
    raw
}

/// Text that was copied from somewhere, as a lyrics file. None if it does not look like
/// lyrics: a few lines with words in them. Things websites add around them are left out.
pub fn pasted(src: &str) -> Option<String> {
    if src.len() > 60_000 {
        return None;
    }
    let extra = |l: &str| {
        let low = l.to_lowercase();
        low.contains("://") || low.starts_with("www.") || low == "you might also like" || (low.contains("contributor") && low.contains(|c: char| c.is_ascii_digit())) || low.trim_start_matches(|c: char| c.is_ascii_digit()) == "embed"
    };
    let mut out: Vec<&str> = Vec::new();
    for l in src.lines().map(str::trim) {
        // The heading above the first line, such as "Paper Boats Lyrics".
        let heading = out.is_empty() && l.to_lowercase().ends_with(" lyrics");
        // One blank line is enough, and none at the start.
        if !extra(l) && !heading && !(l.is_empty() && out.last().is_none_or(|o| o.is_empty())) {
            out.push(l);
        }
    }
    let sung = |l: &&&str| !(l.starts_with('[') && l.ends_with(']')) && l.chars().any(char::is_alphabetic);
    let n = out.iter().filter(sung).count();
    // A long text with few lines is an article, not a song.
    let long = out.iter().filter(sung).filter(|l| l.chars().count() > 160).count();
    (n >= 3 && long * 4 < n).then(|| out.join("\n").trim_end().to_string() + "\n")
}

/// Lyrics without any times: spread over the song by the length of the lines.
pub fn untimed(src: &str, duration: f64) -> Option<Song> {
    if duration < 20.0 || src.len() > 200_000 {
        return None;
    }
    // A blank line is a short break between verses.
    let mut blocks: Vec<(String, f64)> = Vec::new();
    let mut rest = 0.0;
    for l in src.lines().map(str::trim) {
        // Headings such as [Chorus] are not sung.
        let heading = l.starts_with('[') && l.ends_with(']');
        let w: f64 = if heading { 0.0 } else { weights(&tokens(l), &rests(l)).iter().sum() };
        if w <= 0.0 {
            rest = 14.0;
        } else {
            blocks.push((l.to_string(), w + 3.0));
            if blocks.len() > 1 {
                let n = blocks.len() - 2;
                blocks[n].1 += rest;
            }
            rest = 0.0;
        }
    }
    let total: f64 = blocks.iter().map(|b| b.1).sum();
    let (begin, end) = ((duration * 0.045).clamp(2.0, 16.0), duration * 0.94);
    let pace = (end - begin) / total.max(1.0);
    let mut t = begin;
    let raw = blocks
        .into_iter()
        .map(|(text, w)| {
            let start = t;
            t += w * pace;
            RawLine { start, end: None, text, words: vec![] }
        })
        .collect();
    build(raw, duration)
}

/// Enhanced LRC: `<00:12.00> She <00:12.40> don't`.
fn inline_words(s: &str) -> (String, Vec<(String, f64)>) {
    let mut words = Vec::new();
    let mut text = String::new();
    let mut cur: Option<f64> = None;
    let mut rest = s;
    while !rest.is_empty() {
        if let Some((tag, after)) = rest.strip_prefix('<').and_then(|r| r.split_once('>')) {
            if let Some(t) = stamp(tag) {
                cur = Some(t);
                rest = after;
                continue;
            }
        }
        // Skip the first character so a stray '<' cannot loop forever.
        let n = rest.char_indices().skip(1).find(|c| c.1 == '<').map_or(rest.len(), |c| c.0);
        let (chunk, after) = rest.split_at(n);
        text.push_str(chunk);
        if let (Some(t), false) = (cur, chunk.trim().is_empty()) {
            words.push((chunk.to_string(), t));
        }
        rest = after;
    }
    (text.split_whitespace().collect::<Vec<_>>().join(" "), words)
}

pub fn parse_lyricsfile(src: &str, duration: f64) -> Option<Song> {
    if src.len() > 2_000_000 {
        return None;
    }
    let docs = YamlLoader::load_from_str(src).ok()?;
    let doc = docs.first()?;
    if doc["metadata"]["instrumental"].as_bool() == Some(true) {
        return None;
    }
    let off = num(&doc["metadata"]["offset_ms"]).unwrap_or(0.0) / 1000.0;
    let ms = |y: &Yaml| num(y).map(|v| (v / 1000.0 - off).max(0.0));
    let mut raw = Vec::new();
    for l in doc["lines"].as_vec()? {
        let Some(start) = ms(&l["start_ms"]) else { continue };
        let mut words = Vec::new();
        for w in l["words"].as_vec().map(|v| v.as_slice()).unwrap_or(&[]) {
            if let (Some(t), Some(s)) = (scalar(&w["text"]), ms(&w["start_ms"])) {
                words.push((t, s));
            }
        }
        let text = scalar(&l["text"])
            .unwrap_or_else(|| words.iter().map(|w| w.0.as_str()).collect::<String>());
        raw.push(RawLine { start, end: ms(&l["end_ms"]), text, words });
    }
    build(raw, duration)
}

fn num(y: &Yaml) -> Option<f64> {
    y.as_i64().map(|i| i as f64).or_else(|| y.as_f64())
}

/// YAML turns an unquoted lyric like `24` or `yes` into a non-string.
fn scalar(y: &Yaml) -> Option<String> {
    match y {
        Yaml::String(s) | Yaml::Real(s) => Some(s.clone()),
        Yaml::Integer(i) => Some(i.to_string()),
        Yaml::Boolean(b) => Some(b.to_string()),
        _ => None,
    }
}

// ---------------------------------------------------------------- timing

pub(crate) fn build(mut raw: Vec<RawLine>, duration: f64) -> Option<Song> {
    raw.retain(|r| r.start.is_finite());
    raw.sort_by(|a, b| a.start.total_cmp(&b.start));
    let limit = |i: usize| raw.get(i + 1).map_or(if duration > raw[i].start { duration } else { raw[i].start + 6.0 }, |n| n.start);
    // How long each line has per syllable. Lines that are followed at once by the
    // next one show how fast this part of the song is really sung.
    let speed: Vec<Option<f64>> = (0..raw.len())
        .map(|i| {
            let total: f64 = weights(&tokens(&raw[i].text), &rests(&raw[i].text)).iter().sum();
            (i + 1 < raw.len() && total > 1.5).then(|| (limit(i) - raw[i].start) / total)
        })
        .collect();
    let mut lines = Vec::new();
    let mut written = Vec::new();
    let mut word_synced = false;
    for i in 0..raw.len() {
        let r = &raw[i];
        let gap = (r.end.unwrap_or(limit(i)).min(limit(i)) - r.start).max(0.15);
        let timed = if r.words.is_empty() { vec![] } else { timed_words(r, r.start + gap) };
        let words = if timed.is_empty() {
            estimate(&tokens(&r.text), &rests(&r.text), r.start, gap, pace(&speed, i))
        } else {
            word_synced = true;
            timed
        };
        if !words.is_empty() {
            lines.push(Line { words });
            written.push(r.text.clone());
        }
    }
    (!lines.is_empty()).then(|| Song { lines, word_synced, raw: written, ..Default::default() })
}

fn timed_words(r: &RawLine, line_end: f64) -> Vec<Word> {
    // Fragments may be syllables ("be", "lieve "). Trailing/leading spaces mark
    // the word breaks, but only if the fragments really do spell out the line.
    let joined: String = r.words.iter().map(|w| w.0.as_str()).collect();
    let squash = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let spaced = squash(&joined) == squash(&r.text) && joined.contains(char::is_whitespace);
    let mut merged: Vec<(String, f64)> = Vec::new();
    let mut open = false;
    for (t, s) in &r.words {
        let glue = spaced
            && open
            && !t.starts_with(char::is_whitespace)
            && !t.chars().next().is_some_and(is_cjk);
        match merged.last_mut() {
            Some(m) if glue => m.0.push_str(t),
            _ => merged.push((t.clone(), *s)),
        }
        open = !t.ends_with(char::is_whitespace);
    }
    let mut out: Vec<Word> = Vec::new();
    for (i, (t, s)) in merged.iter().enumerate() {
        let end = merged.get(i + 1).map(|n| n.1).unwrap_or(line_end).max(s + 0.05);
        // One fragment can still hold several words; share its time out.
        let mut part = estimate(&tokens(t), &rests(t), *s, end - s, USUAL_PACE);
        if let Some(l) = part.last_mut() {
            l.end = end.min(l.start + 4.0);
        }
        out.extend(part);
    }
    for i in 1..out.len() {
        out[i].start = out[i].start.max(out[i - 1].start);
    }
    out
}

/// Seconds per syllable without anything better to go on.
const USUAL_PACE: f64 = 0.34;

/// Singing speed around line `i`, judged from its neighbours.
fn pace(speed: &[Option<f64>], i: usize) -> f64 {
    let mut near: Vec<f64> = speed[i.saturating_sub(6)..(i + 7).min(speed.len())].iter().flatten().copied().filter(|v| *v > 0.02).collect();
    if near.len() < 3 {
        return USUAL_PACE;
    }
    // Lines with a rest behind them look slower than they are, so lean to the fast side.
    // This and the numbers in `weights` were fitted to 16,000 words with known times.
    near.sort_by(f64::total_cmp);
    (near[near.len() * 2 / 5] * 0.9).clamp(0.12, 0.85)
}

/// Roughly how long each word takes, in syllables.
fn weights(tok: &[String], rest: &[bool]) -> Vec<f64> {
    let n = tok.len();
    let long = |i: usize, t: &str| {
        let w = syllables(t) as f64 + 0.8;
        if i + 1 == n && n > 1 { w * 1.8 } else if rest.get(i) == Some(&true) { w + COMMA } else { w }
    };
    tok.iter().enumerate().map(|(i, t)| long(i, t)).collect()
}

/// Singers like to breathe at a comma.
const COMMA: f64 = 1.2;

/// For every word of a line: does a comma or something like it follow?
fn rests(line: &str) -> Vec<bool> {
    let mut at = 0;
    let mut out = Vec::new();
    for t in tokens(line) {
        let Some(i) = line[at..].find(&t) else { return vec![] };
        if let Some(before) = out.last_mut() {
            *before = line[at..at + i].contains([',', ';', ':', '.', '\u{2026}', '\u{2013}', '\u{2014}', '(', ')', '\u{3001}', '\u{3002}', '\u{ff0c}']) || line[at..at + i].contains(" - ") || line[..at].ends_with(['!', '?']);
        }
        out.push(false);
        at += i + t.len();
    }
    out
}

fn estimate(tok: &[String], rest: &[bool], start: f64, gap: f64, pace: f64) -> Vec<Word> {
    let w = weights(tok, rest);
    let total: f64 = w.iter().sum();
    // Lines are sung at the song's pace and may be followed by a rest; do not
    // stretch four words across a ten second gap.
    let dur = (gap * 0.94).min(total * pace);
    let mut t = start;
    let mut out = Vec::new();
    for (tx, wi) in tok.iter().zip(&w) {
        let d = dur * wi / total;
        out.push(Word { text: tx.clone(), start: t, end: t + d, more: vec![] });
        t += d;
    }
    out
}

pub fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x30ff | 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff | 0x20000..=0x2ffff)
}

fn syllables(w: &str) -> usize {
    let cjk = w.chars().filter(|&c| is_cjk(c) || (0xac00..=0xd7a3).contains(&(c as u32))).count();
    if cjk > 0 {
        return cjk;
    }
    let mut n = 0;
    let mut prev = false;
    let low = w.to_lowercase();
    for c in low.chars() {
        let v = "aeiouyàáâãäåèéêëìíîïòóôõöùúûüаеёиоуыэюя".contains(c);
        if v && !prev {
            n += 1;
        }
        prev = v;
    }
    if n > 1 && low.ends_with('e') && !low.ends_with("le") {
        n -= 1;
    }
    if n == 0 { w.chars().count().div_ceil(4).max(1) } else { n }
}

/// Splits a line into display words, dropping punctuation that only clutters.
pub fn tokens(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    for t in line.split(|c: char| c.is_whitespace() || c == '\u{2014}') {
        let t = t.trim_matches(|c: char| {
            !(c.is_alphanumeric() || "'’!?$&%#@+*".contains(c)) && !is_mark(c)
        });
        if !t.chars().any(|c| c.is_alphanumeric() || c == '&') {
            continue;
        }
        let t: String = t.chars().filter(|c| !odd(*c)).collect();
        if t.chars().any(is_cjk) {
            out.extend(split_cjk(&t));
        } else {
            out.push(t);
        }
    }
    out
}

/// Combining marks must stay attached to their letter.
pub fn is_mark(c: char) -> bool {
    matches!(c as u32, 0x300..=0x36f | 0x483..=0x489 | 0x591..=0x5c7 | 0x610..=0x61a | 0x64b..=0x65f
        | 0x900..=0x903 | 0x93a..=0x94f | 0xe31 | 0xe34..=0xe3a | 0xe47..=0xe4e | 0x200d | 0xfe00..=0xfe0f)
}

/// Japanese and Chinese have no spaces: break where kana gives way to kanji (or
/// another script), and never let a chunk get longer than five characters.
fn split_cjk(s: &str) -> Vec<String> {
    let class = |c: char| match c as u32 {
        0x3040..=0x309f => 1,
        0x30a0..=0x30ff => 2,
        _ if is_cjk(c) => 0,
        _ => 3,
    };
    let mut out: Vec<String> = Vec::new();
    let mut prev = 9;
    for c in s.chars() {
        if !c.is_alphanumeric() && !is_mark(c) && !"'’!?".contains(c) {
            prev = 9;
            continue;
        }
        let k = class(c);
        let join = k == prev || (prev == 0 && k == 1);
        match out.last_mut() {
            Some(l) if join && (k == 3 || l.chars().count() < 5) => l.push(c),
            _ => out.push(c.to_string()),
        }
        prev = k;
    }
    out
}

/// Shorter rests than this belong to the singing.
const REST: f64 = 6.0;

/// Adds the title (and thanks, if somebody has to be thanked), and finds the parts where
/// nobody sings. Without lyrics that is the whole song.
pub fn with_title(song: Option<&Song>, title: &str, artist: &str, duration: f64) -> Song {
    let mut s = song.cloned().unwrap_or_default();
    // An emoji on its own stays: it may be all there is.
    let parts = |w: &str| if w.chars().all(odd) { vec![w.to_string()] } else { tokens(w) };
    let tidy = |t: String| Line { words: plain(&t).split(' ').flat_map(parts).filter(|t| !t.is_empty()).map(|text| Word { text, start: 0.0, end: 0.0, more: vec![] }).collect() }.text();
    s.title = [simple_title(title), first_artist(artist)].into_iter().map(tidy).filter(|t| !t.is_empty()).collect();
    // Ad-libs alone do not end a break, they are shown at the side.
    s.length = duration;
    s.breaks = breaks(&crate::adlibs::apart(&s).main, duration, if s.credit.is_some() { 1.5 } else { 3.0 });
    if let (Some(c), 2) = (&s.credit, s.title.len()) {
        s.title.push(c.text());
    }
    s
}

fn breaks(lines: &[Line], duration: f64, least: f64) -> Vec<Break> {
    let mut out = Vec::new();
    // When the last word so far was over.
    let mut quiet: Option<f64> = None;
    for l in lines {
        let (Some(a), Some(b)) = (l.words.first(), l.words.last()) else { continue };
        match quiet {
            // A short start is enough to introduce the song.
            None if a.start >= 3.5 => out.push(Break { start: 0.0, end: a.start }),
            // Last words tend to ring on a little longer than we think.
            Some(q) if a.start - q >= REST => out.push(Break { start: q + 1.0, end: a.start }),
            _ => {}
        }
        quiet = Some(quiet.map_or(b.end, |q| q.max(b.end)));
    }
    let start = quiet.map_or(0.0, |q| q + 1.0);
    if duration <= 0.0 || duration - start >= least {
        out.push(Break { start, end: f64::INFINITY });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn texts(s: &Song) -> Vec<String> {
        s.lines.iter().map(|l| l.words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")).collect()
    }
    fn check_order(s: &Song) {
        let mut last = 0.0;
        for w in s.lines.iter().flat_map(|l| &l.words) {
            assert!(w.start >= last - 1e-9 && w.end >= w.start, "{w:?} after {last}");
            last = w.start;
        }
    }

    #[test]
    fn basic_lrc() {
        let s = parse_lrc("[ar:Someone]\n[00:10.00] Paper boats on a river\n[00:14.50]\n[00:20.5]Drifting (away), slowly...\n", 60.0).unwrap();
        assert_eq!(texts(&s), ["Paper boats on a river", "Drifting away slowly"]);
        assert_eq!(s.lines[0].words[0].start, 10.0);
        assert!(s.lines[0].words.last().unwrap().end <= 14.5);
        assert!(!s.word_synced);
        check_order(&s);
    }

    #[test]
    fn repeated_stamps_offset_and_unsorted() {
        let s = parse_lrc("[offset:500]\n[00:30.00][00:10.00]Chorus here\n[00:20.00]Verse", 40.0).unwrap();
        assert_eq!(texts(&s), ["Chorus here", "Verse", "Chorus here"]);
        assert_eq!(s.lines[0].words[0].start, 9.5);
        check_order(&s);
    }

    #[test]
    fn long_gap_is_not_stretched_and_short_gap_fits() {
        let s = parse_lrc("[00:00.00]one two three\n[00:30.00]a very quick line of many words indeed\n[00:31.00]x", 60.0).unwrap();
        assert!(s.lines[0].words[2].end < 3.0);
        assert!(s.lines[1].words.last().unwrap().end <= 31.0);
    }

    #[test]
    fn enhanced_lrc() {
        let s = parse_lrc("[00:10.00] <00:10.00> Paper <00:10.80> boats <00:12.00>", 60.0).unwrap();
        assert!(s.word_synced);
        assert_eq!(texts(&s), ["Paper boats"]);
        assert_eq!(s.lines[0].words[1].start, 10.8);
        // A stray '<' (even before a multi-byte char) must not hang or panic.
        parse_lrc("[00:01.00]a <3 b <é <", 9.0);
        parse_lrc("[00:01.00]é<00:02.00>ü", 9.0).unwrap();
    }

    const YAML: &str = "version: '1.0'\nmetadata:\n  title: T\n  artist: A\n  instrumental: false\nlines:\n  - text: Hello believers\n    start_ms: 1000\n    end_ms: 3000\n    words:\n      - text: 'Hello '\n        start_ms: 1000\n      - text: be\n        start_ms: 1500\n      - text: lievers\n        start_ms: 1700\n  - text: 24\n    start_ms: 4000\n";

    #[test]
    fn lyricsfile_words_and_syllables() {
        let s = parse_lyricsfile(YAML, 10.0).unwrap();
        assert!(s.word_synced);
        assert_eq!(texts(&s), ["Hello believers", "24"]);
        assert_eq!(s.lines[0].words[1].start, 1.5);
        assert_eq!(s.lines[0].words[1].end, 3.0);
        check_order(&s);
    }

    #[test]
    fn garbage_is_none_not_panic() {
        assert!(parse_lrc("", 1.0).is_none());
        assert!(parse_lrc("no stamps\n[bad]x\n[", 1.0).is_none());
        assert!(parse_lyricsfile("not: [valid", 1.0).is_none());
        assert!(parse_lyricsfile("lines: 3", 1.0).is_none());
    }

    #[test]
    fn untimed_lyrics_fill_the_song() {
        let s = untimed("[Verse 1]\nPaper boats on a river\nDrifting away\n\n[Chorus]\nCome back\n", 120.0).unwrap();
        assert_eq!(texts(&s), ["Paper boats on a river", "Drifting away", "Come back"]);
        let (first, last) = (s.lines[0].words[0].start, s.lines[2].words.last().unwrap().end);
        assert!(first >= 2.0 && last < 118.0 && s.lines[2].words[0].start > 50.0, "{first} {last}");
        check_order(&s);
        assert!(untimed("[Instrumental]\n\n", 100.0).is_none());
        assert!(untimed("words", 0.0).is_none());
    }

    #[test]
    fn copied_text_becomes_lyrics() {
        let web = "12 ContributorsPaper Boats Lyrics\r\n[Verse 1]\r\npaper boats again\r\n  on the water \r\n\r\n\r\nYou might also like\r\n[Chorus]\r\nхартиени бродови\r\nhttps://example.com/x\r\n34Embed";
        assert_eq!(pasted(web).unwrap(), "[Verse 1]\npaper boats again\non the water\n\n[Chorus]\nхартиени бродови\n");
        assert_eq!(untimed(&pasted(web).unwrap(), 100.0).unwrap().lines.len(), 3);
        for top in ["Paper Boats Lyrics 3 Contributors", "3 Contributors\n\nPaper Boats Lyrics"] {
            assert_eq!(pasted(&format!("{top}\none\ntwo\nthese are my lyrics")).unwrap(), "one\ntwo\nthese are my lyrics\n");
        }
        // Times are kept.
        let lrc = pasted("[00:10.00]one more\n[00:12.00]paper boat\n[00:14.00]goes by").unwrap();
        assert_eq!(parse_lrc(&lrc, 100.0).unwrap().lines.len(), 3);
        for no in ["", "one word", "C:\\Users\\me\\song.mp3", "1\n2\n3\n4\n5", "two lines\nonly", &"word ".repeat(20_000), &format!("{0}\n{0}\n{0}", "an article about something ".repeat(9))] {
            assert_eq!(pasted(no), None, "{}", &no[..no.len().min(30)]);
        }
    }

    #[test]
    fn tokenises_scripts() {
        assert_eq!(tokens("Don't  stop — (yeah!) ♪ - ..."), ["Don't", "stop", "yeah!"]);
        assert_eq!(tokens("夜空に光る星"), ["夜空に", "光る", "星"]);
        assert_eq!(tokens("사랑해 너를"), ["사랑해", "너를"]);
        assert_eq!(tokens("नमस्ते"), ["नमस्ते"]);
    }

    #[test]
    fn finds_where_nobody_sings() {
        let song = |src: &str, d: f64| with_title(Some(&parse_lrc(src, d).unwrap()), "Big Song (feat. X)", "Someone, X", d);
        let s = song("[00:12.00]First words\n[00:15.00]more words\n[00:18.00]\n[00:40.00]and back\n[00:43.00]the end", 70.0);
        assert_eq!(s.title, ["Big Song", "Someone"]);
        assert_eq!(s.breaks.len(), 3, "{:?}", s.breaks);
        assert_eq!((s.breaks[0].start, s.breaks[0].end), (0.0, 12.0));
        assert!((16.0..=19.0).contains(&s.breaks[1].start) && s.breaks[1].end == 40.0);
        assert!(s.breaks[2].start < 47.0 && s.breaks[2].end.is_infinite());
        // Singing right from the start until the last second: no breaks at all.
        let full: String = (0..20).map(|i| format!("[00:{:02}.00]some words here\n", i * 3)).collect();
        assert_eq!(song(&full, 61.0).breaks, []);
        // No lyrics: the whole song. Japanese titles stay in one piece.
        let none = with_title(None, "夜空に光る星", "", 200.0);
        assert_eq!(none.title, ["夜空に光る星"]);
        assert_eq!(none.breaks, [Break { start: 0.0, end: f64::INFINITY }]);
        for w in s.breaks.windows(2) {
            assert!(w[0].end < w[1].start);
        }
    }

    #[test]
    fn words_follow_the_speed_of_the_song() {
        // The same words sung slowly, quickly, and slowly with one long rest.
        let song = |step: f64, rest: usize| {
            let mut t = 5.0;
            let mut src = String::new();
            for i in 0..14 {
                src += &format!("[{:02}:{:05.2}]walking down the empty road tonight\n", (t / 60.0) as u32, t % 60.0);
                t += step + if i == rest { 12.0 } else { 0.0 };
            }
            parse_lrc(&src, t + step).unwrap()
        };
        for step in [2.0, 4.0, 7.0] {
            let s = song(step, 99);
            for l in &s.lines[..13] {
                let (first, last) = (&l.words[0], l.words.last().unwrap());
                let used = (last.end - first.start) / step;
                assert!((0.88..=0.95).contains(&used), "a {step} s line is over after {used:.2} of its time");
            }
        }
        // During the rest the words keep the usual speed instead of stretching.
        let s = song(4.0, 6);
        let l = &s.lines[6];
        let took = l.words.last().unwrap().end - l.words[0].start;
        assert!((3.0..5.0).contains(&took), "{took}");
    }
}
