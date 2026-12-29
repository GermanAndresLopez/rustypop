//! The program's icon, for windows, the tray and the settings. It is in the exe: `build.rs` puts `assets/rustypop.ico` there.

use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::{FindResourceW, GetModuleHandleW, LoadResource, LockResource, SizeofResource};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetSystemMetrics, HICON, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW, RT_ICON, SM_CXICON, SM_CXSMICON, SendMessageW, WM_SETICON};
use windows::core::{PCWSTR, Result};

/// The number of the picture of 256 pixels, a PNG, by its order in the file.
const LARGE: usize = 10;

pub struct Icon(pub HICON);

impl Drop for Icon {
    fn drop(&mut self) {
        // SAFETY: our own icon, which nothing shows any more.
        let _ = unsafe { DestroyIcon(self.0) };
    }
}

impl Icon {
    pub fn new(size: i32) -> Result<Icon> {
        // SAFETY: icon number 1 of our own exe; without LR_SHARED it is ours to destroy.
        unsafe { LoadImageW(Some(GetModuleHandleW(None)?.into()), PCWSTR(1 as _), IMAGE_ICON, size, size, LR_DEFAULTCOLOR) }.map(|h| Icon(HICON(h.0)))
    }

    /// Of the size Windows uses in the system tray.
    pub fn small() -> Result<Icon> {
        // SAFETY: a plain question.
        Icon::new(unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16))
    }
}

/// The icon in its largest size, as a PNG.
pub fn png() -> Result<&'static [u8]> {
    // SAFETY: resources of our own exe stay in memory as long as the program, and are as long as Windows says.
    unsafe {
        let module = Some(GetModuleHandleW(None)?);
        let found = FindResourceW(module, PCWSTR(LARGE as _), RT_ICON);
        if found.is_invalid() {
            return Err(windows::core::Error::from_thread());
        }
        let (at, len) = (LockResource(LoadResource(module, found)?), SizeofResource(module, found));
        if at.is_null() { Err(E_FAIL.into()) } else { Ok(std::slice::from_raw_parts(at.cast(), len as usize)) }
    }
}

/// Gives a window its icons; they have to live as long as it does.
pub fn set(hwnd: HWND) -> Vec<Icon> {
    // SAFETY: a plain question.
    let large = Icon::new(unsafe { GetSystemMetrics(SM_CXICON) }.max(32));
    let mut kept = vec![];
    for (which, icon) in [(ICON_SMALL, Icon::small()), (ICON_BIG, large)] {
        match icon {
            Ok(i) => {
                // SAFETY: our own window and icon.
                unsafe { SendMessageW(hwnd, WM_SETICON, Some(WPARAM(which as usize)), Some(LPARAM(i.0.0 as isize))) };
                kept.push(i);
            }
            Err(e) => log::warn!("an icon cannot be made: {e}"),
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::picture::{Source, read};

    #[test]
    fn the_icon_is_in_the_exe_in_every_size() {
        for size in [16, 20, 24, 28, 32, 48] {
            assert!(Icon::new(size).is_ok(), "{size}");
        }
    }

    #[test]
    fn its_picture_has_clear_corners_and_a_full_middle() {
        let (p, size) = read(Source::Bytes(png().unwrap()), None).unwrap();
        assert_eq!((size, p.len()), ([256; 2], 256 * 256 * 4));
        assert!(p[3] < 40, "the corner is empty");
        assert_eq!(p[(128 * 256 + 128) * 4 + 3], 255);
    }
}
