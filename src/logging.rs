//! A small log file in the data folder. Device names, Bluetooth addresses and serial numbers must never be written to it.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;

use windows::Win32::System::SystemInformation::GetLocalTime;

const MAX_BYTES: u64 = 256 * 1024;

struct FileLog(Mutex<File>);

impl log::Log for FileLog {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::max_level()
    }

    fn log(&self, r: &log::Record) {
        if !self.enabled(r.metadata()) {
            return;
        }
        // SAFETY: takes nothing and returns a plain struct.
        let t = unsafe { GetLocalTime() };
        let line = format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {:5} {}\n",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, r.level(), r.args()
        );
        // A log that cannot be written must not disturb the program.
        let _ = self.0.lock().unwrap_or_else(|p| p.into_inner()).write_all(line.as_bytes());
    }

    fn flush(&self) {}
}

/// Starts the log. Without a writable folder there is simply no log. Only the program itself may begin a new file, not its children.
pub fn start(dir: &Path, child: bool) {
    let path = dir.join("rustypop.log");
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    if !child && std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_BYTES) {
        let _ = std::fs::rename(&path, dir.join("rustypop.old.log"));
    }
    if let Ok(file) = OpenOptions::new().create(true).append(true).open(&path)
        && log::set_boxed_logger(Box::new(FileLog(Mutex::new(file)))).is_ok()
    {
        log::set_max_level(log::LevelFilter::Info);
    }
}
