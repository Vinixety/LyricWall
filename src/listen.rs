//! Hears Spotify, and only Spotify: Windows 11 can hand one program's own sound to
//! another ("process loopback"). No microphone, no other apps. The sound is looked at
//! while it passes by and is never stored or sent.

use crate::learn::{Homework, Live, Pupil, Task};
use crate::log;
use crate::sound::{Analyser, Sound};
use crate::state::{now, Lyrics, Shared};
use std::mem::ManuallyDrop;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{sync_channel, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{implement, w, Interface, Ref, Result, HRESULT};
use windows::Win32::Foundation::{CloseHandle, E_FAIL, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CoInitializeEx, BLOB, COINIT_MULTITHREADED};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Threading::{CreateEventW, GetCurrentThread, SetThreadPriority, WaitForSingleObject, THREAD_PRIORITY_LOWEST};
use windows::Win32::System::Variant::VT_BLOB;

pub const RATE: u32 = 44_100;

/// The newest picture of the sound and when it was made.
static HEARD: Mutex<Option<(f64, Sound)>> = Mutex::new(None);

/// What Spotify sounds like right now, if it can be heard.
pub fn heard(now: f64) -> Option<Sound> {
    let h = HEARD.lock().unwrap_or_else(|e| e.into_inner());
    h.filter(|h| now - h.0 < 0.35).map(|h| h.1)
}

/// Gets every piece of sound (left and right in turn), with the moment its first
/// sample was played.
pub type Listener = Box<dyn FnMut(&[i16], f64) + Send>;

/// Listens whenever the wallpaper can be seen and music plays.
pub fn start(shared: Arc<Shared>, mut also: Listener) {
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        crate::steady("sound", || {
            let mut failures = 0u32;
            loop {
                #[cfg(feature = "dev")]
                crate::trip("sound");
                let wanted = || {
                    let s = shared.lock();
                    s.active && s.present && s.prefs.hear && s.clock.playing()
                };
                if shared.lock().quit {
                    return;
                }
                if !wanted() {
                    std::thread::sleep(Duration::from_millis(200));
                    continue;
                }
                let Some(pid) = spotify() else {
                    std::thread::sleep(Duration::from_secs(3));
                    continue;
                };
                let begin = now();
                match hear(pid, &wanted, &mut also) {
                    Ok(()) => failures = 0,
                    Err(e) => {
                        if failures < 3 {
                            log(&format!("sound: {e}"));
                        }
                        failures += 1;
                    }
                }
                if now() - begin > 20.0 {
                    failures = 0;
                }
                // Not available on this computer, or Spotify is restarting.
                std::thread::sleep(Duration::from_secs([0, 2, 5, 30, 120][failures.min(4) as usize]));
            }
        })
    });
}

/// Sends learned times to LRCLIB. Gives up after a while; it is no loss.
fn give(shared: &Shared, message: &str) -> bool {
    unsafe {
        // Everything else on this computer goes first.
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST);
    }
    let wanted = || {
        let s = shared.lock();
        s.prefs.share && !s.quit
    };
    // Nor does it run next to a game or anything else that pauses the wallpaper.
    let free = || shared.lock().paused_by.is_none();
    let begin = Instant::now();
    for wait in [0, 60, 600] {
        std::thread::sleep(Duration::from_secs(wait));
        while !free() && wanted() && begin.elapsed().as_secs() < 3 * 3600 {
            std::thread::sleep(Duration::from_secs(20));
        }
        if !wanted() {
            return false;
        }
        match crate::net::share(message, &|| wanted() && free()) {
            Ok(()) => {
                log("sharing: the times of this song are at LRCLIB now");
                return true;
            }
            Err(e) => log(&format!("sharing: {e}")),
        }
    }
    false
}

/// Learns the times of the words while a song plays for the first time (src/learn.rs) and
/// remembers them in `dir`. Has its own thread, so the sound never has to wait.
pub fn learner(shared: Arc<Shared>, live: Arc<Live>, dir: PathBuf) -> Listener {
    let (tx, rx) = sync_channel::<(Vec<f32>, f64)>(300);
    std::thread::spawn(move || crate::steady("learning", || {
        let mut pupil = Pupil::new(live.clone());
        // The song that was learned last.
        let learned = Arc::new(AtomicU64::new(0));
        let mut last = 0.0;
        loop {
            #[cfg(feature = "dev")]
            crate::trip("learning");
            let got = rx.recv_timeout(Duration::from_secs(1));
            if matches!(got, Err(RecvTimeoutError::Disconnected)) {
                return;
            }
            let at = got.as_ref().map_or_else(|_| now(), |g| g.1);
            let (track, song_id, change, pos) = {
                let s = shared.lock();
                let change = (!pupil.knows(s.track, s.song_id)).then(|| {
                    let task = Task { song: s.song.clone(), title: s.title.clone(), artist: s.artist.clone(), duration: s.duration, known: s.lyrics == Lyrics::Learned, near: matches!(s.lyrics, Lyrics::LineSync | Lyrics::WordSync | Lyrics::Learned) };
                    let wanted = matches!(s.lyrics, Lyrics::LineSync | Lyrics::WordSync | Lyrics::Learned | Lyrics::OtherVersion | Lyrics::Guessed) && !s.song.lines.is_empty();
                    (wanted.then_some(task), matches!(s.lyrics, Lyrics::Searching | Lyrics::Offline))
                });
                (s.track, s.song_id, change, s.clock.exact(at))
            };
            let work = |h: Homework, track: u64| {
                let (dir, learned, shared) = (dir.clone(), learned.clone(), shared.clone());
                std::thread::spawn(move || {
                    let Some(l) = h.solve() else { return };
                    match h.save(&dir, &l.song) {
                        Ok(()) if track > 0 => learned.store(track, Relaxed),
                        Ok(()) => {}
                        Err(e) => return log(&format!("learning: could not save: {e}")),
                    }
                    if let Some(m) = Some(()).filter(|_| shared.lock().prefs.share).and_then(|_| h.message(&dir, &l)) {
                        let mark = h.mark(&dir);
                        drop(h); // some megabytes
                        if give(&shared, &m) {
                            let _ = std::fs::write(mark, "");
                        }
                    }
                });
            };
            if let Some((task, maybe)) = change {
                pupil.turn(track, song_id, task, maybe).into_iter().for_each(|h| work(h, 0));
            }
            if pos < last - 20.0 && learned.load(Relaxed) == track {
                // The same song once more: now with the right times.
                learned.store(0, Relaxed);
                shared.edit(|s| s.reload += 1);
            }
            last = pos;
            if let Ok((sound, _)) = got {
                pupil.hear(&sound, pos).into_iter().for_each(|h| work(h, track));
            }
        }
    }));
    Box::new(move |s, at| {
        let mono = s.chunks_exact(2).map(|c| (c[0] as f32 + c[1] as f32) / 65536.0).collect();
        let _ = tx.try_send((mono, at));
    })
}

/// Spotify consists of several processes. The first one is the parent of the others.
pub fn spotify() -> Option<u32> {
    let mut all: Vec<(u32, u32)> = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        while more {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            if String::from_utf16_lossy(&e.szExeFile[..n]).eq_ignore_ascii_case("spotify.exe") {
                all.push((e.th32ProcessID, e.th32ParentProcessID));
            }
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    all.iter().find(|p| !all.iter().any(|q| q.0 == p.1)).map(|p| p.0)
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Ready(SyncSender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Ready_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        let _ = self.0.try_send(());
        Ok(())
    }
}

/// Opens the sound of one program and the programs it started.
unsafe fn open(pid: u32) -> Result<IAudioClient> {
    let mut p = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    let mut v = PROPVARIANT::default();
    let inner = &mut *v.Anonymous.Anonymous;
    inner.vt = VT_BLOB;
    inner.Anonymous.blob = BLOB { cbSize: std::mem::size_of_val(&p) as u32, pBlobData: &mut p as *mut _ as *mut u8 };
    // The blob belongs to us, so nobody else may free it.
    let v = ManuallyDrop::new(v);
    let (tx, rx) = sync_channel(1);
    let done: IActivateAudioInterfaceCompletionHandler = Ready(tx).into();
    let op = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*v), &done)?;
    if rx.recv_timeout(Duration::from_secs(5)).is_err() {
        return Err(E_FAIL.into());
    }
    let (mut hr, mut client) = (HRESULT(0), None);
    op.GetActivateResult(&mut hr, &mut client)?;
    hr.ok()?;
    client.ok_or_else(|| windows::core::Error::from(E_FAIL))?.cast()
}

struct Event(HANDLE);
impl Drop for Event {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn hear(pid: u32, wanted: &dyn Fn() -> bool, also: &mut Listener) -> Result<()> {
    unsafe {
        let client = open(pid)?;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 2,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * 4,
            nBlockAlign: 4,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
            0, 0, &format, None,
        )?;
        let event = Event(CreateEventW(None, false, false, w!(""))?);
        client.SetEventHandle(event.0)?;
        let packets: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        log("sound: following Spotify");
        let mut ears = Analyser::new(RATE as f32);
        let mut last = now();
        let mut quiet = vec![0i16; 0];
        let result = loop {
            let woke = WaitForSingleObject(event.0, 100) == WAIT_OBJECT_0;
            if !wanted() {
                break Ok(());
            }
            let mut new = false;
            let got = (|| -> Result<()> {
                while packets.GetNextPacketSize()? > 0 {
                    let (mut data, mut n, mut flags, mut at) = (std::ptr::null_mut(), 0u32, 0u32, 0u64);
                    packets.GetBuffer(&mut data, &mut n, &mut flags, None, Some(&mut at))?;
                    let len = n as usize * 2;
                    let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null();
                    let s: &[i16] = if silent {
                        quiet.resize(len.max(quiet.len()), 0);
                        &quiet[..len]
                    } else {
                        std::slice::from_raw_parts(data as *const i16, len)
                    };
                    new |= ears.push(s.chunks_exact(2).map(|c| (c[0] as f32 + c[1] as f32) / 65536.0));
                    also(s, moment(at, n));
                    packets.ReleaseBuffer(n)?;
                }
                Ok(())
            })();
            if let Err(e) = got {
                break Err(e);
            }
            let t = now();
            if !woke && t - last > 0.09 {
                // No sound at all: let everything sink.
                ears.silence((t - last) as f32);
                new = true;
            }
            if new {
                last = t;
                *HEARD.lock().unwrap_or_else(|e| e.into_inner()) = Some((t, ears.now));
            }
        };
        let _ = client.Stop();
        result
    }
}

/// When the first sample of a packet was played. Windows counts in tenths of a
/// microsecond; if it gives no usable time, the packet has just ended.
fn moment(at: u64, frames: u32) -> f64 {
    use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
    let (mut c, mut f) = (0i64, 0i64);
    unsafe {
        let _ = QueryPerformanceCounter(&mut c);
        let _ = QueryPerformanceFrequency(&mut f);
    }
    let length = frames as f64 / RATE as f64;
    let ago = c as f64 / f.max(1) as f64 - at as f64 / 1e7;
    now() - if (0.0..1.0).contains(&ago) { ago } else { length }
}
