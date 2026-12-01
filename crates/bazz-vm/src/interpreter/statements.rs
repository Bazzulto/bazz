//! Statements: blocks, `var` and `const`, assignment, `if`, `while`,
//! `for`, `return`, `break`, `continue` and `defer`. `throw` and `try` are
//! in `exceptions.rs`.
//!
//! Entry points: `Interpreter::statement` and `Interpreter::statements`.
//!
//! A statement does not produce a value; it produces a `Flow`, which says
//! whether the code goes on to the next statement or jumps: out of a loop
//! (`Break`), to its next round (`Continue`), or out of the function
//! (`Return`). Each loop and each call looks at the flow and stops it
//! where it belongs, so a `break` deep inside two `if`s still leaves only
//! its own loop.

use bazz_syntax::ast::{
    AssignOperator, BinaryOperator, Expression, ExpressionKind, Statement, StatementKind,
};

use super::{Flow, Interpreter, Run};
use crate::object::Object;
use crate::value::Value;

impl<'a> Interpreter<'a> {
    /// Runs statements in order until one of them jumps.
    pub(crate) fn statements(&mut self, statements: &'a [Statement]) -> Run<Flow> {
        for statement in statements {
            match self.statement(statement)? {
                Flow::Normal => {}
                jump => return Ok(jump),
            }
        }
        Ok(Flow::Normal)
    }

    /// Runs one statement. The temporary values it made are dropped from
    /// the shadow stack when it ends, except the value it passes on.
    pub(crate) fn statement(&mut self, statement: &'a Statement) -> Run<Flow> {
        let height = self.stack.len();
        let flow = self.run_statement(statement);
        self.stack.truncate(height);
        // A value leaving the statement must outlive it: the result of a
        // `return`, the Error a `.Try()` carries to the call, or the Error
        // thrown.
        match &flow {
            Ok(Flow::Return(value)) | Err(super::Stop::Fail(value)) => {
                self.root(*value);
            }
            Err(super::Stop::Throw(thrown)) => {
                if let super::exceptions::Exception::Object(value) = thrown.error {
                    self.root(value);
                }
            }
            _ => {}
        }
        flow
    }

    fn run_statement(&mut self, statement: &'a Statement) -> Run<Flow> {
        match &statement.kind {
            StatementKind::Var { names, value, .. } => {
                let value = match value {
                    Some(value) => self.eval(value)?,
                    None => Value::Null,
                };
                if let [name] = names.as_slice() {
                    self.declare_named(*name, value);
                    return Ok(Flow::Normal);
                }
                // `var q, err = Divide(10, 2)`: take the tuple apart.
                let items = self.tuple_items(value);
                for (name, item) in names.iter().zip(items) {
                    self.declare_named(*name, item);
                }
            }
            StatementKind::Const(constant) => {
                let value = self.eval(&constant.value)?;
                self.declare_named(constant.name, value);
            }
            StatementKind::Assign {
                target,
                operator,
                value,
            } => self.assign(target, *operator, value)?,
            StatementKind::Expression(expression) => {
                self.eval(expression)?;
            }
            StatementKind::If {
                condition,
                then_block,
                else_branch,
            } => {
                if self.condition(condition)? {
                    return self.in_scope(|this| this.statements(&then_block.statements));
                }
                if let Some(otherwise) = else_branch {
                    return self.statement(otherwise);
                }
            }
            StatementKind::While { condition, body } => {
                while self.condition(condition)? {
                    let height = self.stack.len();
                    let flow = self.in_scope(|this| this.statements(&body.statements))?;
                    self.stack.truncate(height);
                    match flow {
                        Flow::Break => break,
                        Flow::Return(value) => return Ok(Flow::Return(value)),
                        Flow::Normal | Flow::Continue => {}
                    }
                }
            }
            StatementKind::For {
                index,
                variable,
                iterable,
                body,
            } => {
                let iterable = self.eval(iterable)?;
                let is_list = matches!(
                    iterable.handle().map(|handle| self.heap.get(handle)),
                    Some(Object::List { .. })
                );
                let mut position = 0;
                let mut flow = Flow::Normal;
                self.iterate(iterable, statement.span, |this, item| {
                    let round = this.in_scope(|this| {
                        match index {
                            // Over a List, the first name is the position.
                            Some(index) if is_list => {
                                this.declare_named(*index, Value::Int(position));
                                this.declare_named(*variable, item);
                            }
                            // Over anything else, the element is a pair.
                            Some(index) => {
                                let pair = this.tuple_items(item);
                                this.declare_named(*index, pair[0]);
                                this.declare_named(*variable, pair[1]);
                            }
                            None => this.declare_named(*variable, item),
                        }
                        this.statements(&body.statements)
                    })?;
                    position += 1;
                    match round {
                        Flow::Break => Ok(false),
                        Flow::Return(value) => {
                            flow = Flow::Return(value);
                            Ok(false)
                        }
                        Flow::Normal | Flow::Continue => Ok(true),
                    }
                })?;
                return Ok(flow);
            }
            StatementKind::Return(values) => {
                let result = self.frame().result;
                let value = match values.as_slice() {
                    [] => Value::Null,
                    [value] => self.eval(value)?,
                    many => {
                        let ty = result.expect("a function that returns several values");
                        let elements = match self.type_of(ty) {
                            bazz_check::types::Type::Tuple(elements) => elements.clone(),
                            _ => Vec::new(),
                        };
                        let mut items = Vec::new();
                        for (position, value) in many.iter().enumerate() {
                            let value = self.eval(value)?;
                            items.push(self.store(value, elements.get(position).copied()));
                        }
                        self.allocate(Object::Tuple { ty, items })
                    }
                };
                return Ok(Flow::Return(value));
            }
            StatementKind::Break => return Ok(Flow::Break),
            StatementKind::Continue => return Ok(Flow::Continue),
            StatementKind::Defer(call) => {
                if let Some(prepared) = self.prepare_call(call)? {
                    self.frame_mut().defers.push(prepared);
                }
            }
            StatementKind::Block(block) => {
                return self.in_scope(|this| this.statements(&block.statements))
            }
            StatementKind::Throw(value) => {
                return self.throw_statement(value.as_ref(), statement.span)
            }
            StatementKind::Try {
                body,
                catches,
                finally,
            } => return self.try_statement(body, catches, finally.as_ref()),
            StatementKind::Import(_) => {}
        }
        Ok(Flow::Normal)
    }

    /// Declares the variable named at `name`, unless it is `_`.
    fn declare_named(&mut self, name: bazz_syntax::span::Span, value: Value) {
        if self.text(name) == "_" {
            return;
        }
        let symbol = self.symbol_at(name).expect("a declared name has a symbol");
        let ty = self.program.symbol_types.get(&symbol).copied();
        let value = self.store(value, ty);
        self.declare(symbol, value);
    }

    fn condition(&mut self, condition: &'a Expression) -> Run<bool> {
        match self.eval(condition)? {
            Value::Bool(value) => Ok(value),
            _ => unreachable!("a condition is a Bool (E0043)"),
        }
    }

    /// `target = value`, or `target += value` and the others.
    fn assign(
        &mut self,
        target: &'a Expression,
        written: AssignOperator,
        value: &'a Expression,
    ) -> Run<()> {
        let operator = match written {
            AssignOperator::Assign => None,
            AssignOperator::Add => Some(BinaryOperator::Add),
            AssignOperator::Subtract => Some(BinaryOperator::Subtract),
            AssignOperator::Multiply => Some(BinaryOperator::Multiply),
            AssignOperator::Divide => Some(BinaryOperator::Divide),
        };
        // Work out the place first, once: in `xs[f()] += 1`, `f` runs once.
        let place = match &target.kind {
            ExpressionKind::Name if self.text(target.span) == "_" => {
                self.eval(value)?;
                return Ok(());
            }
            ExpressionKind::Name => Place::Name(target),
            ExpressionKind::Member { object, name } => {
                let receiver = match self.static_owner(object) {
                    Some(_) => None,
                    None => Some(self.eval(object)?),
                };
                Place::Member(receiver, *name)
            }
            ExpressionKind::Index { object, index } => {
                let object = self.eval(object)?;
                let index = self.eval(index)?;
                Place::Index(object, index)
            }
            ExpressionKind::Parenthesized(inner) => return self.assign(inner, written, value),
            _ => unreachable!("the checker allows names, members and indexes here (E0052)"),
        };
        let mut new = self.eval(value)?;
        if let Some(operator) = operator {
            let old = self.read_place(&place, target)?;
            new = self.binary_values(operator, old, new, target.span.merge(value.span))?;
        }
        self.write_place(place, new, target)
    }

    fn read_place(&mut self, place: &Place<'a>, target: &'a Expression) -> Run<Value> {
        match *place {
            Place::Name(name) => self.eval(name),
            Place::Member(receiver, name) => match self.symbol_at(name) {
                Some(member) => {
                    self.at = name;
                    self.read_member(receiver.unwrap_or(Value::Null), member)
                }
                None => Ok(self
                    .anonymous_field(receiver.expect("an anonymous object"), self.text(name))
                    .expect("a field of the anonymous type (E0016)")),
            },
            Place::Index(object, index) => self.index_value(object, index, target.span),
        }
    }

    fn write_place(&mut self, place: Place<'a>, value: Value, target: &'a Expression) -> Run<()> {
        match place {
            Place::Name(name) => {
                let symbol = self.symbol_at(name.span).expect("a resolved name");
                match self.program.symbol(symbol).kind {
                    bazz_check::symbols::SymbolKind::Field
                    | bazz_check::symbols::SymbolKind::Property => {
                        let this = (!self.is_static(symbol)).then(|| self.this());
                        self.write_member(this, symbol, value)
                    }
                    _ => {
                        let ty = self.program.symbol_types.get(&symbol).copied();
                        let value = self.store(value, ty);
                        self.set_variable(symbol, value);
                        Ok(())
                    }
                }
            }
            Place::Member(receiver, name) => match self.symbol_at(name) {
                Some(member) => self.write_member(receiver, member, value),
                None => {
                    let receiver = receiver.expect("an anonymous object");
                    self.set_anonymous_field(receiver, self.text(name), value);
                    Ok(())
                }
            },
            Place::Index(object, index) => self.set_index(object, index, value, target.span),
        }
    }
}

/// Where an assignment stores its value.
enum Place<'a> {
    Name(&'a Expression),
    /// `object.name`; no object for a static member.
    Member(Option<Value>, bazz_syntax::span::Span),
    Index(Value, Value),
}
