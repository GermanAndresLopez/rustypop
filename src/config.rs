//! The user's settings, in `settings.json` in the data folder.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io;
use std::path::Path;

/// The card's background.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardStyle {
    /// Follows rustyfiles.
    #[default]
    Auto,
    Glass,
    Light,
    Black,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardSize {
    Large,
    #[default]
    Compact,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameRate {
    /// 60 frames a second on mains, 30 on battery.
    Auto,
    #[serde(rename = "30")]
    Thirty,
    #[default]
    #[serde(rename = "60")]
    Sixty,
}

/// How the 3D model is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelStyle {
    #[default]
    Premium,
    Retro,
    Clay,
    Hologram,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Position {
    TopLeft,
    TopCenter,
    TopRight,
    BottomLeft,
    #[default]
    BottomCenter,
    BottomRight,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MonitorChoice {
    #[default]
    Primary,
    Cursor,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundPack {
    /// The one that goes with the model style.
    #[default]
    Auto,
    Glass,
    Wood,
    Retro,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub card_style: CardStyle,
    pub card_size: CardSize,
    pub model_style: ModelStyle,
    pub position: Position,
    pub monitor: MonitorChoice,
    /// How long a card stays; 0 is until it is closed.
    pub duration_seconds: u32,
    pub frame_rate: FrameRate,
    /// A short card also when a device goes away.
    pub card_on_disconnect: bool,
    /// Tell when a connected device's battery runs low, not only when it connects.
    pub low_battery_alert: bool,
    pub sound: bool,
    pub sound_pack: SoundPack,
    /// 0 to 100.
    pub volume: u32,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            card_style: CardStyle::default(),
            card_size: CardSize::default(),
            model_style: ModelStyle::default(),
            position: Position::default(),
            monitor: MonitorChoice::default(),
            duration_seconds: 5,
            frame_rate: FrameRate::default(),
            card_on_disconnect: false,
            low_battery_alert: true,
            sound: true,
            sound_pack: SoundPack::default(),
            volume: 60,
        }
    }
}

impl Settings {
    /// Reads settings field by field: one that is unknown or has a wrong value does not cost the user the others.
    /// `None`: this is not a settings file at all.
    pub fn parse(bytes: &[u8]) -> Option<Settings> {
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
        let Value::Object(file) = serde_json::from_slice(bytes).ok()? else { return None };
        let mut good = Settings::default();
        for (key, value) in file {
            let Ok(Value::Object(mut all)) = serde_json::to_value(&good) else { continue };
            if all.contains_key(&key) {
                all.insert(key, value);
                good = serde_json::from_value(Value::Object(all)).unwrap_or(good);
            }
        }
        good.duration_seconds = good.duration_seconds.min(60);
        good.volume = good.volume.min(100);
        Some(good)
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Written whole and then moved into place, so that a crash never leaves half a file.
        let temp = path.with_extension("json.tmp");
        std::fs::write(&temp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(&temp, path)
    }
}

pub struct Loaded {
    pub settings: Settings,
    /// There was no settings file yet.
    pub first_run: bool,
}

pub fn load(path: &Path) -> Loaded {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            let first_run = e.kind() == io::ErrorKind::NotFound;
            if !first_run {
                log::warn!("settings cannot be read: {e}");
            }
            return Loaded { settings: Settings::default(), first_run };
        }
    };
    let settings = Settings::parse(&bytes).unwrap_or_else(|| {
        log::warn!("settings are not valid; the file is kept as settings.bad.json");
        let _ = std::fs::rename(path, path.with_file_name("settings.bad.json"));
        Settings::default()
    });
    Loaded { settings, first_run: false }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("rustypop-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn one_bad_field_does_not_lose_the_others() {
        let s = Settings::parse(br#"{ "position": "top_left", "card_style": "plaid", "volume": "loud", "duration_seconds": 8, "later": [1] }"#).unwrap();
        assert_eq!(s, Settings { position: Position::TopLeft, duration_seconds: 8, ..Settings::default() });
    }

    #[test]
    fn values_are_kept_in_range() {
        let s = Settings::parse(br#"{ "volume": 900, "duration_seconds": 100000 }"#).unwrap();
        assert_eq!((s.volume, s.duration_seconds), (100, 60));
    }

    #[test]
    fn what_the_user_chose_out_of_the_box() {
        let s = Settings::default();
        assert!(s.sound && s.low_battery_alert && !s.card_on_disconnect);
        assert_eq!((s.card_size, s.frame_rate), (CardSize::Compact, FrameRate::Sixty));
        assert_eq!(Settings::parse(br#"{ "frame_rate": "30" }"#).unwrap().frame_rate, FrameRate::Thirty);
    }

    #[test]
    fn settings_survive_a_round_trip() {
        let path = folder("round").join("settings.json");
        assert!(load(&path).first_run);
        let s = Settings { model_style: ModelStyle::Clay, sound: false, ..Settings::default() };
        s.save(&path).unwrap();
        s.save(&path).unwrap(); // over an existing file
        let back = load(&path);
        assert!(!back.first_run);
        assert_eq!(back.settings, s);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_broken_file_is_set_aside() {
        let path = folder("broken").join("settings.json");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"{ nope").unwrap();
        let l = load(&path);
        assert!(!l.first_run && l.settings == Settings::default());
        assert!(!path.exists() && path.with_file_name("settings.bad.json").exists());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
