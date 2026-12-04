//! `Environment.OnInterrupt` (spec chapter 23): a program is sent SIGINT
//! and SIGTERM while it sleeps, waits for input and loops, and ends with
//! the status the spec says. Without a handler the signal ends it as it
//! always did.
//!
//! A program says it is ready on its standard error, which is written at
//! once; its standard output is buffered until it is flushed.

#![cfg(unix)]

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

fn program(name: &str, source: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::write(&path, source).expect("a scratch file");
    path
}

struct Run {
    code: Option<i32>,
    signal: Option<i32>,
    out: String,
}

/// Starts `command`, waits for the line `ready` on its standard error,
/// sends it `signal`, and gives how it ended.
fn interrupted(mut command: Command, signal: &str) -> Run {
    let mut child: Child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the program starts");
    let mut errors = BufReader::new(child.stderr.take().expect("stderr"));
    let mut line = String::new();
    errors.read_line(&mut line).expect("a line");
    assert_eq!(line, "ready\n");
    let sent = Command::new("kill")
        .arg(format!("-{signal}"))
        .arg(child.id().to_string())
        .status()
        .expect("kill starts");
    assert!(sent.success());
    // The standard input stays open until the program ends.
    let stdin = child.stdin.take();
    let mut out = String::new();
    child
        .stdout
        .take()
        .expect("stdout")
        .read_to_string(&mut out)
        .expect("output");
    let status = child.wait().expect("the program ends");
    drop(stdin);
    Run {
        code: status.code(),
        signal: status.signal(),
        out,
    }
}

fn bazz_run(path: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_bazz"));
    command.arg("run").arg(path);
    command
}

const WAITING: &str = r#"
Environment.OnInterrupt(() => Console.WriteLine("cleaning up"))
Console.WriteLine("start")
Console.WriteErrorLine("ready")
WAIT
Console.WriteLine("not reached")
"#;

fn waiting(name: &str, wait: &str) -> PathBuf {
    program(name, &WAITING.replace("WAIT", wait))
}

#[test]
fn a_handler_runs_during_a_sleep_and_the_program_ends_with_130() {
    let path = waiting("signal-sleep.bazz", "Time.Sleep(Duration.FromSeconds(60))");
    let run = interrupted(bazz_run(&path), "INT");
    assert_eq!(run.out, "start\ncleaning up\n");
    assert_eq!(run.code, Some(130));
}

#[test]
fn sigterm_ends_with_143() {
    let path = waiting("signal-term.bazz", "Time.Sleep(Duration.FromSeconds(60))");
    let run = interrupted(bazz_run(&path), "TERM");
    assert_eq!(run.out, "start\ncleaning up\n");
    assert_eq!(run.code, Some(143));
}

#[test]
fn a_handler_runs_in_a_loop_that_never_ends() {
    let path = waiting(
        "signal-loop.bazz",
        "var go = Environment.Args.Length == 0\nwhile go { }",
    );
    let run = interrupted(bazz_run(&path), "INT");
    assert_eq!(run.out, "start\ncleaning up\n");
    assert_eq!(run.code, Some(130));
}

#[test]
fn a_handler_runs_while_the_program_waits_for_input() {
    let path = waiting("signal-read.bazz", "Console.ReadLine()");
    let run = interrupted(bazz_run(&path), "INT");
    assert_eq!(run.out, "start\ncleaning up\n");
    assert_eq!(run.code, Some(130));
}

#[test]
fn the_handler_can_choose_the_status_with_exit_or_exit_code() {
    let path = program(
        "signal-exit.bazz",
        "Environment.OnInterrupt(() => Environment.Exit(7))\nConsole.WriteErrorLine(\"ready\")\nTime.Sleep(Duration.FromSeconds(60))\n",
    );
    assert_eq!(interrupted(bazz_run(&path), "INT").code, Some(7));
    let path = program(
        "signal-exit-code.bazz",
        "Environment.OnInterrupt(() => { Environment.ExitCode = 3 })\nConsole.WriteErrorLine(\"ready\")\nTime.Sleep(Duration.FromSeconds(60))\n",
    );
    assert_eq!(interrupted(bazz_run(&path), "INT").code, Some(3));
}

#[test]
fn no_finally_block_runs_after_the_handler() {
    let path = program(
        "signal-finally.bazz",
        "Environment.OnInterrupt(() => Console.WriteLine(\"handler\"))\ntry {\n  Console.WriteErrorLine(\"ready\")\n  Time.Sleep(Duration.FromSeconds(60))\n} finally {\n  Console.WriteLine(\"finally\")\n}\n",
    );
    let run = interrupted(bazz_run(&path), "INT");
    assert_eq!(run.out, "handler\n");
}

#[test]
fn without_a_handler_the_signal_ends_the_program_as_before() {
    let path = program(
        "signal-default.bazz",
        "Console.WriteErrorLine(\"ready\")\nTime.Sleep(Duration.FromSeconds(60))\n",
    );
    let run = interrupted(bazz_run(&path), "INT");
    assert_eq!(run.signal, Some(2));
    assert_eq!(run.code, None);
}

#[test]
fn a_built_executable_and_a_bytecode_file_handle_it_too() {
    let path = waiting("signal-built.bazz", "Time.Sleep(Duration.FromSeconds(60))");
    for extension in ["bzc", "exe"] {
        let output =
            PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("signal-built.{extension}"));
        let mut build = Command::new(env!("CARGO_BIN_EXE_bazz"));
        build.arg("build").arg(&path).arg("-o").arg(&output);
        if extension == "bzc" {
            build.arg("--bytecode");
        }
        let built = build.status().expect("bazz build starts");
        assert!(built.success());
        let command = if extension == "bzc" {
            let mut command = Command::new(env!("CARGO_BIN_EXE_bazz"));
            command.arg("run").arg(&output);
            command
        } else {
            Command::new(&output)
        };
        let run = interrupted(command, "INT");
        assert_eq!(run.out, "start\ncleaning up\n", "{extension}");
        assert_eq!(run.code, Some(130), "{extension}");
    }
    let _ = std::io::stdout().flush();
}
