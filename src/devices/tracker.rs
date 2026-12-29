//! Decides which changes deserve a card. It is told what is connected and when; it asks nobody.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::Device;
use crate::card::models::Kind;

/// Who comes back sooner than this was never really away.
const BRIEF: Duration = Duration::from_secs(10);
/// A radio may take this long to come back when the program starts; who was on its way then is no news either.
const RADIOS: Duration = Duration::from_secs(20);
/// Wireless mice, keyboards and pens, and small things nobody knows the kind of, switch their radio off to save power: coming back
/// from such a nap is no news. Monitors go away when they are switched off, or when the PC switches off its screens.
/// This is how long it may take when the user has chosen nothing else.
const NAP: Duration = Duration::from_secs(30 * 60);
/// A radio that is lost for less than this has not left: some devices drop their connection every few seconds.
const LOST: Duration = Duration::from_millis(2500);
/// For this long after arriving, what becomes known later is still told.
const FRESH: Duration = Duration::from_secs(12);
/// A battery is low from here on, and has to be charged above the second before it is told again.
pub const LOW: u8 = 20;
const CHARGED: u8 = 30;

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Arrived(Device),
    /// More is known about a device that has just arrived.
    Updated(Device),
    Left(Device),
    LowBattery(Device),
}

struct Known {
    device: Device,
    since: Instant,
    told_low: bool,
    /// Since when it is not there any more.
    lost: Option<Instant>,
}

impl Known {
    fn naps(&self) -> bool {
        self.device.kind == Kind::Monitor || self.device.bluetooth && matches!(self.device.kind, Kind::Mouse | Kind::Keyboard | Kind::Pen | Kind::Generic)
    }
}

/// What is remembered of a device that left a short while ago.
struct Gone {
    at: Instant,
    naps: bool,
    /// Its leaving was told: then its return is told too, however soon it comes.
    told: bool,
    told_low: bool,
}

pub struct Tracker {
    /// How long a nap may take. `None`: every coming and going is told, however short.
    pub nap: Option<Duration>,
    /// Nothing is held back that Windows says, except at the very start.
    pub as_windows: bool,
    /// What was not told and why, for the log. Without names.
    pub notes: Vec<String>,
    here: HashMap<String, Known>,
    gone: HashMap<String, Gone>,
    /// Until then everything that comes counts as having been there.
    quiet_until: Option<Instant>,
    begun: Option<Instant>,
}

impl Default for Tracker {
    fn default() -> Tracker {
        Tracker { nap: Some(NAP), as_windows: false, notes: vec![], here: HashMap::new(), gone: HashMap::new(), quiet_until: None, begun: None }
    }
}

impl Tracker {
    /// The PC wakes up: its devices come back one after the other, and none of them is news.
    pub fn quiet(&mut self, until: Instant) {
        self.quiet_until = Some(until);
    }

    /// When somebody who is lost will have left.
    pub fn due(&self) -> Option<Instant> {
        self.here.values().filter_map(|k| k.lost).min().map(|t| t + LOST)
    }

    /// All that is connected now. The first time nothing is told.
    pub fn update(&mut self, now: Instant, connected: Vec<Device>) -> Vec<Event> {
        let first = self.begun.is_none();
        let silent = first || self.quiet_until.is_some_and(|t| now < t);
        let begun = *self.begun.get_or_insert(now);
        let nap = self.nap;
        // Measured now and not when they left: the user may have chosen another time meanwhile.
        self.gone.retain(|_, g| now < g.at + nap.filter(|_| g.naps).unwrap_or(BRIEF));
        let mut events = vec![];

        let left: Vec<String> = self.here.keys().filter(|k| !connected.iter().any(|d| d.key == **k)).cloned().collect();
        for key in left {
            let Some(k) = self.here.get_mut(&key) else { continue };
            let since = *k.lost.get_or_insert(now);
            if k.device.bluetooth && nap.is_some() && now - since < LOST {
                continue;
            }
            if let Some(k) = self.here.remove(&key) {
                let naps = k.naps();
                let told = !silent && (!naps || nap.is_none()) && self.quiet_until.is_none_or(|t| since >= t);
                self.gone.insert(key, Gone { at: since, naps, told, told_low: k.told_low });
                if told {
                    events.push(Event::Left(k.device));
                }
            }
        }
        for device in connected {
            let silent = silent || device.bluetooth && !self.as_windows && now - begun < RADIOS;
            let low = device.battery.is_some_and(|b| b <= LOW);
            match self.here.get_mut(&device.key) {
                None => {
                    let gone = self.gone.remove(&device.key);
                    let brief = nap.is_some() && gone.as_ref().is_some_and(|g| !g.told);
                    if first {
                        // It was there before us.
                    } else if silent {
                        self.notes.push(format!("not told: {} is there, but the program or the PC has just started", device.kind.id()));
                    } else if brief {
                        let why = if gone.as_ref().is_some_and(|g| g.naps) { "it sleeps to save power, and the time chosen for that is not over" } else { "it was hardly away" };
                        self.notes.push(format!("not told: {} is back, but {why}", device.kind.id()));
                    }
                    if !silent && !brief {
                        events.push(Event::Arrived(device.clone()));
                    }
                    // A card that says how full the battery is has told it.
                    let told_low = low && !silent && !brief || gone.as_ref().is_some_and(|g| g.told_low);
                    self.here.insert(device.key.clone(), Known { device, since: now, told_low, lost: None });
                }
                Some(k) => {
                    k.lost = None;
                    if device != k.device {
                        if now - k.since < FRESH {
                            events.push(Event::Updated(device.clone()));
                            k.told_low |= low;
                        }
                        k.device = device.clone();
                    }
                    if low && !k.told_low && !silent {
                        k.told_low = true;
                        events.push(Event::LowBattery(device));
                    } else if k.told_low && k.device.battery.is_some_and(|b| b >= CHARGED) {
                        k.told_low = false;
                    }
                }
            }
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(key: &str, battery: Option<u8>) -> Device {
        Device { key: key.into(), battery, kind: Kind::Mouse, ..Device::default() }
    }
    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn what_was_there_is_no_news() {
        let (mut t, now) = (Tracker::default(), Instant::now());
        assert_eq!(t.update(now, vec![device("a", None)]), []);
        assert_eq!(t.update(now + s(1), vec![device("a", None), device("b", None)]), [Event::Arrived(device("b", None))]);
        assert_eq!(t.update(now + s(2), vec![device("a", None), device("b", None)]), []);
        assert_eq!(t.update(now + s(3), vec![device("b", None)]), [Event::Left(device("a", None))]);
    }

    #[test]
    fn whose_leaving_was_told_is_told_when_it_is_back() {
        let (mut t, now) = (Tracker::default(), Instant::now());
        t.update(now, vec![device("a", None)]);
        for (from, secs) in [(20, 1), (40, 5), (60, 11)] {
            assert_eq!(t.update(now + s(from), vec![]), [Event::Left(device("a", None))]);
            assert_eq!(t.update(now + s(from + secs), vec![device("a", None)]), [Event::Arrived(device("a", None))]);
        }
        assert!(t.notes.is_empty());
    }

    #[test]
    fn a_radio_that_blinks_has_not_left() {
        let (mut t, now) = (Tracker::default(), Instant::now());
        let d = Device { bluetooth: true, kind: Kind::Speaker, ..device("a", None) };
        t.update(now, vec![d.clone()]);
        assert_eq!((t.update(now + s(10), vec![]), t.due()), (vec![], Some(now + s(10) + LOST)));
        assert_eq!((t.update(now + s(11), vec![d.clone()]), t.due()), (vec![], None));
        t.update(now + s(20), vec![]);
        assert_eq!(t.update(now + s(23), vec![]), [Event::Left(d.clone())]);
        assert_eq!(t.update(now + s(25), vec![d.clone()]), [Event::Arrived(d)]);
    }

    #[test]
    fn a_mouse_that_naps_is_not_announced() {
        let (mut t, now) = (Tracker::default(), Instant::now());
        let d = Device { bluetooth: true, ..device("a", Some(15)) };
        t.update(now, vec![]);
        assert_eq!(t.update(now + s(21), vec![d.clone()]), [Event::Arrived(d.clone())]);
        for minute in [10, 25, 40] {
            let at = now + s(minute * 60);
            assert_eq!([t.update(at, vec![]), t.update(at + s(3), vec![])], [vec![], vec![]]);
            assert_eq!(t.update(at + s(600), vec![d.clone()]), [], "neither the mouse nor its low battery again");
        }
        t.update(now + s(8000), vec![]);
        t.update(now + s(8003), vec![]);
        assert_eq!(t.update(now + s(8000 + 1810), vec![d.clone()]), [Event::Arrived(d)]);
    }

    #[test]
    fn how_long_a_nap_may_take_is_the_users_choice() {
        let (mut t, now) = (Tracker::default(), Instant::now());
        let d = Device { bluetooth: true, ..device("a", None) };
        t.update(now, vec![d.clone()]);
        let mut away = |from: u64, secs: u64, nap: Option<u64>| {
            t.nap = nap.map(s);
            let left = [t.update(now + s(from), vec![]), t.update(now + s(from + secs.min(3)), vec![])].concat();
            (left, t.update(now + s(from + secs), vec![d.clone()]))
        };
        let (came, left) = (vec![Event::Arrived(d.clone())], vec![Event::Left(d.clone())]);
        assert_eq!(away(100, 200, Some(300)), (vec![], vec![]));
        assert_eq!(away(1000, 400, Some(300)), (vec![], came.clone()));
        for (from, secs) in [(2000, 60), (3000, 8), (4000, 1)] {
            assert_eq!(away(from, secs, None), (left.clone(), came.clone()), "always means always");
        }
        assert_eq!(t.notes.len(), 1, "{:?}", t.notes);
    }

    #[test]
    fn a_radio_that_is_late_at_the_start_is_no_news() {
        let (mut t, now) = (Tracker::default(), Instant::now());
        t.update(now, vec![]);
        let d = Device { bluetooth: true, kind: Kind::Speaker, ..device("a", None) };
        assert_eq!(t.update(now + s(8), vec![d.clone()]), []);
        assert_eq!(t.update(now + s(9), vec![d, device("usb", None)]).len(), 1);
    }

    #[test]
    fn earbuds_that_come_back_often_are_still_told() {
        let (mut t, now) = (Tracker::default(), Instant::now());
        let d = Device { bluetooth: true, kind: Kind::Buds, ..device("a", None) };
        t.update(now, vec![d.clone()]);
        for at in (30..200).step_by(20).map(|n| now + s(n)) {
            t.update(at, vec![]);
            assert_eq!(t.update(at + s(3), vec![]), [Event::Left(d.clone())]);
            assert_eq!(t.update(at + s(6), vec![d.clone()]), [Event::Arrived(d.clone())]);
        }
    }

    #[test]
    fn as_windows_says_it() {
        let (mut t, now) = (Tracker { nap: None, as_windows: true, ..Tracker::default() }, Instant::now());
        let d = Device { bluetooth: true, ..device("a", None) };
        t.update(now, vec![]);
        for ms in [6000, 6010, 6020] {
            let at = now + Duration::from_millis(ms);
            assert_eq!(t.update(at, vec![d.clone()]), [Event::Arrived(d.clone())]);
            assert_eq!(t.update(at + Duration::from_millis(5), vec![]), [Event::Left(d.clone())]);
        }
    }

    #[test]
    fn waking_up_is_quiet() {
        let (mut t, now) = (Tracker::default(), Instant::now());
        t.update(now, vec![device("a", None)]);
        t.quiet(now + s(18));
        assert_eq!(t.update(now + s(10), vec![]), []);
        assert_eq!(t.update(now + s(15), vec![device("a", None), device("b", None)]), []);
        assert_eq!(t.update(now + s(19), vec![device("c", None)]).len(), 3);
    }

    #[test]
    fn a_battery_that_is_known_later_is_told_while_the_card_is_new() {
        let (mut t, now) = (Tracker::default(), Instant::now());
        t.update(now, vec![]);
        t.update(now + s(1), vec![device("a", None)]);
        assert_eq!(t.update(now + s(3), vec![device("a", Some(80))]), [Event::Updated(device("a", Some(80)))]);
        assert_eq!(t.update(now + s(60), vec![device("a", Some(79))]), []);
    }

    #[test]
    fn a_low_battery_is_told_once_until_it_was_charged() {
        let (mut t, now) = (Tracker::default(), Instant::now());
        t.update(now, vec![device("a", Some(50))]);
        assert_eq!(t.update(now + s(100), vec![device("a", Some(20))]), [Event::LowBattery(device("a", Some(20)))]);
        assert_eq!(t.update(now + s(200), vec![device("a", Some(15))]), []);
        assert_eq!(t.update(now + s(300), vec![device("a", Some(25))]), []);
        assert_eq!(t.update(now + s(400), vec![device("a", Some(90))]), []);
        assert_eq!(t.update(now + s(500), vec![device("a", Some(10))]).len(), 1);
        // One that arrives low has said so on its card.
        assert_eq!(t.update(now + s(600), vec![device("a", Some(10)), device("b", Some(5))]), [Event::Arrived(device("b", Some(5)))]);
        assert_eq!(t.update(now + s(700), vec![device("a", Some(10)), device("b", Some(4))]), []);
    }
}
