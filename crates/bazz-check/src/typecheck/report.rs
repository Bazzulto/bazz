//! The diagnostics several parts of phase C share: a value that does not
//! fit (E0030, E0032, E0043), a nullable value used unchecked (E0031), and
//! code that needs an object where there is none (E0048).
//!
//! Entry point: `Checker::expect`, called wherever a value meets an
//! expected type: a `var` with a type, an argument, a `return`, a
//! condition, a list element.
//!
//! One mismatch can read three ways, and the most specific wins. `null`
//! in a `String` is E0030, because the fix is a `?`. A Float in an Int is
//! E0032, because the fix is `.ToInt()`. Everything else is E0043, which
//! names both types.

use bazz_syntax::ast::Expression;
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::types::{Type, TypeId};

use super::Checker;

/// Where a value is used, so the message can say it in the words of the
/// code: "declare `count` as a Float", "pass an Int here".
#[derive(Clone, Copy)]
pub(crate) enum Place<'n> {
    /// The value of `var name` or of the field `name`.
    Variable(&'n str),
    /// An argument of the function or method called `name`.
    Argument(&'n str),
    Return,
    /// An element of a list, or a value assigned somewhere.
    Element,
    Condition,
    /// The value of a `throw`.
    Thrown,
}

/// "an Int", "a List<Int>", "a value of type (Int, Error)".
pub(crate) fn a(ty: &str) -> String {
    match ty.chars().next() {
        Some('A' | 'E' | 'I' | 'O' | 'U') => format!("an {ty}"),
        Some(first) if first.is_ascii_alphabetic() => format!("a {ty}"),
        _ => format!("a value of type {ty}"),
    }
}

impl Checker<'_> {
    /// Checks that `value`, the type of `expression`, fits `expected`, and
    /// reports the mismatch if not. Returns whether it fits.
    pub(crate) fn expect(
        &mut self,
        value: TypeId,
        expected: TypeId,
        expression: &Expression,
        place: Place,
    ) -> bool {
        if self.fits(value, expected) {
            return true;
        }
        let span = expression.span;
        let text = self.short(span);
        let wanted = self.show(expected);
        let found = self.show(value);
        let it = text.map_or("this".to_string(), |text| format!("`{text}`"));
        let diagnostic = match (
            self.get(value),
            self.get(self.context.program.types.non_null(expected)),
        ) {
            (Type::Null, _) => {
                let (label, help) = match place {
                    Place::Variable(name) => (
                        format!("`{name}` is {}, which is never null", a(&wanted)),
                        format!("if it may be empty, declare it nullable: `var {name}: {wanted}? = null`"),
                    ),
                    _ => (
                        format!("{} is never null", a(&wanted)),
                        format!("if it may be empty, make the type nullable: `{wanted}?`"),
                    ),
                };
                Diagnostic::error(
                    "E0030",
                    format!(
                        "`null` cannot be stored in {} `{wanted}`",
                        if a(&wanted).starts_with("an ") {
                            "an"
                        } else {
                            "a"
                        }
                    ),
                    span,
                    label,
                )
                .with_help(help)
            }
            (Type::Float, Type::Int) => {
                let mut help = format!(
                    "convert it on purpose with `{}.ToInt()`",
                    text.unwrap_or("value")
                );
                if let Place::Variable(name) = place {
                    help.push_str(&format!(", or declare `{name}` as a Float"));
                }
                Diagnostic::error(
                    "E0032",
                    "a Float is used where an Int is expected",
                    span,
                    format!("{it} is a Float"),
                )
                .with_help(help)
            }
            (Type::Nothing, _) => Diagnostic::error(
                "E0043",
                format!("{it} has no value"),
                span,
                "this returns nothing",
            )
            .with_help("call it on a line of its own, or make it return a value"),
            (Type::Nullable(_), _)
                if self.fits(self.context.program.types.non_null(value), expected) =>
            {
                Diagnostic::error(
                    "E0043",
                    format!("{} is used where {} is expected", a(&found), a(&wanted)),
                    span,
                    format!("{it} may be null"),
                )
                .with_help(match text {
                    Some(text)
                        if matches!(expression.kind, bazz_syntax::ast::ExpressionKind::Name) =>
                    {
                        format!("check it first: `if {text} != null {{ ... }}`")
                    }
                    _ => "store it in a variable and check it first: `if x != null { ... }`".into(),
                })
            }
            _ => {
                let (message, help) = match place {
                    Place::Condition => (
                        format!("the condition is {}, not a Bool", a(&found)),
                        "a condition must be a Bool: compare the value, such as `count > 0`"
                            .to_string(),
                    ),
                    Place::Variable(name) => (
                        format!("{} is used where {} is expected", a(&found), a(&wanted)),
                        format!(
                            "give `{name}` {}, or declare it as {}",
                            a(&wanted),
                            a(&found)
                        ),
                    ),
                    Place::Argument(callee) => (
                        format!("{} is used where {} is expected", a(&found), a(&wanted)),
                        format!("{callee} takes {} here", a(&wanted)),
                    ),
                    // An Error returned in place of the value is the old
                    // way to fail; the one way now is to throw it.
                    Place::Return if self.is_error_type(value) => (
                        format!("{} is used where {} is expected", a(&found), a(&wanted)),
                        format!(
                            "to pass the Error on, throw it: `throw {}`, in a function marked `throws`",
                            text.unwrap_or("err")
                        ),
                    ),
                    Place::Return => (
                        format!("{} is used where {} is expected", a(&found), a(&wanted)),
                        format!("return {}, as the declaration says", a(&wanted)),
                    ),
                    Place::Element => (
                        format!("{} is used where {} is expected", a(&found), a(&wanted)),
                        format!("use {} here", a(&wanted)),
                    ),
                    Place::Thrown => (
                        format!("{} is thrown, but only an Error can be", a(&found)),
                        "throw an Error, such as `throw new Error(\"...\")`, or one of its classes, such as `IndexError`".to_string(),
                    ),
                };
                Diagnostic::error("E0043", message, span, format!("{it} is {}", a(&found)))
                    .with_help(help)
            }
        };
        self.report(diagnostic);
        false
    }

    /// Is `ty` an Error: `Error`, a class of the library's, or a class of
    /// the program derived from one?
    fn is_error_type(&self, ty: TypeId) -> bool {
        match self.get(ty) {
            Type::Error | Type::BuiltinError(_) => true,
            Type::Class { symbol, .. } => self.context.program.is_error_class(symbol),
            _ => false,
        }
    }

    /// Reports a value of type Nothing used as a value: `var x = Log()`.
    /// Returns whether it was one.
    pub(crate) fn no_value(&mut self, value: TypeId, expression: &Expression) -> bool {
        if self.get(value) != Type::Nothing {
            return false;
        }
        // Nothing fits no type, so any expected type gives the message.
        let expected = self.common.int;
        self.expect(value, expected, expression, Place::Element);
        true
    }

    /// E0031: a member, an index or an operator used on a value that may
    /// be null.
    pub(crate) fn may_be_null(&mut self, object: &Expression, ty: TypeId) {
        let shown = self.show(ty);
        let statement = self.short(self.statement).unwrap_or("...").to_string();
        let (message, help) = match self.short(object.span) {
            Some(text) if matches!(object.kind, bazz_syntax::ast::ExpressionKind::Name) => (
                format!("`{text}` may be null here"),
                format!("check it first: `if {text} != null {{ {statement} }}`"),
            ),
            Some(text) => (
                format!("`{text}` may be null here"),
                "store it in a variable and check it first: `if x != null { ... }`".to_string(),
            ),
            None => (
                "this value may be null here".to_string(),
                "store it in a variable and check it first: `if x != null { ... }`".to_string(),
            ),
        };
        let label = match self.short(object.span) {
            Some(text) => format!("`{text}` is {}", a(&shown)),
            None => format!("this is {}", a(&shown)),
        };
        self.report(Diagnostic::error("E0031", message, object.span, label).with_help(help));
    }

    /// E0048: code that needs an object, where there is none.
    pub(crate) fn no_object(&mut self, span: Span, message: String, label: String, help: &str) {
        self.report(Diagnostic::error("E0048", message, span, label).with_help(help));
    }

    /// The name of the method or function being checked, for messages:
    /// `Largest`, or `this code` at the top level.
    pub(crate) fn here(&self) -> String {
        self.frames
            .last()
            .map_or("this code".to_string(), |frame| frame.name.clone())
    }
}
