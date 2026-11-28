//! Constructors: `new C(...)`, `new Point { x = 1 }`, `base(...)`, and the
//! rule that a derived class runs the constructor of its base (spec
//! chapter 6).
//!
//! Entry points: `Checker::new_object`, `Checker::initializer`,
//! `Checker::base_call_required`, and `base(...)`, which `calls.rs` turns
//! into a call of the base constructor. A class may have several
//! constructors; a call picks one the way it picks an overload
//! (`overloads.rs`).
//!
//! A constructor is called like a function, so its arguments are checked
//! by `check_arguments` like any other. What is special is the result: a
//! constructor declared `new(...) Error` can fail, so `new File(path)` is
//! a result, `(File, Error)`, and is used like one (spec chapter 9).

use std::collections::HashMap;

use bazz_syntax::ast::{self, Expression, ExpressionKind, ObjectField};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::symbols::{SymbolId, SymbolKind};
use crate::types::{Type, TypeId};

use super::calls::Callee;
use super::members::Member;
use super::report::Place;
use super::Checker;

impl Checker<'_> {
    /// `new C(arguments)`: `C`, or `(C, Error)` when its constructor can
    /// fail. An abstract class and an interface have no instances (E0047).
    pub(crate) fn new_object(
        &mut self,
        written: &bazz_syntax::ast::Type,
        arguments: &[Expression],
        span: Span,
    ) -> TypeId {
        let ty = self.written(written);
        let (symbol, abstract_kind) = match self.get(ty) {
            Type::Class { symbol, .. } => {
                let is_abstract = self
                    .tables
                    .classes
                    .get(&symbol)
                    .is_some_and(|(_, class)| class.is_abstract);
                let is_library = !self.tables.classes.contains_key(&symbol);
                let kind = match (is_abstract, is_library) {
                    (true, _) => Some("an abstract class"),
                    (_, true) => Some("a library class with only static functions"),
                    _ => None,
                };
                (Some(symbol), kind)
            }
            Type::Unknown => (None, None),
            Type::Interface { .. } => (None, Some("an interface")),
            Type::Enum(_) => (None, Some("an enum")),
            _ => match self.library_constructor(ty) {
                Some(callee) => {
                    self.check_arguments(&callee, &[], arguments, span);
                    return ty;
                }
                None => (None, Some("a built-in type")),
            },
        };
        if let Some(kind) = abstract_kind {
            let shown = self.show(ty);
            self.report(
                Diagnostic::error(
                    "E0047",
                    format!("`{shown}` cannot be created with `new`"),
                    written.span,
                    format!("`{shown}` is {kind}"),
                )
                .with_help(match kind {
                    "a built-in type" => {
                        "write a value of it directly, such as `0`, `\"\"` or `[]`"
                    }
                    "a library class with only static functions" => {
                        "call its static functions, such as `Console.WriteLine(...)`"
                    }
                    "an enum" => "use one of its values, such as `Color.Red`",
                    _ => "create an instance of a class that derives from it or implements it",
                }),
            );
        }
        let Some(class) = symbol.filter(|_| abstract_kind.is_none()) else {
            for argument in arguments {
                self.expression(argument, None);
            }
            return self.common.unknown;
        };
        let map = self.arguments_of(ty);
        let overloads = self
            .constructor_callees(class, written.span)
            .into_iter()
            .map(|callee| callee.substitute(self, &map))
            .collect();
        let Some(callee) = self.choose(overloads, arguments, span) else {
            return ty;
        };
        self.check_arguments(&callee, &[], arguments, span);
        match callee.result == self.common.maybe_error {
            true => {
                let pair = self.intern(Type::Tuple(vec![ty, self.common.error]));
                self.context.program.types.result(pair)
            }
            false => ty,
        }
    }

    /// `new Point { x = 1, y = 2 }`: an object made by the constructor that
    /// takes nothing, then each listed field or property set, as by an
    /// assignment (spec chapter 6, "Structs"). It works on structs; on any
    /// other type it is E0067.
    pub(crate) fn initializer(&mut self, written: &ast::Type, fields: &[ObjectField]) -> TypeId {
        let ty = self.written(written);
        let symbol = match self.get(ty) {
            Type::Class { symbol, .. } if self.context.program.is_struct(symbol) => symbol,
            other => {
                if other != Type::Unknown {
                    let shown = self.show(ty);
                    self.report(
                        Diagnostic::error(
                            "E0067",
                            "an object initializer needs a struct",
                            written.span,
                            format!("`{shown}` is not a struct"),
                        )
                        .with_help(format!(
                            "call a constructor, `new {shown}(...)`, and set the fields after it"
                        )),
                    );
                }
                for field in fields {
                    self.expression(&field.value, None);
                }
                return self.common.unknown;
            }
        };
        let made = self.new_object(written, &[], written.span);
        let map = self.arguments_of(ty);
        let mut seen: HashMap<&str, Span> = HashMap::new();
        for field in fields {
            let text = self.text(field.name);
            if let Some(&first) = seen.get(text) {
                let diagnostic = crate::duplicate(
                    self.files,
                    (self.file, field.name),
                    text,
                    (self.file, first),
                );
                self.report(diagnostic);
            }
            seen.insert(text, field.name);
            let expected = self.initialized(symbol, field.name, &map);
            let found = self.expression(&field.value, expected);
            if let Some(expected) = expected {
                self.expect(found, expected, &field.value, Place::Variable(text));
            }
        }
        made
    }

    /// The type a field of an initializer must have, or `None` when it
    /// cannot be set there (reported).
    fn initialized(
        &mut self,
        class: SymbolId,
        name: Span,
        map: &super::relations::Bindings,
    ) -> Option<TypeId> {
        let text = self.text(name);
        let Some(member) = self.context.program.find_member(class, text) else {
            let shown = self.name_of(class).to_string();
            self.report(
                Diagnostic::error(
                    "E0010",
                    format!("`{text}` is not defined in {shown}"),
                    name,
                    format!("{shown} has no field with this name"),
                )
                .with_help(
                    "check the spelling; an initializer sets the fields the struct declares",
                ),
            );
            return None;
        };
        self.visible_member(member, name);
        match self.context.program.symbol(member).kind {
            SymbolKind::Field => {
                let target = Expression {
                    kind: ExpressionKind::Name,
                    span: name,
                };
                self.readonly(member, &target, false);
            }
            SymbolKind::Property => {
                self.settable(member, name, false);
            }
            _ => {
                self.cannot_assign(member, name);
                return None;
            }
        }
        match self.declared_member(member, map) {
            Member::Value(ty) => Some(ty),
            _ => None,
        }
    }

    /// The constructors of `class` this code may call, as callees: their
    /// result is `Error?` for one that can fail, nothing otherwise. A class
    /// that declares none has one that takes nothing. When none of them is
    /// visible here, that is E0021, and all of them are returned, so the
    /// arguments are still checked.
    pub(crate) fn constructor_callees(&mut self, class: SymbolId, span: Span) -> Vec<Callee> {
        let name = self.name_of(class).to_string();
        let Some(constructors) = self.tables.constructors.get(&class).cloned() else {
            return vec![Callee::new(&name, Vec::new(), self.common.nothing)];
        };
        let visible: Vec<bool> = constructors
            .iter()
            .map(|constructor| {
                self.context.program.is_visible(
                    constructor.visibility,
                    Some(class),
                    self.class,
                    self.namespace,
                )
            })
            .collect();
        if !visible.contains(&true) {
            let word = format!("{:?}", constructors[0].visibility).to_lowercase();
            self.report(
                Diagnostic::error(
                    "E0021",
                    format!("the constructor of `{name}` is {word}"),
                    span,
                    "it cannot be called from here",
                )
                .with_help(format!(
                    "make the constructor `public` in {name}, or create the object inside {name}"
                )),
            );
        }
        let any_visible = visible.contains(&true);
        constructors
            .iter()
            .zip(visible)
            .filter(|&(_, visible)| visible || !any_visible)
            .map(|(constructor, _)| {
                let result = match constructor.fallible {
                    true => self.common.maybe_error,
                    false => self.common.nothing,
                };
                Callee {
                    params: constructor.params,
                    ..Callee::new(&name, constructor.parameters.clone(), result)
                }
            })
            .collect()
    }

    /// `base(...)`: the constructors of the base class, from a constructor.
    /// The call picks one of them, as `new` does.
    pub(crate) fn base_constructor(&mut self, span: Span) -> Option<Vec<Callee>> {
        if !self.in_constructor {
            self.no_object(
                span,
                "`base(...)` is used outside a constructor".into(),
                "only a constructor can run the base constructor".into(),
                "call it first thing in the constructor: `new(...) { base(...) }`",
            );
            return None;
        }
        let base = self.base_type(span)?;
        let Type::Class { symbol, .. } = self.get(base) else {
            return None;
        };
        self.base_called = true;
        let map = self.arguments_of(base);
        let callees = self.constructor_callees(symbol, span);
        Some(
            callees
                .into_iter()
                .map(|callee| callee.substitute(self, &map))
                .collect(),
        )
    }

    /// E0059: a derived class whose base constructor needs arguments, or
    /// can fail, must call `base(...)` in its constructor.
    pub(crate) fn base_call_required(
        &mut self,
        class: &ast::Class,
        constructor: Option<&ast::Constructor>,
    ) {
        let Some(symbol) = self.symbol_at(class.name) else {
            return;
        };
        let Some(base) = self
            .context
            .program
            .class_info(symbol)
            .and_then(|info| info.base)
        else {
            return;
        };
        let Some(base_constructors) = self.tables.constructors.get(&base) else {
            return;
        };
        // One constructor that takes nothing and cannot fail runs by itself.
        let needs_call = !base_constructors
            .iter()
            .any(|constructor| constructor.parameters.is_empty() && !constructor.fallible);
        if !needs_call || (constructor.is_some() && self.base_called) {
            return;
        }
        let (name, base_name) = (self.text(class.name), self.name_of(base).to_string());
        let diagnostic = match constructor {
            Some(constructor) => {
                let source = &self.files[self.file].source;
                let at = source[constructor.span.start..]
                    .find("new")
                    .map_or(constructor.span.start, |at| constructor.span.start + at);
                Diagnostic::error(
                    "E0059",
                    format!("the constructor of `{name}` does not call `base(...)`"),
                    Span::new(at, at + 3),
                    format!("the constructor of {base_name} needs to run"),
                )
                .with_help("call it first thing in the constructor: `base(...)`")
            }
            None => Diagnostic::error(
                "E0059",
                format!("`{name}` has no constructor to call `base(...)`"),
                class.name,
                format!("the constructor of {base_name} needs arguments, or can fail"),
            )
            .with_help("add a constructor that calls it: `public new(...) { base(...) }`"),
        };
        self.report(diagnostic);
    }
}
