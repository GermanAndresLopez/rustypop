//! The few registry values we read, write or remove: all under HKEY_CURRENT_USER, except for the number of Windows, which is only read.

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegSetKeyValueW, RRF_RT_ANY, RRF_RT_REG_DWORD, RegDeleteKeyValueW, RegGetValueW};
use windows::core::{HSTRING, Result, w};

pub fn dword(key: &str, name: &str) -> Option<u32> {
    let (mut value, mut len) = (0u32, 4u32);
    // SAFETY: the strings outlive the call, and `value` is as large as `len` says.
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_DWORD, None, Some((&raw mut value).cast()), Some(&mut len))
    };
    (r == ERROR_SUCCESS).then_some(value)
}

/// A text of at most 1000 characters or so.
pub fn text(key: &str, name: &str) -> Option<String> {
    let (mut value, mut len) = ([0u16; 1024], 2048u32);
    // SAFETY: the strings outlive the call, and `value` has as many bytes as `len` says.
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(value.as_mut_ptr().cast()), Some(&mut len))
    };
    (r == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&value[..value.iter().position(|c| *c == 0).unwrap_or(value.len())]))
}

/// The first byte of a binary value.
pub fn first_byte(key: &str, name: &str) -> Option<u8> {
    let (mut value, mut len) = ([0u8; 64], 64u32);
    // SAFETY: the strings outlive the call, and `value` is as large as `len` says.
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_BINARY, None, Some(value.as_mut_ptr().cast()), Some(&mut len))
    };
    (r == ERROR_SUCCESS && len > 0).then_some(value[0])
}

/// The build of Windows, as "19045".
pub fn windows_build() -> Option<String> {
    let (mut value, mut len) = ([0u16; 16], 32u32);
    // SAFETY: the strings outlive the call, and `value` has as many bytes as `len` says.
    let r = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"), w!("CurrentBuildNumber"), RRF_RT_REG_SZ, None, Some(value.as_mut_ptr().cast()), Some(&mut len))
    };
    (r == ERROR_SUCCESS).then(|| value.iter().take_while(|c| **c != 0).filter_map(|c| char::from_u32(*c as u32)).collect())
}

pub fn write(key: &str, name: &str, text: &str) -> Result<()> {
    let data: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: `data` is a terminated string as long as the size says; the strings outlive the call.
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_SZ.0, Some(data.as_ptr().cast()), size_of_val(&data[..]) as u32) }.ok()
}

pub fn exists(key: &str, name: &str) -> bool {
    // SAFETY: asks only whether the value is there; no buffer is given.
    unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_ANY, None, None, None) == ERROR_SUCCESS }
}

/// Removes a value. One that is not there is already removed.
pub fn remove(key: &str, name: &str) -> Result<()> {
    // SAFETY: the strings outlive the call.
    let r = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name)) };
    if r == ERROR_FILE_NOT_FOUND { Ok(()) } else { r.ok() }
}
