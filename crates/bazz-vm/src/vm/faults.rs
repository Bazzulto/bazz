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

/// `Add` of a key a Dictionary has (spec chapter 14); `key` is shown as
/// inside a List.
pub(crate) fn key_added_twice(key: &str) -> Fault {
    fault(
        BuiltinError::Argument,
        format!("the key {key} is already in the Dictionary"),
    )
}

/// The indexer or `Insert` of a StringBuilder with a position outside it.
pub(crate) fn builder_index(index: i64, length: usize) -> Fault {
    fault(
        BuiltinError::Index,
        format!("index {index} is outside the StringBuilder, whose length is {length}"),
    )
}

/// `Remove` of a StringBuilder whose characters are not all there.
pub(crate) fn builder_range(start: i64, end: i64, length: usize) -> Fault {
    fault(
        BuiltinError::Index,
        format!(
            "the range {start} to {end} is outside the StringBuilder, whose length is {length}"
        ),
    )
}

/// `Remove` of a StringBuilder with a negative count.
pub(crate) fn negative_count(count: i64) -> Fault {
    fault(
        BuiltinError::Argument,
        format!("the count {count} is negative"),
    )
}

/// `new Regex(pattern)` with a pattern that is not one (spec chapter 18).
/// `pattern` is shown with its quotes; `reason` is the first mistake.
pub(crate) fn not_a_regex(pattern: &str, reason: &str) -> Fault {
    fault(
        BuiltinError::Format,
        format!("{pattern} is not a Regex: {reason}"),
    )
}

/// `ReadAllText` or `ReadAllLines` of a file whose bytes are not UTF-8
/// (spec chapter 16). `path` is shown with its quotes.
pub(crate) fn not_utf8(path: &str) -> Fault {
    fault(BuiltinError::Format, format!("{path} is not UTF-8 text"))
}

/// A path that does not exist (spec chapter 16).
pub(crate) fn path_missing(path: &str) -> Fault {
    fault(BuiltinError::NotFound, format!("{path} does not exist"))
}

/// `Environment.SetVariable` with a name the system cannot store.
pub(crate) fn bad_variable_name(name: &str) -> Fault {
    fault(
        BuiltinError::Argument,
        format!("{name} cannot name an environment variable"),
    )
}

/// `Environment.SetVariable` with a value that holds the character 0.
pub(crate) fn bad_variable_value(name: &str) -> Fault {
    fault(
        BuiltinError::Argument,
        format!("the value of {name} holds the character with the code 0"),
    )
}

/// `Environment.Exit` or the `set` of `ExitCode` outside `0` to `255`.
pub(crate) fn exit_code_outside(code: i64) -> Fault {
    fault(
        BuiltinError::Argument,
        format!("the exit code {code} is outside 0 to 255"),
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

/// `Math.Pow` of Ints with a negative exponent (spec chapter 15).
pub(crate) fn negative_exponent(exponent: i64) -> Fault {
    fault(
        BuiltinError::Argument,
        format!("the exponent {exponent} is negative"),
    )
}

/// `Math.Sign` of a `NaN`.
pub(crate) fn nan_has_no_sign() -> Fault {
    fault(BuiltinError::Argument, "NaN has no sign")
}

/// `Math.Clamp` or `Random.Next(min, max)` with the minimum above the
/// maximum; both are shown as a Float or an Int shows.
pub(crate) fn minimum_above_maximum(minimum: &str, maximum: &str) -> Fault {
    fault(
        BuiltinError::Argument,
        format!("the minimum {minimum} is greater than the maximum {maximum}"),
    )
}

/// `Random.Next(max)` with a negative maximum.
pub(crate) fn negative_maximum(maximum: i64) -> Fault {
    fault(
        BuiltinError::Argument,
        format!("the maximum {maximum} is negative"),
    )
}

/// `Process.Run` or `Process.Start` of a name that no folder of the `PATH`
/// has (spec chapter 22); `name` is shown with its quotes.
pub(crate) fn program_missing(name: &str) -> Fault {
    fault(BuiltinError::NotFound, format!("{name} is not found"))
}

/// A `ProcessStartInfo` whose `FileName` is empty.
pub(crate) fn empty_file_name() -> Fault {
    fault(
        BuiltinError::Argument,
        "the file name of a program is empty",
    )
}

/// A program name, an argument or a variable that holds the character 0.
pub(crate) fn program_nul(name: &str) -> Fault {
    fault(
        BuiltinError::Argument,
        format!("{name} or one of its arguments holds the character with the code 0"),
    )
}

/// `Process.Write` on a program whose input was not redirected.
pub(crate) fn input_not_redirected(name: &str) -> Fault {
    fault(
        BuiltinError::Argument,
        format!("the standard input of {name} is not redirected"),
    )
}

/// A getter of a JSON node on a node of another kind (spec chapter 26).
/// `found` and `wanted` come with their article: `an Int`, `a String`.
pub(crate) fn json_wrong_kind(path: &str, found: &str, wanted: &str) -> Fault {
    fault(
        BuiltinError::Conversion,
        format!("{path} is {found}, not {wanted}"),
    )
}

/// An index outside a JsonArray.
pub(crate) fn json_index(index: i64, path: &str, length: usize) -> Fault {
    fault(
        BuiltinError::Index,
        format!("index {index} is outside the JsonArray at {path}, whose length is {length}"),
    )
}

/// `Add` of a key a JsonObject has; `key` is shown with its quotes.
pub(crate) fn json_key_twice(key: &str, path: &str) -> Fault {
    fault(
        BuiltinError::Argument,
        format!("the key {key} is already in the JsonObject at {path}"),
    )
}

/// A JSON node added into itself or into a node it holds.
pub(crate) fn json_cycle() -> Fault {
    fault(BuiltinError::Argument, "a JsonNode cannot hold itself")
}

/// `JsonValue.FromFloat` of `NaN` or an infinity.
pub(crate) fn json_not_finite() -> Fault {
    fault(
        BuiltinError::Argument,
        "NaN and the infinities cannot be written in JSON",
    )
}

/// `JsonNode.Parse` of a text that is not JSON: the reason, and where.
pub(crate) fn json_syntax(reason: &str, line: usize, column: usize) -> Fault {
    fault(
        BuiltinError::Format,
        format!("{reason} at line {line}, column {column}"),
    )
}
