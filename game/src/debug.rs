//! `-debug` mode: a console window (Windows) and a log of everything the game sends and receives.
//!
//! The Windows build is a "windows" program, so no black console window opens next to the game.
//! Started with `-debug` (or `--debug`) it opens one (or uses the console it was started from) and
//! the network lines below are printed there. On Linux and macOS the console is the terminal the
//! game was started from, so only the flag matters.

use std::sync::atomic::{AtomicBool, Ordering};

static ON: AtomicBool = AtomicBool::new(false);

pub fn enabled() -> bool {
    ON.load(Ordering::Relaxed)
}

/// True for `-debug` / `--debug`.
pub fn is_flag(a: &str) -> bool {
    a == "-debug" || a == "--debug"
}

/// Call first thing in `main`. Turns the mode on when the flag is present.
pub fn init(args: &[String]) {
    if args.iter().skip(1).any(|a| is_flag(a)) {
        ON.store(true, Ordering::Relaxed);
        open_console();
        println!("Bus Manager debug mode: network traffic is logged here.");
    }
}

/// Any other line for the `-debug` console.
pub fn line(text: impl AsRef<str>) {
    if enabled() {
        println!("{}", text.as_ref());
    }
}

/// A line for something the game sends (requests, uploads).
pub fn sent(what: impl AsRef<str>) {
    if enabled() {
        println!("[net] sent     {}", what.as_ref());
    }
}

/// A line for something the game receives.
pub fn received(what: impl AsRef<str>) {
    if enabled() {
        println!("[net] received {}", what.as_ref());
    }
}

/// A line for a failed request.
pub fn failed(what: impl AsRef<str>) {
    if enabled() {
        println!("[net] failed   {}", what.as_ref());
    }
}

#[cfg(windows)]
fn open_console() {
    use std::os::windows::io::AsRawHandle;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
        fn AllocConsole() -> i32;
        fn SetStdHandle(std_handle: u32, handle: *mut core::ffi::c_void) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    // SAFETY: plain Win32 console calls with valid arguments; the handle stays open on purpose.
    unsafe {
        if AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
            AllocConsole();
        }
    }
    if let Ok(out) = std::fs::OpenOptions::new().write(true).open("CONOUT$") {
        let h = out.as_raw_handle();
        // SAFETY: `h` is a valid console output handle, leaked below so it is never closed.
        unsafe {
            SetStdHandle(STD_OUTPUT_HANDLE, h as *mut _);
            SetStdHandle(STD_ERROR_HANDLE, h as *mut _);
        }
        std::mem::forget(out);
    }
}

#[cfg(not(windows))]
fn open_console() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flag_names() {
        assert!(is_flag("-debug"));
        assert!(is_flag("--debug"));
        assert!(!is_flag("debug"));
        assert!(!is_flag("city.osm.pbf"));
    }

    #[test]
    fn init_only_with_flag() {
        init(&["busmanager".into(), "city.pbf".into()]);
        assert!(!enabled());
    }
}
