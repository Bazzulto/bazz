//! Which variables may change behind the checker's back, found by walking
//! the syntax tree for assignments before any body is checked.
//!
//! Entry points: `unstable_variables`, and `assignments`, which
//! `narrowing.rs` also uses to find what a loop body assigns.
//!
//! A check for `null` narrows a variable only while nothing else can
//! change it. Two kinds of assignment can happen out of the checker's
//! sight: one inside a lambda, which runs whenever the lambda is called,
//! and one to a variable of the script from inside a function or a class,
//! which runs whenever that code is called. A variable assigned in either
//! way is *unstable*: a check says nothing lasting about it.

use std::collections::HashSet;

use bazz_syntax::ast::{
    Expression, ExpressionKind, Item, LambdaBody, Member, Statement, StatementKind, StringPart,
};

use crate::symbols::SymbolId;
use crate::{Context, ParsedFile};

/// The variables that may change behind the checker's back: assigned in
/// a lambda, or, for a variable of the script, in a function or a class.
pub(crate) fn unstable_variables(files: &[ParsedFile], context: &Context) -> HashSet<SymbolId> {
    let mut unstable = HashSet::new();
    for (file, parsed) in files.iter().enumerate() {
        let resolutions = &context.program.resolutions;
        // Inside a declaration, an assignment in a lambda is unstable, and
        // so is one to a variable of the script.
        let mut mark = |target: &Expression, in_lambda: bool| {
            if let Some(&symbol) = resolutions.get(&(file, target.span)) {
                let script = context.script_variables.values().any(|&id| id == symbol);
                if in_lambda || script {
                    unstable.insert(symbol);
                }
            }
        };
        for item in &parsed.ast.items {
            match item {
                Item::Statement(statement) => assignments(
                    std::slice::from_ref(statement),
                    false,
                    &mut |target, in_lambda| {
                        if in_lambda {
                            mark(target, true)
                        }
                    },
                ),
                Item::Function(function) => {
                    if let Some(body) = &function.body {
                        assignments(&body.statements, false, &mut mark);
                    }
                }
                Item::Class(class) => {
                    for member in &class.members {
                        let body = match member {
                            Member::Method(method) => method.body.as_ref(),
                            Member::Constructor(constructor) => Some(&constructor.body),
                            _ => None,
                        };
                        if let Some(body) = body {
                            assignments(&body.statements, false, &mut mark);
                        }
                    }
                }
                Item::Interface(_) => {}
            }
        }
    }
    unstable
}

/// Calls `visit` with the target of every assignment in `list`, and
/// whether it is inside a lambda.
pub(crate) fn assignments(
    list: &[Statement],
    in_lambda: bool,
    visit: &mut dyn FnMut(&Expression, bool),
) {
    for statement in list {
        match &statement.kind {
            StatementKind::Var { value, .. } => {
                if let Some(value) = value {
                    expression(value, visit);
                }
            }
            StatementKind::Const(constant) => expression(&constant.value, visit),
            StatementKind::Assign { target, value, .. } => {
                visit(target, in_lambda);
                expression(value, visit);
            }
            StatementKind::Expression(value) | StatementKind::Defer(value) => {
                expression(value, visit)
            }
            StatementKind::If {
                condition,
                then_block,
                else_branch,
            } => {
                expression(condition, visit);
                assignments(&then_block.statements, in_lambda, visit);
                if let Some(else_branch) = else_branch {
                    assignments(std::slice::from_ref(else_branch), in_lambda, visit);
                }
            }
            StatementKind::While { condition, body } => {
                expression(condition, visit);
                assignments(&body.statements, in_lambda, visit);
            }
            StatementKind::For { iterable, body, .. } => {
                expression(iterable, visit);
                assignments(&body.statements, in_lambda, visit);
            }
            StatementKind::Return(values) => {
                for value in values {
                    expression(value, visit);
                }
            }
            StatementKind::Block(block) => assignments(&block.statements, in_lambda, visit),
            StatementKind::Break | StatementKind::Continue | StatementKind::Import(_) => {}
        }
    }
}

/// The lambdas inside an expression: the only place an expression can
/// hold an assignment, so every assignment found here is in a lambda.
fn expression(value: &Expression, visit: &mut dyn FnMut(&Expression, bool)) {
    let each = |list: &[Expression], visit: &mut dyn FnMut(&Expression, bool)| {
        for item in list {
            expression(item, visit);
        }
    };
    match &value.kind {
        ExpressionKind::Lambda { body, .. } => match body {
            LambdaBody::Expression(body) => expression(body, visit),
            LambdaBody::Block(block) => assignments(&block.statements, true, visit),
        },
        ExpressionKind::String(parts) => {
            for part in parts {
                if let StringPart::Interpolation(inner) = part {
                    expression(inner, visit);
                }
            }
        }
        ExpressionKind::Unary { operand, .. } => expression(operand, visit),
        ExpressionKind::Binary { left, right, .. } => {
            expression(left, visit);
            expression(right, visit);
        }
        ExpressionKind::Call {
            callee, arguments, ..
        } => {
            expression(callee, visit);
            each(arguments, visit);
        }
        ExpressionKind::Member { object, .. } => expression(object, visit),
        ExpressionKind::Index { object, index } => {
            expression(object, visit);
            expression(index, visit);
        }
        ExpressionKind::List(items) | ExpressionKind::Tuple(items) => each(items, visit),
        ExpressionKind::New { arguments, .. } => each(arguments, visit),
        ExpressionKind::AnonymousObject(fields) | ExpressionKind::DynamicObject(fields) => {
            for field in fields {
                expression(&field.value, visit);
            }
        }
        ExpressionKind::Parenthesized(inner) => expression(inner, visit),
        _ => {}
    }
}
