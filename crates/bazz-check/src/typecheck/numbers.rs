//! Numbers: the type of a number literal, and arithmetic between the
//! sized number types (spec chapter 3, "Sized numbers").
//!
//! Entry points: `Checker::number_literal` (`200` where a Byte is
//! expected, and E0063 when it does not fit), `Checker::operands` (the two
//! sides of an operator, where a literal takes the type of the other side)
//! and `Checker::arithmetic` (the type of `a + b`).
//!
//! The rule is short on purpose. Arithmetic works between two values of
//! the same type, so `Int32 + Int64` is E0045 and you convert one side
//! yourself, with `x.ToInt64()`. Why so strict? Each implicit conversion
//! between sizes is a place where a value can silently stop fitting. The
//! one exception is the Int to Float conversion, which Bazz had before
//! sized numbers and which never loses anything that matters in practice.
//! A literal is not a value of a type yet, so it adapts: in `b + 1`, with
//! `b` a Byte, the `1` is a Byte too.

use bazz_syntax::ast::Expression;
use bazz_syntax::diagnostic::Diagnostic;

use crate::types::{Type, TypeId};

use super::library::is_number;
use super::overloads::{literal, Literal};
use super::Checker;

impl Checker<'_> {
    /// The type of `expression` if it is a number literal, such as `200`,
    /// `-1` or `1.5`: its natural type (Int or Float), or the sized type
    /// `expected` asks for when it fits there. One that does not fit is
    /// E0063, and still gets the expected type, so the mistake is reported
    /// once.
    pub(crate) fn number_literal(
        &mut self,
        expression: &Expression,
        expected: Option<TypeId>,
    ) -> Option<TypeId> {
        let value = literal(expression)?;
        let natural = match value {
            Literal::Integer(_) => self.common.int,
            Literal::Float(_) => self.common.float,
        };
        let Some(expected) = expected.map(|ty| self.context.program.types.non_null(ty)) else {
            return Some(natural);
        };
        let Type::Sized(number) = self.get(expected) else {
            return Some(natural);
        };
        if self.literal_fits(expression, expected) {
            return Some(expected);
        }
        let holds = match (&value, number.range()) {
            (Literal::Integer(_), Some((low, high))) => format!("{low} to {high}"),
            (Literal::Float(_), None) => "up to about 3.4e38, either sign".to_string(),
            // A Float literal where an integer type is expected: that is
            // the mismatch E0032, reported where the value is used.
            _ => return Some(natural),
        };
        let written = self.text(expression.span);
        let name = number.name();
        self.report(
            Diagnostic::error(
                "E0063",
                format!("`{written}` does not fit in {}", super::report::a(name)),
                expression.span,
                format!("{} holds {holds}", super::report::a(name)),
            )
            .with_help("use a value in that range, or a wider type such as `Int`"),
        );
        Some(expected)
    }

    /// The types of the two sides of a binary operator. A number literal
    /// on one side takes the sized type of the other side when it fits:
    /// `b + 1`, `1 + b`, `b == 255`.
    pub(crate) fn operands(&mut self, left: &Expression, right: &Expression) -> (TypeId, TypeId) {
        let left_type = self.expression(left, None);
        let hint = self.is_sized(left_type).then_some(left_type);
        let right_type = self.expression(right, hint);
        if literal(left).is_some() && self.is_sized(right_type) {
            let left_type = self.expression(left, Some(right_type));
            return (left_type, right_type);
        }
        (left_type, right_type)
    }

    fn is_sized(&self, ty: TypeId) -> bool {
        let plain = self.context.program.types.non_null(ty);
        matches!(self.get(plain), Type::Sized(_))
    }

    /// The type of arithmetic between `left` and `right`, both numbers
    /// already: the same type, or Float for an Int and a Float. `None`
    /// when they cannot be mixed; `Unknown` when one is a mistake already.
    pub(crate) fn arithmetic(&mut self, left: TypeId, right: TypeId) -> Option<TypeId> {
        match (self.get(left), self.get(right)) {
            (Type::Unknown, _) | (_, Type::Unknown) => Some(self.common.unknown),
            _ if left == right => Some(left),
            (Type::Int, Type::Float) | (Type::Float, Type::Int) => Some(self.common.float),
            _ => None,
        }
    }

    /// Is this type a number, or a mistake already reported?
    pub(crate) fn number_or_unknown(&self, ty: TypeId) -> bool {
        let shape = self.get(ty);
        is_number(&shape) || shape == Type::Unknown
    }
}
