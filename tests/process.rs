//! The program as a process: one instance, unknown arguments, a hot change of the look, and `--uninstall` twice.
//! One test, because all of it is about the one instance a session can have.

use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

fn rustypop(dir: &Path, args: &[&str]) -> Child {
    Command::new(env!("CARGO_BIN_EXE_rustypop"))
        .args(args)
        .env("RUSTYPOP_DATA_DIR", dir)
        .env("RUSTYFILES_LOOK", dir.join("look.json"))
        .spawn()
        .unwrap()
}

/// The exit code, or `None` when it still runs after `secs`.
fn end(child: &mut Child, secs: u64) -> Option<i32> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(secs) {
        if let Some(s) = child.try_wait().unwrap() {
            return s.code();
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    None
}

/// Whether it becomes true within 5 seconds.
fn soon(is: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if is() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    false
}

fn log_says(dir: &Path, what: &str) -> bool {
    soon(|| std::fs::read_to_string(dir.join("rustypop.log")).is_ok_and(|s| s.contains(what)))
}

#[test]
fn one_instance_from_start_to_uninstall() {
    let dir = std::env::temp_dir().join(format!("rustypop-process-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("look.json"), r#"{ "version": 1, "theme": "dark", "material": "mica" }"#).unwrap();

    let mut first = rustypop(&dir, &["--theme", "dark", "--lang", "es", "--from-the-future", "7"]);
    assert!(log_says(&dir, "starts (language: es)"));
    // (written a moment after the line in the log)
    assert!(soon(|| dir.join("settings.json").exists()));

    let mut second = rustypop(&dir, &["--settings"]);
    assert_eq!(end(&mut second, 5), Some(0));
    assert!(log_says(&dir, "asked to open the settings"));
    assert_eq!(first.try_wait().unwrap(), None, "the first instance keeps running");

    std::fs::write(dir.join("look.tmp"), r#"{ "version": 1, "theme": "light", "material": "solid" }"#).unwrap();
    std::fs::rename(dir.join("look.tmp"), dir.join("look.json")).unwrap();
    assert!(log_says(&dir, "the look changed: Light, Solid"));

    assert_eq!(end(&mut rustypop(&dir, &["--uninstall"]), 10), Some(0));
    assert_eq!(end(&mut first, 1), Some(0), "uninstall ended the running instance");
    assert_eq!(end(&mut rustypop(&dir, &["--uninstall"]), 10), Some(0));
    let _ = std::fs::remove_dir_all(&dir);
}
