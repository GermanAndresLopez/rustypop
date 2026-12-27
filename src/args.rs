//! The command line. rustyfiles may pass arguments we do not know yet, so anything unknown is ignored.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// `--theme`: `system`, `light`, `dark` or `black`. Only used when there is no `look.json`.
    pub theme: Option<String>,
    /// `--lang`: `system` or a language code.
    pub lang: Option<String>,
    /// `--uninstall`: undo everything outside our own folder and exit.
    pub uninstall: bool,
    /// `--startup`: Windows started us at sign-in, so no window is opened.
    pub startup: bool,
    /// `--demo <model>`: show one card without a device.
    pub demo: Option<String>,
    /// `--render <model>`: draw one frame into `--out`, without a window.
    pub render: Option<String>,
    pub out: Option<String>,
    pub time: Option<String>,
    pub style: Option<String>,
    pub size: Option<String>,
    pub scale: Option<String>,
    /// The model's style and the sound, in place of those of the settings.
    pub model: Option<String>,
    pub sound: Option<String>,
    pub position: Option<String>,
    /// The card for a device that goes away.
    pub leaving: bool,
    /// With `--render settings`: which page.
    pub page: Option<String>,
    /// `--film <folder>`, in builds for development: the pictures of the README.
    pub film: Option<String>,
    /// `--place`: a card to drag to the place where cards shall appear.
    pub place: bool,
    /// `--card` and `--panel`: we are one of our own children (`child.rs`).
    pub card: bool,
    pub panel: bool,
    /// `--list-devices`: what is found and why it was taken for what it is.
    pub list_devices: bool,
}

pub fn parse(args: impl IntoIterator<Item = String>) -> Args {
    let mut out = Args::default();
    let mut it = args.into_iter().peekable();
    while let Some(arg) = it.next() {
        // A value never starts with "--": `--theme --settings` is a theme without a value.
        let mut value = || it.next_if(|v| !v.starts_with("--"));
        match arg.as_str() {
            "--theme" => out.theme = value(),
            "--lang" => out.lang = value(),
            "--demo" => out.demo = value(),
            "--render" => out.render = value(),
            "--film" => out.film = value(),
            "--out" => out.out = value(),
            "--time" => out.time = value(),
            "--style" => out.style = value(),
            "--size" => out.size = value(),
            "--scale" => out.scale = value(),
            "--model" => out.model = value(),
            "--sound" => out.sound = value(),
            "--position" => out.position = value(),
            "--page" => out.page = value(),
            "--leaving" => out.leaving = true,
            "--card" => out.card = true,
            "--panel" => out.panel = true,
            "--place" => out.place = true,
            "--list-devices" => out.list_devices = true,
            "--uninstall" => out.uninstall = true,
            "--startup" => out.startup = true,
            // `--settings` is what a plain start does too: both open the settings.
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(s: &str) -> Args {
        parse(s.split_whitespace().map(str::to_string))
    }

    #[test]
    fn what_rustyfiles_passes_is_read() {
        let a = of("--theme dark --lang es");
        assert_eq!((a.theme.as_deref(), a.lang.as_deref()), (Some("dark"), Some("es")));
        assert!(!a.uninstall && !a.startup);
        assert!(of("--uninstall").uninstall && of("--startup").startup);
    }

    #[test]
    fn unknown_arguments_are_ignored() {
        assert_eq!(of("--later 7 stray --settings /x -y"), Args::default());
        assert_eq!(of("--later --theme light").theme.as_deref(), Some("light"));
    }

    #[test]
    fn a_missing_value_does_not_swallow_the_next_argument() {
        let a = of("--theme --uninstall");
        assert_eq!((a.theme, a.uninstall), (None, true));
        assert_eq!(of("--lang").lang, None);
    }
}
