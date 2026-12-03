//! Calls: entering and leaving frames, what happens when a frame returns,
//! virtual dispatch, and the calls Rust code makes into Bazz code.
//!
//! Entry points: `Machine::enter` and `Machine::finish`, the two ends of
//! every frame; `Machine::resume`, what a frame's `After` does with its
//! result; `Machine::wait`, which runs Bazz code and waits for it;
//! `Machine::invoke`, which runs a `Prepared` call; `Machine::dispatch`,
//! virtual dispatch.
//!
//! # One loop for every call
//!
//! The `Call` instruction of Bazz code calling Bazz code pushes a frame and
//! goes on in the same loop (`run.rs`): no Rust function calls another, so
//! a deep recursion in Bazz is a long `Vec` of frames, not a deep Rust
//! stack.
//!
//! Much Bazz code runs without a `Call` instruction: reading a property
//! runs its `get`, `new` runs constructors and initial values, `Map` calls
//! its lambda back, `"{node}"` runs an override of `ToString`. The Rust
//! code behind those instructions does not run that code itself. It gives
//! back a `Reply`: a value at once, or a `Call` for the loop to push. A
//! frame pushed that way says, in its `After`, what happens when it
//! returns: the result is handed on (`Give`), dropped (`Nothing`, a
//! `set`), or it is one step of a longer piece of work, which then goes on
//! (`Build`, the steps of building an object, in `classes.rs`; `Walk`, a
//! List method going over its elements, in `library.rs`). So a recursion
//! through a constructor, a getter or a `Map` is as deep as plain
//! recursion: frames in the `Vec`, and nothing on the Rust stack.
//!
//! A few places must have the result in Rust before they can go on: the
//! deferred calls of a frame, a `for` over an enumerator of the program,
//! the first read of a static or a constant, and showing, comparing or
//! hashing a value that holds an object with an override (inside a List,
//! say). They call `wait`, which pushes an *entry* frame and runs the loop
//! inside it until that frame returns. That nests the Rust stack, which
//! the machine checks (`check_stack`), so a recursion through them ends
//! with the fatal error of a full call stack too, only sooner.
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
use super::classes::Build;
use super::exceptions::{Exception, STACK_FULL};
use super::library::Walk;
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

/// What is left of a frame when it ends: what `resume` needs.
pub(crate) struct Ended {
    pub(crate) entry: bool,
    pub(crate) after: After,
    pub(crate) return_height: usize,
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

/// Bazz code to run as a call: what `enter` needs to push its frame.
pub(crate) struct Call {
    pub(crate) unit: usize,
    pub(crate) this: Option<Value>,
    pub(crate) arguments: Vec<Value>,
    pub(crate) types: Vec<(SymbolId, TypeId)>,
    pub(crate) closure: Option<Handle>,
    pub(crate) after: After,
}

impl Call {
    /// A call of code that belongs to an object, or to no one, and takes
    /// no type arguments of its own: a constructor, an accessor, an
    /// initial value, a method the machine calls by itself.
    pub(crate) fn of(
        unit: usize,
        this: Option<Value>,
        arguments: Vec<Value>,
        after: After,
    ) -> Reply {
        Reply::Call(Call {
            unit,
            this,
            arguments,
            types: Vec::new(),
            closure: None,
            after,
        })
    }
}

/// What Rust code that may run Bazz code gives back (see the top of this
/// file).
pub(crate) enum Reply {
    /// The value, at once.
    Value(Value),
    /// Bazz code to run first. Its frame's `After` says what the value is
    /// in the end.
    Call(Call),
}

impl From<Value> for Reply {
    fn from(value: Value) -> Reply {
        Reply::Value(value)
    }
}

/// What happens when a frame returns, besides ending it.
pub(crate) enum After {
    /// Its result is the result of the call.
    Give,
    /// The call gives nothing: a `set`, which an assignment runs.
    Nothing,
    /// Its result, a Bool, is the result, the other way round when
    /// `negate`: an override of `Equals` that `==` or `!=` runs.
    Truth { negate: bool },
    /// It was one step of building an object; the next one runs.
    Build(Box<Build>),
    /// It was a List method's function, called for one element; the
    /// method goes on.
    Walk(Box<Walk>),
}

impl After {
    /// The handles the work waiting for this frame holds, for the
    /// collector.
    pub(crate) fn trace(&self, found: &mut Vec<Handle>) {
        match self {
            After::Build(build) => build.trace(found),
            After::Walk(walk) => walk.trace(found),
            After::Give | After::Nothing | After::Truth { .. } => {}
        }
    }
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

    /// Starts running `call`: a new frame, whose slots start above the
    /// arguments, with each parameter stored in its slot. The caller is
    /// calling from `self.at`, which its frame keeps for a stack trace.
    ///
    /// `entry` says whether Rust code waits for the frame (`wait`).
    /// `return_height` is where the value stack is cut back to when the
    /// frame ends.
    pub(crate) fn enter(&mut self, call: Call, entry: bool, return_height: usize) {
        let Call {
            unit: unit_id,
            this,
            arguments,
            mut types,
            closure,
            after,
        } = call;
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
            after,
            handlers: self.handlers.len(),
            caught: self.caught.len(),
            in_flight: self.in_flight.len(),
        });
        // Inside the call, a `T` means the type argument of this call,
        // worked out again for every call: a lambda made by generic code
        // converts its result to the `T` of the call that made it (spec
        // chapter 7, "Lambdas in generic code").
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
    /// Gives back the outcome, and how the frame ended: whether Rust code
    /// was waiting for it and what happens next (`resume`).
    pub(crate) fn finish(
        &mut self,
        mut outcome: Result<Value, Box<Thrown>>,
    ) -> (Result<Value, Box<Thrown>>, Ended) {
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
        let Frame {
            return_height,
            caller_at,
            entry,
            after,
            ..
        } = self.frames.pop().expect("a frame to finish");
        self.stack.truncate(return_height);
        self.at = caller_at;
        let ended = Ended {
            entry,
            after,
            return_height,
        };
        (outcome, ended)
    }

    /// What happens after a frame that ended with `after` returned
    /// `value` (see `After`). Gives the value of the whole call, or `None`
    /// when there is none yet, because the next step's frame is running
    /// now, or none at all, because the loop's call gives nothing (a
    /// `set`). The next step's frame takes over `entry` and
    /// `return_height` from the one that ended.
    pub(crate) fn resume(
        &mut self,
        after: After,
        value: Value,
        entry: bool,
        return_height: usize,
    ) -> Run<Option<Value>> {
        let reply = match after {
            After::Give => Reply::Value(value),
            After::Nothing => return Ok(entry.then_some(Value::Null)),
            After::Truth { negate } => {
                Reply::Value(Value::Bool(matches!(value, Value::Bool(true)) != negate))
            }
            After::Build(build) => self.built(*build, value),
            After::Walk(walk) => self.walk(walk, Some(value))?,
        };
        Ok(match reply {
            Reply::Value(value) => Some(value),
            Reply::Call(call) => {
                self.enter(call, entry, return_height);
                None
            }
        })
    }

    /// Runs what a `Reply` asks for and waits for its value: how Rust code
    /// that cannot go on without it calls Bazz code (see the top of this
    /// file). The result, or the Error thrown, is rooted, like any value
    /// Rust code holds.
    pub(crate) fn wait(&mut self, reply: Reply) -> Run<Value> {
        let call = match reply {
            Reply::Value(value) => return Ok(value),
            Reply::Call(call) => call,
        };
        let height = self.stack.len();
        self.enter(call, true, height);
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

    /// Runs `unit` as a call and waits for its result.
    pub(crate) fn run_unit(
        &mut self,
        unit: usize,
        this: Option<Value>,
        arguments: Vec<Value>,
    ) -> Run<Value> {
        self.wait(Call::of(unit, this, arguments, After::Give))
    }

    /// The compiled code of a function or method.
    pub(crate) fn function_unit(&self, symbol: SymbolId) -> usize {
        *self
            .code
            .functions
            .get(&symbol)
            .expect("dispatch never picks a method without a body")
    }

    // ----- Running a prepared call -----

    /// What a prepared call runs: Bazz code to push, or the value of a
    /// call of the library, run now. The `Call` instruction hands it to
    /// the loop (`run.rs`, `begin`); a deferred call waits for it
    /// (`invoke`).
    pub(crate) fn reply_of(&mut self, prepared: Prepared) -> Run<Reply> {
        // Everything the call holds stays rooted while the library
        // allocates; the loop cuts the stack back when the call is done.
        // A function of the program allocates nothing before `enter` has
        // its arguments on the stack.
        if !matches!(prepared.target, Target::Function { .. }) {
            let mut roots = Vec::new();
            prepared.trace(&mut roots);
            self.stack.extend(roots.into_iter().map(Value::Object));
        }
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
            } => Ok(Reply::Call(Call {
                unit: self.function_unit(symbol),
                this,
                arguments,
                types,
                closure: None,
                after: After::Give,
            })),
            Target::Value(callee) => self.value_reply(callee, arguments),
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
            } => Ok(self.base_call(class, constructor, this, arguments)),
        }
    }

    /// Runs a prepared call and waits for it: a deferred call.
    pub(crate) fn invoke(&mut self, prepared: Prepared) -> Run<Value> {
        let reply = self.reply_of(prepared)?;
        self.wait(reply)
    }

    /// Calls a function or method of the program and waits for it.
    pub(crate) fn call_function(
        &mut self,
        symbol: SymbolId,
        this: Option<Value>,
        arguments: Vec<Value>,
    ) -> Run<Value> {
        if self.index.natives.contains(&symbol) {
            let reply = self.native_member(symbol, this, arguments)?;
            return self.wait(reply);
        }
        let unit = self.function_unit(symbol);
        self.run_unit(unit, this, arguments)
    }

    /// What calling a function value runs: its code, to push, or a
    /// function of the library, run now. An exception points at
    /// `self.at`.
    pub(crate) fn value_reply(&mut self, callee: Value, arguments: Vec<Value>) -> Run<Reply> {
        match self.callee(callee) {
            Callee::Unit {
                unit,
                this,
                types,
                closure,
            } => Ok(Reply::Call(Call {
                unit,
                this,
                arguments,
                types,
                closure,
                after: After::Give,
            })),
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
            Value::Function(symbol) if self.index.natives.contains(&symbol) => {
                let member = self.program.symbol(symbol);
                return Callee::Native {
                    owner: member.parent,
                    receiver: None,
                    name: member.name.clone(),
                    result: self.common.object,
                };
            }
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
            &Object::Bound { receiver, method } => {
                let method = self.dispatch(receiver, method);
                if self.index.natives.contains(&method) {
                    let member = self.program.symbol(method);
                    return Callee::Native {
                        owner: member.parent,
                        receiver: Some(receiver),
                        name: member.name.clone(),
                        result: self.common.object,
                    };
                }
                Callee::Unit {
                    unit: self.function_unit(method),
                    this: Some(receiver),
                    types: Vec::new(),
                    closure: None,
                }
            }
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
