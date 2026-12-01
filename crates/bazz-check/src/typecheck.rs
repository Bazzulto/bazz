//! Phase C, check types: work out the type of every expression, and check
//! that each value fits where it is used.
//!
//! Entry point: `check_types`, called by `check` after phase B. The
//! `Checker` walks every body once, in order, and writes the type of each
//! expression to `Program::expression_types` and the type of each variable
//! to `Program::symbol_types`. docs/04-checker.md, "Type checking",
//! explains the ideas with diagrams.
//!
//! The work is split by topic:
//!
//! - `signatures`: the types of declarations, read before any body;
//! - `constants`: `const` values, which must be known at compile time;
//! - `classes`, `implementations` and `constructors`: the rules about
//!   overrides, interfaces and constructors;
//! - `statements`, `targets`, `expressions` and `inference`: the walk
//!   through the bodies, what an assignment may change, and the values
//!   that take their type from where they go;
//! - `calls`, `overloads`, `members`, `properties` and `library`: calls
//!   and the overload they mean, the members of a value, properties and
//!   indexers, and the built-in library (the one place that knows its
//!   names);
//! - `numbers`, `switch`, `enums` and `format`: sized numbers, `switch`,
//!   the values of enums, and the templates of `String.Format`;
//! - `exceptions`: `throw`, `try`, the `try` expression, and the rule
//!   that code that can throw is handled somewhere (spec chapter 10);
//! - `relations`: when a type fits another, and generic substitution;
//! - `narrowing` and `unstable`: what the checks in `if` conditions tell
//!   about `null`, and which variables they cannot tell about;
//! - `report`: the diagnostics shared by several of these.
//!
//! # Local inference, one direction at a time
//!
//! Most of the time a type flows up: `1 + 2` is an Int because both sides
//! are. Sometimes it flows down: in `var xs: List<Int> = []`, the `[]` has
//! nothing to look at, so it takes the type it is expected to have. Every
//! expression is checked with an optional *expected type* for this reason.
//! It is how `[]`, `null`, and the parameters of a lambda get their types.
//! This way of checking is called *bidirectional* type checking.

mod calls;
mod classes;
mod constants;
mod constructors;
mod enums;
mod exceptions;
mod expressions;
mod format;
mod implementations;
mod inference;
mod initializers;
mod library;
mod members;
mod narrowing;
mod numbers;
mod overloads;
mod properties;
mod relations;
pub(crate) mod report;
mod signatures;
mod statements;
mod switch;
mod targets;
mod unstable;

use std::collections::HashMap;

use bazz_syntax::ast::{self, Item, Member};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::symbols::{FileId, NamespaceId, Symbol, SymbolId, SymbolKind, Visibility};
use crate::types::{Type, TypeId};
use crate::{Context, ParsedFile, MAIN};

pub(crate) use library::{library_enums, library_interfaces, library_type, LIBRARY_TYPES};
pub(crate) use narrowing::Nullness;
pub(crate) use signatures::Tables;

pub(crate) fn check_types(files: &[ParsedFile], context: &mut Context) {
    let tables = signatures::collect(files, context);
    let mut checker = Checker::new(context, files, tables);
    checker.constants();
    checker.written_type_constraints();
    checker.same_parameters();
    checker.classes();
    checker.enums();
    // The script first: a function may read any variable of the script,
    // wherever it is declared, so every one needs its type before the
    // bodies of the declarations are checked.
    for (file, parsed) in files.iter().enumerate() {
        checker.enter(file);
        if parsed.path == MAIN {
            // The script may throw: an exception that leaves it is
            // uncaught, and stops the program (spec chapter 10).
            checker.frames.push(Frame {
                throws: true,
                ..Frame::new("the script".into(), Some(checker.common.nothing))
            });
            for item in &parsed.ast.items {
                if let Item::Statement(statement) = item {
                    checker.statement(statement);
                }
            }
            checker.frames.pop();
            checker.known.clear();
        }
    }
    for (file, parsed) in files.iter().enumerate() {
        checker.enter(file);
        for item in &parsed.ast.items {
            match item {
                Item::Function(function) => checker.function(function),
                Item::Class(class) => checker.class_bodies(class),
                Item::Enum(declaration) => checker.enum_bodies(declaration),
                Item::Interface(_) | Item::Statement(_) => {}
            }
        }
    }
}

/// The ids of the types every check needs, interned once.
pub(crate) struct Common {
    pub(crate) int: TypeId,
    pub(crate) float: TypeId,
    pub(crate) bool: TypeId,
    pub(crate) string: TypeId,
    pub(crate) error: TypeId,
    /// `Error?`: the Error of a result.
    pub(crate) maybe_error: TypeId,
    pub(crate) type_: TypeId,
    pub(crate) nothing: TypeId,
    pub(crate) null: TypeId,
    pub(crate) unknown: TypeId,
    /// The type parameter of the generic library methods, `Map` and
    /// `Reduce`: `Map<U>(f: (T) => U) List<U>`.
    pub(crate) u: SymbolId,
}

/// The function whose body is being checked: where `return` and `.Try()`
/// send their values.
pub(crate) struct Frame {
    /// How messages name it: `Half`, `this lambda`, `the script`.
    pub(crate) name: String,
    /// The declared result. `None` for a lambda that infers it.
    pub(crate) result: Option<TypeId>,
    /// For a lambda that infers its result: the type of its first `return`.
    pub(crate) returned: Option<TypeId>,
    /// False for a lambda whose result is not written: `.Try()` needs a
    /// result written with an Error (spec chapter 9), even where the place
    /// the lambda goes expects one.
    pub(crate) written: bool,
    /// Marked `throws`, or the script: an exception may leave it
    /// (spec chapter 10).
    pub(crate) throws: bool,
    /// A lambda that is not marked `throws` and goes where nothing says
    /// whether it may throw: it throws when its body does (`threw`).
    pub(crate) infers_throws: bool,
    pub(crate) threw: bool,
    /// How many `try` blocks with a `catch (e: Error)`, and `try`
    /// expressions, are around the code being checked: inside one, an
    /// exception is handled (`exceptions.rs`).
    pub(crate) covered: usize,
    /// How many `catch` blocks are around: inside one, `throw` alone
    /// throws again what it caught.
    pub(crate) catching: usize,
    /// The loops and `finally` blocks around, innermost last: `break`,
    /// `continue` and `return` may not leave a `finally` (E0076).
    pub(crate) exits: Vec<Exit>,
}

/// A statement around the code that a jump could leave.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Exit {
    Loop,
    Finally,
}

impl Frame {
    pub(crate) fn new(name: String, result: Option<TypeId>) -> Frame {
        Frame {
            name,
            result,
            returned: None,
            written: true,
            throws: false,
            infers_throws: false,
            threw: false,
            covered: 0,
            catching: 0,
            exits: Vec::new(),
        }
    }
}

/// The walk through the bodies of a whole program.
pub(crate) struct Checker<'a> {
    pub(crate) context: &'a mut Context,
    pub(crate) files: &'a [ParsedFile],
    pub(crate) tables: Tables<'a>,
    pub(crate) common: Common,
    pub(crate) file: FileId,
    pub(crate) namespace: NamespaceId,
    /// The class whose body is being checked.
    pub(crate) class: Option<SymbolId>,
    /// True in a static method or a static field: there is no `this`.
    pub(crate) is_static: bool,
    /// True in a constructor, where readonly fields may be set.
    pub(crate) in_constructor: bool,
    /// Set when the constructor being checked calls `base(...)`.
    pub(crate) base_called: bool,
    pub(crate) frames: Vec<Frame>,
    /// What the checks so far say about nullable variables (`narrowing`).
    pub(crate) known: HashMap<SymbolId, Nullness>,
    /// The statement being checked, quoted by some help lines.
    pub(crate) statement: Span,
    /// The lambdas being checked, innermost last. Inside one, only the
    /// variables it declares narrow (`narrowing`).
    pub(crate) lambdas: Vec<Span>,
}

impl<'a> Checker<'a> {
    fn new(context: &'a mut Context, files: &'a [ParsedFile], tables: Tables<'a>) -> Self {
        let types = &mut context.program.types;
        let error = types.intern(Type::Error);
        let u = context.program.add(Symbol {
            name: "U".into(),
            kind: SymbolKind::TypeParameter,
            visibility: Visibility::Public,
            site: None,
            parent: None,
        });
        let types = &mut context.program.types;
        let common = Common {
            int: types.intern(Type::Int),
            float: types.intern(Type::Float),
            bool: types.intern(Type::Bool),
            string: types.intern(Type::String),
            error,
            maybe_error: types.nullable(error),
            type_: types.intern(Type::Type),
            nothing: types.intern(Type::Nothing),
            null: types.intern(Type::Null),
            unknown: types.intern(Type::Unknown),
            u,
        };
        let namespace = context.file_namespaces[0];
        Checker {
            context,
            files,
            tables,
            common,
            file: 0,
            namespace,
            class: None,
            is_static: false,
            in_constructor: false,
            base_called: false,
            frames: Vec::new(),
            known: HashMap::new(),
            statement: Span::new(0, 0),
            lambdas: Vec::new(),
        }
    }

    pub(crate) fn enter(&mut self, file: FileId) {
        self.file = file;
        self.namespace = self.context.file_namespaces[file];
    }

    pub(crate) fn text(&self, span: Span) -> &'a str {
        span.text(&self.files[self.file].source)
    }

    /// The source of `span` for a message, or `None` when it is too long
    /// or spans lines, so the message speaks of "this" instead.
    pub(crate) fn short(&self, span: Span) -> Option<&'a str> {
        let text = self.text(span);
        (!text.contains('\n') && text.len() <= 40).then_some(text)
    }

    pub(crate) fn report(&mut self, diagnostic: Diagnostic) {
        self.context.report(self.file, diagnostic);
    }

    pub(crate) fn get(&self, id: TypeId) -> Type {
        self.context.program.types.get(id).clone()
    }

    pub(crate) fn intern(&mut self, ty: Type) -> TypeId {
        self.context.program.types.intern(ty)
    }

    /// The type as people write it, for messages.
    pub(crate) fn show(&self, id: TypeId) -> String {
        self.context
            .program
            .types
            .display(id, &self.context.program)
    }

    pub(crate) fn symbol_at(&self, span: Span) -> Option<SymbolId> {
        self.context
            .program
            .resolutions
            .get(&(self.file, span))
            .copied()
    }

    pub(crate) fn written(&self, ty: &ast::Type) -> TypeId {
        self.context
            .program
            .written_types
            .get(&(self.file, ty.span))
            .copied()
            .unwrap_or(self.common.unknown)
    }

    pub(crate) fn name_of(&self, symbol: SymbolId) -> &str {
        &self.context.program.symbol(symbol).name
    }

    /// The type of a variable, parameter, field or constant. A constant
    /// of another file may not be checked yet; it is checked on demand.
    pub(crate) fn symbol_type(&mut self, symbol: SymbolId) -> TypeId {
        if let Some(&ty) = self.context.program.symbol_types.get(&symbol) {
            return ty;
        }
        if self.tables.constants.contains_key(&symbol) {
            return self.constant_type(symbol);
        }
        self.common.unknown
    }

    pub(crate) fn set_symbol_type(&mut self, span: Span, ty: TypeId) {
        if let Some(symbol) = self.symbol_at(span) {
            self.context.program.symbol_types.insert(symbol, ty);
        }
    }

    /// The type of `this`: the class, with its own type parameters as
    /// arguments, so `Box<T>` inside `Box`.
    pub(crate) fn this_type(&mut self, class: SymbolId) -> TypeId {
        let info = self.context.program.class_info(class).expect("a class");
        let parameters: Vec<SymbolId> = info.type_parameters.clone();
        let arguments = parameters
            .into_iter()
            .map(|parameter| self.intern(Type::Parameter(parameter)))
            .collect();
        let ty = match self.context.program.symbol(class).kind {
            SymbolKind::Interface(_) => Type::Interface {
                symbol: class,
                arguments,
            },
            SymbolKind::Enum(_) => Type::Enum(class),
            _ => Type::Class {
                symbol: class,
                arguments,
            },
        };
        self.intern(ty)
    }

    /// A top-level function, or a method of the class being checked.
    pub(crate) fn function(&mut self, function: &ast::Function) {
        let Some(body) = &function.body else {
            return;
        };
        let result = self
            .symbol_at(function.name)
            .and_then(|symbol| self.context.program.signatures.get(&symbol))
            .map(|signature| signature.result);
        let name = self.text(function.name).to_string();
        self.frames.push(Frame {
            throws: function.throws.is_some(),
            ..Frame::new(name, result)
        });
        self.known.clear();
        self.block(body);
        self.frames.pop();
    }

    /// The bodies inside a class: field values, methods, the constructor.
    fn class_bodies(&mut self, class: &ast::Class) {
        self.class = self.symbol_at(class.name);
        for member in &class.members {
            self.is_static = false;
            match member {
                Member::Field(field) => {
                    self.is_static = field.is_static;
                    if let Some(value) = &field.value {
                        self.statement = value.span;
                        let ty = self.written(&field.ty);
                        let name = self.text(field.name);
                        let found = self.expression(value, Some(ty));
                        self.expect(found, ty, value, report::Place::Variable(name));
                    }
                }
                Member::Method(method) => {
                    self.is_static = method.is_static;
                    self.function(method);
                }
                Member::Constructor(constructor) => self.constructor(class, constructor),
                Member::Property(property) => {
                    self.is_static = property.is_static;
                    let ty = self.written(&property.ty);
                    let name = self.text(property.name);
                    self.accessors(name, &property.body, ty);
                }
                Member::Indexer(indexer) => {
                    let ty = self.written(&indexer.ty);
                    self.accessors("the indexer", &indexer.body, ty);
                }
                Member::Const(_) => {}
            }
        }
        self.class = None;
        self.is_static = false;
    }

    fn constructor(&mut self, class: &ast::Class, constructor: &ast::Constructor) {
        let result = match constructor.result {
            Some(_) => self.common.maybe_error,
            None => self.common.nothing,
        };
        let name = format!("the constructor of {}", self.text(class.name));
        self.frames.push(Frame {
            throws: constructor.throws.is_some(),
            ..Frame::new(name, Some(result))
        });
        self.in_constructor = true;
        self.base_called = false;
        self.known.clear();
        self.block(&constructor.body);
        self.in_constructor = false;
        self.frames.pop();
        self.base_call_required(class, Some(constructor));
    }
}

#[cfg(test)]
mod tests;
