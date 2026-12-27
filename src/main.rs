//! RustyPop: animated 3D cards for devices that connect. An add-on for rustyfiles.
#![windows_subsystem = "windows"]

mod args;
mod autostart;
mod card;
mod cards;
mod config;
mod devices;
mod instance;
mod lang;
mod logging;
mod look;
mod paths;
mod registry;
mod sound;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::process::ExitCode;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, MSG, PostMessageW, PostQuitMessage, RegisterClassW, TranslateMessage,
    PBT_APMRESUMEAUTOMATIC, WM_APP, WM_CLOSE, WM_DESTROY, WM_POWERBROADCAST, WM_SETTINGCHANGE, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::w;

use card::models::Kind;
use card::painter::Card;
use card::window::{Ending, Showing};
use card::{Content, Layout, Level, Skin};
use lang::Lang;
use look::{Look, Read};

/// `look.json` may have changed.
const WM_LOOK_CHANGED: u32 = WM_APP + 2;
/// The detector has something to show.
const WM_DEVICES: u32 = WM_APP + 3;

/// What the main thread knows.
struct App {
    look: Look,
    look_path: Option<PathBuf>,
    /// The `--theme` argument, for when there is no `look.json`.
    theme: Option<String>,
    /// The `--lang` argument.
    lang: Option<String>,
    settings: Option<PathBuf>,
    detector: Option<devices::Detector>,
}

impl App {
    /// Reads the look again. A file that makes no sense changes nothing.
    fn refresh_look(&mut self) {
        let new = match look::read(self.look_path.as_deref()) {
            Read::Look(l) => l,
            Read::Missing => Look::of_windows(self.theme.as_deref()),
            Read::Invalid => return log::warn!("look.json is not valid; the look stays as it was"),
        };
        if new != self.look {
            log::info!("the look changed: {:?}, {:?}", new.theme, new.material);
            self.look = new;
        }
    }
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn main() -> ExitCode {
    let args = args::parse(std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()));
    let data = paths::data_dir();
    if let Some(dir) = &data {
        logging::start(dir);
    }
    if args.uninstall {
        return uninstall();
    }
    // SAFETY: called before the first window is made. It fails on a Windows without it, which then scales our windows itself.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    if args.demo.is_some() || args.render.is_some() || args.place || args.list_devices {
        return tools(&args);
    }
    let _lock = match instance::lock() {
        Ok(Some(lock)) => lock,
        Ok(None) => {
            if !args.startup && !instance::ask_for_settings() {
                log::warn!("the running instance does not answer");
            }
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            log::error!("the instance lock cannot be made: {e}");
            return ExitCode::FAILURE;
        }
    };
    log::info!("RustyPop {} starts (language: {})", env!("CARGO_PKG_VERSION"), args.lang.as_deref().unwrap_or("not given"));

    let settings = data.map(|d| d.join("settings.json"));
    if let Some(path) = &settings {
        let loaded = config::load(path);
        if loaded.first_run && let Err(e) = loaded.settings.save(path) {
            log::warn!("settings cannot be saved: {e}");
        }
    }

    let look_path = look::path(std::env::var_os("RUSTYFILES_LOOK").map(PathBuf::from), std::env::current_exe().ok().as_deref());
    let mut app = App { look: Look::of_windows(args.theme.as_deref()), look_path: look_path.clone(), theme: args.theme, lang: args.lang, settings, detector: None };
    app.refresh_look();
    APP.set(Some(app));

    match run(look_path) {
        Ok(()) => {
            log::info!("RustyPop ends");
            ExitCode::SUCCESS
        }
        Err(e) => {
            log::error!("RustyPop cannot run: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `--demo`, `--render` and `--place`: a card without a device. They run beside a RustyPop that is already there.
fn tools(args: &args::Args) -> ExitCode {
    // SAFETY: lets the messages below reach the console we were started from; without one there is nobody to read them.
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    match try_tools(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            log::error!("{e}");
            eprintln!("rustypop: {e}");
            ExitCode::FAILURE
        }
    }
}

fn try_tools(args: &args::Args) -> Result<(), String> {
    if args.list_devices {
        print!("{}", devices::list());
        return Ok(());
    }
    fn choice<T: serde::de::DeserializeOwned>(name: &str, value: &Option<String>, or: T) -> Result<T, String> {
        let Some(v) = value else { return Ok(or) };
        serde_json::from_value(v.as_str().into()).map_err(|_| format!("{name}: \"{v}\" is not known"))
    }
    let number = |name: &str, value: &Option<String>, or: f32, most: f32| match value {
        None => Ok(or),
        Some(v) => v.parse::<f32>().ok().filter(|n| (0.0..=most).contains(n)).ok_or_else(|| format!("{name}: \"{v}\" is not a number from 0 to {most}")),
    };
    let kind = match args.render.as_ref().or(args.demo.as_ref()) {
        Some(id) => Kind::named(id).ok_or_else(|| format!("\"{id}\" is not a model; there are: {}", Kind::ALL.iter().map(|k| k.id()).collect::<Vec<_>>().join(", ")))?,
        None => Kind::Generic,
    };

    let file = paths::data_dir().map(|d| d.join("settings.json"));
    let mut settings = file.as_deref().map_or_else(config::Settings::default, |f| config::load(f).settings);
    settings.card_style = choice("--style", &args.style, settings.card_style)?;
    settings.card_size = choice("--size", &args.size, settings.card_size)?;
    settings.position = choice("--position", &args.position, settings.position)?;
    let chosen = settings.chosen(kind.id(), None);
    let model_style = choice("--model", &args.model, chosen.model_style)?;
    let sound = choice("--sound", &args.sound, if args.leaving { chosen.sound_out } else { chosen.sound_in })?;
    let mut look = Look::of_windows(args.theme.as_deref());
    if args.theme.is_none()
        && let Read::Look(l) = look::read(std::env::var_os("RUSTYFILES_LOOK").map(PathBuf::from).as_deref())
    {
        look = l;
    }
    let texts = Lang::choose(args.lang.as_deref().or(look.language.as_deref()), None).texts();
    let content = if args.place { Content { title: texts.place_title.into(), state: texts.place_hint.into(), level: None } } else { example(kind, texts, args.leaving) };
    if args.render.is_none() {
        let playing = (settings.sound && !args.place).then(|| sound::play(sound, kind, args.leaving, settings.volume)).flatten();
        let showing = Showing { kind, model_style, content: &content, update: &|| None, settings: &settings, look: &look, placing: args.place };
        let ending = card::window::show(&showing).map_err(|e| format!("the card cannot be shown: {e}"))?;
        if let (Ending::Placed(at), Some(file)) = (ending, &file) {
            // Read again: they may have been changed while the card was on the screen.
            let mut now = config::load(file).settings;
            (now.position, now.own_position) = (config::Position::Custom, at);
            now.save(file).map_err(|e| format!("the place cannot be saved: {e}"))?;
        }
        if let Some(thread) = playing {
            let _ = thread.join();
        }
        return Ok(());
    }
    let out = args.out.as_ref().ok_or("--render needs --out <file.png>")?;
    let scale = number("--scale", &args.scale, 1.0, 4.0)?.max(0.5);
    let shown = Card {
        kind,
        model_style,
        content: &content,
        layout: Layout::new(settings.card_size, content.level.is_some(), look.text_percent as f32 / 100.0),
        skin: Skin::new(settings.card_style, &look),
        font: &look.font,
        scale,
    };
    let time = number("--time", &args.time, card::anim::FINAL, 60.0)?;
    card::picture::save(&shown, time, out.as_ref()).map_err(|e| format!("the picture cannot be made: {e}"))
}

/// What a demo card says: made-up values, only ever shown by `--demo` and `--render`.
fn example(kind: Kind, texts: &lang::Texts, leaving: bool) -> Content {
    let drive = matches!(kind, Kind::Usb | Kind::Ssd);
    let level = match kind {
        Kind::Usb => Some(Level { text: format!("40 GB {}", texts.free), filled: 0.38, low: false }),
        Kind::Ssd => Some(Level { text: format!("612 GB {}", texts.free), filled: 0.39, low: false }),
        Kind::Microphone | Kind::Webcam | Kind::Generic => None,
        Kind::Mouse => Some(Level { text: "14 %".into(), filled: 0.14, low: true }),
        _ => Some(Level { text: "82 %".into(), filled: 0.82, low: false }),
    };
    Content {
        title: texts.name(kind).into(),
        state: if leaving { texts.disconnected } else if drive { texts.ready } else { texts.connected }.into(),
        level: level.filter(|_| !leaving),
    }
}

/// Undoes what is outside our folder. Safe to run any number of times.
fn uninstall() -> ExitCode {
    if !instance::end_running() {
        // rustyfiles ends what is left in the folder itself.
        log::warn!("the running instance did not end in time");
    }
    if autostart::remove(autostart::NAME) {
        log::info!("uninstall: done");
        ExitCode::SUCCESS
    } else {
        log::error!("uninstall: the startup entry is still there");
        ExitCode::FAILURE
    }
}

/// Makes the hidden main window and handles messages until it is closed.
fn run(look_path: Option<PathBuf>) -> windows::core::Result<()> {
    // SAFETY: the class name is a constant, the window procedure has the right signature and lives as long as the program.
    let hwnd = unsafe {
        let module = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(main_proc), hInstance: module, lpszClassName: instance::CLASS, ..Default::default() });
        // A hidden top-level window and not a message-only one, which would not be told of changed system settings.
        CreateWindowExW(WS_EX_TOOLWINDOW, instance::CLASS, w!("RustyPop"), WS_POPUP, 0, 0, 0, 0, None, None, Some(module), None)?
    };
    if let Some(path) = look_path {
        let window = hwnd.0 as isize;
        look::watch(&path, move || {
            // SAFETY: posting to a window that is gone fails and does nothing.
            let _ = unsafe { PostMessageW(Some(HWND(window as *mut _)), WM_LOOK_CHANGED, WPARAM(0), LPARAM(0)) };
        });
    }
    let window = hwnd.0 as isize;
    let detector = devices::start(move |events| {
        cards::add(events);
        // SAFETY: posting to a window that is gone fails and does nothing.
        let _ = unsafe { PostMessageW(Some(HWND(window as *mut _)), WM_DEVICES, WPARAM(0), LPARAM(0)) };
    });
    match detector {
        Ok(d) => with_app(|a| a.detector = Some(d)),
        Err(e) => log::error!("devices cannot be watched: {e}"),
    }
    let mut msg = MSG::default();
    // SAFETY: `msg` outlives the calls. GetMessageW gives 0 at WM_QUIT and -1 on an error.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

fn with_app(f: impl FnOnce(&mut App)) {
    APP.with(|a| {
        // A message that arrives inside another one's handling finds it borrowed and is dropped.
        if let Ok(mut a) = a.try_borrow_mut()
            && let Some(app) = a.as_mut()
        {
            f(app);
        }
    });
}

/// A card has its own message loop, in which this can be called again: the first call then shows what is new.
fn show_cards() {
    thread_local! {
        static SHOWING: Cell<bool> = const { Cell::new(false) };
    }
    if SHOWING.replace(true) {
        return;
    }
    // The app is not held while a card is on the screen: the look may change meanwhile.
    let mut file = None;
    with_app(|a| file.clone_from(&a.settings));
    let look = || {
        let mut now = None;
        with_app(|a| now = Some((a.look.clone(), Lang::choose(a.look.language.as_deref(), a.lang.as_deref()).texts())));
        now.unwrap_or_else(|| (Look::of_windows(None), Lang::choose(None, None).texts()))
    };
    cards::show_waiting(file.as_deref(), &look);
    SHOWING.set(false);
}

extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        instance::WM_OPEN_SETTINGS => log::info!("asked to open the settings"),
        WM_LOOK_CHANGED | WM_SETTINGCHANGE => with_app(App::refresh_look),
        WM_DEVICES => show_cards(),
        WM_POWERBROADCAST => {
            if wp.0 as u32 == PBT_APMRESUMEAUTOMATIC {
                with_app(|a| a.detector.iter().for_each(devices::Detector::resumed));
            }
            return LRESULT(1);
        }
        // SAFETY: our own window, on its own thread.
        WM_CLOSE => drop(unsafe { DestroyWindow(hwnd) }),
        // SAFETY: ends this thread's message loop.
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        // SAFETY: the arguments are the ones we were called with.
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}
