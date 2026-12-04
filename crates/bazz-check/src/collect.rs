//! Phase A, collect declarations: every namespace, every top-level
//! declaration and every class member, before any name is looked up.
//!
//! Entry point: `collect`, called by `check`. It also reports what can be
//! seen from the declarations alone: a name declared twice (E0018), a
//! statement outside `main.bazz` (E0025), a visibility that does not fit
//! the top level (E0024, E0053, W0003), and the namespace line rules
//! (W0001, W0004, E0060). The rules come from spec chapter 11. The members
//! of classes, structs, interfaces and enums are in `collect/members.rs`.
//!
//! Functions and methods may share a name, with other parameters (spec
//! chapter 4, "Overloading"). Their parameter types are not known yet in
//! this phase, so every function of the same name is kept, as an overload
//! of the first one (`Program::overloads`); phase C compares their
//! parameters.
//!
//! Why a phase of its own? A file may use a class declared further down,
//! or in a file the checker has not opened yet. If names were looked up
//! while reading, the answer would depend on the order of the files. So
//! phase A writes down everything that exists, and phase B looks names up
//! in a table that is already complete. A compiler that reads a program
//! more than once like this is called a *multi-pass* compiler.

use bazz_syntax::ast::{self, Item, StatementKind, VisibilityKind};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::symbols::{
    ClassInfo, FileId, NamespaceId, Site, Symbol, SymbolId, SymbolKind, Visibility,
};
use crate::{duplicate, from_keyword, naming, Context, ParsedFile, MAIN};

mod members;

pub(crate) fn collect(files: &[ParsedFile], context: &mut Context) {
    for file in 0..files.len() {
        let mut collector = Collector {
            context: &mut *context,
            files,
            file,
            namespace: None,
        };
        let namespace = collector.file_namespace();
        collector.namespace = Some(namespace);
        collector.context.file_namespaces.push(namespace);
        for item in &files[file].ast.items {
            collector.item(item);
        }
    }
}

struct Collector<'a> {
    context: &'a mut Context,
    files: &'a [ParsedFile],
    file: FileId,
    /// Set once the `namespace` line is read.
    namespace: Option<NamespaceId>,
}

impl<'a> Collector<'a> {
    fn source(&self) -> &'a str {
        &self.files[self.file].source
    }

    fn text(&self, span: Span) -> &'a str {
        span.text(self.source())
    }

    fn is_main(&self) -> bool {
        self.files[self.file].path == MAIN
    }

    fn report(&mut self, diagnostic: Diagnostic) {
        self.context.report(self.file, diagnostic);
    }

    /// The namespace of this file, from its `namespace` line. `main.bazz`
    /// is always in the global namespace, so a `namespace` line there is
    /// E0026; another file without the line is in it too, with W0004.
    fn file_namespace(&mut self) -> NamespaceId {
        let namespace_line = self.files[self.file].ast.namespace.as_ref();
        if self.is_main() {
            if let Some(path) = namespace_line {
                let span = from_keyword(self.source(), path.span, "namespace");
                self.report(
                    Diagnostic::error(
                        "E0026",
                        "main.bazz cannot have a `namespace` line",
                        span,
                        "main.bazz is in the global namespace",
                    )
                    .with_help("remove this line, and move what belongs to a namespace into a file of its own"),
                );
            }
            return self.context.namespace_named("");
        }
        let Some(path) = namespace_line else {
            self.missing_namespace_line();
            return self.context.namespace_named("");
        };
        for &segment in &path.segments {
            self.naming(segment, &naming::NAMESPACE);
        }
        let segments: Vec<&str> = path.segments.iter().map(|&s| self.text(s)).collect();
        if segments[0] == "Bazzulto" && !self.files[self.file].library {
            self.reserved_namespace(&segments, path.span);
        }
        self.check_folder(&segments, path.span);
        self.context.namespace_named(&segments.join("."))
    }

    /// E0060: `Bazzulto` and every namespace inside it belong to the
    /// library (spec chapter 11), so a namespace of your own cannot be one
    /// of them: a name of yours could then change what a library name
    /// means.
    fn reserved_namespace(&mut self, segments: &[&str], span: Span) {
        let written = segments.join(".");
        let suggestion = match segments {
            [_] => "MyApp".to_string(),
            [_, rest @ ..] => rest.join("."),
            [] => unreachable!("a path has a name"),
        };
        let span = from_keyword(self.source(), span, "namespace");
        self.report(
            Diagnostic::error(
                "E0060",
                format!("the namespace `{written}` belongs to the library"),
                span,
                "`Bazzulto` and the namespaces inside it are the standard library",
            )
            .with_help(format!(
                "name it after your program instead, such as `namespace {suggestion}`"
            )),
        );
    }

    /// W0004: a file other than `main.bazz` with no `namespace` line.
    fn missing_namespace_line(&mut self) {
        let path = &self.files[self.file].path;
        let folders: Vec<&str> = path.split('/').collect();
        // Suggest the folder, or the file's own name for a file at the root.
        let suggestion = match folders.len() {
            1 => path.trim_end_matches(".bazz").to_string(),
            n => folders[..n - 1].join("."),
        };
        self.report(
            Diagnostic::warning(
                "W0004",
                format!("`{path}` has no `namespace` line"),
                Span::new(0, 0),
                "without one, this file is in the global namespace",
            )
            .with_help(format!(
                "start the file with a `namespace` line, such as `namespace {suggestion}`"
            )),
        );
    }

    /// W0001: the folder of the file, read as dotted segments, should be
    /// the end of its namespace. A file at the root fits any namespace.
    fn check_folder(&mut self, namespace: &[&str], span: Span) {
        let path = &self.files[self.file].path;
        let mut folders: Vec<&str> = path.split('/').collect();
        folders.pop();
        if folders.is_empty() || namespace.ends_with(&folders) {
            return;
        }
        let folder = format!("{}/", folders.join("/"));
        let kept = folders.len().min(namespace.len());
        let move_to = format!("{}/", namespace[namespace.len() - kept..].join("/"));
        let span = from_keyword(self.source(), span, "namespace");
        self.report(
            Diagnostic::warning(
                "W0001",
                format!(
                    "namespace {} does not match the folder `{folder}`",
                    namespace.join(".")
                ),
                span,
                format!("this file is in the folder `{folder}`"),
            )
            .with_help(format!(
                "move the file to `{move_to}`, or change the namespace to end in `{}`",
                folders.join(".")
            )),
        );
    }

    fn item(&mut self, item: &Item) {
        match item {
            Item::Function(function) => {
                let visibility =
                    self.top_visibility(function.visibility, "a top-level function", function.name);
                self.naming(function.name, &naming::FUNCTION);
                self.declare(function.name, SymbolKind::Function, visibility, false);
            }
            Item::Class(class) => {
                let (what, rule) = match class.is_struct {
                    true => ("a top-level struct", &naming::STRUCT),
                    false => ("a top-level class", &naming::CLASS),
                };
                let visibility = self.top_visibility(class.visibility, what, class.name);
                self.naming(class.name, rule);
                let id = self.declare(
                    class.name,
                    SymbolKind::Class(ClassInfo::default()),
                    visibility,
                    false,
                );
                let info = self.class_body(id, class);
                self.context.program.symbol_mut(id).kind = SymbolKind::Class(info);
            }
            Item::Interface(interface) => {
                let visibility = self.top_visibility(
                    interface.visibility,
                    "a top-level interface",
                    interface.name,
                );
                self.naming(interface.name, &naming::INTERFACE);
                let id = self.declare(
                    interface.name,
                    SymbolKind::Interface(ClassInfo::default()),
                    visibility,
                    false,
                );
                let info = self.interface_body(id, interface);
                self.context.program.symbol_mut(id).kind = SymbolKind::Interface(info);
            }
            Item::Enum(declaration) => {
                let visibility = self.top_visibility(
                    declaration.visibility,
                    "a top-level enum",
                    declaration.name,
                );
                self.naming(declaration.name, &naming::ENUM);
                let id = self.declare(
                    declaration.name,
                    SymbolKind::Enum(ClassInfo::default()),
                    visibility,
                    false,
                );
                let info = self.enum_body(id, declaration);
                self.context.program.symbol_mut(id).kind = SymbolKind::Enum(info);
            }
            Item::Statement(statement) => self.top_statement(statement),
        }
    }

    /// A statement at the top level. In `main.bazz` its variables and
    /// constants become script variables; anywhere else only a constant
    /// or an import may be here (E0025).
    fn top_statement(&mut self, statement: &ast::Statement) {
        match &statement.kind {
            StatementKind::Import(_) => {}
            StatementKind::Const(constant) => {
                let visibility =
                    self.top_visibility(constant.visibility, "a top-level constant", constant.name);
                let is_main = self.is_main();
                self.naming(constant.name, &naming::CONSTANT);
                self.declare(constant.name, SymbolKind::Const, visibility, is_main);
            }
            StatementKind::Var { names, .. } if self.is_main() => {
                for &name in names {
                    if self.text(name) != "_" {
                        self.naming(name, &naming::VARIABLE);
                        self.declare(name, SymbolKind::Variable, Visibility::Internal, true);
                    }
                }
            }
            _ if self.is_main() => {}
            _ => {
                let path = &self.files[self.file].path;
                self.report(
                    Diagnostic::error(
                        "E0025",
                        format!("`{path}` has a statement at the top level"),
                        statement.span,
                        "only main.bazz runs statements",
                    )
                    .with_help("move it into a function, or into main.bazz"),
                );
            }
        }
    }

    /// The visibility of a top-level declaration (spec chapter 11). With
    /// no modifier it is internal: shared with its namespace. `protected`
    /// (E0024) and `private` (E0053) have no meaning here, `internal` says
    /// nothing new (W0003), and the script of `main.bazz` takes no
    /// modifier at all (E0053), since nobody imports it.
    fn top_visibility(
        &mut self,
        written: Option<ast::Visibility>,
        what: &str,
        name: Span,
    ) -> Visibility {
        let Some(written) = written else {
            return Visibility::Internal;
        };
        let word = self.text(written.span);
        let name = self.text(name);
        let diagnostic = match written.kind {
            VisibilityKind::Protected => Diagnostic::error(
                "E0024",
                format!("`protected` does not apply to {what}"),
                written.span,
                "there is no class to derive from here",
            )
            .with_help(format!(
                "remove `protected`: `{name}` is already visible to its whole namespace"
            )),
            _ if self.is_main() => Diagnostic::error(
                "E0053",
                format!("`{word}` does not apply to {what} of main.bazz"),
                written.span,
                "the script's declarations belong to the global namespace as they are",
            )
            .with_help(format!("remove `{word}`")),
            VisibilityKind::Private => Diagnostic::error(
                "E0053",
                format!("`private` does not apply to {what}"),
                written.span,
                "a top-level declaration belongs to its namespace",
            )
            .with_help(format!(
                "remove `private`: without a modifier, `{name}` is visible only in its namespace"
            )),
            VisibilityKind::Internal => Diagnostic::warning(
                "W0003",
                format!("`internal` on {what} is redundant"),
                written.span,
                "top-level declarations are already internal to their namespace",
            )
            .with_help("remove `internal`, or write `public` to share it with importers"),
            VisibilityKind::Public => return Visibility::Public,
        };
        self.report(diagnostic);
        Visibility::Internal
    }

    /// Makes the symbol of a top-level declaration and adds it to its
    /// namespace, or, for a `var` or `const` of `main.bazz`, to the script
    /// variables. The global namespace and the script's variables share one
    /// set of names. A second declaration with the same name is E0018; it still
    /// gets a symbol, so the names inside it resolve normally.
    fn declare(
        &mut self,
        name: Span,
        kind: SymbolKind,
        visibility: Visibility,
        script_variable: bool,
    ) -> SymbolId {
        let namespace = self.namespace.expect("the namespace line is read first");
        let text = self.text(name).to_string();
        let parent = Some(self.context.program.namespace(namespace).symbol);
        let id = self.symbol(name, kind, visibility, parent);
        let declarations = &self.context.program.namespace(namespace).declarations;
        let is_global = self.context.program.namespace(namespace).name.is_empty();
        let first = declarations.get(&text).copied().or_else(|| {
            is_global
                .then(|| self.context.script_variables.get(&text).copied())
                .flatten()
        });
        if let Some(first) = first.filter(|&first| self.overloads(first, id)) {
            self.context
                .program
                .overloads
                .entry(first)
                .or_insert_with(|| vec![first])
                .push(id);
            return id;
        }
        match first.and_then(|first| self.context.program.symbol(first).site) {
            Some(site) => self.duplicate(name, &text, site),
            None if script_variable => {
                self.context.script_variables.insert(text, id);
            }
            None => {
                let declarations = &mut self.context.program.namespace_mut(namespace).declarations;
                declarations.insert(text, id);
            }
        }
        id
    }

    fn symbol(
        &mut self,
        name: Span,
        kind: SymbolKind,
        visibility: Visibility,
        parent: Option<SymbolId>,
    ) -> SymbolId {
        let site = (self.file, name);
        let id = self.context.program.add(Symbol {
            name: self.text(name).to_string(),
            kind,
            visibility,
            site: Some(site),
            parent,
        });
        self.context.program.resolutions.insert(site, id);
        id
    }

    /// W0006, when the name at `span` does not follow `rule`.
    fn naming(&mut self, span: Span, rule: &naming::Rule) {
        if let Some(diagnostic) = naming::check(self.text(span), span, rule) {
            self.report(diagnostic);
        }
    }

    fn duplicate(&mut self, name: Span, text: &str, first: Site) {
        let diagnostic = duplicate(self.files, (self.file, name), text, first);
        self.report(diagnostic);
    }
}

#[cfg(test)]
mod tests;
