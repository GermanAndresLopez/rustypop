//! What the user reads, in English and Spanish. Any other language gets English.

use crate::card::models::Kind;
use windows::Win32::Globalization::GetUserDefaultLocaleName;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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
    pub connected: &'static str,
    pub disconnected: &'static str,
    /// A drive that can be used.
    pub ready: &'static str,
    /// Follows an amount: "40 GB free".
    pub free: &'static str,
    pub low_battery: &'static str,
    /// Follows a number: "4 devices connected".
    pub devices: &'static str,
    pub place_title: &'static str,
    pub place_hint: &'static str,
    /// In the order of `Kind::ALL`.
    names: [&'static str; 15],
}

impl Texts {
    pub fn name(&self, kind: Kind) -> &'static str {
        Kind::ALL.iter().position(|k| *k == kind).map_or("", |i| self.names[i])
    }
}

const EN: Texts = Texts {
    connected: "Connected",
    disconnected: "Disconnected",
    ready: "Ready to use",
    free: "free",
    low_battery: "Low battery",
    devices: "devices connected",
    place_title: "Drag me anywhere",
    place_hint: "Cards will appear here",
    names: [
        "Wireless earbuds", "Headset", "Speaker", "Microphone", "Phone", "Tablet", "Watch", "Keyboard", "Mouse", "Gamepad", "Digital pen", "USB drive", "External disk",
        "Webcam", "Device",
    ],
};
const ES: Texts = Texts {
    connected: "Conectado",
    disconnected: "Desconectado",
    ready: "Lista para usar",
    free: "libres",
    low_battery: "Batería baja",
    devices: "dispositivos conectados",
    place_title: "Arrástrame",
    place_hint: "Las tarjetas saldrán aquí",
    names: [
        "Audífonos", "Diadema", "Parlante", "Micrófono", "Celular", "Tableta", "Reloj", "Teclado", "Ratón", "Mando", "Lápiz digital", "Unidad USB", "Disco externo", "Cámara web",
        "Dispositivo",
    ],
};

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
