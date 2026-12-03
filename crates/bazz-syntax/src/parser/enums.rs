//! Enums: `enum Color { Red, Green, Blue }`, with methods after the
//! values.
//!
//! Entry point: `enum_declaration`, called by `item`. The rules come from
//! spec chapter 6, "Enums".

use super::modifiers::{Allowed, Body, Modifiers};
use super::Parser;
use crate::ast::*;
use crate::span::Span;
use crate::token::{Keyword, TokenKind};

impl<'source> Parser<'source> {
    /// enum = modifiers "enum" name "{" value { "," value } { method } "}"
    /// value = name [ "=" expression ]
    ///
    /// The values come first, separated by commas, then the methods, if
    /// any (spec chapter 6, "Enums"). A value may sit on its own line: the
    /// comma after it is what promises the next one.
    pub(super) fn enum_declaration(
        &mut self,
        modifiers: Modifiers,
        start: Span,
        is_open: bool,
    ) -> Enum {
        self.check_modifiers(
            &modifiers,
            Allowed {
                what: "an enum",
                visibility: true,
                ..Allowed::NOTHING
            },
        );
        let doc = self.take_doc(start);
        self.advance();
        let name = self.name("an enum name");
        let (mut values, mut methods) = (Vec::new(), Vec::new());
        let Some(open) = self.expect_open_brace("an enum body") else {
            return Enum {
                doc,
                visibility: modifiers.visibility,
                is_open,
                name,
                values,
                methods,
                span: self.span_from(start),
            };
        };
        self.skip_semicolons();
        while self.at(TokenKind::Identifier) {
            let value_start = self.peek().span;
            let doc = self.take_doc(value_start);
            let value_name = self.advance().span;
            let value = self.eat(TokenKind::Equal).map(|_| self.expression());
            values.push(EnumValue {
                doc,
                name: value_name,
                value,
                span: self.span_from(value_start),
            });
            let Some(comma) = self.eat(TokenKind::Comma) else {
                break;
            };
            self.skip_semicolons();
            let ended = !self.at(TokenKind::Identifier);
            if self.trailing_comma(comma, ended) {
                break;
            }
        }
        if values.is_empty() {
            self.expected(
                "an enum value",
                "an enum lists its values first: `enum Color { Red, Green, Blue }`",
            );
        }
        while !self.at_block_end(open) {
            let before = self.position;
            let method_start = self.peek().span;
            let method_modifiers = self.modifiers();
            if self.at(TokenKind::Keyword(Keyword::Function)) {
                self.check_modifiers(
                    &method_modifiers,
                    Allowed {
                        what: "a method of an enum",
                        visibility: true,
                        is_static: true,
                        ..Allowed::NOTHING
                    },
                );
                let body = self.method_body("a method needs a body in `{ }`");
                methods.push(self.function(&method_modifiers, method_start, body));
            } else {
                self.expected(
                    "a method",
                    "after its values, an enum holds only methods: `public function ToHex() String { ... }`; separate the values with `,`",
                );
            }
            self.end_of_statement();
            self.ensure_progress(before);
        }
        Enum {
            doc,
            visibility: modifiers.visibility,
            is_open,
            name,
            values,
            methods,
            span: self.span_from(start),
        }
    }
}
