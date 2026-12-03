//! The class and the message of every exception the library throws by
//! itself: a *fault*, such as an index outside a list.
//!
//! Entry point: one function per fault, each giving a `Fault`. Spec chapter
//! 10, "The built-in exceptions", lists them with exactly these classes and
//! texts: like an error code, a message never changes meaning, so a
//! program's tests (and ours) can compare them. Keeping every text in this
//! one file makes the table and the code easy to hold side by side; a
//! change here is a change to the spec table, in the same commit.

use bazz_check::types::BuiltinError;

/// A built-in exception before it is thrown: its class and its message.
/// It becomes an Error object only if code catches it (`exceptions.rs`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Fault {
    pub(crate) class: BuiltinError,
    pub(crate) message: String,
}

fn fault(class: BuiltinError, message: impl Into<String>) -> Fault {
    Fault {
        class,
        message: message.into(),
    }
}

/// "an Int", "a Byte".
fn a(name: &str) -> String {
    match name.starts_with(['A', 'E', 'I', 'O', 'U']) {
        true => format!("an {name}"),
        false => format!("a {name}"),
    }
}

/// The message of the Error `.OrThrow(message)` throws, on a result that
/// holds an Error: an `Error`, not a built-in class, so it is not a
/// `Fault`. `error` is the text of the Error it wraps.
pub(crate) fn or_throw(message: &str, error: &str) -> String {
    format!("{message}: {error}")
}

/// `Debug.Assert(condition, message)` with a false condition.
pub(crate) fn assertion(message: &str) -> Fault {
    fault(BuiltinError::Assertion, message)
}

/// An arithmetic result outside the range of its type, `Int` or sized.
pub(crate) fn overflow(ty: &str) -> Fault {
    fault(
        BuiltinError::Overflow,
        format!("the result does not fit in {}", a(ty)),
    )
}

/// An integer `/` or `%` by zero.
pub(crate) fn division_by_zero() -> Fault {
    fault(BuiltinError::DivideByZero, "division by zero")
}

/// A conversion such as `ToByte()` of a value outside the target, or of a
/// NaN or an infinity to an integer type.
pub(crate) fn conversion(value: &str, target: &str) -> Fault {
    fault(
        BuiltinError::Conversion,
        format!("{value} does not fit in {}", a(target)),
    )
}

/// `Int.Parse(text)`, or another `Parse` of `IParsable<T>`, given a text
/// that is not written the way that type is: `"http"` for an Int. `text`
/// is shown with its quotes, as inside a List.
pub(crate) fn not_parsable(text: &str, ty: &str) -> Fault {
    fault(BuiltinError::Format, format!("{text} is not {}", a(ty)))
}

/// `Char.FromCode(code)` with a number that is not the code of a Unicode
/// character: negative, too large, or a surrogate.
pub(crate) fn not_a_character_code(code: i64) -> Fault {
    fault(
        BuiltinError::Conversion,
        format!("{code} is not the code of a character"),
    )
}

/// `Color.FromInt(number)` where no value of the enum has that number.
pub(crate) fn no_enum_value(enumeration: &str, number: i64) -> Fault {
    fault(
        BuiltinError::Conversion,
        format!("no value of {enumeration} has the number {number}"),
    )
}

/// A `switch` where no arm matches the value.
pub(crate) fn no_arm(value: &str) -> Fault {
    fault(
        BuiltinError::Switch,
        format!("no arm of the switch matches {value}"),
    )
}

/// A List index outside the List, reading or assigning.
pub(crate) fn list_index(index: i64, length: usize) -> Fault {
    fault(
        BuiltinError::Index,
        format!("index {index} is outside the list, whose length is {length}"),
    )
}

/// A String index outside the String.
pub(crate) fn string_index(index: i64, length: usize) -> Fault {
    fault(
        BuiltinError::Index,
        format!("index {index} is outside the String, whose length is {length}"),
    )
}

/// `First()` on an empty List.
pub(crate) fn first_of_empty() -> Fault {
    fault(BuiltinError::NotFound, "First() on an empty list")
}

/// `First(f)` with no element where `f` is true.
pub(crate) fn first_no_match() -> Fault {
    fault(
        BuiltinError::NotFound,
        "First(...) found no element that matches",
    )
}

/// A template read while the program runs, with a placeholder whose
/// argument is not given.
pub(crate) fn missing_argument(position: usize, count: usize) -> Fault {
    let message = format!(
        "the template has a placeholder {{{position}}}, but {count} argument{} {} given",
        if count == 1 { "" } else { "s" },
        if count == 1 { "is" } else { "are" },
    );
    fault(BuiltinError::Format, message)
}

/// A template with braces around something that is not a number.
pub(crate) fn not_a_placeholder(inside: &str) -> Fault {
    fault(
        BuiltinError::Format,
        format!("the template has `{{{inside}}}`, which is not a placeholder"),
    )
}

/// A template with a `{` that is never closed.
pub(crate) fn unclosed_brace() -> Fault {
    fault(
        BuiltinError::Format,
        "the template has a `{` that opens no placeholder",
    )
}

/// A template with a `}` that closes nothing.
pub(crate) fn stray_brace() -> Fault {
    fault(
        BuiltinError::Format,
        "the template has a `}` that closes no placeholder",
    )
}

/// A field (or auto property) read while its object is being built,
/// before it is set: from a method the base constructor calls, say.
pub(crate) fn unset_field(name: &str) -> Fault {
    fault(
        BuiltinError::UnsetField,
        format!("`{name}` is read before it is set"),
    )
}

/// `Pop()`, `Peek()`, `Dequeue()` on an empty Queue or Stack (spec chapter 14).
pub(crate) fn empty(member: &str, collection: &str) -> Fault {
    fault(
        BuiltinError::NotFound,
        format!("{member}() on an empty {collection}"),
    )
}

/// A member of the library given an argument outside what it accepts
/// (spec chapters 14 to 18): the message is the one of the member's table.
pub(crate) fn argument(message: impl Into<String>) -> Fault {
    fault(BuiltinError::Argument, message)
}

/// A field of a date or a time outside its range: `month 13 is outside 1
/// to 12` (spec chapter 17, "What can fail").
pub(crate) fn field_range(field: &str, number: i64, low: i64, high: i64) -> Fault {
    argument(format!("{field} {number} is outside {low} to {high}"))
}

/// `Time.Sleep` with a negative Duration; `shown` is the Duration as text.
pub(crate) fn negative_duration(shown: &str) -> Fault {
    argument(format!("the duration {shown} is negative"))
}

/// `Format` with a `%` and a character that is not a directive.
pub(crate) fn not_a_directive(directive: char) -> Fault {
    fault(
        BuiltinError::Format,
        format!("the pattern has `%{directive}`, which is not a directive"),
    )
}

/// `Format` with a `%` at the end of the pattern.
pub(crate) fn pattern_ends_with_percent() -> Fault {
    fault(
        BuiltinError::Format,
        "the pattern ends with a `%` that starts no directive",
    )
}

/// `Timezone.FindById` of a zone that does not exist; `id` is shown with
/// its quotes.
pub(crate) fn no_time_zone(id: &str) -> Fault {
    fault(
        BuiltinError::NotFound,
        format!("no time zone is named {id}"),
    )
}
