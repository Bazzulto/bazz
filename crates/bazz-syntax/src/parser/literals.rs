//! Literals: numbers, characters and strings, turned from text into values.
//!
//! Entry points: `integer_value` (with E0008 for a number too large for
//! any integer type), `smallest_int` (the one case where a `-` changes
//! what fits), `character_value` (`'a'`) and `string` (text and
//! interpolations). The lexer already cut and checked the text (spec
//! chapter 2); here it gets its value.

use super::Parser;
use crate::ast::*;
use crate::diagnostic::Diagnostic;
use crate::span::Span;
use crate::token::{Token, TokenKind};

impl<'source> Parser<'source> {
    /// `-9223372036854775808`, the smallest Int, whose digits alone do not
    /// fit (spec chapter 2). Called right after a `-`, with the integer as
    /// the next token. It folds the two into one literal when the literal is
    /// exactly 2^63 in decimal and nothing postfix follows it, since
    /// `-9223372036854775808.Abs()` means `-(9223372036854775808.Abs())`.
    /// Any other integer returns `None` and is read normally.
    pub(super) fn smallest_int(&mut self, minus: Span) -> Option<Expression> {
        let literal = self.peek();
        let postfix_follows = matches!(
            self.peek_at(1).kind,
            TokenKind::Dot | TokenKind::LeftParen | TokenKind::LeftBracket
        );
        let digits: String = literal
            .span
            .text(self.source)
            .chars()
            .filter(|character| *character != '_')
            .collect();
        if postfix_follows || digits != "9223372036854775808" {
            return None;
        }
        self.advance();
        Some(Expression {
            kind: ExpressionKind::Integer(i64::MIN.into()),
            span: minus.merge(literal.span),
        })
    }

    /// The value of an integer literal, with E0008 when it does not fit
    /// even a UInt64, the widest integer type.
    ///
    /// A value between the largest Int and the largest UInt64 is kept: it
    /// is fine where a UInt64 is expected, which only the checker knows, so
    /// the checker reports it anywhere else (spec chapter 2).
    ///
    /// `from_str_radix` does the work once the prefix and the `_` are gone.
    /// A literal that is malformed (`0x`, `0b102`) was already reported by
    /// the lexer as E0007, so only overflow is reported here.
    pub(super) fn integer_value(&mut self, token: Token) -> i128 {
        let text = token.span.text(self.source);
        let (radix, digits) = match text.get(..2) {
            Some("0x") => (16, &text[2..]),
            Some("0b") => (2, &text[2..]),
            _ => (10, text),
        };
        let digits: String = digits
            .chars()
            .filter(|character| *character != '_')
            .collect();
        match u64::from_str_radix(&digits, radix) {
            Ok(value) => return value.into(),
            Err(error) if *error.kind() == std::num::IntErrorKind::PosOverflow => {}
            Err(_) => return 0,
        }
        self.error(
            Diagnostic::error(
                "E0008",
                format!("`{text}` is too large for any integer type"),
                token.span,
                "the largest integer, a UInt64, is 18446744073709551615",
            )
            .with_help("use a smaller number; for a value this large, use a Float"),
        );
        0
    }

    /// The character of a `'a'` literal, its escape decoded. A literal that
    /// does not hold exactly one character was reported by the lexer
    /// (E0064); its first character stands in, so the tree stays whole.
    pub(super) fn character_value(&self, token: Token) -> char {
        let text = token.span.text(self.source);
        let inside = text
            .strip_prefix('\'')
            .map(|rest| rest.strip_suffix('\'').unwrap_or(rest))
            .unwrap_or(text);
        decode_escapes(inside).chars().next().unwrap_or('\0')
    }

    /// string = StringStart { StringText | InterpolationStart expression
    ///          InterpolationEnd } StringEnd
    ///
    /// The lexer already cut the string into these tokens, so the parser
    /// only collects them. The code inside `{...}` is an ordinary
    /// expression, parsed by the ordinary functions.
    pub(super) fn string(&mut self) -> Expression {
        let start = self.advance().span;
        let mut parts = Vec::new();
        loop {
            let token = self.peek();
            match token.kind {
                TokenKind::StringText => {
                    self.advance();
                    parts.push(StringPart::Text {
                        value: decode_escapes(token.span.text(self.source)),
                        span: token.span,
                    });
                }
                TokenKind::InterpolationStart => {
                    self.advance();
                    // `{}` is empty: the lexer reported it (E0005).
                    if self.eat(TokenKind::InterpolationEnd).is_some() {
                        continue;
                    }
                    let was_recovering = self.recovering;
                    parts.push(StringPart::Interpolation(self.expression()));
                    if self.eat(TokenKind::InterpolationEnd).is_none() {
                        self.expected(
                            "`}` to end the interpolation",
                            "an interpolation holds one expression, such as `{count + 1}`",
                        );
                        // The interpolation is a small world of its own:
                        // skip to its end and go on with the string.
                        while !matches!(
                            self.peek_kind(),
                            TokenKind::InterpolationEnd
                                | TokenKind::StringEnd
                                | TokenKind::EndOfFile
                        ) {
                            self.advance();
                        }
                        self.eat(TokenKind::InterpolationEnd);
                        self.recovering = was_recovering;
                    }
                }
                TokenKind::StringEnd => {
                    self.advance();
                    break;
                }
                // The lexer always closes a string, even an unclosed one,
                // so this is only reached if that promise breaks.
                _ => break,
            }
        }
        Expression {
            kind: ExpressionKind::String(parts),
            span: self.span_from(start),
        }
    }
}

/// Turns the escapes of a piece of string text into the characters they
/// stand for: `\n` becomes a newline, `\{` a brace. An unknown escape was
/// reported by the lexer (E0003) and is kept as written. `\'` only gets
/// here from a character literal: in a string the lexer refuses it.
fn decode_escapes(text: &str) -> String {
    let mut decoded = String::with_capacity(text.len());
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            decoded.push(character);
            continue;
        }
        match characters.next() {
            Some('n') => decoded.push('\n'),
            Some('t') => decoded.push('\t'),
            Some(other @ ('"' | '\'' | '\\' | '{' | '}')) => decoded.push(other),
            Some(other) => {
                decoded.push('\\');
                decoded.push(other);
            }
            None => decoded.push('\\'),
        }
    }
    decoded
}
