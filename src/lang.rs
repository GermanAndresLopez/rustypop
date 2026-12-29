//! What the user reads. The texts stand in the code in English; every file in `lang/` is one more language, which `build.rs` puts into the
//! program. A text that a language does not have is shown in English. How to add a language: `lang/README.md`.

use serde::{Deserialize, Serialize};
use windows::Win32::Globalization::GetUserDefaultLocaleName;

use crate::card::models::Kind;

/// A language with its texts, sorted by the English ones.
pub struct Language {
    /// `es`, `pt-BR`: the file's name.
    pub code: &'static str,
    /// Its name, in itself.
    pub name: &'static str,
    texts: &'static [(&'static str, &'static str)],
}

// `static LANGUAGES: &[Language]`, English first.
include!(concat!(env!("OUT_DIR"), "/languages.rs"));

/// One of the languages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "String", from = "String")]
pub struct Lang(usize);

impl From<Lang> for String {
    fn from(l: Lang) -> String {
        l.code().into()
    }
}

impl From<String> for Lang {
    fn from(code: String) -> Lang {
        Lang::named(&code).unwrap_or(Lang::ENGLISH)
    }
}

impl Lang {
    pub const ENGLISH: Lang = Lang(0);

    pub fn all() -> impl Iterator<Item = Lang> {
        (0..LANGUAGES.len()).map(Lang)
    }

    /// The language with exactly this code, or else one of the same language: `es-419` finds `es`, and `pt` finds `pt-BR`.
    pub fn named(code: &str) -> Option<Lang> {
        let code = code.replace('_', "-");
        let base = |c: &str| c.split('-').next().unwrap_or_default().to_ascii_lowercase();
        let find = |fits: &dyn Fn(&str) -> bool| Lang::all().find(|l| fits(l.code()));
        find(&|c| c.eq_ignore_ascii_case(&code)).or_else(|| find(&|c| c.eq_ignore_ascii_case(&base(&code)))).or_else(|| find(&|c| base(c) == base(&code)))
    }

    /// The first that says something: the user's choice, rustyfiles' look, the `--lang` argument, Windows. One we do not have is English.
    pub fn choose(user: Option<&str>, look: Option<&str>, argument: Option<&str>) -> Lang {
        // A choice whose language is not there any more counts for nothing.
        if let Some(l) = user.and_then(Lang::named) {
            return l;
        }
        let said = look.or(argument).filter(|c| !c.is_empty() && *c != "system");
        said.map_or_else(|| Lang::named(&windows_locale()), Lang::named).unwrap_or(Lang::ENGLISH)
    }

    pub fn code(self) -> &'static str {
        LANGUAGES.get(self.0).map_or("en", |l| l.code)
    }

    pub fn name(self) -> &'static str {
        LANGUAGES.get(self.0).map_or("English", |l| l.name)
    }

    /// The text in this language.
    pub fn t(self, english: &'static str) -> &'static str {
        let texts = LANGUAGES.get(self.0).map_or(&[][..], |l| l.texts);
        texts.binary_search_by(|(e, _)| (*e).cmp(english)).map_or(english, |i| texts[i].1)
    }

    pub fn kind(self, kind: Kind) -> &'static str {
        self.t(match kind {
            Kind::Buds => "Wireless earbuds",
            Kind::Headset => "Headset",
            Kind::Wired => "Wired headphones",
            Kind::Speaker => "Speaker",
            Kind::Microphone => "Microphone",
            Kind::Phone => "Phone",
            Kind::Tablet => "Tablet",
            Kind::Watch => "Watch",
            Kind::Keyboard => "Keyboard",
            Kind::Mouse => "Mouse",
            Kind::Gamepad => "Gamepad",
            Kind::Wheel => "Steering wheel",
            Kind::Pen => "Digital pen",
            Kind::Drawing => "Drawing tablet",
            Kind::Usb => "USB drive",
            Kind::Sd => "SD card",
            Kind::Ssd => "External disk",
            Kind::Webcam => "Webcam",
            Kind::Monitor => "Monitor",
            Kind::Printer => "Printer",
            Kind::Scanner => "Scanner",
            Kind::Generic => "Device",
        })
    }
}

fn windows_locale() -> String {
    let mut name = [0u16; 85];
    // SAFETY: the function is given the buffer with its length.
    let len = unsafe { GetUserDefaultLocaleName(&mut name) };
    String::from_utf16_lossy(&name[..(len.max(1) - 1) as usize])
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use super::*;

    fn named(code: &str) -> Lang {
        Lang::named(code).unwrap()
    }

    #[test]
    fn the_language_is_chosen_in_order() {
        assert_eq!(Lang::choose(Some("en"), Some("es"), Some("es")).code(), "en");
        assert_eq!(Lang::choose(None, Some("es"), Some("en")).code(), "es");
        assert_eq!(Lang::choose(Some("xx"), None, Some("es-419")).code(), "es");
        assert_eq!(Lang::choose(None, Some("xx"), None), Lang::ENGLISH);
        assert_eq!(Lang::choose(None, Some("est"), None), Lang::ENGLISH);
        assert_eq!(Lang::choose(None, None, Some("system")), Lang::choose(None, None, None));
        assert_eq!(serde_json::to_string(&named("es")).unwrap(), "\"es\"");
        assert_eq!(serde_json::from_str::<Lang>("\"es\"").unwrap(), named("es"));
    }

    #[test]
    fn a_text_that_is_not_translated_is_english() {
        assert_eq!(named("es").t("Connected"), "Conectado");
        assert_eq!(named("es").t("Nobody translated this"), "Nobody translated this");
        assert_eq!(Lang::ENGLISH.t("Connected"), "Connected");
    }

    /// The English texts in the code: whatever stands in a call of `t`, or among the kinds above.
    fn in_the_code() -> BTreeSet<String> {
        fn read(dir: &Path, found: &mut BTreeSet<String>) {
            for f in std::fs::read_dir(dir).unwrap() {
                let path = f.unwrap().path();
                if path.is_dir() {
                    read(&path, found);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let code = std::fs::read_to_string(&path).unwrap();
                    let code = code.split("#[cfg(test)]").next().unwrap();
                    for (at, _) in code.match_indices("t(") {
                        // `t(` as a word of its own, with a text in it.
                        let own = code[..at].chars().next_back().is_some_and(|c| !c.is_alphanumeric() && c != '_');
                        let Some(rest) = code[at + 2..].trim_start().strip_prefix('"') else { continue };
                        if own {
                            found.insert(rest[..rest.find('"').unwrap()].to_string());
                        }
                    }
                }
            }
        }
        let mut found = BTreeSet::new();
        read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut found);
        found.extend(Kind::ALL.iter().map(|k| Lang::ENGLISH.kind(*k).to_string()));
        found
    }

    #[test]
    fn every_language_fits_the_program() {
        let texts = in_the_code();
        assert!(texts.len() > 100, "the texts are found: {}", texts.len());
        for l in &LANGUAGES[1..] {
            let has: BTreeSet<String> = l.texts.iter().map(|t| t.0.to_string()).collect();
            let unknown: Vec<_> = has.difference(&texts).collect();
            assert!(unknown.is_empty(), "lang/{}.json translates texts that RustyPop does not have (the left side must stay as it is in es.json): {unknown:#?}", l.code);
            let missing: Vec<_> = texts.difference(&has).collect();
            // Spanish is what new languages are copied from, so it has to be whole. Others may be on their way.
            assert!(l.code != "es" || missing.is_empty(), "lang/es.json lacks: {missing:#?}");
            println!("{} ({}): {} of {} texts", l.name, l.code, has.len(), texts.len());
        }
    }
}
