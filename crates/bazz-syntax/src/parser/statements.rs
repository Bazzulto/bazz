//! Statements: `var`, `const`, `if`, loops, `return`, `defer`, `throw`,
//! `try`, `import`, assignments and blocks.
//!
//! Entry points: `statement` and `block`. Most statements start with a
//! keyword that says what they are, so one token of lookahead is enough;
//! only an assignment has to read its left side first. The rules come from
//! spec chapters 4, 5 and 11.

use super::modifiers::{Allowed, Modifiers};
use super::Parser;
use crate::ast::*;
use crate::diagnostic::Diagnostic;
use crate::token::{Keyword, TokenKind};

fn assign_operator(kind: TokenKind) -> Option<AssignOperator> {
    Some(match kind {
        TokenKind::Equal => AssignOperator::Assign,
        TokenKind::PlusEqual => AssignOperator::Add,
        TokenKind::MinusEqual => AssignOperator::Subtract,
        TokenKind::StarEqual => AssignOperator::Multiply,
        TokenKind::SlashEqual => AssignOperator::Divide,
        _ => return None,
    })
}

impl<'source> Parser<'source> {
    /// A statement, then the `;` (or the `}`) that ends it.
    pub(super) fn statement(&mut self) -> Statement {
        let start = self.peek().span;
        // `public var x` in a block: report the modifier, then read the rest.
        let modifiers = self.modifiers();
        self.check_modifiers(&modifiers, Allowed::NOTHING);
        let kind = match self.peek_kind() {
            TokenKind::Keyword(Keyword::Var) => self.var_statement(),
            TokenKind::Keyword(Keyword::Const) => {
                StatementKind::Const(self.constant(&Modifiers::default(), start, "a statement"))
            }
            TokenKind::Keyword(Keyword::If) => self.if_statement(),
            TokenKind::Keyword(Keyword::While) => {
                self.advance();
                let condition = self.expression();
                let body = self.block();
                StatementKind::While { condition, body }
            }
            TokenKind::Keyword(Keyword::For) => self.for_statement(),
            TokenKind::Keyword(Keyword::Return) => {
                self.advance();
                let mut values = Vec::new();
                if !self.at_statement_end() {
                    values.push(self.expression());
                    while let Some(comma) = self.eat(TokenKind::Comma) {
                        let ended = self.at_statement_end();
                        if self.trailing_comma(comma, ended) {
                            break;
                        }
                        values.push(self.expression());
                    }
                }
                StatementKind::Return(values)
            }
            TokenKind::Keyword(Keyword::Break) => {
                self.advance();
                StatementKind::Break
            }
            TokenKind::Keyword(Keyword::Continue) => {
                self.advance();
                StatementKind::Continue
            }
            TokenKind::Keyword(Keyword::Defer) => self.defer_statement(),
            TokenKind::Keyword(Keyword::Throw) => {
                self.advance();
                let value = (!self.at_statement_end()).then(|| self.expression());
                StatementKind::Throw(value)
            }
            // `try f()` alone on a line is an expression; `try {` a statement.
            TokenKind::Keyword(Keyword::Try) if self.peek_at(1).kind == TokenKind::LeftBrace => {
                self.try_statement()
            }
            TokenKind::Keyword(Keyword::Import) => StatementKind::Import(self.import()),
            TokenKind::LeftBrace => StatementKind::Block(self.block()),
            _ => self.expression_or_assignment(),
        };
        let span = self.span_from(start);
        self.end_of_statement();
        Statement { kind, span }
    }

    /// var = "var" name [ ":" type ] [ "=" expression ]
    ///     | "var" name "," name { "," name } "=" expression
    fn var_statement(&mut self) -> StatementKind {
        self.advance();
        let mut names = vec![self.name("a variable name")];
        while let Some(comma) = self.eat(TokenKind::Comma) {
            let ended = matches!(self.peek_kind(), TokenKind::Equal | TokenKind::Colon)
                || self.at_statement_end();
            if self.trailing_comma(comma, ended) {
                break;
            }
            names.push(self.name("a variable name"));
        }
        let destructuring = names.len() > 1;
        let mut ty = None;
        if self.at(TokenKind::Colon) {
            if destructuring {
                self.expected(
                    "`=`",
                    "the names in `var a, b = ...` take their types from the value, so they cannot have one",
                );
            } else {
                self.advance();
                ty = Some(self.ty());
            }
        }
        let value = self.eat(TokenKind::Equal).map(|_| self.expression());
        if destructuring && value.is_none() {
            self.expected(
                "`=` and a value",
                "several names take their values from one tuple or result: `var q, err = try Divide(10, 2)`",
            );
        }
        StatementKind::Var { names, ty, value }
    }

    /// if = "if" expression block [ "else" ( if | block ) ]
    fn if_statement(&mut self) -> StatementKind {
        self.advance();
        let condition = self.expression();
        let then_block = self.block();
        let mut else_branch = None;
        if self.eat(TokenKind::Keyword(Keyword::Else)).is_some() {
            let start = self.peek().span;
            let kind = if self.at(TokenKind::Keyword(Keyword::If)) {
                self.if_statement()
            } else {
                StatementKind::Block(self.block())
            };
            else_branch = Some(Box::new(Statement {
                kind,
                span: self.span_from(start),
            }));
        }
        StatementKind::If {
            condition,
            then_block,
            else_branch,
        }
    }

    /// for = "for" [ name "," ] name "in" expression block
    ///
    /// With two names, the first is the position and the second the
    /// element: `for i, x in xs`. Whether the iterable has positions (a
    /// list does, a range does not) is the checker's question.
    fn for_statement(&mut self) -> StatementKind {
        self.advance();
        let mut index = None;
        let mut variable = self.name("a loop variable");
        if self.eat(TokenKind::Comma).is_some() {
            index = Some(variable);
            variable = self.name("a loop variable for the element");
        }
        if self.eat(TokenKind::Keyword(Keyword::In)).is_none() {
            self.expected("`in`", "a loop reads `for item in list { ... }`");
        }
        let iterable = self.expression();
        let body = self.block();
        StatementKind::For {
            index,
            variable,
            iterable,
            body,
        }
    }

    /// defer = "defer" call
    ///
    /// The spec says `defer` schedules a call, so anything else is refused
    /// here, where the mistake is plain to see.
    fn defer_statement(&mut self) -> StatementKind {
        self.advance();
        let call = self.expression();
        let is_call = matches!(call.kind, ExpressionKind::Call { .. });
        if !is_call && !matches!(call.kind, ExpressionKind::Error) {
            self.error(
                Diagnostic::error(
                    "E0050",
                    "expected a call after `defer`",
                    call.span,
                    "this is not a call",
                )
                .with_help("defer a call, such as `defer file.Close()`"),
            );
        }
        StatementKind::Defer(call)
    }

    /// try = "try" block { catch } [ "finally" block ]
    /// catch = "catch" "(" name ":" type ")" block
    ///
    /// A `try` with neither a `catch` nor a `finally` would do nothing, so
    /// it is refused here. The rules about the types caught, and their
    /// order, are the checker's (spec chapter 10).
    fn try_statement(&mut self) -> StatementKind {
        self.advance();
        let body = self.block();
        let mut catches = Vec::new();
        while self.at(TokenKind::Keyword(Keyword::Catch)) {
            let start = self.advance().span;
            let open = self.eat(TokenKind::LeftParen);
            if open.is_none() {
                self.expected(
                    "`(`",
                    "a catch names the exception it catches: `catch (e: IndexError) { ... }`",
                );
            }
            let name = self.name("a name for the exception");
            if self.eat(TokenKind::Colon).is_none() {
                self.expected(
                    "`:` and a type",
                    "a catch names the type it catches: `catch (e: Error) { ... }`",
                );
            }
            let ty = self.ty();
            if self.eat(TokenKind::RightParen).is_none() {
                self.expected("`)`", "close the parentheses: `catch (e: Error) { ... }`");
            }
            let block = self.block();
            catches.push(Catch {
                name,
                ty,
                body: block,
                span: self.span_from(start),
            });
        }
        let finally = self
            .eat(TokenKind::Keyword(Keyword::Finally))
            .map(|_| self.block());
        if catches.is_empty() && finally.is_none() {
            self.expected(
                "`catch` or `finally`",
                "a `try` block needs a `catch (e: Error) { ... }`, a `finally { ... }`, or both",
            );
        }
        StatementKind::Try {
            body,
            catches,
            finally,
        }
    }

    /// import = "import" name { "." name } [ "as" name | "." "{" names "}" ]
    fn import(&mut self) -> Import {
        let start = self.advance().span;
        let path_start = self.peek().span;
        let mut segments = vec![self.name("a namespace name")];
        let mut selective = None;
        while self.eat(TokenKind::Dot).is_some() {
            if self.at(TokenKind::LeftBrace) {
                let open = self.advance();
                let names = self.comma_list(open, TokenKind::RightBrace, |parser| {
                    parser.name("a name to import")
                });
                if names.is_empty() {
                    self.empty_list_error(open, "a name");
                }
                selective = Some(names);
                break;
            }
            segments.push(self.name("a name"));
        }
        let path_end = segments.last().copied().unwrap_or(path_start);
        let path = Path {
            segments,
            span: path_start.merge(path_end),
        };
        let kind = match selective {
            Some(names) => {
                if self.at_word("as") {
                    self.expected(
                        "end of line",
                        "a selective import cannot be renamed; rename one name with `import A.B.X as Y`",
                    );
                }
                ImportKind::Selective(names)
            }
            None if self.at_word("as") => {
                self.advance();
                ImportKind::Alias(self.name("the new name"))
            }
            None => ImportKind::Whole,
        };
        Import {
            path,
            kind,
            span: self.span_from(start),
        }
    }

    /// An expression statement, or an assignment: both start with an
    /// expression, and only the token after it tells them apart.
    fn expression_or_assignment(&mut self) -> StatementKind {
        let target = self.expression();
        let Some(operator) = assign_operator(self.peek_kind()) else {
            return StatementKind::Expression(target);
        };
        let operator_token = self.advance();
        // An index is a place too: `xs[i] = v` changes one element of a
        // list. Whether the object can be changed that way (a String cannot)
        // is the checker's question.
        let assignable = matches!(
            target.kind,
            ExpressionKind::Name
                | ExpressionKind::Member { .. }
                | ExpressionKind::Index { .. }
                | ExpressionKind::Error
        );
        if !assignable {
            let written = target.span.text(self.source);
            let operator_text = operator_token.span.text(self.source);
            self.error(
                Diagnostic::error(
                    "E0052",
                    format!("`{written}` cannot be assigned to"),
                    target.span,
                    format!("this is on the left of `{operator_text}`"),
                )
                .with_help(
                    "assign to a variable, a field, a list element or `_`, such as `total = 0` or `xs[i] = 0`",
                ),
            );
        }
        let value = self.expression();
        StatementKind::Assign {
            target,
            operator,
            value,
        }
    }

    /// block = "{" { statement } "}"
    pub(super) fn block(&mut self) -> Block {
        let start = self.peek().span;
        let mut statements = Vec::new();
        if let Some(open) = self.expect_open_brace("a block") {
            while !self.at_block_end(open) {
                let before = self.position;
                statements.push(self.statement());
                self.ensure_progress(before);
            }
        }
        Block {
            statements,
            span: self.span_from(start),
        }
    }
}
