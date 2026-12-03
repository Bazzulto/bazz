//! Which variables a lambda captures, found before anything is compiled.
//!
//! Entry point: `captured`.
//!
//! A variable lives in a slot of its call, and the slot is gone when the
//! call returns. A lambda can outlive that call: `MakeCounter` returns a
//! lambda that keeps adding to its `n`. So a variable a lambda uses, and
//! that is declared outside the lambda, lives in a *cell* on the heap
//! instead, which the slot and the closure both point at.
//!
//! The compiler must know this at the declaration, which comes before the
//! lambda in the code. So this pass looks at every lambda first: a name it
//! uses that it does not declare itself (a parameter, a `var`, a `for`
//! variable, a `catch` name) is captured. Symbols are unique per
//! declaration, so two variables called `i` never mix.

use std::collections::HashSet;

use bazz_check::symbols::{Program, SymbolId, SymbolKind};
use bazz_check::ParsedFile;
use bazz_syntax::ast::{
    Block, Expression, ExpressionKind, Item, LambdaBody, Member, Parameter, Pattern, PropertyBody,
    Statement, StatementKind, StringPart,
};
use bazz_syntax::span::Span;

/// The variables, parameters and block constants that some lambda captures.
pub(super) fn captured(program: &Program, files: &[ParsedFile]) -> HashSet<SymbolId> {
    let mut captured = HashSet::new();
    for (file, parsed) in files.iter().enumerate() {
        let mut everything = Names::default();
        for item in &parsed.ast.items {
            everything.item(item);
        }
        for lambda in everything.lambdas {
            let ExpressionKind::Lambda {
                parameters, body, ..
            } = &lambda.kind
            else {
                unreachable!("only lambdas are collected")
            };
            let mut inside = Names::default();
            inside.lambda(parameters, body);
            let symbol = |span: &Span| program.resolutions.get(&(file, *span)).copied();
            let declared: HashSet<SymbolId> = inside.declared.iter().filter_map(symbol).collect();
            captured.extend(
                inside
                    .used
                    .iter()
                    .filter_map(symbol)
                    .filter(|used| !declared.contains(used))
                    .filter(|&used| is_variable(program, used)),
            );
        }
    }
    captured
}

fn is_variable(program: &Program, symbol: SymbolId) -> bool {
    matches!(
        program.symbol(symbol).kind,
        SymbolKind::Variable | SymbolKind::Parameter | SymbolKind::Const
    )
}

/// The names a piece of code uses and declares, and the lambdas in it.
#[derive(Default)]
struct Names<'a> {
    used: Vec<Span>,
    declared: Vec<Span>,
    lambdas: Vec<&'a Expression>,
}

impl<'a> Names<'a> {
    fn item(&mut self, item: &'a Item) {
        match item {
            Item::Function(function) => self.function(&function.parameters, &function.body),
            Item::Class(class) => {
                for member in &class.members {
                    match member {
                        Member::Method(method) => self.function(&method.parameters, &method.body),
                        Member::Constructor(constructor) => {
                            self.parameters(&constructor.parameters);
                            self.block(&constructor.body);
                        }
                        Member::Field(field) => self.optional(field.value.as_ref()),
                        Member::Const(constant) => self.expression(&constant.value),
                        Member::Property(property) => self.property(&property.body),
                        Member::Indexer(indexer) => {
                            self.declared.push(indexer.parameter.name);
                            self.property(&indexer.body);
                        }
                    }
                }
            }
            Item::Interface(interface) => {
                for property in &interface.properties {
                    self.property(&property.body);
                }
            }
            Item::Enum(declaration) => {
                for value in &declaration.values {
                    self.optional(value.value.as_ref());
                }
                for method in &declaration.methods {
                    self.function(&method.parameters, &method.body);
                }
            }
            Item::Statement(statement) => self.statement(statement),
        }
    }

    fn function(&mut self, parameters: &'a [Parameter], body: &'a Option<Block>) {
        self.parameters(parameters);
        if let Some(body) = body {
            self.block(body);
        }
    }

    fn parameters(&mut self, parameters: &'a [Parameter]) {
        self.declared
            .extend(parameters.iter().map(|parameter| parameter.name));
    }

    fn property(&mut self, body: &'a PropertyBody) {
        match body {
            PropertyBody::Expression(value) => self.expression(value),
            PropertyBody::Accessors { get, set } => {
                for accessor in get.iter().chain(set) {
                    self.declared.push(accessor.keyword);
                    if let Some(block) = &accessor.body {
                        self.block(block);
                    }
                }
            }
        }
    }

    fn lambda(&mut self, parameters: &'a [Parameter], body: &'a LambdaBody) {
        self.parameters(parameters);
        match body {
            LambdaBody::Expression(value) => self.expression(value),
            LambdaBody::Block(block) => self.block(block),
        }
    }

    fn block(&mut self, block: &'a Block) {
        for statement in &block.statements {
            self.statement(statement);
        }
    }

    fn optional(&mut self, expression: Option<&'a Expression>) {
        if let Some(expression) = expression {
            self.expression(expression);
        }
    }

    fn statement(&mut self, statement: &'a Statement) {
        match &statement.kind {
            StatementKind::Var { names, value, .. } => {
                self.declared.extend(names);
                self.optional(value.as_ref());
            }
            StatementKind::Const(constant) => {
                self.declared.push(constant.name);
                self.expression(&constant.value);
            }
            StatementKind::Assign { target, value, .. } => {
                self.expression(target);
                self.expression(value);
            }
            StatementKind::Expression(expression) | StatementKind::Defer(expression) => {
                self.expression(expression)
            }
            StatementKind::If {
                condition,
                then_block,
                else_branch,
            } => {
                self.expression(condition);
                self.block(then_block);
                if let Some(otherwise) = else_branch {
                    self.statement(otherwise);
                }
            }
            StatementKind::While { condition, body } => {
                self.expression(condition);
                self.block(body);
            }
            StatementKind::For {
                index,
                variable,
                iterable,
                body,
            } => {
                self.declared.extend(index);
                self.declared.push(*variable);
                self.expression(iterable);
                self.block(body);
            }
            StatementKind::Return(values) => values.iter().for_each(|v| self.expression(v)),
            StatementKind::Throw(value) => self.optional(value.as_ref()),
            StatementKind::Try {
                body,
                catches,
                finally,
            } => {
                self.block(body);
                for catch in catches {
                    self.declared.push(catch.name);
                    self.block(&catch.body);
                }
                if let Some(finally) = finally {
                    self.block(finally);
                }
            }
            StatementKind::Block(block) => self.block(block),
            StatementKind::Break | StatementKind::Continue | StatementKind::Import(_) => {}
        }
    }

    fn expression(&mut self, expression: &'a Expression) {
        match &expression.kind {
            ExpressionKind::Name => self.used.push(expression.span),
            ExpressionKind::Lambda {
                parameters, body, ..
            } => {
                self.lambdas.push(expression);
                self.lambda(parameters, body);
            }
            ExpressionKind::String(parts) => {
                for part in parts {
                    if let StringPart::Interpolation(inner) = part {
                        self.expression(inner);
                    }
                }
            }
            ExpressionKind::Unary { operand, .. } => self.expression(operand),
            ExpressionKind::Binary { left, right, .. } => {
                self.expression(left);
                self.expression(right);
            }
            ExpressionKind::Call {
                callee, arguments, ..
            } => {
                self.expression(callee);
                arguments.iter().for_each(|a| self.expression(a));
            }
            ExpressionKind::Member { object, .. } => self.expression(object),
            ExpressionKind::Index { object, index } => {
                self.expression(object);
                self.expression(index);
            }
            ExpressionKind::List(items) | ExpressionKind::Tuple(items) => {
                items.iter().for_each(|item| self.expression(item))
            }
            ExpressionKind::New { arguments, .. } => {
                arguments.iter().for_each(|a| self.expression(a))
            }
            ExpressionKind::Initializer { fields, .. }
            | ExpressionKind::AnonymousObject(fields)
            | ExpressionKind::DynamicObject(fields) => fields
                .iter()
                .for_each(|field| self.expression(&field.value)),
            ExpressionKind::Parenthesized(inner) | ExpressionKind::Try(inner) => {
                self.expression(inner)
            }
            ExpressionKind::Switch { subject, arms } => {
                self.expression(subject);
                for arm in arms {
                    self.pattern(&arm.pattern);
                    if let Some(guard) = &arm.guard {
                        self.expression(guard);
                    }
                    self.expression(&arm.value);
                }
            }
            ExpressionKind::Is { value, pattern } => {
                self.expression(value);
                self.pattern(pattern);
            }
            ExpressionKind::Integer(_)
            | ExpressionKind::Float(_)
            | ExpressionKind::Char(_)
            | ExpressionKind::Bool(_)
            | ExpressionKind::Null
            | ExpressionKind::This
            | ExpressionKind::Base
            | ExpressionKind::TypeName(_)
            | ExpressionKind::Error => {}
        }
    }

    /// A pattern's binding is declared where it is; a constant is used.
    fn pattern(&mut self, pattern: &'a Pattern) {
        match pattern {
            Pattern::Value(value) => self.expression(value),
            Pattern::Type {
                binding: Some(name),
                ..
            } => self.declared.push(*name),
            Pattern::Type { binding: None, .. } | Pattern::Discard(_) => {}
        }
    }
}
