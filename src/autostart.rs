//! Starting with Windows: a value in the user's Run key, there only when the user asked for it.

use std::path::Path;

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
    registry::remove(APPROVED, name).and_then(|()| registry::write(RUN, name, &command(&program))).map_err(std::io::Error::other)
}

fn command(program: &Path) -> String {
    format!("\"{}\" --startup", program.display())
}

/// rustyfiles puts each version into a folder of its own: after an update our entry still names the older one. It is made to name this
/// program. Without an entry nothing is written, and one that is switched off in Windows' settings stays off.
pub fn follow(name: &str) {
    let (Some(entry), Ok(program)) = (registry::text(RUN, name), std::env::current_exe()) else { return };
    if is_older(&entry, &program, Path::exists) {
        match registry::write(RUN, name, &command(&program)) {
            Ok(()) => log::info!("the startup entry names this version now"),
            Err(e) => log::warn!("the startup entry still names an older version: {e}"),
        }
    }
}

/// Whether the entry names another version of `program`, in the folder beside its own, or a program that is gone.
fn is_older(entry: &str, program: &Path, there: impl Fn(&Path) -> bool) -> bool {
    let Some(named) = entry.strip_prefix('"').and_then(|e| e.split('"').next()).map(Path::new) else { return false };
    let version = |p: &Path| p.parent().and_then(|d| d.file_name()).is_some_and(|n| n.to_string_lossy().starts_with(|c: char| c.is_ascii_digit()));
    let home = |p: &Path| p.ancestors().nth(2).map(Path::to_path_buf);
    named != program && (!there(named) || version(named) && version(program) && home(named) == home(program))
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
    fn the_entry_follows_an_update_and_nothing_else() {
        let new = Path::new(r"C:\a\rustypop\0.1.1\rustypop.exe");
        let of = |entry: &str, there: bool| is_older(entry, new, |_| there);
        assert!(of(r#""C:\a\rustypop\0.1.0\rustypop.exe" --startup"#, true));
        assert!(of(r#""D:\gone\rustypop.exe" --startup"#, false));
        assert!(!of(r#""C:\a\rustypop\0.1.1\rustypop.exe" --startup"#, true));
        // A copy the user keeps elsewhere stays the one that starts.
        assert!(!of(r#""D:\mine\rustypop.exe" --startup"#, true) && !of("something else", false));
    }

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
