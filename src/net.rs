//! The only network code in the program: HTTPS requests to LRCLIB, one to six per song,
//! containing the song title and artist and nothing else.

use crate::find::Query;
use std::ffi::c_void;
use windows::core::{Error, HSTRING, PCWSTR};
use windows::Win32::Networking::WinHttp::*;

const HOST: &str = "lrclib.net";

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
    // The dev build can be pointed at a local fake server for tests.
    #[cfg(feature = "dev")]
    if let Ok(p) = std::env::var("LYRICWALL_TEST_PORT") {
        return get("127.0.0.1", p.parse().unwrap(), false, &path);
    }
    get(HOST, 443, true, &path)
}

fn get(host: &str, port: u16, tls: bool, path: &str) -> Result<String, String> {
    let e = |e: Error| e.to_string();
    unsafe {
        let s = Handle::new(WinHttpOpen(
            &HSTRING::from(concat!("LyricWall/", env!("CARGO_PKG_VERSION_MAJOR"), ".", env!("CARGO_PKG_VERSION_MINOR"))), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0,
        ))?;
        let _ = WinHttpSetTimeouts(s.0, 8000, 8000, 8000, 15000);
        let c = Handle::new(WinHttpConnect(s.0, &HSTRING::from(host), port, 0))?;
        let flags = if tls { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let r = Handle::new(WinHttpOpenRequest(
            c.0, &HSTRING::from("GET"), &HSTRING::from(path), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags,
        ))?;
        WinHttpSendRequest(r.0, None, None, 0, 0, 0).map_err(e)?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(e)?;
        let (mut code, mut len) = (0u32, 4u32);
        WinHttpQueryHeaders(
            r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(),
            Some(&mut code as *mut u32 as *mut c_void), &mut len, std::ptr::null_mut(),
        )
        .map_err(e)?;
        if code != 200 {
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
            if out.len() > 16 << 20 {
                return Err("reply too large".into());
            }
        }
        Ok(String::from_utf8_lossy(&out).into_owned())
    }
}
