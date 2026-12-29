//! The only network code in the program. HTTPS requests:
//!  * to LRCLIB, one to six per song, containing the song title and artist;
//!  * to LRCLIB, once for a song whose word times were learned here (see share.rs),
//!    containing the title, artist, album and length, and the lyrics with those times;
//!  * to Unison, at most one per song, containing the title, artist and length;
//!  * to LyricWall's page on GitHub, once a day, for updates. These contain nothing.

use crate::find::Query;
use crate::unison;
use std::ffi::c_void;
use windows::core::{Error, HSTRING, PCWSTR};
use windows::Win32::Networking::WinHttp::*;

const HOST: &str = "lrclib.net";
const PAGE: &str = "raw.githubusercontent.com";
const LATEST: &str = "/Vinixety/LyricWall/main/update/latest.txt";
const PROGRAM: &str = "/Vinixety/LyricWall/main/update/LyricWall.exe";

struct Handle(*mut c_void);
impl Handle {
    fn new(p: *mut c_void) -> Result<Self, String> {
        if p.is_null() { Err(Error::from_thread().to_string()) } else { Ok(Handle(p)) }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

fn encode(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

/// Returns LRCLIB's search results as JSON text.
pub fn search(q: &Query) -> Result<String, String> {
    let path = match q {
        Query::Fields { title, artist } => format!("/api/search?track_name={}&artist_name={}", encode(title), encode(artist)),
        Query::Words(w) => format!("/api/search?q={}", encode(w)),
    };
    fetch(HOST, &path, 16 << 20).map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// Unison's best lyrics for a song, as JSON text. An empty answer means it has none.
pub fn unison(title: &str, artist: &str, duration: f64) -> Result<String, String> {
    let Some(Query::Fields { title, artist }) = unison::query(title, artist) else { return Ok(String::new()) };
    let path = format!("/lyrics?song={}&artist={}&duration={:.0}", encode(&title), encode(&artist), duration);
    match fetch(unison::HOST, &path, 4 << 20) {
        Err(e) if e == "HTTP 404" => Ok(String::new()),
        r => r.map(|b| String::from_utf8_lossy(&b).into_owned()),
    }
}

/// Which version of LyricWall is the newest.
pub fn latest() -> Result<String, String> {
    fetch(PAGE, LATEST, 4096).map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// The newest version itself.
pub fn download() -> Result<Vec<u8>, String> {
    fetch(PAGE, PROGRAM, crate::update::LARGEST)
}

/// Gives a song to LRCLIB: works out the sum it asks for, then sends the message.
pub fn share(message: &str, wanted: &dyn Fn() -> bool) -> Result<(), String> {
    // Tests must never reach the real database.
    #[cfg(feature = "dev")]
    if std::env::var("LYRICWALL_TEST_PORT").is_err() {
        return Err("not in a test version".into());
    }
    let sum = send(HOST, "/api/request-challenge", Some(("", "")), 4096)?;
    // The sum is only valid for five minutes.
    let begin = std::time::Instant::now();
    let token = crate::share::solve(&String::from_utf8_lossy(&sum), || begin.elapsed().as_secs() < 270 && wanted()).ok_or("the sum was not solved in time")?;
    let head = format!("Content-Type: application/json\r\nX-Publish-Token: {token}\r\n");
    send(HOST, "/api/publish", Some((&head, message)), 64 << 10).map(|_| ())
}

fn fetch(host: &str, path: &str, most: usize) -> Result<Vec<u8>, String> {
    send(host, path, None, most)
}

/// `post` = the headers and the body of a message; without it, it is a download.
fn send(host: &str, path: &str, post: Option<(&str, &str)>, most: usize) -> Result<Vec<u8>, String> {
    // The dev build can be pointed at a local fake server for tests.
    #[cfg(feature = "dev")]
    if let Ok(p) = std::env::var("LYRICWALL_TEST_PORT") {
        return request("127.0.0.1", p.parse().unwrap(), false, path, post, most);
    }
    request(host, 443, true, path, post, most)
}

fn request(host: &str, port: u16, tls: bool, path: &str, post: Option<(&str, &str)>, most: usize) -> Result<Vec<u8>, String> {
    let e = |e: Error| e.to_string();
    unsafe {
        let s = Handle::new(WinHttpOpen(
            &HSTRING::from(concat!("LyricWall/", env!("CARGO_PKG_VERSION_MAJOR"), ".", env!("CARGO_PKG_VERSION_MINOR"))), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0,
        ))?;
        let _ = WinHttpSetTimeouts(s.0, 8000, 8000, 8000, 15000);
        let c = Handle::new(WinHttpConnect(s.0, &HSTRING::from(host), port, 0))?;
        let flags = if tls { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let r = Handle::new(WinHttpOpenRequest(
            c.0, &HSTRING::from(if post.is_some() { "POST" } else { "GET" }), &HSTRING::from(path), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags,
        ))?;
        let (head, body) = post.unwrap_or_default();
        let head: Vec<u16> = head.encode_utf16().collect();
        let head = Some(head.as_slice()).filter(|h| !h.is_empty());
        let data = Some(body.as_ptr() as *const c_void).filter(|_| !body.is_empty());
        WinHttpSendRequest(r.0, head, data, body.len() as u32, body.len() as u32, 0).map_err(e)?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(e)?;
        let (mut code, mut len) = (0u32, 4u32);
        WinHttpQueryHeaders(
            r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(),
            Some(&mut code as *mut u32 as *mut c_void), &mut len, std::ptr::null_mut(),
        )
        .map_err(e)?;
        if !matches!(code, 200 | 201) {
            return Err(format!("HTTP {code}"));
        }
        let mut out = Vec::new();
        let mut buf = vec![0u8; 32 * 1024];
        loop {
            let mut n = 0;
            WinHttpReadData(r.0, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut n).map_err(e)?;
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n as usize]);
            if out.len() > most {
                return Err("reply too large".into());
            }
        }
        Ok(out)
    }
}
