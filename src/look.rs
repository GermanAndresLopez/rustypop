//! rustyfiles' look, from the `look.json` it writes for its add-ons (docs/addons.md there). Without that file, Windows' own
//! theme and accent.

use std::path::{Path, PathBuf};

use serde_json::Value;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_SHARE_DELETE,
    FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadDirectoryChangesW,
};
use windows::core::HSTRING;

use crate::registry;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    const fn rgba(v: u32) -> Color {
        Color { r: (v >> 24) as u8, g: (v >> 16) as u8, b: (v >> 8) as u8, a: v as u8 }
    }

    /// `#RRGGBB` or `#RRGGBBAA`.
    pub fn parse(s: &str) -> Option<Color> {
        let hex = s.strip_prefix('#').filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))?;
        let v = u32::from_str_radix(hex, 16).ok()?;
        match hex.len() {
            6 => Some(Color::rgba(v << 8 | 0xff)),
            8 => Some(Color::rgba(v)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Theme {
    Light,
    Dark,
    Black,
}

impl Theme {
    fn named(s: &str) -> Option<Theme> {
        match s {
            "light" => Some(Theme::Light),
            "dark" => Some(Theme::Dark),
            "black" => Some(Theme::Black),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Material {
    Solid,
    Mica,
    MicaAlt,
    Acrylic,
    Glass,
}

impl Material {
    /// A material we do not know is drawn solid.
    fn named(s: &str) -> Material {
        match s {
            "mica" => Material::Mica,
            "mica_alt" => Material::MicaAlt,
            "acrylic" => Material::Acrylic,
            "glass" => Material::Glass,
            _ => Material::Solid,
        }
    }
}

/// HyperGlass' values, 0 to 100.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Glass {
    pub frost: f32,
    pub tint: f32,
    pub refraction: f32,
    pub saturation: f32,
    /// The strength of our own wash over the glass.
    pub surface: f32,
}

impl Default for Glass {
    fn default() -> Glass {
        Glass { frost: 50.0, tint: 50.0, refraction: 50.0, saturation: 50.0, surface: 50.0 }
    }
}

/// The colours of the file that RustyPop draws with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Palette {
    pub window: Color,
    pub card: Color,
    pub text: Color,
    pub text_secondary: Color,
    pub border: Color,
    pub divider: Color,
    pub accent_text: Color,
    pub hover: Color,
    pub pressed: Color,
    pub selection: Color,
    pub danger: Color,
}

impl Palette {
    fn of(theme: Theme) -> Palette {
        let c = Color::rgba;
        let dark = Palette {
            window: c(0x20202066),
            card: c(0x2c2c2cff),
            text: c(0xfffffff0),
            text_secondary: c(0xffffffb3),
            border: c(0xffffff14),
            divider: c(0xffffff12),
            accent_text: c(0x000000e6),
            hover: c(0xffffff0f),
            pressed: c(0xffffff1a),
            selection: c(0xffffff16),
            danger: c(0xff99a4ff),
        };
        match theme {
            Theme::Dark => dark,
            Theme::Black => Palette { window: c(0x000000ff), card: c(0x101010ff), ..dark },
            Theme::Light => Palette {
                window: c(0xf3f3f366),
                card: c(0xffffffff),
                text: c(0x000000e4),
                text_secondary: c(0x0000009e),
                border: c(0x0000000f),
                divider: c(0x0000000f),
                accent_text: c(0xffffffff),
                hover: c(0x00000009),
                pressed: c(0x00000006),
                selection: c(0x00000010),
                danger: c(0xc42b1cff),
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Look {
    pub theme: Theme,
    pub accent: Color,
    pub font: String,
    pub text_percent: u32,
    /// `None`: not said.
    pub language: Option<String>,
    pub material: Material,
    pub glass: Glass,
    pub colors: Palette,
}

impl Look {
    fn of(theme: Theme, accent: Color) -> Look {
        Look {
            theme,
            accent,
            font: "Segoe UI".into(),
            text_percent: 100,
            language: None,
            material: Material::Solid,
            glass: Glass::default(),
            colors: Palette::of(theme),
        }
    }

    /// What Windows says, for when there is no `look.json`. `theme` is the `--theme` argument.
    pub fn of_windows(theme: Option<&str>) -> Look {
        let theme = theme.and_then(Theme::named).unwrap_or_else(|| {
            let light = registry::dword(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme");
            if light == Some(1) { Theme::Light } else { Theme::Dark }
        });
        Look::of(theme, windows_accent())
    }

    /// Reads the file's text. A missing or odd field takes the theme's value; `None` when it is not a look we can read.
    pub fn parse(bytes: &[u8]) -> Option<Look> {
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
        let Value::Object(file) = serde_json::from_slice(bytes).ok()? else { return None };
        // A new field does not raise the version, a changed meaning does.
        if file.get("version").is_some_and(|v| v.as_u64() != Some(1)) {
            return None;
        }
        let text = |name: &str| file.get(name).and_then(Value::as_str).filter(|s| !s.trim().is_empty());
        let color = |name: &str| file.get("colors")?.get(name)?.as_str().and_then(Color::parse);

        let theme = text("theme").and_then(Theme::named).unwrap_or(Theme::Dark);
        let accent = text("accent").and_then(Color::parse).or_else(|| color("accent")).unwrap_or_else(windows_accent);
        let mut look = Look::of(theme, accent);
        if let Some(font) = text("font") {
            look.font = font.into();
        }
        if let Some(p) = file.get("text_percent").and_then(Value::as_f64) {
            look.text_percent = p.clamp(50.0, 200.0) as u32;
        }
        look.language = text("language").map(str::to_string);
        // Black is opaque whatever the material says.
        if theme != Theme::Black {
            look.material = text("material").map_or(Material::Solid, Material::named);
        }
        let glass = |name: &str, or: f32| file.get("glass").and_then(|g| g.get(name)).and_then(Value::as_f64).map_or(or, |v| v.clamp(0.0, 100.0) as f32);
        let d = Glass::default();
        look.glass = Glass {
            frost: glass("frost", d.frost),
            tint: glass("tint", d.tint),
            refraction: glass("refraction", d.refraction),
            saturation: glass("saturation", d.saturation),
            surface: glass("surface", d.surface),
        };
        let c = &mut look.colors;
        for (to, name) in [
            (&mut c.window, "window"),
            (&mut c.card, "card"),
            (&mut c.text, "text"),
            (&mut c.text_secondary, "text_secondary"),
            (&mut c.border, "border"),
            (&mut c.divider, "divider"),
            (&mut c.accent_text, "accent_text"),
            (&mut c.hover, "hover"),
            (&mut c.pressed, "pressed"),
            (&mut c.selection, "selection"),
            (&mut c.danger, "danger"),
        ] {
            *to = color(name).unwrap_or(*to);
        }
        Some(look)
    }
}

fn windows_accent() -> Color {
    // Kept as 0xAABBGGRR.
    registry::dword(r"Software\Microsoft\Windows\DWM", "AccentColor")
        .map_or(Color::rgba(0x4cc2ffff), |v| Color { r: v as u8, g: (v >> 8) as u8, b: (v >> 16) as u8, a: 255 })
}

/// Where `look.json` is: rustyfiles says so when it starts us; else two folders above the program's
/// (`<add-ons>\rustypop\<version>\rustypop.exe`).
pub fn path(from_env: Option<PathBuf>, exe: Option<&Path>) -> Option<PathBuf> {
    from_env.filter(|p| !p.as_os_str().is_empty()).or_else(|| Some(exe?.parent()?.parent()?.parent()?.join("look.json")))
}

/// What reading the file gave.
#[derive(Debug, PartialEq)]
pub enum Read {
    Look(Look),
    Missing,
    /// It is there but makes no sense: whoever has a look already keeps it.
    Invalid,
}

pub fn read(path: Option<&Path>) -> Read {
    match path.map(std::fs::read) {
        Some(Ok(bytes)) => Look::parse(&bytes).map_or(Read::Invalid, Read::Look),
        Some(Err(e)) if e.kind() != std::io::ErrorKind::NotFound => Read::Invalid,
        _ => Read::Missing,
    }
}

struct Directory(HANDLE);

impl Drop for Directory {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and is closed only here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Calls `changed` whenever the file may have changed, from a thread that sleeps in the kernel in between.
pub fn watch(file: &Path, changed: impl Fn() + Send + 'static) {
    let (Some(dir), Some(name)) = (file.parent().map(Path::to_path_buf), file.file_name().map(|n| n.to_string_lossy().to_lowercase())) else { return };
    let run = move || {
        // SAFETY: the path outlives the call. Everything is shared, so the folder can still be renamed or deleted.
        let handle = unsafe {
            CreateFileW(
                &HSTRING::from(dir.as_path()),
                FILE_LIST_DIRECTORY.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                None,
            )
        };
        let dir = match handle {
            Ok(h) => Directory(h),
            Err(e) => return log::info!("{name} is not watched: {e}"),
        };
        // u32: the records must be aligned to four bytes.
        let mut buffer = [0u32; 1024];
        loop {
            let mut len = 0u32;
            // SAFETY: the call is synchronous, so the buffer and `len` outlive it, and the size is the buffer's own.
            let r = unsafe {
                ReadDirectoryChangesW(
                    dir.0,
                    buffer.as_mut_ptr().cast(),
                    size_of_val(&buffer) as u32,
                    false,
                    FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE,
                    Some(&mut len),
                    None,
                    None,
                )
            };
            if let Err(e) = r {
                return log::warn!("{name} is not watched any more: {e}");
            }
            // Rounded up: a name with an odd number of letters ends in the middle of a word.
            let words = &buffer[..(len as usize).div_ceil(4).min(buffer.len())];
            // No records at all means that there were too many to tell.
            if words.is_empty() || names(words).iter().any(|n| n.to_lowercase() == name) {
                changed();
            }
        }
    };
    if let Err(e) = std::thread::Builder::new().name("watch".into()).stack_size(128 * 1024).spawn(run) {
        log::warn!("{} is not watched: {e}", file.display());
    }
}

/// The file names in a buffer of FILE_NOTIFY_INFORMATION records (next offset, action, name bytes, name).
fn names(words: &[u32]) -> Vec<String> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(&[next, _, bytes]) = words.get(at..at + 3) {
        let units = words[at + 3..].iter().flat_map(|w| [*w as u16, (*w >> 16) as u16]).take(bytes as usize / 2).collect::<Vec<_>>();
        out.push(String::from_utf16_lossy(&units));
        if next < 4 {
            break;
        }
        at += next as usize / 4;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    /// The example of docs/addons.md.
    const FULL: &str = r##"{ "version": 1, "theme": "dark", "theme_setting": "system", "language": "en", "accent": "#29F7FF",
        "font": "Segoe UI Variable Text", "text_percent": 112, "material": "glass",
        "glass": { "frost": 10, "tint": 20, "refraction": 30, "saturation": 40, "surface": 60 },
        "colors": { "window": "#20202066", "sidebar": "#00000000", "content": "#14141473", "card": "#2C2C2C", "text": "#FFFFFFF0",
        "text_secondary": "#FFFFFFB3", "text_tertiary": "#FFFFFF75", "border": "#FFFFFF14", "divider": "#FFFFFF12", "accent": "#29F7FF",
        "accent_text": "#000000E6", "hover": "#FFFFFF0F", "pressed": "#FFFFFF1A", "selection": "#FFFFFF16", "danger": "#FF99A4" } }"##;

    #[test]
    fn a_whole_file_is_read() {
        let l = Look::parse(FULL.as_bytes()).unwrap();
        assert_eq!((l.theme, l.material, l.text_percent), (Theme::Dark, Material::Glass, 112));
        assert_eq!((l.font.as_str(), l.language.as_deref()), ("Segoe UI Variable Text", Some("en")));
        assert_eq!(l.accent, Color { r: 0x29, g: 0xf7, b: 0xff, a: 255 });
        assert_eq!(l.glass, Glass { frost: 10.0, tint: 20.0, refraction: 30.0, saturation: 40.0, surface: 60.0 });
        assert_eq!(l.colors, Palette::of(Theme::Dark));
    }

    #[test]
    fn what_is_missing_or_odd_comes_from_the_theme() {
        let l = Look::parse(br##"{ "version": 1, "theme": "light", "accent": "#010203", "font": 7, "text_percent": "big", "colors": { "text": "#112233", "hover": 3 } }"##).unwrap();
        let light = Look::of(Theme::Light, Color::rgba(0x010203ff));
        assert_eq!(l.colors.text, Color::rgba(0x112233ff));
        assert_eq!(Look { colors: light.colors, ..l }, light);
    }

    #[test]
    fn new_fields_are_ignored() {
        let mut v: Value = serde_json::from_str(FULL).unwrap();
        v["later"] = serde_json::json!({ "x": [1, 2] });
        v["glass"]["glitter"] = 3.into();
        v["colors"]["plaid"] = "#123456".into();
        assert_eq!(Look::parse(v.to_string().as_bytes()), Look::parse(FULL.as_bytes()));
    }

    #[test]
    fn a_broken_file_or_another_layout_is_not_taken() {
        for bad in ["", "{", "[]", "7", r#"{ "version": 2, "theme": "dark" }"#] {
            assert_eq!(Look::parse(bad.as_bytes()), None, "{bad}");
        }
    }

    #[test]
    fn colours_with_and_without_alpha() {
        assert_eq!(Color::parse("#FF8000"), Some(Color { r: 255, g: 128, b: 0, a: 255 }));
        assert_eq!(Color::parse("#ff800040"), Some(Color { r: 255, g: 128, b: 0, a: 64 }));
        for bad in ["FF8000", "#FF800", "#+F8000", "#", "", "#GG0000", "#ñ1234"] {
            assert_eq!(Color::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn black_has_no_material_and_no_glass_is_the_default_one() {
        let of = |s: &str| Look::parse(s.as_bytes()).unwrap();
        assert_eq!(of(r#"{ "theme": "black", "material": "glass" }"#).material, Material::Solid);
        assert_eq!(of(r#"{ "material": "velvet" }"#).material, Material::Solid);
        assert_eq!(of(r#"{ "material": "glass", "glass": null }"#).glass, Glass::default());
        assert_eq!(of(r#"{ "material": "glass", "glass": { "frost": 900 } }"#).glass.frost, 100.0);
    }

    #[test]
    fn the_file_is_found_by_the_variable_or_above_the_program() {
        let exe = Path::new(r"C:\a\rustyfiles-addons\rustypop\0.1.0\rustypop.exe");
        assert_eq!(path(Some(r"D:\x\look.json".into()), Some(exe)), Some(r"D:\x\look.json".into()));
        assert_eq!(path(None, Some(exe)), Some(r"C:\a\rustyfiles-addons\look.json".into()));
        assert_eq!(path(Some("".into()), Some(exe)), path(None, Some(exe)));
        assert_eq!(path(None, None), None);
    }

    #[test]
    fn a_change_of_the_file_is_noticed_and_of_others_not() {
        let dir = std::env::temp_dir().join(format!("rustypop-look-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("look.json");
        assert_eq!(read(Some(&file)), Read::Missing);
        let (tx, rx) = mpsc::channel();
        watch(&file, move || {
            let _ = tx.send(());
        });
        std::thread::sleep(Duration::from_millis(300)); // the thread opens the folder
        std::fs::write(dir.join("other.json"), "{}").unwrap();
        assert!(rx.recv_timeout(Duration::from_millis(400)).is_err());
        // As rustyfiles does it: written beside, then moved into place.
        std::fs::write(dir.join("look.tmp"), FULL).unwrap();
        std::fs::rename(dir.join("look.tmp"), &file).unwrap();
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(matches!(read(Some(&file)), Read::Look(_)));
        std::fs::write(&file, "{").unwrap();
        assert_eq!(read(Some(&file)), Read::Invalid);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
