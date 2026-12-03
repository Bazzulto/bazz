//! Operators and numbers: arithmetic that throws on overflow, comparisons,
//! `+` on Strings, and the conversions between number types.
//!
//! Entry points: `Machine::binary_values` (every binary operator but
//! `&&` and `||`, which `expressions.rs` stops early), `negate`, `convert`
//! and `Machine::coerce`.
//!
//! The rules are spec chapter 3, "Numbers": an Int that leaves the 64-bit
//! range throws an `OverflowError`, never a silent wrap; so does a sized
//! number that leaves its own range; an integer division by zero throws a
//! `DivideByZeroError`, while a Float one
//! gives infinity or NaN, as IEEE 754 says. An Int and a Float together
//! give a Float. Rust's `checked_*` operations say when a result does not
//! fit, so the check costs one branch.

use bazz_check::types::{Number, Type, TypeId};
use bazz_syntax::ast::BinaryOperator;
use bazz_syntax::span::Span;

use super::faults::Fault;
use super::{Machine, Run};
use crate::value::Value;

impl<'a> Machine<'a> {
    pub(crate) fn binary_values(
        &mut self,
        operator: BinaryOperator,
        left: Value,
        right: Value,
        span: Span,
    ) -> Run<Value> {
        use BinaryOperator::*;
        match operator {
            And | Or => match (left, right) {
                (Value::Bool(left), Value::Bool(right)) => Ok(Value::Bool(match operator {
                    And => left && right,
                    _ => left || right,
                })),
                _ => unreachable!("`&&` and `||` apply to Bools (E0045)"),
            },
            Equal => Ok(Value::Bool(self.equals(left, right, span)?)),
            NotEqual => Ok(Value::Bool(!self.equals(left, right, span)?)),
            Range => match (left, right) {
                (Value::Int(start), Value::Int(end)) => Ok(Value::Range(start, end)),
                _ => unreachable!("`..` applies to two Ints (E0045)"),
            },
            Less | LessEqual | Greater | GreaterEqual => {
                Ok(Value::Bool(compare(operator, left, right)))
            }
            Add if left.handle().is_some() => {
                let mut text = String::new();
                self.push_text(&mut text, self.string(left));
                self.push_text(&mut text, self.string(right));
                Ok(self.new_string(text))
            }
            Add | Subtract | Multiply | Divide | Remainder => {
                match arithmetic(operator, left, right) {
                    Ok(value) => Ok(value),
                    Err(message) => self.throw_fault(message, span),
                }
            }
        }
    }

    /// `value` as a value of type `ty`, for the number conversions the
    /// language does by itself: an Int where a Float is expected, and a
    /// literal or constant where a sized number is (spec chapter 3). Any
    /// other value is returned as it is.
    pub(crate) fn coerce(&self, value: Value, ty: TypeId) -> Value {
        let target = self.types.borrow().non_null(ty);
        coerce_to(value, &self.type_of(target))
    }
}

/// `value` converted to `target`, a type that is not nullable: what
/// `Machine::coerce` does, and what the compiler does to a literal.
pub(crate) fn coerce_to(value: Value, target: &Type) -> Value {
    match (value, target) {
        (Value::Int(number), Type::Float) => Value::Float(number as f64),
        (Value::Int(number), Type::Sized(Number::Float32)) => Value::Float32(number as f32),
        (Value::Float(number), Type::Sized(Number::Float32)) => Value::Float32(number as f32),
        (Value::Int(number), &Type::Sized(sized)) => Value::Sized(sized, number.into()),
        _ => value,
    }
}

/// The name of a number type, for messages.
fn type_name(value: Value) -> &'static str {
    match value {
        Value::Int(_) => "Int",
        Value::Float(_) => "Float",
        Value::Float32(_) => "Float32",
        Value::Sized(number, _) => number.name(),
        _ => "number",
    }
}

fn overflow(value: Value) -> Fault {
    super::faults::overflow(type_name(value))
}

/// `+`, `-`, `*`, `/` and `%` on two numbers. The error is the exception
/// to throw.
pub(crate) fn arithmetic(
    operator: BinaryOperator,
    left: Value,
    right: Value,
) -> Result<Value, Fault> {
    use BinaryOperator::*;
    match (left, right) {
        (Value::Int(a), Value::Int(b)) => {
            if matches!(operator, Divide | Remainder) && b == 0 {
                return Err(super::faults::division_by_zero());
            }
            let result = match operator {
                Add => a.checked_add(b),
                Subtract => a.checked_sub(b),
                Multiply => a.checked_mul(b),
                Divide => a.checked_div(b),
                _ => a.checked_rem(b),
            };
            result.map(Value::Int).ok_or_else(|| overflow(left))
        }
        (Value::Sized(number, a), Value::Sized(_, b)) => {
            if matches!(operator, Divide | Remainder) && b == 0 {
                return Err(super::faults::division_by_zero());
            }
            // An i128 holds the result of any two sized integers exactly,
            // so the range check is one comparison afterwards.
            let result = match operator {
                Add => a + b,
                Subtract => a - b,
                Multiply => a.checked_mul(b).unwrap_or(i128::MAX),
                Divide => a / b,
                _ => a % b,
            };
            let (low, high) = number.range().expect("a sized integer");
            match (low..=high).contains(&result) {
                true => Ok(Value::Sized(number, result)),
                false => Err(overflow(left)),
            }
        }
        (Value::Float32(a), Value::Float32(b)) => {
            Ok(Value::Float32(float(operator, a.into(), b.into()) as f32))
        }
        _ => match (as_float(left), as_float(right)) {
            (Some(a), Some(b)) => Ok(Value::Float(float(operator, a, b))),
            _ => unreachable!("arithmetic applies to two numbers (E0045)"),
        },
    }
}

fn float(operator: BinaryOperator, a: f64, b: f64) -> f64 {
    match operator {
        BinaryOperator::Add => a + b,
        BinaryOperator::Subtract => a - b,
        BinaryOperator::Multiply => a * b,
        BinaryOperator::Divide => a / b,
        _ => a % b,
    }
}

fn as_float(value: Value) -> Option<f64> {
    match value {
        Value::Int(number) => Some(number as f64),
        Value::Float(number) => Some(number),
        Value::Float32(number) => Some(number.into()),
        _ => None,
    }
}

/// `<`, `<=`, `>` and `>=` on numbers or Chars.
fn compare(operator: BinaryOperator, left: Value, right: Value) -> bool {
    use std::cmp::Ordering;
    let order = match (left, right) {
        (Value::Int(a), Value::Int(b)) => Some(a.cmp(&b)),
        (Value::Sized(_, a), Value::Sized(_, b)) => Some(a.cmp(&b)),
        (Value::Char(a), Value::Char(b)) => Some(a.cmp(&b)),
        _ => as_float(left)
            .zip(as_float(right))
            .and_then(|(a, b)| a.partial_cmp(&b)),
    };
    // A NaN is neither less nor greater than anything, as in IEEE 754.
    let Some(order) = order else {
        return false;
    };
    match operator {
        BinaryOperator::Less => order == Ordering::Less,
        BinaryOperator::LessEqual => order != Ordering::Greater,
        BinaryOperator::Greater => order == Ordering::Greater,
        _ => order != Ordering::Less,
    }
}

/// `-x`.
pub(crate) fn negate(value: Value) -> Result<Value, Fault> {
    match value {
        Value::Int(number) => number
            .checked_neg()
            .map(Value::Int)
            .ok_or_else(|| overflow(value)),
        Value::Float(number) => Ok(Value::Float(-number)),
        Value::Float32(number) => Ok(Value::Float32(-number)),
        Value::Sized(number, n) => {
            let (low, high) = number.range().expect("a sized integer");
            match (low..=high).contains(&-n) {
                true => Ok(Value::Sized(number, -n)),
                false => Err(overflow(value)),
            }
        }
        _ => unreachable!("`-` applies to a signed number (E0045)"),
    }
}

/// `x.ToInt32()` and the other conversions, named after the type they
/// give: `target` is `Int`, `Float` or a sized number's name. To an
/// integer type it truncates toward zero; a value that does not fit, or a
/// NaN, throws a `ConversionError` (spec chapter 3, "Converting between numbers").
pub(crate) fn convert(value: Value, target: &str) -> Result<Value, Fault> {
    let shown = |value: Value| match value {
        Value::Int(n) => n.to_string(),
        Value::Sized(_, n) => n.to_string(),
        Value::Float(f) => super::display::float_text(f),
        Value::Float32(f) => super::display::float_text(f.into()),
        _ => String::new(),
    };
    let fail = || super::faults::conversion(&shown(value), target);
    let integer: Option<i128> = match value {
        Value::Int(n) => Some(n.into()),
        Value::Sized(_, n) => Some(n),
        Value::Float(f) if f.is_finite() => Some(f.trunc() as i128),
        Value::Float32(f) if f.is_finite() => Some(f.trunc() as i128),
        _ => None,
    };
    let real = match value {
        Value::Int(n) => n as f64,
        Value::Sized(_, n) => n as f64,
        Value::Float(f) => f,
        Value::Float32(f) => f.into(),
        _ => unreachable!("conversions apply to numbers"),
    };
    match target {
        "Float" | "Float64" => Ok(Value::Float(real)),
        "Float32" => Ok(Value::Float32(real as f32)),
        "Int" | "Int64" => integer
            .and_then(|n| i64::try_from(n).ok())
            .map(Value::Int)
            .ok_or_else(fail),
        _ => {
            let (number, _) = *Number::ALL
                .iter()
                .find(|(_, name)| *name == target)
                .expect("a number type");
            let (low, high) = number.range().expect("an integer type");
            integer
                .filter(|n| (low..=high).contains(n))
                .map(|n| Value::Sized(number, n))
                .ok_or_else(fail)
        }
    }
}

/// `Int.Parse(text)` and every other `Parse` of `IParsable<T>` (spec
/// chapter 13): the value of type `ty` that `text` writes, or the fault to
/// throw. `shown` is `text` as a message shows it, with its quotes.
///
/// What each type reads, and nothing more, so that the same text means
/// the same value on every machine:
///
/// - an integer type: an optional `+` or `-`, then the digits `0` to `9`.
///   Written right, but outside the type, it is a `ConversionError`;
/// - `Float` and `Float32`: the same, with an optional fraction (`.` and
///   digits) and an optional exponent (`e` or `E`, an optional sign,
///   digits), or `NaN`, `Infinity` and `-Infinity`, the three texts a
///   Float shows that are not numbers. A number too large for the type is
///   a `ConversionError`; one too small to tell from zero is zero;
/// - `Bool`: `true` or `false`; `Char`: exactly one character.
///
/// Anything else, spaces included, is a `FormatError`.
pub(crate) fn parse(text: &str, ty: &Type, shown: &str) -> Result<Value, Fault> {
    let name = match ty {
        Type::Int => "Int",
        Type::Float => "Float",
        Type::Sized(number) => number.name(),
        Type::Bool => "Bool",
        Type::Char => "Char",
        _ => unreachable!("only the types of IParsable<T> have Parse"),
    };
    let wrong = || super::faults::not_parsable(shown, name);
    let too_large = || super::faults::conversion(shown, name);
    match ty {
        Type::Bool => match text {
            "true" => Ok(Value::Bool(true)),
            "false" => Ok(Value::Bool(false)),
            _ => Err(wrong()),
        },
        Type::Char => {
            let mut characters = text.chars();
            match (characters.next(), characters.next()) {
                (Some(character), None) => Ok(Value::Char(character)),
                _ => Err(wrong()),
            }
        }
        Type::Float | Type::Sized(Number::Float32) => {
            let special = matches!(text, "NaN" | "Infinity" | "-Infinity");
            if !special && !is_decimal(text) {
                return Err(wrong());
            }
            // Rust reads exactly these texts, and rounds to the nearest
            // value of the type, as IEEE 754 says.
            let value = match ty {
                Type::Float => Value::Float(text.parse().map_err(|_| wrong())?),
                _ => Value::Float32(text.parse().map_err(|_| wrong())?),
            };
            let infinite = match value {
                Value::Float(number) => number.is_infinite(),
                Value::Float32(number) => number.is_infinite(),
                _ => false,
            };
            match infinite && !special {
                true => Err(too_large()),
                false => Ok(value),
            }
        }
        _ => {
            let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
            if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(wrong());
            }
            // An i128 holds every integer type; a text too long even for
            // it is outside every one of them.
            let number: i128 = text.parse().map_err(|_| too_large())?;
            let (low, high) = match ty {
                Type::Int => (i64::MIN.into(), i64::MAX.into()),
                Type::Sized(number) => number.range().expect("an integer type"),
                _ => unreachable!("an integer type"),
            };
            if !(low..=high).contains(&number) {
                return Err(too_large());
            }
            Ok(match ty {
                Type::Int => Value::Int(number as i64),
                Type::Sized(sized) => Value::Sized(*sized, number),
                _ => unreachable!("an integer type"),
            })
        }
    }
}

/// `[+|-] digits [ "." digits ] [ ("e"|"E") [+|-] digits ]`: a Float
/// written in decimal.
fn is_decimal(text: &str) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let unsigned = |part: &str| part.strip_prefix(['+', '-']).unwrap_or(part).to_string();
    let text = unsigned(text);
    let (mantissa, exponent) = match text.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, Some(unsigned(exponent))),
        None => (text.as_str(), None),
    };
    let mantissa_right = match mantissa.split_once('.') {
        Some((whole, fraction)) => digits(whole) && digits(fraction),
        None => digits(mantissa),
    };
    mantissa_right && exponent.is_none_or(|exponent| digits(&exponent))
}
