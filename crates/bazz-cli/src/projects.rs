//! The commands for projects and solutions: `bazz check` and `bazz run` on
//! a `.bazzproj` or a `.bazzsln` (or on the one in the current folder),
//! `bazz new` and `bazz sln add`.
//!
//! Entry points: `applies`, which tells `main` whether a `check` or `run`
//! is about a project; `check_or_run`, `new` and `sln`. The work is done by
//! the crate `bazz-project` (spec chapter 21, docs/08-projects.md); this
//! module only reads the command line and prints.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bazz_check::CheckResult;
use bazz_project::{
    add_to_solution, check, check_build, create, find_in_folder, find_solution,
    is_project_or_solution, load, render, Template,
};
use bazz_vm::Options;

/// Whether `bazz check` or `bazz run` with these arguments is about a
/// project: no argument at all, or one project or solution file.
pub(crate) fn applies(arguments: &[&str]) -> bool {
    match arguments {
        [] => true,
        [one] => is_project_or_solution(Path::new(one)),
        _ => false,
    }
}

/// `bazz check` checks every project of the build; `bazz run` checks the
/// project it runs, with its references, and runs it.
pub(crate) fn check_or_run(
    command: &str,
    arguments: &[&str],
    release: bool,
    dump: bool,
    program_arguments: Vec<String>,
) -> ExitCode {
    let path = match arguments {
        [one] => PathBuf::from(one),
        _ => match find_in_folder(Path::new(".")) {
            Ok(path) => path,
            Err(message) => return fail(&[message]),
        },
    };
    let build = match load(&path) {
        Ok(build) => build,
        Err(messages) => return fail(&messages),
    };
    if command == "check" {
        return match check_build(&build) {
            Ok(report) => {
                print(&report.messages);
                match report.has_errors {
                    true => ExitCode::FAILURE,
                    false => ExitCode::SUCCESS,
                }
            }
            Err(message) => fail(&[message]),
        };
    }
    let project = match build.runnable() {
        Ok(project) => project,
        Err(message) => return fail(&[message]),
    };
    let mut checked = match check(&build, project) {
        Ok(checked) => checked,
        Err(message) => return fail(&[message]),
    };
    print(&render(&checked));
    let options = Options { release };
    if checked.result.has_errors() {
        ExitCode::FAILURE
    } else if dump {
        let result = &mut checked.result;
        print!(
            "{}",
            bazz_vm::disassemble(&mut result.program, &result.files, options)
        );
        ExitCode::SUCCESS
    } else {
        super::run_program(
            &mut checked.result,
            &checked.program.names,
            options,
            program_arguments,
        )
    }
}

/// What `bazz build` compiles when its program is a project or a
/// solution: the checked exe (`bazz run` picks it, as for a solution) and
/// the name of each file, or the exit code of the failure.
pub(crate) fn checked_exe(path: &str) -> Result<(CheckResult, Vec<String>), ExitCode> {
    let build = load(Path::new(path)).map_err(|messages| fail(&messages))?;
    let project = build.runnable().map_err(|message| fail(&[message]))?;
    let checked = check(&build, project).map_err(|message| fail(&[message]))?;
    print(&render(&checked));
    if checked.result.has_errors() {
        return Err(ExitCode::FAILURE);
    }
    Ok((checked.result, checked.program.names))
}

/// `bazz new console|library|sln <Name>`.
pub(crate) fn new(arguments: &[&str]) -> ExitCode {
    let [kind, name] = arguments else {
        return usage();
    };
    let Some(template) = Template::named(kind) else {
        return usage();
    };
    match create(template, name, Path::new(".")) {
        Ok(written) => {
            for path in written {
                println!("created {}", path.display());
            }
            ExitCode::SUCCESS
        }
        Err(message) => fail(&[message]),
    }
}

/// `bazz sln add <project file>...`, on the solution of the current
/// folder.
pub(crate) fn sln(arguments: &[&str]) -> ExitCode {
    let ["add", projects @ ..] = arguments else {
        return usage();
    };
    if projects.is_empty() {
        return usage();
    }
    let solution = match find_solution(Path::new(".")) {
        Ok(solution) => solution,
        Err(message) => return fail(&[message]),
    };
    for project in projects {
        match add_to_solution(&solution, Path::new(project)) {
            Ok(message) => println!("{message}"),
            Err(message) => return fail(&[message]),
        }
    }
    ExitCode::SUCCESS
}

fn usage() -> ExitCode {
    eprintln!("{}", super::USAGE);
    ExitCode::from(2)
}

/// Prints messages on stderr, each ending its line, with a blank line
/// between two, as diagnostics are printed everywhere.
fn print(messages: &[String]) {
    let ended: Vec<String> = messages
        .iter()
        .map(|message| match message.ends_with('\n') {
            true => message.clone(),
            false => format!("{message}\n"),
        })
        .collect();
    eprint!("{}", ended.join("\n"));
}

fn fail(messages: &[String]) -> ExitCode {
    print(messages);
    ExitCode::FAILURE
}
