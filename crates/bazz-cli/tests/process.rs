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
