//! RustyPop: animated 3D cards for devices that connect. An add-on for rustyfiles.
#![windows_subsystem = "windows"]

mod args;
mod autostart;
mod config;
mod instance;
mod logging;
mod look;
mod paths;
mod registry;

use std::cell::RefCell;
use std::path::PathBuf;
use std::process::ExitCode;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, MSG, PostMessageW, PostQuitMessage, RegisterClassW, TranslateMessage,
    WM_APP, WM_CLOSE, WM_DESTROY, WM_SETTINGCHANGE, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::w;

use look::{Look, Read};

/// `look.json` may have changed.
const WM_LOOK_CHANGED: u32 = WM_APP + 2;

/// What the main thread knows.
struct App {
    look: Look,
    look_path: Option<PathBuf>,
    /// The `--theme` argument, for when there is no `look.json`.
    theme: Option<String>,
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

    if let Some(path) = data.map(|d| d.join("settings.json")) {
        let loaded = config::load(&path);
        if loaded.first_run && let Err(e) = loaded.settings.save(&path) {
            log::warn!("settings cannot be saved: {e}");
        }
    }

    let look_path = look::path(std::env::var_os("RUSTYFILES_LOOK").map(PathBuf::from), std::env::current_exe().ok().as_deref());
    let mut app = App { look: Look::of_windows(args.theme.as_deref()), look_path: look_path.clone(), theme: args.theme };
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

extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        instance::WM_OPEN_SETTINGS => log::info!("asked to open the settings"),
        WM_LOOK_CHANGED | WM_SETTINGCHANGE => with_app(App::refresh_look),
        // SAFETY: our own window, on its own thread.
        WM_CLOSE => drop(unsafe { DestroyWindow(hwnd) }),
        // SAFETY: ends this thread's message loop.
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        // SAFETY: the arguments are the ones we were called with.
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}
