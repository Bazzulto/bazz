//! Types as written in the source: `Int`, `List<T>`, `String?`, tuples and
//! function types.
//!
//! Entry point: `ty`. In a type there is no doubt about `<`: it always opens
//! type arguments. The rules come from spec chapters 3, 4 and 7.

use super::Parser;
use crate::ast::*;
use crate::token::{Keyword, TokenKind};

impl<'source> Parser<'source> {
    /// type = ( named-type | parenthesized-type ) [ "?" ]
    pub(super) fn ty(&mut self) -> Type {
        self.type_with(true)
    }

    /// The return type of a lambda, between its parameters and its `=>`,
    /// as in `(a: Int) Int => a * 2`. It is read like any type, except that
    /// a `=>` at the top level never makes a function type: that `=>`
    /// starts the lambda's body. Without this rule `(a: Int) (Int, Error)
    /// => ...` would read `(Int, Error) => ...` as a function type. A
    /// lambda that returns a function groups its return type in
    /// parentheses: `() ((Int) => Int) => ...`.
    pub(super) fn lambda_result(&mut self) -> Type {
        self.type_with(false)
    }

    /// `ty`, with or without function types at the top level.
    fn type_with(&mut self, function_arrow: bool) -> Type {
        let start = self.peek().span;
        let base = match self.peek_kind() {
            TokenKind::Identifier => self.named_type(),
            TokenKind::LeftParen => self.parenthesized_type(function_arrow),
            _ => {
                self.expected(
                    "a type",
                    "write a type such as `Int`, `List<String>` or `String?`",
                );
                return self.error_type();
            }
        };
        if self.eat(TokenKind::Question).is_some() {
            return Type {
                kind: TypeKind::Nullable(Box::new(base)),
                span: self.span_from(start),
            };
        }
        base
    }

    /// named-type = path [ "<" type { "," type } ">" ]
    pub(super) fn named_type(&mut self) -> Type {
        let path = self.path("a type name");
        let mut arguments = Vec::new();
        if self.at(TokenKind::Less) {
            let open = self.advance();
            arguments = self.comma_list(open, TokenKind::Greater, Parser::ty);
            if arguments.is_empty() {
                self.empty_list_error(open, "a type");
            }
        }
        Type {
            span: self.span_from(path.span),
            kind: TypeKind::Named { path, arguments },
        }
    }

    /// parenthesized-type = "(" [ type { "," type } ] ")" [ [ "throws" ] "=>" type ]
    ///
    /// Three types start with `(`:
    ///
    /// - with `=>` after the `)`, a function type: `(Int) => Int`, or
    ///   `(String) throws => Int` for a function that can throw;
    /// - with two or more types, a tuple: `(Int, Error)`;
    /// - with one type, that type, only grouped: `(Int)` is `Int`.
    ///
    /// Grouping is what makes `((Int) => Int)?` a nullable function, where
    /// `(Int) => Int?` is a function that returns an `Int?`.
    fn parenthesized_type(&mut self, function_arrow: bool) -> Type {
        let open = self.advance();
        let elements = self.comma_list(open, TokenKind::RightParen, Parser::ty);
        let span_end = self.span_from(open.span);
        let throws = function_arrow
            && self.at(TokenKind::Keyword(Keyword::Throws))
            && self.peek_at(1).kind == TokenKind::Arrow;
        if throws {
            self.advance();
        }
        if function_arrow && self.eat(TokenKind::Arrow).is_some() {
            return Type {
                kind: TypeKind::Function {
                    parameters: elements,
                    result: Box::new(self.ty()),
                    throws,
                },
                span: self.span_from(open.span),
            };
        }
        let kind = match elements.len() {
            0 => {
                self.expected(
                    "`=>`",
                    "`()` alone is not a type; a function with no parameters is written `() => Int`",
                );
                TypeKind::Error
            }
            1 => elements.into_iter().next().expect("one element").kind,
            _ => TypeKind::Tuple(elements),
        };
        Type {
            kind,
            span: span_end,
        }
    }

    /// path = name { "." name }
    pub(super) fn path(&mut self, what: &str) -> Path {
        let start = self.peek().span;
        let mut segments = vec![self.name(what)];
        while self.at(TokenKind::Dot) && self.peek_at(1).kind == TokenKind::Identifier {
            self.advance();
            segments.push(self.advance().span);
        }
        Path {
            segments,
            span: self.span_from(start),
        }
    }
}
