//! The naming rule (spec chapter 2, "Naming"): which spelling each kind of
//! name uses, and warning W0006 with the name to use instead.
//!
//! Entry points: `check`, called for every declared name with the `Rule`
//! of its kind, and `spelled`, which writes a name in a given case.
//!
//! How do you tell whether `HTTPServer` is PascalCase? Cut the name into
//! words, write each word the way the rule says, and compare. If the result
//! is the name itself, the name follows the rule; if not, the result is the
//! fix to suggest. One function does both jobs, so the check and the help
//! line can never disagree.
//!
//! Acronyms follow C#: one of three or more letters is written as a word
//! (`HttpServer`, `XmlParser`), one of two letters stays in capitals
//! (`IOStream`, `UIView`).
//!
//! Interfaces follow C# too: `I`, then a PascalCase name (`IComparable`,
//! `IDescribable`), so a type tells at a glance whether it is a promise or
//! a class.

use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Case {
    /// `ParsePort`: every word capitalized.
    Pascal,
    /// `oddSquares`: the first word in lowercase, the others capitalized.
    Camel,
    /// `MAX_SIZE`: capitals, with `_` between the words.
    Upper,
    /// `IComparable`: `I`, then a PascalCase name.
    Interface,
}

/// The spelling one kind of name must follow, and how to say so.
pub(crate) struct Rule {
    /// The kind of name, as the message says it: "the function `x`".
    what: &'static str,
    /// The label under the name: "functions use PascalCase".
    label: &'static str,
    case: Case,
}

const fn rule(what: &'static str, label: &'static str, case: Case) -> Rule {
    Rule { what, label, case }
}

pub(crate) const CLASS: Rule = rule("class", "classes use PascalCase", Case::Pascal);
pub(crate) const INTERFACE: Rule = rule(
    "interface",
    "interfaces are `I` followed by a PascalCase name",
    Case::Interface,
);
pub(crate) const STRUCT: Rule = rule("struct", "structs use PascalCase", Case::Pascal);
pub(crate) const ENUM: Rule = rule("enum", "enums use PascalCase", Case::Pascal);
pub(crate) const ENUM_VALUE: Rule = rule("enum value", "enum values use PascalCase", Case::Pascal);
pub(crate) const PROPERTY: Rule = rule("property", "properties use PascalCase", Case::Pascal);
pub(crate) const FUNCTION: Rule = rule("function", "functions use PascalCase", Case::Pascal);
pub(crate) const METHOD: Rule = rule("method", "methods use PascalCase", Case::Pascal);
pub(crate) const TYPE_PARAMETER: Rule = rule(
    "type parameter",
    "type parameters use PascalCase",
    Case::Pascal,
);
pub(crate) const NAMESPACE: Rule = rule(
    "namespace segment",
    "every segment of a namespace uses PascalCase",
    Case::Pascal,
);
pub(crate) const VARIABLE: Rule = rule("variable", "local variables use camelCase", Case::Camel);
pub(crate) const PARAMETER: Rule = rule("parameter", "parameters use camelCase", Case::Camel);
pub(crate) const FIELD: Rule = rule("field", "fields use camelCase", Case::Camel);
/// A `static readonly` field is a fixed value, like a constant, so it is
/// spelled like one: `DEFAULT_PATH` (spec chapter 2).
pub(crate) const STATIC_READONLY_FIELD: Rule = rule(
    "static readonly field",
    "static readonly fields use UPPER_CASE, like constants",
    Case::Upper,
);
pub(crate) const OBJECT_FIELD: Rule = rule(
    "field",
    "fields of anonymous objects use camelCase",
    Case::Camel,
);
pub(crate) const CONSTANT: Rule = rule("constant", "constants use UPPER_CASE", Case::Upper);

/// W0006, when `name` does not follow `rule`. `_` and other names made
/// only of `_` are left alone: they have no words to spell.
pub(crate) fn check(name: &str, span: Span, rule: &Rule) -> Option<Diagnostic> {
    let expected = spelled(name, rule.case);
    if expected == name || expected.is_empty() {
        return None;
    }
    Some(
        Diagnostic::warning(
            "W0006",
            format!("the {} `{name}` does not follow the naming rule", rule.what),
            span,
            rule.label,
        )
        .with_help(format!("rename it to `{expected}`")),
    )
}

/// `name` written in `case`: `spelled("parse_port", Pascal)` is
/// `ParsePort`, `spelled("HTTPServer", Camel)` is `httpServer`.
pub(crate) fn spelled(name: &str, case: Case) -> String {
    let words = words(name);
    match case {
        Case::Interface => {
            // The `I` of `IComparable` is a prefix, not a word of the name.
            let rest = name
                .strip_prefix('I')
                .filter(|rest| rest.starts_with(|c: char| c.is_ascii_uppercase()))
                .unwrap_or(name);
            format!("I{}", spelled(rest, Case::Pascal))
        }
        Case::Upper => words
            .iter()
            .map(|word| word.to_ascii_uppercase())
            .collect::<Vec<_>>()
            .join("_"),
        Case::Pascal => words.iter().map(|word| capitalized(word)).collect(),
        Case::Camel => words
            .iter()
            .enumerate()
            .map(|(position, word)| match position {
                0 => word.to_ascii_lowercase(),
                _ => capitalized(word),
            })
            .collect(),
    }
}

/// A word with its first letter in capitals, or a two-letter acronym as
/// it is: `server` and `SERVER` become `Server`, `IO` stays `IO`.
fn capitalized(word: &str) -> String {
    let letters = word.chars().filter(|c| c.is_alphabetic()).count();
    if letters <= 2 && !word.chars().any(char::is_lowercase) {
        return word.to_string();
    }
    let mut characters = word.chars();
    let first = characters.next().map(|c| c.to_ascii_uppercase());
    first
        .into_iter()
        .chain(characters.map(|c| c.to_ascii_lowercase()))
        .collect()
}

/// The words of a name. A `_` separates words and is dropped. A new word
/// starts at a capital that follows a lowercase letter or a digit
/// (`parse|Port`, `Vector3|D`), and at the last capital of a run that a
/// lowercase letter follows (`IO|Stream`, `HTTP|Server`).
fn words(name: &str) -> Vec<String> {
    let characters: Vec<char> = name.chars().collect();
    let mut words = Vec::new();
    let mut current = String::new();
    for (position, &character) in characters.iter().enumerate() {
        if character == '_' {
            words.extend((!current.is_empty()).then(|| std::mem::take(&mut current)));
            continue;
        }
        if character.is_uppercase() && !current.is_empty() {
            let previous = characters[position - 1];
            let next_is_lowercase = characters
                .get(position + 1)
                .is_some_and(|next| next.is_lowercase());
            if previous.is_lowercase()
                || previous.is_ascii_digit()
                || (previous.is_uppercase() && next_is_lowercase)
            {
                words.push(std::mem::take(&mut current));
            }
        }
        current.push(character);
    }
    words.extend((!current.is_empty()).then_some(current));
    words
}

#[cfg(test)]
mod tests;
