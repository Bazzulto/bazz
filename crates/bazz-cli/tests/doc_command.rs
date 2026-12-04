//! `bazz doc` from the command line: the arguments it takes, the pages it
//! writes, and its exit status. What the pages say is tested in
//! `src/doc/tests.rs`.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn bazz(arguments: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_bazz"))
        .args(arguments)
        .output()
        .expect("the bazz binary starts")
}

/// A fresh folder for the pages of one test.
fn out_folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("bazz-doc-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    folder
}

#[test]
fn the_library_pages_are_written_one_per_type() {
    let out = out_folder("library");
    let output = bazz(&["doc", "--library", "--out", out.to_str().unwrap()]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let string = fs::read_to_string(out.join("bazzulto/string.md")).expect("the page of String");
    assert!(string.starts_with("---\ntitle: \"String\"\n"), "{string}");
    let index = fs::read_to_string(out.join("bazzulto/index.md")).expect("the index");
    assert!(index.contains("[String](./string.md)"), "{index}");
    let (errors, classes) = (
        index.find("## Errors").expect("Errors"),
        index.find("## Classes").expect("Classes"),
    );
    let argument_error = index.find("[ArgumentError]").expect("ArgumentError");
    assert!(
        errors < argument_error && argument_error < classes,
        "{index}"
    );
    assert!(index.find("[String]").unwrap() > classes, "{index}");
    let _ = fs::remove_dir_all(out);
}

#[test]
fn a_program_gets_its_pages() {
    let out = out_folder("program");
    let input = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/doc/input");
    let output = bazz(&["doc", input, "--out", out.to_str().unwrap()]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(out.join("shapes/circle.md").is_file());
    assert!(out.join("index.md").is_file());
    let _ = fs::remove_dir_all(out);
}

#[test]
fn the_library_examples_compile() {
    let output = bazz(&["doc", "--check", "--library"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn doc_without_a_program_or_a_folder_is_a_usage_error() {
    assert_eq!(bazz(&["doc", "--library"]).status.code(), Some(2));
    assert_eq!(bazz(&["doc", "--out", "x"]).status.code(), Some(2));
}
