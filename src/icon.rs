//! The program's icon for windows and the tray (`logo.rs` draws it).

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, DestroyIcon, GetSystemMetrics, HICON, ICON_BIG, ICON_SMALL, ICONINFO, SM_CXICON, SM_CXSMICON, SendMessageW, WM_SETICON,
};
use windows::core::Result;

use crate::logo::pixels;

pub struct Icon(pub HICON);

impl Drop for Icon {
    fn drop(&mut self) {
        // SAFETY: our own icon, which nothing shows any more.
        let _ = unsafe { DestroyIcon(self.0) };
    }
}

impl Icon {
    pub fn new(size: i32) -> Result<Icon> {
        let color = pixels(size as usize);
        let mask = vec![0u8; (size as usize).div_ceil(16) * 2 * size as usize];
        // SAFETY: both bitmaps are given as many bytes as their sizes ask for; the icon has its own copies when they are let go.
        unsafe {
            let (color, mask) = (CreateBitmap(size, size, 1, 32, Some(color.as_ptr().cast())), CreateBitmap(size, size, 1, 1, Some(mask.as_ptr().cast())));
            let icon = CreateIconIndirect(&ICONINFO { fIcon: true.into(), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color });
            let _ = DeleteObject(color.into());
            let _ = DeleteObject(mask.into());
            icon.map(Icon)
        }
    }

    /// Of the size Windows uses beside the clock.
    pub fn small() -> Result<Icon> {
        // SAFETY: a plain question.
        Icon::new(unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16))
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

    #[test]
    fn the_icon_has_clear_corners_and_a_full_middle() {
        for size in [16, 20, 32, 48] {
            let p = pixels(size);
            assert_eq!(p.len(), size * size * 4);
            assert!(p[3] < 40, "{size}: the corner is empty");
            assert_eq!(p[(size / 2 * size + size / 2) * 4 + 3], 255);
            assert!(p.as_chunks::<4>().0.iter().all(|p| p[..3].iter().all(|c| *c <= p[3].saturating_add(1))), "premultiplied");
            assert!(Icon::new(size as i32).is_ok());
        }
    }
}
