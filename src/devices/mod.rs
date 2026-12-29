//! Which devices are connected. One thread that sleeps until Windows says that something changed, waits a moment for the rest of it, and
//! then looks at everything once. While nothing happens it has no timer, except for the batteries of devices that report one.

mod bluetooth;
mod classify;
mod gamepad;
mod pnp;
mod tracker;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};

use crate::card::models::Kind;
use crate::config::Notify;
use bluetooth::Report;
use classify::{Facts, Why, classify};
pub use pnp::Volume;
pub use tracker::{Event, LOW};

/// The parts of one device appear one after the other: this long without a new one, but no longer than the second in all.
const SETTLE: Duration = Duration::from_millis(700);
const AT_MOST: Duration = Duration::from_millis(2500);
/// The same for what is plugged in when the user wants to be told as Windows says it: without it a keyboard would still be an unknown thing.
const SOON: Duration = Duration::from_millis(250);
const SOON_AT_MOST: Duration = Duration::from_secs(1);
/// So long a thing that is not known yet may take to show its parts, before it is told of as it is.
const BARE: Duration = Duration::from_secs(2);
/// When a device that has just arrived is asked again for a battery it did not have yet.
const ASK_AGAIN: [Duration; 3] = [Duration::from_millis(1500), Duration::from_secs(4), Duration::from_secs(9)];
/// How often batteries are looked at while a device that reports one is connected.
const BATTERIES: Duration = Duration::from_secs(10 * 60);
/// After waking up everything reconnects.
const WAKING: Duration = Duration::from_secs(12);
/// The log says the same thing about what was not told only once in this time: some devices blink all day.
const SAID: Duration = Duration::from_secs(10 * 60);
const ASLEEP: Duration = Duration::from_secs(365 * 24 * 60 * 60);
/// The same at the start: when the user logs in, the last devices may still be on their way.
const STARTING: Duration = Duration::from_secs(5);

/// A connected device.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Device {
    /// A fingerprint: the same device always has the same, and it tells nothing about it.
    pub key: String,
    /// Its own name, when it has one that says something.
    pub name: Option<String>,
    pub kind: Kind,
    pub why: Why,
    pub bluetooth: bool,
    /// Percent. `None`: it does not report it.
    pub battery: Option<u8>,
    pub volume: Option<Volume>,
}

impl Default for Device {
    fn default() -> Device {
        Device { key: String::new(), name: None, kind: Kind::Generic, why: Why::Unknown, bluetooth: false, battery: None, volume: None }
    }
}

/// A device the settings can show: connected or only paired.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Seen {
    pub connected: bool,
    pub device: Device,
}

/// How many minutes a mouse or keyboard may sleep without being told of when it is back; 0: all that comes and goes is told.
static NAP: AtomicU32 = AtomicU32::new(30);

/// Told as Windows says it, at once.
static AS_WINDOWS: AtomicBool = AtomicBool::new(false);

pub fn set_notify(notify: Notify, nap_minutes: u32) {
    NAP.store(if notify == Notify::Smart { nap_minutes } else { 0 }, Ordering::Relaxed);
    AS_WINDOWS.store(notify == Notify::Windows, Ordering::Relaxed);
}

/// What the detector saw last.
static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());

/// In the settings' process, which has no detector.
pub fn set_seen(seen: Vec<Seen>) {
    *SEEN.lock().unwrap_or_else(|e| e.into_inner()) = seen;
}

pub fn seen() -> Vec<Seen> {
    SEEN.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub enum Message {
    Bluetooth(Report),
    Unpaired(String),
    Plugged,
    Suspending,
    Resumed,
}

/// FNV-1a. The address or container cannot be read from it at a glance, and settings and log never hold either.
fn fingerprint(of: &str) -> String {
    let hash = |seed: u64| of.bytes().fold(seed, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    format!("{:016x}", hash(0xcbf2_9ce4_8422_2325))
}

/// One physical device can be there twice, as a classic and as a low energy one: put together by container.
fn wireless(reports: &BTreeMap<String, Report>, batteries: &HashMap<u128, u8>) -> Vec<(bool, Device)> {
    let mut groups: BTreeMap<String, Report> = BTreeMap::new();
    for (id, r) in reports {
        let key = r.container.map_or_else(|| id.clone(), |c| format!("{c:032x}"));
        let connected = r.connected == Some(true) || groups.get(&key).is_some_and(|g| g.connected == Some(true));
        let g = groups.entry(key).or_insert_with(|| r.clone());
        g.merge(r.clone());
        g.connected = Some(connected);
    }
    groups
        .into_iter()
        .map(|(key, r)| {
            let facts = Facts { class: r.class, appearance: r.appearance, categories: r.categories.unwrap_or_default(), name: r.name, ..Facts::default() };
            let (kind, why) = classify(&facts, None);
            let battery = r.container.and_then(|c| batteries.get(&c).copied());
            (r.connected == Some(true), Device { key: fingerprint(&key), name: facts.name, kind, why, bluetooth: true, battery, volume: None })
        })
        .collect()
}

/// What is plugged in, and whether nothing is known of it yet.
fn wired() -> Vec<(bool, Device)> {
    let of = |p: pnp::Plugged| {
        let (kind, why) = classify(&p.facts, None);
        (p.bare, Device { key: fingerprint(&format!("{:032x}", p.container)), name: p.facts.name, kind, why, bluetooth: false, battery: None, volume: p.volume })
    };
    pnp::plugged().into_iter().map(of).collect()
}

/// Tells the detector's thread what only a window hears.
pub struct Detector(Sender<Message>);

impl Detector {
    /// The PC falls asleep: its devices go, and come back before anybody hears that it woke up.
    pub fn suspending(&self) {
        let _ = self.0.send(Message::Suspending);
    }

    /// A disk was put into a drive that stays, such as a memory card into its slot, or taken out.
    pub fn volumes_changed(&self) {
        let _ = self.0.send(Message::Plugged);
    }

    /// The PC woke up.
    pub fn resumed(&self) {
        let _ = self.0.send(Message::Resumed);
    }
}

/// Starts looking. `tell` is called on the detector's own thread, also without events when what `seen` gives has changed.
pub fn start(tell: impl Fn(Vec<Event>) + Send + 'static) -> std::io::Result<Detector> {
    let (to, from) = channel();
    let own = to.clone();
    std::thread::Builder::new().name("devices".into()).spawn(move || work(own, from, tell))?;
    Ok(Detector(to))
}

fn work(to: Sender<Message>, from: Receiver<Message>, tell: impl Fn(Vec<Event>)) {
    // SAFETY: once, at the beginning of a thread of ours.
    if let Err(e) = unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
        log::warn!("the Windows Runtime cannot be used: {e}");
    }
    if !pnp::watch(to.clone()) {
        log::error!("Windows does not tell which devices are plugged in");
    }
    let _watcher = bluetooth::watch(&to).inspect_err(|e| log::warn!("Windows does not tell about Bluetooth devices: {e}"));
    let mut tracker = tracker::Tracker::default();
    let (mut reports, mut plugged, mut batteries) = (BTreeMap::<String, Report>::new(), wired().into_iter().map(|d| d.1).collect::<Vec<_>>(), HashMap::new());
    // Since when something is there of which nothing is known.
    let mut bare: HashMap<String, Instant> = HashMap::new();
    let mut first = Instant::now();
    tracker.quiet(first + STARTING);
    let mut due = Some(first + SETTLE);
    // `stale`: when to look again at what is plugged in.
    let (mut look_again, mut stale) = (vec![], None::<Instant>);
    // The Bluetooth devices whose battery was asked for, and the only controller's own battery.
    let mut asked: HashSet<String> = HashSet::new();
    let mut pad: Option<(String, u8)> = None;
    let mut next_batteries: Option<Instant> = None;
    let mut said: HashMap<String, Instant> = HashMap::new();
    loop {
        let wake = [due, stale, look_again.iter().min().copied(), next_batteries, tracker.due()].into_iter().flatten().min();
        let message = match wake {
            None => from.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(t) => from.recv_timeout(t.saturating_duration_since(Instant::now())),
        };
        let now = Instant::now();
        match message {
            Ok(m) => {
                let (at_once, wired) = (AS_WINDOWS.load(Ordering::Relaxed), matches!(m, Message::Plugged));
                match m {
                    Message::Bluetooth(r) => match reports.get_mut(&r.id) {
                        Some(old) => {
                            let before = old.clone();
                            Report::merge(old, r);
                            if *old == before {
                                continue;
                            }
                        }
                        None => drop(reports.insert(r.id.clone(), r)),
                    },
                    Message::Unpaired(id) => drop(reports.remove(&id)),
                    Message::Plugged => {}
                    // Until it wakes up, however long that takes.
                    Message::Suspending if at_once => {}
                    Message::Suspending => tracker.quiet(now + ASLEEP),
                    Message::Resumed => tracker.quiet(if at_once { now } else { now + WAKING }),
                }
                if due.is_none() && stale.is_none() {
                    first = now;
                }
                if !at_once {
                    due = Some((now + SETTLE).min(first + AT_MOST));
                    if wired || stale.is_some() {
                        stale = due;
                    }
                } else if wired {
                    stale = Some((now + SOON).min(first + SOON_AT_MOST));
                } else {
                    due = Some(now);
                }
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {}
        }
        // Something is due: look at everything once.
        due = None;
        let again = look_again.iter().any(|t| *t <= now) || next_batteries.is_some_and(|t| t <= now);
        look_again.retain(|t| *t > now);
        if stale.is_some_and(|t| t <= now) {
            stale = None;
            let mut found = wired();
            bare.retain(|key, _| found.iter().any(|(b, d)| *b && d.key == *key));
            found.retain(|(b, d)| {
                if !*b || plugged.iter().any(|p| p.key == d.key) {
                    return true;
                }
                let told = *bare.entry(d.key.clone()).or_insert(now) + BARE;
                if told > now {
                    stale = Some(stale.map_or(told, |t: Instant| t.min(told)));
                }
                told <= now
            });
            plugged = found.into_iter().map(|d| d.1).collect();
        }
        let here = |batteries: &HashMap<u128, u8>| -> Vec<Device> {
            let radio = wireless(&reports, batteries).into_iter().filter(|d| d.0).map(|d| d.1);
            radio.chain(plugged.iter().cloned()).collect()
        };
        let mut connected = here(&batteries);
        // Looking for batteries goes through the whole device tree: not each time a radio blinks.
        let known = asked.len();
        asked.extend(connected.iter().filter(|d| d.bluetooth).map(|d| d.key.clone()));
        let new = asked.len() > known;
        if (new || again) && connected.iter().any(|d| d.bluetooth) {
            batteries = pnp::batteries();
            connected = here(&batteries);
        }
        let pads = || connected.iter().filter(|d| d.kind == Kind::Gamepad);
        pad = match (pads().next().map(|d| (d.key.clone(), d.battery)), pads().count()) {
            (Some((key, None)), 1) if again || pad.as_ref().is_none_or(|p| p.0 != key) => gamepad::battery().map(|b| (key, b)),
            (Some((_, None)), 1) => pad,
            _ => None,
        };
        if let Some((key, level)) = &pad
            && let Some(d) = connected.iter_mut().find(|d| d.key == *key)
        {
            d.battery = Some(*level);
        }
        next_batteries = connected.iter().any(|d| d.battery.is_some()).then(|| if again { now + BATTERIES } else { next_batteries.unwrap_or(now + BATTERIES) });
        let paired = wireless(&reports, &batteries).into_iter().filter(|d| !d.0).map(|d| Seen { connected: false, device: d.1 });
        let seen: Vec<Seen> = connected.iter().map(|d| Seen { connected: true, device: d.clone() }).chain(paired).collect();
        let changed = {
            let mut last = SEEN.lock().unwrap_or_else(|e| e.into_inner());
            let changed = *last != seen;
            *last = seen;
            changed
        };
        let nap = NAP.load(Ordering::Relaxed);
        tracker.nap = (nap > 0).then(|| Duration::from_secs(nap as u64 * 60));
        tracker.as_windows = AS_WINDOWS.load(Ordering::Relaxed);
        let events = tracker.update(now, connected);
        said.retain(|_, t| now < *t + SAID);
        for note in tracker.notes.drain(..) {
            said.entry(note).or_insert_with_key(|note| {
                log::info!("{note}");
                now
            });
        }
        for e in &events {
            if let Event::Left(d) = e {
                asked.remove(&d.key);
                log::info!("left: {}", d.kind.id());
            }
            if let Event::LowBattery(d) = e {
                log::info!("low battery: {}", d.kind.id());
            }
            if let Event::Arrived(d) = e {
                // Without names: the log is not a diary of the user's things.
                log::info!("arrived: {} ({:?}), battery {}", d.kind.id(), d.why, if d.battery.is_some() { "known" } else { "not known" });
                if (d.bluetooth || d.kind == Kind::Gamepad) && d.battery.is_none() {
                    look_again.extend(ASK_AGAIN.map(|a| now + a));
                }
            }
        }
        if changed || !events.is_empty() {
            tell(events);
        }
    }
}

/// For `--list-devices`: what is there and why it was taken for what it is. No address, no serial number.
pub fn list() -> String {
    // SAFETY: once, on the program's only thread.
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    let mut out = String::new();
    let mut line = |state: &str, d: &Device| {
        let battery = d.battery.map_or("not reported".into(), |b| format!("{b} %"));
        let volume = d.volume.as_ref().map_or(String::new(), |v| format!(", volume {} \"{}\" {} of {} bytes free", v.root, v.label, v.free, v.size));
        out += &format!("{}  {:<10} {state:<12} {:?}  battery {battery}{volume}  name {:?}\n", d.key, d.kind.id(), d.why, d.name.as_deref().unwrap_or("-"));
    };
    for (_, d) in wired() {
        line("plugged in", &d);
    }
    let (to, from) = channel();
    let mut all: BTreeMap<String, Report> = BTreeMap::new();
    match bluetooth::watch(&to) {
        Ok(_watcher) => {
            // Windows tells what it knows at once, and only says that this was all half a minute later.
            while let Ok(m) = from.recv_timeout(Duration::from_millis(if all.is_empty() { 2000 } else { 400 })) {
                if let Message::Bluetooth(r) = m {
                    all.entry(r.id.clone()).or_default().merge(r);
                }
            }
            for (connected, d) in wireless(&all, &pnp::batteries()) {
                line(if connected { "connected" } else { "paired" }, &d);
            }
        }
        Err(e) => out += &format!("Bluetooth cannot be asked: {e}\n"),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_with_two_radios_is_one() {
        let r = |id: &str, connected, class| (id.to_string(), Report { id: id.into(), name: Some("Phone".into()), connected: Some(connected), container: Some(7), class, ..Report::default() });
        let all = BTreeMap::from([r("a", true, Some((2, 3))), r("b", false, None), ("c".into(), Report { id: "c".into(), ..Report::default() })]);
        let found = wireless(&all, &HashMap::from([(7, 55)]));
        assert_eq!(found.len(), 2);
        let (connected, phone) = found.iter().find(|d| d.1.name.is_some()).unwrap();
        assert!(*connected && phone.kind == Kind::Phone && phone.battery == Some(55));
        assert!(found.iter().any(|d| !d.0 && d.1.battery.is_none()));
    }

    #[test]
    fn a_key_is_steady_and_hides_what_it_is_made_of() {
        let k = fingerprint("AA:BB:CC:DD:EE:FF");
        assert_eq!((k.len(), &k), (16, &fingerprint("AA:BB:CC:DD:EE:FF")));
        assert!(k != fingerprint("AA:BB:CC:DD:EE:FE") && !k.to_uppercase().contains("AABBCC"));
    }
}
