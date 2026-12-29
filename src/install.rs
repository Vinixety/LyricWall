//! Gets a newer version, puts it in LyricWall's own folder and starts it. The version
//! before is kept until the new one has shown that it runs.

use crate::update::{self, Latest};
use crate::{log, net};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What looking for a new version came to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    /// Nothing newer exists.
    Newest,
    /// The new version is in place and waits for a restart.
    Ready([u32; 3]),
}

pub fn show(v: [u32; 3]) -> String {
    format!("{}.{}.{}", v[0], v[1], v[2])
}

/// Files in LyricWall's folder.
pub struct Place(pub PathBuf);

impl Place {
    /// The copy that Windows starts and that updates replace.
    pub fn home(&self) -> PathBuf {
        self.0.join("LyricWall.exe")
    }
    fn before(&self) -> PathBuf {
        self.0.join("LyricWall.old")
    }
    fn note(&self) -> PathBuf {
        self.0.join("installed.txt")
    }
    fn read(&self, key: &str) -> Option<String> {
        let t = std::fs::read_to_string(self.note()).ok()?;
        t.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('=')).map(|s| s.trim().to_string())
    }
    fn write(&self, key: &str, value: &str) {
        let t = std::fs::read_to_string(self.note()).unwrap_or_default();
        let mut l: Vec<String> = t.lines().filter(|l| !l.starts_with(&format!("{key}="))).map(str::to_string).collect();
        l.push(format!("{key}={value}"));
        let _ = std::fs::write(self.note(), l.join("\n") + "\n");
    }

    /// The version of the installed copy, if there is one.
    pub fn installed(&self) -> Option<[u32; 3]> {
        self.home().exists().then(|| update::version(&self.read("version")?)).flatten()
    }
    pub fn set_installed(&self, v: [u32; 3]) {
        self.write("version", &show(v));
    }

    /// A version that did not run is not tried again.
    fn bad(&self) -> Option<[u32; 3]> {
        update::version(&self.read("bad")?)
    }

    /// Has a day passed since the last look? Unix time in seconds.
    pub fn due(&self, unix: u64) -> bool {
        let last = self.read("looked").and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        unix < last || unix - last >= 23 * 3600
    }
    pub fn looked(&self, unix: u64) {
        self.write("looked", &unix.to_string());
    }

    /// Looks for a newer version and, if there is one, installs it.
    pub fn check(&self) -> Result<Outcome, String> {
        let text = net::latest()?;
        let l = update::parse(&text).ok_or("the update page is not readable")?;
        log(&format!("update: newest version is {}", show(l.version)));
        if l.version <= update::mine() || self.bad() == Some(l.version) {
            return Ok(Outcome::Newest);
        }
        if self.installed() == Some(l.version) {
            return Ok(Outcome::Ready(l.version));
        }
        let file = net::download()?;
        self.install(&l, &file)?;
        log(&format!("update: {} is installed", show(l.version)));
        Ok(Outcome::Ready(l.version))
    }

    pub fn install(&self, l: &Latest, file: &[u8]) -> Result<(), String> {
        if !update::genuine(l, file) {
            // Right after publishing, the page and the file can differ for some minutes.
            return Err("the downloaded file is not the announced one; not installed".into());
        }
        let e = |what: &'static str| move |e: std::io::Error| format!("{what}: {e}");
        let new = self.0.join("LyricWall.new");
        std::fs::write(&new, file).map_err(e("could not save"))?;
        // What is on the disk now has to be right as well.
        if !std::fs::read(&new).is_ok_and(|b| update::genuine(l, &b)) {
            let _ = std::fs::remove_file(&new);
            return Err("the saved file is damaged; not installed".into());
        }
        // A program that is running can be renamed, but not overwritten.
        let _ = std::fs::remove_file(self.before());
        if self.home().exists() {
            std::fs::rename(self.home(), self.before()).map_err(e("could not move the old version"))?;
        }
        if let Err(x) = std::fs::rename(&new, self.home()) {
            let _ = std::fs::rename(self.before(), self.home());
            return Err(format!("could not put the new version in place: {x}"));
        }
        self.set_installed(l.version);
        Ok(())
    }

    /// Starts the installed version after this one has stopped, and makes sure it runs.
    /// If not, the version before comes back.
    pub fn hand_over(&self, tell: bool) {
        let start = |p: &Path, tell: bool| {
            std::process::Command::new(p).arg("--updated").args(tell.then_some("--tell")).current_dir(&self.0).spawn()
        };
        let trouble = match start(&self.home(), tell) {
            Ok(mut child) => {
                std::thread::sleep(Duration::from_secs(12));
                match child.try_wait() {
                    Ok(None) => return,
                    Ok(Some(c)) => c.to_string(),
                    Err(e) => e.to_string(),
                }
            }
            Err(e) => e.to_string(),
        };
        log(&format!("update: the new version does not run ({trouble}); going back"));
        if self.before().exists() {
            if let Some(v) = self.read("version") {
                self.write("bad", &v);
            }
            let _ = std::fs::remove_file(self.home());
            let _ = std::fs::rename(self.before(), self.home());
            self.set_installed(update::mine());
            let _ = start(&self.home(), false);
        }
    }

    /// The new version runs, so the one before can go.
    pub fn tidy(&self) {
        let _ = std::fs::remove_file(self.before());
        let _ = std::fs::remove_file(self.0.join("LyricWall.new"));
    }
}
