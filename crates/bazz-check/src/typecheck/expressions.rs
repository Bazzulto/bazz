//! The type of every expression: literals, names, operators, lists,
//! tuples, anonymous objects, lambdas, `typeof` and indexing.
//!
//! Entry point: `Checker::expression`, which takes an optional expected
//! type, returns the type, and writes it to `Program::expression_types`.
//! Calls are in `calls.rs`, members in `members.rs`, lists, anonymous
//! objects and lambdas in `inference.rs`, number literals and arithmetic
//! in `numbers.rs`, `switch` in `switch.rs`, and indexers in
//! `properties.rs`.
//!
//! The expected type is a hint, not a rule: `expression` uses it where a
//! value has nothing else to go on (`[]`, `null`, the parameters of a
//! lambda) and leaves the check that the value fits to its caller, which
//! knows what to say when it does not (`report.rs`).

use bazz_syntax::ast::{BinaryOperator, Expression, ExpressionKind, StringPart, UnaryOperator};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::symbols::{SymbolId, SymbolKind};
use crate::types::{Number, Type, TypeId};

use super::library::is_number;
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
        let ty = self.adapt_constant(expression, ty, expected);
        self.context
            .program
            .expression_types
            .insert((self.file, expression.span), ty);
        ty
    }

    fn compute(&mut self, expression: &Expression, expected: Option<TypeId>) -> TypeId {
        let span = expression.span;
        if let Some(ty) = self.number_literal(expression, expected) {
            if let ExpressionKind::Unary { operand, .. } = &expression.kind {
                self.context
                    .program
                    .expression_types
                    .insert((self.file, operand.span), ty);
            }
            return ty;
        }
        match &expression.kind {
            ExpressionKind::Integer(_) => self.common.int,
            ExpressionKind::Float(_) => self.common.float,
            ExpressionKind::Char(_) => self.intern(Type::Char),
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
                Some(symbol) => {
                    let member = self.declaration(symbol, span);
                    self.member_value(member, span)
                }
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
            ExpressionKind::Member { object, name } => {
                let member = self.member(object, *name, 0);
                self.member_value(member, *name)
            }
            ExpressionKind::Index { object, index } => self.index(object, index),
            ExpressionKind::Lambda {
                parameters,
                result,
                throws,
                body,
            } => self.lambda(parameters, result.as_ref(), *throws, body, expected, span),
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
            ExpressionKind::Initializer { ty, fields } => self.initializer(ty, fields),
            ExpressionKind::Switch { subject, arms } => self.switch(subject, arms, expected),
            ExpressionKind::Is { value, pattern } => {
                self.is_test(value, pattern);
                self.common.bool
            }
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
            ExpressionKind::TypeName(_) => self.common.type_,
            ExpressionKind::Try(inner) => self.try_expression(inner, expected),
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
            SymbolKind::Field
            | SymbolKind::Method
            | SymbolKind::Property
            | SymbolKind::EnumValue
                if self.class.is_some() =>
            {
                self.this_member(symbol, span)
            }
            SymbolKind::Function => self.callable(symbol, &Default::default()),
            SymbolKind::Class(_)
            | SymbolKind::Interface(_)
            | SymbolKind::Enum(_)
            | SymbolKind::BuiltinType => {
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

    /// What a member is worth as a value, when it is not called: a field's
    /// type, or a method's function type. A name with overloads says no
    /// one type (E0046).
    fn member_value(&mut self, member: Member, span: Span) -> TypeId {
        match member {
            Member::Value(ty) => ty,
            Member::Method(callee) => self.function_value(callee, span),
            Member::Overloads(overloads) => {
                let name = overloads[0].name.clone();
                self.report(
                    Diagnostic::error(
                        "E0046",
                        format!("the type of `{name}` as a value cannot be inferred"),
                        span,
                        format!("`{name}` has {} overloads, so it has no one type", overloads.len()),
                    )
                    .with_help(format!("call it, or wrap the one you mean in a lambda with typed parameters: `(x: Int) => {name}(x)`")),
                );
                self.common.unknown
            }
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
            throws: callee.throws,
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
        // `typeof Int`, `typeof(Shape)`: a type name is fine after `typeof`,
        // where anywhere else it is not a value (spec chapter 8).
        if operator == UnaryOperator::Typeof && self.names_a_type(operand) {
            let type_ = self.common.type_;
            self.context
                .program
                .expression_types
                .insert((self.file, operand.span), type_);
            return type_;
        }
        let ty = self.expression(operand, None);
        match operator {
            UnaryOperator::Typeof => {
                self.no_value(ty, operand);
                self.common.type_
            }
            UnaryOperator::Not => {
                self.operand(ty, operand, "!", |ty| *ty == Type::Bool);
                self.common.bool
            }
            // An unsigned number has no negative values to give.
            UnaryOperator::Negate => {
                let signed = |ty: &Type| {
                    is_number(ty)
                        && !matches!(
                            ty,
                            Type::Sized(
                                Number::Byte | Number::UInt16 | Number::UInt32 | Number::UInt64
                            )
                        )
                };
                match self.operand(ty, operand, "-", signed) {
                    Some(ty) => ty,
                    None => self.common.unknown,
                }
            }
        }
    }

    /// Is `expression` the name of a type: a class, a struct, an interface,
    /// an enum or a type of the library, or a written type?
    fn names_a_type(&self, expression: &Expression) -> bool {
        match &expression.kind {
            ExpressionKind::TypeName(_) => true,
            ExpressionKind::Parenthesized(inner) => self.names_a_type(inner),
            _ => self.final_symbol(expression).is_some_and(|symbol| {
                matches!(
                    self.context.program.symbol(symbol).kind,
                    SymbolKind::Class(_)
                        | SymbolKind::Interface(_)
                        | SymbolKind::Enum(_)
                        | SymbolKind::BuiltinType
                        | SymbolKind::TypeParameter
                )
            }),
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
        allowed: impl Fn(&Type) -> bool,
    ) -> Option<TypeId> {
        let plain = self.context.program.types.non_null(ty);
        let shape = self.get(plain);
        if shape == Type::Unknown {
            return None;
        }
        if !allowed(&shape) {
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
            "[ ]" => "only a List, a String or an object whose class declares an indexer can be indexed",
            "-" => "a minus works on Int, Float and the signed sized numbers",
            _ => "arithmetic and comparisons work on numbers",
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
        let symbol = operator.as_str();
        if operator == BinaryOperator::Range {
            let int = self.common.int;
            for bound in [left, right] {
                let ty = self.expression(bound, Some(int));
                self.expect(ty, int, bound, Place::Element);
            }
            return self.intern(Type::Range);
        }
        let (left_type, right_type) = self.operands(left, right);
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
        // Chars compare by code point: `c >= 'a' && c <= 'z'`.
        if comparison && self.get(left_plain) == Type::Char && self.get(right_plain) == Type::Char {
            for (ty, plain, operand) in [
                (left_type, left_plain, left),
                (right_type, right_plain, right),
            ] {
                if ty != plain {
                    self.may_be_null(operand, ty);
                }
            }
            return self.common.bool;
        }
        let numbers = self.number_or_unknown(left_plain) && self.number_or_unknown(right_plain);
        let mixed = match numbers {
            true => self.arithmetic(left_plain, right_plain),
            false => None,
        };
        let Some(result) = mixed else {
            if self.no_value(left_type, left) || self.no_value(right_type, right) {
                return self.common.unknown;
            }
            let (left_shown, right_shown) = (self.show(left_type), self.show(right_type));
            let help = match (operator, numbers) {
                (_, true) => format!(
                    "both sides need the same type: convert one, such as `{}.{}()`",
                    self.short(left.span).unwrap_or("x"),
                    conversion_to(&self.get(right_plain))
                ),
                (BinaryOperator::Add, _) => "`+` adds two numbers or joins two Strings; to put a value in a String, write `\"{x}\"`".to_string(),
                _ => "arithmetic and comparisons work on numbers".to_string(),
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
        };
        for (ty, plain, operand) in [
            (left_type, left_plain, left),
            (right_type, right_plain, right),
        ] {
            if ty != plain {
                self.may_be_null(operand, ty);
            }
        }
        match comparison {
            true => self.common.bool,
            false => result,
        }
    }

    /// `xs[i]` reads an element of a list, `name[i]` a Char of a String,
    /// and `c[i]` whatever the indexer of `c`'s class gives (spec chapters
    /// 5 and 6).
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
        let plain = self.context.program.types.non_null(object_type);
        let element = match self.get(plain) {
            Type::List(element) => element,
            Type::String => self.intern(Type::Char),
            Type::Class { symbol, .. } => match self.context.program.find_member(symbol, "this") {
                Some(indexer) => {
                    if plain != object_type {
                        self.may_be_null(object, object_type);
                    }
                    return self.indexer(plain, indexer, index);
                }
                None => {
                    self.expression(index, None);
                    self.no_operator("[ ]", object_type, object.span);
                    return self.common.unknown;
                }
            },
            Type::Unknown => {
                self.expression(index, None);
                return plain;
            }
            _ => {
                self.expression(index, None);
                self.no_operator("[ ]", object_type, object.span);
                return self.common.unknown;
            }
        };
        let index_type = self.expression(index, Some(self.common.int));
        let int = self.common.int;
        self.expect(index_type, int, index, Place::Element);
        if plain != object_type {
            self.may_be_null(object, object_type);
        }
        element
    }
}

/// The conversion that gives `ty`: `ToInt32` for an Int32, `ToInt64` for
/// an Int, for the help lines that suggest one.
pub(crate) fn conversion_to(ty: &Type) -> String {
    match ty {
        Type::Float => "ToFloat64".to_string(),
        Type::Sized(number) => format!("To{}", number.name()),
        _ => "ToInt64".to_string(),
    }
}
