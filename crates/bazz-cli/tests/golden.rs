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

/// The diagnostic codes the compiler reports today: the lexer, the parser,
/// and every phase of the checker. A code of a stage still to come would
/// be left out of this list, and the programs that expect it skipped.
const IMPLEMENTED: &[&str] = &[
    "E0001", "E0002", "E0003", "E0004", "E0005", "E0006", "E0007", "E0008", "E0010", "E0011",
    "E0012", "E0013", "E0014", "E0016", "E0017", "E0018", "E0020", "E0021", "E0022", "E0023",
    "E0024", "E0025", "E0026", "E0030", "E0031", "E0032", "E0033", "E0034", "E0035", "E0036",
    "E0037", "E0038", "E0039", "E0040", "E0041", "E0042", "E0043", "E0044", "E0045", "E0046",
    "E0047", "E0048", "E0049", "E0050", "E0051", "E0052", "E0053", "E0054", "E0055", "E0056",
    "E0057", "E0058", "E0059", "E0060", "E0061", "E0062", "E0063", "E0064", "E0065", "E0066",
    "E0068", "E0069", "E0070", "E0071", "E0072", "E0073", "E0074", "E0075", "E0076", "E0077",
    "E0078", "E0079", "E0080", "E0081", "E0082", "E0083", "E0084", "E0085", "E0086", "W0001",
    "W0002", "W0003", "W0004", "W0005", "W0006", "W0007", "W0008", "W0009", "W0010", "W0011",
    "W0012", "W0013",
];

/// Runs `bazz <command> <file>` from inside tests/golden/, so diagnostics
/// print the bare file name, exactly as the .err files spell it.
fn bazz(command: &str, program: &Path) -> std::process::Output {
    let file_name = program.file_name().unwrap().to_str().unwrap();
    // A folder of its own for the programs that write files, so two tests
    // running the same program never meet in it.
    let scratch =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("golden-{command}-{file_name}"));
    let mut bazz = Command::new(env!("CARGO_BIN_EXE_bazz"));
    bazz.env("BAZZ_SCRATCH", scratch)
        .args([command, file_name])
        .current_dir(golden_directory());
    // A program that reads its standard input gets `NN-name.in`, if any.
    if let Ok(input) = fs::File::open(program.with_extension("in")) {
        bazz.stdin(input);
    }
    bazz.output().expect("the bazz binary starts")
}

/// The diagnostics of a stderr text, one block each. Diagnostics are
/// separated by a blank line and have none inside.
fn blocks(stderr: &str) -> Vec<String> {
    stderr
        .split("\n\n")
        .filter(|block| !block.trim().is_empty())
        .map(|block| format!("{}\n", block.trim_end()))
        .collect()
}

/// The code of a diagnostic block, such as `E0010`, or `None` for anything
/// else, such as an uncaught exception.
fn code(block: &str) -> Option<&str> {
    let start = block.find('[')? + 1;
    let end = block.find(']')?;
    let headline_is_diagnostic = block.starts_with("error[") || block.starts_with("warning[");
    headline_is_diagnostic.then(|| &block[start..end])
}

/// A golden file with a typo in its name is caught here, instead of being
/// silently skipped.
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

/// `bazz check` prints, for every golden program, exactly the diagnostics
/// of its `.err` whose codes are implemented, in the same order: no false
/// alarm, and no implemented mistake missed. The checker is built in
/// phases, so a code of a later phase is left out of the comparison. A
/// program without `.err`, or whose `.err` is an uncaught exception or a
/// fatal error, must get none.
#[test]
fn bazz_check_reports_exactly_the_implemented_diagnostics() {
    let mut failures = Vec::new();
    for program in golden_programs() {
        let output = bazz("check", &program);
        let expected: Vec<String> = blocks(&read_or_empty(&program.with_extension("err")))
            .into_iter()
            .filter(|block| code(block).is_some_and(|code| IMPLEMENTED.contains(&code)))
            .collect();
        let found = blocks(&String::from_utf8_lossy(&output.stderr));
        if found != expected {
            failures.push(format!(
                "{}\n--- expected\n{}--- got\n{}",
                program.display(),
                expected.concat(),
                found.concat()
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// The programs that only fail to compile, with mistakes the compiler
/// already finds, run now: stderr must be exactly their `.err`.
#[test]
fn programs_with_implemented_errors_fail_with_exactly_their_err() {
    let mut checked = 0;
    for program in golden_programs() {
        let expected_stderr = read_or_empty(&program.with_extension("err"));
        let prints_nothing = read_or_empty(&program.with_extension("out")).is_empty();
        let all_implemented = blocks(&expected_stderr)
            .iter()
            .all(|block| code(block).is_some_and(|code| IMPLEMENTED.contains(&code)));
        if expected_stderr.is_empty() || !prints_nothing || !all_implemented {
            continue;
        }
        checked += 1;
        let output = bazz("run", &program);
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            expected_stderr,
            "{}",
            program.display()
        );
        assert!(output.stdout.is_empty(), "{}", program.display());
        assert!(!output.status.success(), "{}", program.display());
    }
    assert!(checked > 0, "no golden program is checkable yet");
}

/// `--release` changes how a program runs, not what the checker finds:
/// `bazz check --release` prints exactly what `bazz check` prints.
#[test]
fn the_release_flag_does_not_change_what_check_reports() {
    let program = golden_directory().join("11-feature-checks.bazz");
    let debug = bazz("check", &program);
    let release = Command::new(env!("CARGO_BIN_EXE_bazz"))
        .args(["check", "--release", "11-feature-checks.bazz"])
        .current_dir(golden_directory())
        .output()
        .expect("the bazz binary starts");
    assert_eq!(release.stderr, debug.stderr);
    assert_eq!(release.status.success(), debug.status.success());
}

/// `--dump-bytecode` prints the bytecode instead of running the program:
/// no output of the program, one unit per piece of code, the script last.
/// The listing itself is tested in bazz-vm (`vm/tests.rs`).
#[test]
fn dump_bytecode_prints_the_listing_instead_of_running() {
    let output = Command::new(env!("CARGO_BIN_EXE_bazz"))
        .args(["run", "--dump-bytecode", "07-lambdas.bazz"])
        .current_dir(golden_directory())
        .output()
        .expect("the bazz binary starts");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    assert!(stdout.starts_with("unit 0: "), "{stdout}");
    assert!(
        stdout.contains("unit 2: MakeCounter (main.bazz)\n"),
        "{stdout}"
    );
    assert!(
        stdout.contains("Call library Console.WriteLine"),
        "{stdout}"
    );
    assert!(!stdout.contains("counter: 1 2 3"), "the program ran");
    let script = stdout.rfind("\nunit ").expect("a unit");
    assert!(
        stdout[script..].contains(": the script (main.bazz)"),
        "{stdout}"
    );
}

/// `bazz --version` prints the one version of the language, its library
/// and the compiler: the workspace's (spec chapter 19, "Versions").
#[test]
fn version_prints_the_workspace_version() {
    let output = Command::new(env!("CARGO_BIN_EXE_bazz"))
        .arg("--version")
        .output()
        .expect("the bazz binary starts");
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!("bazz {}\n", env!("CARGO_PKG_VERSION"))
    );
}

/// Every program, run: stdout, stderr and the exit status must be exactly
/// what its files say. A program whose `.err` expects a diagnostic of a
/// later checker phase is left out until that phase lands, as in the tests
/// above; its other diagnostics are compared by
/// `bazz_check_reports_exactly_the_implemented_diagnostics`.
#[test]
fn golden_programs_produce_the_expected_output() {
    let mut failures = Vec::new();
    let mut ran = 0;
    for program in golden_programs() {
        let file_name = program.file_name().unwrap().to_str().unwrap();
        let expected_stdout = read_or_empty(&program.with_extension("out"));
        let expected_stderr_path = program.with_extension("err");
        let must_fail = expected_stderr_path.exists();
        let expected_stderr = read_or_empty(&expected_stderr_path);
        let later_phase = blocks(&expected_stderr)
            .iter()
            .any(|block| code(block).is_some_and(|code| !IMPLEMENTED.contains(&code)));
        if later_phase {
            continue;
        }
        ran += 1;
        let output = bazz("run", &program);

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
    assert!(ran > 0, "no golden program ran");
}
