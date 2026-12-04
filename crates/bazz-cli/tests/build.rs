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
use std::sync::atomic::{AtomicUsize, Ordering};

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
        .env("BAZZ_SCRATCH", unique_scratch())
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
    command
        .env("BAZZ_SCRATCH", unique_scratch())
        .args(words)
        .current_dir(golden_directory());
    if let Some(file) = golden.map(|name| golden_directory().join(name).with_extension("in")) {
        if let Ok(input) = fs::File::open(file) {
            command.stdin(input);
        }
    }
    command.output().expect("the built program starts")
}

/// A folder name no other run of a program in these tests shares: the
/// programs that write files work in `BAZZ_SCRATCH`.
fn unique_scratch() -> PathBuf {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let folder = scratch(&format!("work-{}", COUNT.fetch_add(1, Ordering::Relaxed)));
    // A folder left by an earlier `cargo test` may hold another program's
    // files, which would show up in this program's listings.
    let _ = fs::remove_dir_all(&folder);
    folder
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
/// that `bazz` would read as a command or a flag, and `Environment.Args`
/// hands them to it.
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
/// A program that prints its arguments and ends with the exit code they
/// ask for, in a folder of its own.
fn write_arguments_program(name: &str) -> PathBuf {
    let folder = scratch(name);
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    let source = folder.join("main.bazz");
    fs::write(
        &source,
        "Console.WriteLine(Environment.Args)\nif Environment.Args.Length > 0 {\n  Environment.ExitCode = Environment.Args.Length\n}\n",
    )
    .unwrap();
    source
}

/// The arguments and the exit code reach a built program, whichever way it
/// is built and run (spec chapter 16).
#[test]
fn arguments_and_the_exit_code_reach_a_built_program() {
    let source = write_arguments_program("arguments-program");
    let source = source.to_str().unwrap();
    let executable = scratch("arguments-program/app");
    let built = Command::new(env!("CARGO_BIN_EXE_bazz"))
        .args(["build", source, "-o", executable.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", text(&built.stderr));
    let output = run(&executable, &["run", "--release", "x.bazz"]);
    assert_eq!(
        text(&output.stdout),
        "[\"run\", \"--release\", \"x.bazz\"]\n"
    );
    assert_eq!(output.status.code(), Some(3));
    let output = run(&executable, &[]);
    assert_eq!(text(&output.stdout), "[]\n");
    assert_eq!(output.status.code(), Some(0));

    let bytecode = scratch("arguments-program/app.bzc");
    let built = Command::new(env!("CARGO_BIN_EXE_bazz"))
        .args([
            "build",
            "--bytecode",
            source,
            "-o",
            bytecode.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", text(&built.stderr));
    let output = bazz(&["run", bytecode.to_str().unwrap(), "a", "b"]);
    assert_eq!(text(&output.stdout), "[\"a\", \"b\"]\n");
    assert_eq!(output.status.code(), Some(2));
}

/// `bazz run` passes what follows the program, and ends with the program's
/// exit code; `--` keeps a `.bazz` word or a flag for the program.
#[test]
fn bazz_run_passes_the_arguments_and_the_exit_code() {
    let source = write_arguments_program("arguments-run");
    let source = source.to_str().unwrap();
    let output = bazz(&["run", source, "Ana", "--release", "two.bazz"]);
    assert_eq!(
        text(&output.stdout),
        "[\"Ana\", \"--release\", \"two.bazz\"]\n"
    );
    assert_eq!(output.status.code(), Some(3));
    let output = bazz(&["run", source, "--", "other.bazz"]);
    assert_eq!(text(&output.stdout), "[\"other.bazz\"]\n");
    assert_eq!(output.status.code(), Some(1));
}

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

/// A program that fails at line 4, with words in it that only its source
/// holds: a comment, a function, a parameter and a variable.
fn write_marked_program(name: &str) -> PathBuf {
    let directory = scratch(name);
    fs::create_dir_all(&directory).unwrap();
    let source = directory.join("marked.bazz");
    fs::write(
        &source,
        "// remarkablecomment\nfunction Pick(parameterzz: List<Int>) Int {\n  var localzz = 3\n  return parameterzz[localzz]\n}\nConsole.WriteLine(Pick([1]))\n",
    )
    .unwrap();
    source
}

fn holds(file: &Path, needle: &str) -> bool {
    let bytes = fs::read(file).unwrap();
    bytes
        .windows(needle.len())
        .any(|window| window == needle.as_bytes())
}

/// Release keeps no source text and no variable names, and its errors say
/// it is a release build; debug keeps both and shows file and line.
#[test]
fn a_release_build_holds_no_source_and_a_debug_build_shows_file_and_line() {
    let source = write_marked_program("marked-program");
    let source = source.to_str().unwrap();
    for (flags, extension) in [(&[][..], ""), (&["--bytecode"][..], ".bzc")] {
        let debug = scratch(&format!("marked-debug{extension}"));
        let release = scratch(&format!("marked-release{extension}"));
        let mut words = vec!["build", source, "-o", debug.to_str().unwrap()];
        words.extend_from_slice(flags);
        assert!(bazz(&words).status.success());
        let mut words = vec![
            "build",
            "--release",
            source,
            "-o",
            release.to_str().unwrap(),
        ];
        words.extend_from_slice(flags);
        assert!(bazz(&words).status.success());

        for needle in ["remarkablecomment", "parameterzz", "localzz"] {
            assert!(holds(&debug, needle), "debug{extension} lacks {needle}");
            assert!(
                !holds(&release, needle),
                "release{extension} holds {needle}"
            );
        }

        let (debug_run, release_run) = match flags.is_empty() {
            true => (run(&debug, &[]), run(&release, &[])),
            false => (
                bazz(&["run", debug.to_str().unwrap()]),
                bazz(&["run", release.to_str().unwrap()]),
            ),
        };
        let debug_error = text(&debug_run.stderr);
        assert!(debug_error.contains("marked.bazz:4:"), "{debug_error}");
        assert_eq!(debug_run.status.code(), Some(1));
        let release_error = text(&release_run.stderr);
        assert!(
            release_error.starts_with("uncaught IndexError: index 3 is outside the list"),
            "{release_error}"
        );
        assert!(release_error.contains("release build"), "{release_error}");
        assert!(!release_error.contains("marked.bazz"), "{release_error}");
        assert_eq!(release_run.status.code(), Some(1));
    }
}
