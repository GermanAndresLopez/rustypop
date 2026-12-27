//! Where RustyPop keeps its own files: never in the installation folder, which an update replaces.

use std::path::PathBuf;

/// `%APPDATA%\rustypop`. `RUSTYPOP_DATA_DIR` points somewhere else, for tests.
pub fn data_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("RUSTYPOP_DATA_DIR").filter(|d| !d.is_empty()) {
        return Some(dir.into());
    }
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("rustypop"))
}
