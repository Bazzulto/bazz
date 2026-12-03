//! Flow narrowing: what the checks in a condition tell about `null`, and
//! where that knowledge holds (spec chapters 3 and 9).
//!
//! Entry points: `Checker::condition` (the facts a condition gives when
//! it is true and when it is false), `Checker::read_variable` (the type of
//! a variable here, narrowed, and E0037) and `leaves`. Which variables
//! can be narrowed at all is worked out in `unstable.rs`.
//!
//! ```bazz
//! if nick != null {
//!   Console.WriteLine(nick.Length)   // nick is a String here
//! }
//! ```
//!
//! The checker keeps a small table, `Checker::known`: for some variables,
//! whether they are known to be null or known not to be. A condition
//! gives two lists of such facts, one for when it is true and one for when
//! it is false; `if` adds the first to its block and the second to its
//! `else`. An assignment to the variable forgets what was known, and a
//! block forgets, when it ends, what it learned inside, unless every way
//! out of it agrees.
//!
//! The same table answers E0037. In `var q, err = try Divide(1, 0)`, `q` is
//! *guarded* by `err`: reading `q` is fine only where `err` is known null.
//!
//! Only local variables and parameters narrow. A field could be changed by
//! any method the code calls, and a variable assigned inside a lambda could
//! change whenever the lambda runs; those are *unstable*, and a check says
//! nothing lasting about them. Inside a lambda, only its own parameters and
//! variables narrow: the lambda may run later, when a variable from
//! outside has changed. This is Kotlin's rule; the fix is to copy the
//! value to a local first.

use std::collections::HashMap;

use bazz_syntax::ast::{
    BinaryOperator, Block, Expression, ExpressionKind, Statement, StatementKind, UnaryOperator,
};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::symbols::{SymbolId, SymbolKind};
use crate::types::Type;

use super::report::{a, Place};
use super::Checker;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Nullness {
    Null,
    NotNull,
}

/// What a condition tells: variables known null, or known not null.
pub(crate) type Facts = Vec<(SymbolId, Nullness)>;

impl Checker<'_> {
    /// Checks a condition, which must be a Bool, and returns the facts it
    /// gives when it is true and when it is false.
    pub(crate) fn condition(&mut self, condition: &Expression) -> (Facts, Facts) {
        let facts = match &condition.kind {
            ExpressionKind::Parenthesized(inner) => self.condition(inner),
            ExpressionKind::Unary {
                operator: UnaryOperator::Not,
                operand,
            } => {
                let (when_true, when_false) = self.condition(operand);
                (when_false, when_true)
            }
            // In `a && b`, `b` runs only when `a` is true, so it is checked
            // with what `a` tells; in `a || b`, with what `!a` tells.
            ExpressionKind::Binary {
                operator: operator @ (BinaryOperator::And | BinaryOperator::Or),
                left,
                right,
            } => {
                let (left_true, left_false) = self.condition(left);
                let before = self.known.clone();
                let and = *operator == BinaryOperator::And;
                self.apply(if and { &left_true } else { &left_false });
                let (right_true, right_false) = self.condition(right);
                self.known = before;
                match and {
                    true => (
                        [left_true, right_true].concat(),
                        common(&left_false, &right_false),
                    ),
                    false => (
                        common(&left_true, &right_true),
                        [left_false, right_false].concat(),
                    ),
                }
            }
            ExpressionKind::Binary {
                operator: operator @ (BinaryOperator::Equal | BinaryOperator::NotEqual),
                left,
                right,
            } => self.compare(*operator, left, right),
            ExpressionKind::Is { value, pattern } => self.is_test(value, pattern),
            _ => {
                let bool = self.common.bool;
                let ty = self.expression(condition, Some(bool));
                self.expect(ty, bool, condition, Place::Condition);
                return (Vec::new(), Vec::new());
            }
        };
        self.context
            .program
            .expression_types
            .insert((self.file, condition.span), self.common.bool);
        facts
    }

    /// `a == b` and `a != b`. The two sides must be comparable: one fits
    /// the other. Any value may be compared with `null`: one that is not
    /// nullable is simply never equal to it (spec chapter 3).
    fn compare(
        &mut self,
        operator: BinaryOperator,
        left: &Expression,
        right: &Expression,
    ) -> (Facts, Facts) {
        let (left_type, right_type) = self.operands(left, right);
        if self.no_value(left_type, left) || self.no_value(right_type, right) {
            return (Vec::new(), Vec::new());
        }
        let (left_shape, right_shape) = (self.get(left_type), self.get(right_type));
        let null_side = match (&left_shape, &right_shape) {
            (Type::Null, _) => Some((right, right_type)),
            (_, Type::Null) => Some((left, left_type)),
            _ => None,
        };
        if null_side.is_none()
            && !self.fits(left_type, right_type)
            && !self.fits(right_type, left_type)
        {
            let (left_shown, right_shown) = (self.show(left_type), self.show(right_type));
            let symbol = operator.as_str();
            self.report(
                Diagnostic::error(
                    "E0045",
                    format!(
                        "`{symbol}` cannot compare {} with {}",
                        a(&left_shown),
                        a(&right_shown)
                    ),
                    Span::new(left.span.start, right.span.end),
                    "these two can never be equal",
                )
                .with_help("compare values of the same type"),
            );
        }
        let Some((other, _)) = null_side else {
            return (Vec::new(), Vec::new());
        };
        let Some(symbol) = self.narrowable(other) else {
            return (Vec::new(), Vec::new());
        };
        let is_null = vec![(symbol, Nullness::Null)];
        let not_null = vec![(symbol, Nullness::NotNull)];
        match operator {
            BinaryOperator::Equal => (is_null, not_null),
            _ => (not_null, is_null),
        }
    }

    /// What `value is pattern` tells about `value`, when it is a variable
    /// that narrows: `x is null` that it is null when true and not null
    /// when false; any other pattern that it is not null when true. A
    /// type pattern does not change the variable's type: give the value a
    /// name, `x is Circle c`, to use it as a Circle (spec chapter 5).
    pub(crate) fn is_facts(&mut self, value: &Expression, is_null: bool) -> (Facts, Facts) {
        let Some(symbol) = self.narrowable(value) else {
            return (Vec::new(), Vec::new());
        };
        match is_null {
            true => (
                vec![(symbol, Nullness::Null)],
                vec![(symbol, Nullness::NotNull)],
            ),
            false => (vec![(symbol, Nullness::NotNull)], Vec::new()),
        }
    }

    /// The variable a check for null can narrow: a local variable or a
    /// parameter, written as a bare name, that nothing changes behind the
    /// checker's back.
    fn narrowable(&self, expression: &Expression) -> Option<SymbolId> {
        let ExpressionKind::Name = expression.kind else {
            return None;
        };
        let symbol = self.symbol_at(expression.span)?;
        let target = self.context.program.symbol(symbol);
        let local = matches!(target.kind, SymbolKind::Variable | SymbolKind::Parameter);
        let in_this_lambda = self.lambdas.last().is_none_or(|lambda| {
            target.site.is_some_and(|(file, span)| {
                file == self.file && lambda.start <= span.start && span.end <= lambda.end
            })
        });
        (local && in_this_lambda && !self.tables.unstable.contains(&symbol)).then_some(symbol)
    }

    pub(crate) fn apply(&mut self, facts: &Facts) {
        for &(symbol, nullness) in facts {
            self.known.insert(symbol, nullness);
        }
    }

    /// The type of a variable read here: its declared type, narrowed to
    /// `T` where it is known not to be null. A value guarded by the Error
    /// of a result may be read only where that Error is known null (E0037).
    pub(crate) fn read_variable(&mut self, symbol: SymbolId, span: Span) -> crate::types::TypeId {
        let ty = self.symbol_type(symbol);
        if let Some(guard) = self.tables.guards.get(&symbol).cloned() {
            let checked = guard
                .error
                .is_some_and(|error| self.known.get(&error) == Some(&Nullness::Null));
            if !checked {
                self.unchecked_value(symbol, span, &guard);
            }
        }
        match self.known.get(&symbol) {
            Some(Nullness::NotNull) => self.context.program.types.non_null(ty),
            _ => ty,
        }
    }

    /// E0037: `q` is read where `err` may hold an Error.
    fn unchecked_value(&mut self, symbol: SymbolId, span: Span, guard: &super::signatures::Guard) {
        let name = self.name_of(symbol).to_string();
        let statement = self.short(self.statement).unwrap_or("...").to_string();
        let (message, check) = match guard.error {
            Some(error) => {
                let error = self.name_of(error).to_string();
                (
                    format!("`{name}` is used before `{error}` is checked"),
                    format!("check first: `if {error} == null {{ {statement} }}`"),
                )
            }
            None => (
                format!("`{name}` is used, but the Error next to it was discarded"),
                "take the Error with a name, and check it first".to_string(),
            ),
        };
        let help = match &guard.fallback {
            Some(fallback) => format!("{check}, or take the value with `{fallback}`"),
            None => check,
        };
        self.report(
            Diagnostic::error(
                "E0037",
                message,
                span,
                format!("`{name}` means nothing if {} failed", guard.origin),
            )
            .with_help(help),
        );
    }

    /// The variable at `target` was just given a value of type `value`:
    /// what was known about it is replaced by what the value says. After
    /// `nick = "ana"`, `nick` is not null; after `nick = null`, it is.
    pub(crate) fn assigned(&mut self, target: &Expression, value: crate::types::TypeId) {
        let Some(symbol) = self.symbol_at(target.span) else {
            return;
        };
        self.known.remove(&symbol);
        if self.narrowable(target).is_none() {
            return;
        }
        match self.get(value) {
            Type::Null => {
                self.known.insert(symbol, Nullness::Null);
            }
            Type::Nullable(_) | Type::Unknown | Type::Parameter(_) => {}
            _ => {
                self.known.insert(symbol, Nullness::NotNull);
            }
        }
    }

    /// Forgets what is known about every variable assigned in `block`: a
    /// loop body runs again after it changed them.
    pub(crate) fn forget_assigned_in(&mut self, block: &Block) {
        let file = self.file;
        let resolutions = &self.context.program.resolutions;
        let mut assigned = Vec::new();
        super::unstable::assignments(&block.statements, false, &mut |target, _| {
            if let Some(&symbol) = resolutions.get(&(file, target.span)) {
                assigned.push(symbol);
            }
        });
        for symbol in assigned {
            self.known.remove(&symbol);
        }
    }
}

/// The facts both lists agree on.
pub(crate) fn common(left: &Facts, right: &Facts) -> Facts {
    left.iter()
        .filter(|fact| right.contains(fact))
        .copied()
        .collect()
}

/// What is known after two paths join: only what both agree on.
pub(crate) fn intersect(
    left: &HashMap<SymbolId, Nullness>,
    right: &HashMap<SymbolId, Nullness>,
) -> HashMap<SymbolId, Nullness> {
    left.iter()
        .filter(|&(symbol, nullness)| right.get(symbol) == Some(nullness))
        .map(|(&symbol, &nullness)| (symbol, nullness))
        .collect()
}

/// Does `block` always leave, with `return`, `break`, `continue` or
/// `throw`? Then the code after it runs only when its `if` was false.
pub(crate) fn leaves(block: &Block) -> bool {
    block.statements.last().is_some_and(statement_leaves)
}

pub(crate) fn statement_leaves(statement: &Statement) -> bool {
    match &statement.kind {
        StatementKind::Return(_)
        | StatementKind::Break
        | StatementKind::Continue
        | StatementKind::Throw(_) => true,
        StatementKind::Block(block) => leaves(block),
        StatementKind::If {
            then_block,
            else_branch: Some(else_branch),
            ..
        } => leaves(then_block) && statement_leaves(else_branch),
        // A `try` leaves when its block and every `catch` leave, or when
        // its `finally` does, since the `finally` always runs last.
        StatementKind::Try {
            body,
            catches,
            finally,
        } => {
            (leaves(body) && catches.iter().all(|catch| leaves(&catch.body)))
                || finally.as_ref().is_some_and(leaves)
        }
        _ => false,
    }
}
