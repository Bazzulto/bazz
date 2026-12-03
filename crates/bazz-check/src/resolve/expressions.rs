//! Names inside expressions: bare names, dotted names such as
//! `Geo.Square` or `MyApp.Shapes.Circle`, lambdas and anonymous objects.
//!
//! Entry point: `Walker::expression`, called for every expression of a
//! statement, a field value or a constant.
//!
//! A dot means two different things, and phase B handles only one of them.
//! In `Geo.Square(2)`, `Geo` names a namespace, so `Square` is a declaration
//! this phase can find. In `c.Describe()`, `c` is a value, and which
//! `Describe` it means depends on the type of `c`, which phase C works out.
//! So a dotted name is resolved from the left: if its first name is a value
//! (or a class, as in `Shape.Largest`), the names after the dot are left for
//! phase C; if it is a namespace or an import alias, the next name is looked
//! up in that namespace.

use std::collections::HashMap;

use bazz_syntax::ast::{
    self, Expression, ExpressionKind, LambdaBody, ObjectField, Pattern, StringPart, UnaryOperator,
};
use bazz_syntax::span::Span;

use super::{Scope, Walker};
use crate::lookup::{Found, Want};
use crate::symbols::SymbolKind;
use crate::{duplicate, naming};

impl Walker<'_> {
    pub(crate) fn expression(&mut self, expression: &Expression) {
        match &expression.kind {
            ExpressionKind::Integer(_)
            | ExpressionKind::Float(_)
            | ExpressionKind::Char(_)
            | ExpressionKind::Bool(_)
            | ExpressionKind::Null
            | ExpressionKind::This
            | ExpressionKind::Base
            | ExpressionKind::Error => {}
            ExpressionKind::Name => self.dotted(&[expression.span]),
            ExpressionKind::Member { .. } => self.member(expression),
            ExpressionKind::String(parts) => {
                for part in parts {
                    if let StringPart::Interpolation(inner) = part {
                        self.expression(inner);
                    }
                }
            }
            ExpressionKind::Unary {
                operator: UnaryOperator::Typeof,
                operand,
            } if matches!(operand.kind, ExpressionKind::Name) => self.typeof_name(operand),
            ExpressionKind::Unary { operand, .. } => self.expression(operand),
            ExpressionKind::Binary { left, right, .. } => {
                self.expression(left);
                self.expression(right);
            }
            ExpressionKind::Call {
                callee,
                type_arguments,
                arguments,
            } => {
                self.expression(callee);
                for ty in type_arguments {
                    self.lower(ty);
                }
                self.expressions(arguments);
            }
            ExpressionKind::Index { object, index } => {
                self.expression(object);
                self.expression(index);
            }
            ExpressionKind::Lambda {
                parameters,
                result,
                body,
                ..
            } => {
                // Like a function, the parameters and a block body share
                // one scope.
                self.scopes.push(Scope::default());
                self.parameters(parameters);
                if let Some(result) = result {
                    self.lower(result);
                }
                match body {
                    LambdaBody::Expression(body) => self.expression(body),
                    LambdaBody::Block(block) => self.statements(block),
                }
                self.scopes.pop();
            }
            ExpressionKind::List(items) | ExpressionKind::Tuple(items) => self.expressions(items),
            ExpressionKind::New { ty, arguments } => {
                self.lower(ty);
                self.expressions(arguments);
            }
            ExpressionKind::AnonymousObject(fields) | ExpressionKind::DynamicObject(fields) => {
                self.object_fields(fields)
            }
            ExpressionKind::Parenthesized(inner) | ExpressionKind::Try(inner) => {
                self.expression(inner)
            }
            ExpressionKind::TypeName(ty) => {
                self.lower(ty);
            }
            // The field names belong to the type, which phase C knows.
            ExpressionKind::Initializer { ty, fields } => {
                self.lower(ty);
                for field in fields {
                    self.expression(&field.value);
                }
            }
            // Each arm is a scope: its binding is seen by its guard and its
            // value, and the next arm may bind the same name.
            ExpressionKind::Switch { subject, arms } => {
                self.expression(subject);
                for arm in arms {
                    self.scopes.push(Scope::default());
                    self.pattern(&arm.pattern);
                    if let Some(guard) = &arm.guard {
                        self.expression(guard);
                    }
                    self.expression(&arm.value);
                    self.scopes.pop();
                }
            }
            // The binding goes in the scope of the statement around the
            // test (`Walker::statement`), so the `&&` after it and the
            // block of an `if` see it.
            ExpressionKind::Is { value, pattern } => {
                self.expression(value);
                self.pattern(pattern);
            }
        }
    }

    /// A pattern: its type, its binding, or the value it compares with.
    ///
    /// A bare name such as `Circle` may be a type or a value: the parser
    /// cannot tell `Circle` from the constant `MAX`. Here it is looked up
    /// as a type first, and a type wins; a dotted name such as
    /// `Shapes.Circle` is a type when the declaration it ends at is one.
    /// A type is recorded in `Program::written_types` under the span of
    /// the pattern, as for any written type, which is where
    /// `Program::pattern_type` finds it.
    fn pattern(&mut self, pattern: &Pattern) {
        match pattern {
            Pattern::Discard(_) => {}
            Pattern::Type { ty, binding } => {
                self.lower(ty);
                if let Some(binding) = *binding {
                    self.declare(binding, SymbolKind::Variable, None, None);
                }
            }
            Pattern::Value(value) => {
                let Some(path) = pattern_path(value) else {
                    return self.expression(value);
                };
                if let [name] = path.segments[..] {
                    if !matches!(self.find(self.text(name), Want::Type), Found::Symbol(_)) {
                        return self.expression(value);
                    }
                } else {
                    // A type is a value too, for its static members, so a
                    // dotted name resolves the same either way.
                    self.dotted(&path.segments);
                    let last = *path.segments.last().expect("a path has a name");
                    if !self
                        .symbol_at(last)
                        .is_some_and(|symbol| self.is_type(symbol))
                    {
                        return;
                    }
                }
                self.lower(&ast::Type {
                    span: value.span,
                    kind: ast::TypeKind::Named {
                        path,
                        arguments: Vec::new(),
                    },
                });
            }
        }
    }

    /// `typeof x`, where `x` may also be a type parameter: `typeof(T)`
    /// gives the type `T` stands for (spec chapter 8). A value of that
    /// name wins, as everywhere; a type parameter is tried only when there
    /// is none.
    fn typeof_name(&mut self, name: &Expression) {
        if let Found::Symbol(_) = self.find(self.text(name.span), Want::Value) {
            return self.dotted(&[name.span]);
        }
        match self.find(self.text(name.span), Want::Type) {
            Found::Symbol(symbol)
                if matches!(
                    self.context.program.symbol(symbol).kind,
                    crate::symbols::SymbolKind::TypeParameter
                ) =>
            {
                self.record(name.span, symbol)
            }
            _ => self.dotted(&[name.span]),
        }
    }

    fn expressions(&mut self, expressions: &[Expression]) {
        for expression in expressions {
            self.expression(expression);
        }
    }

    /// The values of `new { ... }`. A field listed twice is E0018 (spec
    /// chapter 8). The field names themselves are not looked up: they
    /// declare the fields.
    fn object_fields(&mut self, fields: &[ObjectField]) {
        let mut seen: HashMap<&str, Span> = HashMap::new();
        for field in fields {
            self.expression(&field.value);
            let name = self.text(field.name);
            if let Some(diagnostic) = naming::check(name, field.name, &naming::OBJECT_FIELD) {
                self.report(diagnostic);
            }
            if let Some(&first) = seen.get(name) {
                let diagnostic = duplicate(
                    self.files,
                    (self.file, field.name),
                    name,
                    (self.file, first),
                );
                self.report(diagnostic);
            } else {
                seen.insert(name, field.name);
            }
        }
    }

    /// `a.b.c`: if the chain starts with a name, it may be a dotted name
    /// such as `Geo.Square`; otherwise, as in `F().b`, only the object
    /// has names to resolve.
    fn member(&mut self, expression: &Expression) {
        let mut names = Vec::new();
        let mut current = expression;
        while let ExpressionKind::Member { object, name } = &current.kind {
            names.push(*name);
            current = object;
        }
        if !matches!(current.kind, ExpressionKind::Name) {
            self.expression(current);
            return;
        }
        names.push(current.span);
        names.reverse();
        self.dotted(&names);
    }

    /// A name, or a chain of names joined by dots, used as a value.
    ///
    /// The first name is looked up like any name. Only when that finds
    /// nothing visible is the chain tried as a qualified name, such as
    /// `Net.Stream`: so a local variable called `Net` always wins over the
    /// namespace, as lookup order says.
    ///
    /// A type parameter before a dot, `T.Parse(text)`, names the type it
    /// stands for: phase C finds the static method in its constraints
    /// (spec chapter 7, "Static methods through a type parameter").
    fn dotted(&mut self, names: &[Span]) {
        let first = names[0];
        match self.find(self.text(first), Want::Value) {
            Found::Symbol(symbol) => self.record(first, symbol),
            Found::Ambiguous(symbols) => self.ambiguous(first, &symbols),
            found => {
                if names.len() > 1 {
                    if let Found::Symbol(symbol) = self.find(self.text(first), Want::Type) {
                        if matches!(
                            self.context.program.symbol(symbol).kind,
                            crate::symbols::SymbolKind::TypeParameter
                        ) {
                            return self.record(first, symbol);
                        }
                    }
                }
                if self.qualified(names, Want::Value).is_none() {
                    self.report_not_found(found, first, Want::Value);
                }
            }
        }
    }

    fn is_type(&self, symbol: crate::symbols::SymbolId) -> bool {
        matches!(
            self.context.program.symbol(symbol).kind,
            SymbolKind::Class(_)
                | SymbolKind::Interface(_)
                | SymbolKind::Enum(_)
                | SymbolKind::TypeParameter
                | SymbolKind::BuiltinType
        )
    }
}

/// The names of a pattern written as `A.B.C`, when it is only names.
fn pattern_path(value: &Expression) -> Option<ast::Path> {
    let mut segments = Vec::new();
    let mut current = value;
    while let ExpressionKind::Member { object, name } = &current.kind {
        segments.push(*name);
        current = object;
    }
    if !matches!(current.kind, ExpressionKind::Name) {
        return None;
    }
    segments.push(current.span);
    segments.reverse();
    Some(ast::Path {
        segments,
        span: value.span,
    })
}
