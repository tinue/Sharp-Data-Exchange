//! Ctrl-C as a request to end in order, for a command that has files open. A second one ends
//! the program at once, as usual.

use std::sync::atomic::{AtomicBool, Ordering};

static ASKED: AtomicBool = AtomicBool::new(false);

/// Whether Ctrl-C has been pressed since [`watch`].
pub fn asked() -> bool {
    ASKED.load(Ordering::Relaxed)
}

/// Ctrl-C ends the program at once again, as before [`watch`].
#[cfg(unix)]
pub fn unwatch() {
    for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        // SAFETY: back to the default.
        unsafe { libc::signal(signal, libc::SIG_DFL) };
    }
}

/// From now on the first Ctrl-C is only noted.
#[cfg(unix)]
pub fn watch() {
    extern "C" fn note(signal: libc::c_int) {
        ASKED.store(true, Ordering::Relaxed);
        // SAFETY: signal() may be called in a signal handler.
        unsafe { libc::signal(signal, libc::SIG_DFL) };
    }
    for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        // SAFETY: the handler only stores a flag and calls signal().
        unsafe { libc::signal(signal, note as extern "C" fn(libc::c_int) as libc::sighandler_t) };
    }
}

#[cfg(windows)]
pub fn watch() {
    // SAFETY: the handler only stores a flag.
    unsafe { SetConsoleCtrlHandler(Some(note), 1) };
}

/// Ctrl-C ends the program at once again, as before [`watch`].
#[cfg(windows)]
pub fn unwatch() {
    // SAFETY: takes away the handler of `watch`.
    unsafe { SetConsoleCtrlHandler(Some(note), 0) };
}

#[cfg(windows)]
type Handler = unsafe extern "system" fn(u32) -> i32;

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn SetConsoleCtrlHandler(handler: Option<Handler>, add: i32) -> i32;
}

/// 1: dealt with; 0: the usual end of the program.
#[cfg(windows)]
unsafe extern "system" fn note(_: u32) -> i32 {
    i32::from(!ASKED.swap(true, Ordering::Relaxed))
}

#[cfg(not(any(unix, windows)))]
pub fn watch() {}

#[cfg(not(any(unix, windows)))]
pub fn unwatch() {}
