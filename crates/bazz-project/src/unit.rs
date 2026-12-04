//! From a project to the program the checker reads: its files, the files
//! of the projects it references, and the rules that keep each project's
//! code its own.
//!
//! Entry points: `program`, the files of one project with its references;
//! `check`, which checks them; `check_build`, which checks every project
//! of a build in order, as `bazz check` does.
//!
//! A project is checked together with the projects it references,
//! directly or not (`Build::with_references`): they are one program for
//! the checker, the files of each with their own paths. Two rules keep `internal` inside a
//! project (spec chapter 21, "Visibility across projects"), and they are
//! checked here, on the parsed files, so the checker itself needs to know
//! nothing about projects:
//!
//! - a namespace belongs to one project (E0112), so "internal to its
//!   namespace" is also "internal to its project";
//! - every file of a library has a `namespace` line (E0113), so no
//!   library code sits in the global namespace, which every project
//!   shares.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use bazz_check::{CheckResult, FileDiagnostic, SourceFile};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::build::{tidy, Build, ProjectId};
use crate::manifest::Kind;

/// The files of a project and of the projects it references, ready for
/// `bazz_check::check`.
pub struct Program {
    /// Each with its path from the sources folder of its project, which
    /// the checker compares with its namespace (W0001). The files come in
    /// build order: the references' first, the project's own last.
    pub files: Vec<SourceFile>,
    /// For each file, the path to print, as you can open it from where
    /// `bazz` runs: `Geometry/Shapes/Circle.bazz`.
    pub names: Vec<String>,
    /// For each file, its path on disk, which an editor matches against
    /// the documents it has open.
    pub paths: Vec<PathBuf>,
    /// For each file, the project it belongs to.
    pub projects: Vec<ProjectId>,
}

/// A checked project: the checker's result, with the rules of this module
/// added to its diagnostics, and the program it was given.
pub struct Checked {
    pub result: CheckResult,
    pub program: Program,
}

/// The files of `project` and of every project it references.
pub fn program(build: &Build, project: ProjectId) -> Result<Program, String> {
    program_with(build, project, &|_| None)
}

/// As `program`, but `unsaved` may give the text of a file instead of what
/// is on disk: a language server asks it for the documents an editor holds
/// open with changes not saved yet.
pub fn program_with(
    build: &Build,
    project: ProjectId,
    unsaved: &dyn Fn(&Path) -> Option<String>,
) -> Result<Program, String> {
    let mut program = Program {
        files: Vec::new(),
        names: Vec::new(),
        paths: Vec::new(),
        projects: Vec::new(),
    };
    for id in build.with_references(project) {
        let sources = &build.projects[id].sources;
        let mut found = Vec::new();
        find_sources(build, id, sources, &mut found)?;
        found.sort();
        for file in found {
            let relative = file.strip_prefix(sources).expect("found under the folder");
            let parts: Vec<String> = relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect();
            let source = match unsaved(&file) {
                Some(source) => source,
                None => fs::read_to_string(&file)
                    .map_err(|error| format!("bazz: cannot read {}: {error}", file.display()))?,
            };
            program.files.push(SourceFile {
                path: parts.join("/"),
                source,
            });
            program.names.push(tidy(&file).display().to_string());
            program.paths.push(file);
            program.projects.push(id);
        }
    }
    Ok(program)
}

/// Every `.bazz` file under `folder`, at any depth, except what the
/// project excludes and the folders of other projects: a folder that
/// holds a `.bazzproj` of its own is that project's, not this one's.
fn find_sources(
    build: &Build,
    project: ProjectId,
    folder: &Path,
    found: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let entries = fs::read_dir(folder)
        .map_err(|error| format!("bazz: cannot read {}: {error}", folder.display()))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        paths.push(entry.map_err(|error| error.to_string())?.path());
    }
    let excluded = |path: &Path| {
        let path = tidy(path);
        build.projects[project]
            .exclude
            .iter()
            .any(|excluded| path.starts_with(excluded))
    };
    for path in paths {
        if excluded(&path) {
            continue;
        }
        if path.is_dir() {
            if !holds_a_project(&path) {
                find_sources(build, project, &path, found)?;
            }
        } else if path.extension().is_some_and(|e| e == "bazz") {
            found.push(path);
        }
    }
    Ok(())
}

fn holds_a_project(folder: &Path) -> bool {
    fs::read_dir(folder).is_ok_and(|entries| {
        entries
            .flatten()
            .any(|entry| entry.path().extension().is_some_and(|e| e == "bazzproj"))
    })
}

/// Checks `project` with the projects it references, and adds the
/// project rules (E0112, E0113) to what the checker found.
pub fn check(build: &Build, project: ProjectId) -> Result<Checked, String> {
    check_with(build, project, &|_| None)
}

/// As `check`, reading `unsaved` texts before the disk (see `program_with`).
pub fn check_with(
    build: &Build,
    project: ProjectId,
    unsaved: &dyn Fn(&Path) -> Option<String>,
) -> Result<Checked, String> {
    let program = program_with(build, project, unsaved)?;
    let mut result = bazz_check::check(&program.files);
    let mut added = Vec::new();
    let mut owners: HashMap<String, (ProjectId, usize)> = HashMap::new();
    let mut no_namespace = HashSet::new();
    for (file, parsed) in result.files.iter().enumerate().filter(|(_, p)| !p.library) {
        let owner = program.projects[file];
        let project = &build.projects[owner];
        let Some(namespace) = &parsed.ast.namespace else {
            if project.kind == Kind::Library {
                no_namespace.insert(file);
                added.push(FileDiagnostic {
                    file,
                    diagnostic: library_file_without_namespace(&parsed.path, &project.name),
                });
            }
            continue;
        };
        let name: Vec<&str> = namespace
            .segments
            .iter()
            .map(|segment| segment.text(&parsed.source))
            .collect();
        let name = name.join(".");
        match owners.get(&name) {
            None => {
                owners.insert(name, (owner, file));
            }
            Some(&(first, first_file)) if first != owner => added.push(FileDiagnostic {
                file,
                diagnostic: Diagnostic::error(
                    "E0112",
                    format!("the namespace `{name}` is declared by two projects"),
                    namespace.span,
                    format!(
                        "`{}` declares it too, in {}",
                        build.projects[first].name, program.names[first_file]
                    ),
                )
                .with_help(format!(
                    "a namespace belongs to one project: name this one after `{}`, such as `namespace {}.{}`",
                    project.name,
                    project.name,
                    name.rsplit('.').next().unwrap_or(&name)
                )),
            }),
            Some(_) => {}
        }
    }
    // E0113 says what W0004 says, as an error: one message is enough.
    result
        .diagnostics
        .retain(|found| !(found.diagnostic.code == "W0004" && no_namespace.contains(&found.file)));
    result.diagnostics.extend(added);
    result
        .diagnostics
        .sort_by_key(|found| (found.file, found.diagnostic.span.start));
    Ok(Checked { result, program })
}

/// E0113: a file of a library with no `namespace` line.
fn library_file_without_namespace(path: &str, library: &str) -> Diagnostic {
    Diagnostic::error(
        "E0113",
        format!("`{path}` of the library `{library}` has no `namespace` line"),
        Span::new(0, 0),
        "without one, this file would be in the global namespace, which every project shares",
    )
    .with_help(format!(
        "start the file with a `namespace` line, such as `namespace {library}`"
    ))
}

/// What `bazz check` prints for a whole build, and whether it found an
/// error.
pub struct Report {
    pub messages: Vec<String>,
    pub has_errors: bool,
}

/// Checks every project of a build, in build order, each with the
/// projects it references. A project whose references have errors is not
/// checked: its own messages would mostly repeat theirs. A message is
/// printed once, though a library is read again with each project that
/// references it.
pub fn check_build(build: &Build) -> Result<Report, String> {
    let mut failed = vec![false; build.projects.len()];
    let mut printed = HashSet::new();
    let mut messages = Vec::new();
    for id in 0..build.projects.len() {
        if build.with_references(id).iter().any(|&other| failed[other]) {
            failed[id] = true;
            continue;
        }
        let checked = check(build, id)?;
        failed[id] = checked.result.has_errors();
        for message in render(&checked) {
            if printed.insert(message.clone()) {
                messages.push(message);
            }
        }
    }
    Ok(Report {
        messages,
        has_errors: failed.iter().any(|&failed| failed),
    })
}

/// Every diagnostic of a checked project, rendered with the path people
/// can open.
pub fn render(checked: &Checked) -> Vec<String> {
    checked
        .result
        .diagnostics
        .iter()
        .map(|found| {
            let file = &checked.result.files[found.file];
            found
                .diagnostic
                .render(&checked.program.names[found.file], &file.source)
        })
        .collect()
}

#[cfg(test)]
mod tests;
