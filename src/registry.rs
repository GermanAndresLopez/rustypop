//! The few registry values we read or remove, all under HKEY_CURRENT_USER.

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_ANY, RRF_RT_REG_DWORD, RegDeleteKeyValueW, RegGetValueW};
use windows::core::{HSTRING, Result};

pub fn dword(key: &str, name: &str) -> Option<u32> {
    let (mut value, mut len) = (0u32, 4u32);
    // SAFETY: the strings outlive the call, and `value` is as large as `len` says.
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_DWORD, None, Some((&raw mut value).cast()), Some(&mut len))
    };
    (r == ERROR_SUCCESS).then_some(value)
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
