//! Everything that draws runs in a process of its own, which ends when nothing is shown any more: graphics drivers keep tens of megabytes
//! until their process ends, and one that crashes must not take the program with it. The program that waits beside the clock and its
//! children talk in lines of JSON, over the children's input and output. A child whose input ends has to go.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::AsRawHandle;
use std::process::{Child, ChildStdin, Command, ExitCode, Stdio};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{HANDLE, LPARAM, WPARAM};
use windows::Win32::System::Threading::{GetCurrentThreadId, WaitForSingleObject};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, DispatchMessageW, GetMessageW, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_NOREMOVE, PM_REMOVE, PeekMessageW, PostQuitMessage,
    PostThreadMessageW, QS_ALLINPUT, SW_SHOWNORMAL, TranslateMessage, WM_NULL, WM_QUIT,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::card::Content;
use crate::card::models::Kind;
use crate::card::window::{Ending, Showing, show};
use crate::config::{ModelStyle, Settings, Sound, Tone};
use crate::devices::{self, Seen};
use crate::lang::Lang;
use crate::look::Look;
use crate::{paths, settings, sound};

/// A card, with all that is needed to show it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Order {
    pub kind: Kind,
    pub model_style: ModelStyle,
    pub tone: Option<Tone>,
    pub content: Content,
    pub settings: Settings,
    pub look: Look,
    pub placing: bool,
    pub sound: Option<Sound>,
    /// The device goes away.
    pub leaving: bool,
    /// What a click opens.
    pub opens: Option<String>,
}

#[derive(Serialize, Deserialize)]
enum ToCard {
    Show(Box<Order>),
    /// More is known about what is on the screen.
    Say(Content),
}

#[derive(Serialize, Deserialize)]
enum ToPanel {
    Start { look: Box<Look>, lang: Lang, seen: Vec<Seen> },
    Front,
    FileChanged,
    Look(Box<Look>, Lang),
    Seen(Vec<Seen>),
}

fn wake(thread: u32, message: u32) {
    // SAFETY: posting to a thread that is gone fails and does nothing.
    let _ = unsafe { PostThreadMessageW(thread, message, WPARAM(0), LPARAM(0)) };
}

/// A child and the way to it. Letting go of it ends its input, and so the child.
struct Process {
    child: Child,
    to: ChildStdin,
}

impl Process {
    /// `heard` gets what the child says, on a thread of its own, and is let go when the child has ended.
    fn start<T: DeserializeOwned>(what: &str, heard: impl Fn(T) + Send + 'static) -> std::io::Result<Process> {
        let mut child = Command::new(std::env::current_exe()?).arg(what).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let (Some(to), Some(from)) = (child.stdin.take(), child.stdout.take()) else { return Err(std::io::ErrorKind::BrokenPipe.into()) };
        std::thread::Builder::new().name("child".into()).stack_size(128 * 1024).spawn(move || {
            for line in BufReader::new(from).lines().map_while(Result::ok) {
                match serde_json::from_str(&line) {
                    Ok(said) => heard(said),
                    Err(e) => log::warn!("a child says something strange: {e}"),
                }
            }
        })?;
        Ok(Process { child, to })
    }

    fn tell(&mut self, what: &impl Serialize) -> std::io::Result<()> {
        let mut line = serde_json::to_vec(what)?;
        line.push(b'\n');
        self.to.write_all(&line)
    }

    fn lives(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

/// Where cards are shown: a process that is there from the first card to the last one of a row.
#[derive(Default)]
pub struct Stage(Option<(Process, Receiver<Ending>)>);

/// Wakes the waiting thread also when the child ends without a word.
struct Waker(u32);

impl Drop for Waker {
    fn drop(&mut self) {
        wake(self.0, WM_NULL);
    }
}

impl Stage {
    /// Shows a card and waits for its end; messages are handled meanwhile. `update` gives something new to say, if there is.
    pub fn show(&mut self, order: &Order, update: &dyn Fn() -> Option<Content>) -> Result<Ending, String> {
        let shown = self.try_show(order, update);
        if shown.is_err() {
            self.0 = None;
        }
        shown
    }

    fn try_show(&mut self, order: &Order, update: &dyn Fn() -> Option<Content>) -> Result<Ending, String> {
        if self.0.is_none() {
            let (send, receive) = channel();
            // SAFETY: a plain question.
            let waker = Waker(unsafe { GetCurrentThreadId() });
            // They are let go in this order: whoever is woken finds that nobody sends any more.
            let ways = (send, waker);
            let process = Process::start("--card", move |ending| {
                let (send, waker) = &ways;
                let _ = send.send(ending);
                wake(waker.0, WM_NULL);
            });
            self.0 = Some((process.map_err(|e| format!("the card's process cannot be started: {e}"))?, receive));
        }
        let Some((process, endings)) = &mut self.0 else { return Err("there is no process for the card".into()) };
        process.tell(&ToCard::Show(Box::new(order.clone()))).map_err(|e| format!("the card's process does not listen: {e}"))?;
        let mut msg = MSG::default();
        loop {
            // SAFETY: `msg` outlives the calls.
            unsafe {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        // For the loop that called us.
                        PostQuitMessage(msg.wParam.0 as i32);
                        return Ok(Ending::Quit);
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            match endings.try_recv() {
                Ok(ending) => return Ok(ending),
                Err(TryRecvError::Disconnected) => return Err("the card's process ended".into()),
                Err(TryRecvError::Empty) => {}
            }
            if let Some(new) = update() {
                let _ = process.tell(&ToCard::Say(new));
            }
            // SAFETY: waits for a message; every change above comes with one. Also the end of the process is one, by `Waker`.
            unsafe { MsgWaitForMultipleObjectsEx(None, u32::MAX, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
        }
    }
}

/// The settings, while they are open.
pub struct Panel(Process);

impl Panel {
    pub fn open(look: &Look, lang: Lang, ask: impl Fn(settings::Ask) + Send + 'static) -> std::io::Result<Panel> {
        let mut p = Panel(Process::start("--panel", ask)?);
        p.let_in_front();
        p.0.tell(&ToPanel::Start { look: Box::new(look.clone()), lang, seen: devices::seen() })?;
        Ok(p)
    }

    pub fn is_open(&mut self) -> bool {
        self.0.lives()
    }

    fn let_in_front(&self) {
        // SAFETY: gives away a right that we may have from the user's click.
        let _ = unsafe { AllowSetForegroundWindow(self.0.child.id()) };
    }

    fn tell(&mut self, what: &ToPanel) {
        // One that has just been closed does not listen, and need not.
        let _ = self.0.tell(what);
    }

    pub fn bring_forward(&mut self) {
        self.let_in_front();
        self.tell(&ToPanel::Front);
    }

    pub fn file_changed(&mut self) {
        self.tell(&ToPanel::FileChanged);
    }

    pub fn look_changed(&mut self, look: &Look, lang: Lang) {
        self.tell(&ToPanel::Look(Box::new(look.clone()), lang));
    }

    pub fn devices_changed(&mut self) {
        self.tell(&ToPanel::Seen(devices::seen()));
    }

    /// Closes the window; what is not saved yet is saved.
    pub fn close(self) {
        let Process { mut child, to } = self.0;
        drop(to);
        // SAFETY: the handle lives as long as `child`.
        unsafe { WaitForSingleObject(HANDLE(child.as_raw_handle()), 3000) };
        // Only one that hangs is still there.
        let _ = child.kill();
    }
}

/// Reads what the program says, until it says no more.
fn listen<T: DeserializeOwned>(mut heard: impl FnMut(T)) {
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        match serde_json::from_str(&line) {
            Ok(said) => heard(said),
            Err(e) => log::error!("a child does not understand the program: {e}"),
        }
    }
}

fn say(what: &impl Serialize) {
    let Ok(line) = serde_json::to_string(what) else { return };
    let mut out = std::io::stdout().lock();
    // The program may be gone; then our input has ended too.
    let _ = writeln!(out, "{line}").and_then(|_| out.flush());
}

/// `--card`: shows the cards it is told to.
pub fn card() -> ExitCode {
    static TOLD: Mutex<VecDeque<ToCard>> = Mutex::new(VecDeque::new());
    let told = || TOLD.lock().unwrap_or_else(|e| e.into_inner());
    let mut msg = MSG::default();
    // SAFETY: asking for a message gives this thread its queue, which the other one posts to.
    let me = unsafe {
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        GetCurrentThreadId()
    };
    let listener = std::thread::Builder::new().name("listen".into()).spawn(move || {
        listen(|what| {
            told().push_back(what);
            wake(me, WM_NULL);
        });
        wake(me, WM_QUIT);
    });
    if let Err(e) = listener {
        log::error!("the card's process cannot listen: {e}");
        return ExitCode::FAILURE;
    }
    let mut playing = None;
    loop {
        // SAFETY: `msg` outlives the calls.
        unsafe {
            if GetMessageW(&mut msg, None, 0, 0).0 <= 0 {
                break;
            }
            DispatchMessageW(&msg);
        }
        while let Some(what) = { told().pop_front() } {
            // What was still to be said about a card that is gone is of no use.
            let ToCard::Show(order) = what else { continue };
            if let Some(s) = order.sound {
                playing = sound::play(s, order.kind, order.leaving, order.settings.volume).or(playing);
            }
            let ending = show_order(&order, &|| {
                let mut told = told();
                let at = told.iter().position(|t| matches!(t, ToCard::Say(_)))?;
                match told.remove(at) {
                    Some(ToCard::Say(c)) => Some(c),
                    _ => None,
                }
            });
            match ending {
                Ok(Ending::Clicked) => {
                    if let Some(what) = &order.opens {
                        open(what);
                    }
                    say(&Ending::Clicked);
                }
                Ok(ending) => say(&ending),
                Err(e) => {
                    log::error!("a card cannot be shown: {e}");
                    say(&Ending::Gone);
                }
            }
        }
    }
    if let Some(thread) = playing {
        let _ = thread.join();
    }
    ExitCode::SUCCESS
}

/// Shows a card in this very process.
pub fn show_order(o: &Order, update: &dyn Fn() -> Option<Content>) -> windows::core::Result<Ending> {
    show(&Showing { kind: o.kind, model_style: o.model_style, tone: o.tone, content: &o.content, update, settings: &o.settings, look: &o.look, placing: o.placing })
}

/// Shows a file in its folder.
pub fn show_file(path: &std::path::Path) {
    run(w!("explorer.exe"), &format!("/select,\"{}\"", path.display()));
}

/// Opens a text in Windows' own editor: a .log may belong to no program at all.
pub fn read_file(path: &std::path::Path) {
    run(w!("notepad.exe"), &format!("\"{}\"", path.display()));
}

fn run(program: PCWSTR, with: &str) {
    // SAFETY: the strings are terminated and outlive the call.
    let r = unsafe { ShellExecuteW(None, w!("open"), program, &HSTRING::from(with), PCWSTR::null(), SW_SHOWNORMAL) };
    if r.0 as usize <= 32 {
        log::warn!("the log could not be shown ({})", r.0 as usize);
    }
}

fn open(what: &str) {
    // SAFETY: the strings are terminated and outlive the call.
    let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(what), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    if r.0 as usize <= 32 {
        log::warn!("the click could not open anything ({})", r.0 as usize);
    }
}

/// `--panel`: the settings.
pub fn panel() -> ExitCode {
    let (send, receive) = channel();
    let listener = std::thread::Builder::new().name("listen".into()).spawn(move || {
        listen(|what| match what {
            ToPanel::Start { look, lang, seen } => {
                devices::set_seen(seen);
                let _ = send.send(settings::Start { file: paths::data_dir().map(|d| d.join("settings.json")), look: *look, lang });
            }
            ToPanel::Front => settings::to_front(),
            ToPanel::FileChanged => settings::file_changed(),
            ToPanel::Look(look, lang) => settings::look_changed(&look, lang),
            ToPanel::Seen(seen) => {
                devices::set_seen(seen);
                settings::devices_changed();
            }
        });
        settings::close();
    });
    // Without a program that starts us there is nothing to show.
    let (Ok(_), Ok(start)) = (listener, receive.recv()) else { return ExitCode::FAILURE };
    match settings::run(start, Box::new(|ask| say(&ask))) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            log::error!("the settings cannot be shown: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::Level;

    #[test]
    fn a_card_arrives_as_it_was_sent() {
        let mut settings = Settings::default();
        settings.kinds.insert("buds".into(), Default::default());
        let order = Order {
            kind: Kind::Buds,
            model_style: ModelStyle::Clay,
            tone: Some(Tone::Lilac),
            content: Content { title: "Los de \"Ñu\"\nотлично".into(), state: "Conectado".into(), level: Some(Level { text: "82 %".into(), filled: 0.82, low: false }) },
            settings,
            look: Look::of_windows(Some("dark")),
            placing: false,
            sound: Some(Sound::Auto),
            leaving: false,
            opens: Some("E:\\".into()),
        };
        let line = serde_json::to_string(&ToCard::Show(Box::new(order.clone()))).unwrap();
        assert!(!line.contains('\n'), "one line each");
        assert!(matches!(serde_json::from_str(&line).unwrap(), ToCard::Show(o) if *o == order));
        for ending in [Ending::Gone, Ending::Clicked, Ending::Placed([500, 900])] {
            assert_eq!(serde_json::from_str::<Ending>(&serde_json::to_string(&ending).unwrap()).unwrap(), ending);
        }
    }
}
