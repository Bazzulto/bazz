//! The parser: from tokens to a syntax tree.
//!
//! Entry point: `parse`, which lexes one file and parses it. Read
//! docs/03-parser.md first: it explains the ideas the parser implements,
//! with diagrams. The grammar comes from the spec chapters 4 to 11; the tree
//! it builds is in `ast.rs`.
//!
//! # How the parser is organized
//!
//! It is a *recursive descent* parser: one function per grammar rule, and a
//! rule that contains another rule calls its function. `block` calls
//! `statement` for each statement, `statement` calls `expression`, and so
//! on. All the functions are methods of one `Parser`, but they live in
//! several files, one per part of the grammar, from the top down:
//!
//! 1. `parser/declarations.rs`: the file, classes, structs, interfaces,
//!    functions, constants, parameters and generics; `parser/members.rs`:
//!    what a class holds (fields, properties, indexers, constructors);
//!    `parser/enums.rs`: enums.
//! 2. `parser/modifiers.rs`: `public`, `static`, `readonly` and the rest,
//!    and which declaration accepts which; `parser/docs.rs`: the `///`
//!    comments each declaration takes.
//! 3. `parser/statements.rs`: `var`, `if`, loops, `defer`, `import`,
//!    assignments and blocks.
//! 4. `parser/expressions.rs`: *Pratt parsing* for operators (`binary`,
//!    `unary`, `postfix`), the operands (`primary`), lambdas and `new`;
//!    `parser/switch.rs`: the `switch` expression and its patterns.
//! 5. `parser/literals.rs`: numbers, characters and strings.
//! 6. `parser/types.rs`: `Int`, `List<T>`, `T?`, tuples, function types.
//!
//! This file holds what they all share: the `Parser` itself and the small
//! helpers to look at tokens, report mistakes and recover from them.
//!
//! Why one struct split over files, and not one struct per file? The rules
//! call each other in a circle (a block holds statements, which hold
//! expressions, which hold lambdas, which hold blocks), so they all need the
//! same position in the same tokens. Rust lets several files add methods to
//! one type, so each file stays short and the circle stays simple.
//!
//! # Mistakes and recovery
//!
//! The parser never stops at the first mistake. It reports it (E0050 and
//! friends, see STYLE.md), puts a placeholder (`ExpressionKind::Error`) in
//! the tree, and enters *panic mode*: it stays quiet until the end of the
//! statement, then skips to the next `;` or `}` and starts fresh. That is
//! `synchronize`. Without the quiet part, one missing `)` would produce a
//! cascade of errors about the tokens after it.

use crate::ast::*;
use crate::diagnostic::Diagnostic;
use crate::lexer::lex;
use crate::span::Span;
use crate::token::{DocComment, Token, TokenKind};

mod declarations;
mod docs;
mod enums;
mod expressions;
mod literals;
mod members;
mod modifiers;
mod statements;
mod switch;
mod types;

/// Lexes and parses the text of one file.
///
/// It always returns a whole tree, even when the text has mistakes: the
/// parts it could not read become `Error` nodes. The diagnostics of the
/// lexer and the parser come back together, in source order, which is how
/// people read them.
pub fn parse(source: &str) -> (File, Vec<Diagnostic>) {
    parse_file(source, false)
}

/// Lexes and parses a library declaration file, such as
/// `library/Bazzulto/String.bazz` (spec chapter 13, "How the library is
/// declared").
///
/// The language is the same, with two differences that only the library
/// needs, so a program of yours can never write them: a method or a
/// constructor has no body, because bazz-vm implements it in Rust, and an
/// enum can be `open`. The compiler knows a file is a library file because
/// it loads it as one, not by anything written in the file.
pub fn parse_library(source: &str) -> (File, Vec<Diagnostic>) {
    parse_file(source, true)
}

/// The help line for a body written in a library declaration file.
const LIBRARY_BODY: &str =
    "a library declaration has no body: the signature is the promise, and bazz-vm keeps it";

fn parse_file(source: &str, library: bool) -> (File, Vec<Diagnostic>) {
    let (tokens, docs, mut diagnostics) = lex(source);
    let used_docs = vec![false; docs.len()];
    let mut parser = Parser {
        source,
        tokens,
        position: 0,
        diagnostics: Vec::new(),
        recovering: false,
        in_guard: false,
        docs,
        used_docs,
        library,
    };
    let file = parser.file();
    parser.unused_docs();
    diagnostics.extend(parser.diagnostics);
    // A stable sort: at the same position, the lexer's report stays first.
    diagnostics.sort_by_key(|diagnostic| diagnostic.span.start);
    (file, diagnostics)
}

struct Parser<'source> {
    source: &'source str,
    /// Always ends with `EndOfFile`; the lexer promises it.
    tokens: Vec<Token>,
    /// The index of the next token to read.
    position: usize,
    diagnostics: Vec<Diagnostic>,
    /// Panic mode: a syntax error was reported and the parser has not yet
    /// reached a `;` or `}` to start fresh from. While it is set,
    /// `syntax_error` stays quiet.
    recovering: bool,
    /// Reading the guard of a `switch` arm, after `when`: a name followed
    /// by `=>` there ends the guard instead of starting a lambda
    /// (`switch.rs`, `guard`).
    in_guard: bool,
    /// The doc comments of the file, and which ones a declaration took.
    docs: Vec<DocComment>,
    used_docs: Vec<bool>,
    /// Reading a library declaration file (`parse_library`).
    library: bool,
}

impl<'source> Parser<'source> {
    fn peek(&self) -> Token {
        self.peek_at(0)
    }

    fn peek_kind(&self) -> TokenKind {
        self.peek().kind
    }

    /// The token `ahead` places after the current one. Past the end, it is
    /// the `EndOfFile` token, so callers never run out of tokens.
    fn peek_at(&self, ahead: usize) -> Token {
        let last = self.tokens.len() - 1;
        self.tokens[(self.position + ahead).min(last)]
    }

    fn at(&self, kind: TokenKind) -> bool {
        self.peek_kind() == kind
    }

    /// Is the current token the contextual keyword `word` (`as`, `where`,
    /// `dynamic`)? The lexer emits them as plain names; here they matter.
    fn at_word(&self, word: &str) -> bool {
        let token = self.peek();
        token.kind == TokenKind::Identifier && token.span.text(self.source) == word
    }

    /// Steps over the current token and returns it. It never steps past
    /// `EndOfFile`.
    fn advance(&mut self) -> Token {
        let token = self.peek();
        if token.kind != TokenKind::EndOfFile {
            self.position += 1;
        }
        token
    }

    fn eat(&mut self, kind: TokenKind) -> Option<Token> {
        if self.at(kind) {
            Some(self.advance())
        } else {
            None
        }
    }

    fn skip_semicolons(&mut self) {
        while matches!(self.peek_kind(), TokenKind::Semicolon { .. }) {
            self.advance();
        }
    }

    /// The span from `start` to the end of the last token read.
    ///
    /// This is how a node gets its span: remember where it started, parse
    /// its parts, then stretch to the last token. When nothing was read
    /// since `start` (an error), the span is just `start`.
    fn span_from(&self, start: Span) -> Span {
        let end = match self.position {
            0 => start.end,
            position => self.tokens[position - 1].span.end,
        };
        Span::new(start.start, end.max(start.end))
    }

    /// A name, or a report that one is missing. On a mistake it returns an
    /// empty span where the name should be, so the tree stays whole.
    fn name(&mut self, what: &str) -> Span {
        let token = self.peek();
        if token.kind == TokenKind::Identifier {
            self.advance();
            return token.span;
        }
        let help = match token.kind {
            TokenKind::Keyword(keyword) => format!(
                "`{}` is a keyword, so it cannot be a name; choose another one",
                keyword.as_str()
            ),
            _ => "a name starts with a letter or `_`, such as `total` or `Circle`".to_string(),
        };
        self.expected(what, help);
        Span::new(token.span.start, token.span.start)
    }

    fn expect(&mut self, kind: TokenKind, what: &str, help: &str) -> Option<Token> {
        let token = self.eat(kind);
        if token.is_none() {
            self.expected(what, help);
        }
        token
    }

    /// Expects the `{` that opens a block, class or interface body.
    fn expect_open_brace(&mut self, what: &str) -> Option<Token> {
        let help = if self.at(TokenKind::Equal) {
            "to compare two values, write `==`; `=` assigns, and an assignment is a statement"
                .to_string()
        } else {
            format!("{what} is written in braces, even when it holds one line")
        };
        self.expect(TokenKind::LeftBrace, "`{`", &help)
    }

    /// Expects the bracket that closes `open`, with a help line that says
    /// on which line `open` is.
    fn expect_close(&mut self, open: Token, close: TokenKind) {
        if self.eat(close).is_none() {
            let close_text = closing_text(close);
            let line = open.span.start_position(self.source).line;
            let open_text = open.span.text(self.source);
            self.expected(
                &format!("`{close_text}`"),
                format!("add `{close_text}` to close the `{open_text}` on line {line}"),
            );
        }
    }

    /// Is the parser at the `}` that closes the block opened by `open`? It
    /// steps over the `}`, reports a missing one at the end of the file,
    /// and skips the `;` between statements on the way.
    fn at_block_end(&mut self, open: Token) -> bool {
        self.skip_semicolons();
        match self.peek_kind() {
            TokenKind::RightBrace => {
                self.advance();
                true
            }
            TokenKind::EndOfFile => {
                self.expect_close(open, TokenKind::RightBrace);
                true
            }
            _ => false,
        }
    }

    /// `[ element { "," element } ]` up to `close`, which it also reads.
    /// An empty list is fine here; callers that need an element check.
    fn comma_list<T>(
        &mut self,
        open: Token,
        close: TokenKind,
        mut element: impl FnMut(&mut Parser<'source>) -> T,
    ) -> Vec<T> {
        // Inside brackets, a `=>` is never the end of a guard.
        let in_guard = std::mem::replace(&mut self.in_guard, false);
        let elements = self.comma_list_inside(open, close, &mut element);
        self.in_guard = in_guard;
        elements
    }

    fn comma_list_inside<T>(
        &mut self,
        open: Token,
        close: TokenKind,
        element: &mut impl FnMut(&mut Parser<'source>) -> T,
    ) -> Vec<T> {
        let mut elements = Vec::new();
        // Inside `{ }` the lexer inserts `;` at line ends, so a multi-line
        // `new { ... }` ends with one before its `}`.
        let skip_semicolons = |parser: &mut Parser| {
            if close == TokenKind::RightBrace {
                parser.skip_semicolons();
            }
        };
        skip_semicolons(self);
        while !self.at(close) {
            elements.push(element(self));
            let Some(comma) = self.eat(TokenKind::Comma) else {
                break;
            };
            skip_semicolons(self);
            let ended = self.at(close);
            if self.trailing_comma(comma, ended) {
                break;
            }
        }
        skip_semicolons(self);
        if !elements.is_empty() && !self.at(close) {
            // After an element, the next token can only be `,` or the
            // closing bracket: say both, so `F(a b)` reads clearly.
            let close_text = closing_text(close);
            let line = open.span.start_position(self.source).line;
            let open_text = open.span.text(self.source);
            let help = if close == TokenKind::Greater && self.at(TokenKind::GreaterEqual) {
                // `List<Int>=x`: the lexer takes the longest operator it can
                // (spec chapter 2), so `>=` is one token and no `>` is left.
                "`>=` is read as one operator here; put a space between `>` and `=`".to_string()
            } else {
                format!("separate the items with `,`, and close the `{open_text}` on line {line} with `{close_text}`")
            };
            self.expected(&format!("`,` or `{close_text}`"), help);
            return elements;
        }
        self.expect_close(open, close);
        elements
    }

    /// A comma with nothing after it, as in `F(a, b,)`: E0050 when `ended`
    /// says the list is over right after `comma`. Returns `ended`.
    ///
    /// Bazz has no trailing commas (spec chapter 5): a comma always
    /// promises one more item, so a list reads the same everywhere. The
    /// parser still knows where it is, so it reports the comma and goes
    /// on as if it were not there. In panic mode it stays quiet, like
    /// every other report after the first mistake of a statement.
    fn trailing_comma(&mut self, comma: Token, ended: bool) -> bool {
        if ended && !self.recovering {
            self.error(
                Diagnostic::error(
                    "E0050",
                    "unexpected `,` at the end of the list",
                    comma.span,
                    "nothing comes after this comma",
                )
                .with_help("remove the `,`; a list does not end with a comma"),
            );
        }
        ended
    }

    /// `()`, `<>` or `{}` where at least one element is needed.
    fn empty_list_error(&mut self, open: Token, what: &str) {
        let span = self.span_from(open.span);
        let written = span.text(self.source).to_string();
        self.error(
            Diagnostic::error(
                "E0050",
                format!("expected {what} inside `{written}`"),
                span,
                "nothing is written here",
            )
            .with_help(format!("write at least {what} between the brackets")),
        );
    }

    fn at_statement_end(&self) -> bool {
        matches!(
            self.peek_kind(),
            TokenKind::Semicolon { .. } | TokenKind::RightBrace | TokenKind::EndOfFile
        )
    }

    /// Ends a statement or a declaration: reads its `;`, or accepts the `}`
    /// that closes the block, or the end of the file. After a syntax error
    /// it skips ahead instead, to a place where parsing can start fresh.
    fn end_of_statement(&mut self) {
        if !self.recovering && !self.at_statement_end() {
            self.expected(
                "end of line",
                "put each statement on its own line, or separate them with `;`",
            );
        }
        if self.recovering {
            self.synchronize();
        } else if matches!(self.peek_kind(), TokenKind::Semicolon { .. }) {
            self.advance();
        }
    }

    /// Error recovery: skips tokens up to the end of the broken statement,
    /// then leaves panic mode.
    ///
    /// It stops after the next `;`, or in front of a `}` that would close
    /// the current block, whichever comes first. Brackets opened while
    /// skipping are counted, so a `;` or `}` inside a skipped `{ ... }`
    /// does not stop it early.
    fn synchronize(&mut self) {
        let mut depth = 0usize;
        loop {
            match self.peek_kind() {
                TokenKind::EndOfFile => break,
                TokenKind::Semicolon { .. } if depth == 0 => {
                    self.advance();
                    break;
                }
                TokenKind::RightBrace if depth == 0 => break,
                TokenKind::LeftParen | TokenKind::LeftBracket | TokenKind::LeftBrace => {
                    depth += 1;
                }
                TokenKind::RightParen | TokenKind::RightBracket | TokenKind::RightBrace => {
                    depth = depth.saturating_sub(1);
                }
                _ => {}
            }
            self.advance();
        }
        self.recovering = false;
    }

    /// A loop that reads statements or members must move forward on every
    /// turn. A stray token that no rule accepts, and that `synchronize`
    /// would stop in front of, is skipped here, so the loop cannot spin.
    fn ensure_progress(&mut self, before: usize) {
        if self.position == before {
            self.advance();
        }
    }

    /// A mistake that leaves the parser lost (E0050): report it, unless
    /// panic mode is on, and enter panic mode.
    fn syntax_error(&mut self, diagnostic: Diagnostic) {
        if !self.recovering {
            self.diagnostics.push(diagnostic);
        }
        self.recovering = true;
    }

    /// A mistake after which the parser still knows where it is, such as
    /// a modifier that does not apply, or a warning: report it and carry
    /// on.
    fn error(&mut self, diagnostic: Diagnostic) {
        self.diagnostics.push(diagnostic);
    }

    /// "expected X, found Y" (E0050), pointing at the current token.
    fn expected(&mut self, what: &str, help: impl Into<String>) {
        let token = self.peek();
        let found = self.describe(token);
        self.syntax_error(
            Diagnostic::error(
                "E0050",
                format!("expected {what}, found {found}"),
                token.span,
                format!("expected {what}"),
            )
            .with_help(help),
        );
    }

    /// A token as a message names it: `` `)` ``, "end of line", "the name
    /// `count`". An automatic semicolon is called "end of line", because
    /// that is what you see (spec chapter 2).
    fn describe(&self, token: Token) -> String {
        let text = token.span.text(self.source);
        match token.kind {
            TokenKind::Semicolon { automatic: true } => "end of line".to_string(),
            TokenKind::EndOfFile => "end of file".to_string(),
            TokenKind::Identifier => format!("the name `{text}`"),
            TokenKind::Integer | TokenKind::Float => format!("the number `{text}`"),
            TokenKind::Char => format!("the character {text}"),
            TokenKind::StringStart => "a string".to_string(),
            _ => format!("`{text}`"),
        }
    }

    fn error_expression(&self) -> Expression {
        let at = self.peek().span.start;
        Expression {
            kind: ExpressionKind::Error,
            span: Span::new(at, at),
        }
    }

    fn error_type(&self) -> Type {
        let at = self.peek().span.start;
        Type {
            kind: TypeKind::Error,
            span: Span::new(at, at),
        }
    }
}

fn closing_text(close: TokenKind) -> &'static str {
    match close {
        TokenKind::RightParen => ")",
        TokenKind::RightBracket => "]",
        TokenKind::RightBrace => "}",
        TokenKind::Greater => ">",
        _ => unreachable!("only closing brackets are passed here"),
    }
}

#[cfg(test)]
mod tests;
