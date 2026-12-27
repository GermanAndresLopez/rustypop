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

/// The place the user chose is kept in thousandths of the free room, so that it holds on another screen.
fn part(free: i32, thousandths: u32) -> i32 {
    (free.max(0) as i64 * thousandths.min(1000) as i64 / 1000) as i32
}

/// The thousandths for a card that was put at `card`.
pub fn own(work: Rect, card: Rect) -> [u32; 2] {
    let of = |at: i32, free: i32| if free > 0 { ((at as i64 * 1000 + free as i64 / 2) / free as i64).clamp(0, 1000) as u32 } else { 500 };
    [of(card.x - work.x, work.w - card.w), of(card.y - work.y, work.h - card.h)]
}

/// The card's rectangle in pixels. `work` is the monitor's area without the taskbar, `size` the card's logical size.
pub fn card(work: Rect, size: [f32; 2], scale: f32, position: Position, own: [u32; 2]) -> Rect {
    use Position::*;
    let px = |v: f32| (v * scale).round() as i32;
    let (w, h, gap) = (px(size[0]), px(size[1]), px(GAP));
    let x = match position {
        TopLeft | BottomLeft => work.x + gap,
        TopCenter | BottomCenter => work.x + (work.w - w) / 2,
        TopRight | BottomRight => work.x + work.w - w - gap,
        Custom => work.x + part(work.w - w, own[0]),
    };
    let y = if position == Custom {
        work.y + part(work.h - h, own[1])
    } else if from_top(position, own) { work.y + gap } else { work.y + work.h - h - gap };
    // On a screen that is too small the card's beginning is what must be seen.
    Rect { x: x.min(work.x + work.w - w).max(work.x), y: y.min(work.y + work.h - h).max(work.y), w, h }
}

/// Whether the card is nearer to the top, which is then where it comes from.
pub fn from_top(position: Position, own: [u32; 2]) -> bool {
    matches!(position, Position::TopLeft | Position::TopCenter | Position::TopRight) || position == Position::Custom && own[1] < 500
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
                    let r = card(work, SIZE, scale, p, [0; 2]);
                    assert!(r.x >= work.x && r.y >= work.y && r.x + r.w <= work.x + work.w && r.y + r.h <= work.y + work.h, "{work:?} {scale} {p:?}: {r:?}");
                    assert_eq!(r.w, (SIZE[0] * scale) as i32);
                }
            }
        }
    }

    #[test]
    fn the_usual_place_is_the_middle_of_the_bottom() {
        let r = card(Rect { x: 0, y: 0, w: 1920, h: 1032 }, SIZE, 1.0, Position::BottomCenter, [0; 2]);
        assert_eq!(r, Rect { x: 760, y: 868, w: 400, h: 140 });
    }

    #[test]
    fn a_place_of_ones_own_is_kept_on_every_screen() {
        let work = Rect { x: -1920, y: 40, w: 1920, h: 1000 };
        let put = Rect { x: -1500, y: 300, w: 400, h: 140 };
        let kept = own(work, put);
        let back = card(work, SIZE, 1.0, Position::Custom, kept);
        assert!((back.x - put.x).abs() <= 1 && (back.y - put.y).abs() <= 1, "{back:?}");
        assert_eq!(own(work, Rect { x: 5000, y: -900, ..put }), [1000, 0]);
        let other = card(Rect { x: 0, y: 0, w: 1366, h: 720 }, SIZE, 1.5, Position::Custom, kept);
        assert!(other.x >= 0 && other.x + other.w <= 1366 && other.y + other.h <= 720);
    }

    #[test]
    fn a_screen_that_is_too_small_shows_the_beginning() {
        let r = card(Rect { x: 10, y: 20, w: 300, h: 100 }, SIZE, 1.0, Position::BottomRight, [0; 2]);
        assert_eq!((r.x, r.y), (10, 20));
    }
}
