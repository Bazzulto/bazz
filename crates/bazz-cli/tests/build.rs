//! `bazz build`: executables and bytecode files run exactly as `bazz run`
//! runs the source, a damaged one says so, and an executable passes its
//! whole command line to its program.
//!
//! The golden programs and their expected output are those of
//! `golden.rs` (tests/README.md). Built files go in a folder of Cargo's
//! for test files, one name per test, so tests running at once never
//! share a file.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn golden_directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden")
}

fn scratch(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(name)
}

/// Runs `bazz` with these words, from inside tests/golden/, so file names
/// print as the `.err` files spell them.
fn bazz(words: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bazz"))
        .args(words)
        .current_dir(golden_directory())
        .output()
        .expect("the bazz binary starts")
}

fn run(program: &Path, words: &[&str]) -> Output {
    run_with_input(program, words, None)
}

/// Runs `program` with the golden program's `.in` file, if it has one, as
/// its standard input (tests/README.md).
fn run_with_input(program: &Path, words: &[&str], golden: Option<&str>) -> Output {
    let mut command = Command::new(program);
    command.args(words).current_dir(golden_directory());
    if let Some(file) = golden.map(|name| golden_directory().join(name).with_extension("in")) {
        if let Ok(input) = fs::File::open(file) {
            command.stdin(input);
        }
    }
    command.output().expect("the built program starts")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Builds `program` (a file of tests/golden/) into `output`, and checks
/// that `bazz build` said nothing and succeeded.
fn build(program: &str, flags: &[&str], output: &Path) {
    let mut words = vec!["build", program, "-o", output.to_str().unwrap()];
    words.extend_from_slice(flags);
    let built = bazz(&words);
    assert!(
        built.status.success(),
        "bazz build {program} failed:\n{}",
        text(&built.stderr)
    );
    assert!(built.stdout.is_empty());
}

/// The golden programs that run and whose `.err`, if any, holds no
/// diagnostic: a diagnostic is printed by `bazz build`, when the program
/// is checked, never by the built program.
fn runnable_golden_programs() -> Vec<String> {
    let mut programs: Vec<String> = fs::read_dir(golden_directory())
        .expect("tests/golden/ exists")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "bazz")
        })
        .filter(|path| {
            let err = fs::read_to_string(path.with_extension("err")).unwrap_or_default();
            !err.lines()
                .any(|line| line.starts_with("error[") || line.starts_with("warning["))
        })
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    programs.sort();
    programs
}

/// What `program` must print and how it must end: its `.out`, its `.err`,
/// and a failure exactly when it has an `.err`.
fn expected(program: &str) -> (String, String, bool) {
    let path = golden_directory().join(program);
    let read = |extension| fs::read_to_string(path.with_extension(extension)).unwrap_or_default();
    let fails = path.with_extension("err").exists();
    (read("out"), read("err"), !fails)
}

fn assert_runs_as_expected(program: &str, output: &Output) {
    let (stdout, stderr, success) = expected(program);
    assert_eq!(text(&output.stdout), stdout, "{program}: stdout");
    assert_eq!(text(&output.stderr), stderr, "{program}: stderr");
    assert_eq!(
        output.status.success(),
        success,
        "{program}: {}",
        output.status
    );
}

/// Every golden program that runs, built to a `.bzc` file and run with
/// `bazz run`, prints exactly its `.out` and `.err` and ends as expected.
#[test]
fn every_golden_program_runs_the_same_from_a_bytecode_file() {
    let programs = runnable_golden_programs();
    assert!(programs.len() > 10, "only {} programs", programs.len());
    for program in programs {
        let file = scratch(&format!("{program}.bzc"));
        build(&program, &["--bytecode"], &file);
        let ran = run_with_input(
            Path::new(env!("CARGO_BIN_EXE_bazz")),
            &["run", file.to_str().unwrap()],
            Some(&program),
        );
        assert_runs_as_expected(&program, &ran);
    }
}

/// Every golden program that runs, built to an executable, runs with no
/// `bazz` around: the same output, the same stack trace, the same exit
/// status as `bazz run`.
#[test]
fn every_golden_program_runs_the_same_as_an_executable() {
    for program in runnable_golden_programs() {
        let executable = scratch(program.trim_end_matches(".bazz"));
        build(&program, &[], &executable);
        assert_runs_as_expected(&program, &run_with_input(&executable, &[], Some(&program)));
    }
}

/// On macOS the executable is signed again, ad hoc: `codesign` finds the
/// signature valid, so the system runs it and tools accept it.
#[test]
fn an_executable_has_a_valid_signature_on_macos() {
    let runtime = fs::read(env!("CARGO_BIN_EXE_bazz")).expect("the bazz binary");
    if runtime[..4] != 0xfeed_facfu32.to_le_bytes() {
        return; // Not a Mach-O runtime: there is no signature to check.
    }
    let executable = scratch("signed-hello");
    build("01-hello.bazz", &[], &executable);
    let verified = Command::new("codesign")
        .args(["--verify", "--strict"])
        .arg(&executable)
        .output()
        .expect("codesign runs");
    assert!(verified.status.success(), "{}", text(&verified.stderr));
}

/// Every word after an executable's name belongs to its program, even one
/// that `bazz` would read as a command or a flag: the program runs as if
/// it had none of them. (`Environment.Args` will hand them to it; until
/// it exists, the program cannot see them.)
#[test]
fn an_executable_passes_its_whole_command_line_to_its_program() {
    let executable = scratch("hello-with-arguments");
    build("01-hello.bazz", &[], &executable);
    let words = ["run", "--release", "x.bazz", "--", "help", "-o", "build"];
    assert_runs_as_expected("01-hello.bazz", &run(&executable, &words));

    let file = scratch("hello-with-arguments.bzc");
    build("01-hello.bazz", &["--bytecode"], &file);
    let mut words = vec!["run", file.to_str().unwrap()];
    words.extend(["Ana", "--release", "two.bazz"]);
    assert_runs_as_expected("01-hello.bazz", &bazz(&words));
    let words = ["run", "01-hello.bazz", "Ana", "Bo", "notes.bazz"];
    assert_runs_as_expected("01-hello.bazz", &bazz(&words));
}

/// A damaged executable or bytecode file is named, and does not run.
#[test]
fn a_damaged_program_says_so_and_does_not_run() {
    let executable = scratch("damaged-hello");
    build("01-hello.bazz", &[], &executable);
    let mut bytes = fs::read(&executable).unwrap();
    let bytecode = bytes
        .windows(8)
        .rposition(|window| window == b"BAZZCODE")
        .expect("the bytecode is in the executable");
    bytes[bytecode + 100] ^= 0x55;
    fs::write(&executable, &bytes).unwrap();
    let ran = run(&executable, &[]);
    assert!(ran.stdout.is_empty());
    let stderr = text(&ran.stderr);
    assert!(
        stderr.starts_with("bazz: cannot run ")
            && stderr.ends_with(": it is damaged: its checksum does not match its contents\n"),
        "{stderr}"
    );
    assert_eq!(ran.status.code(), Some(1));

    let file = scratch("not-bytecode.bzc");
    fs::write(&file, "Console.WriteLine(1)\n").unwrap();
    let ran = bazz(&["run", file.to_str().unwrap()]);
    let stderr = text(&ran.stderr);
    assert!(
        stderr.ends_with("not-bytecode.bzc: it is not a Bazz bytecode file\n"),
        "{stderr}"
    );
    assert_eq!(ran.status.code(), Some(1));
}

/// A program with errors is not built: `bazz build` prints what `bazz
/// check` prints, writes nothing and fails.
#[test]
fn a_program_with_errors_is_not_built() {
    let output = scratch("not-built");
    let _ = fs::remove_file(&output);
    let built = bazz(&[
        "build",
        "08-compile-checks.bazz",
        "-o",
        output.to_str().unwrap(),
    ]);
    let checked = bazz(&["check", "08-compile-checks.bazz"]);
    assert_eq!(built.stderr, checked.stderr);
    assert_eq!(built.status.code(), Some(1));
    assert!(!output.exists());
}

/// `bazz build` never writes over a file of the program it builds.
#[test]
fn build_does_not_write_over_its_program() {
    let folder = scratch("own-output");
    fs::create_dir_all(&folder).unwrap();
    let source = folder.join("main.bazz");
    fs::write(&source, "Console.WriteLine(1)\n").unwrap();
    let path = source.to_str().unwrap();
    let built = bazz(&["build", path, "-o", path]);
    assert_eq!(built.status.code(), Some(1));
    assert!(text(&built.stderr).contains("is a file of the program"));
    assert_eq!(
        fs::read_to_string(&source).unwrap(),
        "Console.WriteLine(1)\n"
    );
}

#[test]
fn compile_flags_do_not_apply_to_a_bytecode_file() {
    let file = scratch("flags.bzc");
    build("01-hello.bazz", &["--bytecode"], &file);
    let ran = bazz(&["run", "--release", file.to_str().unwrap()]);
    assert_eq!(ran.status.code(), Some(2));
    assert!(ran.stdout.is_empty());
}

/// A solution builds like a program: the executable of its startup
/// project, with the libraries it uses inside, prints what `bazz run` does.
#[test]
fn a_solution_builds_to_the_executable_of_its_exe() {
    let solution = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/projects/shapes");
    let expected = fs::read_to_string(solution.join("run.out")).unwrap();
    let output = scratch("solution");
    let built = Command::new(env!("CARGO_BIN_EXE_bazz"))
        .args(["build", "Shapes.bazzsln", "-o", output.to_str().unwrap()])
        .current_dir(&solution)
        .output()
        .expect("the bazz binary starts");
    assert!(built.status.success(), "{}", text(&built.stderr));
    assert_eq!(text(&run(&output, &[]).stdout), expected);
}
