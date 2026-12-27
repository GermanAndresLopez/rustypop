//! Starting with Windows: a value in the user's Run key, there only when the user asked for it.

use crate::registry;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Windows remembers that the user switched a Run entry off in its own settings.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const NAME: &str = "RustyPop";

/// The entry's name. With a data folder of its own (`RUSTYPOP_DATA_DIR`) it is another program that is tried out: it leaves the user's
/// entry alone.
pub fn name() -> &'static str {
    if std::env::var_os("RUSTYPOP_DATA_DIR").is_some() { "RustyPop (test)" } else { NAME }
}

/// Whether Windows will start us: our entry is there and the user has not switched it off in Windows' settings.
pub fn is_on(name: &str) -> bool {
    // An odd first byte means "off".
    registry::exists(RUN, name) && registry::first_byte(APPROVED, name).is_none_or(|b| b % 2 == 0)
}

/// Writes our entry. What Windows remembered about an older one is forgotten: the user has just decided anew.
pub fn add(name: &str) -> std::io::Result<()> {
    let program = std::env::current_exe()?;
    registry::remove(APPROVED, name).and_then(|()| registry::write(RUN, name, &format!("\"{}\" --startup", program.display()))).map_err(std::io::Error::other)
}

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

    #[test]
    fn removing_twice_is_fine() {
        // A name of its own, so that a real entry on this PC is not touched.
        let name = format!("RustyPopTest{}", std::process::id());
        add(&name).unwrap();
        assert!(is_on(&name));
        assert!(remove(&name));
        assert!(!is_on(&name));
        assert!(remove(&name));
    }
}
