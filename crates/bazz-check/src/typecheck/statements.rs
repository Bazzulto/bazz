//! Statements: `var`, assignment, `if`, loops, `return`, and a call on a
//! line of its own.
//!
//! Entry points: `Checker::statement` and `Checker::block`.
//!
//! The walk goes through a body in order, the order the code runs. That
//! matters for two things: a `var` gets its type where it is declared, and
//! what a check for `null` tells holds from that check on (`narrowing.rs`).

use bazz_syntax::ast::{
    AssignOperator, BinaryOperator, Block, Expression, ExpressionKind, Statement, StatementKind,
};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::symbols::SymbolKind;
use crate::types::{Type, TypeId};

use super::narrowing::{intersect, leaves};
use super::report::{a, Place};
use super::signatures::Guard;
use super::Checker;

impl Checker<'_> {
    /// A block. Its statements run one after the other, so what is known
    /// at its end is what is known after it; only the places where paths
    /// split and join (`if`, loops, lambdas) merge what they know.
    pub(crate) fn block(&mut self, block: &Block) {
        for statement in &block.statements {
            self.statement(statement);
        }
    }

    pub(crate) fn statement(&mut self, statement: &Statement) {
        self.statement = statement.span;
        match &statement.kind {
            StatementKind::Var { names, ty, value } => match names.as_slice() {
                [name] => self.var(*name, ty.as_ref(), value.as_ref()),
                _ => {
                    if let Some(value) = value {
                        self.destructure(names, value);
                    }
                }
            },
            StatementKind::Const(constant) => {
                let known = self
                    .symbol_at(constant.name)
                    .is_some_and(|symbol| self.tables.constants.contains_key(&symbol));
                if !known {
                    self.check_constant(constant);
                }
            }
            StatementKind::Assign {
                target,
                operator,
                value,
            } => self.assign(target, *operator, value),
            StatementKind::Expression(expression) => {
                let ty = self.expression(expression, None);
                self.discarded(expression, ty);
            }
            StatementKind::Defer(expression) => {
                self.expression(expression, None);
            }
            StatementKind::If {
                condition,
                then_block,
                else_branch,
            } => self.if_statement(condition, then_block, else_branch.as_deref()),
            StatementKind::While { condition, body } => {
                self.forget_assigned_in(body);
                let before = self.known.clone();
                let (when_true, _) = self.condition(condition);
                self.apply(&when_true);
                self.block(body);
                self.known = before;
            }
            StatementKind::For {
                index,
                variable,
                iterable,
                body,
            } => {
                self.for_variables(*index, *variable, iterable);
                self.forget_assigned_in(body);
                let before = self.known.clone();
                self.block(body);
                self.known = before;
            }
            StatementKind::Return(values) => self.return_statement(values, statement.span),
            StatementKind::Block(block) => self.block(block),
            StatementKind::Break | StatementKind::Continue | StatementKind::Import(_) => {}
        }
    }

    /// `var x = value`, `var x: T`, `var x: T = value`, and E0011 for
    /// `var x` alone.
    fn var(
        &mut self,
        name: Span,
        written: Option<&bazz_syntax::ast::Type>,
        value: Option<&Expression>,
    ) {
        let text = self.text(name);
        let declared = written.map(|ty| self.written(ty));
        let ty = match (declared, value) {
            (Some(declared), Some(value)) => {
                let found = self.expression(value, Some(declared));
                if self.expect(found, declared, value, Place::Variable(text)) {
                    let target = Expression {
                        kind: ExpressionKind::Name,
                        span: name,
                    };
                    self.set_symbol_type(name, declared);
                    self.assigned(&target, found);
                }
                declared
            }
            (Some(declared), None) => declared,
            (None, Some(value)) => {
                let found = self.expression(value, None);
                if self.get(found) == Type::Null {
                    let help = format!("write the type: `var {text}: String? = null`");
                    self.cannot_infer_value(value.span, "`null`", &help);
                    self.common.unknown
                } else if self.no_value(found, value) {
                    self.common.unknown
                } else {
                    found
                }
            }
            (None, None) => {
                self.report(
                    Diagnostic::error(
                        "E0011",
                        format!("`var {text}` has neither a type nor a value"),
                        name,
                        "Bazz cannot tell what type this is",
                    )
                    .with_help(format!("write `var {text}: Int` or `var {text} = ...`")),
                );
                self.common.unknown
            }
        };
        self.set_symbol_type(name, ty);
    }

    /// `var q, err = Divide(10, 2)`: one name per value of a tuple. The
    /// values of a result are guarded by its Error (E0037).
    fn destructure(&mut self, names: &[Span], value: &Expression) {
        let ty = self.expression(value, None);
        let elements = match self.get(ty) {
            Type::Tuple(elements) => elements,
            Type::Unknown => vec![ty; names.len()],
            _ => Vec::new(),
        };
        if elements.len() != names.len() {
            let shown = self.show(ty);
            let it = self
                .short(value.span)
                .map_or("this".to_string(), |text| format!("`{text}`"));
            self.report(
                Diagnostic::error(
                    "E0043",
                    format!(
                        "{} names take apart {it}, which has {} value{}",
                        names.len(),
                        elements.len().max(1),
                        if elements.len() == 1 { "" } else { "s" }
                    ),
                    value.span,
                    format!("this is {}", a(&shown)),
                )
                .with_help("write one name per value, and `_` for each one you skip"),
            );
            for &name in names {
                self.set_symbol_type(name, self.common.unknown);
            }
            return;
        }
        for (&name, &element) in names.iter().zip(&elements) {
            self.set_symbol_type(name, element);
        }
        if !self.context.program.types.is_result(ty) {
            return;
        }
        let (error, values) = names.split_last().expect("two names or more");
        let fallback = match values {
            [_] => self
                .default_value(elements[0])
                .map(|default| format!("{}.OrElse({default})", self.text(value.span))),
            _ => None,
        };
        let guard = Guard {
            error: self.symbol_at(*error),
            origin: self.origin(value),
            fallback,
        };
        for &name in values {
            if let Some(symbol) = self.symbol_at(name) {
                self.tables.guards.insert(symbol, guard.clone());
            }
        }
    }

    /// What may fail, as a message names it: `Divide` for `Divide(1, 0)`.
    fn origin(&self, value: &Expression) -> String {
        match &value.kind {
            ExpressionKind::Call { callee, .. } => self.text(callee.span).to_string(),
            ExpressionKind::New { ty, .. } => format!("new {}", self.text(ty.span)),
            _ => self.short(value.span).unwrap_or("it").to_string(),
        }
    }

    /// A value to suggest for `.OrElse(...)`.
    fn default_value(&self, ty: TypeId) -> Option<&'static str> {
        match self.get(ty) {
            Type::Int => Some("0"),
            Type::Float => Some("0.0"),
            Type::Bool => Some("false"),
            Type::String => Some("\"\""),
            _ => None,
        }
    }

    /// E0012: a call whose Error is thrown away.
    fn discarded(&mut self, expression: &Expression, ty: TypeId) {
        let mut call = expression;
        while let ExpressionKind::Parenthesized(inner) = &call.kind {
            call = inner;
        }
        let name = match &call.kind {
            ExpressionKind::Call { callee, .. } => format!("{}(...)", self.text(callee.span)),
            ExpressionKind::New { ty, .. } => format!("new {}(...)", self.text(ty.span)),
            _ => return,
        };
        if !self.context.program.types.is_result(ty) {
            return;
        }
        let shown = self.show(ty);
        let text = self.text(expression.span);
        self.report(
            Diagnostic::error(
                "E0012",
                format!("the Error from {name} is discarded"),
                expression.span,
                format!("this returns {shown}"),
            )
            .with_help(format!("handle it, use .Try(), or write `_ = {text}`")),
        );
    }

    fn if_statement(
        &mut self,
        condition: &Expression,
        then_block: &Block,
        else_branch: Option<&Statement>,
    ) {
        let (when_true, when_false) = self.condition(condition);
        let before = self.known.clone();
        self.apply(&when_true);
        self.block(then_block);
        let after_then = std::mem::replace(&mut self.known, before);
        self.apply(&when_false);
        if let Some(else_branch) = else_branch {
            self.statement(else_branch);
        }
        let then_leaves = leaves(then_block, &|expression| self.is_panic(expression));
        let else_leaves = else_branch.is_some_and(|branch| {
            let block = Block {
                statements: vec![branch.clone()],
                span: branch.span,
            };
            leaves(&block, &|expression| self.is_panic(expression))
        });
        // After the `if`, what holds on every path that reaches it. A
        // branch that always leaves does not reach it.
        self.known = match (then_leaves, else_leaves) {
            (true, _) => std::mem::take(&mut self.known),
            (false, true) => after_then,
            (false, false) => intersect(&after_then, &self.known),
        };
    }

    /// The variables of `for x in xs` and `for i, x in xs`.
    fn for_variables(&mut self, index: Option<Span>, variable: Span, iterable: &Expression) {
        let mut inner = iterable;
        while let ExpressionKind::Parenthesized(nested) = &inner.kind {
            inner = nested;
        }
        let int = self.common.int;
        if let ExpressionKind::Binary {
            operator: BinaryOperator::Range,
            left,
            right,
        } = &inner.kind
        {
            for bound in [left, right] {
                let ty = self.expression(bound, Some(int));
                self.expect(ty, int, bound, Place::Element);
            }
            self.context
                .program
                .expression_types
                .insert((self.file, inner.span), int);
            if let Some(index) = index {
                let range = self.text(inner.span);
                self.report(
                    Diagnostic::error(
                        "E0043",
                        format!("`for i, x` needs a List, and `{range}` is a range"),
                        index,
                        "a range has no positions apart from its own numbers",
                    )
                    .with_help(format!("write `for {} in {range}`", self.text(variable))),
                );
                self.set_symbol_type(index, int);
            }
            self.set_symbol_type(variable, int);
            return;
        }
        let ty = self.expression(iterable, None);
        let plain = self.context.program.types.non_null(ty);
        let element = match self.get(plain) {
            Type::List(element) => {
                if plain != ty {
                    self.may_be_null(iterable, ty);
                }
                element
            }
            Type::Unknown => plain,
            _ => {
                let shown = self.show(ty);
                self.report(
                    Diagnostic::error(
                        "E0043",
                        format!(
                            "`for` goes over a List or a range, and this is {}",
                            a(&shown)
                        ),
                        iterable.span,
                        format!("this is {}", a(&shown)),
                    )
                    .with_help("loop over a List, or count with a range: `for i in 0..n`"),
                );
                self.common.unknown
            }
        };
        if let Some(index) = index {
            self.set_symbol_type(index, int);
        }
        self.set_symbol_type(variable, element);
    }

    /// `return`, `return x` or `return a, b`, against what the function
    /// declares.
    fn return_statement(&mut self, values: &[Expression], span: Span) {
        let frame = self.frames.last().expect("a frame");
        let (name, result) = (frame.name.clone(), frame.result);
        let Some(result) = result else {
            // A lambda that infers its result: the first `return` says it.
            let ty = match values {
                [] => self.common.nothing,
                [value] => self.expression(value, None),
                _ => {
                    let elements = values
                        .iter()
                        .map(|value| self.expression(value, None))
                        .collect();
                    self.intern(Type::Tuple(elements))
                }
            };
            let frame = self.frames.last_mut().expect("a frame");
            match frame.returned {
                None => frame.returned = Some(ty),
                Some(first) => {
                    if let [value] = values {
                        self.expect(ty, first, value, Place::Return);
                    }
                }
            }
            return;
        };
        let shown = self.show(result);
        let elements = match self.get(result) {
            Type::Tuple(elements) => elements,
            _ => vec![result],
        };
        let count_mistake = match (self.get(result), values.len()) {
            (Type::Nothing, 0) | (Type::Unknown, _) => None,
            (Type::Nothing, _) => Some((
                format!("{name} returns nothing, so `return` takes no value"),
                "remove the value, or declare a result type".to_string(),
            )),
            (_, 0) => Some((
                format!("{name} returns {shown}, so `return` needs a value"),
                format!("return {}", a(&shown)),
            )),
            (_, 1) => None,
            (_, count) if count == elements.len() => None,
            _ => Some((
                format!(
                    "{name} returns {shown}, so `return` takes {} value{}",
                    elements.len(),
                    if elements.len() == 1 { "" } else { "s" }
                ),
                "return one value for each part of the result".to_string(),
            )),
        };
        if let Some((message, help)) = count_mistake {
            for value in values {
                self.expression(value, None);
            }
            self.report(
                Diagnostic::error("E0043", message, span, "this `return` does not match")
                    .with_help(help),
            );
            return;
        }
        match values {
            [] => {}
            [value] => {
                let ty = self.expression(value, Some(result));
                self.expect(ty, result, value, Place::Return);
            }
            _ => {
                for (value, &element) in values.iter().zip(&elements) {
                    let ty = self.expression(value, Some(element));
                    self.expect(ty, element, value, Place::Return);
                }
            }
        }
    }

    /// `target = value` and `target += value`.
    fn assign(&mut self, target: &Expression, operator: AssignOperator, value: &Expression) {
        let is_discard =
            matches!(target.kind, ExpressionKind::Name) && self.text(target.span) == "_";
        if is_discard {
            let ty = self.expression(value, None);
            self.no_value(ty, value);
            return;
        }
        let Some(target_type) = self.assignable(target) else {
            self.expression(value, None);
            return;
        };
        let place = match target.kind {
            ExpressionKind::Name => Place::Variable(self.text(target.span)),
            _ => Place::Element,
        };
        if operator == AssignOperator::Assign {
            let ty = self.expression(value, Some(target_type));
            if self.expect(ty, target_type, value, place) {
                self.assigned(target, ty);
                return;
            }
        } else {
            // `x += v` reads `x` too.
            if let Some(symbol) = self.symbol_at(target.span) {
                if matches!(
                    self.context.program.symbol(symbol).kind,
                    SymbolKind::Variable | SymbolKind::Parameter
                ) {
                    self.read_variable(symbol, target.span);
                }
            }
            let ty = self.expression(value, None);
            let joins = operator == AssignOperator::Add
                && self.get(target_type) == Type::String
                && self.get(ty) == Type::String;
            if !joins {
                let symbol = match operator {
                    AssignOperator::Add => "+=",
                    AssignOperator::Subtract => "-=",
                    AssignOperator::Multiply => "*=",
                    _ => "/=",
                };
                let types = &self.context.program.types;
                let (left, right) = (types.non_null(target_type), types.non_null(ty));
                let number = |shape: Type| matches!(shape, Type::Int | Type::Float | Type::Unknown);
                if !number(self.get(left)) || !number(self.get(right)) {
                    if !self.no_value(ty, value) {
                        let (left, right) = (self.show(target_type), self.show(ty));
                        self.report(
                            Diagnostic::error(
                                "E0045",
                                format!("`{symbol}` does not apply to {} and {}", a(&left), a(&right)),
                                Span::new(target.span.start, value.span.end),
                                format!("{} {symbol} {}", a(&left), a(&right)),
                            )
                            .with_help("`+=` adds numbers or joins Strings; the others work on Int and Float"),
                        );
                    }
                } else {
                    if left != target_type {
                        self.may_be_null(target, target_type);
                    }
                    if right != ty {
                        self.may_be_null(value, ty);
                    }
                    let result = match (self.get(left), self.get(right)) {
                        (Type::Int, Type::Int) => left,
                        _ => self.common.float,
                    };
                    self.expect(result, target_type, value, place);
                }
            }
        }
        self.assigned(target, self.common.unknown);
    }
}
