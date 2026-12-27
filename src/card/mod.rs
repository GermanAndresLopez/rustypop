//! The card: what it says, how it is laid out, how it is drawn and the window it lives in.

pub mod anim;
pub mod gpu;
mod input;
mod math;
mod mesh;
pub mod models;
pub mod painter;
pub mod picture;
pub mod place;
pub mod scene;
mod screen;
mod studio;
pub mod window;

use crate::config::{CardSize, CardStyle};
use crate::look::{Color, Look, Material, Theme};

/// What a card says.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Content {
    pub title: String,
    pub state: String,
    pub level: Option<Level>,
}

/// A battery or a disk. A device that reports nothing has none.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Level {
    pub text: String,
    /// 0 to 1.
    pub filled: f32,
    pub low: bool,
}

/// The card's colours.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skin {
    /// Over glass this is only a wash.
    fill: Color,
    text: Color,
    /// A hairline inside the outline.
    edge: Color,
    level: Color,
    danger: Color,
    /// The strength of the large and the small shadow.
    shadows: [f32; 2],
    /// There is a background at all.
    body: bool,
    glass: bool,
    pub dark: bool,
    /// The hologram is drawn dark, to be seen on a light card.
    ink: bool,
}

/// The part of the theme's own colour that lies over glass, from rustyfiles' "surface" of 0 to 100.
fn wash(dark: bool, surface: f32) -> f32 {
    let (half, full) = if dark { (0.18, 0.40) } else { (0.20, 0.30) };
    let v = surface / 50.0;
    if v <= 1.0 { half * v } else { half + (full - half) * (v - 1.0) }
}

impl Skin {
    pub fn new(style: CardStyle, look: &Look) -> Skin {
        let c = |v: u32| Color { r: (v >> 16) as u8, g: (v >> 8) as u8, b: v as u8, a: 255 };
        let theme = match style {
            CardStyle::Light => Theme::Light,
            CardStyle::Dark | CardStyle::None => Theme::Dark,
            CardStyle::Black => Theme::Black,
            CardStyle::Auto | CardStyle::Glass => look.theme,
        };
        let glass = style == CardStyle::Glass || style == CardStyle::Auto && look.material == Material::Glass;
        let (fill, text, edge, shadows) = match theme {
            Theme::Light => (c(0xffffff), c(0x1b1b1f), Color { a: 10, ..c(0) }, [0.25, 0.10]),
            Theme::Dark => (c(0x1c1c20), c(0xffffff), Color { a: 28, ..c(0xffffff) }, [0.45, 0.18]),
            Theme::Black => (c(0x000000), c(0xffffff), Color { a: 28, ..c(0xffffff) }, [0.55, 0.20]),
        };
        let light = theme == Theme::Light;
        let fill = if glass { Color { a: (wash(!light, look.glass.surface) * 255.0) as u8, ..fill } } else { fill };
        Skin {
            fill,
            text,
            edge,
            level: c(0x30b859),
            danger: if theme == look.theme { look.colors.danger } else { c(0xff4539) },
            shadows,
            body: style != CardStyle::None,
            glass,
            dark: !light,
            ink: light,
        }
    }

    fn without_glass(self) -> Skin {
        Skin { fill: Color { a: 255, ..self.fill }, glass: false, ..self }
    }
}

/// x, y, width, height in logical pixels.
pub type Area = [f32; 4];

/// Room around the card, for its shadow and for the way it comes in: left and right, top, bottom.
const MARGIN: [f32; 3] = [70.0, 100.0, 130.0];

/// Where everything stands, in logical pixels from the card's own corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub size: [f32; 2],
    radius: f32,
    model: Area,
    centered: bool,
    title: Area,
    title_font: f32,
    state: Area,
    state_font: f32,
    level: Area,
    level_font: f32,
    bar: Area,
    close: Area,
}

impl Layout {
    /// `text` is the size of the text, 1 is the usual.
    pub fn new(size: CardSize, has_level: bool, text: f32) -> Layout {
        let (fonts, gaps, bar_height) = match size {
            // name, state, figure; the gaps after the name, after the state, after the figure
            CardSize::Large => ([23.0, 15.0, 17.0], [3.0, 16.0, 6.0], 6.0),
            CardSize::Compact => ([18.0, 14.0, 14.0], [2.0, 7.0, 4.0], 6.0),
        };
        let fonts = fonts.map(|f| f * text);
        let lines = [fonts[0] * 1.25, fonts[1] * 1.4, fonts[2] * 1.4];
        let level_block = if has_level { gaps[1] + lines[2] + gaps[2] + bar_height } else { 0.0 };
        let block = lines[0] + gaps[0] + lines[1] + level_block;
        let (card, radius, model, centered, x, y, w) = match size {
            CardSize::Large => {
                let w: f32 = 372.0;
                ([w, 6.0 + 268.0 + block + 26.0], 38.0, [24.0, 6.0, w - 48.0, 268.0], true, 24.0, 274.0, w - 48.0)
            }
            CardSize::Compact => {
                let h = (block + 36.0).max(140.0);
                ([410.0, h], 32.0, [10.0, (h - 124.0) / 2.0, 124.0, 124.0], false, 148.0, (h - block) / 2.0, 226.0)
            }
        };
        let state = y + lines[0] + gaps[0];
        let level = state + lines[1] + gaps[1];
        let bar_width = w.min(172.0);
        let inset = if centered { 16.0 } else { 14.0 };
        Layout {
            size: card,
            radius,
            model,
            centered,
            title: [x, y, w, lines[0]],
            title_font: fonts[0],
            state: [x, state, w, lines[1]],
            state_font: fonts[1],
            level: [x, level, w, lines[2]],
            level_font: fonts[2],
            bar: [if centered { x + (w - bar_width) / 2.0 } else { x }, level + lines[2] + gaps[2], bar_width, bar_height],
            close: [card[0] - inset - 26.0, inset, 26.0, 26.0],
        }
    }

    /// The whole window: the card and the room around it.
    pub fn window_size(&self) -> [f32; 2] {
        [self.size[0] + 2.0 * MARGIN[0], self.size[1] + MARGIN[1] + MARGIN[2]]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_fits_in_the_card_at_every_text_size() {
        for size in [CardSize::Large, CardSize::Compact] {
            for text in [0.87, 1.0, 1.25, 2.0] {
                for has_level in [false, true] {
                    let l = Layout::new(size, has_level, text);
                    let mut last = 0.0;
                    let areas: &[Area] = if has_level { &[l.title, l.state, l.level, l.bar] } else { &[l.title, l.state] };
                    for a in areas {
                        assert!(a[0] >= 0.0 && a[0] + a[2] <= l.size[0] && a[1] >= last && a[1] + a[3] <= l.size[1] - 10.0, "{size:?} {text} {a:?}");
                        last = a[1] + a[3];
                    }
                    assert!(l.model[1] >= 0.0 && l.model[1] + l.model[3] <= l.size[1]);
                }
            }
        }
    }

    #[test]
    fn glass_is_used_where_it_is_wanted() {
        let mut look = Look::of_windows(Some("dark"));
        look.material = Material::Solid;
        assert!(!Skin::new(CardStyle::Auto, &look).glass && Skin::new(CardStyle::Glass, &look).glass);
        look.material = Material::Glass;
        let auto = Skin::new(CardStyle::Auto, &look);
        assert!(auto.glass && auto.fill.a < 128 && auto.without_glass().fill.a == 255);
        assert!(!Skin::new(CardStyle::Light, &look).glass && !Skin::new(CardStyle::None, &look).body);
        assert_eq!([0.0, 50.0, 100.0].map(|s| wash(true, s)), [0.0, 0.18, 0.40]);
    }

    #[test]
    fn the_usual_compact_card_is_as_the_reference() {
        assert_eq!(Layout::new(CardSize::Compact, true, 1.0).size, [410.0, 140.0]);
    }
}
