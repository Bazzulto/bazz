//! The type of every expression: literals, names, operators, lists,
//! tuples, anonymous objects, lambdas, `typeof` and indexing.
//!
//! Entry point: `Checker::expression`, which takes an optional expected
//! type, returns the type, and writes it to `Program::expression_types`.
//! Calls are in `calls.rs`, members in `members.rs`, and lists, anonymous
//! objects and lambdas in `inference.rs`.
//!
//! The expected type is a hint, not a rule: `expression` uses it where a
//! value has nothing else to go on (`[]`, `null`, the parameters of a
//! lambda) and leaves the check that the value fits to its caller, which
//! knows what to say when it does not (`report.rs`).

use bazz_syntax::ast::{BinaryOperator, Expression, ExpressionKind, StringPart, UnaryOperator};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::symbols::{SymbolId, SymbolKind};
use crate::types::{Type, TypeId};

use super::members::Member;
use super::report::{a, Place};
use super::Checker;

impl Checker<'_> {
    pub(crate) fn expression(
        &mut self,
        expression: &Expression,
        expected: Option<TypeId>,
    ) -> TypeId {
        let ty = self.compute(expression, expected);
        self.context
            .program
            .expression_types
            .insert((self.file, expression.span), ty);
        ty
    }

    fn compute(&mut self, expression: &Expression, expected: Option<TypeId>) -> TypeId {
        let span = expression.span;
        match &expression.kind {
            ExpressionKind::Integer(_) => self.common.int,
            ExpressionKind::Float(_) => self.common.float,
            ExpressionKind::Bool(_) => self.common.bool,
            ExpressionKind::Null => self.common.null,
            ExpressionKind::String(parts) => {
                // Any value can go inside `{...}`, nullable ones too:
                // `null` prints as `null`.
                for part in parts {
                    if let StringPart::Interpolation(inner) = part {
                        let ty = self.expression(inner, None);
                        self.no_value(ty, inner);
                    }
                }
                self.common.string
            }
            ExpressionKind::Name => match self.symbol_at(span) {
                Some(symbol) => match self.declaration(symbol, span) {
                    Member::Value(ty) => ty,
                    Member::Method(callee) => self.function_value(callee, span),
                },
                None => self.common.unknown,
            },
            ExpressionKind::This => self.this(span),
            ExpressionKind::Base | ExpressionKind::Error => self.common.unknown,
            ExpressionKind::Unary { operator, operand } => self.unary(*operator, operand),
            ExpressionKind::Binary {
                operator,
                left,
                right,
            } => match operator {
                BinaryOperator::And
                | BinaryOperator::Or
                | BinaryOperator::Equal
                | BinaryOperator::NotEqual => {
                    self.condition(expression);
                    self.common.bool
                }
                _ => self.binary(*operator, left, right, span),
            },
            ExpressionKind::Call {
                callee,
                type_arguments,
                arguments,
            } => self.call(expression, callee, type_arguments, arguments),
            ExpressionKind::Member { object, name } => match self.member(object, *name, 0) {
                Member::Value(ty) => ty,
                Member::Method(callee) => self.function_value(callee, *name),
            },
            ExpressionKind::Index { object, index } => self.index(object, index),
            ExpressionKind::Lambda {
                parameters,
                result,
                body,
            } => self.lambda(parameters, result.as_ref(), body, expected, span),
            ExpressionKind::List(items) => self.list(items, expected, span),
            ExpressionKind::Tuple(items) => {
                let expected = expected.map(|ty| self.context.program.types.non_null(ty));
                let hints = match expected.map(|ty| self.get(ty)) {
                    Some(Type::Tuple(elements)) if elements.len() == items.len() => {
                        elements.into_iter().map(Some).collect()
                    }
                    _ => vec![None; items.len()],
                };
                let elements = items
                    .iter()
                    .zip(hints)
                    .map(|(item, hint)| {
                        let ty = self.expression(item, hint);
                        self.no_value(ty, item);
                        ty
                    })
                    .collect();
                self.intern(Type::Tuple(elements))
            }
            ExpressionKind::New { ty, arguments } => self.new_object(ty, arguments, span),
            ExpressionKind::AnonymousObject(fields) => self.anonymous(fields),
            ExpressionKind::DynamicObject(fields) => {
                self.anonymous(fields);
                self.report(
                    Diagnostic::error(
                        "E0017",
                        "`new dynamic {}` is not available yet",
                        span,
                        "dynamic objects are on the roadmap",
                    )
                    .with_help("use `new { ... }` and list every field up front"),
                );
                self.common.unknown
            }
            ExpressionKind::Parenthesized(inner) => self.expression(inner, expected),
        }
    }

    /// What a name stands for, as a value: a variable, a member of the
    /// class, a function. Shared by bare names and by names after a
    /// namespace, such as `Geo.Square`.
    pub(crate) fn declaration(&mut self, symbol: SymbolId, span: Span) -> Member {
        let unknown = Member::Value(self.common.unknown);
        match self.context.program.symbol(symbol).kind {
            SymbolKind::Variable | SymbolKind::Parameter | SymbolKind::Const => {
                Member::Value(self.read_variable(symbol, span))
            }
            SymbolKind::Field | SymbolKind::Method if self.class.is_some() => {
                self.this_member(symbol, span)
            }
            SymbolKind::Function => Member::Method(self.callee_of(symbol)),
            SymbolKind::Class(_) | SymbolKind::Interface(_) | SymbolKind::BuiltinType => {
                let text = self.text(span);
                let (what, help) = (
                    "a type",
                    format!("create an object with `new {text}(...)`, or call a static function: `{text}.F(...)`"),
                );
                self.report(
                    Diagnostic::error(
                        "E0043",
                        format!("`{text}` is {what}, not a value"),
                        span,
                        "this is not a value",
                    )
                    .with_help(help),
                );
                unknown
            }
            _ => unknown,
        }
    }

    /// A method or function used as a value, not called: its function
    /// type. A generic one cannot be a value: nothing says its type
    /// arguments (E0046).
    fn function_value(&mut self, callee: super::calls::Callee, span: Span) -> TypeId {
        if !callee.type_parameters.is_empty() || callee.params {
            let name = callee.name.clone();
            self.report(
                Diagnostic::error(
                    "E0046",
                    format!("the type of `{name}` as a value cannot be inferred"),
                    span,
                    "this function is generic, so its type depends on each call",
                )
                .with_help(format!("call it, or wrap it in a lambda with typed parameters: `(x: Int) => {name}(x)`")),
            );
            return self.common.unknown;
        }
        self.intern(Type::Function {
            parameters: callee.parameters,
            result: callee.result,
        })
    }

    /// `this`: the object a method runs on.
    fn this(&mut self, span: Span) -> TypeId {
        match self.class {
            Some(class) if !self.is_static => self.this_type(class),
            Some(_) => {
                let here = self.here();
                self.no_object(
                    span,
                    format!("`this` does not exist in {here}, which is static"),
                    "a static member belongs to the class, so there is no object here".into(),
                    "pass the object as a parameter, or remove `static`",
                );
                self.common.unknown
            }
            None => {
                self.no_object(
                    span,
                    "`this` is used outside a class".into(),
                    "there is no object here".into(),
                    "`this` exists only in the methods and the constructor of a class",
                );
                self.common.unknown
            }
        }
    }

    fn unary(&mut self, operator: UnaryOperator, operand: &Expression) -> TypeId {
        let ty = self.expression(operand, None);
        match operator {
            UnaryOperator::Typeof => {
                self.no_value(ty, operand);
                self.common.type_
            }
            UnaryOperator::Not => {
                self.operand(ty, operand, "!", &[Type::Bool]);
                self.common.bool
            }
            UnaryOperator::Negate => {
                match self.operand(ty, operand, "-", &[Type::Int, Type::Float]) {
                    Some(ty) => ty,
                    None => self.common.unknown,
                }
            }
        }
    }

    /// Checks that an operand of `operator` has one of the `allowed`
    /// types, and returns it. A nullable one needs a check first (E0031);
    /// anything else is E0045.
    pub(crate) fn operand(
        &mut self,
        ty: TypeId,
        operand: &Expression,
        operator: &str,
        allowed: &[Type],
    ) -> Option<TypeId> {
        let plain = self.context.program.types.non_null(ty);
        let shape = self.get(plain);
        if shape == Type::Unknown {
            return None;
        }
        if !allowed.contains(&shape) {
            self.no_operator(operator, ty, operand.span);
            return None;
        }
        if plain != ty {
            self.may_be_null(operand, ty);
        }
        Some(plain)
    }

    /// E0045: `operator` does not apply to a value of type `ty`.
    pub(crate) fn no_operator(&mut self, operator: &str, ty: TypeId, span: Span) {
        let shown = self.show(ty);
        let help = match operator {
            "+" => "`+` adds two numbers or joins two Strings; put other values in a String with `\"{...}\"`",
            "!" | "&&" | "||" => "these work on Bools: compare the value first, such as `count > 0`",
            "[ ]" => "only a List or a String can be indexed",
            _ => "arithmetic and comparisons work on Int and Float",
        };
        self.report(
            Diagnostic::error(
                "E0045",
                format!("`{operator}` does not apply to {}", a(&shown)),
                span,
                format!("this is {}", a(&shown)),
            )
            .with_help(help),
        );
    }

    /// `a + b`, `a < b`, `a..b`. `&&`, `||`, `==` and `!=` are in
    /// `narrowing.rs`, because they also tell what is null.
    fn binary(
        &mut self,
        operator: BinaryOperator,
        left: &Expression,
        right: &Expression,
        span: Span,
    ) -> TypeId {
        let left_type = self.expression(left, None);
        let right_type = self.expression(right, None);
        let symbol = operator.as_str();
        if operator == BinaryOperator::Range {
            self.operand(left_type, left, symbol, &[Type::Int]);
            self.operand(right_type, right, symbol, &[Type::Int]);
            self.report(
                Diagnostic::error(
                    "E0045",
                    "a range is used outside a `for`",
                    span,
                    "`a..b` counts the rounds of a `for` loop",
                )
                .with_help("use it in a loop: `for i in 0..n { ... }`"),
            );
            return self.common.unknown;
        }
        let strings = operator == BinaryOperator::Add
            && self.get(left_type) == Type::String
            && self.get(right_type) == Type::String;
        if strings {
            return self.common.string;
        }
        let comparison = matches!(
            operator,
            BinaryOperator::Less
                | BinaryOperator::LessEqual
                | BinaryOperator::Greater
                | BinaryOperator::GreaterEqual
        );
        let types = &self.context.program.types;
        let (left_plain, right_plain) = (types.non_null(left_type), types.non_null(right_type));
        let is_number = |ty: Type| matches!(ty, Type::Int | Type::Float | Type::Unknown);
        let (left_shape, right_shape) = (self.get(left_plain), self.get(right_plain));
        if !is_number(left_shape.clone()) || !is_number(right_shape.clone()) {
            if self.no_value(left_type, left) || self.no_value(right_type, right) {
                return self.common.unknown;
            }
            let (left_shown, right_shown) = (self.show(left_type), self.show(right_type));
            let help = match operator {
                BinaryOperator::Add => "`+` adds two numbers or joins two Strings; to put a value in a String, write `\"{x}\"`",
                _ => "arithmetic and comparisons work on Int and Float",
            };
            self.report(
                Diagnostic::error(
                    "E0045",
                    format!(
                        "`{symbol}` does not apply to {} and {}",
                        a(&left_shown),
                        a(&right_shown)
                    ),
                    span,
                    format!("{} {symbol} {}", a(&left_shown), a(&right_shown)),
                )
                .with_help(help),
            );
            return self.common.unknown;
        }
        for (ty, plain, operand) in [
            (left_type, left_plain, left),
            (right_type, right_plain, right),
        ] {
            if ty != plain {
                self.may_be_null(operand, ty);
            }
        }
        let unknown = Type::Unknown;
        match (left_shape, right_shape) {
            _ if comparison => self.common.bool,
            (Type::Int, Type::Int) => self.common.int,
            (left, right) if left == unknown || right == unknown => self.common.unknown,
            _ => self.common.float,
        }
    }

    /// `xs[i]` reads an element of a list, and `name[i]` a one-character
    /// String (spec chapter 5).
    fn index(&mut self, object: &Expression, index: &Expression) -> TypeId {
        let object_type = self.expression(object, None);
        self.index_of(object_type, object, index)
    }

    /// The element of `object`, whose type is already known, at `index`.
    pub(crate) fn index_of(
        &mut self,
        object_type: TypeId,
        object: &Expression,
        index: &Expression,
    ) -> TypeId {
        let index_type = self.expression(index, Some(self.common.int));
        let int = self.common.int;
        self.expect(index_type, int, index, Place::Element);
        let plain = self.context.program.types.non_null(object_type);
        let element = match self.get(plain) {
            Type::List(element) => element,
            Type::String => self.common.string,
            Type::Unknown => return plain,
            _ => {
                self.no_operator("[ ]", object_type, object.span);
                return self.common.unknown;
            }
        };
        if plain != object_type {
            self.may_be_null(object, object_type);
        }
        element
    }
}
