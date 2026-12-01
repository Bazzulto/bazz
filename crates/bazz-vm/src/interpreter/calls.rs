//! Calls: of functions, methods, lambdas, constructors and the library,
//! and what happens at the boundary of every call (a new environment, the
//! deferred calls).
//!
//! Entry points: `Interpreter::prepare_call` and `Interpreter::invoke`, the
//! two halves of every call; `Interpreter::call_body`, the one place a body
//! of code runs, and where an exception passing through runs the deferred
//! calls; `Interpreter::dispatch`, virtual dispatch.
//!
//! # Two halves
//!
//! A call first works out *what* it calls and evaluates its arguments
//! (`prepare_call`), then runs it (`invoke`). Most calls do both at once.
//! `defer` is why they are apart: `defer file.Close()` evaluates `file` when
//! the `defer` line runs, and calls `Close` when the function returns
//! (spec chapter 5, "defer"). A deferred call is a `Prepared` waiting in its
//! frame.
//!
//! # Virtual dispatch
//!
//! The checker resolved `s.Area()` to the `Area` of `Shape`, the static
//! type of `s`. The object in `s` may be a `Circle`, which overrides it.
//! `dispatch` starts at the object's own class and walks up its bases to
//! the first method with that name and the same parameter types. This is
//! the one lookup by name the interpreter does; the bytecode VM will turn it
//! into a table per class (a *vtable*) built once.

use bazz_check::symbols::{FileId, SymbolId, SymbolKind};
use bazz_check::types::{Type, TypeId};
use bazz_syntax::ast::{self, Expression, ExpressionKind};
use bazz_syntax::span::Span;

use super::{Code, Flow, Frame, Interpreter, Run, Stop, Thrown};
use crate::heap::Handle;
use crate::object::Object;
use crate::value::Value;

/// A lambda the program has evaluated at least once.
pub(crate) struct Lambda<'a> {
    pub(crate) file: FileId,
    pub(crate) parameters: &'a [ast::Parameter],
    pub(crate) body: &'a ast::LambdaBody,
    pub(crate) result: Option<TypeId>,
}

/// Code to run: a block with `return`s, or one expression (an
/// expression-bodied lambda or property, a field's initial value).
#[derive(Clone, Copy)]
pub(crate) enum Body<'a> {
    Block(&'a ast::Block),
    Expression(&'a Expression),
}

/// Everything `call_body` needs to run a body of code as a call.
pub(crate) struct Call<'a> {
    /// What runs, for a stack trace.
    pub(crate) code: Code,
    pub(crate) file: FileId,
    /// The class whose code it is, for `base(...)` and its type arguments.
    pub(crate) class: Option<SymbolId>,
    /// The environment the code was written in: the script's, or a
    /// closure's.
    pub(crate) parent: Handle,
    pub(crate) this: Option<Value>,
    /// Each parameter and its argument.
    pub(crate) arguments: Vec<(SymbolId, Value)>,
    /// The type arguments of a generic function.
    pub(crate) types: Vec<(SymbolId, TypeId)>,
    pub(crate) body: Body<'a>,
    pub(crate) result: Option<TypeId>,
}

/// A call whose callee and arguments are evaluated, ready to run.
pub(crate) struct Prepared {
    target: Target,
    arguments: Vec<Value>,
    /// Where the call is written: the name called, for a stack trace.
    site: Span,
}

enum Target {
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
        name: Span,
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

impl<'a> Interpreter<'a> {
    /// Evaluates the callee and the arguments of `call`. `None` for a call
    /// that a release build leaves out: `Debug.Assert`.
    pub(crate) fn prepare_call(&mut self, call: &'a Expression) -> Run<Option<Prepared>> {
        let ExpressionKind::Call {
            callee, arguments, ..
        } = &call.kind
        else {
            unreachable!("the parser makes sure this is a call")
        };
        let target = match &callee.kind {
            ExpressionKind::Name => {
                let symbol = self.symbol_at(callee.span).expect("a resolved name");
                match self.program.symbol(symbol).kind {
                    SymbolKind::Function => Target::Function {
                        symbol,
                        this: None,
                        types: Vec::new(),
                    },
                    SymbolKind::Method if self.is_static(symbol) => Target::Function {
                        symbol,
                        this: None,
                        types: Vec::new(),
                    },
                    SymbolKind::Method => {
                        let this = self.this();
                        Target::Function {
                            symbol: self.dispatch(this, symbol),
                            this: Some(this),
                            types: Vec::new(),
                        }
                    }
                    _ => Target::Value(self.eval(callee)?),
                }
            }
            ExpressionKind::Member { object, name } => {
                match self.member_target(call, object, *name)? {
                    Some(target) => target,
                    None => return Ok(None),
                }
            }
            ExpressionKind::Base => {
                let class = self
                    .frame()
                    .class
                    .expect("`base(...)` runs in a constructor");
                let base = self
                    .program
                    .class_info(class)
                    .and_then(|info| info.base)
                    .expect("a class that calls `base(...)` has a base");
                let constructor = self
                    .program
                    .constructor_calls
                    .get(&(self.file(), callee.span))
                    .copied();
                Target::Base {
                    class: base,
                    constructor,
                    this: self.this(),
                }
            }
            _ => Target::Value(self.eval(callee)?),
        };
        let mut target = target;
        if let Target::Function { symbol, types, .. } = &mut target {
            *types = self.call_types(*symbol, call.span);
        }
        let mut values = Vec::new();
        for argument in arguments {
            values.push(self.eval(argument)?);
        }
        let values = self.collect_params(&target, arguments, values);
        let site = match &callee.kind {
            ExpressionKind::Member { name, .. } => *name,
            _ => callee.span,
        };
        Ok(Some(Prepared {
            target,
            arguments: values,
            site,
        }))
    }

    /// The target of `object.name(...)`: a static function through its
    /// type, a method of `base`, or a method of the value of `object`.
    fn member_target(
        &mut self,
        call: &'a Expression,
        object: &'a Expression,
        name: Span,
    ) -> Run<Option<Target>> {
        let resolved = self.symbol_at(name);
        let callable = |interpreter: &Self, symbol: SymbolId| {
            matches!(
                interpreter.program.symbol(symbol).kind,
                SymbolKind::Function | SymbolKind::Method
            )
        };
        if let Some(owner) = self.static_owner(object) {
            let is_assert =
                self.program.library.get("Debug") == Some(&owner) && self.text(name) == "Assert";
            if is_assert && self.options.release {
                return Ok(None);
            }
            let resolved = resolved.map(|symbol| self.static_of(owner, symbol));
            return Ok(Some(match resolved {
                Some(Some(symbol)) if callable(self, symbol) => Target::Function {
                    symbol,
                    this: None,
                    types: Vec::new(),
                },
                Some(Some(symbol)) => Target::Value(self.read_member(Value::Null, symbol)?),
                // `T.Parse` with `T = Int`: the library's own `Int.Parse`.
                Some(None) | None => Target::Native {
                    owner: Some(owner),
                    receiver: None,
                    name,
                    ty: self.type_at(call.span),
                },
            }));
        }
        if matches!(object.kind, ExpressionKind::Base) {
            let symbol = resolved.expect("`base.M` is resolved");
            return Ok(Some(Target::Function {
                symbol,
                this: Some(self.this()),
                types: Vec::new(),
            }));
        }
        let receiver = self.eval(object)?;
        Ok(Some(match resolved {
            Some(symbol) if callable(self, symbol) => {
                let symbol = self.dispatch(receiver, symbol);
                match self.index.functions.contains_key(&symbol) {
                    true => Target::Function {
                        symbol,
                        this: Some(receiver),
                        types: Vec::new(),
                    },
                    // A method of a library interface, such as
                    // `GetEnumerator` on a List seen as an IEnumerable.
                    false => Target::Native {
                        owner: None,
                        receiver: Some(receiver),
                        name,
                        ty: self.type_at(call.span),
                    },
                }
            }
            Some(symbol) => Target::Value(self.read_member(receiver, symbol)?),
            None => match self.anonymous_field(receiver, self.text(name)) {
                Some(value) => Target::Value(value),
                None => Target::Native {
                    owner: None,
                    receiver: Some(receiver),
                    name,
                    ty: self.type_at(call.span),
                },
            },
        }))
    }

    /// The arguments as the callee takes them. A `params` parameter
    /// collects the arguments left over into a new List, unless one List
    /// of exactly its type is passed in its place (spec chapter 4). The
    /// library's `Format` takes them flat, so a List passed whole is
    /// spread out for it.
    fn collect_params(
        &mut self,
        target: &Target,
        arguments: &[Expression],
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
            Target::Native { receiver, name, .. } if self.text(*name) == "Format" => {
                let fixed = usize::from(receiver.is_none());
                let passed_whole = values.len() == fixed + 1
                    && arguments.last().is_some_and(|last| {
                        let ty = self.type_at(last.span);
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
        self.collect_rest(fixed, list, arguments, values)
    }

    /// The arguments after the first `fixed`, collected into a List of
    /// type `list`, unless one List of exactly that type is passed alone.
    pub(crate) fn collect_rest(
        &mut self,
        fixed: usize,
        list: TypeId,
        arguments: &[Expression],
        mut values: Vec<Value>,
    ) -> Vec<Value> {
        let list = self.concrete(list);
        let passed_whole = values.len() == fixed + 1
            && arguments
                .last()
                .is_some_and(|last| self.type_at(last.span) == list);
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

    /// Runs a prepared call.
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
            } => self.native(owner, receiver, self.text(name), name, ty, arguments),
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

    /// The type arguments of a call of a generic function or method, as
    /// the checker inferred them, with the running ones filled in.
    fn call_types(&self, symbol: SymbolId, call: Span) -> Vec<(SymbolId, TypeId)> {
        let Some(arguments) = self.program.type_arguments.get(&(self.file(), call)) else {
            return Vec::new();
        };
        let parameters = &self.program.signatures[&symbol].type_parameters;
        parameters
            .iter()
            .zip(arguments)
            .map(|(&parameter, &argument)| (parameter, self.concrete(argument)))
            .collect()
    }

    /// Runs code as a call: in a new environment inside `call.parent`,
    /// with the parameters bound and the type arguments known, in a new
    /// frame. This is where the deferred calls run, last deferred
    /// first, whether the body returned or an exception is passing through
    /// (spec chapter 5, "defer"). A deferred call that throws replaces the
    /// exception going on, and the other deferred calls still run.
    ///
    /// The call is made from `self.at`, which the frame of the caller keeps
    /// for a stack trace; it is put back when the call ends, so a library
    /// function that calls a lambda again and again, `Map`, is the place of
    /// every one of those calls.
    pub(crate) fn call_body(&mut self, call: Call<'a>) -> Run<Value> {
        let caller_at = self.at;
        if let Some(caller) = self.frames.last_mut() {
            caller.site = caller_at;
        }
        self.check_stack();
        let Call {
            code,
            file,
            class,
            parent,
            this,
            arguments,
            mut types,
            body,
            result,
        } = call;
        let height = self.stack.len();
        for &(_, value) in &arguments {
            self.root(value);
        }
        if let Some(this) = this {
            self.root(this);
        }
        if let (Some(this), Some(class)) = (this, class) {
            types.extend(self.class_type_arguments(this, class));
        }
        let env = self.new_environment(Some(parent), this);
        if let Object::Environment(environment) = self.heap.get_mut(env) {
            environment.types = types;
        }
        self.frames.push(Frame {
            code,
            site: caller_at,
            env,
            file,
            class,
            result: None,
            defers: Vec::new(),
        });
        // Inside the call, a `T` means the type argument of this call.
        let result = result.map(|result| self.concrete(result));
        self.frame_mut().result = result;
        for (parameter, argument) in arguments {
            let value = self.store(argument, self.symbol_type(parameter));
            self.declare(parameter, value);
        }
        let outcome = match body {
            Body::Block(block) => self.statements(&block.statements).map(|flow| match flow {
                Flow::Return(value) => value,
                _ => Value::Null,
            }),
            Body::Expression(expression) => self.eval(expression),
        };
        let mut outcome: Result<Value, Box<Thrown>> = outcome.map_err(|Stop::Throw(thrown)| thrown);
        if let (Ok(value), Some(result)) = (&mut outcome, result) {
            *value = self.coerce(*value, result);
        }
        while let Some(deferred) = self.frame_mut().defers.pop() {
            // What the call gives back, or the exception going on, must
            // outlive the deferred call, which may collect.
            let rooted = self.in_flight.len();
            self.in_flight.extend(match &outcome {
                Ok(value) => Some(*value),
                Err(thrown) => match thrown.error {
                    super::exceptions::Exception::Object(value) => Some(value),
                    super::exceptions::Exception::Fault(_) => None,
                },
            });
            let finished = self.invoke(deferred);
            self.in_flight.truncate(rooted);
            if let Err(Stop::Throw(thrown)) = finished {
                outcome = Err(thrown);
            }
        }
        self.frames.pop();
        self.stack.truncate(height);
        self.at = caller_at;
        match outcome {
            Ok(value) => Ok(self.root(value)),
            Err(thrown) => {
                if let super::exceptions::Exception::Object(value) = thrown.error {
                    self.root(value);
                }
                Err(Stop::Throw(thrown))
            }
        }
    }

    /// The symbols of the parameters written in `file`.
    pub(crate) fn parameter_symbols(
        &self,
        file: FileId,
        parameters: &[ast::Parameter],
    ) -> Vec<SymbolId> {
        parameters
            .iter()
            .map(|parameter| self.program.resolutions[&(file, parameter.name)])
            .collect()
    }

    /// Pairs each parameter with its argument; `call_body` converts and
    /// copies them, once it knows the type arguments of the call.
    pub(crate) fn bind(
        &self,
        parameters: Vec<SymbolId>,
        arguments: Vec<Value>,
    ) -> Vec<(SymbolId, Value)> {
        parameters.into_iter().zip(arguments).collect()
    }

    /// Calls a function or method of the program.
    pub(crate) fn call_function(
        &mut self,
        symbol: SymbolId,
        this: Option<Value>,
        arguments: Vec<Value>,
        types: Vec<(SymbolId, TypeId)>,
    ) -> Run<Value> {
        let (file, function) = self.index.functions[&symbol];
        let parameters = self.parameter_symbols(file, &function.parameters);
        let bindings = self.bind(parameters, arguments);
        let result = self
            .program
            .signatures
            .get(&symbol)
            .map(|signature| signature.result);
        let class = self.program.symbol(symbol).parent;
        let body = function
            .body
            .as_ref()
            .expect("dispatch never picks a method without a body");
        self.call_body(Call {
            code: Code::Function(symbol),
            file,
            class,
            parent: self.globals,
            this,
            arguments: bindings,
            types,
            body: Body::Block(body),
            result,
        })
    }

    /// Calls a function value: a closure, a function, or a bound method.
    pub(crate) fn call_value(&mut self, callee: Value, arguments: Vec<Value>) -> Run<Value> {
        let handle = match callee {
            Value::Function(symbol) => {
                return self.call_function(symbol, None, arguments, Vec::new())
            }
            Value::Object(handle) => handle,
            _ => unreachable!("the checker only calls function values"),
        };
        match *self.heap.get(handle) {
            Object::Closure { lambda, env, .. } => {
                let Lambda {
                    file,
                    parameters,
                    body,
                    result,
                } = self.lambdas[lambda];
                let parameters = self.parameter_symbols(file, parameters);
                let bindings = self.bind(parameters, arguments);
                let body = match body {
                    ast::LambdaBody::Expression(expression) => Body::Expression(expression),
                    ast::LambdaBody::Block(block) => Body::Block(block),
                };
                self.call_body(Call {
                    code: Code::Lambda,
                    file,
                    class: None,
                    parent: env,
                    this: None,
                    arguments: bindings,
                    types: Vec::new(),
                    body,
                    result,
                })
            }
            Object::Bound { receiver, method } => {
                let method = self.dispatch(receiver, method);
                self.call_function(method, Some(receiver), arguments, Vec::new())
            }
            Object::Native {
                owner,
                receiver,
                ref name,
                result,
            } => {
                let name = name.clone();
                self.native(owner, receiver, &name, self.at, result, arguments)
            }
            _ => unreachable!("the checker only calls function values"),
        }
    }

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
        self.find_in_class(class, member)
    }

    /// What a static `member` reached through `owner` runs. Most often
    /// `member` itself. A static method of an interface, reached through a
    /// type parameter (`T.Parse` with `T = Version`), runs the class's own
    /// (`Version.Parse`), or `None`: the library's, for a type of the
    /// library (`T = Int`).
    pub(crate) fn static_of(&self, owner: SymbolId, member: SymbolId) -> Option<SymbolId> {
        let declared_by_interface = self.program.symbol(member).parent.is_some_and(|parent| {
            matches!(self.program.symbol(parent).kind, SymbolKind::Interface(_))
        });
        if !declared_by_interface || owner_is_interface(self, owner) {
            return Some(member);
        }
        match self.index.classes.contains_key(&owner) {
            true => Some(self.find_in_class(owner, member)),
            false => None,
        }
    }

    /// The method, or property, of `class` or its nearest base class with
    /// the name and parameter types of `member`, and a body: what a call
    /// of `member` runs on that class. `member` itself when none has.
    fn find_in_class(&self, class: SymbolId, member: SymbolId) -> SymbolId {
        let name = &self.program.symbol(member).name;
        let is_property = matches!(self.program.symbol(member).kind, SymbolKind::Property);
        let wanted = self
            .program
            .signatures
            .get(&member)
            .map(|signature| &signature.parameters);
        let has_body = |symbol: &SymbolId| match is_property {
            true => self.index.properties.contains_key(symbol),
            false => self
                .index
                .functions
                .get(symbol)
                .is_some_and(|(_, function)| function.body.is_some()),
        };
        let parameters = |symbol: &SymbolId| {
            self.program
                .signatures
                .get(symbol)
                .map(|signature| &signature.parameters)
        };
        let mut current = Some(class);
        while let Some(id) = current {
            let info = self.program.class_info(id);
            if let Some(&first) = info.and_then(|info| info.members.get(name)) {
                let overloads = self.program.overloads_of(first);
                let exact = overloads
                    .iter()
                    .find(|symbol| has_body(symbol) && parameters(symbol) == wanted);
                // A generic interface method, `CompareTo(other: T)`, is
                // implemented with the type filled in: same count suffices.
                let same_count = || {
                    overloads.iter().find(|symbol| {
                        has_body(symbol) && parameters(symbol).map(Vec::len) == wanted.map(Vec::len)
                    })
                };
                if let Some(&found) = exact.or_else(same_count) {
                    return found;
                }
            }
            current = info.and_then(|info| info.base);
        }
        member
    }
}

fn owner_is_interface(interpreter: &Interpreter, owner: SymbolId) -> bool {
    matches!(
        interpreter.program.symbol(owner).kind,
        SymbolKind::Interface(_)
    )
}
