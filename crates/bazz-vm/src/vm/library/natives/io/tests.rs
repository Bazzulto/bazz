//! The table of spec chapter 16, for the failures that a test cannot
//! cause on any machine: each error of the system, and what it becomes.

use std::io::{Error, ErrorKind};

use super::{describe, extension_start, lines_of, Failure};

fn message(error: Error) -> String {
    match describe(&error, "\"p\"") {
        Failure::Io(message) => message,
        Failure::Missing => "missing".into(),
    }
}

#[test]
fn each_failure_of_the_system_has_its_message() {
    let rows = [
        (ErrorKind::NotFound, "missing"),
        (ErrorKind::AlreadyExists, "\"p\" already exists"),
        (ErrorKind::IsADirectory, "\"p\" is a directory"),
        (ErrorKind::NotADirectory, "\"p\" is not a directory"),
        (ErrorKind::DirectoryNotEmpty, "\"p\" is not empty"),
        (ErrorKind::PermissionDenied, "access to \"p\" is denied"),
        (
            ErrorKind::StorageFull,
            "there is no space left to write \"p\"",
        ),
        (
            ErrorKind::ReadOnlyFilesystem,
            "\"p\" is on a read-only file system",
        ),
        (ErrorKind::InvalidFilename, "the name \"p\" is too long"),
        (ErrorKind::ResourceBusy, "\"p\" is in use"),
        (ErrorKind::ExecutableFileBusy, "\"p\" is in use"),
    ];
    for (kind, expected) in rows {
        assert_eq!(message(Error::from(kind)), expected, "{kind:?}");
    }
}

#[test]
fn too_many_open_files_and_unknown_errors() {
    assert_eq!(
        message(Error::from_raw_os_error(24)),
        "too many files are open"
    );
    assert_eq!(
        message(Error::from_raw_os_error(23)),
        "too many files are open"
    );
    // Interrupted by a signal: no row of its own.
    assert_eq!(
        message(Error::from_raw_os_error(4)),
        "the system reports error 4 for \"p\""
    );
}

#[test]
fn lines_drop_their_endings_and_the_empty_last_one() {
    assert_eq!(lines_of(""), Vec::<String>::new());
    assert_eq!(lines_of("a\n"), ["a"]);
    assert_eq!(lines_of("a\r\nb"), ["a", "b"]);
    assert_eq!(lines_of("a\n\n"), ["a", ""]);
    assert_eq!(lines_of("a\r"), ["a\r"]);
}

#[test]
fn an_extension_starts_at_a_dot_that_is_neither_first_nor_last() {
    assert_eq!(extension_start("a.md"), Some(1));
    assert_eq!(extension_start(".profile"), None);
    assert_eq!(extension_start("a."), None);
    assert_eq!(extension_start("a"), None);
}
