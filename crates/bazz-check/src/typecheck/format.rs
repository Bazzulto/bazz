//! The templates of `String.Format`, `Error.Format` and `text.Format`:
//! a placeholder must have its argument (spec chapter 5, "Formatting").
//!
//! Entry point: `Checker::format_template`, called after the arguments of
//! a library `Format` call are checked.
//!
//! When the template is known at compile time (a string literal without
//! interpolations, or a constant holding one), the compiler can read its
//! placeholders, and `{2}` with two arguments is E0069 before the program
//! runs, and so is a brace that is neither a placeholder nor `{{` or `}}`.
//! A template read while the program runs is checked then: the same
//! mistakes throw a `FormatError`.

use bazz_syntax::ast::{Expression, ExpressionKind, StringPart};
use bazz_syntax::diagnostic::Diagnostic;

use crate::symbols::SymbolKind;
use crate::types::Type;

use super::calls::Callee;
use super::Checker;

impl Checker<'_> {
    /// E0069 for a placeholder of a known template with no argument. The
    /// template is the first argument of `String.Format` and
    /// `Error.Format`, and the object of `text.Format(...)`. A List passed
    /// as the `params` List itself holds a number of arguments only known
    /// while the program runs, so it is not checked.
    pub(crate) fn format_template(
        &mut self,
        callee: &Callee,
        object: &Expression,
        arguments: &[Expression],
    ) {
        let through_type = self.final_symbol(object).is_some_and(|symbol| {
            matches!(
                self.context.program.symbol(symbol).kind,
                SymbolKind::BuiltinType
            )
        });
        let (template, given) = match (through_type, arguments.split_first()) {
            (true, Some((template, rest))) => (template, rest.len()),
            (true, None) => return,
            (false, _) => {
                let receiver = self
                    .context
                    .program
                    .expression_types
                    .get(&(self.file, object.span));
                if receiver.is_none_or(|&ty| self.get(ty) != Type::String) {
                    return;
                }
                (object, arguments.len())
            }
        };
        if self.passes_params_list(callee, arguments) {
            return;
        }
        let Some(text) = self.template_text(template, 0) else {
            return;
        };
        let found = placeholders(&text).into_iter().find(|piece| match piece {
            Piece::Placeholder(index) => *index >= given,
            Piece::Stray(_) => true,
        });
        let diagnostic = match found {
            None => return,
            Some(Piece::Placeholder(index)) => Diagnostic::error(
                "E0069",
                format!(
                    "the template has a placeholder {{{index}}}, but {given} argument{} {} given",
                    if given == 1 { "" } else { "s" },
                    if given == 1 { "is" } else { "are" }
                ),
                template.span,
                format!("placeholder {{{index}}} needs argument number {index}, counting from 0"),
            )
            .with_help("pass one argument for each placeholder, or number the placeholders from 0"),
            Some(Piece::Stray(written)) => Diagnostic::error(
                "E0069",
                format!("the template has `{written}`, which is not a placeholder"),
                template.span,
                "a placeholder is a number in braces, such as {0}",
            )
            .with_help("write a literal brace twice, {{ or }}, or number the placeholder: {0}"),
        };
        self.report(diagnostic);
    }

    /// The text of a template known at compile time: a string literal
    /// without interpolations, or a constant that holds one.
    fn template_text(&self, template: &Expression, depth: usize) -> Option<String> {
        match &template.kind {
            ExpressionKind::String(parts) => parts
                .iter()
                .map(|part| match part {
                    StringPart::Text { value, .. } => Some(value.as_str()),
                    StringPart::Interpolation(_) => None,
                })
                .collect(),
            ExpressionKind::Parenthesized(inner) => self.template_text(inner, depth),
            ExpressionKind::Name | ExpressionKind::Member { .. } if depth < 64 => {
                let name = match &template.kind {
                    ExpressionKind::Member { name, .. } => *name,
                    _ => template.span,
                };
                let symbol = self.symbol_at(name)?;
                let &(_, constant) = self.tables.constants.get(&symbol)?;
                self.template_text(&constant.value, depth + 1)
            }
            _ => None,
        }
    }
}

/// What a template holds besides plain text.
enum Piece {
    /// `{2}`: argument number 2.
    Placeholder(usize),
    /// A brace that is neither a placeholder nor `{{` or `}}`: a lone `{`
    /// or `}`, or `{x}`, as written, to quote in the message.
    Stray(String),
}

/// The placeholders and the stray braces of a template, in order. `{{` and
/// `}}` are literal braces, so they are neither.
fn placeholders(text: &str) -> Vec<Piece> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(['{', '}']) {
        let tail = &rest[at..];
        if tail.starts_with("{{") || tail.starts_with("}}") {
            rest = &tail[2..];
            continue;
        }
        if let Some(after) = tail.strip_prefix('}') {
            found.push(Piece::Stray("}".to_string()));
            rest = after;
            continue;
        }
        let Some(close) = tail.find('}') else {
            found.push(Piece::Stray("{".to_string()));
            break;
        };
        let inside = &tail[1..close];
        let digits = !inside.is_empty() && inside.chars().all(|c| c.is_ascii_digit());
        match inside.parse::<usize>() {
            Ok(index) if digits => found.push(Piece::Placeholder(index)),
            _ => found.push(Piece::Stray(tail[..=close].to_string())),
        }
        rest = &tail[close + 1..];
    }
    found
}
