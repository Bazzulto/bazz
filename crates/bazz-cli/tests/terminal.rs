//! `Terminal` (spec chapter 23): what a program sees when its streams are
//! pipes, and, where `script` can give it a terminal, what it sees there.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn program(name: &str, source: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::write(&path, source).expect("a scratch file");
    path
}

const SHOW: &str = r#"
Console.WriteLine(Terminal.IsInputTerminal)
Console.WriteLine(Terminal.IsOutputTerminal)
Console.WriteLine(Terminal.IsErrorTerminal)
Console.WriteLine(Terminal.Width)
Console.WriteLine(Terminal.Height)
Console.WriteLine(Terminal.ColorEnabled)
Console.WriteLine(Terminal.Colorize("red", TerminalColor.Red) + Terminal.Bold("b"))
"#;

#[test]
fn pipes_are_not_terminals_and_colors_are_plain() {
    let path = program("terminal-pipes.bazz", SHOW);
    let output = Command::new(env!("CARGO_BIN_EXE_bazz"))
        .arg("run")
        .arg(&path)
        .stdin(Stdio::null())
        .env_remove("NO_COLOR")
        .output()
        .expect("the bazz binary starts");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "false\nfalse\nfalse\nnull\nnull\nfalse\nredb\n"
    );
}

/// `script` runs a command with a terminal for its streams, on macOS.
#[cfg(target_os = "macos")]
fn on_a_terminal(variables: &[(&str, &str)]) -> String {
    let path = program("terminal-tty.bazz", SHOW);
    let mut command = Command::new("script");
    command
        .args(["-q", "/dev/null", env!("CARGO_BIN_EXE_bazz"), "run"])
        .arg(&path)
        .env_remove("NO_COLOR")
        .env("TERM", "xterm");
    for (name, value) in variables {
        command.env(name, value);
    }
    let output = command
        .stdin(Stdio::null())
        .output()
        .expect("script starts");
    String::from_utf8_lossy(&output.stdout).replace('\r', "")
}

#[cfg(target_os = "macos")]
#[test]
fn a_terminal_has_colors_unless_no_color_or_a_dumb_terminal_says_no() {
    let shown = on_a_terminal(&[]);
    let lines: Vec<&str> = shown.lines().collect();
    assert_eq!(&lines[1..3], ["true", "true"], "{shown}");
    // A terminal that `script` makes says its size is zero: unknown.
    assert_eq!(lines[3], "null", "{shown}");
    assert_eq!(lines[5], "true", "{shown}");
    assert_eq!(lines[6], "\x1b[31mred\x1b[0m\x1b[1mb\x1b[0m", "{shown}");
    for (name, value) in [("NO_COLOR", "1"), ("TERM", "dumb")] {
        let shown = on_a_terminal(&[(name, value)]);
        assert_eq!(shown.lines().nth(5), Some("false"), "{name}: {shown}");
        assert_eq!(shown.lines().nth(6), Some("redb"), "{name}: {shown}");
    }
    // An empty NO_COLOR does not count.
    assert_eq!(
        on_a_terminal(&[("NO_COLOR", "")]).lines().nth(5),
        Some("true")
    );
}
