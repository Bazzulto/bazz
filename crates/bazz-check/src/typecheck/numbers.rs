//! Numbers: the type of a number literal or constant, and arithmetic
//! between the sized number types (spec chapter 3, "Sized numbers").
//!
//! Entry points: `Checker::number_literal` (`200` where a Byte is
//! expected, E0063 when it does not fit, and E0008 for an integer above
//! the largest Int where no UInt64 is expected), `Checker::adapt_constant`
//! (the same for constant expressions such as `MAX` or `5 + 3`),
//! `Checker::operands` (the two sides of an operator, where a constant
//! takes the type of the other side) and `Checker::arithmetic` (the type
//! of `a + b`).
//!
//! The rule is short on purpose. Arithmetic works between two values of
//! the same type, so `Int32 + Int64` is E0045 and you convert one side
//! yourself, with `x.ToInt64()`. Why so strict? Each implicit conversion
//! between sizes is a place where a value can silently stop fitting. The
//! one exception is the Int to Float conversion, which Bazz had before
//! sized numbers and which never loses anything that matters in practice.
//! A number the compiler knows is not a value of a type yet, so it adapts:
//! in `b + 1`, with `b` a Byte, the `1` is a Byte too. The compiler knows
//! the value, so it can tell whether it fits.

use bazz_syntax::ast::{BinaryOperator, Expression, ExpressionKind, UnaryOperator};
use bazz_syntax::diagnostic::Diagnostic;

use crate::symbols::FileId;
use crate::types::{Number, Type, TypeId};

use super::library::is_number;
use super::report::a;
use super::Checker;

/// A number the compiler knows: the value of a literal or a constant.
pub(crate) enum Literal {
    Integer(i128),
    Float(f64),
}

/// The value of a number literal, with its sign: `-5` is a literal too.
pub(crate) fn literal(expression: &Expression) -> Option<Literal> {
    match &expression.kind {
        ExpressionKind::Integer(value) => Some(Literal::Integer(*value)),
        ExpressionKind::Float(value) => Some(Literal::Float(*value)),
        ExpressionKind::Parenthesized(inner) => literal(inner),
        ExpressionKind::Unary {
            operator: UnaryOperator::Negate,
            operand,
        } => negate(literal(operand)?),
        _ => None,
    }
}

fn negate(value: Literal) -> Option<Literal> {
    Some(match value {
        Literal::Integer(value) => Literal::Integer(-value),
        Literal::Float(value) => Literal::Float(-value),
    })
}

/// The integer literal inside a literal such as `-(5)`.
fn integer_node(expression: &Expression) -> Option<(&Expression, i128)> {
    match &expression.kind {
        ExpressionKind::Integer(value) => Some((expression, *value)),
        ExpressionKind::Parenthesized(inner)
        | ExpressionKind::Unary {
            operator: UnaryOperator::Negate,
            operand: inner,
        } => integer_node(inner),
        _ => None,
    }
}

/// Constants can refer to each other; this many steps means a cycle,
/// which `constants.rs` reports (E0033).
const DEEPEST_CONSTANT: usize = 64;

impl Checker<'_> {
    /// The value of a constant expression of numbers: literals, constants
    /// and arithmetic. `None` when it is not one, or when it cannot be
    /// worked out (a division by zero).
    pub(crate) fn constant_value(&self, expression: &Expression) -> Option<Literal> {
        self.value_in(self.file, expression, 0)
    }

    fn value_in(&self, file: FileId, expression: &Expression, depth: usize) -> Option<Literal> {
        if depth > DEEPEST_CONSTANT {
            return None;
        }
        let constant = |span| {
            let symbol = self.context.program.resolutions.get(&(file, span))?;
            let &(file, constant) = self.tables.constants.get(symbol)?;
            self.value_in(file, &constant.value, depth + 1)
        };
        match &expression.kind {
            ExpressionKind::Integer(value) => Some(Literal::Integer(*value)),
            ExpressionKind::Float(value) => Some(Literal::Float(*value)),
            ExpressionKind::Parenthesized(inner) => self.value_in(file, inner, depth),
            ExpressionKind::Unary {
                operator: UnaryOperator::Negate,
                operand,
            } => negate(self.value_in(file, operand, depth)?),
            ExpressionKind::Name => constant(expression.span),
            ExpressionKind::Member { name, .. } => constant(*name),
            ExpressionKind::Binary {
                operator,
                left,
                right,
            } => {
                let left = self.value_in(file, left, depth)?;
                let right = self.value_in(file, right, depth)?;
                calculate(*operator, left, right)
            }
            _ => None,
        }
    }

    /// Does the known number `value` fit the sized type `ty`?
    pub(crate) fn fits_number(&self, value: &Literal, ty: TypeId) -> bool {
        let plain = self.context.program.types.non_null(ty);
        let Type::Sized(number) = self.get(plain) else {
            return false;
        };
        match (value, number.range()) {
            (Literal::Integer(value), Some((low, high))) => (low..=high).contains(value),
            (Literal::Integer(_), None) => true,
            (Literal::Float(value), None) => value.abs() <= f64::from(f32::MAX),
            (Literal::Float(_), Some(_)) => false,
        }
    }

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
        let expected = expected.map(|ty| self.context.program.types.non_null(ty));
        if let Some((node, raw)) =
            integer_node(expression).filter(|&(_, raw)| raw > i64::MAX.into())
        {
            // Above the largest Int, only a UInt64 holds it, and only
            // without a minus.
            let unsigned = expected.filter(|&ty| self.get(ty) == Type::Sized(Number::UInt64));
            let negated = matches!(value, Literal::Integer(value) if value != raw);
            if let (Some(unsigned), false) = (unsigned, negated) {
                return Some(unsigned);
            }
            self.too_large(node);
            // Reported once: a sized type expected here stays the type.
            let sized = expected.filter(|&ty| matches!(self.get(ty), Type::Sized(_)));
            return Some(sized.unwrap_or(self.common.int));
        }
        Some(self.adapted(expression, value, expected))
    }

    /// E0008: an integer literal above the largest Int, where no UInt64 is
    /// expected (spec chapter 2).
    fn too_large(&mut self, node: &Expression) {
        let text = self.text(node.span);
        let largest = match text.starts_with("0x") {
            true => "0x7FFF_FFFF_FFFF_FFFF (9223372036854775807)",
            false => "9223372036854775807",
        };
        self.report(
            Diagnostic::error(
                "E0008",
                format!("`{text}` is too large for an Int"),
                node.span,
                format!("the largest Int is {largest}"),
            )
            .with_help(
                "use a smaller number, or declare a UInt64 for a larger one: `var n: UInt64 = ...`",
            ),
        );
    }

    /// A constant expression that is not a literal, such as `MAX` or
    /// `5 + 3`, of type `ty`: it takes the sized type `expected` asks for,
    /// as a literal does.
    pub(crate) fn adapt_constant(
        &mut self,
        expression: &Expression,
        ty: TypeId,
        expected: Option<TypeId>,
    ) -> TypeId {
        let expected = expected.map(|ty| self.context.program.types.non_null(ty));
        let sized = expected.is_some_and(|ty| matches!(self.get(ty), Type::Sized(_)));
        if literal(expression).is_some()
            || !sized
            || !matches!(self.get(ty), Type::Int | Type::Float)
        {
            return ty;
        }
        match self.constant_value(expression) {
            Some(value) => self.adapted(expression, value, expected),
            None => ty,
        }
    }

    /// The type a known number takes where `expected` is expected.
    fn adapted(
        &mut self,
        expression: &Expression,
        value: Literal,
        expected: Option<TypeId>,
    ) -> TypeId {
        let natural = match value {
            Literal::Integer(_) => self.common.int,
            Literal::Float(_) => self.common.float,
        };
        let Some(expected) = expected else {
            return natural;
        };
        let Type::Sized(number) = self.get(expected) else {
            return natural;
        };
        if self.fits_number(&value, expected) {
            return expected;
        }
        let holds = match (&value, number.range()) {
            (Literal::Integer(_), Some((low, high))) => format!("{low} to {high}"),
            (Literal::Float(_), None) => "up to about 3.4e38, either sign".to_string(),
            // A Float where an integer type is expected: that is a
            // mismatch, reported where the value is used.
            _ => return natural,
        };
        let written = self.short(expression.span).unwrap_or("this value");
        let name = number.name();
        self.report(
            Diagnostic::error(
                "E0063",
                format!("`{written}` does not fit in {}", a(name)),
                expression.span,
                format!("{} holds {holds}", a(name)),
            )
            .with_help("use a value in that range, or a wider type such as `Int`"),
        );
        expected
    }

    /// The types of the two sides of a binary operator. A number the
    /// compiler knows, on one side, takes the sized type of the other side
    /// when it fits: `b + 1`, `1 + b`, `b == MAX`.
    pub(crate) fn operands(&mut self, left: &Expression, right: &Expression) -> (TypeId, TypeId) {
        let left_type = self.expression(left, None);
        let hint = self.is_sized(left_type).then_some(left_type);
        let right_type = self.expression(right, hint);
        if self.constant_value(left).is_some() && self.is_sized(right_type) {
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

/// `left operator right` on two known numbers, as the program would
/// compute it; `None` for anything that is not arithmetic, or a division
/// by zero.
fn calculate(operator: BinaryOperator, left: Literal, right: Literal) -> Option<Literal> {
    let float = |value: &Literal| match value {
        Literal::Integer(value) => *value as f64,
        Literal::Float(value) => *value,
    };
    if let (Literal::Integer(left), Literal::Integer(right)) = (&left, &right) {
        let (left, right) = (*left, *right);
        return Some(Literal::Integer(match operator {
            BinaryOperator::Add => left.checked_add(right)?,
            BinaryOperator::Subtract => left.checked_sub(right)?,
            BinaryOperator::Multiply => left.checked_mul(right)?,
            BinaryOperator::Divide => left.checked_div(right)?,
            BinaryOperator::Remainder => left.checked_rem(right)?,
            _ => return None,
        }));
    }
    let (left, right) = (float(&left), float(&right));
    Some(Literal::Float(match operator {
        BinaryOperator::Add => left + right,
        BinaryOperator::Subtract => left - right,
        BinaryOperator::Multiply => left * right,
        BinaryOperator::Divide => left / right,
        BinaryOperator::Remainder => left % right,
        _ => return None,
    }))
}
