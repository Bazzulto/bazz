//! Bytecode files: a program written and read back runs exactly as the
//! program compiled in memory, the same program gives the same bytes, and
//! a damaged or foreign file gives an error, never a crash.

use std::fs;
use std::path::Path;

use bazz_check::{check, CheckResult, SourceFile, MAIN};

use super::{checksum, compile_to_bytecode, Bytecode, BAZZ_VERSION, MAGIC};
use crate::vm::{run, Options};

fn checked(source: &str) -> CheckResult {
    check(&[SourceFile {
        path: MAIN.to_string(),
        source: source.to_string(),
    }])
}

fn bytes_of(source: &str, options: Options) -> Vec<u8> {
    let mut result = checked(source);
    assert!(!result.has_errors());
    let names = vec![MAIN.to_string()];
    compile_to_bytecode(&mut result.program, &result.files, &names, options).expect("compiled")
}

/// What `source` prints, and the failure text, run straight from the
/// checker.
fn run_directly(source: &str, options: Options) -> (Vec<u8>, Option<String>) {
    let mut result = checked(source);
    let mut out = Vec::new();
    let outcome = run(&mut result.program, &result.files, &mut out, options);
    let names = vec![MAIN.to_string()];
    let failure = outcome
        .err()
        .map(|failure| failure.render(&[source], &names));
    (out, failure)
}

/// The same, written to bytes and loaded back first.
fn run_from_bytes(bytes: &[u8]) -> (Vec<u8>, Option<String>) {
    let loaded = Bytecode::load(bytes).expect("a whole file");
    let mut out = Vec::new();
    let failure = loaded.run(&mut out).err();
    (out, failure)
}

const SAMPLE: &str = "class Box<T> {\n  public readonly item: T\n  public new(item: T) { this.item = item }\n}\nvar boxes = [new Box<Int>(1), new Box<Int>(2)]\nConsole.WriteLine(boxes.Map(b => b.item * 1.5))\nvar xs = [1]\nConsole.WriteLine(xs[3])\n";

/// Every golden program that checks without errors prints, from its
/// bytecode, byte for byte what it prints when compiled in memory, and
/// fails with the same text, in a debug and in a release build.
#[test]
fn every_golden_program_runs_the_same_from_its_bytecode() {
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let mut ran = 0;
    for entry in fs::read_dir(golden).expect("tests/golden/ exists") {
        let path = entry.expect("an entry").path();
        if path.extension().is_none_or(|extension| extension != "bazz") {
            continue;
        }
        let source = fs::read_to_string(&path).expect("readable");
        if checked(&source).has_errors() {
            continue;
        }
        for options in [Options { release: false }, Options { release: true }] {
            let bytes = bytes_of(&source, options);
            assert_eq!(
                run_from_bytes(&bytes),
                run_directly(&source, options),
                "{}",
                path.display()
            );
        }
        ran += 1;
    }
    assert!(ran > 10, "only {ran} golden programs ran");
}

#[test]
fn the_same_program_gives_the_same_bytes() {
    let first = bytes_of(SAMPLE, Options::default());
    let second = bytes_of(SAMPLE, Options::default());
    assert_eq!(first, second);
    assert!(first.starts_with(MAGIC));
}

#[test]
fn a_failure_from_bytecode_has_its_stack_trace() {
    let (out, failure) = run_from_bytes(&bytes_of(SAMPLE, Options::default()));
    assert_eq!(String::from_utf8(out).unwrap(), "[1.5, 3.0]\n");
    assert_eq!(
        failure.as_deref(),
        Some("uncaught IndexError: index 3 is outside the list, whose length is 1\n  at the script (main.bazz:8:19)\n")
    );
}

fn load_error(bytes: &[u8]) -> String {
    match Bytecode::load(bytes) {
        Ok(_) => panic!("the damaged file loaded"),
        Err(message) => message,
    }
}

/// Where the body starts: after the magic, the format version, the bazz
/// version (its length and text), the body length and the checksum.
fn body_start() -> usize {
    MAGIC.len() + 4 + 8 + BAZZ_VERSION.len() + 8 + 8
}

#[test]
fn a_file_that_is_not_bytecode_is_named_so() {
    assert_eq!(load_error(b""), "it is not a Bazz bytecode file");
    assert_eq!(
        load_error(b"#!/bin/sh\necho hello\n"),
        "it is not a Bazz bytecode file"
    );
}

#[test]
fn a_file_of_another_version_is_refused() {
    let mut bytes = bytes_of(SAMPLE, Options::default());
    bytes[MAGIC.len()] = 9;
    assert_eq!(
        load_error(&bytes),
        "it has format version 9, and this bazz reads version 1"
    );

    let mut bytes = bytes_of(SAMPLE, Options::default());
    let version = MAGIC.len() + 4 + 8;
    bytes[version] = b'7';
    let message = load_error(&bytes);
    assert!(
        message.starts_with("it was built by bazz 7")
            && message.ends_with("build it again with this bazz"),
        "{message}"
    );
}

#[test]
fn a_damaged_body_fails_its_checksum() {
    let mut bytes = bytes_of(SAMPLE, Options::default());
    let last = bytes.len() - 1;
    bytes[last] ^= 0x40;
    assert_eq!(
        load_error(&bytes),
        "it is damaged: its checksum does not match its contents"
    );
}

/// A file cut short anywhere gives an error, never a crash.
#[test]
fn a_file_cut_anywhere_gives_an_error() {
    let bytes = bytes_of(SAMPLE, Options::default());
    for length in 0..bytes.len() {
        assert!(Bytecode::load(&bytes[..length]).is_err(), "cut at {length}");
    }
}

/// A body whose checksum is right but whose contents the reader does not
/// understand still gives an error that says where: here, a section tag
/// changed and the checksum written again to match.
#[test]
fn a_damaged_section_is_named() {
    let mut bytes = bytes_of(SAMPLE, Options::default());
    let start = body_start();
    bytes[start..start + 4].copy_from_slice(b"XXXX");
    let sum = checksum(&bytes[start..]);
    bytes[start - 8..start].copy_from_slice(&sum.to_le_bytes());
    assert_eq!(
        load_error(&bytes),
        "it is damaged: the section FILE is missing"
    );

    // The first thing in the CODE section is the number of units: make it
    // far more than the section holds.
    let mut bytes = bytes_of(SAMPLE, Options::default());
    let code = find(&bytes, b"CODE") + 4 + 8;
    bytes[code..code + 8].copy_from_slice(&u64::MAX.to_le_bytes());
    let sum = checksum(&bytes[start..]);
    bytes[start - 8..start].copy_from_slice(&sum.to_le_bytes());
    let message = load_error(&bytes);
    assert!(
        message.starts_with("it is damaged: in the section CODE, it holds a count of"),
        "{message}"
    );
}

fn find(bytes: &[u8], needle: &[u8]) -> usize {
    bytes
        .windows(needle.len())
        .rposition(|window| window == needle)
        .expect("found")
}
