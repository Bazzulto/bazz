//! The checker: finds the mistakes a parser cannot see, before the program
//! runs.
//!
//! Entry point: `check`, which parses every file of a program and checks
//! the files together. Read docs/04-checker.md first: it explains the
//! ideas, with diagrams. The rules come from the spec, chapters 3 to 11.
//!
//! A parser only knows grammar. `Console.WriteLine(totl)` is a perfect call, even when
//! nothing is called `totl`. The checker answers the questions that need
//! the whole program: does this name exist, which declaration is it, may
//! this code see it, is this an Int or a String? Each "no" becomes a
//! `Diagnostic` with a code from the registry in STYLE.md.
//!
//! # Phases
//!
//! The checker runs in phases, each one over every file, because a file may
//! use what another file declares, further down or in another folder:
//!
//! | Phase | Module | Status | Does |
//! |-------|--------|--------|------|
//! | A | `collect`, `naming` | done | namespaces, top-level declarations, class members, the naming rule |
//! | B | `imports`, `hierarchy`, `lookup`, `resolve` | done | every name to its symbol, bases, visibility |
//! | C | `typecheck` | done | types: inference, mismatches, nullable values, members, overloads, properties, enums, `switch`, class rules |
//! | D | `flow` | done | flow: read before assigned, fields a `new` leaves unset, missing `return`, `break` outside a loop, `defer` in the script, unreachable code |
//! | E | `deprecation` | done | uses of a declaration marked `- Deprecated` (W0013) |

pub mod library;
pub mod symbols;
pub mod types;

mod collect;
mod deprecation;
mod flow;
mod hierarchy;
mod imports;
mod lookup;
mod naming;
mod resolve;
mod typecheck;

use std::collections::HashMap;

use bazz_syntax::ast::{self, Deprecation};
use bazz_syntax::diagnostic::{Diagnostic, Severity};
use bazz_syntax::parser::parse;
use bazz_syntax::span::Span;

use crate::imports::{Import, ImportEdge, ImportId};
use crate::symbols::{FileId, NamespaceId, Program, Site, SymbolId};

/// The file that starts the program. Its top-level statements run.
pub const MAIN: &str = "main.bazz";

/// One file of a program.
pub struct SourceFile {
    /// The path from the root of the project, with `/` between folders:
    /// `main.bazz`, `Shapes/Circle.bazz`. The folder is compared with the
    /// namespace (W0001), and the file whose path is `main.bazz` is the
    /// script, in the global namespace.
    pub path: String,
    pub source: String,
}

/// A file with its syntax tree.
pub struct ParsedFile {
    pub path: String,
    pub source: String,
    pub ast: ast::File,
    /// A declaration file of the library, added to every program
    /// (`library::PROGRAM_SOURCES`): its members have no body, and its
    /// diagnostics, if it ever had one, would be a mistake of the compiler.
    pub library: bool,
}

/// A diagnostic and the file it points into.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDiagnostic {
    pub file: FileId,
    pub diagnostic: Diagnostic,
}

pub struct CheckResult {
    /// The files, in the order they were given, with their trees.
    pub files: Vec<ParsedFile>,
    /// Every diagnostic of every stage so far (lexer, parser, checker),
    /// file by file in the given order, in source order inside a file.
    pub diagnostics: Vec<FileDiagnostic>,
    /// What the checker found out, for the stages after it.
    pub program: Program,
}

impl CheckResult {
    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|found| found.diagnostic.severity == Severity::Error)
    }
}

/// Parses and checks a whole program.
///
/// It always checks every file, even when some have syntax errors: the
/// parser leaves `Error` nodes for what it could not read, and the checker
/// skips them quietly, so you see every mistake in one run.
pub fn check(files: &[SourceFile]) -> CheckResult {
    let mut parsed = Vec::new();
    let mut diagnostics = Vec::new();
    for (file, source_file) in files.iter().enumerate() {
        let (tree, found) = parse(&source_file.source);
        diagnostics.extend(
            found
                .into_iter()
                .map(|diagnostic| FileDiagnostic { file, diagnostic }),
        );
        parsed.push(ParsedFile {
            path: source_file.path.clone(),
            source: source_file.source.clone(),
            ast: tree,
            library: false,
        });
    }
    // The library classes are checked like the program's own files. They
    // come last, so a `FileId` below `files.len()` is always the program's.
    for file in library::program_files() {
        parsed.push(ParsedFile {
            path: file.path.to_string(),
            source: file.source.to_string(),
            ast: file.file.clone(),
            library: true,
        });
    }
    let mut context = Context {
        program: Program::new(),
        diagnostics,
        file_namespaces: Vec::new(),
        script_variables: HashMap::new(),
        namespaces_by_name: HashMap::new(),
        imports: Vec::new(),
        file_imports: vec![Vec::new(); parsed.len()],
        import_edges: Vec::new(),
        library_uses: Vec::new(),
    };
    // The classes the library declares in `Bazzulto` live in the namespace
    // the library already has, so they are found as the rest of it is.
    let library_namespace = context.program.library_namespace;
    context
        .namespaces_by_name
        .insert("Bazzulto".to_string(), library_namespace);
    collect::collect(&parsed, &mut context);
    hierarchy::resolve_headers(&parsed, &mut context);
    resolve::resolve_bodies(&parsed, &mut context);
    imports::finish(&parsed, &mut context);
    typecheck::check_types(&parsed, &mut context);
    flow::check_flow(&parsed, &mut context);
    deprecation::check_deprecations(&parsed, &mut context);
    // A stable sort: at the same place, the earlier stage stays first.
    context
        .diagnostics
        .sort_by_key(|found| (found.file, found.diagnostic.span.start));
    CheckResult {
        files: parsed,
        diagnostics: context.diagnostics,
        program: context.program,
    }
}

/// The name of the library type a built-in type is declared as: `"List"`
/// for any `List<T>`, `"String"` for a String, `None` for a type with no
/// declaration file (a tuple, a function). An editor asks it to find the
/// members, and the `///` docs, of the value under the cursor.
pub fn library_type_name(ty: &types::Type) -> Option<&'static str> {
    typecheck::declared_name(ty)
}

/// What the phases share while they run. `Program` is the part that is
/// handed on; the rest only matters while checking.
pub(crate) struct Context {
    pub(crate) program: Program,
    pub(crate) diagnostics: Vec<FileDiagnostic>,
    /// The namespace of each file, by `FileId`.
    pub(crate) file_namespaces: Vec<NamespaceId>,
    /// The top-level variables and constants of `main.bazz`, which code in
    /// its functions and classes can see (lookup step 3).
    pub(crate) script_variables: HashMap<String, SymbolId>,
    /// Namespaces by their dotted name. The global namespace is `""`, which
    /// no import can spell.
    pub(crate) namespaces_by_name: HashMap<String, NamespaceId>,
    pub(crate) imports: Vec<Import>,
    /// The top-level imports of each file, by `FileId`.
    pub(crate) file_imports: Vec<Vec<ImportId>>,
    pub(crate) import_edges: Vec<ImportEdge>,
    /// Uses of deprecated members of the built-in types, `String` or
    /// `Console`: they have no symbols, so phase C notes each use here
    /// (file, span, how to name it, section) for `deprecation.rs`.
    pub(crate) library_uses: Vec<(FileId, Span, String, Deprecation)>,
}

impl Context {
    pub(crate) fn report(&mut self, file: FileId, diagnostic: Diagnostic) {
        self.diagnostics.push(FileDiagnostic { file, diagnostic });
    }

    /// The namespace called `name`, made the first time it is asked for.
    pub(crate) fn namespace_named(&mut self, name: &str) -> NamespaceId {
        if let Some(&id) = self.namespaces_by_name.get(name) {
            return id;
        }
        let id = self.program.add_namespace(name);
        self.namespaces_by_name.insert(name.to_string(), id);
        id
    }
}

/// E0018: `name` at `at` is declared a second time; the first is at
/// `first`. Every phase that declares names reports duplicates this way.
pub(crate) fn duplicate(files: &[ParsedFile], at: Site, name: &str, first: Site) -> Diagnostic {
    Diagnostic::error(
        "E0018",
        format!("`{name}` is declared twice"),
        at.1,
        format!("the first `{name}` is {}", place(files, at.0, first)),
    )
    .with_help("give one of them another name, or remove one")
}

/// Where `site` is, said from inside file `from`: "on line 3", or
/// "in Shapes/Circle.bazz:3" when it is in another file.
pub(crate) fn place(files: &[ParsedFile], from: FileId, site: Site) -> String {
    let file = &files[site.0];
    let line = site.1.start_position(&file.source).line;
    if site.0 == from {
        format!("on line {line}")
    } else {
        format!("in {}:{line}", file.path)
    }
}

/// The span from `keyword`, written just before `span`, to the end of
/// `span`. The tree keeps the path of a `namespace` line but not the word
/// `namespace`; a diagnostic about the whole line needs both.
pub(crate) fn from_keyword(source: &str, span: Span, keyword: &str) -> Span {
    let start = source[..span.start].rfind(keyword).unwrap_or(span.start);
    Span::new(start, span.end)
}

#[cfg(test)]
mod tests;
