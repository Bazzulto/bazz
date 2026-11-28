//! `bazz`, the command you type: reads a file and hands it to the compiler.
//!
//! Entry point: `main`. Today it only knows the shape of its commands;
//! `bazz run` says it is not implemented yet.

use std::env;
use std::process::ExitCode;

const USAGE: &str = "\
usage: bazz <command> [arguments]

commands:
  run <file.bazz>   check a program and run it
  help              show this message";

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments.as_slice() {
        ["run", _file] => {
            // TODO(cli): read the file, lex and parse it with bazz-syntax,
            // print every diagnostic with `Diagnostic::render`, and exit with
            // status 1 if any of them is an error.
            eprintln!("bazz run: not implemented yet (the lexer comes first)");
            ExitCode::FAILURE
        }
        ["help"] | ["--help"] | ["-h"] => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
