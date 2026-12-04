//! What `launch` loads: a source file, a folder, a project or solution, or
//! a `.bzc` bytecode file, checked and ready to run under the debugger.
//!
//! Entry points: `load` and `Loaded::run`. Nothing is printed here:
//! diagnostics come back as text, because standard output belongs to the
//! protocol.

use std::io::Write;
use std::path::{Path, PathBuf};

use bazz_check::{check, CheckResult};
use bazz_project::is_project_or_solution;
use bazz_vm::debug::{debug_program, Host, RELEASE_REFUSAL};
use bazz_vm::{Bytecode, Options};

enum Program {
    Source(Box<CheckResult>),
    Bytecode(Box<Bytecode>),
}

/// A program that can run under a debugger.
pub(super) struct Loaded {
    program: Program,
    /// How each file is shown in a stack trace, by file number.
    names: Vec<String>,
    /// The path of each file of the program, by file number, as far as
    /// they can be known: the library's own files have none.
    pub(super) paths: Vec<Option<PathBuf>>,
}

/// Reads and checks `program`, resolved from the current folder (the
/// launch already moved to `cwd`).
pub(super) fn load(program: &str) -> Result<Loaded, String> {
    let path = Path::new(program);
    let loaded = if program.ends_with(".bzc") {
        bytecode(path)?
    } else if is_project_or_solution(path) {
        project(path)?
    } else {
        source(program)?
    };
    Ok(loaded)
}

fn bytecode(path: &Path) -> Result<Loaded, String> {
    let bytes = std::fs::read(path)
        .map_err(|error| format!("bazz: cannot read {}: {error}", path.display()))?;
    let program = Bytecode::load(&bytes)
        .map_err(|reason| format!("bazz: cannot debug {}: {reason}", path.display()))?;
    if program.is_release() {
        return Err(format!("bazz: {}: {RELEASE_REFUSAL}", path.display()));
    }
    let names: Vec<String> = program.file_names().iter().map(|n| n.to_string()).collect();
    let paths = names.iter().map(|name| Some(absolute(name))).collect();
    Ok(Loaded {
        program: Program::Bytecode(Box::new(program)),
        names,
        paths,
    })
}

fn project(path: &Path) -> Result<Loaded, String> {
    let build = bazz_project::load(path).map_err(|messages| messages.join("\n"))?;
    let project = build.runnable()?;
    let checked = bazz_project::check(&build, project)?;
    if checked.result.has_errors() {
        return Err(bazz_project::render(&checked).join("\n"));
    }
    let names = checked.program.names;
    Ok(Loaded {
        paths: paths_of(&checked.result, &names),
        program: Program::Source(Box::new(checked.result)),
        names,
    })
}

fn source(program: &str) -> Result<Loaded, String> {
    let (files, mut names) = crate::read_program(&[program])?;
    let result = check(&files);
    names.extend(
        result.files[files.len()..]
            .iter()
            .map(|file| file.path.clone()),
    );
    if result.has_errors() {
        let rendered: Vec<String> = result
            .diagnostics
            .iter()
            .map(|found| {
                let file = &result.files[found.file];
                found.diagnostic.render(&names[found.file], &file.source)
            })
            .collect();
        return Err(rendered.join("\n"));
    }
    Ok(Loaded {
        paths: paths_of(&result, &names),
        program: Program::Source(Box::new(result)),
        names,
    })
}

fn paths_of(result: &CheckResult, names: &[String]) -> Vec<Option<PathBuf>> {
    result
        .files
        .iter()
        .zip(names)
        .map(|(file, name)| (!file.library).then(|| absolute(name)))
        .collect()
}

/// The full path of a file named from the current folder.
fn absolute(name: &str) -> PathBuf {
    std::fs::canonicalize(name)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(name))
}

impl Loaded {
    /// Runs the program under `host`: the exit code, or the text of why it
    /// failed (what `bazz run` prints on stderr).
    pub(super) fn run(
        self,
        arguments: Vec<String>,
        host: Host,
        out: &mut (dyn Write + Send),
    ) -> Result<u8, String> {
        match self.program {
            Program::Bytecode(program) => program.debug(out, arguments, host),
            Program::Source(mut result) => {
                let outcome = debug_program(
                    &mut result.program,
                    &result.files,
                    out,
                    Options::default(),
                    arguments,
                    host,
                )?;
                outcome.map_err(|failure| {
                    let sources: Vec<&str> = result
                        .files
                        .iter()
                        .map(|file| file.source.as_str())
                        .collect();
                    failure.render(&sources, &self.names)
                })
            }
        }
    }
}
