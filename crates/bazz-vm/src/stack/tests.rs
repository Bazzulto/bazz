//! Tests for `stack.rs`: reading each source of the stack size, and the
//! size this machine gives.

use super::*;

#[test]
fn the_soft_limit_is_read_from_proc_self_limits() {
    let limits = "Limit                     Soft Limit           Hard Limit           Units\nMax cpu time              unlimited            unlimited            seconds\nMax stack size            8388608              unlimited            bytes\n";
    assert_eq!(parse_proc_limits(limits), Some(Limit::Bytes(8_388_608)));
    let unlimited = "Max stack size            unlimited            unlimited            bytes\n";
    assert_eq!(parse_proc_limits(unlimited), Some(Limit::Unlimited));
    assert_eq!(parse_proc_limits("Max cpu time  1  1  seconds\n"), None);
}

#[test]
fn ulimit_answers_in_kib() {
    assert_eq!(parse_ulimit("8176\n"), Some(Limit::Bytes(8176 * 1024)));
    assert_eq!(parse_ulimit("unlimited\n"), Some(Limit::Unlimited));
    assert_eq!(parse_ulimit("sh: ulimit: bad\n"), None);
}

#[test]
fn meminfo_gives_the_total_in_kib() {
    let info = "MemTotal:       16314476 kB\nMemFree:         1234 kB\n";
    assert_eq!(parse_meminfo(info), Some(16_314_476 * 1024));
    assert_eq!(parse_meminfo("MemFree: 1 kB\n"), None);
}

#[test]
fn the_reserve_is_a_share_of_the_stack() {
    let stack = Stack {
        bytes: 8 * 1024 * 1024,
        source: Source::StackLimit,
    };
    assert_eq!(stack.reserve(), 1024 * 1024);
    assert_eq!(stack.limit(), 7 * 1024 * 1024);
}

#[test]
fn this_machine_gives_a_stack() {
    // Whatever the source, the size is a real stack: more than a page.
    let stack = program_stack();
    assert!(stack.bytes > 64 * 1024, "{stack:?}");
}
