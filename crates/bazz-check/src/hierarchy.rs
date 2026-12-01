//! Phase B, part 1: the headers. Top-level imports, then what each class
//! derives from and implements, what each interface extends, and the
//! `where` constraints of classes and interfaces.
//!
//! Entry point: `resolve_headers`, called by `check` after phase A. The
//! bodies (`resolve.rs`) come after it, because looking up a name inside a
//! method may need the members of a base class, and the base class may be
//! declared in a file the walk has not reached yet.
//!
//! It reports a base that cannot be one (E0042), inheritance cycles
//! (E0041), and a constraint that is not an interface (E0038). The rules come from
//! spec chapters 6 and 7.

use bazz_syntax::ast::{self, Item, StatementKind};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::resolve::Walker;
use crate::symbols::{Program, SymbolId, SymbolKind};
use crate::types::Type;
use crate::{Context, FileDiagnostic, ParsedFile};

pub(crate) fn resolve_headers(files: &[ParsedFile], context: &mut Context) {
    for file in 0..files.len() {
        let mut walker = Walker::new(context, files, file);
        for item in &files[file].ast.items {
            match item {
                Item::Statement(ast::Statement {
                    kind: StatementKind::Import(import),
                    span,
                }) => {
                    let ids = walker.import(import, *span);
                    walker.context.file_imports[file].extend(ids);
                }
                Item::Class(class) => {
                    let header = Header::of_class(class);
                    walker.header(header, true);
                }
                Item::Interface(interface) => {
                    let header = Header::of_interface(interface);
                    walker.header(header, false);
                }
                _ => {}
            }
        }
    }
    break_cycles(context);
}

/// The part of a class or an interface this phase reads.
struct Header<'a> {
    name: Span,
    bases: &'a [ast::Type],
    constraints: &'a [ast::Constraint],
}

impl<'a> Header<'a> {
    fn of_class(class: &'a ast::Class) -> Self {
        Header {
            name: class.name,
            bases: &class.bases,
            constraints: &class.constraints,
        }
    }

    fn of_interface(interface: &'a ast::Interface) -> Self {
        Header {
            name: interface.name,
            bases: &interface.bases,
            constraints: &interface.constraints,
        }
    }
}

impl Walker<'_> {
    /// Resolves the bases and constraints of one class (`is_class`) or
    /// interface, and stores the bases in its `ClassInfo`.
    ///
    /// A class has at most one base class, and it comes first; every
    /// other base is an interface. An interface extends only interfaces.
    fn header(&mut self, header: Header, is_class: bool) {
        let Some(owner) = self.symbol_at(header.name) else {
            return;
        };
        let is_struct = self.context.program.is_struct(owner);
        self.push_type_parameters(Some(owner));
        let mut base = None;
        let mut interfaces = Vec::new();
        for (position, written) in header.bases.iter().enumerate() {
            let ty = self.lower(written);
            let text = self.text(written.span);
            // `Error` and its built-in classes are library types, but a
            // class may derive from them as from any class (spec chapter
            // 10), so here they are classes.
            let program = &self.context.program;
            let as_class = match program.types.get(ty).clone() {
                Type::Error => Type::Class {
                    symbol: program.error_class(),
                    arguments: Vec::new(),
                },
                Type::BuiltinError(class) => Type::Class {
                    symbol: program.library[class.name()],
                    arguments: Vec::new(),
                },
                other => other,
            };
            match as_class {
                Type::Interface { symbol, .. } => interfaces.push(symbol),
                Type::Class { symbol, .. } if self.context.program.is_struct(symbol) => self.report(
                    Diagnostic::error(
                        "E0042",
                        format!("`{text}` is a struct, and a struct cannot be a base"),
                        written.span,
                        "nothing derives from a struct",
                    )
                    .with_help(format!("make `{text}` a class to derive from it, or name an interface here")),
                ),
                Type::Class { .. } if is_struct => self.report(
                    Diagnostic::error(
                        "E0042",
                        format!("`{text}` is a class, but a struct implements only interfaces"),
                        written.span,
                        "a struct has no base class",
                    )
                    .with_help("name interfaces here, or make this type a class"),
                ),
                Type::Class { symbol, .. } if is_class && position == 0 => base = Some(symbol),
                Type::Class { .. } if is_class => self.report(
                    Diagnostic::error(
                        "E0042",
                        format!("`{text}` is a class, but only the first base can be a class"),
                        written.span,
                        "a class has one base class at most, and it comes first",
                    )
                    .with_help(format!("put `{text}` first, or name an interface here")),
                ),
                Type::Class { .. } => self.report(
                    Diagnostic::error(
                        "E0042",
                        format!("`{text}` is a class, but an interface extends only interfaces"),
                        written.span,
                        "this is a class",
                    )
                    .with_help("name interfaces here; a class implements an interface, not the other way round"),
                ),
                Type::Unknown => {}
                _ => self.report(
                    Diagnostic::error(
                        "E0042",
                        format!("`{text}` cannot be a base"),
                        written.span,
                        "a base is a class or an interface",
                    )
                    .with_help("derive from a class, or implement an interface"),
                ),
            }
        }
        let info = self
            .context
            .program
            .class_info_mut(owner)
            .expect("a class or interface");
        info.base = base;
        info.interfaces = interfaces;
        let own = info.type_parameters.clone();
        self.constraints(header.constraints, &own);
        self.scopes.pop();
    }

    /// `where T : IHasArea`: `T` must be a type parameter of this very
    /// declaration (`own`), and what comes after `:` must be interfaces.
    /// Anything else there, a class or a type such as `Int`, is E0038
    /// (spec chapter 7). A method's `where` constrains only its own type
    /// parameters, never those of its class.
    pub(crate) fn constraints(&mut self, constraints: &[ast::Constraint], own: &[SymbolId]) {
        for constraint in constraints {
            let name = self.text(constraint.parameter);
            let parameter = own
                .iter()
                .copied()
                .find(|&id| self.context.program.symbol(id).name == name);
            match parameter {
                Some(parameter) => self.record(constraint.parameter, parameter),
                None => self.report(
                    Diagnostic::error(
                        "E0010",
                        format!("`{name}` is not defined"),
                        constraint.parameter,
                        "no type parameter of this declaration has this name",
                    )
                    .with_help("name one of the type parameters written between `<` and `>`"),
                ),
            }
            for written in &constraint.interfaces {
                let ty = self.lower(written);
                let (message, help) = match self.context.program.types.get(ty) {
                    Type::Interface { .. } | Type::Unknown => continue,
                    Type::Class { symbol, .. } => {
                        let class = self.context.program.symbol(*symbol).name.clone();
                        (
                            format!("`{class}` is a class, but a constraint must be an interface"),
                            format!("declare an interface with the methods you need, implement it in {class}, and name it here"),
                        )
                    }
                    _ => {
                        let text = self.text(written.span);
                        (
                            format!("`{text}` is not an interface, but a constraint must be one"),
                            "declare an interface with the methods you need, and name it here"
                                .to_string(),
                        )
                    }
                };
                self.report(
                    Diagnostic::error("E0038", message, written.span, "`where` takes an interface")
                        .with_help(help),
                );
            }
        }
    }
}

/// E0041: a class or interface that, through its bases, inherits from
/// itself (spec chapter 6).
///
/// For each class and interface, a search follows its bases and looks for
/// a way back to it. A cycle found is reported at the declaration that
/// starts the search, and broken there by removing the base that leads into
/// it, so every later step (member lookup, `protected`) can follow bases
/// without ever looping.
fn break_cycles(context: &mut Context) {
    let program = &mut context.program;
    let candidates: Vec<SymbolId> = program
        .symbol_ids()
        .filter(|&id| program.class_info(id).is_some())
        .collect();
    for start in candidates {
        while let Some(path) = cycle_from(program, start) {
            let names: Vec<&str> = path
                .iter()
                .map(|&id| program.symbol(id).name.as_str())
                .collect();
            let what = match program.symbol(start).kind {
                SymbolKind::Class(_) => "class",
                _ => "interface",
            };
            let site = program.symbol(start).site.expect("a declared class");
            let diagnostic = Diagnostic::error(
                "E0041",
                format!(
                    "`{}` inherits from itself: {}",
                    names[0],
                    names.join(" -> ")
                ),
                site.1,
                format!("this {what} is part of an inheritance cycle"),
            )
            .with_help("change one of the bases, so that none of them leads back here");
            let into_cycle = path[1];
            let info = program.class_info_mut(start).expect("a class or interface");
            if info.base == Some(into_cycle) {
                info.base = None;
            }
            info.interfaces.retain(|&id| id != into_cycle);
            context.diagnostics.push(FileDiagnostic {
                file: site.0,
                diagnostic,
            });
        }
    }
}

/// A path of bases from `start` back to `start`, if there is one.
fn cycle_from(program: &Program, start: SymbolId) -> Option<Vec<SymbolId>> {
    let mut path = vec![start];
    let mut visited = Vec::new();
    find_way_back(program, start, start, &mut path, &mut visited).then_some(path)
}

fn find_way_back(
    program: &Program,
    from: SymbolId,
    start: SymbolId,
    path: &mut Vec<SymbolId>,
    visited: &mut Vec<SymbolId>,
) -> bool {
    // `Error` and its built-in classes have no bases of the program, so no
    // cycle goes through them.
    let Some(info) = program.class_info(from) else {
        return false;
    };
    for next in info.base.into_iter().chain(info.interfaces.iter().copied()) {
        path.push(next);
        if next == start {
            return true;
        }
        if !visited.contains(&next) {
            visited.push(next);
            if find_way_back(program, next, start, path, visited) {
                return true;
            }
        }
        path.pop();
    }
    false
}

#[cfg(test)]
mod tests;
