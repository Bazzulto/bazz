//! Deprecation: warning W0013 wherever a declaration whose doc comment
//! has a `- Deprecated` section is used (spec chapter 19, "Deprecation").
//!
//! Entry point: `check_deprecations`, which runs after phase C. By then
//! every name has its symbol in `Program::resolutions` (phase B wrote the
//! plain names, phase C the members and the overload each call picked),
//! and every `new` and `base(...)` has its constructor in
//! `Program::constructor_calls`. So this pass does not look anything up:
//! it finds the deprecated declarations, then reads those two tables.
//!
//! The members of the built-in types (`String`, `List`, `Console`...) have
//! no symbols, so they are not among the resolutions: phase C notes each use
//! of a deprecated one in `Context::library_uses` (`typecheck/members.rs`),
//! and this pass turns the notes into warnings the same way. The library's
//! types as a whole and the values of its enums are symbols, and are marked
//! like yours (`builtin_types`).
//!
//! Why a pass of its own, and not a check in each place a name is used?
//! A name is used in a dozen places (a call, a type, a pattern, an
//! import...), and each would need the same question. Here it is asked
//! once, over the answers the checker already wrote down.
//!
//! Why the doc comment, and not a new piece of syntax? Deprecation never
//! changes what a program means, only what the compiler says about it, and
//! the doc comment is where a declaration already explains itself. The
//! library's declaration files carry `///` docs too, so the same section
//! deprecates a library declaration and one of yours.
//!
//! A use inside a deprecated declaration is not reported: code that is on
//! its way out may keep using other code on its way out, as in Rust.

use std::collections::HashMap;

use bazz_syntax::ast::{Deprecation, Doc, Item, Member, StatementKind};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::symbols::{FileId, Program, SymbolId, SymbolKind};
use crate::types::Type;
use crate::{Context, FileDiagnostic, ParsedFile};

pub(crate) fn check_deprecations(files: &[ParsedFile], context: &mut Context) {
    let mut marked = Marked::default();
    for (file, parsed) in files.iter().enumerate() {
        marked.file(file, &parsed.ast.items, &context.program);
    }
    marked.builtin_types(&context.program);
    let program = &context.program;
    let mut found = Vec::new();
    for (&(file, span), &symbol) in &program.resolutions {
        let Some(deprecation) = marked.symbols.get(&symbol) else {
            continue;
        };
        let declared_here = program.symbol(symbol).site == Some((file, span));
        if !declared_here && !marked.inside(file, span) {
            let name = format!("`{}`", program.symbol(symbol).name);
            found.push((file, warning(&name, span, deprecation)));
        }
    }
    // A member of a built-in type has no symbol: phase C noted each use.
    // The library's own files may use each other's deprecated members.
    for (file, span, label, deprecation) in &context.library_uses {
        if !files[*file].library && !marked.inside(*file, *span) {
            found.push((*file, warning(label, *span, deprecation)));
        }
    }
    for (&(file, span), &index) in &program.constructor_calls {
        let Some(class) = marked.constructed_class(program, file, span) else {
            continue;
        };
        if let Some(deprecation) = marked.constructors.get(&(class, index)) {
            if !marked.inside(file, span) {
                let name = format!("this constructor of `{}`", program.symbol(class).name);
                found.push((file, warning(&name, span, deprecation)));
            }
        }
    }
    for (file, diagnostic) in found {
        context
            .diagnostics
            .push(FileDiagnostic { file, diagnostic });
    }
}

/// W0013 for a use of `name` at `span`. The help line is the text of the
/// section, which says what to use instead.
fn warning(name: &str, span: Span, deprecation: &Deprecation) -> Diagnostic {
    let message = match &deprecation.since {
        Some(version) => format!("{name} is deprecated since {version}"),
        None => format!("{name} is deprecated"),
    };
    let help = if deprecation.text.is_empty() {
        "its documentation says what to use instead".to_string()
    } else {
        // A help line is one line: the section may run over several.
        deprecation
            .text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    Diagnostic::warning("W0013", message, span, "deprecated").with_help(help)
}

/// What the doc comments of the program mark as deprecated.
#[derive(Default)]
struct Marked {
    symbols: HashMap<SymbolId, Deprecation>,
    /// A constructor has no symbol: it is the class and its position
    /// among the constructors, as `Program::constructor_calls` counts.
    constructors: HashMap<(SymbolId, usize), Deprecation>,
    /// The span of every deprecated declaration, whose own uses are quiet.
    spans: Vec<(FileId, Span)>,
    /// Every class and its span, to find the class a `base(...)` is in.
    classes: Vec<(FileId, Span, SymbolId)>,
}

impl Marked {
    fn file(&mut self, file: FileId, items: &[Item], program: &Program) {
        // A declaration's symbol is the one resolved at its own name.
        let symbol = |name: Span| program.resolutions.get(&(file, name)).copied();
        for item in items {
            match item {
                Item::Function(function) => {
                    self.mark(file, &function.doc, symbol(function.name), function.span)
                }
                Item::Class(class) => {
                    let Some(id) = symbol(class.name) else {
                        continue;
                    };
                    self.mark(file, &class.doc, Some(id), class.span);
                    self.classes.push((file, class.span, id));
                    let mut constructors = 0;
                    for member in &class.members {
                        let (doc, name, span) = match member {
                            Member::Field(field) => (&field.doc, field.name, field.span),
                            Member::Method(method) => (&method.doc, method.name, method.span),
                            Member::Const(constant) => {
                                (&constant.doc, constant.name, constant.span)
                            }
                            Member::Property(property) => {
                                (&property.doc, property.name, property.span)
                            }
                            Member::Indexer(indexer) => {
                                (&indexer.doc, indexer.keyword, indexer.span)
                            }
                            Member::Constructor(constructor) => {
                                if let Some(deprecation) = deprecation(&constructor.doc) {
                                    self.constructors.insert((id, constructors), deprecation);
                                    self.spans.push((file, constructor.span));
                                }
                                constructors += 1;
                                continue;
                            }
                        };
                        self.mark(file, doc, symbol(name), span);
                    }
                }
                Item::Interface(interface) => {
                    self.mark(file, &interface.doc, symbol(interface.name), interface.span);
                    for method in &interface.methods {
                        self.mark(file, &method.doc, symbol(method.name), method.span);
                    }
                    for property in &interface.properties {
                        self.mark(file, &property.doc, symbol(property.name), property.span);
                    }
                }
                Item::Enum(enumeration) => {
                    self.mark(
                        file,
                        &enumeration.doc,
                        symbol(enumeration.name),
                        enumeration.span,
                    );
                    for value in &enumeration.values {
                        self.mark(file, &value.doc, symbol(value.name), value.span);
                    }
                    for method in &enumeration.methods {
                        self.mark(file, &method.doc, symbol(method.name), method.span);
                    }
                }
                Item::Statement(statement) => {
                    if let StatementKind::Const(constant) = &statement.kind {
                        self.mark(file, &constant.doc, symbol(constant.name), constant.span);
                    }
                }
            }
        }
    }

    /// A built-in type, `String` or `Console`, is deprecated as a whole:
    /// its symbol is the one every written use of the name resolves to.
    fn builtin_types(&mut self, program: &Program) {
        for declared in crate::library::declarations() {
            let doc = match declared.item {
                Item::Class(class) => &class.doc,
                Item::Interface(interface) => &interface.doc,
                Item::Enum(enumeration) => &enumeration.doc,
                _ => continue,
            };
            let Some(&symbol) = program.library.get(declared.name()) else {
                continue;
            };
            if let Some(deprecation) = deprecation(doc) {
                self.symbols.insert(symbol, deprecation);
            }
            // The values of a library enum are symbols too.
            if let Item::Enum(enumeration) = declared.item {
                let source = declared.file.source;
                let Some(info) = program.class_info(symbol) else {
                    continue;
                };
                for value in &enumeration.values {
                    let name = value.name.text(source);
                    if let (Some(deprecation), Some(&member)) =
                        (deprecation(&value.doc), info.members.get(name))
                    {
                        self.symbols.insert(member, deprecation);
                    }
                }
            }
        }
    }

    fn mark(&mut self, file: FileId, doc: &Option<Doc>, symbol: Option<SymbolId>, span: Span) {
        if let (Some(deprecation), Some(symbol)) = (deprecation(doc), symbol) {
            self.symbols.insert(symbol, deprecation);
            self.spans.push((file, span));
        }
    }

    fn inside(&self, file: FileId, span: Span) -> bool {
        self.spans.iter().any(|&(marked_file, marked)| {
            marked_file == file && marked.start <= span.start && span.end <= marked.end
        })
    }

    /// The class whose constructor the `new` or `base(...)` at `span`
    /// calls: the type of the `new` expression, or the base of the class
    /// the `base(...)` is written in.
    fn constructed_class(&self, program: &Program, file: FileId, span: Span) -> Option<SymbolId> {
        if let Some(&ty) = program.expression_types.get(&(file, span)) {
            if let Type::Class { symbol, .. } = program.types.get(ty) {
                return Some(*symbol);
            }
        }
        let &(_, _, class) = self.classes.iter().find(|&&(class_file, class_span, _)| {
            class_file == file && class_span.start <= span.start && span.end <= class_span.end
        })?;
        match &program.symbol(class).kind {
            SymbolKind::Class(info) => info.base,
            _ => None,
        }
    }
}

fn deprecation(doc: &Option<Doc>) -> Option<Deprecation> {
    doc.as_ref()?.deprecated.clone()
}

#[cfg(test)]
mod tests;
