//! Golden tests: run every program in tests/golden/ and compare its output.
//!
//! The format is explained in tests/README.md. In short: `NN-name.bazz` is
//! the program, `NN-name.out` is the exact stdout, and `NN-name.err`, when it
//! exists, is the exact stderr of a program that must fail.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn golden_directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden")
}

/// Every `.bazz` file in tests/golden/, sorted by name.
fn golden_programs() -> Vec<PathBuf> {
    let mut programs: Vec<PathBuf> = fs::read_dir(golden_directory())
        .expect("tests/golden/ exists")
        .map(|entry| entry.expect("readable directory entry").path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "bazz")
        })
        .collect();
    programs.sort();
    programs
}

fn read_or_empty(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// Runs now, before the interpreter exists, so a golden file with a typo in
/// its name is caught early instead of being silently skipped later.
#[test]
fn every_golden_program_has_an_expected_stdout() {
    let programs = golden_programs();
    assert!(!programs.is_empty(), "no .bazz files in tests/golden/");
    for program in programs {
        let expected_stdout = program.with_extension("out");
        assert!(
            expected_stdout.exists(),
            "{} has no {}",
            program.display(),
            expected_stdout.display()
        );
    }
}

// TODO(vm): remove #[ignore] once `bazz run` runs programs.
#[test]
#[ignore = "bazz run is not implemented yet"]
fn golden_programs_produce_the_expected_output() {
    let mut failures = Vec::new();
    for program in golden_programs() {
        let file_name = program.file_name().unwrap().to_str().unwrap();
        // Run from inside tests/golden/ so diagnostics print the bare file
        // name, exactly as the .err files spell it.
        let output = Command::new(env!("CARGO_BIN_EXE_bazz"))
            .args(["run", file_name])
            .current_dir(golden_directory())
            .output()
            .expect("the bazz binary starts");

        let expected_stdout = read_or_empty(&program.with_extension("out"));
        let expected_stderr_path = program.with_extension("err");
        let must_fail = expected_stderr_path.exists();
        let expected_stderr = read_or_empty(&expected_stderr_path);

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stdout != expected_stdout {
            failures.push(format!(
                "{file_name}: stdout differs\n--- expected\n{expected_stdout}--- got\n{stdout}"
            ));
        }
        if stderr != expected_stderr {
            failures.push(format!(
                "{file_name}: stderr differs\n--- expected\n{expected_stderr}--- got\n{stderr}"
            ));
        }
        if output.status.success() == must_fail {
            failures.push(format!(
                "{file_name}: expected {}, got {}",
                if must_fail { "a failure" } else { "success" },
                output.status
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
