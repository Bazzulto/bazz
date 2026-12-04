//! `Console` and the streams: what is written on the standard error, the
//! order of the two outputs, and a standard input that cannot be read
//! (spec chapter 13, "Console"). Reading lines from a pipe has a golden
//! program, `43-readline`.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

fn program(name: &str, source: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::write(&path, source).expect("a scratch file");
    path
}

fn run(path: &PathBuf, input: Stdio) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bazz"))
        .arg("run")
        .arg(path)
        .stdin(input)
        .output()
        .expect("the bazz binary starts")
}

#[test]
fn the_standard_error_gets_its_own_text() {
    let path = program(
        "console-error.bazz",
        "Console.WriteLine(\"result\")\nConsole.WriteError(\"warning: \")\nConsole.WriteErrorLine(null)\nConsole.WriteErrorLine([1, 2])\n",
    );
    let output = run(&path, Stdio::null());
    assert_eq!(String::from_utf8_lossy(&output.stdout), "result\n");
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "warning: null\n[1, 2]\n"
    );
    assert!(output.status.success());
}

#[test]
fn the_pending_output_is_written_before_the_program_waits() {
    // A prompt shows before the program reads: with the input still open,
    // the prompt is already on the standard output.
    let path = program(
        "console-prompt.bazz",
        "Console.Write(\"name? \")\nvar name = Console.ReadLine()\nConsole.WriteLine(\"hello, {name}\")\n",
    );
    let mut child = Command::new(env!("CARGO_BIN_EXE_bazz"))
        .arg("run")
        .arg(&path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("the bazz binary starts");
    let mut stdin = child.stdin.take().expect("a pipe");
    let mut stdout = child.stdout.take().expect("a pipe");
    let mut prompt = [0u8; 6];
    std::io::Read::read_exact(&mut stdout, &mut prompt).expect("the prompt, before any input");
    assert_eq!(&prompt, b"name? ");
    stdin.write_all(b"Ana\n").expect("the pipe is open");
    drop(stdin);
    let mut rest = String::new();
    std::io::Read::read_to_string(&mut stdout, &mut rest).expect("the rest");
    assert_eq!(rest, "hello, Ana\n");
    assert!(child.wait().expect("it ends").success());
}

#[test]
fn an_input_that_cannot_be_read_throws_an_ioerror() {
    // Reading a folder fails with EISDIR on every Unix system.
    let path = program(
        "console-ioerror.bazz",
        "import Bazzulto.IO\n\ntry {\n  Console.ReadLine()\n} catch (e: IOError) {\n  Console.WriteLine(e.Message)\n}\n",
    );
    let folder = fs::File::open(env!("CARGO_TARGET_TMPDIR")).expect("a folder opens");
    let output = run(&path, Stdio::from(folder));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "the standard input cannot be read\n"
    );
}

#[test]
fn an_unhandled_ioerror_ends_the_program_with_a_failure() {
    let path = program("console-ioerror-uncaught.bazz", "Console.ReadLine()\n");
    let folder = fs::File::open(env!("CARGO_TARGET_TMPDIR")).expect("a folder opens");
    let output = run(&path, Stdio::from(folder));
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("the standard input cannot be read"));
}
