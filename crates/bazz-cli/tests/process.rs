//! Programs that inherit the streams of yours (spec chapter 22): their
//! output shows in the order it was written, which an in-process test
//! cannot see, so it runs `bazz` as a program.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn run(name: &str, source: &str) -> String {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::write(&path, source).expect("a scratch file");
    let output = Command::new(env!("CARGO_BIN_EXE_bazz"))
        .arg("run")
        .arg(&path)
        .stdin(Stdio::null())
        .output()
        .expect("the bazz binary starts");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn an_inherited_output_shows_in_the_order_it_was_written() {
    let out = run(
        "process-inherit.bazz",
        "import Bazzulto.Diagnostics\nConsole.WriteLine(\"before\")\nvar done = (try Process.Run(new ProcessStartInfo(\"echo\", [\"from the child\"]))).OrThrow(\"echo\")\nConsole.WriteLine(\"after {done.ExitCode} [{done.Output}]\")\n",
    );
    assert_eq!(out, "before\nfrom the child\nafter 0 []\n");
}

/// A program that waits on another one while it has a handler for Ctrl-C
/// runs the handler and ends with 130 (spec chapter 23). The program says
/// it is ready on its standard error, which is written at once.
#[cfg(unix)]
fn interrupted_while_waiting(name: &str, wait: &str) -> (String, Option<i32>) {
    use std::io::{BufRead, BufReader, Read};

    let source = format!(
        "import Bazzulto.Diagnostics\nEnvironment.OnInterrupt(() => Console.WriteLine(\"cleaning up\"))\nvar info = new ProcessStartInfo(\"sleep\", [\"3\"])\ninfo.RedirectStandardInput = true\nConsole.WriteErrorLine(\"ready\")\n{wait}\nConsole.WriteLine(\"not reached\")\n"
    );
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::write(&path, source).expect("a scratch file");
    let mut child = Command::new(env!("CARGO_BIN_EXE_bazz"))
        .arg("run")
        .arg(&path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the program starts");
    let mut errors = BufReader::new(child.stderr.take().expect("stderr"));
    let mut line = String::new();
    errors.read_line(&mut line).expect("a line");
    assert_eq!(line, "ready\n");
    // Let the program reach its wait.
    std::thread::sleep(std::time::Duration::from_millis(300));
    let sent = Command::new("kill")
        .arg("-INT")
        .arg(child.id().to_string())
        .status()
        .expect("kill starts");
    assert!(sent.success());
    let mut out = String::new();
    child
        .stdout
        .take()
        .expect("stdout")
        .read_to_string(&mut out)
        .expect("output");
    let status = child.wait().expect("the program ends");
    (out, status.code())
}

#[cfg(unix)]
#[test]
fn a_handler_runs_while_run_waits_for_a_program() {
    let (out, code) = interrupted_while_waiting(
        "process-signal-run.bazz",
        "var result = try Process.Run(info)",
    );
    assert_eq!(out, "cleaning up\n");
    assert_eq!(code, Some(130));
}

#[cfg(unix)]
#[test]
fn a_handler_runs_while_wait_for_exit_waits() {
    let (out, code) = interrupted_while_waiting(
        "process-signal-wait.bazz",
        "var process = (try Process.Start(info)).OrThrow(\"sleep\")\nprocess.WaitForExit()",
    );
    assert_eq!(out, "cleaning up\n");
    assert_eq!(code, Some(130));
}
