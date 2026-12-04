//! The mistakes in the arguments of the processes, end to end, with the
//! class and the message of the table of spec chapter 22. The failures of
//! the system have golden programs (`tests/golden/50-processes.bazz`).

use bazz_check::{check, SourceFile, MAIN};

use crate::heap::Heap;
use crate::vm::{run_keeping_heap, Options};

fn thrown(class: &str, statements: &str) -> String {
    let source = format!(
        "import Bazzulto.Diagnostics\ntry {{\n{statements}\n}} catch (e: {class}) {{\n  Console.WriteLine(e.Message)\n}}\n"
    );
    let mut result = check(&[SourceFile {
        path: MAIN.to_string(),
        source,
    }]);
    assert!(!result.has_errors(), "the program has errors");
    let mut out = Vec::new();
    let (outcome, _) = run_keeping_heap(
        &mut result.program,
        &result.files,
        &mut out,
        Options::default(),
        Heap::new(),
        Vec::new(),
    );
    assert!(outcome.is_ok(), "the program failed");
    String::from_utf8(out).expect("UTF-8 output")
}

#[test]
fn a_negative_timeout_is_an_argument_error() {
    let out = thrown(
        "ArgumentError",
        "var info = new ProcessStartInfo(\"true\")\ninfo.Timeout = Duration.FromSeconds(-1)\nProcess.Run(info)",
    );
    assert_eq!(out, "the duration -00:00:01 is negative\n");
}

#[test]
fn a_variable_that_cannot_be_stored_is_an_argument_error() {
    let out = thrown(
        "ArgumentError",
        "var info = new ProcessStartInfo(\"true\")\ninfo.Environment[\"A=B\"] = \"x\"\nProcess.Run(info)",
    );
    assert_eq!(out, "\"A=B\" cannot name an environment variable\n");
    let out = thrown(
        "ArgumentError",
        "var info = new ProcessStartInfo(\"true\")\ninfo.Environment[\"A\"] = \"x{Char.FromCode(0)}\"\nProcess.Run(info)",
    );
    assert_eq!(
        out,
        "the value of \"A\" holds the character with the code 0\n"
    );
}

#[test]
fn a_program_that_is_missing_is_a_not_found_error() {
    let out = thrown("NotFoundError", "Process.Run(\"no-such-program-zz\", [])");
    assert_eq!(out, "\"no-such-program-zz\" is not found\n");
}

#[test]
fn the_fields_of_the_start_information_read_and_write() {
    let out = thrown(
        "Error",
        "var info = new ProcessStartInfo(\"ls\", [\"-l\"])\ninfo.WorkingDirectory = \"/\"\ninfo.RedirectStandardError = true\nConsole.WriteLine(\"{info.FileName} {info.Arguments} {info.WorkingDirectory} {info.RedirectStandardError} {info.RedirectStandardInput} {info.Timeout}\")",
    );
    assert_eq!(out, "ls [\"-l\"] / true false null\n");
}
