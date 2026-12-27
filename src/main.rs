//! RustyPop: animated 3D cards for devices that connect. An add-on for rustyfiles.
#![windows_subsystem = "windows"]

mod args;
mod autostart;
mod card;
mod cards;
mod config;
mod devices;
mod icon;
mod instance;
mod lang;
mod logging;
mod look;
mod paths;
mod registry;
mod settings;
mod sound;
mod tray;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::Shell::NIN_SELECT;
use windows::Win32::UI::WindowsAndMessaging::{
    PM_REMOVE, PeekMessageW, RegisterWindowMessageW, WM_CONTEXTMENU,
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, MSG, PostMessageW, PostQuitMessage, RegisterClassW, TranslateMessage,
    PBT_APMRESUMEAUTOMATIC, WM_APP, WM_CLOSE, WM_DESTROY, WM_POWERBROADCAST, WM_SETTINGCHANGE, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::w;

use card::models::Kind;
use card::painter::Card;
use card::window::Showing;
use card::{Layout, Skin};
use lang::Lang;
use look::{Look, Read};

/// `look.json` may have changed.
const WM_LOOK_CHANGED: u32 = WM_APP + 2;
/// The detector has something to show.
const WM_DEVICES: u32 = WM_APP + 3;
/// The icon beside the clock was used.
const WM_TRAY: u32 = WM_APP + 4;
/// The icon was chosen with the keyboard; the crate leaves this one out.
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
/// The settings window asks for something.
const WM_ASKED: u32 = WM_APP + 5;

/// The message by which a new taskbar makes itself known.
static TASKBAR: AtomicU32 = AtomicU32::new(0);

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
    tray: Option<tray::Tray>,
    /// The settings' thread, while there is one.
    panel: Option<JoinHandle<()>>,
    /// What the tray's demo shows next.
    demo: usize,
    first_run: bool,
}

impl App {
    fn lang(&self) -> Lang {
        Lang::choose(self.look.language.as_deref(), self.lang.as_deref())
    }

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
            settings::look_changed(&self.look, self.lang());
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
    let mut first_run = false;
    if let Some(path) = &settings {
        let loaded = config::load(path);
        first_run = loaded.first_run;
        if loaded.first_run && let Err(e) = loaded.settings.save(path) {
            log::warn!("settings cannot be saved: {e}");
        }
    }

    let look_path = look::path(std::env::var_os("RUSTYFILES_LOOK").map(PathBuf::from), std::env::current_exe().ok().as_deref());
    let mut app = App { look: Look::of_windows(args.theme.as_deref()), look_path: look_path.clone(), theme: args.theme, lang: args.lang, settings, detector: None, tray: None, panel: None, demo: 0, first_run };
    app.refresh_look();
    APP.set(Some(app));

    match run(look_path, !args.startup) {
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
    if args.render.as_deref() == Some("settings") {
        let out = args.out.as_ref().ok_or("--render needs --out <file.png>")?;
        let (page, open) = args.page.as_deref().map_or(("card", false), |p| p.strip_suffix("+").map_or((p, false), |p| (p, true)));
        let page = settings::Page::named(page).ok_or("--page: card, place, sounds, kinds, devices or general, with a + for what is behind it")?;
        let mut look = Look::of_windows(args.theme.as_deref());
        if args.theme.is_none() && let Read::Look(l) = look::read(std::env::var_os("RUSTYFILES_LOOK").map(PathBuf::from).as_deref()) {
            look = l;
        }
        let lang = Lang::choose(args.lang.as_deref().or(look.language.as_deref()), None);
        let start = settings::Start { file: None, look, lang, welcome: args.leaving };
        let (scale, scroll) = (number("--scale", &args.scale, 1.0, 4.0)?.max(0.5), number("--time", &args.time, 0.0, 9000.0)?);
        return settings::picture(page, open, start, config::Settings::default(), scale, scroll, out.as_ref()).map_err(|e| format!("the picture cannot be made: {e}"));
    }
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
    if args.place {
        return cards::place(&file.ok_or("there is no data folder")?, &look, texts);
    }
    let content = cards::example(kind, texts, args.leaving);
    if args.render.is_none() {
        let playing = settings.sound.then(|| sound::play(sound, kind, args.leaving, settings.volume)).flatten();
        let showing = Showing { kind, model_style, tone: chosen.tone, content: &content, update: &|| None, settings: &settings, look: &look, placing: false };
        card::window::show(&showing).map_err(|e| format!("the card cannot be shown: {e}"))?;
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
        tone: chosen.tone,
        content: &content,
        layout: Layout::new(settings.card_size, content.level.is_some(), look.text_percent as f32 / 100.0),
        skin: Skin::new(settings.card_style, &look),
        font: &look.font,
        scale,
    };
    let time = number("--time", &args.time, card::anim::FINAL, 60.0)?;
    card::picture::save(&shown, time, out.as_ref()).map_err(|e| format!("the picture cannot be made: {e}"))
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
fn run(look_path: Option<PathBuf>, with_settings: bool) -> windows::core::Result<()> {
    // SAFETY: a constant name.
    TASKBAR.store(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }, Ordering::Relaxed);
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
        settings::devices_changed();
        if events.is_empty() {
            return;
        }
        cards::add(events);
        // SAFETY: posting to a window that is gone fails and does nothing.
        let _ = unsafe { PostMessageW(Some(HWND(window as *mut _)), WM_DEVICES, WPARAM(0), LPARAM(0)) };
    });
    match detector {
        Ok(d) => with_app(|a| a.detector = Some(d)),
        Err(e) => log::error!("devices cannot be watched: {e}"),
    }
    match tray::Tray::new(hwnd, WM_TRAY) {
        Ok(t) => with_app(|a| a.tray = Some(t)),
        Err(e) => log::error!("there is no icon beside the clock: {e}"),
    }
    if with_settings {
        open_settings(hwnd);
    }
    let mut msg = MSG::default();
    // SAFETY: `msg` outlives the calls. GetMessageW gives 0 at WM_QUIT and -1 on an error.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    // The settings save what is not saved yet.
    settings::close();
    let mut panel = None;
    with_app(|a| (panel, a.tray) = (a.panel.take(), None));
    if let Some(p) = panel {
        // Our windows go on answering meanwhile: the other thread's may be waiting for them. No longer than that, whatever happens.
        for _ in 0..150 {
            if p.is_finished() {
                break;
            }
            // SAFETY: `msg` outlives the calls.
            unsafe {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(Duration::from_millis(20));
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

fn open_settings(hwnd: HWND) {
    if settings::to_front() {
        return;
    }
    let window = hwnd.0 as isize;
    with_app(|a| {
        if a.panel.as_ref().is_some_and(|p| !p.is_finished()) {
            // It is just opening or closing.
            return;
        }
        let start = settings::Start { file: a.settings.clone(), look: a.look.clone(), lang: a.lang(), welcome: std::mem::take(&mut a.first_run) };
        let ask = move |what| {
            ASKED.lock().unwrap_or_else(|e| e.into_inner()).push(what);
            // SAFETY: posting to a window that is gone fails and does nothing.
            let _ = unsafe { PostMessageW(Some(HWND(window as *mut _)), WM_ASKED, WPARAM(0), LPARAM(0)) };
        };
        match settings::open(start, ask) {
            Ok(p) => a.panel = Some(p),
            Err(e) => log::error!("the settings cannot be opened: {e}"),
        }
    });
}

/// What the settings' thread asks the main one for.
static ASKED: Mutex<Vec<settings::Ask>> = Mutex::new(vec![]);

/// The tray's demo shows another device each time.
fn next_demo() {
    with_app(|a| {
        const ORDER: [Kind; 6] = [Kind::Buds, Kind::Gamepad, Kind::Usb, Kind::Phone, Kind::Keyboard, Kind::Watch];
        ASKED.lock().unwrap_or_else(|e| e.into_inner()).push(settings::Ask::Demo(ORDER[a.demo % ORDER.len()], None));
        a.demo += 1;
    });
}

/// Shows what was asked for and what waits. A card has its own message loop, in which this can be called again: the first call then shows
/// what is new.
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
        with_app(|a| now = Some((a.look.clone(), a.lang().texts())));
        now.unwrap_or_else(|| (Look::of_windows(None), Lang::choose(None, None).texts()))
    };
    // Of several demos asked for while a card was on the screen only the last is still wanted.
    while let Some(ask) = ASKED.lock().unwrap_or_else(|e| e.into_inner()).drain(..).next_back() {
        let (look, texts) = look();
        match ask {
            settings::Ask::Demo(kind, key) => cards::show_demo(kind, key.as_deref(), file.as_deref(), &look, texts),
            settings::Ask::Place => {
                if let Some(Err(e)) = file.as_deref().map(|f| cards::place(f, &look, texts)) {
                    log::error!("{e}");
                }
                settings::file_changed();
            }
        }
    }
    cards::show_waiting(file.as_deref(), &look);
    SHOWING.set(false);
}

fn on_tray(hwnd: HWND, event: u32) {
    let command = match event {
        // A click, or Enter on the icon.
        NIN_SELECT | NIN_KEYSELECT => Some(tray::Command::Settings),
        WM_CONTEXTMENU => {
            let mut lang = Lang::En;
            with_app(|a| lang = a.lang());
            tray::menu(hwnd, lang)
        }
        _ => None,
    };
    match command {
        Some(tray::Command::Demo) => {
            next_demo();
            show_cards();
        }
        Some(tray::Command::PauseHour) => cards::pause(Some(Some(Duration::from_secs(3600)))),
        Some(tray::Command::Pause) => cards::pause(Some(None)),
        Some(tray::Command::Resume) => cards::pause(None),
        Some(tray::Command::Settings) => open_settings(hwnd),
        // SAFETY: our own window, on its own thread.
        Some(tray::Command::Quit) => drop(unsafe { DestroyWindow(hwnd) }),
        None => {}
    }
}

extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        // The taskbar was started again and has forgotten the icon.
        _ if msg != 0 && msg == TASKBAR.load(Ordering::Relaxed) => with_app(|a| a.tray.iter().for_each(tray::Tray::add)),
        instance::WM_OPEN_SETTINGS => {
            log::info!("asked to open the settings");
            open_settings(hwnd);
        }
        WM_TRAY => on_tray(hwnd, lp.0 as u32 & 0xffff),
        WM_ASKED => show_cards(),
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
