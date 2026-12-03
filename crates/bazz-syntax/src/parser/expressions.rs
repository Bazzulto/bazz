//! Expressions: operators, calls, lambdas, lists and `new`.
//!
//! Entry point: `expression`. Operators are read by *Pratt parsing*: one
//! loop, `binary`, handles every precedence level, instead of one function
//! per level; docs/03-parser.md explains it step by step. Numbers,
//! characters and strings are in `literals.rs`, and `switch` in
//! `switch.rs`. The rules come from spec chapter 5.

use super::Parser;
use crate::ast::*;
use crate::diagnostic::Diagnostic;
use crate::token::{Keyword, Token, TokenKind};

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

impl<'source> Parser<'source> {
    //
    // Pratt parsing in three layers, from the loosest to the tightest:
    //
    //   binary   a + b * c        operators between two operands, by level
    //   unary    -a  !a  typeof a operators in front of one operand
    //   postfix  a.b  a(b)  a[b]  what follows an operand
    //   primary  a  42  "s"  (a)  the operands themselves
    //
    // docs/03-parser.md walks through `a + b * c - d` step by step.

    /// expression = "try" expression | binary
    ///
    /// `try` turns an exception into a value (spec chapter 9). It is
    /// looser than every operator and reaches as far right as the
    /// expression goes, so `try a / b` is `try (a / b)`. That is also why it
    /// only starts a whole expression: `1 + try f()` would hide which part
    /// is caught, so there it must be written `1 + (try f())`.
    pub(super) fn expression(&mut self) -> Expression {
        if let Some(keyword) = self.eat(TokenKind::Keyword(Keyword::Try)) {
            let inner = self.expression();
            return Expression {
                span: keyword.span.merge(inner.span),
                kind: ExpressionKind::Try(Box::new(inner)),
            };
        }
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
        left = self.switches(left);
        let mut previous_level = None;
        // One report per chain is enough: `a < b < c < d` is one mistake.
        let mut chain_reported = false;
        loop {
            // `is` is a contextual keyword (spec chapter 2) on the level of
            // the comparisons: `shape is Circle c && c.Radius > 1` tests
            // first, then joins with `&&`.
            if self.at_word("is") && LEVEL_COMPARISON >= minimum {
                left = self.is_test(left);
                previous_level = Some(LEVEL_COMPARISON);
                continue;
            }
            let Some((operator, level)) = binary_operator(self.peek_kind()) else {
                break;
            };
            if level < minimum {
                break;
            }
            let operator_token = self.advance();
            let right = self.binary(level + 1);
            if previous_level == Some(level) && !chains(level) && !chain_reported {
                self.chained_operator(operator_token, &left, &right);
                chain_reported = true;
            }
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

    /// `value is pattern`: the pattern of a `switch` arm, without `_`,
    /// which would always match, and without a guard.
    fn is_test(&mut self, value: Expression) -> Expression {
        self.advance();
        let pattern = self.pattern();
        if let Pattern::Discard(span) = pattern {
            self.syntax_error(
                Diagnostic::error(
                    "E0050",
                    "expected a type or a constant after `is`, found `_`",
                    span,
                    "`_` matches everything, so this test is always true",
                )
                .with_help(
                    "test a type, such as `shape is Circle c`, or a constant, such as `count is 0`",
                ),
            );
        }
        Expression {
            span: self.span_from(value.span),
            kind: ExpressionKind::Is {
                value: Box::new(value),
                pattern: Box::new(pattern),
            },
        }
    }

    /// `a < b < c`: reported, then read as `(a < b) < c` so parsing goes on.
    ///
    /// In mathematics `a < b < c` means `a < b && b < c`, and that is what
    /// the help line suggests, built from the code as written. `left` is
    /// `a < b`, already joined, and `right` is `c`.
    fn chained_operator(&mut self, operator: Token, left: &Expression, right: &Expression) {
        let operator_text = operator.span.text(self.source);
        let left_text = left.span.text(self.source);
        let (label, help) = match &left.kind {
            _ if operator_text == ".." => (
                "ranges do not chain",
                "add parentheses to say which range comes first".to_string(),
            ),
            ExpressionKind::Binary { right: middle, .. } => {
                let middle = middle.span.text(self.source);
                let right = right.span.text(self.source);
                (
                    "comparisons do not chain",
                    format!("compare twice and join with `&&`: `{left_text} && {middle} {operator_text} {right}`"),
                )
            }
            _ => (
                "comparisons do not chain",
                "compare twice and join with `&&`, or add parentheses".to_string(),
            ),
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
    pub(super) fn unary(&mut self) -> Expression {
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
            let mut operand = match self.written_type_in_parentheses() {
                Some(operand) => operand,
                None => self.parenthesized(),
            };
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

    /// `typeof(List<Int>)`: a type in parentheses that could not be an
    /// expression, because it has type arguments, a `?` or a `=>` (spec
    /// chapter 8). A plain name such as `typeof(Object)` stays an
    /// expression: whether it names a type or a value is the checker's
    /// question. This only looks ahead, and rewinds when it finds no such
    /// type, as `type_arguments_of_call` does.
    fn written_type_in_parentheses(&mut self) -> Option<Expression> {
        let saved = (self.position, self.diagnostics.len(), self.recovering);
        self.recovering = false;
        let open = self.advance();
        let ty = self.ty();
        let found =
            self.diagnostics.len() == saved.1 && self.at(TokenKind::RightParen) && needs_type(&ty);
        if found {
            self.advance();
            self.recovering = saved.2;
            return Some(Expression {
                span: self.span_from(open.span),
                kind: ExpressionKind::Parenthesized(Box::new(Expression {
                    span: ty.span,
                    kind: ExpressionKind::TypeName(ty),
                })),
            });
        }
        (self.position, self.recovering) = (saved.0, saved.2);
        self.diagnostics.truncate(saved.1);
        None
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
        let types = self.comma_list(open, TokenKind::Greater, Parser::ty);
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
        self.comma_list(open, TokenKind::RightParen, Parser::expression)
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
            TokenKind::Char => {
                self.advance();
                ExpressionKind::Char(self.character_value(token))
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
            TokenKind::Identifier if self.peek_at(1).kind == TokenKind::Arrow && !self.in_guard => {
                return self.lambda();
            }
            TokenKind::Identifier => self.literal(ExpressionKind::Name),
            TokenKind::LeftParen if !self.in_guard && self.starts_lambda() => return self.lambda(),
            TokenKind::LeftParen => return self.parenthesized(),
            TokenKind::LeftBracket => {
                let open = self.advance();
                let items = self.comma_list(open, TokenKind::RightBracket, Parser::expression);
                // The span covers the whole list, `[` to `]`, so a
                // diagnostic about the list underlines all of it.
                return Expression {
                    kind: ExpressionKind::List(items),
                    span: self.span_from(token.span),
                };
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
            TokenKind::Keyword(Keyword::Try) => {
                "`try` starts a whole expression; inside an operation, put it in parentheses: `(try f())`".to_string()
            }
            TokenKind::Keyword(keyword) => {
                format!("`{}` is a keyword and cannot start an expression", keyword.as_str())
            }
            _ => "write a value here: a name, a number, a string or a call".to_string(),
        }
    }

    /// Does the `(` here start a lambda? Only what follows the matching
    /// `)` can tell: `(a, b) => a + b` is a lambda, `(a, b)` is a tuple.
    ///
    /// A return type may stand between the `)` and the `=>`, as in
    /// `(a: Int) Int => a * 2`. So when a type could start after the `)`,
    /// this reads one, the way `lambda_result` will, and checks that `=>`
    /// comes next. No other expression has a `=>` after a `)`, so this
    /// cannot steal a parenthesized expression or a call: `(f)(x)` reads
    /// `(x)` as a type, finds no `=>`, and stays a call. Whatever it finds,
    /// it puts the parser back where it was, with no diagnostics: it only
    /// looks.
    fn starts_lambda(&mut self) -> bool {
        let mut depth = 0usize;
        let mut close = None;
        for (offset, token) in self.tokens[self.position..].iter().enumerate() {
            match token.kind {
                TokenKind::LeftParen => depth += 1,
                TokenKind::RightParen => {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(offset);
                        break;
                    }
                }
                TokenKind::EndOfFile => break,
                _ => {}
            }
        }
        let Some(close) = close else {
            return false;
        };
        match self.peek_at(close + 1).kind {
            TokenKind::Arrow => true,
            TokenKind::Keyword(Keyword::Throws) => self.peek_at(close + 2).kind == TokenKind::Arrow,
            TokenKind::Identifier | TokenKind::LeftParen => {
                let saved_position = self.position;
                let saved_diagnostics = self.diagnostics.len();
                let saved_recovering = self.recovering;
                // Errors must be visible while looking, to know whether a
                // type was there.
                self.recovering = false;
                self.position += close + 1;
                self.lambda_result();
                self.eat(TokenKind::Keyword(Keyword::Throws));
                let found =
                    self.diagnostics.len() == saved_diagnostics && self.at(TokenKind::Arrow);
                self.position = saved_position;
                self.diagnostics.truncate(saved_diagnostics);
                self.recovering = saved_recovering;
                found
            }
            _ => false,
        }
    }

    /// lambda = ( name | "(" [ parameter { "," parameter } ] ")"
    ///          [ type ] [ "throws" ] ) "=>" ( block | expression )
    ///
    /// The return type, when written, comes after the parameters, as in a
    /// function: `(a: Int) Int => a * 2`, and so does `throws`. Both need
    /// the parentheses, even for one parameter, so `n => ...` stays the
    /// short form.
    fn lambda(&mut self) -> Expression {
        let start = self.peek().span;
        let mut result = None;
        let mut throws = None;
        let parameters = if self.at(TokenKind::Identifier) {
            let name = self.advance().span;
            vec![Parameter {
                params: None,
                name,
                ty: None,
                span: name,
            }]
        } else {
            let open = self.advance();
            let parameters = self.comma_list(open, TokenKind::RightParen, |parser| {
                let start = parser.peek().span;
                let name = parser.name("a parameter name");
                let ty = parser.eat(TokenKind::Colon).map(|_| parser.ty());
                Parameter {
                    params: None,
                    name,
                    ty,
                    span: parser.span_from(start),
                }
            });
            if !self.at(TokenKind::Arrow) && !self.at(TokenKind::Keyword(Keyword::Throws)) {
                result = Some(self.lambda_result());
            }
            throws = self
                .eat(TokenKind::Keyword(Keyword::Throws))
                .map(|token| token.span);
            parameters
        };
        // `starts_lambda` saw the arrow, so this cannot fail.
        self.advance();
        let body = if self.at(TokenKind::LeftBrace) {
            LambdaBody::Block(self.block())
        } else {
            LambdaBody::Expression(Box::new(self.expression()))
        };
        Expression {
            kind: ExpressionKind::Lambda {
                parameters,
                result,
                throws,
                body,
            },
            span: self.span_from(start),
        }
    }

    /// `(a + b)` or the tuple `(a, b)`.
    pub(super) fn parenthesized(&mut self) -> Expression {
        let open = self.advance();
        let elements = self.comma_list(open, TokenKind::RightParen, Parser::expression);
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

    /// new = "new" type ( arguments | fields ) | "new" "{" fields "}"
    ///     | "new" "dynamic" "{" fields "}"
    ///
    /// `new Point { x = 1, y = 2 }` is an object initializer: the same
    /// fields as an anonymous object, after a type.
    fn new_expression(&mut self) -> Expression {
        let start = self.advance().span;
        let kind = if self.at(TokenKind::LeftBrace) {
            ExpressionKind::AnonymousObject(self.object_fields())
        } else if self.at_word("dynamic") && self.peek_at(1).kind == TokenKind::LeftBrace {
            self.advance();
            ExpressionKind::DynamicObject(self.object_fields())
        } else {
            let ty = self.named_type();
            if self.at(TokenKind::LeftBrace) {
                let fields = self.object_fields();
                ExpressionKind::Initializer { ty, fields }
            } else {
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
            }
        };
        Expression {
            kind,
            span: self.span_from(start),
        }
    }

    /// fields = "{" [ field { "," field } ] "}"
    /// field = name "=" expression
    ///
    /// Only a comma separates two fields. The lexer puts a `;` at the end
    /// of each line, and `comma_list` skips it, so a field per line still
    /// needs its comma: a newline alone is reported.
    fn object_fields(&mut self) -> Vec<ObjectField> {
        let open = self.advance();
        self.comma_list(open, TokenKind::RightBrace, |parser| {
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
}

/// Does a type have a part no expression has: type arguments, a `?` or a
/// `=>`? `List<Int>` does; `Object` and `(a, b)` could be expressions.
fn needs_type(ty: &Type) -> bool {
    match &ty.kind {
        TypeKind::Named { arguments, .. } => !arguments.is_empty(),
        TypeKind::Nullable(_) | TypeKind::Function { .. } => true,
        TypeKind::Tuple(elements) => elements.iter().any(needs_type),
        TypeKind::Error => false,
    }
}
