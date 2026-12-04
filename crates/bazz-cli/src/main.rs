//! `bazz`, the command you type: reads a program, checks it, and runs it.
//!
//! Entry point: `main`. `bazz check` reads the files, hands them to
//! `bazz_check::check` (which lexes, parses and checks them) and prints
//! every diagnostic with `Diagnostic::render`. `bazz run` does the same,
//! then, when there is no error, hands the checked program to
//! `bazz_vm::run`, which prints what the program prints. An exception
//! nobody caught, or a fatal error, is printed on stderr in the format of
//! spec chapter 10, with its stack trace, and `bazz` exits with a failure
//! status.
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
//! - A project or a solution, `bazz run App.bazzproj`, or nothing at all,
//!   for the one in the current folder: the module `projects` handles
//!   these, with `bazz new` and `bazz sln add` (spec chapter 21).
//!
//! # Arguments of the program
//!
//! `bazz run greet.bazz Ana Bo` runs `greet.bazz` with the arguments `Ana`
//! and `Bo`: `command_line.rs` reads the line as spec chapter 16 says.
//!
//! # Building an executable
//!
//! `bazz build hello.bazz` checks the program, compiles it to bytecode,
//! and writes `hello`, an executable that runs it with no `bazz`
//! installed; `--bytecode` writes the bytecode alone, `hello.bzc`, which
//! `bazz run hello.bzc` runs (spec chapter 20). An executable is a copy
//! of this very binary with the bytecode at its end (`executable.rs`), so
//! the first thing `main` does is look for one: when it is there, the
//! binary runs it instead of reading a command line of its own.
//!
//! # Debug and release builds
//!
//! A build is a debug build unless `--release` is given: before the
//! program for `bazz run`, anywhere after the command for `bazz check` and
//! `bazz build` (spec chapter 13, "Debug"). A release build turns
//! `Debug.Assert` off, and does not evaluate its arguments. Nothing the
//! checker reports depends on it, so `bazz check --release` prints what
//! `bazz check` prints; the flag is accepted there so that one command line
//! works for both. `bazz build --release` also leaves the source text, the
//! positions and the names of variables out of the file, so a runtime error
//! of the built program has no stack trace (spec chapter 20, "Release and
//! debug builds").
//!
//! # Documentation
//!
//! `bazz doc` turns the `///` doc comments of a program, or of the
//! standard library with `--library`, into Markdown pages; `--check`
//! compiles every example in them instead (`doc.rs`).
//!
//! # The language server
//!
//! `bazz lsp` serves the Language Server Protocol on standard input and
//! output, so an editor can show diagnostics, hover, completion and more
//! (the crate `bazz-lsp`, docs/10-language-server.md).
//!
//! # The version
//!
//! `bazz --version` prints `bazz` and the version of the language, its
//! library and the compiler, which are one number: the `version` of the
//! workspace's `Cargo.toml`, which Cargo hands to the code as
//! `CARGO_PKG_VERSION` (spec chapter 19, "Versions").
//!
//! # Seeing the bytecode
//!
//! `bazz run` compiles the checked program to bytecode and runs it on the
//! virtual machine of `bazz-vm`. With `--dump-bytecode`, it prints the
//! instructions instead of running them (`bazz_vm::disassemble`), so you
//! can see what the compiler made of your code (docs/06-vm.md).

mod command_line;
mod executable;

use std::env;
use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bazz_check::{check, CheckResult, SourceFile, MAIN};
use bazz_vm::{Bytecode, Options};

use command_line::{BuildLine, RunLine};

mod debug;
mod doc;

mod projects;

const USAGE: &str = "\
usage: bazz <command> [flags] [arguments]

commands:
  check [program]                  check a program and print what is wrong with it
  run [program] [arguments]        check a program and run it
  build <program> [-o <output>]    check a program and write an executable that runs it
  new console|library <Name>       make a project in the new folder <Name>
  new sln <Name>                   make the solution file <Name>.bazzsln
  sln add <project>...             add project files to the solution of this folder
  debug [--port <number>]          serve the Debug Adapter Protocol on stdio, or on a port
  doc <program> --out <dir>        write a Markdown page for each type of a program
  doc --library --out <dir>        write the pages of the standard library
  doc --check (--library | <program>)
                                   compile every example of the doc comments
  lsp                              serve the Language Server Protocol on standard input and output
  help                             show this message
  --version                        show the version of Bazz

a program is one .bazz file, a folder of .bazz files, several files, a
.bazzproj or a .bazzsln; with none, the one in the current folder;
`run` also runs a .bzc bytecode file, and passes the words after the
program to it (`--` ends the program early).

flags:
  --release          a release build, where Debug.Assert does nothing
  --dump-bytecode    `run` prints the bytecode instead of running it
  --bytecode         `build` writes only the bytecode, to a .bzc file";

fn main() -> ExitCode {
    match executable::embedded_bytecode() {
        Ok(Some(bytecode)) => {
            // An executable has no flags of its own: every word is the
            // program's (spec chapter 16).
            let arguments = env::args().skip(1).collect();
            return run_bytecode(&bytecode, &this_executable(), arguments);
        }
        Ok(None) => {}
        Err(reason) => return fail(&format!("bazz: cannot run {}: {reason}", this_executable())),
    }
    let arguments: Vec<String> = env::args().skip(1).collect();
    let flag = |name: &str| arguments.iter().any(|argument| argument == name);
    // A project or a solution, or nothing at all: the one in this folder.
    if let Some(command @ "check") = arguments.first().map(String::as_str) {
        let rest: Vec<&str> = arguments[1..]
            .iter()
            .map(String::as_str)
            .filter(|&argument| argument != "--release" && argument != "--dump-bytecode")
            .collect();
        if projects::applies(&rest) {
            return projects::check_or_run(
                command,
                &rest,
                flag("--release"),
                flag("--dump-bytecode"),
                Vec::new(),
            );
        }
    }
    match arguments.first().map(String::as_str) {
        Some("run") => return run_command(&arguments[1..]),
        Some("build") => return build_command(&arguments[1..]),
        Some("lsp") if arguments.len() == 1 => return bazz_lsp::run(),
        Some("debug") => return debug::run(&arguments[1..]),
        _ => {}
    }
    // `bazz check --release` reports what `bazz check` does: the flag is
    // accepted, so one command line works for both, and changes nothing.
    let arguments: Vec<&str> = arguments
        .iter()
        .map(String::as_str)
        .filter(|&argument| argument != "--release")
        .collect();
    match arguments.as_slice() {
        ["new", rest @ ..] => projects::new(rest),
        ["sln", rest @ ..] => projects::sln(rest),
        ["check", program @ ..] if !program.is_empty() => match check_program(program) {
            Ok((result, _)) if result.has_errors() => ExitCode::FAILURE,
            Ok(_) => ExitCode::SUCCESS,
            Err(message) => fail(&message),
        },
        ["doc", rest @ ..] => doc::run(rest),
        ["--version"] => {
            println!("bazz {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        ["help"] | ["--help"] | ["-h"] => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        _ => usage_error(),
    }
}

fn fail(message: &str) -> ExitCode {
    eprintln!("{message}");
    ExitCode::FAILURE
}

fn usage_error() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}

/// How this binary is named in an error: its path, as the system gives it.
fn this_executable() -> String {
    env::args().next().unwrap_or_else(|| "the program".into())
}

/// `bazz run`, its command line read as spec chapter 16 says.
fn run_command(words: &[String]) -> ExitCode {
    let Some(line) = RunLine::read(words) else {
        return usage_error();
    };
    let options = Options {
        release: line.release,
    };
    let arguments: Vec<String> = line.arguments.iter().map(|word| word.to_string()).collect();
    // A project or a solution, or nothing at all: the one in this folder.
    if projects::applies(&line.program) {
        let program: Vec<&str> = line.program.clone();
        return projects::check_or_run(
            "run",
            &program,
            line.release,
            line.dump_bytecode,
            arguments,
        );
    }
    if line.is_bytecode() {
        let file = line.program[0];
        if line.release || line.dump_bytecode {
            eprintln!("bazz: {file} is compiled already: --release and --dump-bytecode apply to `bazz build` and to source files");
            return ExitCode::from(2);
        }
        return match fs::read(file) {
            Ok(bytecode) => run_bytecode(&bytecode, file, arguments),
            Err(error) => fail(&format!("bazz: cannot read {file}: {error}")),
        };
    }
    match check_program(&line.program) {
        Ok((result, _)) if result.has_errors() => ExitCode::FAILURE,
        Ok((mut result, _)) if line.dump_bytecode => {
            print!(
                "{}",
                bazz_vm::disassemble(&mut result.program, &result.files, options)
            );
            ExitCode::SUCCESS
        }
        Ok((mut result, names)) => run_program(&mut result, &names, options, arguments),
        Err(message) => fail(&message),
    }
}

/// Runs a program from its bytecode: a `.bzc` file, or the bytecode an
/// executable carries. It prints and ends exactly as `bazz run` of the
/// source does. `file` names the bytecode in an error.
fn run_bytecode(bytecode: &[u8], file: &str, arguments: Vec<String>) -> ExitCode {
    let program = match Bytecode::load(bytecode) {
        Ok(program) => program,
        Err(reason) => return fail(&format!("bazz: cannot run {file}: {reason}")),
    };
    let mut out = BufWriter::new(io::stdout());
    let outcome = program.run_with_arguments(&mut out, arguments);
    let _ = out.flush();
    match outcome {
        Ok(code) => ExitCode::from(code),
        Err(failure) => {
            eprint!("{failure}");
            ExitCode::FAILURE
        }
    }
}

/// `bazz build`: checks the program, then writes its bytecode, alone in a
/// `.bzc` file or at the end of an executable.
fn build_command(words: &[String]) -> ExitCode {
    let Some(line) = BuildLine::read(words) else {
        return usage_error();
    };
    let Some(output) = line.output_path() else {
        return fail("bazz: the program has no name to give the output: name it with -o");
    };
    let (mut result, names) = if projects::applies(&line.program) {
        match projects::checked_exe(line.program[0]) {
            Ok(checked) => checked,
            Err(code) => return code,
        }
    } else {
        match check_program(&line.program) {
            Ok((result, _)) if result.has_errors() => return ExitCode::FAILURE,
            Ok(checked) => checked,
            Err(message) => return fail(&message),
        }
    };
    // Writing over a file of the program would lose it.
    let same_file = |a: &Path, b: &Path| matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b);
    if line
        .program
        .iter()
        .any(|file| same_file(Path::new(file), Path::new(&output)))
    {
        return fail(&format!(
            "bazz: {output} is a file of the program: name the output another way with -o"
        ));
    }
    let options = Options {
        release: line.release,
    };
    let bytecode =
        match bazz_vm::compile_to_bytecode(&mut result.program, &result.files, &names, options) {
            Ok(bytecode) => bytecode,
            Err(failure) => {
                eprint!("{failure}");
                return ExitCode::FAILURE;
            }
        };
    let written = match line.bytecode {
        true => {
            fs::write(&output, &bytecode).map_err(|error| format!("cannot write {output}: {error}"))
        }
        false => executable::runtime_binary().and_then(|runtime| {
            executable::write_executable(&runtime, &bytecode, Path::new(&output))
        }),
    };
    match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => fail(&format!("bazz: {message}")),
    }
}

/// Runs a checked program. Its output is buffered, because a program that
/// prints line by line would otherwise make one system call per line; the
/// buffer is flushed before a failure is printed, so the output comes
/// first. The program runs on a thread of its own (`bazz_vm::run`), so the
/// writer is the shared `Stdout`, not a lock held by this thread.
fn run_program(
    result: &mut CheckResult,
    names: &[String],
    options: Options,
    arguments: Vec<String>,
) -> ExitCode {
    let mut out = BufWriter::new(io::stdout());
    let outcome = bazz_vm::run_with_arguments(
        &mut result.program,
        &result.files,
        &mut out,
        options,
        arguments,
    );
    let _ = out.flush();
    match outcome {
        Ok(code) => ExitCode::from(code),
        Err(failure) => {
            let sources: Vec<&str> = result
                .files
                .iter()
                .map(|file| file.source.as_str())
                .collect();
            eprint!("{}", failure.render(&sources, names));
            ExitCode::FAILURE
        }
    }
}

/// Reads the program, checks it, and prints every diagnostic on stderr,
/// with a blank line between two of them. Returns the result and the name
/// to print for each file.
fn check_program(arguments: &[&str]) -> Result<(CheckResult, Vec<String>), String> {
    let (files, mut shown_names) = read_program(arguments)?;
    let result = check(&files);
    // The library's own files come after the program's; a diagnostic in one
    // would be a bug of `bazz`, and this at least says where.
    shown_names.extend(
        result.files[files.len()..]
            .iter()
            .map(|file| file.path.clone()),
    );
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
    Ok((result, shown_names))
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
