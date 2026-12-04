//! The loop that runs the instructions, and how an exception finds its
//! handler.
//!
//! Entry points: `Machine::execute`, which runs frames until the entry
//! frame it started with returns; `Machine::step`, one instruction;
//! `Machine::unwind`, an exception leaving frames until a handler takes it.
//! docs/06-vm.md explains the loop and unwinding with diagrams.
//!
//! # Fetch, decode, run
//!
//! The loop is the heart of every virtual machine, and it is short: take
//! the instruction at `pc` of the running frame, move `pc` past it, and do
//! what it says. A jump sets `pc`; a call pushes a frame, so the next turn
//! of the loop runs the callee's first instruction; `Return` pops one, so
//! the next turn goes on in the caller.
//!
//! # Unwinding
//!
//! A `try` pushes a *handler*: where its `catch` code starts, and how high
//! the stack was. An instruction that fails gives a `Stop::Throw`. The loop
//! then looks at the innermost handler: if it belongs to the running frame,
//! the stack goes back to its height, the exception goes *in flight* and
//! the frame jumps to the handler's code. If not, the frame is finished
//! (its deferred calls run) and the same question is asked of the caller.
//! An entry frame that the exception leaves hands it back to the Rust code
//! that called it, which passes it on with `?`. Unwinding drops what a
//! frame's `After` was waiting to do: an object half built, a `Map` half
//! done.

use std::rc::Rc;

use bazz_check::types::{Number, Type};
use bazz_syntax::ast::BinaryOperator;

use super::bytecode::{CallInfo, CallTarget, Capture, Op, Piece};
use super::calls::{Prepared, Target};
use super::exceptions::Exception;
use super::{After, Call, Handler, Machine, Reply, Run, Stop, Thrown};
use crate::object::Object;
use crate::value::Value;

/// What the loop does after an instruction.
pub(crate) enum Next {
    /// The next instruction of the running frame (which a call or a jump
    /// may have changed).
    Go,
    /// The running frame returns this value.
    Return(Value),
}

impl<'a> Machine<'a> {
    /// Runs instructions until the entry frame at the top when it starts
    /// returns, and gives its result, or the exception that left it.
    pub(crate) fn execute(&mut self) -> Run<Value> {
        // Three copies of the loop: the one a program always runs has no
        // debugger code in it (`debug.rs`, "Zero cost when not debugging").
        // The third counts instructions, for the code the debugger runs
        // itself (`debug/evaluation.rs`); only a stopped debugger has any.
        match (self.debugger.is_some(), self.fuelled) {
            (true, _) => self.run_loop::<true, false>(),
            (false, true) => self.run_loop::<false, true>(),
            (false, false) => self.run_loop::<false, false>(),
        }
    }

    fn run_loop<const DEBUG: bool, const FUEL: bool>(&mut self) -> Run<Value> {
        let code = Rc::clone(&self.code);
        loop {
            if DEBUG {
                self.debug_instruction();
            }
            if FUEL {
                self.spend_fuel();
            }
            // A signal came: the safe point where its handler runs (spec
            // chapter 23). One relaxed load per instruction.
            if crate::signal::pending() {
                if let Err(Stop::Throw(thrown)) = self.deliver_signal() {
                    if let Some(done) = self.unwind(thrown) {
                        return done;
                    }
                    continue;
                }
            }
            let frame = self.frames.last_mut().expect("code runs inside a frame");
            let unit = &code.units[frame.unit];
            let pc = frame.pc;
            frame.pc += 1;
            let base = frame.base;
            self.at = unit.spans[pc];
            let done = match self.step(&unit.ops[pc], base) {
                Ok(Next::Go) => continue,
                Ok(Next::Return(value)) => self.leave(Ok(value)),
                Err(Stop::Throw(thrown)) => {
                    if DEBUG {
                        self.debug_exception(&thrown);
                    }
                    self.unwind(thrown)
                }
            };
            if let Some(done) = done {
                return done;
            }
        }
    }

    /// Ends the running frame, and does what its `After` says with the
    /// result (`calls.rs`, `resume`). What the call gives in the end goes
    /// on its caller's stack, or, for an entry frame, back to the Rust code
    /// waiting for it. A deferred call that throws, or a next step that
    /// does, turns the return into unwinding.
    fn leave(&mut self, outcome: Result<Value, Box<Thrown>>) -> Option<Run<Value>> {
        let (outcome, frame) = self.finish(outcome);
        // A plain call's return first: most returns are one.
        if let (Ok(value), After::Give, false) = (&outcome, &frame.after, frame.entry) {
            self.stack.push(*value);
            return None;
        }
        let (entry, height) = (frame.entry, frame.return_height);
        let outcome = outcome
            .map_err(Stop::Throw)
            .and_then(|value| self.resume(frame.after, value, entry, height));
        match (outcome, entry) {
            (Ok(None), _) => None,
            (Ok(Some(value)), true) => Some(Ok(value)),
            (Ok(Some(value)), false) => {
                self.stack.push(value);
                None
            }
            (Err(stop), true) => Some(Err(stop)),
            (Err(Stop::Throw(thrown)), false) => self.unwind(thrown),
        }
    }

    /// Finds a handler for `thrown`, leaving frames on the way (see the top
    /// of this file). `None` when a handler took it and the loop goes on;
    /// the exception when it left the entry frame.
    fn unwind(&mut self, mut thrown: Box<Thrown>) -> Option<Run<Value>> {
        loop {
            let running = self.frames.len() - 1;
            if let Some(handler) = self.handlers.pop_if(|handler| handler.frame == running) {
                self.stack.truncate(handler.height);
                self.caught.truncate(handler.caught);
                self.in_flight.truncate(handler.in_flight);
                self.in_flight.push(*thrown);
                self.frame_mut().pc = handler.target;
                return None;
            }
            let (outcome, frame) = self.finish(Err(thrown));
            let Err(next) = outcome else {
                unreachable!("a frame left by an exception ends with an exception")
            };
            if frame.entry {
                return Some(Err(Stop::Throw(next)));
            }
            thrown = next;
        }
    }

    /// Cuts the stack back to `from` and pushes `value`: how an instruction
    /// that took the operands from `from` up leaves its result. Whatever
    /// Rust code rooted meanwhile goes too.
    fn replace(&mut self, from: usize, value: Value) {
        self.stack.truncate(from);
        self.stack.push(value);
    }

    /// `replace`, for an instruction whose Rust code may give Bazz code to
    /// run: then its frame is pushed, and what the call gives lands at
    /// `from` when it returns. The operands are already in the `Call`.
    fn answer(&mut self, from: usize, reply: Reply) {
        match reply {
            Reply::Value(value) => self.replace(from, value),
            Reply::Call(call) => {
                self.stack.truncate(from);
                self.enter(call, false, from);
            }
        }
    }

    /// `answer`, for an assignment, which leaves nothing on the stack: a
    /// `set` that runs is `After::Nothing`.
    fn answer_nothing(&mut self, from: usize, reply: Reply) {
        self.stack.truncate(from);
        if let Reply::Call(call) = reply {
            self.enter(call, false, from);
        }
    }

    fn top(&self) -> Value {
        *self.stack.last().expect("an operand on the stack")
    }

    fn pop(&mut self) -> Value {
        self.stack.pop().expect("an operand on the stack")
    }

    fn jump(&mut self, target: usize) {
        self.frame_mut().pc = target;
    }

    /// Runs one instruction of the frame whose slots start at `base`.
    fn step(&mut self, op: &Op, base: usize) -> Run<Next> {
        let height = self.stack.len();
        match op {
            // ----- Values -----
            Op::Push(value) => self.stack.push(*value),
            &Op::Integer(value, ty) => {
                let value = match self.type_of(self.concrete(ty)) {
                    Type::Sized(number) if number != Number::Float32 => Value::Sized(number, value),
                    _ => Value::Int(value as i64),
                };
                self.stack.push(value);
            }
            &Op::TypeValue(ty) => self.stack.push(Value::Type(self.concrete(ty))),
            Op::BoundType(parameter) => {
                // `typeof(T)`: the type argument of the running generic
                // code, or `T` itself where nothing binds it.
                let named = self.index.named_types[parameter];
                let bound = self.bound_type(*parameter).unwrap_or(named);
                self.stack.push(Value::Type(bound));
            }

            // ----- The stack itself -----
            Op::Pop => {
                self.pop();
            }
            Op::Dup => self.stack.push(self.top()),
            Op::Swap => self.stack.swap(height - 1, height - 2),
            &Op::Pick(depth) => self.stack.push(self.stack[height - 1 - depth]),

            // ----- Variables -----
            &Op::GetLocal(slot) => self.stack.push(self.stack[base + slot]),
            &Op::SetLocal(slot) => self.stack[base + slot] = self.pop(),
            &Op::NewCell(slot) => {
                let cell = self.allocate(Object::Cell(self.top()));
                self.stack.truncate(height - 1);
                self.stack[base + slot] = cell;
            }
            &Op::GetCell(slot) => self.stack.push(self.cell(self.stack[base + slot])),
            &Op::SetCell(slot) => {
                let value = self.pop();
                self.set_cell(self.stack[base + slot], value);
            }
            &Op::GetCapture(position) => {
                let cell = self.captured(position);
                self.stack.push(self.cell(cell));
            }
            &Op::SetCapture(position) => {
                let value = self.pop();
                self.set_cell(self.captured(position), value);
            }
            &Op::GetGlobal(global) => self.stack.push(self.globals[global]),
            &Op::SetGlobal(global) => self.globals[global] = self.pop(),
            Op::This => self.stack.push(self.this()),
            &Op::Store(store) => {
                let value = self.store_as(self.top(), store);
                self.replace(height - 1, value);
            }
            &Op::Coerce(ty) => {
                if let Value::Int(_) | Value::Float(_) = self.top() {
                    let value = self.coerce(self.top(), self.concrete(ty));
                    self.replace(height - 1, value);
                }
            }

            // ----- Members -----
            &Op::Constant(symbol) => {
                let value = self.constant(symbol)?;
                self.replace(height, value);
            }
            &Op::StaticField(symbol) => {
                let value = self.static_field(symbol)?;
                self.replace(height, value);
            }
            &Op::StaticProperty(symbol) => {
                let reply = self.get_property(None, symbol)?;
                self.answer(height, reply);
            }
            &Op::ReadMember(symbol) => {
                let reply = self.read_member(self.top(), symbol)?;
                self.answer(height - 1, reply);
            }
            Op::Member(info) => {
                let reply = self.member(self.top(), info)?;
                self.answer(height - 1, reply);
            }
            Op::BaseMember(info) => {
                let reply = self.base_member(info)?;
                self.answer(height, reply);
            }
            Op::StaticMember(info, owner) => {
                let reply = self.static_member(info, *owner)?;
                self.answer(height, reply);
            }
            &Op::WriteMember { member, receiver } => {
                let from = height - 1 - usize::from(receiver);
                let object = receiver.then(|| self.stack[from]);
                let reply = self.write_member(object, member, self.top())?;
                self.answer_nothing(from, reply);
            }
            Op::AnonymousField(name) => {
                let value = self
                    .anonymous_field(self.top(), name)
                    .expect("a field of the anonymous type (E0016)");
                self.replace(height - 1, value);
            }
            Op::SetAnonymousField(name) => {
                let receiver = self.stack[height - 2];
                self.set_anonymous_field(receiver, name, self.top());
                self.stack.truncate(height - 2);
            }
            &Op::Index(span) => {
                let (object, index) = (self.stack[height - 2], self.top());
                let reply = self.index_value(object, index, span)?;
                self.answer(height - 2, reply);
            }
            &Op::SetIndex(span) => {
                let (object, index) = (self.stack[height - 3], self.stack[height - 2]);
                let reply = self.set_index(object, index, self.top(), span)?;
                self.answer_nothing(height - 3, reply);
            }

            // ----- Operators -----
            Op::Not => match self.pop() {
                Value::Bool(value) => self.stack.push(Value::Bool(!value)),
                _ => unreachable!("`!` applies to a Bool (E0045)"),
            },
            &Op::Negate(span) => match super::numbers::negate(self.top()) {
                Ok(value) => self.replace(height - 1, value),
                Err(fault) => return self.throw_fault(fault, span),
            },
            &Op::Binary(operator, span) => {
                let (left, right) = (self.stack[height - 2], self.top());
                let negate = match operator {
                    BinaryOperator::Equal => Some(false),
                    BinaryOperator::NotEqual => Some(true),
                    _ => None,
                };
                if let Some(call) = negate.and_then(|negate| self.equals_call(left, right, negate))
                {
                    self.at = span;
                    self.answer(height - 2, call);
                    return Ok(Next::Go);
                }
                let value = self.binary_values(operator, left, right, span)?;
                self.replace(height - 2, value);
            }
            &Op::Equals(span) => {
                let (value, pattern) = (self.stack[height - 2], self.top());
                if let Some(call) = self.equals_call(value, pattern, false) {
                    self.at = span;
                    self.answer(height - 2, call);
                    return Ok(Next::Go);
                }
                let equal = self.equals(value, pattern, span)?;
                self.replace(height - 2, Value::Bool(equal));
            }
            &Op::NoArm(span) => {
                let shown = self.show(self.top(), span)?;
                return self.throw_fault(super::faults::no_arm(&shown), span);
            }
            &Op::IsType(ty) => {
                let value = self.pop();
                let matches = self.is_instance(value, ty);
                self.stack.push(Value::Bool(matches));
            }
            Op::DynamicType => {
                let value = self.pop();
                let ty = self.dynamic_type(value);
                self.stack.push(Value::Type(ty));
            }

            // ----- Making values -----
            &Op::ToText(span) => {
                let value = self.top();
                // An override of `ToString`, as in `"{node}"`, runs in the
                // loop: a `ToString` that shows the next node recurses
                // like any method.
                let method = self
                    .class_of(value)
                    .and_then(|class| self.user_method(class, "ToString", 0));
                if let Some(method) = method {
                    self.at = span;
                    let unit = self.function_unit(method);
                    self.answer(
                        height - 1,
                        Call::of(unit, Some(value), Vec::new(), After::Give),
                    );
                } else if !matches!(self.heap_object(value), Some(Object::String(_))) {
                    let text = self.text_of(value, span)?;
                    let text = self.new_string(text);
                    self.replace(height - 1, text);
                }
            }
            Op::Concat(pieces) => {
                let parts = pieces
                    .iter()
                    .filter(|piece| matches!(piece, Piece::Value))
                    .count();
                let from = height - parts;
                let mut text = String::new();
                let mut next = from;
                for piece in pieces.iter() {
                    match piece {
                        Piece::Text(part) => self.push_text(&mut text, part),
                        Piece::Value => {
                            self.push_text(&mut text, self.string(self.stack[next]));
                            next += 1;
                        }
                    }
                }
                let text = self.new_string(text);
                self.replace(from, text);
            }
            &Op::MakeList(count, ty) => {
                let items = self.stack[height - count..].to_vec();
                let ty = self.concrete(ty);
                let list = self.allocate(Object::List { ty, items });
                self.replace(height - count, list);
            }
            &Op::MakeTuple(count, ty) => {
                let items = self.stack[height - count..].to_vec();
                let ty = self.concrete(ty);
                let tuple = self.allocate(Object::Tuple { ty, items });
                self.replace(height - count, tuple);
            }
            &Op::MakeAnonymous(count, ty) => {
                let fields = self.stack[height - count..].to_vec();
                let ty = self.concrete(ty);
                let object = self.allocate(Object::Anonymous { ty, fields });
                self.replace(height - count, object);
            }
            &Op::MakeReturnTuple(count) => {
                let items = self.stack[height - count..].to_vec();
                let ty = self
                    .frame()
                    .result
                    .expect("a function that returns several values");
                let tuple = self.allocate(Object::Tuple { ty, items });
                self.replace(height - count, tuple);
            }
            &Op::TupleItem(position) => {
                let item = self.tuple_items(self.top())[position];
                self.replace(height - 1, item);
            }
            &Op::Closure(unit, ty) => {
                let closure = self.closure(unit, ty, base);
                self.replace(height, closure);
            }
            Op::New(info) => {
                let from = height - info.arguments;
                let values = self.stack[from..].to_vec();
                let reply = self.new_object(info, values)?;
                self.answer(from, reply);
            }
            &Op::Initializer(ty) => {
                let written = self.concrete(ty);
                let Type::Class { symbol, .. } = self.type_of(written) else {
                    unreachable!("an initializer makes an object of a class or struct")
                };
                let reply = self.construct(symbol, written, None, Vec::new())?;
                self.answer(height, reply);
            }

            // ----- Jumps -----
            &Op::Jump(target) => self.jump(target),
            &Op::JumpIfFalse(target) => match self.pop() {
                Value::Bool(true) => {}
                Value::Bool(false) => self.jump(target),
                _ => unreachable!("a condition is a Bool (E0043)"),
            },
            &Op::JumpIfFalseOrPop(target) => match self.top() {
                Value::Bool(false) => self.jump(target),
                _ => {
                    self.pop();
                }
            },
            &Op::JumpIfTrueOrPop(target) => match self.top() {
                Value::Bool(true) => self.jump(target),
                _ => {
                    self.pop();
                }
            },
            &Op::IterStart { slot, span } => {
                let (walker, position) = self.iteration_start(self.top(), span)?;
                self.stack[base + slot] = walker;
                self.stack[base + slot + 1] = position;
                self.stack.truncate(height - 1);
            }
            &Op::IterNext {
                slot,
                exit,
                pair,
                span,
            } => {
                let (walker, position) = (self.stack[base + slot], self.stack[base + slot + 1]);
                let next = self.iteration_next(walker, position, span)?;
                self.stack.truncate(height);
                let (Some(item), Value::Int(position)) = (next, position) else {
                    self.jump(exit);
                    return Ok(Next::Go);
                };
                self.stack[base + slot + 1] = Value::Int(position + 1);
                self.stack.push(item);
                if pair {
                    // `for k, v in ...`: the element goes under, the first
                    // name's value on top, since it is declared first.
                    let first = match self.is_list(walker) {
                        true => Value::Int(position),
                        false => {
                            let parts = self.tuple_items(item);
                            *self.stack.last_mut().expect("the element") = parts[1];
                            parts[0]
                        }
                    };
                    self.stack.push(first);
                }
            }

            // ----- Calls -----
            Op::Call(info) => return self.call(info),
            Op::Return => return Ok(Next::Return(self.pop())),

            // ----- Exceptions -----
            &Op::PushHandler(target) => self.handlers.push(Handler {
                frame: self.frames.len() - 1,
                target,
                height,
                caught: self.caught.len(),
                in_flight: self.in_flight.len(),
            }),
            Op::PopHandler => {
                self.handlers.pop();
            }
            &Op::Throw(span) => return self.throw_value(self.top(), span),
            Op::ThrowCaught => {
                let thrown = self
                    .caught
                    .last()
                    .cloned()
                    .expect("the checker allows `throw` alone only inside `catch` (E0072)");
                return Err(Stop::Throw(Box::new(thrown)));
            }
            &Op::CatchTest { ty, otherwise } => {
                let class = self.in_flight_class();
                if !self.catches(ty, class) {
                    self.jump(otherwise);
                }
            }
            Op::Catch => {
                let mut thrown = self
                    .in_flight
                    .last()
                    .cloned()
                    .expect("an exception in flight");
                let error = self.materialize(&thrown.error);
                self.in_flight.pop();
                thrown.error = Exception::Object(error);
                self.caught.push(thrown);
                self.replace(height, error);
            }
            Op::PopCaught => {
                self.caught.pop();
            }
            Op::Rethrow => {
                let thrown = self.in_flight.pop().expect("an exception in flight");
                return Err(Stop::Throw(Box::new(thrown)));
            }
            &Op::TryValue { ty, inner } => {
                let result = self.try_value(ty, inner, self.top());
                self.replace(height - 1, result);
            }
            &Op::TryError(ty) => {
                let result = self.try_error(ty);
                self.replace(height, result);
            }
        }
        Ok(Next::Go)
    }

    /// The object behind a value, when it is one.
    fn heap_object(&self, value: Value) -> Option<&Object> {
        value.handle().map(|handle| self.heap.get(handle))
    }

    // ----- Cells and closures -----

    fn cell(&self, cell: Value) -> Value {
        match self.heap_object(cell) {
            Some(Object::Cell(value)) => *value,
            _ => unreachable!("a captured variable lives in a cell"),
        }
    }

    fn set_cell(&mut self, cell: Value, value: Value) {
        match self.heap.get_mut(cell.handle().expect("a cell")) {
            Object::Cell(inner) => *inner = value,
            _ => unreachable!("a captured variable lives in a cell"),
        }
    }

    /// The cell the running closure captured at `position`.
    fn captured(&self, position: usize) -> Value {
        let closure = self
            .frame()
            .closure
            .expect("a lambda runs with its closure");
        match self.heap.get(closure) {
            Object::Closure { captures, .. } => captures[position],
            _ => unreachable!("a frame's closure is a closure"),
        }
    }

    /// A closure of `unit`, made in the frame whose slots start at `base`.
    fn closure(&mut self, unit: usize, ty: bazz_check::types::TypeId, base: usize) -> Value {
        let code = Rc::clone(&self.code);
        let captures = code.units[unit]
            .captures
            .iter()
            .map(|capture| match *capture {
                Capture::Local(slot) => self.stack[base + slot],
                Capture::Capture(position) => self.captured(position),
            })
            .collect();
        let frame = self.frame();
        let (this, types) = (frame.this, frame.types.clone());
        let ty = self.concrete(ty);
        self.allocate(Object::Closure {
            unit,
            ty,
            captures,
            this,
            types,
        })
    }

    // ----- Calls -----

    /// The `Call` instruction: works out what is called from the operands,
    /// gathers the arguments, and runs the call, or keeps it in the frame
    /// for `defer`.
    fn call(&mut self, info: &CallInfo) -> Run<Next> {
        let operands = info.target.operands();
        let start = self.stack.len() - info.arguments - operands;
        let receiver = (operands == 1).then(|| self.stack[start]);
        let values = self.stack[start + operands..].to_vec();
        let native = |machine: &Self, owner, receiver| Target::Native {
            owner,
            receiver,
            name: info.name.clone(),
            ty: machine.concrete(info.ty),
        };
        let function = |machine: &Self, symbol, this| Target::Function {
            symbol,
            this,
            types: machine.call_types(symbol, info.type_arguments.as_ref()),
        };
        let target = match info.target {
            CallTarget::Function(symbol) => function(self, symbol, None),
            CallTarget::Method(symbol) => {
                let receiver = receiver.expect("a receiver");
                let symbol = self.dispatch(receiver, symbol);
                match self.index.functions.contains_key(&symbol) {
                    true => function(self, symbol, Some(receiver)),
                    // A method of a library interface, such as
                    // `GetEnumerator` on a List seen as an IEnumerable.
                    false => native(self, None, Some(receiver)),
                }
            }
            CallTarget::BaseMethod(symbol) => function(self, symbol, receiver),
            CallTarget::StaticOf(owner, member) => {
                let owner = self.owner(owner);
                match self.static_of(owner, member) {
                    Some(symbol) => function(self, symbol, None),
                    // `T.Parse` with `T = Int`: the library's own `Int.Parse`.
                    None => native(self, Some(owner), None),
                }
            }
            CallTarget::Value => Target::Value(receiver.expect("a callee")),
            CallTarget::Native(owner) => {
                let owner = owner.map(|owner| self.owner(owner));
                native(self, owner, receiver)
            }
            CallTarget::AnonymousOrNative => {
                let receiver = receiver.expect("a receiver");
                match self.anonymous_field(receiver, &info.name) {
                    Some(value) => Target::Value(value),
                    None => native(self, None, Some(receiver)),
                }
            }
            CallTarget::Base { class, constructor } => Target::Base {
                class,
                constructor,
                this: self.this(),
            },
        };
        // `params` collects first, from the signature the call resolved to.
        let arguments = self.collect_params(&target, info, values);
        // A method of a class of the library has no code: Rust runs it.
        let target = match target {
            Target::Function { symbol, this, .. } if self.index.natives.contains(&symbol) => {
                let member = self.program.symbol(symbol);
                Target::Native {
                    owner: member.parent,
                    receiver: this,
                    name: member.name.clone().into(),
                    ty: self.concrete(info.ty),
                }
            }
            target => target,
        };
        let prepared = Prepared {
            target,
            arguments,
            site: info.site,
        };
        self.stack.truncate(start);
        if info.deferred {
            self.frame_mut().defers.push(prepared);
            return Ok(Next::Go);
        }
        self.begin(prepared, start)
    }

    /// Runs a prepared call made by an instruction: Bazz code gets a frame
    /// of its own in this same loop; the library runs in Rust, and its
    /// result, or the first call of a `Walk`, lands at `start`.
    fn begin(&mut self, prepared: Prepared, start: usize) -> Run<Next> {
        // A call of a function of the program first: most calls are one.
        if let Target::Function {
            symbol,
            this,
            types,
        } = prepared.target
        {
            self.at = prepared.site;
            let call = Call {
                unit: self.function_unit(symbol),
                this,
                arguments: prepared.arguments,
                types,
                closure: None,
                after: After::Give,
            };
            self.enter(call, false, start);
            return Ok(Next::Go);
        }
        let reply = self.reply_of(prepared)?;
        self.answer(start, reply);
        Ok(Next::Go)
    }

    /// The call of an override of `Equals` that `left == right` runs, if
    /// there is one: `left` is an object of a class that overrides it and
    /// `right` is an object (spec chapter 3, "Equality"). `negate` for
    /// `!=`.
    fn equals_call(&self, left: Value, right: Value, negate: bool) -> Option<Reply> {
        let (Value::Object(_), Value::Object(_)) = (left, right) else {
            return None;
        };
        let class = self.class_of(left)?;
        let method = self.user_method(class, "Equals", 1)?;
        let unit = self.function_unit(method);
        Some(Call::of(
            unit,
            Some(left),
            vec![right],
            After::Truth { negate },
        ))
    }
}
