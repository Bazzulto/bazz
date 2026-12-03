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

    /// arm = pattern [ "when" expression ] "=>" expression
    fn arm(&mut self) -> SwitchArm {
        let start = self.peek().span;
        let pattern = self.pattern();
        let guard = self.at_word("when").then(|| {
            self.advance();
            self.guard()
        });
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
            guard,
            value,
            span: self.span_from(start),
        }
    }

    /// The condition after `when`. It ends at the `=>` of the arm, so a
    /// name right before that `=>` is a name, not a lambda: in
    /// `when ready => 1`, `ready => 1` would otherwise read as one. Inside
    /// brackets a lambda is a lambda again (`comma_list` resets the flag):
    /// `when xs.Any(x => x > 0) => ...` works.
    fn guard(&mut self) -> Expression {
        let outer = std::mem::replace(&mut self.in_guard, true);
        let guard = self.expression();
        self.in_guard = outer;
        guard
    }

    /// pattern = "_" | [ "-" ] literal | type [ name ]
    ///
    /// A pattern is not a full expression: `x => ...` would read as a
    /// lambda. So it is read by hand: a literal, `_`, or something that
    /// starts with a name. That last one is read as a type, because a
    /// type is the longest thing it can be: `Color.Red` reads as a path
    /// like `Shapes.Circle`, and `List<Int>`, `Circle?` and `Circle c`
    /// can only be types. A bare path stays a `Pattern::Value`, since the
    /// parser cannot tell the type `Circle` from the constant `MAX`;
    /// phase B decides (spec chapter 5, "Type patterns").
    pub(super) fn pattern(&mut self) -> Pattern {
        let token = self.peek();
        if token.kind == TokenKind::Identifier && token.span.text(self.source) == "_" {
            self.advance();
            return Pattern::Discard(token.span);
        }
        let value = match token.kind {
            TokenKind::Identifier => {
                let ty = self.ty();
                let binding = (self.at(TokenKind::Identifier) && !self.at_word("when"))
                    .then(|| self.advance().span);
                return match (ty.kind, binding) {
                    (TypeKind::Named { path, arguments }, None) if arguments.is_empty() => {
                        Pattern::Value(path_expression(path))
                    }
                    (kind, binding) => Pattern::Type {
                        ty: Type {
                            kind,
                            span: ty.span,
                        },
                        binding,
                    },
                };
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
                    .with_help("a pattern is a constant, an enum value such as `Color.Red`, a type such as `Circle c`, or `_` for anything else"),
                );
                self.error_expression()
            }
        };
        Pattern::Value(value)
    }
}

/// `Color.Red` as an expression: a name, then a member for each dot.
fn path_expression(path: Path) -> Expression {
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
