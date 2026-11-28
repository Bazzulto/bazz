//! The `switch` expression: `color switch { Color.Red => "red", _ => "?" }`.
//!
//! Entry point: `switches`, called by `binary` on each operand right after
//! its prefix operators. That gives `switch` the place C# gives it: it
//! binds looser than `-x` and tighter than `*`, so `a + b switch { ... }`
//! switches on `b`, and `-x switch { ... }` on `-x`. The rules come from
//! spec chapter 5, "switch".

use super::Parser;
use crate::ast::*;
use crate::diagnostic::Diagnostic;
use crate::token::{Keyword, TokenKind};

impl<'source> Parser<'source> {
    /// operand { "switch" "{" arm { "," arm } "}" }
    pub(super) fn switches(&mut self, mut subject: Expression) -> Expression {
        while self.at(TokenKind::Keyword(Keyword::Switch)) {
            self.advance();
            let Some(open) = self.expect_open_brace("the arms of a `switch`") else {
                return subject;
            };
            let arms = self.comma_list(open, TokenKind::RightBrace, Parser::arm);
            if arms.is_empty() {
                self.empty_list_error(open, "an arm");
            }
            if self.recovering {
                self.skip_arms();
            }
            let span = self.span_from(subject.span);
            subject = Expression {
                kind: ExpressionKind::Switch {
                    subject: Box::new(subject),
                    arms,
                },
                span,
            };
        }
        subject
    }

    /// After a mistake inside the arms, skips to the `}` that closes them,
    /// so the rest of the arms are not read as statements. Braces opened on
    /// the way, such as a lambda's, are counted.
    fn skip_arms(&mut self) {
        let mut depth = 0usize;
        loop {
            match self.peek_kind() {
                TokenKind::EndOfFile => return,
                TokenKind::LeftBrace => depth += 1,
                TokenKind::RightBrace if depth == 0 => {
                    self.advance();
                    return;
                }
                TokenKind::RightBrace => depth -= 1,
                _ => {}
            }
            self.advance();
        }
    }

    /// arm = pattern "=>" expression
    fn arm(&mut self) -> SwitchArm {
        let start = self.peek().span;
        let pattern = self.pattern();
        let value = if self.eat(TokenKind::Arrow).is_some() {
            self.expression()
        } else {
            self.expected(
                "`=>`",
                "an arm reads `pattern => value`, such as `Color.Red => \"red\"`",
            );
            self.error_expression()
        };
        SwitchArm {
            pattern,
            value,
            span: self.span_from(start),
        }
    }

    /// pattern = "_" | [ "-" ] literal | name { "." name }
    ///
    /// A pattern is not a full expression: `x => ...` would read as a
    /// lambda. So it is read by hand, and only what v1 patterns can be: a
    /// literal, a name or a dotted name such as `Color.Red`, or `_`.
    fn pattern(&mut self) -> Pattern {
        let token = self.peek();
        if token.kind == TokenKind::Identifier && token.span.text(self.source) == "_" {
            self.advance();
            return Pattern::Discard(token.span);
        }
        let value = match token.kind {
            TokenKind::Identifier => {
                let path = self.path("a pattern");
                let mut segments = path.segments.into_iter();
                let first = segments.next().expect("a path has a name");
                let mut value = Expression {
                    kind: ExpressionKind::Name,
                    span: first,
                };
                for name in segments {
                    value = Expression {
                        span: value.span.merge(name),
                        kind: ExpressionKind::Member {
                            object: Box::new(value),
                            name,
                        },
                    };
                }
                value
            }
            TokenKind::Minus
            | TokenKind::Integer
            | TokenKind::Float
            | TokenKind::Char
            | TokenKind::StringStart
            | TokenKind::Keyword(Keyword::True | Keyword::False | Keyword::Null) => self.unary(),
            _ => {
                self.syntax_error(
                    Diagnostic::error(
                        "E0050",
                        format!("expected a pattern, found {}", self.describe(token)),
                        token.span,
                        "expected a pattern",
                    )
                    .with_help("a pattern is a constant, an enum value such as `Color.Red`, or `_` for anything else"),
                );
                self.error_expression()
            }
        };
        Pattern::Value(value)
    }
}
