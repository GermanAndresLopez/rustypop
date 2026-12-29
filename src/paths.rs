//! Where RustyPop keeps its own files: never in the installation folder, which an update replaces.

use std::path::PathBuf;

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{FOLDERID_Downloads, KF_FLAG_DEFAULT, SHGetKnownFolderPath};

/// `%APPDATA%\rustypop`. `RUSTYPOP_DATA_DIR` points somewhere else, for tests.
pub fn data_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("RUSTYPOP_DATA_DIR").filter(|d| !d.is_empty()) {
        return Some(dir.into());
    }
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("rustypop"))
}

/// The user's Downloads, wherever they have put it.
pub fn downloads() -> Option<PathBuf> {
    // SAFETY: Windows gives a terminated string that is ours to free, once, after it was copied.
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let copy = path.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(path.0.cast()));
        copy
    }
}
