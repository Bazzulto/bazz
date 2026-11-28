//! The parser: from tokens to a syntax tree.
//!
//! Entry point: `parse`, which lexes one file and parses it. Read
//! docs/03-parser.md first: it explains the ideas this file implements, with
//! diagrams. The grammar comes from the spec chapters 4 to 11; the tree it
//! builds is in `ast.rs`.
//!
//! # How the parser is organized
//!
//! It is a *recursive descent* parser: one function per grammar rule, and a
//! rule that contains another rule calls its function. `block` calls
//! `statement` for each statement, `statement` calls `expression`, and so
//! on. The sections below follow the grammar from the top down:
//!
//! 1. Files and declarations: `file`, `item`, `class`, `function`...
//! 2. Statements: `statement`, `var_statement`, `if_statement`...
//! 3. Expressions, with *Pratt parsing* for operators: `binary`, `unary`,
//!    `postfix`, `primary`.
//! 4. Types: `ty`, `named_type`, `parenthesized_type`.
//! 5. Small helpers: looking at tokens, reporting, recovering.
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
use crate::token::{Keyword, Token, TokenKind};

/// Lexes and parses the text of one file.
///
/// It always returns a whole tree, even when the text has mistakes: the
/// parts it could not read become `Error` nodes. The diagnostics of the
/// lexer and the parser come back together, in source order, which is how
/// people read them.
pub fn parse(source: &str) -> (File, Vec<Diagnostic>) {
    let (tokens, mut diagnostics) = lex(source);
    let mut parser = Parser {
        source,
        tokens,
        position: 0,
        diagnostics: Vec::new(),
        recovering: false,
    };
    let file = parser.file();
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
}

/// The modifiers written before a declaration, before the parser knows
/// what they belong to. Each one keeps its span, so an error can point at
/// the very word.
#[derive(Default)]
struct Modifiers {
    visibility: Option<Visibility>,
    is_static: Option<Span>,
    is_abstract: Option<Span>,
    is_override: Option<Span>,
    is_readonly: Option<Span>,
}

/// Which modifiers a kind of declaration accepts. Visibility is a separate
/// flag because the four visibility words are accepted or refused together.
struct Allowed {
    what: &'static str,
    visibility: bool,
    is_static: bool,
    is_abstract: bool,
    is_override: bool,
    is_readonly: bool,
}

impl Allowed {
    const NOTHING: Allowed = Allowed {
        what: "a statement",
        visibility: false,
        is_static: false,
        is_abstract: false,
        is_override: false,
        is_readonly: false,
    };
}

/// Whether a function must have a body, or must not. The text is the help
/// line for when the rule is broken.
#[derive(Clone, Copy)]
enum Body {
    Required(&'static str),
    Forbidden(&'static str),
}

/// The binding power of each binary operator: higher binds tighter. The
/// levels follow the table in spec chapter 5, loosest first.
const LEVEL_OR: u8 = 1;
const LEVEL_AND: u8 = 2;
const LEVEL_EQUALITY: u8 = 3;
const LEVEL_COMPARISON: u8 = 4;
const LEVEL_RANGE: u8 = 5;
const LEVEL_ADDITIVE: u8 = 6;
const LEVEL_MULTIPLICATIVE: u8 = 7;

fn binary_operator(kind: TokenKind) -> Option<(BinaryOperator, u8)> {
    Some(match kind {
        TokenKind::OrOr => (BinaryOperator::Or, LEVEL_OR),
        TokenKind::AndAnd => (BinaryOperator::And, LEVEL_AND),
        TokenKind::EqualEqual => (BinaryOperator::Equal, LEVEL_EQUALITY),
        TokenKind::BangEqual => (BinaryOperator::NotEqual, LEVEL_EQUALITY),
        TokenKind::Less => (BinaryOperator::Less, LEVEL_COMPARISON),
        TokenKind::LessEqual => (BinaryOperator::LessEqual, LEVEL_COMPARISON),
        TokenKind::Greater => (BinaryOperator::Greater, LEVEL_COMPARISON),
        TokenKind::GreaterEqual => (BinaryOperator::GreaterEqual, LEVEL_COMPARISON),
        TokenKind::DotDot => (BinaryOperator::Range, LEVEL_RANGE),
        TokenKind::Plus => (BinaryOperator::Add, LEVEL_ADDITIVE),
        TokenKind::Minus => (BinaryOperator::Subtract, LEVEL_ADDITIVE),
        TokenKind::Star => (BinaryOperator::Multiply, LEVEL_MULTIPLICATIVE),
        TokenKind::Slash => (BinaryOperator::Divide, LEVEL_MULTIPLICATIVE),
        TokenKind::Percent => (BinaryOperator::Remainder, LEVEL_MULTIPLICATIVE),
        _ => return None,
    })
}

/// Equality, comparison and range do not chain: `a < b < c` is a mistake,
/// not `(a < b) < c`. The other levels group to the left, so `a - b - c`
/// is `(a - b) - c`.
fn chains(level: u8) -> bool {
    !matches!(level, LEVEL_EQUALITY | LEVEL_COMPARISON | LEVEL_RANGE)
}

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
    // ----- 1. Files and declarations -----

    /// file = [ "namespace" path ";" ] { item }
    fn file(&mut self) -> File {
        let mut namespace = None;
        let mut items = Vec::new();
        loop {
            self.skip_semicolons();
            match self.peek_kind() {
                TokenKind::EndOfFile => break,
                TokenKind::Keyword(Keyword::Namespace) => {
                    let first = namespace.is_none() && items.is_empty();
                    let line = self.namespace_line(first);
                    if first {
                        namespace = Some(line);
                    }
                }
                // A `}` with no `{` to close. `synchronize` stops in front of
                // a `}`, so the loop has to step over it itself.
                TokenKind::RightBrace => {
                    self.expected(
                        "a declaration or a statement",
                        "this `}` has no `{` to close; remove it",
                    );
                    self.advance();
                    self.recovering = false;
                }
                _ => {
                    let before = self.position;
                    items.push(self.item());
                    self.ensure_progress(before);
                }
            }
        }
        File {
            namespace,
            items,
            span: Span::new(0, self.source.len()),
        }
    }

    /// The `namespace` line. Only the first item of a file may be one
    /// (spec chapter 11); any other is E0051, but is still read so the rest
    /// of the file parses normally.
    fn namespace_line(&mut self, first: bool) -> Path {
        let keyword = self.advance().span;
        let path = self.path("a namespace name");
        if !first {
            let span = keyword.merge(path.span);
            self.error(
                Diagnostic::error(
                    "E0051",
                    "the `namespace` line must come before any other code",
                    span,
                    "this comes after other code",
                )
                .with_help(
                    "a file has one `namespace` line, at the top; move it there or remove it",
                ),
            );
        }
        self.end_of_statement();
        path
    }

    /// item = modifiers ( class | interface | function | const ) | statement
    fn item(&mut self) -> Item {
        let start = self.peek().span;
        let modifiers = self.modifiers();
        let item = match self.peek_kind() {
            TokenKind::Keyword(Keyword::Class) => Item::Class(self.class(modifiers, start)),
            TokenKind::Keyword(Keyword::Interface) => {
                Item::Interface(self.interface(modifiers, start))
            }
            TokenKind::Keyword(Keyword::Function) => {
                self.check_modifiers(
                    &modifiers,
                    Allowed {
                        what: "a top-level function",
                        visibility: true,
                        ..Allowed::NOTHING
                    },
                );
                Item::Function(self.function(
                    &modifiers,
                    start,
                    Body::Required("a function needs a body in `{ }`"),
                ))
            }
            TokenKind::Keyword(Keyword::Const) => {
                let constant = self.constant(&modifiers, start, "a top-level constant");
                let span = constant.span;
                Item::Statement(Statement {
                    kind: StatementKind::Const(constant),
                    span,
                })
            }
            _ => {
                self.check_modifiers(&modifiers, Allowed::NOTHING);
                return Item::Statement(self.statement());
            }
        };
        self.end_of_statement();
        item
    }

    /// Reads the modifier words in front of a declaration, in any order.
    /// A repeated word, or a second visibility, is E0053.
    fn modifiers(&mut self) -> Modifiers {
        let mut modifiers = Modifiers::default();
        loop {
            let token = self.peek();
            let visibility = match token.kind {
                TokenKind::Keyword(Keyword::Private) => Some(VisibilityKind::Private),
                TokenKind::Keyword(Keyword::Protected) => Some(VisibilityKind::Protected),
                TokenKind::Keyword(Keyword::Internal) => Some(VisibilityKind::Internal),
                TokenKind::Keyword(Keyword::Public) => Some(VisibilityKind::Public),
                _ => None,
            };
            if let Some(kind) = visibility {
                self.advance();
                if let Some(first) = modifiers.visibility {
                    let first = first.span.text(self.source).to_string();
                    let second = token.span.text(self.source);
                    self.error(
                        Diagnostic::error(
                            "E0053",
                            format!("`{first}` and `{second}` are both written here"),
                            token.span,
                            "a declaration has only one visibility",
                        )
                        .with_help("keep one of them"),
                    );
                } else {
                    modifiers.visibility = Some(Visibility {
                        kind,
                        span: token.span,
                    });
                }
                continue;
            }
            let slot = match token.kind {
                TokenKind::Keyword(Keyword::Static) => &mut modifiers.is_static,
                TokenKind::Keyword(Keyword::Abstract) => &mut modifiers.is_abstract,
                TokenKind::Keyword(Keyword::Override) => &mut modifiers.is_override,
                TokenKind::Keyword(Keyword::Readonly) => &mut modifiers.is_readonly,
                _ => return modifiers,
            };
            let repeated = slot.is_some();
            *slot = Some(token.span);
            self.advance();
            if repeated {
                let word = token.span.text(self.source);
                self.error(
                    Diagnostic::error(
                        "E0053",
                        format!("`{word}` is written twice"),
                        token.span,
                        "this repeats it",
                    )
                    .with_help(format!("remove the second `{word}`")),
                );
            }
        }
    }

    /// Reports each modifier that does not apply to this declaration (E0053).
    /// The modifier is then ignored, and parsing goes on.
    fn check_modifiers(&mut self, modifiers: &Modifiers, allowed: Allowed) {
        if let Some(visibility) = modifiers.visibility.filter(|_| !allowed.visibility) {
            let reason = match allowed.what {
                "an interface method" => "interface methods are always public",
                "a statement" => "visibility applies to declarations, not to statements",
                _ => "visibility does not apply here",
            };
            self.modifier_error(visibility.span, allowed.what, reason);
        }
        let others = [
            (
                modifiers.is_static,
                allowed.is_static,
                "only fields and methods can be static",
            ),
            (
                modifiers.is_abstract,
                allowed.is_abstract,
                "only classes and methods can be abstract",
            ),
            (
                modifiers.is_override,
                allowed.is_override,
                "only methods can override",
            ),
            (
                modifiers.is_readonly,
                allowed.is_readonly,
                "only fields can be readonly",
            ),
        ];
        for (written, accepted, reason) in others {
            if let Some(span) = written.filter(|_| !accepted) {
                self.modifier_error(span, allowed.what, reason);
            }
        }
    }

    fn modifier_error(&mut self, span: Span, what: &str, reason: &str) {
        let word = span.text(self.source);
        self.error(
            Diagnostic::error(
                "E0053",
                format!("`{word}` does not apply to {what}"),
                span,
                reason,
            )
            .with_help(format!("remove `{word}`")),
        );
    }

    /// class = modifiers "class" name [ type-parameters ] [ ":" type { "," type } ]
    ///         "{" { member } "}"
    fn class(&mut self, modifiers: Modifiers, start: Span) -> Class {
        self.check_modifiers(
            &modifiers,
            Allowed {
                what: "a class",
                visibility: true,
                is_abstract: true,
                ..Allowed::NOTHING
            },
        );
        self.advance();
        let name = self.name("a class name");
        let type_parameters = self.type_parameters();
        let mut bases = Vec::new();
        if self.eat(TokenKind::Colon).is_some() {
            bases.push(self.ty());
            while self.eat(TokenKind::Comma).is_some() {
                bases.push(self.ty());
            }
        }
        let mut members = Vec::new();
        if let Some(open) = self.expect_open_brace("a class body") {
            while !self.at_block_end(open) {
                let before = self.position;
                if let Some(member) = self.member() {
                    members.push(member);
                }
                self.end_of_statement();
                self.ensure_progress(before);
            }
        }
        Class {
            visibility: modifiers.visibility,
            is_abstract: modifiers.is_abstract.is_some(),
            name,
            type_parameters,
            bases,
            members,
            span: self.span_from(start),
        }
    }

    /// member = modifiers ( field | method | constructor | const )
    fn member(&mut self) -> Option<Member> {
        let start = self.peek().span;
        let modifiers = self.modifiers();
        match self.peek_kind() {
            TokenKind::Keyword(Keyword::Function) => {
                self.check_modifiers(
                    &modifiers,
                    Allowed {
                        what: "a method",
                        visibility: true,
                        is_static: true,
                        is_abstract: true,
                        is_override: true,
                        ..Allowed::NOTHING
                    },
                );
                let body = if modifiers.is_abstract.is_some() {
                    Body::Forbidden("an abstract method has no body; derived classes provide it")
                } else {
                    Body::Required(
                        "a method needs a body in `{ }`; mark it `abstract` if derived classes provide it",
                    )
                };
                Some(Member::Method(self.function(&modifiers, start, body)))
            }
            TokenKind::Keyword(Keyword::New) => {
                Some(Member::Constructor(self.constructor(&modifiers, start)))
            }
            TokenKind::Keyword(Keyword::Const) => Some(Member::Const(self.constant(
                &modifiers,
                start,
                "a class constant",
            ))),
            TokenKind::Identifier => Some(Member::Field(self.field(&modifiers, start))),
            _ => {
                self.expected(
                    "a field, a method, a constructor or a constant",
                    "a class holds fields (`count: Int`), methods (`function Area() Float { ... }`), a constructor (`new(...) { ... }`) and constants",
                );
                None
            }
        }
    }

    /// field = name ":" type [ "=" expression ]
    fn field(&mut self, modifiers: &Modifiers, start: Span) -> Field {
        self.check_modifiers(
            modifiers,
            Allowed {
                what: "a field",
                visibility: true,
                is_static: true,
                is_readonly: true,
                ..Allowed::NOTHING
            },
        );
        let name = self.name("a field name");
        let ty = if self.eat(TokenKind::Colon).is_some() {
            self.ty()
        } else {
            self.expected(
                "`:` and the field's type",
                "a field always has a type: `count: Int` or `label: String = \"rect\"`",
            );
            self.error_type()
        };
        let value = self.eat(TokenKind::Equal).map(|_| self.expression());
        Field {
            visibility: modifiers.visibility,
            is_static: modifiers.is_static.is_some(),
            is_readonly: modifiers.is_readonly.is_some(),
            name,
            ty,
            value,
            span: self.span_from(start),
        }
    }

    /// constructor = "new" parameters [ type ] block
    fn constructor(&mut self, modifiers: &Modifiers, start: Span) -> Constructor {
        self.check_modifiers(
            modifiers,
            Allowed {
                what: "a constructor",
                visibility: true,
                ..Allowed::NOTHING
            },
        );
        self.advance();
        let parameters = self.parameters();
        let result = if self.at(TokenKind::LeftBrace) {
            None
        } else {
            Some(self.ty())
        };
        let body = self.block();
        Constructor {
            visibility: modifiers.visibility,
            parameters,
            result,
            body,
            span: self.span_from(start),
        }
    }

    /// const = "const" name "=" expression
    fn constant(&mut self, modifiers: &Modifiers, start: Span, what: &'static str) -> Const {
        self.check_modifiers(
            modifiers,
            Allowed {
                what,
                visibility: true,
                ..Allowed::NOTHING
            },
        );
        self.advance();
        let name = self.name("a constant name");
        let value = if self.eat(TokenKind::Equal).is_some() {
            self.expression()
        } else {
            self.expected(
                "`=` and the constant's value",
                "a constant gets its value where it is declared: `const MAX = 3`",
            );
            self.error_expression()
        };
        Const {
            visibility: modifiers.visibility,
            name,
            value,
            span: self.span_from(start),
        }
    }

    /// interface = modifiers "interface" name [ type-parameters ]
    ///             "{" { signature } "}"
    fn interface(&mut self, modifiers: Modifiers, start: Span) -> Interface {
        self.check_modifiers(
            &modifiers,
            Allowed {
                what: "an interface",
                visibility: true,
                ..Allowed::NOTHING
            },
        );
        self.advance();
        let name = self.name("an interface name");
        let type_parameters = self.type_parameters();
        let mut methods = Vec::new();
        if let Some(open) = self.expect_open_brace("an interface body") {
            while !self.at_block_end(open) {
                let before = self.position;
                let method_start = self.peek().span;
                let method_modifiers = self.modifiers();
                if self.at(TokenKind::Keyword(Keyword::Function)) {
                    self.check_modifiers(
                        &method_modifiers,
                        Allowed {
                            what: "an interface method",
                            ..Allowed::NOTHING
                        },
                    );
                    methods.push(self.function(
                        &method_modifiers,
                        method_start,
                        Body::Forbidden("interface methods have no body; the classes that implement the interface provide it"),
                    ));
                } else {
                    self.expected(
                        "a method signature",
                        "an interface lists method signatures only, such as `function Area() Float`",
                    );
                }
                self.end_of_statement();
                self.ensure_progress(before);
            }
        }
        Interface {
            visibility: modifiers.visibility,
            name,
            type_parameters,
            methods,
            span: self.span_from(start),
        }
    }

    /// function = "function" name [ type-parameters ] parameters [ type ]
    ///            { constraint } [ block ]
    fn function(&mut self, modifiers: &Modifiers, start: Span, body_rule: Body) -> Function {
        self.advance();
        let name = self.name("a function name");
        let type_parameters = self.type_parameters();
        let parameters = self.parameters();

        // The result type starts right after `)`. Anything that can follow a
        // signature means there is none: a body, the end of the line, or
        // `where`. A `:` is a common habit from other languages.
        let result = match self.peek_kind() {
            TokenKind::LeftBrace
            | TokenKind::Semicolon { .. }
            | TokenKind::RightBrace
            | TokenKind::EndOfFile => None,
            _ if self.at_word("where") => None,
            TokenKind::Colon => {
                self.expected(
                    "the return type",
                    "the return type comes right after `)`, with no colon: `function Area() Float`",
                );
                self.advance();
                Some(self.ty())
            }
            _ => Some(self.ty()),
        };

        let mut constraints = Vec::new();
        while self.at_word("where") {
            constraints.push(self.constraint());
        }

        let body = match body_rule {
            Body::Required(help) => {
                if self.at(TokenKind::LeftBrace) {
                    Some(self.block())
                } else {
                    self.expected("`{`", help);
                    None
                }
            }
            Body::Forbidden(help) => {
                if self.at(TokenKind::LeftBrace) {
                    self.expected("end of line", help);
                    // Read the body anyway, so the parser does not mistake
                    // its statements for members.
                    self.block();
                }
                None
            }
        };

        Function {
            visibility: modifiers.visibility,
            is_static: modifiers.is_static.is_some(),
            is_abstract: modifiers.is_abstract.is_some(),
            is_override: modifiers.is_override.is_some(),
            name,
            type_parameters,
            parameters,
            result,
            constraints,
            body,
            span: self.span_from(start),
        }
    }

    /// constraint = "where" name ":" type { "," type }
    fn constraint(&mut self) -> Constraint {
        let start = self.advance().span;
        let parameter = self.name("a type parameter");
        let mut interfaces = Vec::new();
        if self.eat(TokenKind::Colon).is_some() {
            interfaces.push(self.ty());
            while self.eat(TokenKind::Comma).is_some() {
                interfaces.push(self.ty());
            }
        } else {
            self.expected(
                "`:`",
                "a constraint names the interfaces a type parameter needs: `where T : Comparable<T>`",
            );
        }
        Constraint {
            parameter,
            interfaces,
            span: self.span_from(start),
        }
    }

    /// type-parameters = "<" name { "," name } ">"
    fn type_parameters(&mut self) -> Vec<Span> {
        if !self.at(TokenKind::Less) {
            return Vec::new();
        }
        let open = self.advance();
        let names = self.comma_list(open, TokenKind::Greater, "a type parameter", |parser| {
            parser.name("a type parameter")
        });
        if names.is_empty() {
            self.empty_list_error(open, "a type parameter");
        }
        names
    }

    /// parameters = "(" [ name ":" type { "," name ":" type } ] ")"
    fn parameters(&mut self) -> Vec<Parameter> {
        let Some(open) = self.expect(
            TokenKind::LeftParen,
            "`(`",
            "the parameters go in parentheses, even when there are none: `()`",
        ) else {
            return Vec::new();
        };
        self.comma_list(open, TokenKind::RightParen, "a parameter", |parser| {
            let start = parser.peek().span;
            let name = parser.name("a parameter name");
            let ty = if parser.eat(TokenKind::Colon).is_some() {
                parser.ty()
            } else {
                parser.expected(
                    "`:` and the parameter's type",
                    "function parameters always have a type: `x: Int`",
                );
                parser.error_type()
            };
            Parameter {
                name,
                ty: Some(ty),
                span: parser.span_from(start),
            }
        })
    }

    // ----- 2. Statements -----

    /// A statement, then the `;` (or the `}`) that ends it.
    fn statement(&mut self) -> Statement {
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
                    while self.eat(TokenKind::Comma).is_some() {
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
        while self.eat(TokenKind::Comma).is_some() {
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
                "several names take their values from one result: `var q, err = Divide(10, 2)`",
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

    /// for = "for" name "in" expression block
    fn for_statement(&mut self) -> StatementKind {
        self.advance();
        let variable = self.name("a loop variable");
        if self.eat(TokenKind::Keyword(Keyword::In)).is_none() {
            self.expected("`in`", "a loop reads `for item in list { ... }`");
        }
        let iterable = self.expression();
        let body = self.block();
        StatementKind::For {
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

    /// import = "import" name { "." name } [ "as" name | "." "{" names "}" ]
    fn import(&mut self) -> Import {
        let start = self.advance().span;
        let path_start = self.peek().span;
        let mut segments = vec![self.name("a namespace name")];
        let mut selective = None;
        while self.eat(TokenKind::Dot).is_some() {
            if self.at(TokenKind::LeftBrace) {
                let open = self.advance();
                let names = self.comma_list(open, TokenKind::RightBrace, "a name", |parser| {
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
        let assignable = matches!(
            target.kind,
            ExpressionKind::Name | ExpressionKind::Member { .. } | ExpressionKind::Error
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
                    "assign to a variable, a field or `_`, such as `total = 0` or `this.x = x`",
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
    fn block(&mut self) -> Block {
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

    // ----- 3. Expressions -----
    //
    // Pratt parsing in three layers, from the loosest to the tightest:
    //
    //   binary   a + b * c        operators between two operands, by level
    //   unary    -a  !a  typeof a operators in front of one operand
    //   postfix  a.b  a(b)  a[b]  what follows an operand
    //   primary  a  42  "s"  (a)  the operands themselves
    //
    // docs/03-parser.md walks through `a + b * c - d` step by step.

    fn expression(&mut self) -> Expression {
        self.binary(LEVEL_OR)
    }

    /// Reads operands joined by binary operators whose level is at least
    /// `minimum`. This one loop handles every level:
    ///
    /// - the operand on the right is read with `binary(level + 1)`, so it
    ///   only takes operators that bind tighter. That gives precedence:
    ///   in `a + b * c` the right operand of `+` swallows `b * c`.
    /// - the loop then joins what it has so far on the left with the next
    ///   operator of the same level. That gives left associativity:
    ///   `a - b - c` is `(a - b) - c`.
    fn binary(&mut self, minimum: u8) -> Expression {
        let mut left = self.unary();
        let mut previous_level = None;
        while let Some((operator, level)) = binary_operator(self.peek_kind()) {
            if level < minimum {
                break;
            }
            let operator_token = self.advance();
            if previous_level == Some(level) && !chains(level) {
                self.chained_operator(operator_token, &left);
            }
            let right = self.binary(level + 1);
            let span = left.span.merge(right.span);
            left = Expression {
                kind: ExpressionKind::Binary {
                    operator,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            };
            previous_level = Some(level);
        }
        left
    }

    /// `a < b < c`: reported, then read as `(a < b) < c` so parsing goes on.
    fn chained_operator(&mut self, operator: Token, left: &Expression) {
        let operator_text = operator.span.text(self.source);
        let left_text = left.span.text(self.source);
        let (label, help) = if operator_text == ".." {
            (
                "ranges do not chain",
                "add parentheses to say which range comes first",
            )
        } else {
            (
                "comparisons do not chain",
                "join two comparisons with `&&`, such as `low < x && x < high`, or add parentheses",
            )
        };
        self.error(
            Diagnostic::error(
                "E0050",
                format!("unexpected `{operator_text}` after `{left_text}`"),
                operator.span,
                label,
            )
            .with_help(help),
        );
    }

    /// unary = ( "-" | "!" | "typeof" ) unary | postfix
    fn unary(&mut self) -> Expression {
        let token = self.peek();
        let operator = match token.kind {
            TokenKind::Minus => UnaryOperator::Negate,
            TokenKind::Bang => UnaryOperator::Not,
            TokenKind::Keyword(Keyword::Typeof) => UnaryOperator::Typeof,
            _ => {
                let operand = self.primary();
                return self.postfix(operand);
            }
        };
        self.advance();

        if operator == UnaryOperator::Negate && self.at(TokenKind::Integer) {
            if let Some(smallest) = self.smallest_int(token.span) {
                return smallest;
            }
        }

        // `typeof(p).Name` reads the member of the type, not the type of
        // `p.Name`: right after `typeof`, parentheses belong to `typeof`
        // itself (spec chapter 8), and postfix operators apply to the result.
        if operator == UnaryOperator::Typeof && self.at(TokenKind::LeftParen) {
            let mut operand = self.parenthesized();
            if let ExpressionKind::Parenthesized(inner) = operand.kind {
                operand = *inner;
            }
            let typeof_expression = Expression {
                span: self.span_from(token.span),
                kind: ExpressionKind::Unary {
                    operator,
                    operand: Box::new(operand),
                },
            };
            return self.postfix(typeof_expression);
        }

        let operand = self.unary();
        Expression {
            span: token.span.merge(operand.span),
            kind: ExpressionKind::Unary {
                operator,
                operand: Box::new(operand),
            },
        }
    }

    /// `-9223372036854775808`, the smallest Int, whose digits alone do not
    /// fit (spec chapter 2). Called right after a `-`, with the integer as
    /// the next token. It folds the two into one literal when the literal is
    /// exactly 2^63 in decimal and nothing postfix follows it, since
    /// `-9223372036854775808.Abs()` means `-(9223372036854775808.Abs())`.
    /// Any other integer returns `None` and is read normally.
    fn smallest_int(&mut self, minus: Span) -> Option<Expression> {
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
            kind: ExpressionKind::Integer(i64::MIN),
            span: minus.merge(literal.span),
        })
    }

    /// postfix = primary { "." name | arguments | "[" expression "]"
    ///                   | type-arguments arguments }
    fn postfix(&mut self, mut expression: Expression) -> Expression {
        loop {
            let start = expression.span;
            let kind = match self.peek_kind() {
                TokenKind::Dot => {
                    self.advance();
                    let name = self.name("a member name after `.`");
                    ExpressionKind::Member {
                        object: Box::new(expression),
                        name,
                    }
                }
                TokenKind::LeftParen => ExpressionKind::Call {
                    callee: Box::new(expression),
                    type_arguments: Vec::new(),
                    arguments: self.arguments(),
                },
                TokenKind::LeftBracket => {
                    let open = self.advance();
                    let index = self.expression();
                    self.expect_close(open, TokenKind::RightBracket);
                    ExpressionKind::Index {
                        object: Box::new(expression),
                        index: Box::new(index),
                    }
                }
                TokenKind::Less
                    if matches!(
                        expression.kind,
                        ExpressionKind::Name | ExpressionKind::Member { .. }
                    ) =>
                {
                    let Some(type_arguments) = self.type_arguments_of_call() else {
                        return expression;
                    };
                    ExpressionKind::Call {
                        callee: Box::new(expression),
                        type_arguments,
                        arguments: self.arguments(),
                    }
                }
                _ => return expression,
            };
            expression = Expression {
                kind,
                span: self.span_from(start),
            };
        }
    }

    /// Is this `<` the start of type arguments, as in `Swap<String>(pair)`,
    /// or a less-than, as in `count < limit`?
    ///
    /// The rule: after a name or a member, `<` starts type arguments when
    /// the tokens after it read as types up to a matching `>`, *and* a `(`
    /// comes right after that `>`. Otherwise it is less-than. So the parser
    /// tries to read type arguments, and if that fails, it rewinds to the
    /// `<` as if nothing happened (its diagnostics are dropped too). This
    /// is the same rule C# uses. docs/03-parser.md has examples.
    fn type_arguments_of_call(&mut self) -> Option<Vec<Type>> {
        let saved_position = self.position;
        let saved_diagnostics = self.diagnostics.len();
        let saved_recovering = self.recovering;
        // Errors must be visible while trying, to know whether it worked.
        self.recovering = false;

        let open = self.advance();
        let types = self.comma_list(open, TokenKind::Greater, "a type", Parser::ty);
        let worked = !types.is_empty()
            && self.diagnostics.len() == saved_diagnostics
            && self.at(TokenKind::LeftParen);

        self.recovering = saved_recovering;
        if worked {
            return Some(types);
        }
        self.position = saved_position;
        self.diagnostics.truncate(saved_diagnostics);
        None
    }

    /// arguments = "(" [ expression { "," expression } ] ")"
    fn arguments(&mut self) -> Vec<Expression> {
        let open = self.advance();
        self.comma_list(
            open,
            TokenKind::RightParen,
            "an expression",
            Parser::expression,
        )
    }

    /// The operands: literals, names, `this`, `base`, parentheses, lists,
    /// lambdas and `new`.
    fn primary(&mut self) -> Expression {
        let token = self.peek();
        let kind = match token.kind {
            TokenKind::Integer => {
                self.advance();
                ExpressionKind::Integer(self.integer_value(token))
            }
            TokenKind::Float => {
                self.advance();
                let digits: String = token
                    .span
                    .text(self.source)
                    .chars()
                    .filter(|character| *character != '_')
                    .collect();
                // A malformed float was reported by the lexer (E0007).
                ExpressionKind::Float(digits.parse().unwrap_or(0.0))
            }
            TokenKind::StringStart => return self.string(),
            TokenKind::Keyword(Keyword::True) => self.literal(ExpressionKind::Bool(true)),
            TokenKind::Keyword(Keyword::False) => self.literal(ExpressionKind::Bool(false)),
            TokenKind::Keyword(Keyword::Null) => self.literal(ExpressionKind::Null),
            TokenKind::Keyword(Keyword::This) => self.literal(ExpressionKind::This),
            TokenKind::Keyword(Keyword::Base) => {
                self.advance();
                if !matches!(self.peek_kind(), TokenKind::LeftParen | TokenKind::Dot) {
                    self.expected(
                        "`(` or `.` after `base`",
                        "`base(...)` calls the base constructor, `base.Method()` calls the base method",
                    );
                }
                ExpressionKind::Base
            }
            TokenKind::Identifier if self.peek_at(1).kind == TokenKind::Arrow => {
                return self.lambda();
            }
            TokenKind::Identifier => self.literal(ExpressionKind::Name),
            TokenKind::LeftParen if self.starts_lambda() => return self.lambda(),
            TokenKind::LeftParen => return self.parenthesized(),
            TokenKind::LeftBracket => {
                let open = self.advance();
                ExpressionKind::List(self.comma_list(
                    open,
                    TokenKind::RightBracket,
                    "an expression",
                    Parser::expression,
                ))
            }
            TokenKind::Keyword(Keyword::New) => return self.new_expression(),
            _ => {
                let help = self.expression_help();
                self.expected("an expression", help);
                return self.error_expression();
            }
        };
        Expression {
            kind,
            span: token.span,
        }
    }

    /// Steps over a one-token expression and returns its kind.
    fn literal(&mut self, kind: ExpressionKind) -> ExpressionKind {
        self.advance();
        kind
    }

    /// The help line for "expected an expression", tuned to what was found.
    fn expression_help(&self) -> String {
        match self.peek_kind() {
            TokenKind::Keyword(Keyword::Function | Keyword::Class | Keyword::Interface) => {
                "declare functions, classes and interfaces at the top level; inside a block, use a lambda: `var double = (x: Int) => x * 2`".to_string()
            }
            TokenKind::Keyword(keyword) => {
                format!("`{}` is a keyword and cannot start an expression", keyword.as_str())
            }
            _ => "write a value here: a name, a number, a string or a call".to_string(),
        }
    }

    /// The value of an integer literal, with E0008 when it does not fit.
    ///
    /// `from_str_radix` does the work once the prefix and the `_` are gone.
    /// A literal that is malformed (`0x`, `0b102`) was already reported by
    /// the lexer as E0007, so only overflow is reported here.
    fn integer_value(&mut self, token: Token) -> i64 {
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
        let fits = match u64::from_str_radix(&digits, radix) {
            Ok(value) => i64::try_from(value).ok(),
            Err(error) if *error.kind() == std::num::IntErrorKind::PosOverflow => None,
            Err(_) => return 0,
        };
        if let Some(value) = fits {
            return value;
        }
        let largest = match radix {
            16 => "0x7FFF_FFFF_FFFF_FFFF (9223372036854775807)",
            _ => "9223372036854775807",
        };
        self.error(
            Diagnostic::error(
                "E0008",
                format!("`{text}` is too large for an Int"),
                token.span,
                format!("the largest Int is {largest}"),
            )
            .with_help("use a smaller number; an Int is 64-bit and signed"),
        );
        0
    }

    /// string = StringStart { StringText | InterpolationStart expression
    ///          InterpolationEnd } StringEnd
    ///
    /// The lexer already cut the string into these tokens, so the parser
    /// only collects them. The code inside `{...}` is an ordinary
    /// expression, parsed by the ordinary functions.
    fn string(&mut self) -> Expression {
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

    /// Does the `(` here start a lambda? Only the token after the matching
    /// `)` can tell: `(a, b) => a + b` is a lambda, `(a, b)` is a tuple. So
    /// this looks ahead without moving, counting parentheses.
    fn starts_lambda(&self) -> bool {
        let mut depth = 0usize;
        for (offset, token) in self.tokens[self.position..].iter().enumerate() {
            match token.kind {
                TokenKind::LeftParen => depth += 1,
                TokenKind::RightParen => {
                    depth -= 1;
                    if depth == 0 {
                        return self.peek_at(offset + 1).kind == TokenKind::Arrow;
                    }
                }
                TokenKind::EndOfFile => return false,
                _ => {}
            }
        }
        false
    }

    /// lambda = ( name | "(" [ parameter { "," parameter } ] ")" ) "=>"
    ///          ( block | expression )
    fn lambda(&mut self) -> Expression {
        let start = self.peek().span;
        let parameters = if self.at(TokenKind::Identifier) {
            let name = self.advance().span;
            vec![Parameter {
                name,
                ty: None,
                span: name,
            }]
        } else {
            let open = self.advance();
            self.comma_list(open, TokenKind::RightParen, "a parameter", |parser| {
                let start = parser.peek().span;
                let name = parser.name("a parameter name");
                let ty = parser.eat(TokenKind::Colon).map(|_| parser.ty());
                Parameter {
                    name,
                    ty,
                    span: parser.span_from(start),
                }
            })
        };
        // `starts_lambda` saw the arrow, so this cannot fail.
        self.advance();
        let body = if self.at(TokenKind::LeftBrace) {
            LambdaBody::Block(self.block())
        } else {
            LambdaBody::Expression(Box::new(self.expression()))
        };
        Expression {
            kind: ExpressionKind::Lambda { parameters, body },
            span: self.span_from(start),
        }
    }

    /// `(a + b)` or the tuple `(a, b)`.
    fn parenthesized(&mut self) -> Expression {
        let open = self.advance();
        let elements = self.comma_list(
            open,
            TokenKind::RightParen,
            "an expression",
            Parser::expression,
        );
        let span = self.span_from(open.span);
        let kind = match elements.len() {
            0 => {
                self.empty_list_error(open, "an expression");
                ExpressionKind::Error
            }
            1 => ExpressionKind::Parenthesized(Box::new(
                elements.into_iter().next().expect("one element"),
            )),
            _ => ExpressionKind::Tuple(elements),
        };
        Expression { kind, span }
    }

    /// new = "new" type arguments | "new" "{" fields "}" | "new" "dynamic" "{" fields "}"
    fn new_expression(&mut self) -> Expression {
        let start = self.advance().span;
        let kind = if self.at(TokenKind::LeftBrace) {
            ExpressionKind::AnonymousObject(self.object_fields())
        } else if self.at_word("dynamic") && self.peek_at(1).kind == TokenKind::LeftBrace {
            self.advance();
            ExpressionKind::DynamicObject(self.object_fields())
        } else {
            let ty = self.named_type();
            let arguments = if self.at(TokenKind::LeftParen) {
                self.arguments()
            } else {
                self.expected(
                    "`(`",
                    "creating an object calls its constructor, even with no arguments: `new Point()`",
                );
                Vec::new()
            };
            ExpressionKind::New { ty, arguments }
        };
        Expression {
            kind,
            span: self.span_from(start),
        }
    }

    /// fields = "{" [ name "=" expression { "," name "=" expression } ] "}"
    fn object_fields(&mut self) -> Vec<ObjectField> {
        let open = self.advance();
        self.comma_list(open, TokenKind::RightBrace, "a field", |parser| {
            let start = parser.peek().span;
            let name = parser.name("a field name");
            let value = if parser.eat(TokenKind::Equal).is_some() {
                parser.expression()
            } else {
                parser.expected(
                    "`=` and a value",
                    "each field of a new object gets a value: `new { name = \"Ana\" }`",
                );
                parser.error_expression()
            };
            ObjectField {
                name,
                value,
                span: parser.span_from(start),
            }
        })
    }

    // ----- 4. Types -----

    /// type = ( named-type | parenthesized-type ) [ "?" ]
    fn ty(&mut self) -> Type {
        let start = self.peek().span;
        let base = match self.peek_kind() {
            TokenKind::Identifier => self.named_type(),
            TokenKind::LeftParen => self.parenthesized_type(),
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
    fn named_type(&mut self) -> Type {
        let path = self.path("a type name");
        let mut arguments = Vec::new();
        if self.at(TokenKind::Less) {
            let open = self.advance();
            arguments = self.comma_list(open, TokenKind::Greater, "a type", Parser::ty);
            if arguments.is_empty() {
                self.empty_list_error(open, "a type");
            }
        }
        Type {
            span: self.span_from(path.span),
            kind: TypeKind::Named { path, arguments },
        }
    }

    /// parenthesized-type = "(" [ type { "," type } ] ")" [ "=>" type ]
    ///
    /// With `=>` it is a function type, `(Int) => Int`; without, a tuple,
    /// which needs at least two types: `(Int, Error)`.
    fn parenthesized_type(&mut self) -> Type {
        let open = self.advance();
        let elements = self.comma_list(open, TokenKind::RightParen, "a type", Parser::ty);
        let kind = if self.eat(TokenKind::Arrow).is_some() {
            TypeKind::Function {
                parameters: elements,
                result: Box::new(self.ty()),
            }
        } else if elements.len() >= 2 {
            TypeKind::Tuple(elements)
        } else {
            let help = if elements.is_empty() {
                "`()` alone is not a type; a function with no parameters is written `() => Int`"
            } else {
                "a tuple has at least two types, such as `(Int, Error)`; a function type is written `(Int) => Int`"
            };
            self.expected("`=>`", help);
            TypeKind::Error
        };
        Type {
            kind,
            span: self.span_from(open.span),
        }
    }

    /// path = name { "." name }
    fn path(&mut self, what: &str) -> Path {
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

    // ----- 5. Helpers -----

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

    /// `element { "," element }` up to `close`, which it also reads. An
    /// empty list is fine here; callers that need an element check.
    fn comma_list<T>(
        &mut self,
        open: Token,
        close: TokenKind,
        what: &str,
        mut element: impl FnMut(&mut Parser<'source>) -> T,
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
        if !self.at(close) {
            loop {
                elements.push(element(self));
                if self.eat(TokenKind::Comma).is_none() {
                    break;
                }
                skip_semicolons(self);
                if self.at(close) {
                    let close_text = closing_text(close);
                    self.expected(
                        what,
                        format!("remove the `,` before `{close_text}`: a list does not end with a comma"),
                    );
                    break;
                }
            }
        }
        skip_semicolons(self);
        if !elements.is_empty() && !self.at(close) {
            // After an element, the next token can only be `,` or the
            // closing bracket: say both, so `F(a b)` reads clearly.
            let close_text = closing_text(close);
            let line = open.span.start_position(self.source).line;
            let open_text = open.span.text(self.source);
            self.expected(
                &format!("`,` or `{close_text}`"),
                format!("separate the items with `,`, and close the `{open_text}` on line {line} with `{close_text}`"),
            );
            return elements;
        }
        self.expect_close(open, close);
        elements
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
    /// a modifier that does not apply: report it and carry on.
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

/// Turns the escapes of a piece of string text into the characters they
/// stand for: `\n` becomes a newline, `\{` a brace. An unknown escape was
/// reported by the lexer (E0003) and is kept as written.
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
            Some(other @ ('"' | '\\' | '{' | '}')) => decoded.push(other),
            Some(other) => {
                decoded.push('\\');
                decoded.push(other);
            }
            None => decoded.push('\\'),
        }
    }
    decoded
}

#[cfg(test)]
mod tests;
