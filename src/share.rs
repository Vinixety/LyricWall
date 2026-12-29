//! Gives learned word times to LRCLIB, the free lyrics database that the lyrics came from.
//! Everybody who plays the song afterwards, with LyricWall or another program, gets
//! them from there and does not have to wait for them to be learned.
//!
//! What is sent: the song's title, artist, album and length exactly as LRCLIB wrote them,
//! and the lyrics with a time for every word. LRCLIB needs no account. Instead it hands
//! out a small sum to work out, so that nobody can flood it.

use crate::learn::{entry, ms, pieces, quote};
use crate::lyrics::{tokens, Song};
use crate::update::{Hash, State};

/// LRCLIB's own entry that the lyrics came from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Record {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f64,
    /// The words without times, with their empty lines between verses.
    pub plain: Option<String>,
    /// All lines and when they begin, also empty ones and those without words.
    pub lines: Vec<(f64, String)>,
}

/// The body of the message to LRCLIB. `shift` is taken back from all times.
pub fn message(song: &Song, shift: f64) -> Option<String> {
    let r = song.record.as_ref()?;
    let v = serde_json::json!({ "trackName": r.title, "artistName": r.artist, "albumName": r.album, "duration": r.duration, "lyricsfile": file(song, r, shift)? });
    Some(v.to_string())
}

/// The lyrics with the new times. Everything that people wrote stays exactly as it was,
/// also the lines that LyricWall does not show; if that is not possible, there is no file.
fn file(song: &Song, r: &Record, shift: f64) -> Option<String> {
    let mut o = format!(
        "version: '1.0'\nmetadata:\n  title: {}\n  artist: {}\n  album: {}\n  duration_ms: {}\n  instrumental: false\nlines:\n",
        quote(&r.title), quote(&r.artist), quote(&r.album), ms(r.duration)
    );
    let mut lines = song.lines.clone();
    for w in lines.iter_mut().flat_map(|l| &mut l.words) {
        (w.start, w.end) = (w.start - shift, w.end - shift);
    }
    let mut timed = lines.iter().zip(&song.raw).peekable();
    let mut end = 0.0f64;
    for (start, text) in &r.lines {
        if tokens(text).is_empty() {
            // It clears the screen or stands for music: not before the last word is over.
            let next = timed.peek().and_then(|l| Some(l.0.words.first()?.start)).unwrap_or(f64::MAX);
            o += &format!("- text: {}\n  start_ms: {}\n", quote(text), ms(start.max(end).min(next)));
            continue;
        }
        let (l, raw) = timed.next().filter(|l| l.1 == text)?;
        let words: Vec<String> = l.words.iter().map(|w| w.text.clone()).collect();
        o += &entry(l, raw, &pieces(raw, &words)?);
        end = l.words.last()?.end;
    }
    if timed.next().is_some() || song.lines.is_empty() {
        return None;
    }
    if let Some(p) = r.plain.as_ref().filter(|p| !p.trim().is_empty()) {
        o += &format!("plain: {}\n", quote(p));
    }
    Some(o)
}

/// The sum: finds the number that makes the checksum of `prefix` and that number small
/// enough. `go_on` is asked now and then whether there is still time.
pub fn solve(challenge: &str, mut go_on: impl FnMut() -> bool) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(challenge).ok()?;
    let (prefix, target) = (v["prefix"].as_str()?, v["target"].as_str()?);
    // Anything else is not what LRCLIB sends.
    if prefix.len() > 40 || !prefix.bytes().all(|b| b.is_ascii_alphanumeric()) || target.len() != 64 || !target.is_ascii() {
        return None;
    }
    let mut most: State = [0; 8];
    for (i, m) in most.iter_mut().enumerate() {
        *m = u32::from_str_radix(&target[i * 8..i * 8 + 8], 16).ok()?;
    }
    let hash = Hash::new();
    let mut block = [0u8; 64];
    block[..prefix.len()].copy_from_slice(prefix.as_bytes());
    let mut number = vec![b'0'];
    for n in 0u64.. {
        if n % 200_000 == 0 && !go_on() {
            return None;
        }
        let end = prefix.len() + number.len();
        block[prefix.len()..end].copy_from_slice(&number);
        block[end] = 0x80;
        block[56..].copy_from_slice(&(end as u64 * 8).to_be_bytes());
        let mut s = hash.start;
        hash.block(&mut s, &block);
        if s <= most {
            return Some(format!("{prefix}:{}", String::from_utf8_lossy(&number)));
        }
        // Count on, digit by digit.
        let mut i = number.len();
        loop {
            if i == 0 {
                number.insert(0, b'1');
                break;
            }
            i -= 1;
            if number[i] < b'9' {
                number[i] += 1;
                break;
            }
            number[i] = b'0';
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::sha256;

    #[test]
    fn the_sum_is_right() {
        for (prefix, target) in [("abcDEF123", format!("0000FF{}", "0".repeat(58))), ("x", format!("00{}", "F".repeat(62))), ("VXMwW2qPfW2gkCNSl1i708NJkDghtAyU", format!("00000F{}", "0".repeat(58)))] {
            let token = solve(&format!("{{\"prefix\":\"{prefix}\",\"target\":\"{target}\"}}"), || true).unwrap();
            let (p, n) = token.split_once(':').unwrap();
            assert_eq!(p, prefix);
            let hex: String = sha256(format!("{p}{n}").as_bytes()).iter().map(|b| format!("{b:02X}")).collect();
            assert!(hex <= target, "{hex}");
        }
        let hard = format!("{{\"prefix\":\"a\",\"target\":\"{}\"}}", "0".repeat(64));
        let mut n = 0;
        assert!(solve(&hard, || { n += 1; n < 3 }).is_none());
        for bad in ["", "{}", "{\"prefix\":\"a b\",\"target\":\"00\"}", "[1]"] {
            assert!(solve(bad, || true).is_none());
        }
    }

    #[test]
    fn what_people_wrote_stays_as_it_was() {
        let lrc = "[00:10.00]\"Paper  boats\", again (on the water)\n[00:14.00]\n[00:16.00]♪\n[00:20.00]Don't - go...\n[00:24.00]";
        let hit = |lrc: &str| serde_json::json!([{ "trackName": "A \"B\"", "artistName": "C", "albumName": "D", "duration": 60.0, "syncedLyrics": lrc, "plainLyrics": "one\n\ntwo" }]).to_string();
        let mut s = crate::find::pick(&[hit(lrc)], "A \"B\"", "C", 60.0).unwrap().0;
        for w in s.lines.iter_mut().flat_map(|l| &mut l.words) {
            (w.start, w.end) = (w.start + 1.0, w.end + 1.0);
        }
        s.lines[0].words.last_mut().unwrap().end = 14.5;
        let v: serde_json::Value = serde_json::from_str(&message(&s, 0.0).unwrap()).unwrap();
        assert_eq!((v["trackName"].as_str(), v["albumName"].as_str(), v["duration"].as_f64()), (Some("A \"B\""), Some("D"), Some(60.0)));
        assert_eq!(v.as_object().unwrap().len(), 5);
        let f = v["lyricsfile"].as_str().unwrap();
        let y = &yaml_rust2::YamlLoader::load_from_str(f).unwrap()[0];
        let all: Vec<(String, i64)> = y["lines"].as_vec().unwrap().iter().map(|l| (l["text"].as_str().unwrap().to_string(), l["start_ms"].as_i64().unwrap())).collect();
        let was = ["\"Paper boats\", again (on the water)", "", "♪", "Don't - go...", ""];
        assert_eq!(all.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(), was);
        assert_eq!(all.iter().map(|l| l.1).collect::<Vec<_>>(), [11000, 14500, 16000, 21000, 24000]);
        // LRCLIB puts the words together again to get the line.
        for l in y["lines"].as_vec().unwrap().iter().filter(|l| !l["words"].is_badvalue()) {
            let words: String = l["words"].as_vec().unwrap().iter().map(|w| w["text"].as_str().unwrap()).collect();
            assert_eq!(words, l["text"].as_str().unwrap());
        }
        assert_eq!(y["plain"].as_str(), Some("one\n\ntwo"));
        // And it is understood here as well, word by word.
        let again = crate::lyrics::parse_lyricsfile(f, 60.0).unwrap();
        assert!(again.word_synced);
        assert_eq!(again.lines.len(), 2);
        // An offset of this computer's clock is not passed on.
        assert!(message(&s, 1.0).unwrap().contains("start_ms: 10000\\n  end_ms: 13500"));

        // Something would get lost.
        let odd = crate::find::pick(&[hit("[00:10.00]Paper 🫠boats🫠s again\n[00:20.00]On the water")], "A \"B\"", "C", 60.0).unwrap().0;
        assert!(message(&odd, 0.0).is_none());
        // Not from LRCLIB.
        s.record = None;
        assert!(message(&s, 0.0).is_none());
    }
}
