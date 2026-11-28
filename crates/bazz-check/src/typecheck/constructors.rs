//! Constructors: `new C(...)`, `base(...)`, and the rule that a derived
//! class runs the constructor of its base (spec chapter 6).
//!
//! Entry points: `Checker::new_object`, `Checker::base_call_required`, and
//! `base(...)`, which `calls.rs` turns into a call of the base constructor.
//!
//! A constructor is called like a function, so its arguments are checked
//! by `check_arguments` like any other. What is special is the result: a
//! constructor declared `new(...) Error` can fail, so `new File(path)` is
//! a result, `(File, Error)`, and is used like one (spec chapter 9).

use bazz_syntax::ast::{self, Expression};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::symbols::SymbolId;
use crate::types::{Type, TypeId};

use super::calls::Callee;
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
        let (callee, fallible) = self.constructor_callee(class, written.span);
        let callee = callee.substitute(self, &map);
        self.check_arguments(&callee, &[], arguments, span);
        match fallible {
            true => {
                let pair = self.intern(Type::Tuple(vec![ty, self.common.error]));
                self.context.program.types.result(pair)
            }
            false => ty,
        }
    }

    /// The constructor of `class` as a callee, and whether it can fail. A
    /// class that declares none has one that takes nothing. Its visibility
    /// is checked as for any member (E0021).
    pub(crate) fn constructor_callee(&mut self, class: SymbolId, span: Span) -> (Callee, bool) {
        let name = self.name_of(class).to_string();
        let Some(constructor) = self.tables.constructors.get(&class) else {
            return (Callee::new(&name, Vec::new(), self.common.nothing), false);
        };
        let (parameters, fallible, visibility, params) = (
            constructor.parameters.clone(),
            constructor.fallible,
            constructor.visibility,
            constructor.params,
        );
        let visible =
            self.context
                .program
                .is_visible(visibility, Some(class), self.class, self.namespace);
        if !visible {
            let word = format!("{visibility:?}").to_lowercase();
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
        let result = match fallible {
            true => self.common.maybe_error,
            false => self.common.nothing,
        };
        let callee = Callee {
            params,
            ..Callee::new(&name, parameters, result)
        };
        (callee, fallible)
    }

    /// `base(...)`: the constructor of the base class, from a constructor.
    pub(crate) fn base_constructor(&mut self, span: Span) -> Option<Callee> {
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
        let (callee, _) = self.constructor_callee(symbol, span);
        Some(callee.substitute(self, &map))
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
        let Some(base_constructor) = self.tables.constructors.get(&base) else {
            return;
        };
        let needs_call = !base_constructor.parameters.is_empty() || base_constructor.fallible;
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
