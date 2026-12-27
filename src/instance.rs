//! One RustyPop per session. A second start asks the first one to open its settings; `--uninstall` asks it to end.

use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::Threading::{CreateMutexW, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, PostMessageW, WM_APP, WM_CLOSE};
use windows::core::{PCWSTR, w};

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
