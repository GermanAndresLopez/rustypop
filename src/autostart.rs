//! Starting with Windows: a value in the user's Run key, there only when the user asked for it.

use crate::registry;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Windows remembers that the user switched a Run entry off in its own settings.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
pub const NAME: &str = "RustyPop";

/// Removes our entry and checks that it is gone.
pub fn remove(name: &str) -> bool {
    for key in [RUN, APPROVED] {
        if let Err(e) = registry::remove(key, name) {
            log::warn!("the startup entry was not removed: {e}");
        }
    }
    !registry::exists(RUN, name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
    use windows::core::HSTRING;

    #[test]
    fn removing_twice_is_fine() {
        // A name of its own, so that a real entry on this PC is not touched.
        let name = format!("RustyPopTest{}", std::process::id());
        let data = [0u16];
        // SAFETY: `data` is a valid, empty, terminated string of two bytes.
        let set = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(RUN), &HSTRING::from(&name), REG_SZ.0, Some(data.as_ptr().cast()), 2) };
        assert!(set.is_ok() && registry::exists(RUN, &name));
        assert!(remove(&name));
        assert!(!registry::exists(RUN, &name));
        assert!(remove(&name));
    }
}
