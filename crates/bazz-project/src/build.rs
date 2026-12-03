//! Loading a build: a project or a solution file, every project it leads
//! to through `references`, and the order to build them in.
//!
//! Entry point: `load`. It reads the file you name, then each project
//! file it lists or references, checks what the paths lead to, and gives
//! back a `Build`: every project, ordered so that each one comes after the
//! projects it references. The rules are spec chapter 19, "References"
//! and "Build order".
//!
//! The projects and their references form a graph: a box per project, an
//! arrow per reference. The build order is a topological order of it, the
//! order in which every arrow points backwards. A depth-first search finds
//! it: a project is added after all of its references are. The same
//! search finds a cycle (E0105), the one graph that has no such order:
//! while it is inside `App`, it meets `App` again.

use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::manifest::{read_project, read_solution, Kind, Located};

/// The position of a project in `Build::projects`.
pub type ProjectId = usize;

/// One project of a build.
#[derive(Clone, Debug)]
pub struct Project {
    pub name: String,
    pub version: String,
    pub kind: Kind,
    /// The project file, as you can open it from where `bazz` runs, such
    /// as `App/App.bazzproj`. Messages print it.
    pub file: PathBuf,
    /// The folder of its sources: the project's folder, or the one its
    /// `sources` key names.
    pub sources: PathBuf,
    /// What its `exclude` key leaves out of `sources`.
    pub exclude: Vec<PathBuf>,
    /// The projects it references, as written in its file.
    pub references: Vec<ProjectId>,
}

/// Every project a project or a solution file leads to.
#[derive(Clone, Debug)]
pub struct Build {
    /// In build order: every project comes after the projects it
    /// references, directly or not.
    pub projects: Vec<Project>,
    /// The solution file, when the build was loaded from one.
    pub solution: Option<PathBuf>,
    /// What `bazz run` runs: the project file it was given, or the
    /// solution's `startup`, or the solution's only exe. `None` when a
    /// solution has several exes and no `startup`.
    pub startup: Option<ProjectId>,
}

impl Build {
    /// `project` and every project it references, directly or not, in
    /// build order. These are the projects whose code `project` can use,
    /// and so the files the checker reads with it.
    pub fn with_references(&self, project: ProjectId) -> Vec<ProjectId> {
        let mut needed = vec![false; self.projects.len()];
        needed[project] = true;
        // Build order puts a project after its references, so walking it
        // backwards meets every project before its references.
        for id in (0..=project).rev() {
            if needed[id] {
                for &reference in &self.projects[id].references {
                    needed[reference] = true;
                }
            }
        }
        (0..self.projects.len()).filter(|&id| needed[id]).collect()
    }

    pub fn find(&self, name: &str) -> Option<ProjectId> {
        self.projects
            .iter()
            .position(|project| project.name == name)
    }

    /// The project `bazz run` runs, or the message that says why there is
    /// none: a solution with several exes and no `startup` (E0108), or a
    /// library given by itself.
    pub fn runnable(&self) -> Result<ProjectId, String> {
        match (self.startup, &self.solution) {
            (Some(id), _) if self.projects[id].kind == Kind::Exe => Ok(id),
            (Some(id), _) => Err(format!(
                "bazz: `{}` is a library, and a library runs nothing by itself\n  = help: run an exe project that references it",
                self.projects[id].name
            )),
            (None, Some(solution)) => {
                let source = read(solution)?;
                let exes: Vec<String> = self
                    .projects
                    .iter()
                    .filter(|p| p.kind == Kind::Exe)
                    .map(|p| format!("`{}`", p.name))
                    .collect();
                let (label, help) = match exes.first() {
                    None => (
                        "no project of this solution is an exe".to_string(),
                        "add an exe project: `bazz new console App`, then `bazz sln add App/App.bazzproj`".to_string(),
                    ),
                    Some(first) => (
                        format!("its exes are {}", exes.join(", ")),
                        format!("say which one runs: `startup = {}`", first.replace('`', "\"")),
                    ),
                };
                let diagnostic = Diagnostic::error(
                    "E0108",
                    "the solution does not say which project `bazz run` runs",
                    Span::new(0, 0),
                    label,
                )
                .with_help(help);
                Err(render(solution, &source, &diagnostic))
            }
            (None, None) => unreachable!("a project file is its own startup"),
        }
    }
}

/// Reads the project or solution file at `path` and every project it
/// leads to. On failure, every message to print, rendered.
pub fn load(path: &Path) -> Result<Build, Vec<String>> {
    let mut loader = Loader::default();
    let shown = tidy(path);
    let is_solution = path.extension().is_some_and(|e| e == "bazzsln");
    let mut startup_name = None;
    if is_solution {
        let source = read(&shown).map_err(|message| vec![message])?;
        let solution = match read_solution(&source) {
            Ok(solution) => solution,
            Err(found) => return Err(render_all(&shown, &source, &found)),
        };
        let folder = shown.parent().unwrap_or(Path::new("")).to_path_buf();
        let mut listed = Vec::new();
        for entry in &solution.projects {
            let file = tidy(&folder.join(&entry.text));
            if file.is_file() {
                listed.push(file);
            } else {
                loader.failures.push(render(
                    &shown,
                    &source,
                    &nowhere(
                        entry,
                        "no project file is there",
                        &format!(
                            "check the path: it is read from the folder of `{}`",
                            shown.display()
                        ),
                    ),
                ));
            }
        }
        loader.solution = Some(Listed {
            file: shown.clone(),
            source,
            projects: listed.iter().map(|file| identity(file)).collect(),
        });
        for file in &listed {
            loader.visit(file);
        }
        startup_name = solution.startup;
    } else {
        if !shown.is_file() {
            return Err(vec![format!(
                "bazz: cannot read {}: no such file",
                shown.display()
            )]);
        }
        loader.visit(&shown);
    }
    loader.check_names();
    if !loader.failures.is_empty() {
        return Err(loader.failures);
    }
    let projects: Vec<Project> = loader
        .order
        .iter()
        .map(|&i| loader.loaded[i].project.clone())
        .collect();
    // References were recorded by load index; renumber them by build order.
    let mut position = vec![0; loader.loaded.len()];
    for (order, &index) in loader.order.iter().enumerate() {
        position[index] = order;
    }
    let mut build = Build {
        projects,
        solution: is_solution.then_some(shown.clone()),
        startup: None,
    };
    for project in &mut build.projects {
        for reference in &mut project.references {
            *reference = position[*reference];
        }
    }
    build.startup = if is_solution {
        let listed = loader.solution.as_ref().expect("a solution was read");
        startup(&build, startup_name.as_ref(), listed)?
    } else {
        Some(build.projects.len() - 1)
    };
    Ok(build)
}

/// The project `bazz run` runs in a solution, from `startup`, or the only
/// exe. A `startup` that names no exe of the solution is E0108.
fn startup(
    build: &Build,
    startup: Option<&Located>,
    listed: &Listed,
) -> Result<Option<ProjectId>, Vec<String>> {
    let Some(startup) = startup else {
        let mut exes = (0..build.projects.len()).filter(|&id| build.projects[id].kind == Kind::Exe);
        return Ok(match (exes.next(), exes.next()) {
            (Some(only), None) => Some(only),
            _ => None,
        });
    };
    let names: Vec<String> = build
        .projects
        .iter()
        .map(|p| format!("`{}`", p.name))
        .collect();
    let diagnostic = match build.find(&startup.text) {
        Some(id) if build.projects[id].kind == Kind::Exe => return Ok(Some(id)),
        Some(_) => Diagnostic::error(
            "E0108",
            format!("`startup` names the library `{}`", startup.text),
            startup.span,
            "a library does not run by itself",
        )
        .with_help("name the exe project that `bazz run` should run"),
        None => Diagnostic::error(
            "E0108",
            "`startup` names no project of the solution",
            startup.span,
            format!("no project is called `{}`", startup.text),
        )
        .with_help(format!("the projects are {}", names.join(", "))),
    };
    Err(vec![render(&listed.file, &listed.source, &diagnostic)])
}

/// The solution's own file and the projects it lists, for E0111.
struct Listed {
    file: PathBuf,
    source: String,
    projects: Vec<PathBuf>,
}

/// A project file while the build is loaded.
struct Loaded {
    project: Project,
    /// Its text, for messages that point into it.
    source: String,
    name_span: Span,
}

#[derive(Default)]
struct Loader {
    loaded: Vec<Loaded>,
    /// Load index by the file's identity (its canonical path).
    by_identity: HashMap<PathBuf, usize>,
    /// The projects the search is inside of, outermost first: meeting one
    /// of them again closes a cycle.
    path: Vec<usize>,
    /// Load indexes in build order.
    order: Vec<usize>,
    solution: Option<Listed>,
    failures: Vec<String>,
}

impl Loader {
    /// Loads the project file `file` and, first, every project it
    /// references; returns its load index, or `None` when it cannot be
    /// read. `file` exists.
    fn visit(&mut self, file: &Path) -> Option<usize> {
        if let Some(&index) = self.by_identity.get(&identity(file)) {
            return Some(index);
        }
        let source = match read(file) {
            Ok(source) => source,
            Err(message) => {
                self.failures.push(message);
                return None;
            }
        };
        let read = match read_project(&source) {
            Ok(read) => read,
            Err(found) => {
                self.failures.extend(render_all(file, &source, &found));
                return None;
            }
        };
        let folder = file.parent().unwrap_or(Path::new("")).to_path_buf();
        let sources = tidy(&folder.join(&read.sources.text));
        let index = self.loaded.len();
        self.by_identity.insert(identity(file), index);
        self.loaded.push(Loaded {
            project: Project {
                name: read.name.text.clone(),
                version: read.version.text.clone(),
                kind: read.kind,
                file: file.to_path_buf(),
                sources: sources.clone(),
                exclude: read
                    .exclude
                    .iter()
                    .map(|e| tidy(&sources.join(&e.text)))
                    .collect(),
                references: Vec::new(),
            },
            source: source.clone(),
            name_span: read.name.span,
        });
        let report = |loader: &mut Loader, diagnostic: Diagnostic| {
            loader.failures.push(render(file, &source, &diagnostic));
        };
        // The folders and files the project names must exist.
        if !sources.is_dir() {
            report(
                self,
                nowhere(
                    &read.sources,
                    "no folder is there",
                    "`sources` is read from the folder of the project file",
                ),
            );
        }
        for (excluded, path) in read
            .exclude
            .iter()
            .zip(&self.loaded[index].project.exclude.clone())
        {
            if !path.exists() {
                report(
                    self,
                    nowhere(
                        excluded,
                        "nothing is there to leave out",
                        "`exclude` is read from the folder of the sources",
                    ),
                );
            }
        }
        let main = tidy(&sources.join(bazz_check::MAIN));
        let has_main = main.is_file();
        match (read.kind, has_main) {
            (Kind::Exe, false) if sources.is_dir() => report(
                self,
                Diagnostic::error(
                    "E0109",
                    format!("the exe `{}` has no main.bazz", read.name.text),
                    read.kind_span,
                    format!("an exe starts in `{}`", main.display()),
                )
                .with_help("add main.bazz with the statements that run first, or write `kind = \"library\"`"),
            ),
            (Kind::Library, true) => report(
                self,
                Diagnostic::error(
                    "E0110",
                    format!("the library `{}` has a main.bazz", read.name.text),
                    read.kind_span,
                    format!("`{}` is the script of an exe", main.display()),
                )
                .with_help("a library runs nothing by itself: rename the file and give it a `namespace` line, or write `kind = \"exe\"`"),
            ),
            _ => {}
        }
        // Then its references, depth first.
        self.path.push(index);
        for reference in &read.references {
            let target = tidy(&folder.join(&reference.text));
            if !target.is_file() {
                report(
                    self,
                    nowhere(
                        reference,
                        "no project file is there",
                        "a reference is read from the folder of the project file",
                    ),
                );
                continue;
            }
            if let Some(listed) = &self.solution {
                if !listed.projects.contains(&identity(&target)) {
                    let solution = listed.file.display().to_string();
                    report(
                        self,
                        Diagnostic::error(
                            "E0111",
                            format!("`{}` is not in the solution", target.display()),
                            reference.span,
                            format!("{solution} does not list this project"),
                        )
                        .with_help(format!(
                            "add it to the solution: `bazz sln add {}`",
                            target.display()
                        )),
                    );
                    continue;
                }
            }
            let identity = identity(&target);
            if let Some(&known) = self.by_identity.get(&identity) {
                if let Some(start) = self.path.iter().position(|&p| p == known) {
                    let mut names: Vec<&str> = self.path[start..]
                        .iter()
                        .map(|&p| self.loaded[p].project.name.as_str())
                        .collect();
                    names.push(&self.loaded[known].project.name);
                    let cycle = names.join(" -> ");
                    report(
                        self,
                        Diagnostic::error(
                            "E0105",
                            format!("projects reference each other in a cycle: {cycle}"),
                            reference.span,
                            "this reference closes the cycle",
                        )
                        .with_help("move what both need into a library that neither references, and reference it from both"),
                    );
                    continue;
                }
            }
            let Some(target_index) = self.visit(&target) else {
                continue;
            };
            let referenced = &self.loaded[target_index].project;
            if referenced.kind == Kind::Exe {
                let name = referenced.name.clone();
                report(
                    self,
                    Diagnostic::error(
                        "E0107",
                        format!("`{name}` is an exe, and only a library can be referenced"),
                        reference.span,
                        format!("`{name}` has `kind = \"exe\"`"),
                    )
                    .with_help("move the code you need from it into a library, and reference that library from both"),
                );
                continue;
            }
            self.loaded[index].project.references.push(target_index);
        }
        self.path.pop();
        self.order.push(index);
        Some(index)
    }

    /// E0106: two projects of one build with the same name. The name is
    /// what `startup` and messages use, and what `bazz build` names its
    /// output after, so it must say which project it is.
    fn check_names(&mut self) {
        let mut first: HashMap<&str, usize> = HashMap::new();
        let mut found = Vec::new();
        for (index, loaded) in self.loaded.iter().enumerate() {
            let name = loaded.project.name.as_str();
            match first.get(name) {
                None => {
                    first.insert(name, index);
                }
                Some(&earlier) => {
                    let other = self.loaded[earlier].project.file.display();
                    let diagnostic = Diagnostic::error(
                        "E0106",
                        format!("two projects are called `{name}`"),
                        loaded.name_span,
                        format!("`{other}` is called `{name}` too"),
                    )
                    .with_help("give each project of a build a name of its own");
                    found.push(render(&loaded.project.file, &loaded.source, &diagnostic));
                }
            }
        }
        self.failures.extend(found);
    }
}

/// E0104: a path in a project or solution file that leads to nothing.
fn nowhere(entry: &Located, label: &str, help: &str) -> Diagnostic {
    Diagnostic::error(
        "E0104",
        format!("`{}` does not exist", entry.text),
        entry.span,
        label,
    )
    .with_help(help)
}

/// Who a file is, whatever path leads to it: `App/../Lib/Lib.bazzproj` and
/// `Lib/Lib.bazzproj` are one project. A path that cannot be resolved is
/// its own identity.
fn identity(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// A path as people read it: `.` parts dropped, `x/..` folded, `\` read
/// as `/`. Only for paths built from the files' own text, so folding `..`
/// as text matches the folders on the disk unless a link is in the way, in
/// which case the message shows a path that still works.
pub fn tidy(path: &Path) -> PathBuf {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut parts: Vec<Component> = Vec::new();
    for part in Path::new(&text).components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if matches!(parts.last(), Some(Component::Normal(_))) => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    match parts.is_empty() {
        true => PathBuf::from("."),
        false => parts.iter().collect(),
    }
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path)
        .map_err(|error| format!("bazz: cannot read {}: {error}", path.display()))
}

fn render(file: &Path, source: &str, diagnostic: &Diagnostic) -> String {
    diagnostic.render(&file.display().to_string(), source)
}

fn render_all(file: &Path, source: &str, found: &[Diagnostic]) -> Vec<String> {
    found.iter().map(|d| render(file, source, d)).collect()
}

#[cfg(test)]
mod tests;
