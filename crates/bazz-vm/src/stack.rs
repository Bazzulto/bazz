//! How big the stack of the thread that runs a program is, and where that
//! number comes from.
//!
//! Entry point: `program_stack`, which `interpreter::run` asks once per
//! process. docs/05-interpreter.md, "Fatal errors", explains why the
//! interpreter needs the number at all: to stop a deep recursion with "the
//! call stack is full" before the Rust stack overflows.
//!
//! # Where the size comes from
//!
//! Nothing here is a size picked by `bazz`. The stack is as big as the
//! system lets a stack be, found in this order:
//!
//! 1. **The soft stack limit of the process** (`RLIMIT_STACK`, what
//!    `ulimit -s` shows and changes). It is the size the system gives the
//!    stack of a program's first thread, so the program's own thread gets
//!    the same. Rust's standard library has no call for it, so it is read
//!    from `/proc/self/limits` where that file exists (Linux), and
//!    otherwise asked of the POSIX shell, `sh -c "ulimit -s"`, which
//!    answers in KiB.
//! 2. **When the limit is `unlimited`**, a quarter of the physical memory
//!    of the machine: the stack is then bounded only by memory, and the
//!    heap needs the rest. It is read from `/proc/meminfo`, or from
//!    `sysctl -n hw.memsize` (BSD and macOS), or from POSIX `getconf`.
//! 3. **When none of them answers**, the stack Rust gives any new thread:
//!    the `RUST_MIN_STACK` environment variable, which the standard
//!    library reads for the same purpose, or else its documented default,
//!    2 MiB.
//!
//! Every way of asking is in the standard library (`std::fs`,
//! `std::process`), so this stays free of code for one OS: a system that
//! has neither the file nor the commands goes on to the next step.

use std::process::Command;
use std::sync::OnceLock;

/// The size of the stack for the program's thread, in bytes, and how it
/// was found. Asked once: the limits do not change while `bazz` runs.
pub(crate) fn program_stack() -> Stack {
    static STACK: OnceLock<Stack> = OnceLock::new();
    *STACK.get_or_init(find)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stack {
    pub(crate) bytes: usize,
    pub(crate) source: Source,
}

impl Stack {
    /// What a call must leave free of the stack: an eighth of it, room for
    /// the Rust code that runs between two checks (an expression, the
    /// library) and for building the trace of a full stack. A share and
    /// not a number, so a bigger stack keeps the same proportions.
    pub(crate) fn reserve(self) -> usize {
        self.bytes / 8
    }

    /// How far the stack may grow before the call stack is full.
    pub(crate) fn limit(self) -> usize {
        self.bytes - self.reserve()
    }
}

/// Which step of the list at the top of this file gave the size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    StackLimit,
    PhysicalMemory,
    ThreadDefault,
}

/// What a limit says: a number of bytes, or no limit at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Limit {
    Bytes(usize),
    Unlimited,
}

fn find() -> Stack {
    let from = |bytes, source| Stack { bytes, source };
    match stack_limit() {
        Some(Limit::Bytes(bytes)) => from(bytes, Source::StackLimit),
        Some(Limit::Unlimited) => match physical_memory() {
            Some(memory) => from(memory / 4, Source::PhysicalMemory),
            None => from(thread_default(), Source::ThreadDefault),
        },
        None => from(thread_default(), Source::ThreadDefault),
    }
}

/// The soft `RLIMIT_STACK` of this process.
fn stack_limit() -> Option<Limit> {
    if let Ok(limits) = std::fs::read_to_string("/proc/self/limits") {
        return parse_proc_limits(&limits);
    }
    parse_ulimit(&run("sh", &["-c", "ulimit -s"])?)
}

/// The line `Max stack size  8388608  unlimited  bytes` of
/// `/proc/self/limits`: its first number is the soft limit.
fn parse_proc_limits(limits: &str) -> Option<Limit> {
    let line = limits
        .lines()
        .find(|line| line.starts_with("Max stack size"))?;
    let soft = line["Max stack size".len()..].split_whitespace().next()?;
    match soft {
        "unlimited" => Some(Limit::Unlimited),
        bytes => bytes.parse().ok().map(Limit::Bytes),
    }
}

/// What `ulimit -s` prints: KiB, or `unlimited`.
fn parse_ulimit(answer: &str) -> Option<Limit> {
    match answer.trim() {
        "unlimited" => Some(Limit::Unlimited),
        kib => kib
            .parse::<usize>()
            .ok()
            .and_then(|kib| kib.checked_mul(1024))
            .map(Limit::Bytes),
    }
}

/// The physical memory of the machine, in bytes.
fn physical_memory() -> Option<usize> {
    if let Ok(info) = std::fs::read_to_string("/proc/meminfo") {
        return parse_meminfo(&info);
    }
    if let Some(bytes) =
        run("sysctl", &["-n", "hw.memsize"]).and_then(|out| out.trim().parse().ok())
    {
        return Some(bytes);
    }
    let pages: usize = run("getconf", &["_PHYS_PAGES"])?.trim().parse().ok()?;
    let size: usize = run("getconf", &["PAGESIZE"])?.trim().parse().ok()?;
    pages.checked_mul(size)
}

/// The line `MemTotal:  16314476 kB` of `/proc/meminfo`.
fn parse_meminfo(info: &str) -> Option<usize> {
    let line = info.lines().find(|line| line.starts_with("MemTotal:"))?;
    let kib: usize = line.split_whitespace().nth(1)?.parse().ok()?;
    kib.checked_mul(1024)
}

/// The stack the standard library gives a new thread: `RUST_MIN_STACK`,
/// or its documented default of 2 MiB.
fn thread_default() -> usize {
    std::env::var("RUST_MIN_STACK")
        .ok()
        .and_then(|bytes| bytes.parse().ok())
        .unwrap_or(2 * 1024 * 1024)
}

/// The standard output of a command, when it runs and succeeds.
fn run(program: &str, arguments: &[&str]) -> Option<String> {
    let output = Command::new(program).args(arguments).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests;
