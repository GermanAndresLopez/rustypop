//! What a device is, from what Windows tells about it. Nothing here asks Windows anything.

use crate::card::models::Kind;

/// What is known about one physical device.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// Bluetooth's class of device: major and minor.
    pub class: Option<(u32, u32)>,
    /// The appearance of a low energy device: category and subcategory.
    pub appearance: Option<(u32, u32)>,
    /// Windows' categories for it, such as `Audio.Headphone`.
    pub categories: Vec<String>,
    /// The setup classes of its nodes, such as `Mouse`, in the order of its interfaces.
    pub classes: Vec<String>,
    /// It has sound that comes out, and sound that goes in.
    pub plays: bool,
    pub records: bool,
    /// One of its parts is a game controller, or a pen.
    pub gamepad: bool,
    pub pen: bool,
    /// It is a screen, it prints, or it scans.
    pub monitor: bool,
    pub printer: bool,
    pub scanner: bool,
    /// A reader for memory cards; a memory card in one; something in the socket for headphones.
    pub reader: bool,
    pub card: bool,
    pub jack: bool,
    /// It offers what only phones and tablets with Android do.
    pub phone: bool,
    /// A disk that Windows does not call removable, or a fast one.
    pub fixed_disk: bool,
    pub name: Option<String>,
}

/// Why it was taken for what it is. Only for `--list-devices`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Why {
    User,
    BluetoothClass,
    Appearance,
    Category,
    Interfaces,
    Name,
    Unknown,
}

pub fn classify(f: &Facts, user: Option<Kind>) -> (Kind, Why) {
    let steps: [(Why, Option<Kind>); 6] = [
        (Why::User, user),
        (Why::BluetoothClass, f.class.and_then(|c| by_class(c, f))),
        (Why::Appearance, f.appearance.and_then(|a| by_appearance(a, f))),
        (Why::Category, f.categories.iter().find_map(|c| by_category(c, f))),
        (Why::Interfaces, by_interfaces(f)),
        (Why::Name, f.name.as_deref().and_then(by_name)),
    ];
    steps.into_iter().find_map(|(why, kind)| kind.map(|k| (k, why))).unwrap_or((Kind::Generic, Why::Unknown))
}

/// Something worn on the ears: the name tells earbuds from a headset.
fn ears(f: &Facts) -> Kind {
    match f.name.as_deref().and_then(by_name) {
        Some(Kind::Buds) => Kind::Buds,
        _ => Kind::Headset,
    }
}

fn by_class((major, minor): (u32, u32), f: &Facts) -> Option<Kind> {
    match major {
        1 if minor == 7 => Some(Kind::Tablet),
        2 => Some(Kind::Phone),
        4 => match minor {
            1 | 2 | 6 => Some(ears(f)),
            4 => Some(Kind::Microphone),
            5 | 7 | 10 => Some(Kind::Speaker),
            _ => None,
        },
        // The low four bits say more than the two for keyboards and mice.
        5 => match (minor & 15, minor >> 4) {
            (1 | 2, _) => Some(Kind::Gamepad),
            (5 | 7, _) => Some(Kind::Pen),
            (_, 1 | 3) => Some(Kind::Keyboard),
            (_, 2) => Some(Kind::Mouse),
            _ => None,
        },
        6 if minor & 32 != 0 => Some(Kind::Printer),
        6 if minor & 16 != 0 => Some(Kind::Scanner),
        6 if minor & 8 != 0 => Some(Kind::Webcam),
        6 if minor & 4 != 0 => Some(Kind::Monitor),
        7 if minor == 1 => Some(Kind::Watch),
        _ => None,
    }
}

fn by_appearance((category, sub): (u32, u32), f: &Facts) -> Option<Kind> {
    match (category, sub) {
        (1, _) => Some(Kind::Phone),
        (2, 7) => Some(Kind::Tablet),
        (3, _) => Some(Kind::Watch),
        (15, 1) => Some(Kind::Keyboard),
        (15, 2) => Some(Kind::Mouse),
        (15, 3 | 4) => Some(Kind::Gamepad),
        (15, 5 | 7) => Some(Kind::Pen),
        (33, _) => Some(Kind::Speaker),
        (34, 1) => Some(Kind::Microphone),
        (37, 1) => Some(Kind::Buds),
        (37, _) => Some(ears(f)),
        _ => None,
    }
}

fn by_category(category: &str, f: &Facts) -> Option<Kind> {
    Some(match category {
        "Audio.Headphone" | "Audio.Headset" | "Communication.Headset" | "Communication.Headset.Bluetooth" => ears(f),
        "Audio.Speaker" | "Audio.Speakerphone" | "Multimedia.Speaker" => Kind::Speaker,
        "Audio.Microphone" => Kind::Microphone,
        "Communication.Phone" | "Communication.Phone.Cell" | "Communication.Phone.Smartphone" => Kind::Phone,
        "Computer.Tablet" => Kind::Tablet,
        "Input.Keyboard" => Kind::Keyboard,
        "Input.Mouse" => Kind::Mouse,
        "Input.Gaming" | "Input.Gamepad" => Kind::Gamepad,
        "Input.Pen" => Kind::Pen,
        "Imaging.Webcam" | "Imaging.Camera" => Kind::Webcam,
        "Wearable.Watch" => Kind::Watch,
        "PrintFax.Printer" | "PrintFax.Printer.Laser" | "PrintFax.Printer.Inkjet" | "PrintFax.Printer.Photo" => Kind::Printer,
        "Display.Monitor" | "Display.Television" => Kind::Monitor,
        _ => return None,
    })
}

fn by_interfaces(f: &Facts) -> Option<Kind> {
    let has = |c: &str| f.classes.iter().any(|x| x.eq_ignore_ascii_case(c));
    let named = f.name.as_deref().and_then(by_name);
    if f.jack {
        return Some(Kind::Wired);
    }
    if f.card {
        return Some(Kind::Sd);
    }
    // They may bring a scanner, a card slot, speakers or a network of their own.
    if f.printer {
        return Some(Kind::Printer);
    }
    if f.monitor {
        return Some(Kind::Monitor);
    }
    if f.scanner {
        return Some(Kind::Scanner);
    }
    // The card in it is told of by itself.
    if f.reader {
        return Some(Kind::Generic);
    }
    if has("DiskDrive") {
        return Some(if f.fixed_disk { Kind::Ssd } else { Kind::Usb });
    }
    if f.gamepad || has("XnaComposite") || has("XboxComposite") {
        // For Windows a steering wheel is a game controller like any other.
        let wheel = named == Some(Kind::Wheel) || f.name.as_deref().is_some_and(|n| n.to_lowercase().contains("wheel"));
        return Some(if wheel { Kind::Wheel } else { Kind::Gamepad });
    }
    if !f.phone && (has("Camera") || has("Image")) {
        return Some(Kind::Webcam);
    }
    if f.phone || has("WPD") {
        return Some(if f.name.as_deref().and_then(by_name) == Some(Kind::Tablet) { Kind::Tablet } else { Kind::Phone });
    }
    match (f.plays, f.records) {
        (true, true) => return Some(ears(f)),
        (true, false) => return Some(match f.name.as_deref().and_then(by_name) {
            Some(k @ (Kind::Buds | Kind::Headset)) => k,
            _ => Kind::Speaker,
        }),
        (false, true) => return Some(Kind::Microphone),
        _ => {}
    }
    // What has a pen and hangs on a cable is a tablet to draw on. Some only say that they are a mouse and a keyboard.
    if f.pen || named == Some(Kind::Drawing) {
        return Some(Kind::Drawing);
    }
    // Many mice also are a small keyboard and the other way round: the first interface is what the thing is.
    f.classes.iter().find_map(|c| match c.as_str() {
        "Keyboard" => Some(Kind::Keyboard),
        "Mouse" => Some(Kind::Mouse),
        _ => None,
    })
}

/// The first word that is known decides, so what is more special stands first.
fn by_name(name: &str) -> Option<Kind> {
    const WORDS: &[(&str, Kind)] = &[
        ("earbud", Kind::Buds), ("airpods max", Kind::Headset), ("airpod", Kind::Buds), ("buds", Kind::Buds), ("earphone", Kind::Buds), ("freebuds", Kind::Buds), ("tws", Kind::Buds),
        ("in-ear", Kind::Buds), ("headphone", Kind::Headset), ("headset", Kind::Headset), ("auricular", Kind::Headset), ("diadema", Kind::Headset),
        ("barcode", Kind::Generic), ("scanner", Kind::Scanner), ("esc\u{e1}ner", Kind::Scanner), ("scanjet", Kind::Scanner), ("racing wheel", Kind::Wheel), ("steering", Kind::Wheel), ("driving force", Kind::Wheel), ("volante", Kind::Wheel),
        ("drawing tablet", Kind::Drawing), ("pen tablet", Kind::Drawing), ("graphics tablet", Kind::Drawing), ("wacom", Kind::Drawing), ("intuos", Kind::Drawing), ("huion", Kind::Drawing), ("xp-pen", Kind::Drawing), ("gaomon", Kind::Drawing),
        ("microphone", Kind::Microphone), ("micr\u{f3}fono", Kind::Microphone), ("speaker", Kind::Speaker), ("soundbar", Kind::Speaker), ("altavoz", Kind::Speaker), ("parlante", Kind::Speaker),
        ("keyboard", Kind::Keyboard), ("teclado", Kind::Keyboard), ("mouse", Kind::Mouse), ("rat\u{f3}n", Kind::Mouse), ("trackball", Kind::Mouse),
        ("controller", Kind::Gamepad), ("gamepad", Kind::Gamepad), ("joystick", Kind::Gamepad), ("webcam", Kind::Webcam), ("camera", Kind::Webcam), ("stylus", Kind::Pen),
        ("ipad", Kind::Tablet), ("tablet", Kind::Tablet), ("galaxy tab", Kind::Tablet), ("iphone", Kind::Phone), ("smartphone", Kind::Phone), ("phone", Kind::Phone), ("android", Kind::Phone),
        ("smartwatch", Kind::Watch), ("watch", Kind::Watch), ("ssd", Kind::Ssd), ("flash drive", Kind::Usb),
    ];
    let name = name.to_lowercase();
    WORDS.iter().find(|(w, _)| name.contains(w)).map(|(_, k)| *k)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> Facts {
        Facts { name: Some(name.into()), ..Facts::default() }
    }
    fn nodes(classes: &[&str]) -> Facts {
        Facts { classes: classes.iter().map(|c| c.to_string()).collect(), ..Facts::default() }
    }

    #[test]
    fn bluetooth_classes_of_real_devices() {
        let of = |cod: u32, name: &str| classify(&Facts { class: Some((cod >> 8 & 31, cod >> 2 & 63)), ..named(name) }, None);
        assert_eq!(of(1288, "Pad"), (Kind::Gamepad, Why::BluetoothClass));
        assert_eq!(of(7995916, "Someone's phone"), (Kind::Phone, Why::BluetoothClass));
        assert_eq!(of(0x240404, "Some Buds 2").0, Kind::Buds);
        assert_eq!(of(0x240418, "Studio 3").0, Kind::Headset);
        assert_eq!(of(0x240414, "Boom").0, Kind::Speaker);
        assert_eq!((of(0x2540, "").0, of(0x2580, "").0), (Kind::Keyboard, Kind::Mouse));
        assert_eq!(of(0x704, "").0, Kind::Watch);
    }

    #[test]
    fn low_energy_appearances() {
        let of = |a| classify(&Facts { appearance: Some(a), ..Facts::default() }, None).0;
        assert_eq!([(15, 2), (15, 4), (3, 1), (37, 1), (37, 3), (99, 0)].map(of), [Kind::Mouse, Kind::Gamepad, Kind::Watch, Kind::Buds, Kind::Headset, Kind::Generic]);
    }

    #[test]
    fn what_hangs_on_a_cable() {
        assert_eq!(classify(&nodes(&["DiskDrive", "WPD", "Volume"]), None), (Kind::Usb, Why::Interfaces));
        assert_eq!(classify(&Facts { fixed_disk: true, ..nodes(&["DiskDrive"]) }, None).0, Kind::Ssd);
        assert_eq!(classify(&nodes(&["WPD"]), None).0, Kind::Phone);
        assert_eq!(classify(&nodes(&["Mouse", "HIDClass", "Keyboard"]), None).0, Kind::Mouse);
        assert_eq!(classify(&nodes(&["Keyboard", "Mouse"]), None).0, Kind::Keyboard);
        assert_eq!(classify(&Facts { records: true, ..nodes(&["Camera", "MEDIA"]) }, None).0, Kind::Webcam);
        assert_eq!(classify(&Facts { records: true, ..nodes(&["MEDIA"]) }, None).0, Kind::Microphone);
        assert_eq!(classify(&Facts { plays: true, records: true, ..nodes(&["MEDIA"]) }, None).0, Kind::Headset);
        assert_eq!(classify(&Facts { gamepad: true, ..nodes(&["HIDClass"]) }, None).0, Kind::Gamepad);
    }

    #[test]
    fn what_has_a_model_of_its_own_since_0_1_1() {
        let of = |f: Facts| classify(&f, None).0;
        assert_eq!(of(Facts { gamepad: true, name: Some("G Racing Wheel".into()), ..nodes(&["HIDClass"]) }), Kind::Wheel);
        assert_eq!(of(Facts { gamepad: true, name: Some("Driving Force".into()), ..nodes(&["HIDClass"]) }), Kind::Wheel);
        assert_eq!(of(Facts { name: Some("Wheel Mouse".into()), ..nodes(&["Mouse"]) }), Kind::Mouse);
        assert_eq!(of(Facts { pen: true, ..nodes(&["Mouse", "HIDClass"]) }), Kind::Drawing);
        assert_eq!(of(Facts { name: Some("Pen Tablet M".into()), ..nodes(&["Mouse", "Keyboard"]) }), Kind::Drawing);
        assert_eq!(of(Facts { scanner: true, ..nodes(&["Image"]) }), Kind::Scanner);
        assert_eq!(of(Facts { scanner: true, printer: true, ..nodes(&["Image"]) }), Kind::Printer);
        assert_eq!(of(nodes(&["Image"])), Kind::Webcam);
        assert_eq!(of(Facts { reader: true, ..nodes(&["DiskDrive"]) }), Kind::Generic);
        assert_eq!((of(Facts { card: true, ..Facts::default() }), of(Facts { jack: true, ..Facts::default() })), (Kind::Sd, Kind::Wired));
        assert_eq!((of(named("Barcode Scanner")), of(named("Photo Scanner"))), (Kind::Generic, Kind::Scanner));
    }

    #[test]
    fn the_user_goes_first_and_doubt_is_generic() {
        assert_eq!(classify(&Facts { class: Some((2, 3)), ..Facts::default() }, Some(Kind::Pen)), (Kind::Pen, Why::User));
        assert_eq!(classify(&named("Gadget 4"), None), (Kind::Generic, Why::Unknown));
        assert_eq!(classify(&named("Wireless Controller"), None), (Kind::Gamepad, Why::Name));
        assert_eq!(classify(&nodes(&["Ports"]), None).0, Kind::Generic);
    }
}
