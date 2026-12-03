//! What a project file and a solution file say: their keys, read from TOML
//! and checked one by one.
//!
//! Entry points: `read_project` for a `.bazzproj`, `read_solution` for a
//! `.bazzsln`. Each takes the text of the file and gives back what it says,
//! or every mistake in it: a key that is missing (E0101), a key no file
//! has (E0102), a value of the wrong type or shape (E0103). Reading the
//! TOML itself is `toml.rs`; what the paths in it lead to is `build.rs`.
//!
//! The keys and their defaults are spec chapter 21, "The project file" and
//! "The solution file". Each mistake points at the key or value in the
//! file, so the message can show the line.

use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::toml::{self, Document, Entry, Value};

/// What a project makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A program you run: its `main.bazz` holds the statements that run.
    Exe,
    /// Code for other projects to use. Nothing in it runs by itself.
    Library,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Exe => "exe",
            Kind::Library => "library",
        }
    }
}

/// A text value of a file, with where it is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Located {
    pub text: String,
    pub span: Span,
}

/// A `.bazzproj`, read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectFile {
    pub name: Located,
    pub version: Located,
    pub kind: Kind,
    pub kind_span: Span,
    /// The folder of the sources, from the project's folder: `.` unless
    /// the file says `sources = "src"`.
    pub sources: Located,
    /// Files and folders of `sources` left out, from that folder.
    pub exclude: Vec<Located>,
    /// The project files this one uses, from the project's folder.
    pub references: Vec<Located>,
}

/// A `.bazzsln`, read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SolutionFile {
    /// The project files, from the solution's folder.
    pub projects: Vec<Located>,
    /// The array of `projects` as written, which `bazz sln add` rewrites.
    pub projects_span: Span,
    /// The name of the project `bazz run` runs.
    pub startup: Option<Located>,
}

const PROJECT_KEYS: &[&str] = &[
    "name",
    "version",
    "kind",
    "sources",
    "exclude",
    "references",
];
const SOLUTION_KEYS: &[&str] = &["projects", "startup"];

/// Reads a project file. Every key is checked, so you see every mistake of
/// the file at once; a file that is not TOML stops at the first one.
pub fn read_project(source: &str) -> Result<ProjectFile, Vec<Diagnostic>> {
    let document = toml::parse(source).map_err(|diagnostic| vec![diagnostic])?;
    let mut keys = Keys::new(&document, "project file", PROJECT_KEYS);
    let name = keys.required_string("name", "name = \"App\"");
    let version = keys.required_string("version", "version = \"0.1.0\"");
    let kind_text = keys.required_string("kind", "kind = \"exe\"` or `kind = \"library\"");
    let sources = keys.string("sources");
    let exclude = keys.strings("exclude");
    let references = keys.strings("references");
    if let Some(name) = &name {
        if !is_project_name(&name.text) {
            keys.wrong(
                name.span,
                "`name` must be a name like `App` or `MyApp.Geometry`",
                &format!("this is \"{}\"", name.text),
                "use letters and digits, starting with a letter; a `.` may join two such names",
            );
        }
    }
    if let Some(version) = &version {
        if !is_version(&version.text) {
            keys.wrong(
                version.span,
                "`version` must be three numbers, like `1.0.0`",
                &format!("this is \"{}\"", version.text),
                "write MAJOR.MINOR.PATCH, such as `version = \"0.1.0\"`; a label may follow a `-`: `1.0.0-beta`",
            );
        }
    }
    let kind = kind_text.as_ref().and_then(|kind| match kind.text.as_str() {
        "exe" => Some(Kind::Exe),
        "library" => Some(Kind::Library),
        other => {
            keys.wrong(
                kind.span,
                "`kind` must be `exe` or `library`",
                &format!("this is \"{other}\""),
                "write `kind = \"exe\"` for a program you run, or `kind = \"library\"` for code other projects use",
            );
            None
        }
    });
    let mistakes = keys.finish();
    match (name, version, kind, kind_text) {
        (Some(name), Some(version), Some(kind), Some(kind_text)) if mistakes.is_empty() => {
            Ok(ProjectFile {
                name,
                version,
                kind,
                kind_span: kind_text.span,
                sources: sources.unwrap_or(Located {
                    text: ".".to_string(),
                    span: Span::new(0, 0),
                }),
                exclude,
                references,
            })
        }
        _ => Err(mistakes),
    }
}

/// Reads a solution file, the same way.
pub fn read_solution(source: &str) -> Result<SolutionFile, Vec<Diagnostic>> {
    let document = toml::parse(source).map_err(|diagnostic| vec![diagnostic])?;
    let mut keys = Keys::new(&document, "solution file", SOLUTION_KEYS);
    let projects_span = document
        .entries
        .iter()
        .find(|entry| entry.key == "projects")
        .map(|entry| entry.span);
    let projects = keys.strings("projects");
    if projects_span.is_none() {
        keys.missing("projects", "projects = [\"App/App.bazzproj\"]");
    }
    let startup = keys.string("startup");
    let mistakes = keys.finish();
    match projects_span {
        Some(projects_span) if mistakes.is_empty() => Ok(SolutionFile {
            projects,
            projects_span,
            startup,
        }),
        _ => Err(mistakes),
    }
}

/// A project name: dotted parts, each a letter then letters, digits or
/// `_`. It is also the namespace `bazz new library` writes, so it must be
/// one a namespace can have.
pub fn is_project_name(name: &str) -> bool {
    name.split('.').all(|part| {
        part.starts_with(|c: char| c.is_ascii_alphabetic())
            && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// `MAJOR.MINOR.PATCH`, maybe with `-label`: the start of Semantic
/// Versioning (<https://semver.org>), which says what a change of each
/// number promises.
fn is_version(version: &str) -> bool {
    let (numbers, label) = match version.split_once('-') {
        Some((numbers, label)) => (numbers, Some(label)),
        None => (version, None),
    };
    let parts: Vec<&str> = numbers.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_digit()))
        && label.is_none_or(|label| {
            !label.is_empty()
                && label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-')
        })
}

/// The keys of one file while they are read: each one taken is marked, so
/// what is left at the end is a key no file of this kind has.
struct Keys<'a> {
    document: &'a Document,
    /// "project file" or "solution file", for messages.
    what: &'static str,
    known: &'static [&'static str],
    mistakes: Vec<Diagnostic>,
}

impl<'a> Keys<'a> {
    fn new(document: &'a Document, what: &'static str, known: &'static [&'static str]) -> Self {
        Keys {
            document,
            what,
            known,
            mistakes: Vec::new(),
        }
    }

    fn entry(&self, key: &str) -> Option<&'a Entry> {
        self.document.entries.iter().find(|entry| entry.key == key)
    }

    /// E0103 for a value that is not a String. `subject` is what the
    /// message calls it: "`name`", or "each element of `references`".
    fn not_a_string(&mut self, subject: &str, key: &str, value: &Value, span: Span) {
        let found = match value {
            Value::Array(_) => "an array",
            Value::Other(what) => what,
            Value::String(_) => unreachable!("a String is a string"),
        };
        self.wrong(
            span,
            &format!("{subject} must be a string"),
            &format!("this is {found}"),
            &format!("write each value in quotes, such as `{key} = \"...\"`"),
        );
    }

    fn string(&mut self, key: &str) -> Option<Located> {
        let entry = self.entry(key)?;
        match &entry.value {
            Value::String(text) => Some(Located {
                text: text.clone(),
                span: entry.span,
            }),
            value => {
                self.not_a_string(&format!("`{key}`"), key, value, entry.span);
                None
            }
        }
    }

    fn required_string(&mut self, key: &str, example: &str) -> Option<Located> {
        if self.entry(key).is_none() {
            self.missing(key, example);
        }
        self.string(key)
    }

    /// An array of strings; empty when the key is not there.
    fn strings(&mut self, key: &str) -> Vec<Located> {
        let Some(entry) = self.entry(key) else {
            return Vec::new();
        };
        let Value::Array(elements) = &entry.value else {
            let found = match &entry.value {
                Value::String(_) => "a string",
                Value::Other(what) => what,
                Value::Array(_) => unreachable!("an array is an array"),
            };
            self.wrong(
                entry.span,
                &format!("`{key}` must be an array of strings"),
                &format!("this is {found}"),
                &format!("write the value in brackets: `{key} = [\"...\"]`"),
            );
            return Vec::new();
        };
        let mut found = Vec::new();
        for element in elements {
            match &element.value {
                Value::String(text) => found.push(Located {
                    text: text.clone(),
                    span: element.span,
                }),
                value => {
                    let subject = format!("each element of `{key}`");
                    self.not_a_string(&subject, key, value, element.span);
                }
            }
        }
        found
    }

    /// E0101: a key the file must have is not there.
    fn missing(&mut self, key: &str, example: &str) {
        self.mistakes.push(
            Diagnostic::error(
                "E0101",
                format!("the {} has no `{key}`", self.what),
                Span::new(0, 0),
                format!("`{key}` is required"),
            )
            .with_help(format!("add a line `{example}`")),
        );
    }

    /// E0103: a value of the wrong type or shape.
    fn wrong(&mut self, span: Span, message: &str, label: &str, help: &str) {
        self.mistakes
            .push(Diagnostic::error("E0103", message, span, label).with_help(help));
    }

    /// E0102 for every key and table no file of this kind has, then every
    /// mistake, in the order of the file.
    fn finish(mut self) -> Vec<Diagnostic> {
        let known = self.known.join("`, `");
        for entry in &self.document.entries {
            if !self.known.contains(&entry.key.as_str()) {
                self.mistakes.push(
                    Diagnostic::error(
                        "E0102",
                        format!("`{}` is not a key of a {}", entry.key, self.what),
                        entry.key_span,
                        "this key is unknown",
                    )
                    .with_help(match suggestion(&entry.key, self.known) {
                        Some(near) => format!("did you mean `{near}`? The keys are `{known}`"),
                        None => format!("the keys are `{known}`"),
                    }),
                );
            }
        }
        for (name, span) in &self.document.tables {
            self.mistakes.push(
                Diagnostic::error(
                    "E0102",
                    format!("a {} has no tables", self.what),
                    *span,
                    format!("this starts the table `{name}`"),
                )
                .with_help("remove the header, and write the keys at the top of the file"),
            );
        }
        self.mistakes.sort_by_key(|mistake| mistake.span.start);
        self.mistakes
    }
}

/// The known key closest to a misspelled one, when it is close enough to
/// be a typo: at most two letters added, removed or changed.
fn suggestion(key: &str, known: &[&'static str]) -> Option<&'static str> {
    known
        .iter()
        .map(|&candidate| (edit_distance(key, candidate), candidate))
        .filter(|&(distance, _)| distance <= 2)
        .min()
        .map(|(_, candidate)| candidate)
}

/// Levenshtein distance: the fewest one-letter changes from `a` to `b`.
fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut previous = row[0];
        row[0] = i + 1;
        for j in 0..b.len() {
            let replaced = previous + usize::from(ca != b[j]);
            previous = row[j + 1];
            row[j + 1] = replaced.min(row[j] + 1).min(previous + 1);
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests;
