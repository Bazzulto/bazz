//! Constructors: `new C(...)`, `base(...)`, and the rule that a derived
//! class runs the constructor of its base (spec chapter 6). Object
//! initializers, `new Point { x = 1 }`, are in `initializers.rs`.
//!
//! Entry points: `Checker::new_object`, `Checker::base_call_required`, and `base(...)`, which `calls.rs` turns
//! into a call of the base constructor. A class may have several
//! constructors; a call picks one the way it picks an overload
//! (`overloads.rs`).
//!
//! A constructor is called like a function, so its arguments are checked
//! by `check_arguments` like any other. It has no result: `new File(path)`
//! is a `File`. A constructor that can fail is marked `throws`, and then
//! `new File(path)` is code that can throw (spec chapter 10).

use bazz_syntax::ast::{self, Expression};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::symbols::SymbolId;
use crate::types::{Type, TypeId};

use super::calls::Callee;
use super::signatures::Constructor;
use super::Checker;

impl Checker<'_> {
    /// Notes a use of a deprecated constructor of a built-in class, which
    /// has no symbol for `deprecation.rs` to find (W0013).
    fn note_constructor_deprecation(&mut self, callee: &Callee, span: Span) {
        let label = format!("this constructor of `{}`", callee.name);
        self.note_deprecated_use(span, label, &callee.deprecation);
    }

    /// `new C(arguments)`, of type `C`. An abstract class and an interface
    /// have no instances (E0047).
    pub(crate) fn new_object(
        &mut self,
        written: &bazz_syntax::ast::Type,
        arguments: &[Expression],
        span: Span,
    ) -> TypeId {
        let ty = self.written(written);
        let (symbol, abstract_kind) = match self.get(ty) {
            Type::Class { symbol, .. } => {
                let found = self.tables.classes.get(&symbol);
                let is_abstract = found.is_some_and(|(_, class)| class.is_abstract);
                // A class of the library files whose members are all
                // static, such as `Math`, has no objects (spec chapter 15).
                let is_library = found.is_none_or(|&(file, class)| {
                    self.files[file].library
                        && class.members.iter().all(|member| match member {
                            ast::Member::Method(function) => function.is_static,
                            ast::Member::Property(property) => property.is_static,
                            ast::Member::Field(field) => field.is_static,
                            ast::Member::Const(_) => true,
                            _ => false,
                        })
                });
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
                    self.note_constructor_deprecation(&callee, span);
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
        self.record_constructor(Some(&callee), span);
        self.check_arguments(&callee, &[], arguments, span);
        if callee.throws {
            let what = format!("new {}(...)", self.text(written.span));
            let label = format!("the constructor of {} is marked `throws`", self.show(ty));
            self.throwing(span, &what, label, self.short(span));
        }
        ty
    }

    /// The constructors of `class` this code may call, as callees that
    /// give nothing: `new_object` gives the object. A class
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
            .enumerate()
            .filter(|&(_, (_, visible))| visible || !any_visible)
            .map(|(index, (constructor, _))| Callee {
                params: constructor.params,
                constructor: Some(index),
                throws: constructor.throws,
                ..Callee::new(&name, constructor.parameters.clone(), self.common.nothing)
            })
            .collect()
    }

    /// Writes down which constructor the `new` or `base(...)` at `span`
    /// calls, for the stages after the checker.
    pub(crate) fn record_constructor(&mut self, callee: Option<&Callee>, span: Span) {
        if let Some(index) = callee.and_then(|callee| callee.constructor) {
            self.context
                .program
                .constructor_calls
                .insert((self.file, span), index);
        }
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
        if let Some(callee) = self.library_constructor(base) {
            // `base(message)` of a class derived from `Error` or one of
            // its built-in classes (spec chapter 9).
            self.note_constructor_deprecation(&callee, span);
            self.base_called = true;
            return Some(vec![callee]);
        }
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

    /// E0071 for a base constructor marked `throws` that runs by itself,
    /// with no `base(...)`: the constructor that runs it must be marked
    /// `throws` too, and a class needs one to be.
    fn base_throws_by_itself(
        &mut self,
        class: &ast::Class,
        constructor: Option<&ast::Constructor>,
        base: SymbolId,
    ) {
        let (name, base_name) = (self.text(class.name), self.name_of(base).to_string());
        let label = format!("the constructor of {base_name} is marked `throws`, and runs here");
        let diagnostic = match constructor {
            Some(constructor) => Diagnostic::error(
                "E0071",
                format!("the constructor of `{name}` can throw, and is not marked `throws`"),
                self.new_keyword(constructor),
                label,
            )
            .with_help("mark the constructor `new(...) throws`"),
            None => Diagnostic::error(
                "E0071",
                format!("`{name}` has no constructor marked `throws` to run its base"),
                class.name,
                label,
            )
            .with_help("add a constructor marked `throws`: `public new() throws { }`"),
        };
        self.report(diagnostic);
    }

    /// The word `new` of a constructor, where its diagnostics point.
    fn new_keyword(&self, constructor: &ast::Constructor) -> Span {
        let source = &self.files[self.file].source;
        let at = source[constructor.span.start..]
            .find("new")
            .map_or(constructor.span.start, |at| constructor.span.start + at);
        Span::new(at, at + 3)
    }

    /// E0059: a derived class whose base constructor needs arguments must
    /// call `base(...)` in its constructor.
    pub(crate) fn base_call_required(
        &mut self,
        class: &ast::Class,
        constructor: Option<&ast::Constructor>,
    ) {
        // Rust builds the classes of the library, base included.
        if self.files[self.file].library {
            return;
        }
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
        // `Error` and its built-in classes take a message: their one
        // constructor never runs by itself.
        let library_base: Vec<Constructor> = Vec::new();
        let base_constructors = match self.tables.constructors.get(&base) {
            Some(constructors) => constructors,
            None if self.context.program.class_info(base).is_none()
                && self.context.program.is_error_class(base) =>
            {
                &library_base
            }
            None => return,
        };
        // One constructor that takes nothing runs by itself.
        let by_itself = base_constructors
            .iter()
            .find(|constructor| constructor.parameters.is_empty());
        if constructor.is_some() && self.base_called {
            return;
        }
        if let Some(by_itself) = by_itself {
            let throws = constructor.is_some_and(|constructor| constructor.throws.is_some());
            if by_itself.throws && !throws {
                self.base_throws_by_itself(class, constructor, base);
            }
            return;
        }
        let (name, base_name) = (self.text(class.name), self.name_of(base).to_string());
        let diagnostic = match constructor {
            Some(constructor) => Diagnostic::error(
                "E0059",
                format!("the constructor of `{name}` does not call `base(...)`"),
                self.new_keyword(constructor),
                format!("the constructor of {base_name} needs to run"),
            )
            .with_help("call it first thing in the constructor: `base(...)`"),
            None => Diagnostic::error(
                "E0059",
                format!("`{name}` has no constructor to call `base(...)`"),
                class.name,
                format!("the constructor of {base_name} needs arguments"),
            )
            .with_help("add a constructor that calls it: `public new(...) { base(...) }`"),
        };
        self.report(diagnostic);
    }
}
