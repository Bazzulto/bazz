//! Tests of how the local time zone is found.

use std::sync::Mutex;

use super::{find_local, find_zone};

/// Tests that set `TZ` take turns: it is one variable for the whole process.
static ENVIRONMENT: Mutex<()> = Mutex::new(());

fn offset_with(tz: Option<&str>) -> i64 {
    let _turn = ENVIRONMENT.lock().unwrap_or_else(|e| e.into_inner());
    match tz {
        Some(value) => std::env::set_var("TZ", value),
        None => std::env::remove_var("TZ"),
    }
    let (_, zone) = find_local();
    zone.at(1_800_000_000).offset
}

#[test]
fn tz_decides_the_local_zone() {
    assert_eq!(offset_with(Some("")), 0);
    assert_eq!(offset_with(Some("UTC")), 0);
    assert_eq!(offset_with(Some("UTC0")), 0);
    assert_eq!(offset_with(Some("JST-9")), 9 * 3600);
    // A `:` at the start is skipped, as POSIX allows.
    assert_eq!(offset_with(Some(":JST-9")), 9 * 3600);
}

#[test]
fn a_tz_that_names_no_zone_falls_back_to_the_machine() {
    let with_nonsense = offset_with(Some("Mars/Base"));
    let without = offset_with(None);
    assert_eq!(with_nonsense, without);
}

#[test]
fn an_id_that_leaves_the_zone_folder_is_not_a_zone() {
    assert!(find_zone("../../etc/passwd").is_none());
    assert!(find_zone("/etc/localtime").is_none());
    assert!(find_zone("").is_none());
    assert!(find_zone("UTC").is_some());
}
