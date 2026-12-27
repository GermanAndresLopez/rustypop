//! Paired Bluetooth devices and whether they are connected, told by Windows as it happens.

use std::sync::mpsc::Sender;

use windows::Devices::Enumeration::{DeviceInformation, DeviceInformationKind, DeviceInformationUpdate, DeviceWatcher};
use windows::Foundation::{IPropertyValue, PropertyType, TypedEventHandler};
use windows::core::{Array, HSTRING, IInspectable, Interface, Result};
use windows_collections::{IIterable, IMapView};

use super::Message;

/// Paired devices only: asking for others would make the radio search for them. The two protocols are the classic one and low energy.
const PAIRED: &str = "(System.Devices.Aep.ProtocolId:=\"{e0cbf06c-cd8b-4647-bb8a-263b43f0f974}\" OR System.Devices.Aep.ProtocolId:=\"{bb7bb05e-5972-42b5-94fc-76eaa7084d49}\") AND System.Devices.Aep.IsPaired:=System.StructuredQueryType.Boolean#True";

const CONNECTED: &str = "System.Devices.Aep.IsConnected";
const CONTAINER: &str = "System.Devices.Aep.ContainerId";
const CATEGORY: &str = "System.Devices.Aep.Category";
const CLASS: [&str; 2] = ["System.Devices.Aep.Bluetooth.Cod.Major", "System.Devices.Aep.Bluetooth.Cod.Minor"];
const APPEARANCE: [&str; 2] = ["System.Devices.Aep.Bluetooth.Le.Appearance.Category", "System.Devices.Aep.Bluetooth.Le.Appearance.Subcategory"];

/// What Windows said about a device; `None` is what it did not mention.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// Windows' id. It holds the address: it is never logged or shown.
    pub id: String,
    pub name: Option<String>,
    pub connected: Option<bool>,
    pub container: Option<u128>,
    pub categories: Option<Vec<String>>,
    pub class: Option<(u32, u32)>,
    pub appearance: Option<(u32, u32)>,
}

impl Report {
    /// Takes over what a later report says.
    pub fn merge(&mut self, new: Report) {
        fn take<T>(old: &mut Option<T>, new: Option<T>) {
            if new.is_some() {
                *old = new;
            }
        }
        take(&mut self.name, new.name);
        take(&mut self.connected, new.connected);
        take(&mut self.container, new.container);
        take(&mut self.categories, new.categories);
        take(&mut self.class, new.class);
        take(&mut self.appearance, new.appearance);
    }
}

fn number(v: &IPropertyValue) -> Option<u32> {
    match v.Type().ok()? {
        PropertyType::UInt8 => v.GetUInt8().ok().map(u32::from),
        PropertyType::UInt16 => v.GetUInt16().ok().map(u32::from),
        PropertyType::UInt32 => v.GetUInt32().ok(),
        PropertyType::Int32 => v.GetInt32().ok().and_then(|n| n.try_into().ok()),
        _ => None,
    }
}

fn report(id: HSTRING, name: Option<HSTRING>, properties: &IMapView<HSTRING, IInspectable>) -> Report {
    let get = |key: &str| properties.Lookup(&HSTRING::from(key)).ok()?.cast::<IPropertyValue>().ok();
    let pair = |keys: [&str; 2]| Some((number(&get(keys[0])?)?, get(keys[1]).and_then(|v| number(&v)).unwrap_or(0)));
    Report {
        id: id.to_string(),
        name: name.map(|n| n.to_string().trim().to_string()).filter(|n| !n.is_empty()),
        connected: get(CONNECTED).and_then(|v| v.GetBoolean().ok()),
        container: get(CONTAINER).and_then(|v| v.GetGuid().ok()).map(|g| g.to_u128()).filter(|g| *g != 0),
        categories: get(CATEGORY).and_then(|v| {
            let mut all = Array::<HSTRING>::new();
            v.GetStringArray(&mut all).ok()?;
            Some(all.iter().map(|s| s.to_string()).collect())
        }),
        class: pair(CLASS),
        appearance: pair(APPEARANCE),
    }
}

fn wanted() -> IIterable<HSTRING> {
    [CONNECTED, CONTAINER, CATEGORY].into_iter().chain(CLASS).chain(APPEARANCE).map(HSTRING::from).collect::<Vec<_>>().into()
}

/// Tells `to` about every paired device, at once, and then about every change. It ends when the watcher is let go.
pub fn watch(to: &Sender<Message>) -> Result<DeviceWatcher> {
    let w = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(&HSTRING::from(PAIRED), &wanted(), DeviceInformationKind::AssociationEndpoint)?;
    let send = to.clone();
    w.Added(&TypedEventHandler::<DeviceWatcher, DeviceInformation>::new(move |_, d| {
        if let Some(d) = d.as_ref() {
            let _ = send.send(Message::Bluetooth(report(d.Id()?, d.Name().ok(), &d.Properties()?)));
        }
        Ok(())
    }))?;
    let send = to.clone();
    w.Updated(&TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, d| {
        if let Some(d) = d.as_ref() {
            let _ = send.send(Message::Bluetooth(report(d.Id()?, None, &d.Properties()?)));
        }
        Ok(())
    }))?;
    let send = to.clone();
    w.Removed(&TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, d| {
        if let Some(d) = d.as_ref() {
            let _ = send.send(Message::Unpaired(d.Id()?.to_string()));
        }
        Ok(())
    }))?;
    w.Start()?;
    Ok(w)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_later_report_changes_only_what_it_says() {
        let mut r = Report { id: "x".into(), name: Some("Pad".into()), connected: Some(false), class: Some((5, 2)), ..Report::default() };
        r.merge(Report { id: "x".into(), connected: Some(true), ..Report::default() });
        assert_eq!((r.name.as_deref(), r.connected, r.class), (Some("Pad"), Some(true), Some((5, 2))));
    }
}
