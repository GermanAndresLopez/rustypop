//! One RustyPop per session. A second start asks the first one to open its settings; `--uninstall` asks it to end.

use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::Threading::{
    CreateMutexW, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, PostMessageW, WM_APP, WM_CLOSE};
use windows::core::{PCWSTR, PWSTR, w};

/// The class of the hidden window that receives the messages.
pub const CLASS: PCWSTR = w!("RustyPop.Main");
/// Open the settings.
pub const WM_OPEN_SETTINGS: u32 = WM_APP + 1;

/// Held for as long as this is the running instance.
pub struct Lock(HANDLE);

impl Drop for Lock {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and is closed only here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// `None`: another instance is running.
pub fn lock() -> windows::core::Result<Option<Lock>> {
    // SAFETY: a constant name; GetLastError is read right after the call that sets it.
    unsafe {
        let lock = Lock(CreateMutexW(None, false, w!(r"Local\RustyPop.Instance"))?);
        Ok((GetLastError() != ERROR_ALREADY_EXISTS).then_some(lock))
    }
}

fn window() -> Option<HWND> {
    // SAFETY: a constant class name.
    unsafe { FindWindowW(CLASS, None) }.ok()
}

/// Asks the running instance to open its settings. It may still be starting, so its window gets a moment to appear.
pub fn ask_for_settings() -> bool {
    for _ in 0..20 {
        if let Some(h) = window() {
            let mut pid = 0;
            // SAFETY: a window that went away meanwhile makes the calls fail and nothing else.
            return unsafe {
                GetWindowThreadProcessId(h, Some(&mut pid));
                // Only the program the user just started may give the foreground away.
                let _ = AllowSetForegroundWindow(pid);
                PostMessageW(Some(h), WM_OPEN_SETTINGS, WPARAM(0), LPARAM(0)).is_ok()
            };
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}

/// Asks the running instance to end and waits for it. True when none is left.
pub fn end_running() -> bool {
    let Some(h) = window() else { return true };
    let mut pid = 0;
    // SAFETY: the process handle is opened before the window is asked to close, so the id cannot have been given to another
    // process, and it is closed below.
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut pid));
        let process = OpenProcess(PROCESS_SYNCHRONIZE, false, pid);
        let asked = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok();
        match process {
            Ok(p) => {
                let ended = asked && WaitForSingleObject(p, 5000) == WAIT_OBJECT_0;
                let _ = CloseHandle(p);
                ended
            }
            Err(_) => window().is_none(),
        }
    }
}

/// rustyfiles updates an add-on while it runs, and leaves the older version running. When that is the instance there is, it is ended, so
/// that opening RustyPop after an update opens the new one. True when it ended.
pub fn end_older() -> bool {
    let (Some(running), Ok(program)) = (running_program(), std::env::current_exe()) else { return false };
    replaces(&program, &running) && end_running()
}

/// rustyfiles' note in an add-on's folder of which version is installed.
pub fn installed_note() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    version(&program)?;
    Some(program.ancestors().nth(2)?.join("installed.json"))
}

/// The program of a newer version, when rustyfiles has installed one beside this one.
pub fn newer_installed() -> Option<PathBuf> {
    // While it is being written it makes no sense; the end of the writing is told too.
    let note: serde_json::Value = serde_json::from_slice(&std::fs::read(installed_note()?).ok()?).ok()?;
    let ours = std::env::current_exe().ok()?;
    let program = ours.ancestors().nth(2)?.join(note.get("version")?.as_str()?).join(ours.file_name()?);
    (replaces(&program, &ours) && program.is_file()).then_some(program)
}

/// Starts the newer version, which ends this one (`end_older`) and takes its place.
pub fn start_newer(program: &Path, args: impl IntoIterator<Item = std::ffi::OsString>) -> std::io::Result<()> {
    let mut command = std::process::Command::new(program);
    // Not in our own folder, which rustyfiles wants to remove.
    if let Some(dir) = program.parent() {
        command.current_dir(dir);
    }
    command.args(args).spawn().map(drop)
}

/// The version that the folder of a program is named after.
fn version(program: &Path) -> Option<Vec<u32>> {
    program.parent()?.file_name()?.to_str()?.split('.').map(|n| n.parse().ok()).collect()
}

/// The program file of the running instance.
fn running_program() -> Option<PathBuf> {
    let h = window()?;
    let (mut pid, mut path, mut len) = (0, [0u16; 1024], 1024);
    // SAFETY: `len` is the size of `path`, which outlives the call; the process handle is closed right after its only use.
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut pid));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let read = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        read.ok()?;
    }
    Some(std::ffi::OsString::from_wide(path.get(..len as usize)?).into())
}

/// Whether `program` is a newer version than `running`, both in rustyfiles' folders `<id>\<version>`. A copy kept elsewhere is left alone.
fn replaces(program: &Path, running: &Path) -> bool {
    let home = |p: &Path| p.ancestors().nth(2).map(|h| h.to_string_lossy().to_lowercase());
    home(program) == home(running) && matches!((version(program), version(running)), (Some(new), Some(old)) if new > old)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_newer_version_beside_the_running_one_replaces_it() {
        let of = |program: &str, running: &str| replaces(Path::new(program), Path::new(running));
        assert!(of(r"C:\a\rustypop\0.1.10\rustypop.exe", r"C:\A\rustypop\0.1.9\rustypop.exe"));
        assert!(!of(r"C:\a\rustypop\0.1.2\rustypop.exe", r"C:\a\rustypop\0.1.2\rustypop.exe"));
        assert!(!of(r"C:\a\rustypop\0.1.0\rustypop.exe", r"C:\a\rustypop\0.1.2\rustypop.exe"));
        assert!(!of(r"C:\a\rustypop\0.1.2\rustypop.exe", r"D:\mine\0.1.0\rustypop.exe"));
        assert!(!of(r"C:\a\release\rustypop.exe", r"C:\a\debug\rustypop.exe"));
    }
}
