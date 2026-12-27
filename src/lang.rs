//! What the user reads, in English and Spanish. Any other language gets English.

use windows::Win32::Globalization::GetUserDefaultLocaleName;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Es,
}

impl Lang {
    fn named(code: &str) -> Lang {
        if code.split(['-', '_']).next().is_some_and(|l| l.eq_ignore_ascii_case("es")) { Lang::Es } else { Lang::En }
    }

    /// The first that says something: rustyfiles' look, the `--lang` argument, Windows.
    pub fn choose(look: Option<&str>, argument: Option<&str>) -> Lang {
        look.or(argument).filter(|c| !c.is_empty() && *c != "system").map_or_else(|| Lang::named(&windows_locale()), Lang::named)
    }

    pub fn texts(self) -> &'static Texts {
        match self {
            Lang::En => &EN,
            Lang::Es => &ES,
        }
    }
}

fn windows_locale() -> String {
    let mut name = [0u16; 85];
    // SAFETY: the function is given the buffer with its length.
    let len = unsafe { GetUserDefaultLocaleName(&mut name) };
    String::from_utf16_lossy(&name[..(len.max(1) - 1) as usize])
}

pub struct Texts {
    pub usb_drive: &'static str,
    pub ready: &'static str,
    /// Follows an amount: "40 GB free".
    pub free: &'static str,
}

const EN: Texts = Texts { usb_drive: "USB drive", ready: "Ready to use", free: "free" };
const ES: Texts = Texts { usb_drive: "Unidad USB", ready: "Lista para usar", free: "libres" };

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_is_chosen_in_order() {
        assert_eq!(Lang::choose(Some("es"), Some("en")), Lang::Es);
        assert_eq!(Lang::choose(None, Some("es-419")), Lang::Es);
        assert_eq!(Lang::choose(Some("tr"), None), Lang::En);
        assert_eq!(Lang::choose(Some("est"), None), Lang::En);
        assert_eq!(Lang::choose(None, Some("system")), Lang::choose(None, None));
    }
}
