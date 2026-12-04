//! What the program needs from the system about terminals and signals:
//! is a stream a terminal, how big is it, and a note that a signal came
//! (spec chapter 23).
//!
//! Entry points: `is_terminal`, `terminal_size`, `install` and `PENDING`.
//!
//! The standard library has none of these, and `bazz` has no dependencies,
//! so the few functions of the C library that do are declared here, as
//! the system's own header would: Rust always links the C library. This
//! is the one place of the runtime that talks to it, and the only
//! `unsafe` code, because calling a C function cannot be checked by the
//! compiler.
//!
//! # A signal handler does almost nothing
//!
//! The system runs the handler in the middle of whatever the program was
//! doing, even in the middle of an allocation. Only a few things are safe
//! there, and writing a number into an atomic is one of them. So the
//! handler writes down the signal in `PENDING`, and the machine looks at
//! it at its safe points (`vm/run.rs`).

use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};

/// The number of the signal that came and nobody has handled, or 0.
pub(crate) static PENDING: AtomicI32 = AtomicI32::new(0);

/// The thread that runs the program, as `pthread_self` names it, once a
/// handler is installed.
#[cfg(unix)]
static TARGET: AtomicUsize = AtomicUsize::new(0);

pub(crate) const SIGINT: i32 = 2;
pub(crate) const SIGTERM: i32 = 15;

/// Is a signal waiting?
pub(crate) fn pending() -> bool {
    PENDING.load(Ordering::Relaxed) != 0
}

#[cfg(unix)]
mod sys {
    use std::os::raw::{c_int, c_ulong};

    extern "C" {
        pub fn signal(signal: c_int, handler: usize) -> usize;
        pub fn siginterrupt(signal: c_int, interrupt: c_int) -> c_int;
        pub fn pthread_self() -> usize;
        pub fn pthread_kill(thread: usize, signal: c_int) -> c_int;
        pub fn isatty(descriptor: c_int) -> c_int;
        pub fn ioctl(descriptor: c_int, request: c_ulong, ...) -> c_int;
    }

    /// `TIOCGWINSZ`: ask a terminal its size. The number differs between
    /// the systems: it is in `<sys/ioctl.h>` of each.
    #[cfg(target_os = "macos")]
    pub const TIOCGWINSZ: c_ulong = 0x4008_7468;
    #[cfg(not(target_os = "macos"))]
    pub const TIOCGWINSZ: c_ulong = 0x5413;

    #[repr(C)]
    #[derive(Default)]
    pub struct WinSize {
        pub rows: u16,
        pub columns: u16,
        pub width: u16,
        pub height: u16,
    }

    pub extern "C" fn on_signal(signal: c_int) {
        super::PENDING.store(signal, std::sync::atomic::Ordering::Relaxed);
        // The system gives a signal to any thread. Only the program's own
        // thread can be woken from a blocked read, so pass it on.
        let target = super::TARGET.load(std::sync::atomic::Ordering::Relaxed);
        // SAFETY: both are async-signal-safe functions of POSIX.
        unsafe {
            if target != 0 && pthread_self() != target {
                pthread_kill(target, signal);
            }
        }
    }
}

/// Whether the descriptor, 0 for the input, 1 for the output and 2 for the
/// error, is a terminal.
pub(crate) fn is_terminal(descriptor: i32) -> bool {
    #[cfg(unix)]
    {
        // SAFETY: `isatty` takes a number and reads nothing of ours.
        unsafe { sys::isatty(descriptor) == 1 }
    }
    #[cfg(not(unix))]
    {
        let _ = descriptor;
        false
    }
}

/// The columns and rows of the first of the output, the error and the
/// input that is a terminal; `None` when none is, or it says zero.
pub(crate) fn terminal_size() -> Option<(i64, i64)> {
    #[cfg(unix)]
    {
        for descriptor in [1, 2, 0] {
            let mut size = sys::WinSize::default();
            // SAFETY: `TIOCGWINSZ` writes a `winsize` into the pointer, and
            // `size` is one, of the same layout.
            let asked = unsafe { sys::ioctl(descriptor, sys::TIOCGWINSZ, &mut size) };
            if asked == 0 {
                return (size.columns > 0 && size.rows > 0)
                    .then_some((size.columns.into(), size.rows.into()));
            }
        }
    }
    None
}

/// Makes `SIGINT` and `SIGTERM` write themselves into `PENDING`, and
/// interrupt a call that waits, such as a read, instead of restarting it:
/// the machine wants to wake up. A system without signals does nothing.
pub(crate) fn install() {
    #[cfg(unix)]
    for number in [SIGINT, SIGTERM] {
        // SAFETY: `pthread_self` reads nothing of ours.
        TARGET.store(unsafe { sys::pthread_self() }, Ordering::Relaxed);
        // SAFETY: `on_signal` only stores into an atomic, which a signal
        // handler may do.
        unsafe {
            sys::signal(number, sys::on_signal as *const () as usize);
            sys::siginterrupt(number, 1);
        }
    }
}
