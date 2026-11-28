//! `bazz`, the command you type: reads a program, checks it, and (later)
//! runs it.
//!
//! Entry point: `main`. `bazz check` reads the files, hands them to
//! `bazz_check::check` (which lexes, parses and checks them) and prints
//! every diagnostic with `Diagnostic::render`. `bazz run` does the same,
//! then stops: the interpreter does not exist yet.
//!
//! # How a program is given
//!
//! - One file, `bazz check hello.bazz`: the file is the whole program and
//!   is read as `main.bazz`, whatever its name, so its statements run.
//! - A folder, `bazz check shapes/`: every `.bazz` file under it, at any
//!   depth. Paths are taken from the folder, so `shapes/main.bazz` is the
//!   script and `shapes/Geometry/Math.bazz` is in the folder `Geometry/`.
//! - Several files, `bazz check main.bazz Shapes/Circle.bazz`: the paths
//!   are taken as written, from the current folder.
//!
//! # Debug and release builds
//!
//! A build is a debug build unless `--release` is given, anywhere after
//! the command (spec chapter 13, "Debug"). A release build turns
//! `Debug.Assert` off, and does not evaluate its arguments. Nothing the
//! checker reports depends on it, so `bazz check --release` prints what
//! `bazz check` prints; the flag is accepted there so that one command line
//! works for both.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bazz_check::{check, CheckResult, SourceFile, MAIN};

const USAGE: &str = "\
usage: bazz <command> [--release] [arguments]

commands:
  check <program>   check a program and print what is wrong with it
  run <program>     check a program and run it
  help              show this message

a program is one .bazz file, a folder of .bazz files, or several files;
--release makes a release build, where Debug.Assert does nothing";

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let release = arguments.iter().any(|argument| argument == "--release");
    let arguments: Vec<&str> = arguments
        .iter()
        .map(String::as_str)
        .filter(|&argument| argument != "--release")
        .collect();
    match arguments.as_slice() {
        ["check", program @ ..] if !program.is_empty() => match check_program(program) {
            Ok(result) if result.has_errors() => ExitCode::FAILURE,
            Ok(_) => ExitCode::SUCCESS,
            Err(message) => fail(&message),
        },
        ["run", program @ ..] if !program.is_empty() => match check_program(program) {
            Ok(result) if result.has_errors() => ExitCode::FAILURE,
            // TODO(vm): run the checked program here, with `Debug.Assert`
            // turned off in a release build.
            Ok(_) => fail(&format!(
                "bazz run: not implemented yet (the interpreter comes after the checker; this is a {} build)",
                if release { "release" } else { "debug" }
            )),
            Err(message) => fail(&message),
        },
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

fn fail(message: &str) -> ExitCode {
    eprintln!("{message}");
    ExitCode::FAILURE
}

/// Reads the program, checks it, and prints every diagnostic on stderr,
/// with a blank line between two of them.
fn check_program(arguments: &[&str]) -> Result<CheckResult, String> {
    let (files, shown_names) = read_program(arguments)?;
    let result = check(&files);
    let rendered: Vec<String> = result
        .diagnostics
        .iter()
        .map(|found| {
            let file = &result.files[found.file];
            found
                .diagnostic
                .render(&shown_names[found.file], &file.source)
        })
        .collect();
    eprint!("{}", rendered.join("\n"));
    Ok(result)
}

/// The files of the program, and the name to print for each one: its path
/// as you can open it from where `bazz` runs.
fn read_program(arguments: &[&str]) -> Result<(Vec<SourceFile>, Vec<String>), String> {
    let [one] = arguments else {
        let mut files = Vec::new();
        for argument in arguments {
            files.push(SourceFile {
                path: argument.trim_start_matches("./").replace('\\', "/"),
                source: read(Path::new(argument))?,
            });
        }
        let names = arguments.iter().map(|name| name.to_string()).collect();
        return Ok((files, names));
    };
    let folder = Path::new(one);
    if !folder.is_dir() {
        let file = SourceFile {
            path: MAIN.to_string(),
            source: read(folder)?,
        };
        return Ok((vec![file], vec![one.to_string()]));
    }
    let mut found = Vec::new();
    find_bazz_files(folder, &mut found)?;
    found.sort();
    let mut files = Vec::new();
    let mut names = Vec::new();
    for file in found {
        let relative = file.strip_prefix(folder).expect("found under the folder");
        let parts: Vec<String> = relative
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect();
        files.push(SourceFile {
            path: parts.join("/"),
            source: read(&file)?,
        });
        // `bazz check .` prints `main.bazz`, not `./main.bazz`.
        let shown = file.strip_prefix(".").unwrap_or(&file);
        names.push(shown.display().to_string());
    }
    Ok((files, names))
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path)
        .map_err(|error| format!("bazz: cannot read {}: {error}", path.display()))
}

fn find_bazz_files(folder: &Path, found: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(folder)
        .map_err(|error| format!("bazz: cannot read {}: {error}", folder.display()))?;
    for entry in entries {
        let path = entry.map_err(|error| error.to_string())?.path();
        if path.is_dir() {
            find_bazz_files(&path, found)?;
        } else if path
            .extension()
            .is_some_and(|extension| extension == "bazz")
        {
            found.push(path);
        }
    }
    Ok(())
}
