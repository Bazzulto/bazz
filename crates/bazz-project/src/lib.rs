//! Projects and solutions: how `bazz` finds the files of a program that
//! is bigger than one folder.
//!
//! A **project** is a folder of `.bazz` files with a project file,
//! `App.bazzproj`, that says what the folder makes: an exe you run, or a
//! library other projects use. A **solution**, `Shapes.bazzsln`, lists
//! projects that are built together. Both are TOML. The rules are spec
//! chapter 21; docs/08-projects.md explains this crate.
//!
//! # Modules, in the order a build goes through them
//!
//! | Module | Does |
//! |--------|------|
//! | `toml` | reads the part of TOML the files use |
//! | `manifest` | the keys of a project file and of a solution file |
//! | `build` | loads every project a file leads to, in build order |
//! | `unit` | the files of a project and its references, and checking them |
//! | `templates` | `bazz new` and `bazz sln add` |
//!
//! # The integration point: from a project to the compiler
//!
//! Anything that compiles a project, `bazz check`, `bazz run` and
//! `bazz build`, goes through the same two calls:
//!
//! 1. `load(path)` reads a `.bazzproj` or a `.bazzsln` and gives a
//!    `Build`: every project, in build order (each after the projects it
//!    references), with `startup`, the project `bazz run` runs.
//! 2. `check(&build, id)` reads the files of project `id` and of every
//!    project it references (`Build::with_references`), checks them as one
//!    program with `bazz_check::check`, and adds the project rules. Its
//!    `Checked` holds the `CheckResult`, ready for `bazz_vm`, and the
//!    `Program`: the `SourceFile`s, the name to print for each, and the
//!    project of each. `Build::runnable` says which id `bazz run` runs.
//!
//! An exe is compiled from the `Checked` of its own id: it holds every
//! library the exe needs. To build a whole solution, walk
//! `build.projects` in order and call `check` for each one, as
//! `check_build` does; a library is then checked once per project that
//! uses it, which is correct but not the fastest: compiling each library
//! once, to a file a later step reads, is `bazz build`'s to add.

mod build;
mod manifest;
mod templates;
mod toml;
mod unit;

#[cfg(test)]
mod testing;

use std::fs;
use std::path::{Path, PathBuf};

pub use build::{load, Build, Project, ProjectId};
pub use manifest::Kind;
pub use templates::{add_to_solution, create, Template};
pub use unit::{
    check, check_build, check_with, program, program_with, render, Checked, Program, Report,
};

/// The extension of a project file.
pub const PROJECT_EXTENSION: &str = "bazzproj";
/// The extension of a solution file.
pub const SOLUTION_EXTENSION: &str = "bazzsln";

/// Whether `path` names a project or a solution file, by its extension.
pub fn is_project_or_solution(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e == PROJECT_EXTENSION || e == SOLUTION_EXTENSION)
}

/// The project or solution file of `folder`, for `bazz run` with no file:
/// its one solution file, or else its one project file.
pub fn find_in_folder(folder: &Path) -> Result<PathBuf, String> {
    let shown = |path: &Path| path.strip_prefix(".").unwrap_or(path).display().to_string();
    let entries = fs::read_dir(folder)
        .map_err(|error| format!("bazz: cannot read {}: {error}", folder.display()))?;
    let mut found: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    found.sort();
    for extension in [SOLUTION_EXTENSION, PROJECT_EXTENSION] {
        let matching: Vec<&PathBuf> = found
            .iter()
            .filter(|path| path.extension().is_some_and(|e| e == extension))
            .collect();
        match matching.as_slice() {
            [] => continue,
            [one] => return Ok(PathBuf::from(shown(one))),
            several => {
                let names: Vec<String> = several.iter().map(|path| shown(path)).collect();
                return Err(format!(
                    "bazz: this folder has {} .{extension} files: {}\n  = help: name the one you mean, such as `bazz run {}`",
                    several.len(),
                    names.join(", "),
                    names[0]
                ));
            }
        }
    }
    Err(
        "bazz: this folder has no project or solution file\n  = help: name a program, such as `bazz run main.bazz`, or make a project with `bazz new console App`"
            .to_string(),
    )
}

/// The one solution file of `folder`, for `bazz sln add`.
pub fn find_solution(folder: &Path) -> Result<PathBuf, String> {
    match find_in_folder(folder) {
        Ok(path) if path.extension().is_some_and(|e| e == SOLUTION_EXTENSION) => Ok(path),
        Ok(_) | Err(_) => Err(
            "bazz: this folder has no solution file, or more than one\n  = help: run `bazz sln add` in the folder of the solution, or make one with `bazz new sln Name`"
                .to_string(),
        ),
    }
}
