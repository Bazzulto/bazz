//! Calls: entering and leaving frames, virtual dispatch, and the calls
//! Rust code makes into Bazz code.
//!
//! Entry points: `Machine::enter` and `Machine::finish`, the two ends of
//! every frame; `Machine::run_unit`, which runs a unit and waits for it;
//! `Machine::invoke`, which runs a `Prepared` call; `Machine::dispatch`,
//! virtual dispatch.
//!
//! # Two ways in
//!
//! The `Call` instruction of Bazz code calling Bazz code pushes a frame and
//! goes on in the same loop (`run.rs`): no Rust function calls another, so
//! a deep recursion in Bazz is a long `Vec` of frames, not a deep Rust
//! stack. Rust code calls Bazz code too: `Map` calls its lambda, reading a
//! property runs its getter, `new` runs the constructors. That code calls
//! `run_unit`, which pushes an *entry* frame and runs a loop of its own
//! until that frame returns.
//!
//! # Prepared calls
//!
//! A call first works out *what* it calls and gathers its arguments (the
//! `Call` instruction builds a `Prepared`), then runs it. Most calls do
//! both at once. `defer` is why they are apart: `defer file.Close()`
//! evaluates `file` when the `defer` line runs, and calls `Close` when the
//! function returns (spec chapter 5, "defer"). A deferred call is a
//! `Prepared` waiting in its frame.
//!
//! # Virtual dispatch
//!
//! The checker resolved `s.Area()` to the `Area` of `Shape`, the static
//! type of `s`. The object in `s` may be a `Circle`, which overrides it.
//! `dispatch` starts at the object's own class and walks up its bases to
//! the first method with that name and the same parameter types.

use std::rc::Rc;

use bazz_check::symbols::SymbolId;
use bazz_check::types::{Type, TypeId};
use bazz_syntax::span::Span;

use super::bytecode::CallInfo;
use super::exceptions::{Exception, STACK_FULL};
use super::{Frame, Machine, Run, Stop, Thrown};
use crate::heap::Handle;
use crate::object::Object;
use crate::value::Value;

/// A call whose callee and arguments are evaluated, ready to run.
pub(crate) struct Prepared {
    pub(crate) target: Target,
    pub(crate) arguments: Vec<Value>,
    /// Where the call is written: the name called, for a stack trace.
    pub(crate) site: Span,
}

pub(crate) enum Target {
    /// A function or method of the program, with its object, and the
    /// type arguments of a generic one.
    Function {
        symbol: SymbolId,
        this: Option<Value>,
        types: Vec<(SymbolId, TypeId)>,
    },
    /// A function value: a closure, a function, a bound method.
    Value(Value),
    /// A member of the library, by its name in the source.
    Native {
        /// The type before the dot of a static call: `Console`, `Color`.
        owner: Option<SymbolId>,
        receiver: Option<Value>,
        name: Box<str>,
        /// The type of the whole call, for the Lists and tuples it makes.
        ty: TypeId,
    },
    /// `base(...)` in a constructor.
    Base {
        class: SymbolId,
        constructor: Option<usize>,
        this: Value,
    },
}

/// What a function value runs.
pub(crate) enum Callee {
    /// Compiled code: a function, a lambda, a method bound to its object.
    Unit {
        unit: usize,
        this: Option<Value>,
        types: Vec<(SymbolId, TypeId)>,
        closure: Option<Handle>,
    },
    /// A function of the library taken as a value.
    Native {
        owner: Option<SymbolId>,
        receiver: Option<Value>,
        name: String,
        result: TypeId,
    },
}

impl Prepared {
    /// The handles a waiting deferred call holds, for the collector.
    pub(crate) fn trace(&self, found: &mut Vec<Handle>) {
        let values = self.arguments.iter().copied().chain(match self.target {
            Target::Function { this, .. } => this,
            Target::Value(value) => Some(value),
            Target::Native { receiver, .. } => receiver,
            Target::Base { this, .. } => Some(this),
        });
        found.extend(values.filter_map(Value::handle));
    }
}

impl<'a> Machine<'a> {
    // ----- Frames -----

    /// Starts running `unit_id` as a call: a new frame, whose slots start
    /// above the arguments, with each parameter stored in its slot. The
    /// caller is calling from `self.at`, which its frame keeps for a stack
    /// trace.
    ///
    /// `entry` says whether Rust code waits for the frame (`run_unit`).
    /// `return_height` is where the value stack is cut back to when the
    /// frame ends.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn enter(
        &mut self,
        unit_id: usize,
        this: Option<Value>,
        arguments: Vec<Value>,
        mut types: Vec<(SymbolId, TypeId)>,
        closure: Option<Handle>,
        entry: bool,
        return_height: usize,
    ) {
        let caller_at = self.at;
        if let Some(caller) = self.frames.last_mut() {
            caller.site = caller_at;
        }
        self.check_stack();
        // The frames and values live in `Vec`s, not on the Rust stack, but
        // they are held to the same budget as the stack the system allows
        // a thread: a recursion that never ends fills it, a fatal error.
        let used = (self.frames.len() + 1) * std::mem::size_of::<Frame>()
            + self.stack.len() * std::mem::size_of::<Value>();
        if used > self.stack_limit {
            self.fatal(STACK_FULL);
        }
        let code = Rc::clone(&self.code);
        let unit = &code.units[unit_id];
        // The arguments stay on the stack, where the collector sees them,
        // until each is in its slot.
        self.stack.extend(arguments.iter().copied());
        if let (Some(this), Some(class)) = (this, unit.class) {
            types.extend(self.class_type_arguments(this, class));
        }
        let base = self.stack.len();
        self.stack.resize(base + unit.slots, Value::Null);
        self.frames.push(Frame {
            code: unit.code,
            site: caller_at,
            caller_at,
            file: unit.file,
            class: unit.class,
            result: None,
            defers: Vec::new(),
            unit: unit_id,
            pc: 0,
            base,
            return_height,
            this,
            closure,
            types,
            entry,
            handlers: self.handlers.len(),
            caught: self.caught.len(),
            in_flight: self.in_flight.len(),
        });
        // Inside the call, a `T` means the type argument of this call.
        let result = unit.result.map(|result| self.concrete(result));
        self.frame_mut().result = result;
        for (parameter, argument) in unit.parameters.iter().zip(arguments) {
            let value = match parameter.store {
                Some(ty) => self.store(argument, ty.map(|ty| self.concrete(ty))),
                None => argument,
            };
            let value = match parameter.boxed {
                true => self.allocate(Object::Cell(value)),
                false => value,
            };
            self.stack[base + parameter.slot] = value;
        }
        self.stack.truncate(base + unit.slots);
    }

    /// Ends the running frame with `outcome`: the result, converted to the
    /// declared type, or the exception going out. This is where the
    /// deferred calls run, last deferred first, whether the body returned
    /// or an exception is passing through (spec chapter 5, "defer"). A
    /// deferred call that throws replaces the exception going on, and the
    /// other deferred calls still run.
    ///
    /// Gives back the outcome, and whether Rust code was waiting for it.
    pub(crate) fn finish(
        &mut self,
        mut outcome: Result<Value, Box<Thrown>>,
    ) -> (Result<Value, Box<Thrown>>, bool) {
        let frame = self.frame();
        let coerces = self.code.units[frame.unit].coerces_result;
        if let (Ok(value), Some(result), true) = (&mut outcome, frame.result, coerces) {
            *value = self.coerce(*value, result);
        }
        let frame = self.frame();
        let (handlers, caught, in_flight) = (frame.handlers, frame.caught, frame.in_flight);
        self.handlers.truncate(handlers);
        self.caught.truncate(caught);
        self.in_flight.truncate(in_flight);
        while let Some(deferred) = self.frame_mut().defers.pop() {
            // What the call gives back, or the exception going on, must
            // outlive the deferred call, which may collect.
            let height = self.stack.len();
            let flying = self.in_flight.len();
            let returning = match outcome {
                Ok(value) => Some(self.root(value)),
                Err(thrown) => {
                    self.in_flight.push(*thrown);
                    None
                }
            };
            let finished = self.invoke(deferred);
            self.stack.truncate(height);
            let carried = match returning {
                Some(_) => None,
                None => {
                    self.in_flight.truncate(flying + 1);
                    self.in_flight.pop()
                }
            };
            outcome = match (finished, returning, carried) {
                (Err(Stop::Throw(thrown)), _, _) => Err(thrown),
                (Ok(_), Some(value), _) => Ok(value),
                (Ok(_), None, carried) => Err(Box::new(carried.expect("the exception going on"))),
            };
        }
        let frame = self.frames.pop().expect("a frame to finish");
        self.stack.truncate(frame.return_height);
        self.at = frame.caller_at;
        (outcome, frame.entry)
    }

    /// Runs `unit` as a call and waits for its result: how Rust code calls
    /// Bazz code. The result, or the Error thrown, is rooted, like any
    /// value Rust code holds.
    pub(crate) fn run_unit(
        &mut self,
        unit: usize,
        this: Option<Value>,
        arguments: Vec<Value>,
        types: Vec<(SymbolId, TypeId)>,
        closure: Option<Handle>,
    ) -> Run<Value> {
        let height = self.stack.len();
        self.enter(unit, this, arguments, types, closure, true, height);
        match self.execute() {
            Ok(value) => Ok(self.root(value)),
            Err(Stop::Throw(thrown)) => {
                if let Exception::Object(value) = thrown.error {
                    self.root(value);
                }
                Err(Stop::Throw(thrown))
            }
        }
    }

    /// The compiled code of a function or method.
    pub(crate) fn function_unit(&self, symbol: SymbolId) -> usize {
        *self
            .code
            .functions
            .get(&symbol)
            .expect("dispatch never picks a method without a body")
    }

    // ----- Calls from Rust -----

    /// Runs a prepared call and waits for it: a deferred call, or a call of
    /// the library or of `base(...)`.
    pub(crate) fn invoke(&mut self, prepared: Prepared) -> Run<Value> {
        let mut roots = Vec::new();
        prepared.trace(&mut roots);
        self.stack.extend(roots.into_iter().map(Value::Object));
        let Prepared {
            target,
            arguments,
            site,
        } = prepared;
        self.at = site;
        match target {
            Target::Function {
                symbol,
                this,
                types,
            } => self.call_function(symbol, this, arguments, types),
            Target::Value(callee) => self.call_value(callee, arguments),
            Target::Native {
                owner,
                receiver,
                name,
                ty,
            } => self.native(owner, receiver, &name, site, ty, arguments),
            Target::Base {
                class,
                constructor,
                this,
            } => {
                // `base(message)` of a class derived from `Error` or one of
                // its built-in classes: the Error part gets its message.
                if !self.index.classes.contains_key(&class) {
                    let message = self.string(arguments[0]).to_string();
                    let error = self.allocate(Object::Error {
                        class: None,
                        message,
                        inner: Value::Null,
                    });
                    self.set_field(this, self.program.error_class(), error);
                    if let Some(derived) = self.frame().class {
                        self.initialize_fields(derived, this)?;
                    }
                    return Ok(Value::Null);
                }
                // The base class is built completely, then the fields of
                // the class whose constructor called `base(...)` get their
                // initial values (spec chapter 6).
                self.run_constructor(class, constructor, this, arguments)?;
                if let Some(derived) = self.frame().class {
                    self.initialize_fields(derived, this)?;
                }
                Ok(Value::Null)
            }
        }
    }

    /// Calls a function or method of the program and waits for it.
    pub(crate) fn call_function(
        &mut self,
        symbol: SymbolId,
        this: Option<Value>,
        arguments: Vec<Value>,
        types: Vec<(SymbolId, TypeId)>,
    ) -> Run<Value> {
        let unit = self.function_unit(symbol);
        self.run_unit(unit, this, arguments, types, None)
    }

    /// Calls a function value and waits for it: a closure, a function, a
    /// bound method, or a function of the library.
    pub(crate) fn call_value(&mut self, callee: Value, arguments: Vec<Value>) -> Run<Value> {
        match self.callee(callee) {
            Callee::Unit {
                unit,
                this,
                types,
                closure,
            } => self.run_unit(unit, this, arguments, types, closure),
            Callee::Native {
                owner,
                receiver,
                name,
                result,
            } => self.native(owner, receiver, &name, self.at, result, arguments),
        }
    }

    /// What calling a function value runs.
    pub(crate) fn callee(&self, callee: Value) -> Callee {
        let handle = match callee {
            Value::Function(symbol) => {
                return Callee::Unit {
                    unit: self.function_unit(symbol),
                    this: None,
                    types: Vec::new(),
                    closure: None,
                }
            }
            Value::Object(handle) => handle,
            _ => unreachable!("the checker only calls function values"),
        };
        match self.heap.get(handle) {
            Object::Closure {
                unit, this, types, ..
            } => Callee::Unit {
                unit: *unit,
                this: *this,
                types: types.clone(),
                closure: Some(handle),
            },
            &Object::Bound { receiver, method } => Callee::Unit {
                unit: self.function_unit(self.dispatch(receiver, method)),
                this: Some(receiver),
                types: Vec::new(),
                closure: None,
            },
            Object::Native {
                owner,
                receiver,
                name,
                result,
            } => Callee::Native {
                owner: *owner,
                receiver: *receiver,
                name: name.clone(),
                result: *result,
            },
            _ => unreachable!("the checker only calls function values"),
        }
    }

    // ----- Preparing a call -----

    /// The type arguments of a call of a generic function or method, as
    /// the checker inferred them, with the running ones filled in.
    pub(crate) fn call_types(
        &self,
        symbol: SymbolId,
        arguments: Option<&Vec<TypeId>>,
    ) -> Vec<(SymbolId, TypeId)> {
        let Some(arguments) = arguments else {
            return Vec::new();
        };
        let parameters = &self.program.signatures[&symbol].type_parameters;
        parameters
            .iter()
            .zip(arguments)
            .map(|(&parameter, &argument)| (parameter, self.concrete(argument)))
            .collect()
    }

    /// The arguments as the callee takes them. A `params` parameter
    /// collects the arguments left over into a new List, unless one List
    /// of exactly its type is passed in its place (spec chapter 4). The
    /// library's `Format` takes them flat, so a List passed whole is
    /// spread out for it.
    pub(crate) fn collect_params(
        &mut self,
        target: &Target,
        call: &CallInfo,
        mut values: Vec<Value>,
    ) -> Vec<Value> {
        let (fixed, list) = match target {
            Target::Function { symbol, .. } => match self.program.signatures.get(symbol) {
                Some(signature) if signature.params => (
                    signature.parameters.len() - 1,
                    *signature.parameters.last().expect("a params parameter"),
                ),
                _ => return values,
            },
            Target::Base {
                class, constructor, ..
            } => match self.constructor_params(*class, *constructor) {
                Some(found) => found,
                None => return values,
            },
            Target::Native { receiver, name, .. } if &**name == "Format" => {
                let fixed = usize::from(receiver.is_none());
                let passed_whole = values.len() == fixed + 1
                    && call.last_argument.is_some_and(|last| {
                        let ty = self.concrete(last);
                        matches!(self.type_of(ty), Type::List(element) if self.type_of(element) == Type::Object)
                    });
                if passed_whole {
                    let list = values.pop().expect("the List passed whole");
                    let items = self.list_items(list);
                    values.extend(items);
                }
                return values;
            }
            _ => return values,
        };
        self.collect_rest(fixed, list, call.last_argument, values)
    }

    /// The arguments after the first `fixed`, collected into a List of
    /// type `list`, unless one List of exactly that type is passed alone
    /// (`last` is the type of the last argument).
    pub(crate) fn collect_rest(
        &mut self,
        fixed: usize,
        list: TypeId,
        last: Option<TypeId>,
        mut values: Vec<Value>,
    ) -> Vec<Value> {
        let list = self.concrete(list);
        let passed_whole =
            values.len() == fixed + 1 && last.is_some_and(|last| self.concrete(last) == list);
        if passed_whole {
            return values;
        }
        let rest = values.split_off(fixed);
        let collected = self.allocate(Object::List {
            ty: list,
            items: rest,
        });
        values.push(collected);
        values
    }

    // ----- Dispatch -----

    /// The method, or property, that `member` means on `receiver`: its
    /// own class's, or the nearest base class's, with the same name and
    /// parameter types (see the top of this file).
    pub(crate) fn dispatch(&self, receiver: Value, member: SymbolId) -> SymbolId {
        if self.is_static(member) {
            return member;
        }
        let Some(class) = self.class_of(receiver) else {
            return member;
        };
        self.index.find_in_class(self.program, class, member)
    }

    /// What a static `member` reached through `owner` runs: see
    /// `Index::static_of`.
    pub(crate) fn static_of(&self, owner: SymbolId, member: SymbolId) -> Option<SymbolId> {
        self.index.static_of(self.program, owner, member)
    }
}
