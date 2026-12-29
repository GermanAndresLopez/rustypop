//! What is plugged in, from Windows' device tree, and the batteries that stand there. Only questions: no device is opened.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::mpsc::Sender;

use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Properties::*;
use windows::Win32::Foundation::DEVPROPKEY;
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetVolumeInformationW, GetVolumeNameForVolumeMountPointW, GetVolumePathNamesForVolumeNameW};
use windows::Win32::System::WindowsProgramming::DRIVE_REMOVABLE;
use windows::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetThreadErrorMode};
use windows::Win32::System::Ioctl::GUID_DEVINTERFACE_VOLUME;
use windows::Win32::System::Registry::{HKEY, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_DWORD, RegCloseKey, RegGetValueW, RegQueryValueExW};
use windows::core::{GUID, HSTRING, PCWSTR, w};

use super::Message;
use super::classify::Facts;

/// Percent, a byte, on a Bluetooth device's nodes: the number Windows' own settings show.
const BATTERY: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5), pid: 2 };
/// The PC itself.
const INTERNAL: GUID = GUID::from_u128(0x00000000_0000_0000_ffff_ffffffffffff);

/// The PC's own socket for headphones: it is one thing, whatever is plugged into it.
const JACK: u128 = 0x7275_7374_7970_6f70_0000_0000_0000_0001;
/// A memory card, together with the number it got when it was formatted.
const CARD: u128 = 0x7275_7374_7970_6f70_0000_0001_0000_0000;

/// One node of the device tree.
#[derive(Clone, Debug, Default)]
pub struct Node {
    id: String,
    container: u128,
    class: String,
    service: String,
    /// What the device calls itself, and what its driver calls it.
    own_name: Option<String>,
    name: Option<String>,
    /// Its hardware and compatible ids, in capitals.
    ids: String,
    removable: bool,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Volume {
    /// `E:\`
    pub root: String,
    pub label: String,
    pub size: u64,
    pub free: u64,
}

/// A physical device that is plugged in.
#[derive(Clone, Debug)]
pub struct Plugged {
    pub container: u128,
    /// Nothing is known but that something hangs on the cable: a phone that only charges, or a thing whose parts are still to come.
    pub bare: bool,
    pub facts: Facts,
    pub volume: Option<Volume>,
}

fn text(units: &[u16]) -> String {
    String::from_utf16_lossy(&units[..units.iter().position(|c| *c == 0).unwrap_or(units.len())])
}

/// The strings of a list in which each one ends with a zero.
fn list(units: &[u16]) -> Vec<String> {
    units.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

fn property(node: u32, key: &DEVPROPKEY) -> Option<(DEVPROPTYPE, Vec<u8>)> {
    let (mut kind, mut buffer, mut size) = (DEVPROPTYPE::default(), vec![0u8; 512], 512u32);
    // SAFETY: the buffer is as long as `size` says, and a longer value is asked for again with the length it needs.
    unsafe {
        let mut r = CM_Get_DevNode_PropertyW(node, key, &mut kind, Some(buffer.as_mut_ptr()), &mut size, 0);
        if r == CR_BUFFER_SMALL {
            buffer.resize(size as usize, 0);
            r = CM_Get_DevNode_PropertyW(node, key, &mut kind, Some(buffer.as_mut_ptr()), &mut size, 0);
        }
        (r == CR_SUCCESS).then(|| {
            buffer.truncate(size as usize);
            (kind, buffer)
        })
    }
}

fn units(bytes: &[u8]) -> Vec<u16> {
    bytes.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect()
}

fn string(node: u32, key: &DEVPROPKEY) -> Option<String> {
    property(node, key).filter(|(k, _)| *k == DEVPROP_TYPE_STRING).map(|(_, b)| text(&units(&b))).filter(|s| !s.is_empty())
}

fn strings(node: u32, key: &DEVPROPKEY) -> Vec<String> {
    property(node, key).filter(|(k, _)| *k == DEVPROP_TYPE_STRING_LIST).map_or(vec![], |(_, b)| list(&units(&b)))
}

fn container(node: u32) -> Option<u128> {
    let (kind, b) = property(node, &DEVPKEY_Device_ContainerId)?;
    if kind != DEVPROP_TYPE_GUID || b.len() != 16 {
        return None;
    }
    let guid = GUID {
        data1: u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        data2: u16::from_le_bytes([b[4], b[5]]),
        data3: u16::from_le_bytes([b[6], b[7]]),
        data4: [b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]],
    };
    (guid != INTERNAL).then(|| guid.to_u128())
}

/// The ids of all nodes that are there.
fn present() -> Vec<String> {
    let flags = CM_GETIDLIST_FILTER_PRESENT;
    // Something may be plugged in between the two calls: then once more.
    for _ in 0..3 {
        let mut size = 0;
        // SAFETY: the second call is given the buffer with its length.
        unsafe {
            if CM_Get_Device_ID_List_SizeW(&mut size, PCWSTR::null(), flags) != CR_SUCCESS {
                break;
            }
            let mut buffer = vec![0u16; size as usize + 256];
            if CM_Get_Device_ID_ListW(PCWSTR::null(), &mut buffer, flags) == CR_SUCCESS {
                return list(&buffer);
            }
        }
    }
    vec![]
}

fn locate(id: &str) -> Option<u32> {
    let (mut node, id) = (0, HSTRING::from(id));
    // SAFETY: the id is terminated and outlives the call.
    (unsafe { CM_Locate_DevNodeW(&mut node, &id, CM_LOCATE_DEVNODE_NORMAL) } == CR_SUCCESS).then_some(node)
}

fn is_bluetooth(id: &str) -> bool {
    id.get(..3).is_some_and(|p| p.eq_ignore_ascii_case("BTH"))
}

/// The battery levels of Bluetooth devices, by container.
pub fn batteries() -> HashMap<u128, u8> {
    let mut out = HashMap::new();
    for node in present().iter().filter(|id| is_bluetooth(id)).filter_map(|id| locate(id)) {
        if let Some((DEVPROP_TYPE_BYTE, b)) = property(node, &BATTERY)
            && let (Some(level), Some(c)) = (b.first(), container(node))
        {
            out.entry(c).or_insert((*level).min(100));
        }
    }
    out
}

/// All that is plugged in and is not a part of the PC.
pub fn plugged() -> Vec<Plugged> {
    const BUSES: [&str; 12] = ["DISPLAY\\", "USBPRINT\\", "SWD\\PRINTENUM\\", "USB\\", "USBSTOR\\", "HID\\", "SCSI\\", "SD\\", "XBOXGIP\\", "GIP\\", "SWD\\MMDEVAPI\\", "SWD\\WPDBUSENUM\\"];
    let (mut nodes, mut wireless, mut jack) = (vec![], HashSet::new(), false);
    for id in present() {
        if is_bluetooth(&id) {
            wireless.extend(locate(&id).and_then(container));
            continue;
        }
        if !BUSES.iter().any(|b| id.get(..b.len()).is_some_and(|p| p.eq_ignore_ascii_case(b))) {
            continue;
        }
        let Some(node) = locate(&id) else { continue };
        let Some(container) = container(node) else {
            jack |= is_jack(&id);
            continue;
        };
        nodes.push(Node {
            container,
            class: string(node, &DEVPKEY_Device_Class).unwrap_or_default(),
            service: string(node, &DEVPKEY_Device_Service).unwrap_or_default(),
            own_name: string(node, &DEVPKEY_Device_BusReportedDeviceDesc).or_else(|| id.to_uppercase().starts_with("DISPLAY\\").then(|| screen_name(&edid(node)?)).flatten()),
            name: string(node, &DEVPKEY_Device_FriendlyName),
            ids: [strings(node, &DEVPKEY_Device_HardwareIds), strings(node, &DEVPKEY_Device_CompatibleIds)].concat().join(" ").to_uppercase(),
            removable: property(node, &DEVPKEY_Device_RemovalPolicy).is_some_and(|(_, b)| b.first() == Some(&3)),
            id,
        });
    }
    // What is connected through Bluetooth is told by Bluetooth.
    nodes.retain(|n| !wireless.contains(&n.container));
    let found = gather(nodes);
    let readers: HashSet<u128> = found.iter().filter(|f| f.2.reader).map(|f| f.0).collect();
    let (mut volumes, cards) = volumes(&readers);
    let mut out: Vec<Plugged> = found.into_iter().map(|(container, bare, facts)| Plugged { container, bare, facts, volume: volumes.remove(&container) }).collect();
    out.extend(cards.into_iter().map(|(number, v)| Plugged { container: CARD | number as u128, bare: false, facts: Facts { card: true, ..Facts::default() }, volume: Some(v) }));
    if jack {
        out.push(Plugged { container: JACK, bare: false, facts: Facts { jack: true, ..Facts::default() }, volume: None });
    }
    out
}

/// Whether this sound output of the PC itself is its socket for headphones. Windows has it in the tree only while something is plugged in.
fn is_jack(id: &str) -> bool {
    let Some(guid) = output(id) else { return false };
    let key = HSTRING::from(format!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\MMDevices\\Audio\\Render\\{guid}\\Properties"));
    let (mut form, mut size) = (0u32, 4u32);
    // SAFETY: the value is copied into a number of the size that is given; anything but a number of that size is refused.
    let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, &key, w!("{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},0"), RRF_RT_REG_DWORD, None, Some((&raw mut form).cast()), Some(&mut size)) };
    // Headphones, or a headset.
    r.is_ok() && matches!(form, 3 | 5)
}

/// The number of a sound output, from the id of its node.
fn output(id: &str) -> Option<&str> {
    let start = "SWD\\MMDEVAPI\\{0.0.0.00000000}.";
    id.get(..start.len()).filter(|s| s.eq_ignore_ascii_case(start)).and(id.get(start.len()..))
}

/// Whether a disk's id is that of a slot for memory cards.
fn is_slot(id: &str) -> bool {
    let id = id.to_uppercase();
    ["SD/MMC", "SD_MMC", "SD#MMC", "SD_CARD", "SD&", "SDXC", "SDHC", "MICROSD", "MICRO_SD", "MULTI-CARD", "MULTICARD", "CARD_READER", "CARDREADER", "COMPACT_FLASH", "CRW"].iter().any(|w| id.contains(w)) && id.contains("DISK&")
}

/// Puts the nodes of each physical device together, and says whether it is bare. Mere hubs are left out.
fn gather(nodes: Vec<Node>) -> Vec<(u128, bool, Facts)> {
    let mut groups: BTreeMap<u128, Vec<Node>> = BTreeMap::new();
    for n in nodes {
        groups.entry(n.container).or_default().push(n);
    }
    let mut out = vec![];
    for (container, mut nodes) in groups {
        // By their interface's number, which is a part of the id.
        nodes.sort_by_key(|n| n.id.to_uppercase().split("&MI_").nth(1).map_or("00".to_string(), |s| s.chars().take(2).collect()));
        let from = |n: &Node, bus: &str| n.id.to_uppercase().starts_with(bus);
        let on_cable = nodes.iter().any(|n| ["USB\\", "SD\\", "XBOXGIP\\", "GIP\\", "DISPLAY\\"].iter().any(|b| from(n, b)));
        let hub = |n: &Node| n.class == "Billboard" || n.service.to_lowercase().starts_with("usbhub");
        // What did not even tell Windows its number is no device yet.
        let broken = |n: &Node| n.id.to_uppercase().contains("VID_0000");
        let bare = nodes.iter().all(|n| hub(n) || n.class == "USB" || n.class.is_empty());
        if !on_cable || bare && nodes.iter().any(|n| hub(n) || broken(n)) {
            continue;
        }
        let phone = nodes.iter().any(|n| n.ids.contains("CLASS_FF&SUBCLASS_42&PROT_01") || n.class.to_lowercase().starts_with("android"));
        let sound = |way: &str| nodes.iter().any(|n| n.id.to_uppercase().starts_with(&format!("SWD\\MMDEVAPI\\{{0.0.{way}.")));
        let name = nodes.iter().filter(|n| from(n, "USB\\") || from(n, "DISPLAY\\")).find_map(|n| n.own_name.clone()).or_else(|| nodes.iter().find_map(|n| n.name.clone()));
        let disks: Vec<&Node> = nodes.iter().filter(|n| n.class == "DiskDrive").collect();
        let facts = Facts {
            plays: sound("0"),
            records: sound("1"),
            // Usage page 1, joystick and game pad; page 13 (digitizers), pen.
            gamepad: nodes.iter().any(|n| n.ids.contains("HID_DEVICE_SYSTEM_GAME") || n.ids.contains("UP:0001_U:0005") || n.ids.contains("UP:0001_U:0004") || n.id.to_uppercase().contains("&IG_")),
            monitor: nodes.iter().any(|n| n.class == "Monitor"),
            printer: nodes.iter().any(|n| matches!(n.class.as_str(), "Printer" | "PrintQueue") || n.service.eq_ignore_ascii_case("usbprint")),
            scanner: nodes.iter().any(|n| n.class == "Image" && n.service.eq_ignore_ascii_case("usbscan")),
            reader: disks.iter().any(|d| is_slot(&d.id)),
            phone,
            pen: nodes.iter().any(|n| n.ids.contains("UP:000D_U:0002")),
            fixed_disk: disks.iter().any(|d| d.id.to_uppercase().starts_with("SCSI\\") || !d.removable && !d.ids.contains("GENDISK")) || nodes.iter().any(|n| n.service.eq_ignore_ascii_case("UASPStor")),
            name: name.filter(|n| !says_nothing(n)),
            // Windows also calls the slots of a card reader portable devices.
            classes: nodes.iter().filter(|n| !from(n, "SWD\\WPDBUSENUM")).map(|n| n.class.clone()).filter(|c| !c.is_empty()).collect(),
            ..Facts::default()
        };
        out.push((container, bare, facts));
    }
    out
}

/// What a screen says of itself: the block that every screen hands over, which Windows keeps in the registry.
fn edid(node: u32) -> Option<Vec<u8>> {
    let (mut key, mut data, mut size) = (HKEY::default(), vec![0u8; 512], 512u32);
    // SAFETY: the key is only read, and closed again; the buffer is as long as `size` says.
    unsafe {
        if CM_Open_DevNode_Key(node, KEY_READ.0, 0, RegDisposition_OpenExisting, &mut key, CM_REGISTRY_HARDWARE) != CR_SUCCESS {
            return None;
        }
        let r = RegQueryValueExW(key, w!("EDID"), None, None, Some(data.as_mut_ptr()), Some(&mut size));
        let _ = RegCloseKey(key);
        r.is_ok().then(|| {
            data.truncate(size as usize);
            data
        })
    }
}

/// The name in it: one of four pieces of 18 bytes, marked with 0xFC, ends with a line feed.
fn screen_name(edid: &[u8]) -> Option<String> {
    let piece = [54, 72, 90, 108].iter().filter_map(|at| edid.get(*at..at + 18)).find(|p| p[..4] == [0, 0, 0, 0xfc])?;
    let name: String = piece[5..].iter().take_while(|b| **b != b'\n').filter(|b| (32..127).contains(*b)).map(|b| *b as char).collect();
    Some(name.trim().to_string()).filter(|n| !n.is_empty())
}

/// Names that would tell the user less than what kind of thing it is.
fn says_nothing(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    const EMPTY: [&str; 18] = [
        "usb printing", "impresoras usb", "generic pnp monitor", "monitor pnp",
        "usb input device", "dispositivo de entrada usb", "usb composite device", "dispositivo compuesto usb", "mass storage", "usb device", "usb receiver", "2.4g receiver", "receiver",
        "usb disk", "storage device", "dongle", "hid-compliant", "compatible con hid",
    ];
    n.len() < 3 || EMPTY.iter().any(|e| n.contains(e))
}

/// The volumes that have a letter, by the container of their disk, and the memory cards, by their number: those in one of the `readers` and
/// in a slot of the PC itself. Nothing on them is read but their label.
fn volumes(readers: &HashSet<u128>) -> (HashMap<u128, Volume>, HashMap<u32, Volume>) {
    let (mut out, mut cards) = (HashMap::<u128, Volume>::new(), HashMap::new());
    // An empty slot is no reason for Windows to ask the user for a disk.
    // SAFETY: only this thread's own way of telling errors.
    let _ = unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, None) };
    let mut size = 0;
    // SAFETY: the buffers are given with their lengths; all names are terminated and outlive their calls.
    unsafe {
        let flags = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
        if CM_Get_Device_Interface_List_SizeW(&mut size, &GUID_DEVINTERFACE_VOLUME, PCWSTR::null(), flags) != CR_SUCCESS {
            return (out, cards);
        }
        let mut buffer = vec![0u16; size as usize + 1024];
        if CM_Get_Device_Interface_ListW(&GUID_DEVINTERFACE_VOLUME, PCWSTR::null(), &mut buffer, flags) != CR_SUCCESS {
            return (out, cards);
        }
        for path in list(&buffer) {
            let (mut kind, mut id, mut len) = (DEVPROPTYPE::default(), [0u8; 1024], 1024u32);
            if CM_Get_Device_Interface_PropertyW(&HSTRING::from(&path), &DEVPKEY_Device_InstanceId, &mut kind, Some(id.as_mut_ptr()), &mut len, 0) != CR_SUCCESS {
                continue;
            }
            let Some(node) = locate(&text(&units(&id[..len as usize]))) else { continue };
            let container = container(node);
            let mut volume = [0u16; 64];
            if GetVolumeNameForVolumeMountPointW(&HSTRING::from(format!("{path}\\")), &mut volume).is_err() {
                continue;
            }
            let (mut roots, mut used) = ([0u16; 512], 0);
            if GetVolumePathNamesForVolumeNameW(PCWSTR(volume.as_ptr()), Some(&mut roots), &mut used).is_err() {
                continue;
            }
            let Some(root) = list(&roots).into_iter().find(|r| r.len() == 3) else { continue };
            let (at, mut label, mut number, mut size, mut free) = (HSTRING::from(&root), [0u16; 261], 0, 0, 0);
            // Of the PC's own disks only what can be taken out is of interest: a card in its slot.
            if container.is_none() && GetDriveTypeW(&at) != DRIVE_REMOVABLE {
                continue;
            }
            if GetVolumeInformationW(&at, Some(&mut label), Some(&mut number), None, None, None).is_err() || GetDiskFreeSpaceExW(&at, None, Some(&mut size), Some(&mut free)).is_err() {
                continue;
            }
            let volume = Volume { root, label: text(&label), size, free };
            let Some(container) = container.filter(|c| !readers.contains(c)) else {
                cards.insert(number, volume);
                continue;
            };
            // Of several, the largest is what the user means.
            if out.get(&container).is_none_or(|v| v.size < size) {
                out.insert(container, volume);
            }
        }
    }
    (out, cards)
}

/// Whether the interface belongs to a Bluetooth device. Some of them drop their connection every few seconds, and Bluetooth tells about them.
///
/// # Safety
/// `data` is null or points to `size` readable bytes with an event about an interface.
unsafe fn of_bluetooth(data: *const CM_NOTIFY_EVENT_DATA, size: u32) -> bool {
    let start = std::mem::offset_of!(CM_NOTIFY_EVENT_DATA, u) + std::mem::offset_of!(CM_NOTIFY_EVENT_DATA_0_0, SymbolicLink);
    // `\\?\BTH`: seven characters.
    if data.is_null() || (size as usize) < start + 14 {
        return false;
    }
    // SAFETY: the seven characters are within `size`, as just checked; the link is made of 16-bit units, which the structure aligns.
    let link = unsafe { std::slice::from_raw_parts(data.cast::<u8>().add(start).cast::<u16>(), 7) };
    is_bluetooth(&String::from_utf16_lossy(&link[4..]))
}

/// Tells `to` whenever any device comes or goes, for as long as the program runs.
pub fn watch(to: Sender<Message>) -> bool {
    unsafe extern "system" fn changed(_: HCMNOTIFICATION, to: *const core::ffi::c_void, action: CM_NOTIFY_ACTION, data: *const CM_NOTIFY_EVENT_DATA, size: u32) -> u32 {
        // SAFETY: Windows gives the data of the event, `size` bytes long, for the time of this call.
        if unsafe { of_bluetooth(data, size) } {
            return 0;
        }
        if action == CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL || action == CM_NOTIFY_ACTION_DEVICEINTERFACEREMOVAL {
            // SAFETY: the pointer is the sender leaked below, which lives until the end of the program and can be used by many threads.
            let _ = unsafe { &*to.cast::<Sender<Message>>() }.send(Message::Plugged);
        }
        0
    }
    let filter = CM_NOTIFY_FILTER {
        cbSize: size_of::<CM_NOTIFY_FILTER>() as u32,
        Flags: CM_NOTIFY_FILTER_FLAG_ALL_INTERFACE_CLASSES,
        FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
        ..Default::default()
    };
    let to: &'static Sender<Message> = Box::leak(Box::new(to));
    let mut handle = HCMNOTIFICATION::default();
    // SAFETY: the filter outlives the call and the context lives for ever.
    unsafe { CM_Register_Notification(&filter, Some((to as *const Sender<Message>).cast()), Some(changed), &mut handle) == CR_SUCCESS }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::models::Kind;
    use crate::devices::classify::classify;

    fn node(container: u128, id: &str, class: &str, name: &str) -> Node {
        Node { id: id.into(), container, class: class.into(), own_name: Some(name.into()).filter(|n: &String| !n.is_empty()), ..Node::default() }
    }

    #[test]
    fn the_nodes_of_one_thing_are_one_device() {
        let found = gather(vec![
            node(1, r"USB\VID_1&PID_2\5", "USB", "Fast Mouse"),
            node(1, r"HID\VID_1&PID_2&MI_01\7", "Keyboard", ""),
            node(1, r"USB\VID_1&PID_2&MI_01\6", "HIDClass", ""),
            node(1, r"HID\VID_1&PID_2&MI_00\7", "Mouse", ""),
            Node { service: "usbhub".into(), ..node(2, r"USB\VID_3&PID_4\1", "USB", "Hub") },
            node(3, r"USB\VID_5&PID_6\1", "USB", "Disk 3000"),
            node(3, r"USBSTOR\DISK&VEN\1", "DiskDrive", ""),
        ]);
        assert_eq!(found.len(), 2, "the hub is left out: {found:?}");
        assert_eq!((classify(&found[0].2, None).0, found[0].2.name.as_deref()), (Kind::Mouse, Some("Fast Mouse")));
        assert_eq!(found[1].2.name.as_deref(), Some("Disk 3000"));
    }

    #[test]
    fn sound_tells_its_direction() {
        let f = gather(vec![node(1, r"USB\VID_1&PID_2\5", "MEDIA", "Desk"), node(1, r"SWD\MMDEVAPI\{0.0.1.00000000}.{X}", "AudioEndpoint", "")]);
        assert!(f[0].2.records && !f[0].2.plays);
        assert_eq!(classify(&f[0].2, None).0, Kind::Microphone);
    }

    #[test]
    fn screens_printers_and_network_cards_are_devices_too() {
        let of = |nodes| gather(nodes).into_iter().next().map(|(_, bare, f)| (classify(&f, None).0, bare));
        assert_eq!(of(vec![node(1, r"USB\VID_1\5", "Net", "LAN")]), Some((Kind::Generic, false)));
        assert_eq!(of(vec![node(1, r"DISPLAY\ABC\5", "Monitor", "Wide 27"), node(1, r"SWD\MMDEVAPI\{0.0.0.00000000}.{X}", "AudioEndpoint", "")]), Some((Kind::Monitor, false)));
        assert_eq!(of(vec![node(1, r"USB\VID_1\5", "USB", "Jet"), node(1, r"USBPRINT\JET\7", "Printer", ""), node(1, r"USB\VID_1&MI_01\5", "Image", "")]), Some((Kind::Printer, false)));
        assert_eq!(of(vec![node(1, r"SWD\PRINTENUM\{X}", "PrintQueue", "Print to a file")]), None, "nothing that is plugged in");
        assert_eq!(of(vec![node(1, r"SWD\MMDEVAPI\{0.0.0.00000000}.{X}", "AudioEndpoint", "TV")]), None);
        // A phone that only charges; a hub; one that did not answer.
        assert_eq!(of(vec![node(1, r"USB\VID_1\5", "USB", "Phone")]), Some((Kind::Phone, true)));
        assert_eq!(of(vec![Node { service: "USBHUB3".into(), ..node(1, r"USB\VID_1\5", "USB", "Hub") }]), None);
        assert_eq!(of(vec![node(1, r"USB\VID_0000&PID_0002\5", "USB", "")]), None);
    }

    #[test]
    fn a_screen_says_its_name() {
        let mut edid = vec![0u8; 128];
        edid[72..90].copy_from_slice(b"\0\0\0\xfc\0Wide 27\n     ");
        assert_eq!(screen_name(&edid).as_deref(), Some("Wide 27"));
        assert_eq!((screen_name(&[0; 128]), screen_name(&[])), (None, None));
    }

    #[test]
    fn a_phone_that_shares_its_internet_is_one() {
        let with = |ids: &str, n: Node| Node { ids: ids.into(), ..n };
        let kind = |nodes| gather(nodes).first().map(|f| classify(&f.2, None).0);
        let net = || with(r"USB\CLASS_E0&SUBCLASS_01&PROT_03", node(1, r"USB\VID_1&PID_2&MI_00\6", "Net", "Pixel"));
        assert_eq!(kind(vec![net()]), Some(Kind::Generic), "it may be a modem");
        assert_eq!(kind(vec![net(), with(r"USB\CLASS_FF&SUBCLASS_42&PROT_01", node(1, r"USB\VID_1&PID_2&MI_01\6", "USBDevice", ""))]), Some(Kind::Phone));
        assert_eq!(kind(vec![node(1, r"USB\VID_1&PID_2&MI_00\6", "WPD", "Pixel"), node(1, r"USB\VID_1&PID_2&MI_01\6", "Net", "")]), Some(Kind::Phone));
        // A dock with a network card and a card reader.
        assert_eq!(kind(vec![node(1, r"USB\VID_1\5", "Net", "Dock"), node(1, r"SWD\WPDBUSENUM\X", "WPD", "")]), Some(Kind::Generic));
    }

    #[test]
    fn slots_and_sockets_are_known() {
        assert!(is_slot(r"USBSTOR\DISK&VEN_GENERIC-&PROD_SD/MMC&REV_1.00\5&0") && is_slot(r"USBSTOR\Disk&Ven_Generic&Prod_Multi-Card&Rev_1.0\5"));
        assert!(!is_slot(r"USBSTOR\DISK&VEN_KINGSTON&PROD_DATATRAVELER_3.0\5") && !is_slot(r"USBSTOR\DISK&VEN_SANDISK&PROD_ULTRA&REV_1.00\5"));
        assert_eq!(output(r"SWD\MMDEVAPI\{0.0.0.00000000}.{7F99}"), Some("{7F99}"));
        assert_eq!((output(r"SWD\MMDEVAPI\{0.0.1.00000000}.{7F99}"), output("SWD")), (None, None));
        // A reader stays a device of its own, and does not pass for a drive.
        let f = gather(vec![node(1, r"USB\VID_1\5", "USB", "Reader"), node(1, r"USBSTOR\DISK&VEN_GENERIC-&PROD_SD/MMC\5", "DiskDrive", "")]);
        assert_eq!(classify(&f[0].2, None).0, Kind::Generic);
        // No card has the number of the socket.
        assert!(!(CARD..=CARD + u32::MAX as u128).contains(&JACK));
    }

    #[test]
    fn empty_names_are_seen() {
        assert!(says_nothing("USB Receiver") && says_nothing(" ") && !says_nothing("Kraken V3"));
    }

    #[test]
    fn this_pc_can_be_asked() {
        // Whatever is plugged in: it must answer without failing, and never name the PC itself.
        assert!(!present().is_empty());
        assert!(plugged().iter().all(|p| p.container != INTERNAL.to_u128()));
        batteries();
    }
}
