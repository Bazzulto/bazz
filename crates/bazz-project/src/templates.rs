//! `bazz new` and `bazz sln add`: the files a new project or solution
//! starts with, and adding a project to a solution.
//!
//! Entry points: `create`, which writes the files of a template, and
//! `add_to_solution`. The text of each template is a function here, so a
//! test can compare it with its snapshot in `templates/`.
//!
//! The templates are written for someone who has never seen a project
//! file: each file says, in a comment, what it is and where to read more.

use std::fs;
use std::path::{Path, PathBuf};

use crate::build::tidy;
use crate::manifest::{is_project_name, read_project, read_solution};

/// What `bazz new` makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Template {
    /// `bazz new console App`: the folder `App/` with an exe project that
    /// prints "Hello, world!".
    Console,
    /// `bazz new library Geometry`: the folder `Geometry/` with a library
    /// project and one documented class.
    Library,
    /// `bazz new sln Shapes`: `Shapes.bazzsln`, with no project yet.
    Solution,
}

impl Template {
    pub fn named(word: &str) -> Option<Template> {
        match word {
            "console" => Some(Template::Console),
            "library" => Some(Template::Library),
            "sln" => Some(Template::Solution),
            _ => None,
        }
    }

    /// The files of the template, by their path from `folder`, with their
    /// text.
    pub fn files(self, name: &str) -> Vec<(PathBuf, String)> {
        let folder = Path::new(name);
        match self {
            Template::Console => vec![
                (
                    folder.join(format!("{name}.bazzproj")),
                    console_project(name),
                ),
                (folder.join("main.bazz"), console_main()),
            ],
            Template::Library => vec![
                (
                    folder.join(format!("{name}.bazzproj")),
                    library_project(name),
                ),
                (folder.join("Greeter.bazz"), library_class(name)),
            ],
            Template::Solution => vec![(PathBuf::from(format!("{name}.bazzsln")), solution(name))],
        }
    }
}

/// Writes the files of `template` for a project or solution called
/// `name`, under `folder`. Nothing is overwritten: if the first file or
/// folder exists already, nothing is written. Returns the paths written.
pub fn create(template: Template, name: &str, folder: &Path) -> Result<Vec<PathBuf>, String> {
    if !is_project_name(name) {
        return Err(format!(
            "bazz: `{name}` cannot name a project\n  = help: use letters and digits, starting with a letter, such as `App` or `MyApp.Geometry`"
        ));
    }
    let files = template.files(name);
    let taken = match template {
        Template::Solution => files[0].0.clone(),
        Template::Console | Template::Library => PathBuf::from(name),
    };
    if folder.join(&taken).exists() {
        return Err(format!(
            "bazz: `{}` exists already\n  = help: choose another name, or remove it first",
            taken.display()
        ));
    }
    let mut written = Vec::new();
    for (path, text) in files {
        let full = folder.join(&path);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("bazz: cannot create {}: {error}", parent.display()))?;
        }
        fs::write(&full, text)
            .map_err(|error| format!("bazz: cannot write {}: {error}", full.display()))?;
        written.push(path);
    }
    Ok(written)
}

pub fn console_project(name: &str) -> String {
    format!(
        "\
# {name}: a program you run with `bazz run`.
# Its code is every .bazz file in this folder; it starts in main.bazz.
# The keys are explained in the Bazz spec, chapter 19.
name = \"{name}\"
version = \"0.1.0\"
kind = \"exe\"

# The libraries it uses, by the path of their project file:
# references = [\"../Geometry/Geometry.bazzproj\"]
"
    )
}

pub fn console_main() -> String {
    "\
// The program starts here: these statements run from top to bottom.
Console.WriteLine(\"Hello, world!\")
"
    .to_string()
}

pub fn library_project(name: &str) -> String {
    format!(
        "\
# {name}: a library, code that other projects use.
# A project uses it by naming this file in its `references`.
# The keys are explained in the Bazz spec, chapter 19.
name = \"{name}\"
version = \"0.1.0\"
kind = \"library\"
"
    )
}

pub fn library_class(name: &str) -> String {
    format!(
        "\
namespace {name}

/// Greets people. Replace it with the first class of your library.
///
/// It is `public`, so the projects that reference {name} can use it;
/// without `public` it would be internal: for this project only.
public class Greeter {{
  /// The greeting for `name`, such as \"Hello, Ana!\".
  public static function Hello(name: String) String {{
    return \"Hello, {{name}}!\"
  }}
}}
"
    )
}

pub fn solution(name: &str) -> String {
    format!(
        "\
# {name}: the projects that are built together.
# Add one with `bazz sln add App/App.bazzproj`.
projects = []

# The project `bazz run` runs, needed when more than one is an exe:
# startup = \"App\"
"
    )
}

/// Adds the project file at `project` to the solution file at `solution`,
/// rewriting its `projects` array with one path per line. Returns what to
/// tell the person.
pub fn add_to_solution(solution: &Path, project: &Path) -> Result<String, String> {
    let source = fs::read_to_string(solution)
        .map_err(|error| format!("bazz: cannot read {}: {error}", solution.display()))?;
    let read = read_solution(&source).map_err(|found| {
        let name = solution.display().to_string();
        found
            .iter()
            .map(|diagnostic| diagnostic.render(&name, &source))
            .collect::<Vec<_>>()
            .join("\n")
    })?;
    let folder = solution.parent().unwrap_or(Path::new(""));
    let wanted = tidy(project);
    if wanted.extension().is_none_or(|e| e != "bazzproj") {
        return Err(format!(
            "bazz: `{}` is not a project file\n  = help: name a .bazzproj file, such as `bazz sln add App/App.bazzproj`",
            wanted.display()
        ));
    }
    let project_source = fs::read_to_string(folder.join(&wanted))
        .map_err(|error| format!("bazz: cannot read {}: {error}", wanted.display()))?;
    if let Err(found) = read_project(&project_source) {
        let name = wanted.display().to_string();
        let rendered: Vec<String> = found
            .iter()
            .map(|d| d.render(&name, &project_source))
            .collect();
        return Err(rendered.join("\n"));
    }
    let same = |listed: &str| {
        let a = fs::canonicalize(folder.join(listed));
        let b = fs::canonicalize(folder.join(&wanted));
        matches!((a, b), (Ok(a), Ok(b)) if a == b)
    };
    let shown = wanted.to_string_lossy().replace('\\', "/");
    if read.projects.iter().any(|listed| same(&listed.text)) {
        return Ok(format!("{shown} is in {} already", solution.display()));
    }
    let mut paths: Vec<String> = read.projects.iter().map(|p| p.text.clone()).collect();
    paths.push(shown.clone());
    let lines: Vec<String> = paths
        .iter()
        .map(|path| {
            format!(
                "  \"{}\",\n",
                path.replace('\\', "\\\\").replace('"', "\\\"")
            )
        })
        .collect();
    let array = format!("[\n{}]", lines.concat());
    let span = read.projects_span;
    let updated = format!("{}{array}{}", &source[..span.start], &source[span.end..]);
    fs::write(solution, updated)
        .map_err(|error| format!("bazz: cannot write {}: {error}", solution.display()))?;
    Ok(format!("added {shown} to {}", solution.display()))
}

#[cfg(test)]
mod tests;
