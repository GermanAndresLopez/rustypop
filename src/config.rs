//! The user's settings, in `settings.json` in the data folder.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

/// The card's background.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardStyle {
    /// Follows rustyfiles.
    Auto,
    #[default]
    Glass,
    Light,
    Dark,
    Black,
    /// Only the device and its text.
    None,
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
    BottomCenter,
    #[default]
    BottomRight,
    /// Where the user dragged it.
    Custom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MonitorChoice {
    #[default]
    Primary,
    Cursor,
}

/// Which comings and goings are told.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Notify {
    /// Leaves out mice that only slept, and leaving unless it is wanted.
    #[default]
    Smart,
    /// Every one, one after the other.
    Always,
    /// What Windows says at the moment it says it: nothing is waited for, and the newest card takes the place of the one before.
    Windows,
}

/// The gallery of sounds. Each one has a version for arriving and one for leaving.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sound {
    /// The one that goes with the device: a chime for what is worn on the ears, clay for the rest.
    #[default]
    Auto,
    Clay,
    Chime,
    Glass,
    Marimba,
    Harp,
    Drops,
    Soft,
    Retro,
    Hologram,
    None,
}

/// A device's colours, in place of those its kind has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    Graphite,
    Silver,
    Blue,
    Coral,
    Green,
    Lilac,
    Sand,
}

impl Tone {
    pub const ALL: [Tone; 7] = [Tone::Graphite, Tone::Silver, Tone::Blue, Tone::Coral, Tone::Green, Tone::Lilac, Tone::Sand];
}

/// What the user chose for one kind of device or for one device. What is not here is as for all.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    /// Only for one device: the name RustyPop shows for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Only for one device: which model stands for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Whether it gets cards at all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone: Option<Tone>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_style: Option<ModelStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound_in: Option<Sound>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound_out: Option<Sound>,
    /// Only for one device: the settings leave it out of their list while it is not connected.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// Only for one device: what it called itself and what it was taken for, to know it in the list while it is not connected.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seen_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seen_kind: Option<String>,
}

impl Choice {
    /// Nothing was chosen.
    pub fn is_empty(&self) -> bool {
        *self == Choice { seen_name: self.seen_name.clone(), seen_kind: self.seen_kind.clone(), ..Choice::default() }
    }
}

/// The version whose news the settings tell once after an update (`pages::news`).
pub const NEWS: &str = "0.1.1";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// The code of the language the user chose. `None`: that of rustyfiles or Windows.
    pub language: Option<String>,
    /// The introduction was seen.
    pub welcomed: bool,
    /// The version whose news were seen. A file without it is older than the news.
    pub news: String,
    /// The icon beside the clock.
    pub tray_icon: bool,
    pub card_style: CardStyle,
    pub card_size: CardSize,
    /// Percent: makes the card smaller or larger.
    pub card_scale: u32,
    pub model_style: ModelStyle,
    pub position: Position,
    /// The place the user dragged the card to: thousandths of the free room from the left and from the top.
    pub own_position: [u32; 2],
    pub monitor: MonitorChoice,
    /// How long a card stays; 0 is until it is closed.
    pub duration_seconds: u32,
    pub frame_rate: FrameRate,
    /// A short card also when a device goes away.
    pub card_on_disconnect: bool,
    /// Tell when a connected device's battery runs low, not only when it connects.
    pub low_battery_alert: bool,
    pub notify: Notify,
    /// With `Notify::Smart` mice, keyboards and pens that sleep get a card only when they were away for longer than this.
    pub nap_minutes: u32,
    pub sound: bool,
    pub sound_in: Sound,
    pub sound_out: Sound,
    /// 0 to 100.
    pub volume: u32,
    /// By the kind's id.
    pub kinds: BTreeMap<String, Choice>,
    /// By a fingerprint of the device, never its address.
    pub devices: BTreeMap<String, Choice>,
}

/// The settings that count for one device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chosen {
    pub show: bool,
    pub tone: Option<Tone>,
    pub model_style: ModelStyle,
    pub sound_in: Sound,
    pub sound_out: Sound,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            card_style: CardStyle::default(),
            card_size: CardSize::default(),
            card_scale: 100,
            language: None,
            welcomed: false,
            news: NEWS.into(),
            tray_icon: true,
            model_style: ModelStyle::default(),
            position: Position::default(),
            own_position: [500, 900],
            monitor: MonitorChoice::default(),
            duration_seconds: 5,
            frame_rate: FrameRate::default(),
            card_on_disconnect: false,
            low_battery_alert: true,
            notify: Notify::default(),
            nap_minutes: 30,
            sound: true,
            sound_in: Sound::default(),
            sound_out: Sound::default(),
            volume: 60,
            kinds: BTreeMap::new(),
            devices: BTreeMap::new(),
        }
    }
}

impl Settings {
    /// Reads settings field by field: one that is unknown or has a wrong value does not cost the user the others.
    /// `None`: this is not a settings file at all.
    pub fn parse(bytes: &[u8]) -> Option<Settings> {
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
        let Value::Object(file) = serde_json::from_slice(bytes).ok()? else { return None };
        let mut good = Settings { news: String::new(), ..Settings::default() };
        for (key, value) in file {
            // One bad entry does not cost the others here either.
            let value = match value {
                Value::Object(mut entries) if key == "kinds" || key == "devices" => {
                    entries.retain(|_, v| serde_json::from_value::<Choice>(v.clone()).is_ok());
                    Value::Object(entries)
                }
                v => v,
            };
            let Ok(Value::Object(mut all)) = serde_json::to_value(&good) else { continue };
            if all.contains_key(&key) {
                all.insert(key, value);
                good = serde_json::from_value(Value::Object(all)).unwrap_or(good);
            }
        }
        good.duration_seconds = good.duration_seconds.min(60);
        good.volume = good.volume.min(100);
        good.nap_minutes = good.nap_minutes.clamp(1, 24 * 60);
        good.card_scale = good.card_scale.clamp(70, 160);
        good.own_position = good.own_position.map(|v| v.min(1000));
        Some(good)
    }

    /// Whether RustyPop was updated and has not said yet what is new. Who is here for the first time gets the introduction instead.
    pub fn has_news(&self) -> bool {
        self.welcomed && self.news != NEWS
    }

    /// Whether a device that leaves gets a card.
    pub fn tells_leaving(&self) -> bool {
        self.card_on_disconnect || self.notify != Notify::Smart
    }

    /// What counts for a device: its own choices, then those for its kind, then those for all.
    pub fn chosen(&self, kind: &str, device: Option<&str>) -> Chosen {
        let (own, kinds) = (device.and_then(|d| self.devices.get(d)), self.kinds.get(kind));
        fn first<T: Copy>(own: Option<&Choice>, kind: Option<&Choice>, of: fn(&Choice) -> Option<T>, all: T) -> T {
            own.and_then(of).or_else(|| kind.and_then(of)).unwrap_or(all)
        }
        Chosen {
            show: first(own, kinds, |c| c.show, true),
            tone: own.and_then(|c| c.tone).or_else(|| kinds.and_then(|c| c.tone)),
            model_style: first(own, kinds, |c| c.model_style, self.model_style),
            sound_in: first(own, kinds, |c| c.sound_in, self.sound_in),
            sound_out: first(own, kinds, |c| c.sound_out, self.sound_out),
        }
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
        assert_eq!(s, Settings { position: Position::TopLeft, duration_seconds: 8, news: String::new(), ..Settings::default() });
    }

    #[test]
    fn values_are_kept_in_range() {
        let s = Settings::parse(br#"{ "volume": 900, "duration_seconds": 100000, "card_scale": 5, "own_position": [4000, 20] }"#).unwrap();
        assert_eq!((s.volume, s.duration_seconds, s.card_scale, s.own_position), (100, 60, 70, [1000, 20]));
    }

    #[test]
    fn news_are_told_once_after_an_update() {
        assert_eq!(NEWS, env!("CARGO_PKG_VERSION"), "a new version needs its own news in pages::news");
        let of = |file: &str| Settings::parse(file.as_bytes()).unwrap();
        // 0.1.0 did not write down whose news were seen.
        assert!(of(r#"{ "welcomed": true }"#).has_news() && of(r#"{ "welcomed": true, "news": "0.1.0" }"#).has_news());
        assert!(!of(r#"{ "welcomed": false }"#).has_news());
        assert!(!Settings { welcomed: true, ..Settings::default() }.has_news());
    }

    #[test]
    fn what_the_user_chose_out_of_the_box() {
        let s = Settings::default();
        assert!(s.sound && s.low_battery_alert && !s.card_on_disconnect);
        assert_eq!((s.card_size, s.frame_rate), (CardSize::Compact, FrameRate::Sixty));
        assert_eq!(Settings::parse(br#"{ "frame_rate": "30" }"#).unwrap().frame_rate, FrameRate::Thirty);
    }

    #[test]
    fn a_device_goes_before_its_kind_and_its_kind_before_all() {
        let s = Settings::parse(
            br#"{ "sound_in": "glass", "kinds": { "gamepad": { "sound_in": "retro", "model_style": "retro" }, "mouse": { "sound_in": 7 } },
                "devices": { "ab12": { "name": "Mine", "sound_in": "harp" } } }"#,
        )
        .unwrap();
        assert_eq!((s.kinds.len(), s.devices["ab12"].name.as_deref()), (1, Some("Mine")));
        assert_eq!(s.chosen("mouse", None).sound_in, Sound::Glass);
        assert_eq!(s.chosen("gamepad", None).sound_in, Sound::Retro);
        let own = s.chosen("gamepad", Some("ab12"));
        assert!(own.show && own.tone.is_none());
        let off = Settings::parse(br#"{ "kinds": { "mouse": { "show": false, "tone": "coral" } }, "devices": { "m": { "show": true } } }"#).unwrap();
        assert_eq!([off.chosen("mouse", None).show, off.chosen("mouse", Some("m")).show], [false, true]);
        assert_eq!(off.chosen("mouse", Some("m")).tone, Some(Tone::Coral));
        assert_eq!((own.sound_in, own.model_style, own.sound_out), (Sound::Harp, ModelStyle::Retro, Sound::Auto));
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
