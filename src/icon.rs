//! The program's icon, drawn by code: a card with a device's dot that pops out of a rounded square.

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, DestroyIcon, GetSystemMetrics, HICON, ICON_BIG, ICON_SMALL, ICONINFO, SM_CXICON, SM_CXSMICON, SendMessageW, WM_SETICON,
};
use windows::core::Result;

/// How far a point is outside of a rounded rectangle around (cx, cy).
fn rounded(x: f32, y: f32, cx: f32, cy: f32, w: f32, h: f32, r: f32) -> f32 {
    let (dx, dy) = ((x - cx).abs() - w + r, (y - cy).abs() - h + r);
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r
}

/// `size` by `size` pixels: blue, green, red, alpha, premultiplied.
pub fn pixels(size: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(size * size * 4);
    let edge = 1.0 / size as f32;
    for py in 0..size {
        for px in 0..size {
            let (x, y) = ((px as f32 + 0.5) * edge, (py as f32 + 0.5) * edge);
            let mut c = [0.0f32; 4];
            let mut over = |distance: f32, color: [f32; 3], strength: f32| {
                let a = (0.5 - distance / edge).clamp(0.0, 1.0) * strength;
                for i in 0..3 {
                    c[i] = color[i] * a + c[i] * (1.0 - a);
                }
                c[3] = a + c[3] * (1.0 - a);
            };
            let t = (x + y) / 2.0;
            let mix = |a: f32, b: f32| a + (b - a) * t;
            over(rounded(x, y, 0.5, 0.5, 0.47, 0.47, 0.23), [mix(0.30, 0.55), mix(0.52, 0.36), mix(0.98, 0.93)], 1.0);
            over(rounded(x, y, 0.5, 0.55, 0.33, 0.19, 0.11), [1.0, 1.0, 1.0], 1.0);
            over((x - 0.35).hypot(y - 0.55) - 0.095, [mix(0.98, 0.96), mix(0.45, 0.38), mix(0.35, 0.32)], 1.0);
            over(rounded(x, y, 0.62, 0.505, 0.115, 0.03, 0.03), [0.2, 0.22, 0.34], 1.0);
            over(rounded(x, y, 0.58, 0.605, 0.075, 0.025, 0.025), [0.2, 0.22, 0.34], 0.5);
            out.extend([c[2], c[1], c[0], c[3]].map(|v| (v * 255.0).round() as u8));
        }
    }
    out
}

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
