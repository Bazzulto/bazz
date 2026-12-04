//! Statements to instructions: blocks, `var` and `const`, assignment,
//! `if`, `while`, `for`, `return`, `break`, `continue`, `defer`, `throw`
//! and `try`.
//!
//! Entry point: `Compiler::statement`.
//!
//! A statement leaves the value stack as it found it: whatever its
//! expressions push, it stores or pops. That is what lets a `break` be a
//! plain jump.
//!
//! # Leaving a block early
//!
//! A `break`, `continue` or `return` can leave blocks that must be cleaned
//! up on the way: a `try` body has a handler to pop, a `catch` has an
//! exception it holds, a `try` with `finally` has code that must run. The
//! compiler keeps those open in `Builder::scopes`, and a jump writes the
//! clean-up of every scope it leaves, innermost first, before the jump
//! itself. A `finally` is copied to each way out of its `try`: the normal
//! end, every jump out, and the paths of an exception.

use bazz_check::symbols::SymbolKind;
use bazz_syntax::ast::{
    AssignOperator, BinaryOperator, Block, Catch, Expression, ExpressionKind, Statement,
    StatementKind,
};
use bazz_syntax::span::Span;

use super::{Compiler, Scope};
use crate::value::Value;
use crate::vm::bytecode::{Op, StoreAs};

impl<'a, 'i> Compiler<'a, 'i> {
    pub(super) fn statements(&mut self, statements: &'a [Statement]) {
        for statement in statements {
            self.statement(statement);
        }
    }

    /// A block: its variables are its own.
    fn block(&mut self, block: &'a Block) {
        let scope = self.open_scope();
        self.builder().depth += 1;
        self.statements(&block.statements);
        self.builder().depth -= 1;
        self.close_scope(scope);
    }

    pub(super) fn statement(&mut self, statement: &'a Statement) {
        if !matches!(statement.kind, StatementKind::Block(_)) {
            self.statement_start(statement.span);
        }
        match &statement.kind {
            StatementKind::Var { names, value, .. } => {
                match value {
                    Some(value) => self.expression(value),
                    None => {
                        self.emit(Op::Push(Value::Null));
                    }
                }
                if let [name] = names.as_slice() {
                    return self.declare_named(*name);
                }
                // `var q, err = try Divide(10, 2)`: take the tuple apart.
                let tuple = self.temporary(1);
                self.emit(Op::SetLocal(tuple));
                for (position, &name) in names.iter().enumerate() {
                    if self.text(name) == "_" {
                        continue;
                    }
                    self.emit(Op::GetLocal(tuple));
                    self.emit(Op::TupleItem(position));
                    self.declare_named(name);
                }
            }
            StatementKind::Const(constant) => {
                self.expression(&constant.value);
                let symbol = self.symbol_at(constant.name);
                match symbol.is_some_and(|symbol| self.index.constants.contains(&symbol)) {
                    // A constant of the top level is read through
                    // `Op::Constant`, which computes it once.
                    true => {
                        self.emit(Op::Pop);
                    }
                    false => self.declare_named(constant.name),
                }
            }
            StatementKind::Assign {
                target,
                operator,
                value,
            } => self.assign(target, *operator, value),
            StatementKind::Expression(expression) => {
                self.expression(expression);
                self.emit(Op::Pop);
            }
            StatementKind::If {
                condition,
                then_block,
                else_branch,
            } => {
                self.expression(condition);
                let otherwise = self.emit(Op::JumpIfFalse(0));
                self.block(then_block);
                match else_branch {
                    Some(else_branch) => {
                        let end = self.emit(Op::Jump(0));
                        self.patch(otherwise);
                        self.statement(else_branch);
                        self.patch(end);
                    }
                    None => self.patch(otherwise),
                }
            }
            StatementKind::While { condition, body } => {
                let top = self.here();
                self.expression(condition);
                let exit = self.emit(Op::JumpIfFalse(0));
                self.loop_body(top, |compiler| compiler.block(body));
                self.emit(Op::Jump(top));
                self.patch(exit);
                self.end_loop();
            }
            StatementKind::For {
                index,
                variable,
                iterable,
                body,
            } => {
                self.expression(iterable);
                let slot = self.temporary(2);
                let span = statement.span;
                self.emit(Op::IterStart { slot, span });
                let top = self.here();
                let exit = self.emit(Op::IterNext {
                    slot,
                    exit: 0,
                    pair: index.is_some(),
                    span,
                });
                // Each round is a block of its own: its variables are new
                // each time, which a closure made in the round sees.
                self.loop_body(top, |compiler| {
                    let scope = compiler.open_scope();
                    compiler.builder().depth += 1;
                    if let Some(index) = index {
                        compiler.declare_named(*index);
                    }
                    compiler.declare_named(*variable);
                    compiler.statements(&body.statements);
                    compiler.builder().depth -= 1;
                    compiler.close_scope(scope);
                });
                self.emit(Op::Jump(top));
                self.patch(exit);
                self.end_loop();
            }
            StatementKind::Return(values) => {
                match values.as_slice() {
                    [] => {
                        self.emit(Op::Push(Value::Null));
                    }
                    [value] => self.expression(value),
                    many => {
                        let elements =
                            self.builder()
                                .result
                                .and_then(|result| match self.type_of(result) {
                                    bazz_check::types::Type::Tuple(elements) => Some(elements),
                                    _ => None,
                                });
                        for (position, value) in many.iter().enumerate() {
                            self.expression(value);
                            let element = elements.and_then(|e| e.get(position).copied());
                            if self.stores(element) {
                                self.emit(Op::Store(StoreAs::ReturnItem(position)));
                            }
                        }
                        self.emit(Op::MakeReturnTuple(many.len()));
                    }
                }
                self.leave_scopes(None);
                self.emit(Op::Return);
            }
            StatementKind::Break => {
                let target = self.innermost_loop();
                self.leave_scopes(Some(target));
                let jump = self.emit(Op::Jump(0));
                if let Scope::Loop { breaks, .. } = &mut self.builder().scopes[target] {
                    breaks.push(jump);
                }
            }
            StatementKind::Continue => {
                let target = self.innermost_loop();
                self.leave_scopes(Some(target));
                let Scope::Loop { top, .. } = self.builder().scopes[target] else {
                    unreachable!("the innermost loop")
                };
                self.emit(Op::Jump(top));
            }
            StatementKind::Defer(call) => self.call(call, true),
            StatementKind::Block(block) => self.block(block),
            StatementKind::Throw(Some(value)) => {
                self.expression(value);
                self.emit(Op::Throw(statement.span));
            }
            StatementKind::Throw(None) => {
                self.emit(Op::ThrowCaught);
            }
            StatementKind::Try {
                body,
                catches,
                finally,
            } => self.try_statement(body, catches, finally.as_ref()),
            StatementKind::Import(_) => {}
        }
    }

    /// Stores the value on top in the variable declared at `name`, or
    /// drops it for `_`.
    fn declare_named(&mut self, name: Span) {
        if self.text(name) == "_" {
            self.emit(Op::Pop);
            return;
        }
        let symbol = self.symbol_at(name).expect("a declared name has a symbol");
        let ty = self.program.symbol_types.get(&symbol).copied();
        if self.stores(ty) {
            self.emit(Op::Store(StoreAs::Declared(ty)));
        }
        self.define(symbol);
    }

    // ----- Loops -----

    /// Compiles the body of a loop whose `continue` goes to `top`.
    fn loop_body(&mut self, top: usize, body: impl FnOnce(&mut Self)) {
        self.builder().scopes.push(Scope::Loop {
            top,
            breaks: Vec::new(),
        });
        body(self);
    }

    /// Ends the innermost loop: its `break`s jump here.
    fn end_loop(&mut self) {
        let Some(Scope::Loop { breaks, .. }) = self.builder().scopes.pop() else {
            unreachable!("a loop is the innermost scope at its end")
        };
        for jump in breaks {
            self.patch(jump);
        }
    }

    fn innermost_loop(&mut self) -> usize {
        self.builder()
            .scopes
            .iter()
            .rposition(|scope| matches!(scope, Scope::Loop { .. }))
            .expect("the checker allows `break` and `continue` only in a loop (E0074)")
    }

    /// Writes the clean-up of every scope a jump leaves, innermost first:
    /// down to the loop at `until`, or all of them for a `return`.
    fn leave_scopes(&mut self, until: Option<usize>) {
        let mut position = self.builder().scopes.len();
        while position > until.map_or(0, |loop_scope| loop_scope + 1) {
            position -= 1;
            match self.builder().scopes[position] {
                Scope::Loop { .. } => {}
                Scope::Handler => {
                    self.emit(Op::PopHandler);
                }
                Scope::Caught => {
                    self.emit(Op::PopCaught);
                }
                Scope::Finally(block) => {
                    // The copy runs outside its `try`: what is open
                    // inside the `try` is not open around its `finally`.
                    let inside = self.builder().scopes.split_off(position);
                    self.block(block);
                    self.builder().scopes.extend(inside);
                }
            }
        }
    }

    // ----- try -----

    /// `try { ... } catch (e: T) { ... } finally { ... }`.
    ///
    /// The body runs with a handler. An exception lands at the `catch`
    /// tests: the first `catch` whose type it is, or derives from, takes
    /// it; if none does, the `finally` runs and the exception goes on.
    /// A `catch` of a `try` with `finally` runs with a handler of its own,
    /// so an exception thrown inside it still runs the `finally`. The
    /// `finally` also runs at the end of the body and of each `catch`, and
    /// on every jump out (`leave_scopes`).
    fn try_statement(&mut self, body: &'a Block, catches: &'a [Catch], finally: Option<&'a Block>) {
        if let Some(finally) = finally {
            self.builder().scopes.push(Scope::Finally(finally));
        }
        let mut ends = Vec::new();
        let handler = self.emit(Op::PushHandler(0));
        self.builder().scopes.push(Scope::Handler);
        self.block(body);
        self.builder().scopes.pop();
        self.emit(Op::PopHandler);
        self.finally(finally);
        ends.push(self.emit(Op::Jump(0)));
        self.patch(handler);
        let mut failed = Vec::new();
        for catch in catches {
            let ty = self.written(catch.ty.span);
            let test = self.emit(Op::CatchTest { ty, otherwise: 0 });
            if finally.is_some() {
                failed.push(self.emit(Op::PushHandler(0)));
                self.builder().scopes.push(Scope::Handler);
            }
            self.emit(Op::Catch);
            self.builder().depth += 1;
            match self.text(catch.name) {
                "_" => {
                    self.emit(Op::Pop);
                }
                _ => {
                    let symbol = self
                        .symbol_at(catch.name)
                        .expect("a catch name has a symbol");
                    self.define(symbol);
                }
            }
            self.builder().scopes.push(Scope::Caught);
            self.statements(&catch.body.statements);
            self.builder().scopes.pop();
            self.builder().depth -= 1;
            if finally.is_some() {
                self.builder().scopes.pop();
                self.emit(Op::PopHandler);
            }
            self.emit(Op::PopCaught);
            self.finally(finally);
            ends.push(self.emit(Op::Jump(0)));
            self.patch(test);
        }
        // No `catch` fits: the `finally` runs, and the exception goes on.
        self.finally(finally);
        self.emit(Op::Rethrow);
        if !failed.is_empty() {
            // A `catch` threw: the same.
            for handler in failed {
                self.patch(handler);
            }
            self.finally(finally);
            self.emit(Op::Rethrow);
        }
        if finally.is_some() {
            self.builder().scopes.pop();
        }
        for end in ends {
            self.patch(end);
        }
    }

    /// A copy of the `finally` block, if there is one, compiled as code
    /// after its `try`.
    fn finally(&mut self, finally: Option<&'a Block>) {
        let Some(block) = finally else {
            return;
        };
        let scope = self.builder().scopes.pop();
        debug_assert!(matches!(scope, Some(Scope::Finally(_))));
        self.block(block);
        self.builder().scopes.extend(scope);
    }

    // ----- Assignment -----

    /// `target = value`, or `target += value` and the others. The place is
    /// worked out first, once: in `xs[f()] += 1`, `f` runs once. Then the
    /// value; then, for `+=`, the old value is read and combined.
    fn assign(&mut self, target: &'a Expression, written: AssignOperator, value: &'a Expression) {
        let operator = match written {
            AssignOperator::Assign => None,
            AssignOperator::Add => Some(BinaryOperator::Add),
            AssignOperator::Subtract => Some(BinaryOperator::Subtract),
            AssignOperator::Multiply => Some(BinaryOperator::Multiply),
            AssignOperator::Divide => Some(BinaryOperator::Divide),
        };
        let combined = target.span.merge(value.span);
        match &target.kind {
            ExpressionKind::Name if self.text(target.span) == "_" => {
                self.expression(value);
                self.emit(Op::Pop);
            }
            ExpressionKind::Name => {
                let symbol = self.symbol_at(target.span).expect("a resolved name");
                self.expression(value);
                if let Some(operator) = operator {
                    self.expression(target);
                    self.emit(Op::Swap);
                    self.emit(Op::Binary(operator, combined));
                }
                match self.kind(symbol) {
                    SymbolKind::Field | SymbolKind::Property => {
                        let receiver = !self.index.is_static(self.program, symbol);
                        if receiver {
                            self.emit(Op::This);
                            self.emit(Op::Swap);
                        }
                        self.emit(Op::WriteMember {
                            member: symbol,
                            receiver,
                        });
                    }
                    _ => {
                        let ty = self.program.symbol_types.get(&symbol).copied();
                        if self.stores(ty) {
                            self.emit(Op::Store(StoreAs::Declared(ty)));
                        }
                        self.write_variable(symbol);
                    }
                }
            }
            ExpressionKind::Member { object, name } => {
                let receiver = self.static_owner(object).is_none();
                if receiver {
                    self.expression(object);
                }
                self.expression(value);
                let member = self.symbol_at(*name);
                if let Some(operator) = operator {
                    match member {
                        Some(member) => {
                            match receiver {
                                true => self.emit(Op::Pick(1)),
                                false => self.emit(Op::Push(Value::Null)),
                            };
                            self.set_at(*name);
                            self.emit(Op::ReadMember(member));
                        }
                        None => {
                            self.emit(Op::Pick(1));
                            self.emit(Op::AnonymousField(self.text(*name).into()));
                        }
                    }
                    self.emit(Op::Swap);
                    self.emit(Op::Binary(operator, combined));
                }
                match member {
                    Some(member) => self.emit(Op::WriteMember { member, receiver }),
                    None => self.emit(Op::SetAnonymousField(self.text(*name).into())),
                };
            }
            ExpressionKind::Index { object, index } => {
                self.expression(object);
                self.expression(index);
                self.expression(value);
                if let Some(operator) = operator {
                    self.emit(Op::Pick(2));
                    self.emit(Op::Pick(2));
                    self.emit(Op::Index(target.span));
                    self.emit(Op::Swap);
                    self.emit(Op::Binary(operator, combined));
                }
                self.emit(Op::SetIndex(target.span));
            }
            ExpressionKind::Parenthesized(inner) => self.assign(inner, written, value),
            _ => unreachable!("the checker allows names, members and indexes here (E0052)"),
        }
    }
}
