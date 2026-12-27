//! Where on the screen a card goes.

use crate::config::Position;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Logical pixels between the card and the edge of the work area.
const GAP: f32 = 24.0;

/// The card's rectangle in pixels. `work` is the monitor's area without the taskbar, `size` the card's logical size.
pub fn card(work: Rect, size: [f32; 2], scale: f32, position: Position) -> Rect {
    use Position::*;
    let px = |v: f32| (v * scale).round() as i32;
    let (w, h, gap) = (px(size[0]), px(size[1]), px(GAP));
    let x = match position {
        TopLeft | BottomLeft => work.x + gap,
        TopCenter | BottomCenter => work.x + (work.w - w) / 2,
        TopRight | BottomRight => work.x + work.w - w - gap,
    };
    let y = if from_top(position) { work.y + gap } else { work.y + work.h - h - gap };
    // On a screen that is too small the card's beginning is what must be seen.
    Rect { x: x.min(work.x + work.w - w).max(work.x), y: y.min(work.y + work.h - h).max(work.y), w, h }
}

pub fn from_top(position: Position) -> bool {
    matches!(position, Position::TopLeft | Position::TopCenter | Position::TopRight)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: [f32; 2] = [400.0, 140.0];

    #[test]
    fn the_six_places_at_every_scale_stay_in_the_work_area() {
        // The taskbar at the bottom, at the left, at the top; a monitor to the left of the main one.
        let works = [Rect { x: 0, y: 0, w: 1920, h: 1032 }, Rect { x: 62, y: 0, w: 1858, h: 1080 }, Rect { x: 0, y: 48, w: 1366, h: 720 }, Rect { x: -2560, y: -200, w: 2560, h: 1392 }];
        for work in works {
            for scale in [1.0, 1.25, 1.5, 2.0] {
                for p in [Position::TopLeft, Position::TopCenter, Position::TopRight, Position::BottomLeft, Position::BottomCenter, Position::BottomRight] {
                    let r = card(work, SIZE, scale, p);
                    assert!(r.x >= work.x && r.y >= work.y && r.x + r.w <= work.x + work.w && r.y + r.h <= work.y + work.h, "{work:?} {scale} {p:?}: {r:?}");
                    assert_eq!(r.w, (SIZE[0] * scale) as i32);
                }
            }
        }
    }

    #[test]
    fn the_usual_place_is_the_middle_of_the_bottom() {
        let r = card(Rect { x: 0, y: 0, w: 1920, h: 1032 }, SIZE, 1.0, Position::BottomCenter);
        assert_eq!(r, Rect { x: 760, y: 868, w: 400, h: 140 });
    }

    #[test]
    fn a_screen_that_is_too_small_shows_the_beginning() {
        let r = card(Rect { x: 10, y: 20, w: 300, h: 100 }, SIZE, 1.0, Position::BottomRight);
        assert_eq!((r.x, r.y), (10, 20));
    }
}
