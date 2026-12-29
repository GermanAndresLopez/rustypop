//! A small log file in the data folder. Device names, Bluetooth addresses and serial numbers must never be written to it.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use windows::Win32::System::SystemInformation::GetLocalTime;

const MAX_BYTES: u64 = 256 * 1024;
const NAME: &str = "rustypop.log";
/// What was written before the file grew too large.
const OLD: &str = "rustypop.old.log";

struct FileLog(Mutex<File>, PathBuf);

impl log::Log for FileLog {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::max_level()
    }

    fn log(&self, r: &log::Record) {
        if !self.enabled(r.metadata()) {
            return;
        }
        let said = r.args().to_string();
        // The glass says how it looks at the screen in each card's own process: once in a file is enough.
        if said.starts_with("glass:") && std::fs::read(&self.1).is_ok_and(|all| String::from_utf8_lossy(&all).contains(&said)) {
            return;
        }
        // SAFETY: takes nothing and returns a plain struct.
        let t = unsafe { GetLocalTime() };
        let line = format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {:5} {}\n",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, r.level(), said
        );
        // A log that cannot be written must not disturb the program.
        let _ = self.0.lock().unwrap_or_else(|p| p.into_inner()).write_all(line.as_bytes());
    }

    fn flush(&self) {}
}

/// Starts the log. Without a writable folder there is simply no log. Only the program itself may begin a new file, not its children.
pub fn start(dir: &Path, child: bool) {
    let path = file(dir);
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    if !child && std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_BYTES) {
        let _ = std::fs::rename(&path, dir.join(OLD));
    }
    if let Ok(file) = OpenOptions::new().create(true).append(true).open(&path)
        && log::set_boxed_logger(Box::new(FileLog(Mutex::new(file), path))).is_ok()
    {
        log::set_max_level(log::LevelFilter::Info);
        // A program that ends by a fault says where. Only fixed texts are written: others could hold something of the user's.
        std::panic::set_hook(Box::new(|p| {
            let at = p.location().map_or_else(String::new, |l| format!(" at {}:{}", l.file(), l.line()));
            log::error!("the program ends by a fault{at}: {}", p.payload().downcast_ref::<&str>().unwrap_or(&"no more is known"));
        }));
    }
}

pub fn file(dir: &Path) -> PathBuf {
    dir.join(NAME)
}

/// The last lines, the newest first.
pub fn latest(dir: &Path, most: usize) -> Vec<String> {
    let read = |name| std::fs::read(dir.join(name)).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let mut lines: Vec<String> = read(NAME).lines().rev().take(most).map(String::from).collect();
    if lines.len() < most {
        lines.extend(read(OLD).lines().rev().take(most - lines.len()).map(String::from));
    }
    lines
}

/// Puts everything that was written into one new file in `to`, below what is asked first when somebody looks for a fault.
pub fn save_copy(dir: &Path, to: &Path) -> std::io::Result<PathBuf> {
    // SAFETY: takes nothing and returns a plain struct.
    let t = unsafe { GetLocalTime() };
    let build = crate::registry::windows_build().unwrap_or_else(|| "not known".into());
    let mut all = format!("RustyPop {}, Windows build {build}\n\n", env!("CARGO_PKG_VERSION")).into_bytes();
    // There is an old one only after a long time.
    all.extend(std::fs::read(dir.join(OLD)).unwrap_or_default());
    all.extend(std::fs::read(file(dir))?);
    let path = to.join(format!("rustypop-log-{:04}-{:02}-{:02}-{:02}{:02}{:02}.txt", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond));
    std::fs::write(&path, all)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_copy_has_all_and_the_page_the_newest() {
        let dir = std::env::temp_dir().join(format!("rustypop-log-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(latest(&dir, 5).is_empty() && save_copy(&dir, &dir).is_err(), "nothing was written yet");
        std::fs::write(dir.join(OLD), "one\ntwo\n").unwrap();
        std::fs::write(file(&dir), "three\nfour\n").unwrap();
        assert_eq!(latest(&dir, 3), ["four", "three", "two"]);
        assert_eq!(latest(&dir, 1), ["four"]);
        let copy = std::fs::read_to_string(save_copy(&dir, &dir).unwrap()).unwrap();
        assert!(copy.starts_with("RustyPop ") && copy.ends_with("\n\none\ntwo\nthree\nfour\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
