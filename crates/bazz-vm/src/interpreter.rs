//! The tree-walking interpreter: runs a checked program by visiting its
//! syntax tree.
//!
//! Entry point: `run`, which `lib.rs` re-exports. docs/05-interpreter.md
//! explains the ideas with diagrams; read it first.
//!
//! The work is split by topic:
//!
//! - this file: the `Interpreter` itself, its frames, the roots of the
//!   garbage collector and variables;
//! - `statements`: blocks, `var`, assignment, `if`, loops, `return`, `defer`;
//! - `exceptions`: `throw`, `try`, the `try` expression, stack traces and
//!   the fatal errors of the machine (spec chapter 10);
//! - `expressions`: everything that computes a value;
//! - `calls`: calls, function bodies, closures, virtual dispatch, `.Try()`;
//! - `classes`: the index of declarations, object layouts, fields,
//!   properties, indexers, constructors, statics and enums;
//! - `library`: the namespace `Bazzulto` (spec chapter 13), written in Rust;
//! - `display`: `ToString`, `==`, `String.Format` and `typeof`;
//! - `numbers`: arithmetic, comparisons and conversions;
//! - `faults`: the class and text of every exception the library throws,
//!   as spec chapter 10 lists them;
//! - `generics`: the type arguments of a running generic call.
//!
//! # The checker did the thinking
//!
//! The interpreter never looks a name up by its text. Phase B and C of
//! the checker wrote the answer to every question into `Program`: which
//! symbol each name is (`resolutions`), which overload a call chose (also
//! `resolutions`), which constructor (`constructor_calls`), and the type of
//! every expression (`expression_types`). Here each name is a key into
//! those tables. The one question left for the running program is the one
//! only it can answer: which class an object really has, for a call of a
//! method that a derived class overrides.
//!
//! # Keeping temporary values alive
//!
//! The garbage collector frees what the roots do not lead to. Variables
//! are easy roots: they live in environments, which the frames hold. The
//! hard case is a value half way through an expression: in
//! `[MakeList(), MakeList()]`, the first List exists only in a Rust local
//! while the second call runs, and that call may collect. So every value
//! an expression produces is pushed on `stack`, the *shadow stack*, and the
//! stack is cut back when the statement, or the call, that made it ends.
//! A value still needed after that has been stored somewhere the roots
//! reach, or is the result of the call, which is pushed again.

mod calls;
mod classes;
mod display;
mod exceptions;
mod expressions;
mod faults;
mod generics;
mod library;
mod numbers;
mod statements;

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Write;

use bazz_check::symbols::{FileId, Program, Site, SymbolId};
use bazz_check::types::{Type, TypeId, TypeTable};
use bazz_check::ParsedFile;
use bazz_syntax::span::Span;

use crate::heap::{Handle, Heap};
use crate::object::{Environment, Object};
use crate::value::Value;

pub(crate) use calls::Prepared;
pub(crate) use classes::Index;
pub(crate) use exceptions::{Code, Thrown};
pub use exceptions::{Failure, TraceLine};

/// How the program is run.
#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    /// A release build: `Debug.Assert` does nothing, and does not evaluate
    /// its arguments (spec chapter 13, "Debug").
    pub release: bool,
}

/// Why the evaluation of an expression or a statement stopped early.
pub(crate) enum Stop {
    /// An exception (spec chapter 10). It goes out through every statement
    /// and call, running each `finally` and deferred call on its way, until
    /// a `catch` or a `try` expression takes it. Boxed, because it carries
    /// a stack trace and most results are `Ok`.
    Throw(Box<Thrown>),
    /// `.Try()` found an Error. The nearest function call catches it and
    /// returns it as its own Error result (spec chapter 9).
    Fail(Value),
}

pub(crate) type Run<T> = Result<T, Stop>;

/// How a statement ended: normally, or by jumping.
pub(crate) enum Flow {
    Normal,
    Break,
    Continue,
    Return(Value),
}

/// One running function, method, constructor or lambda.
pub(crate) struct Frame {
    /// What runs, for the stack trace: `Divide`, `Stack.Pop`, a lambda.
    pub(crate) code: Code,
    /// Where this frame is calling the frame above it, for the stack trace
    /// (`Interpreter::trace`).
    pub(crate) site: Span,
    /// The environment of the innermost block being run.
    pub(crate) env: Handle,
    /// The file the code comes from: every span is a span of this file.
    pub(crate) file: FileId,
    /// The class whose code runs, for `base(...)`.
    pub(crate) class: Option<SymbolId>,
    /// The declared result, which `.Try()` builds its result from.
    pub(crate) result: Option<TypeId>,
    /// The calls of `defer`, already prepared, in the order they were
    /// deferred; they run backwards when the function returns.
    pub(crate) defers: Vec<Prepared>,
}

/// The ids of the types the interpreter names itself, interned before it
/// starts (it only reads the program while it runs).
pub(crate) struct Common {
    pub(crate) int: TypeId,
    pub(crate) float: TypeId,
    pub(crate) bool: TypeId,
    pub(crate) char: TypeId,
    pub(crate) string: TypeId,
    pub(crate) range: TypeId,
    pub(crate) error: TypeId,
    pub(crate) type_: TypeId,
    pub(crate) object: TypeId,
    pub(crate) null: TypeId,
    pub(crate) strings: TypeId,
}

pub(crate) struct Interpreter<'a> {
    pub(crate) program: &'a Program,
    /// A copy of the checker's types, which grows while the program runs:
    /// a generic call makes `List<Int>` out of `List<T>` (`generics.rs`).
    pub(crate) types: RefCell<TypeTable>,
    /// The expression being evaluated: where an exception thrown away from
    /// any span, such as reading a field not set yet, points, and where the
    /// next call is made from (`call_body`).
    pub(crate) at: Span,
    pub(crate) files: &'a [ParsedFile],
    pub(crate) index: Index<'a>,
    pub(crate) common: Common,
    pub(crate) heap: Heap,
    /// The shadow stack: temporary values, kept alive for the collector.
    pub(crate) stack: Vec<Value>,
    pub(crate) frames: Vec<Frame>,
    /// The variables of the script, which the functions of `main.bazz`
    /// see too.
    pub(crate) globals: Handle,
    /// `static readonly` fields and constants, once computed.
    pub(crate) statics: HashMap<SymbolId, Value>,
    /// The lambdas met so far; a closure names its lambda by position here.
    pub(crate) lambdas: Vec<calls::Lambda<'a>>,
    pub(crate) lambda_ids: HashMap<Site, usize>,
    /// Exceptions on their way out while a `finally` or a deferred call
    /// runs: roots, since they live only in a Rust `Result` meanwhile.
    pub(crate) in_flight: Vec<Value>,
    /// The exceptions the `catch` blocks being run caught, innermost last:
    /// `throw` alone throws the last one again, with its own trace.
    pub(crate) caught: Vec<Thrown>,
    /// The address of a local of the thread's first function, and how far
    /// from it the stack may grow: the limit that makes a call "the call
    /// stack is full" (`exceptions.rs`, `check_stack`; `stack.rs`).
    pub(crate) stack_base: usize,
    pub(crate) stack_limit: usize,
    pub(crate) out: &'a mut (dyn Write + Send),
    pub(crate) options: Options,
}

/// Runs the script of a checked program, writing what it prints to `out`.
/// An exception nobody caught, or a fatal error, comes back as a
/// `Failure`, which the caller prints with `Failure::render`.
///
/// The program must have no errors. `program` is mutable only so the
/// types the interpreter needs can be interned before it starts.
pub fn run(
    program: &mut Program,
    files: &[ParsedFile],
    out: &mut (dyn Write + Send),
    options: Options,
) -> Result<(), Failure> {
    run_keeping_heap(program, files, out, options, Heap::new()).0
}

/// `run`, also giving back the heap as the program left it, so the tests
/// can see what the collector did.
///
/// The program runs on a thread of its own, with a stack of the size the
/// system allows a stack (`stack::program_stack`): the stack of the thread
/// that calls `run` has a size Rust cannot ask for, and knowing the size
/// is what lets a deep recursion stop with "the call stack is full"
/// instead of crashing (spec chapter 10). This thread only waits for it:
/// the program has one thread of execution, which is not the main one.
pub(crate) fn run_keeping_heap(
    program: &mut Program,
    files: &[ParsedFile],
    out: &mut (dyn Write + Send),
    options: Options,
    heap: Heap,
) -> (Result<(), Failure>, Heap) {
    let (index, common) = classes::prepare(program, files);
    let program: &Program = program;
    let stack = crate::stack::program_stack();
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new()
            .name("bazz".into())
            .stack_size(stack.bytes)
            .spawn_scoped(scope, move || {
                interpret(program, files, out, options, heap, index, common)
            });
        let Ok(worker) = worker else {
            // No memory for the thread's stack: the machine cannot start.
            let failure = Failure::Fatal {
                message: exceptions::MEMORY_EXHAUSTED.into(),
                trace: Vec::new(),
            };
            return (Err(failure), Heap::new());
        };
        match worker.join() {
            Ok(finished) => finished,
            // A bug in the interpreter, not in the program: let it go on.
            Err(payload) => std::panic::resume_unwind(payload),
        }
    })
}

/// The body of the program's thread.
fn interpret<'a>(
    program: &'a Program,
    files: &'a [ParsedFile],
    out: &'a mut (dyn Write + Send),
    options: Options,
    mut heap: Heap,
    index: Index<'a>,
    common: Common,
) -> (Result<(), Failure>, Heap) {
    let base = 0u8;
    let stack_base = std::hint::black_box(&base) as *const u8 as usize;
    let globals = heap.allocate(Object::Environment(Environment {
        parent: None,
        this: None,
        variables: HashMap::new(),
        types: Vec::new(),
    }));
    let mut interpreter = Interpreter {
        program,
        types: RefCell::new(program.types.clone()),
        at: Span::new(0, 0),
        files,
        index,
        common,
        heap,
        stack: Vec::new(),
        frames: Vec::new(),
        globals,
        statics: HashMap::new(),
        lambdas: Vec::new(),
        lambda_ids: HashMap::new(),
        in_flight: Vec::new(),
        caught: Vec::new(),
        stack_base,
        // The same size the thread was made with: asked once, kept.
        stack_limit: crate::stack::program_stack().limit(),
        out,
        options,
    };
    // A fatal error unwinds the Rust stack (`exceptions::fatal`); it stops
    // here, where the heap can still be handed back.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| interpreter.script()));
    let _ = interpreter.out.flush();
    let result = match result {
        Ok(Ok(())) => Ok(()),
        Ok(Err(Stop::Throw(thrown))) => Err(interpreter.uncaught(*thrown)),
        // The checker allows `.Try()` only where an Error can be returned,
        // and the script returns none (E0015).
        Ok(Err(Stop::Fail(_))) => unreachable!("`.Try()` in the script is E0015"),
        Err(payload) => match payload.downcast::<exceptions::Fatal>() {
            Ok(fatal) => Err(fatal.0),
            Err(payload) => std::panic::resume_unwind(payload),
        },
    };
    (result, interpreter.heap)
}

impl<'a> Interpreter<'a> {
    /// Runs the statements of `main.bazz`, top to bottom.
    fn script(&mut self) -> Run<()> {
        let Some(file) = self
            .files
            .iter()
            .position(|file| file.path == bazz_check::MAIN)
        else {
            return Ok(());
        };
        self.frames.push(Frame {
            code: Code::Script,
            site: Span::new(0, 0),
            env: self.globals,
            file,
            class: None,
            result: None,
            defers: Vec::new(),
        });
        for item in &self.files[file].ast.items {
            if let bazz_syntax::ast::Item::Statement(statement) = item {
                // The checker rejects `return`, `break` and `continue`
                // outside a function or a loop, so the flow is normal.
                self.statement(statement)?;
            }
        }
        self.frames.pop();
        Ok(())
    }

    pub(crate) fn frame(&self) -> &Frame {
        self.frames.last().expect("code runs inside a frame")
    }

    pub(crate) fn frame_mut(&mut self) -> &mut Frame {
        self.frames.last_mut().expect("code runs inside a frame")
    }

    pub(crate) fn file(&self) -> FileId {
        self.frame().file
    }

    pub(crate) fn text(&self, span: Span) -> &'a str {
        span.text(&self.files[self.file()].source)
    }

    /// The symbol the checker recorded for the name at `span`.
    pub(crate) fn symbol_at(&self, span: Span) -> Option<SymbolId> {
        self.program.resolutions.get(&(self.file(), span)).copied()
    }

    /// The type the checker gave the expression at `span`, with the type
    /// arguments of the running generic code filled in.
    pub(crate) fn type_at(&self, span: Span) -> TypeId {
        let ty = self
            .program
            .expression_types
            .get(&(self.file(), span))
            .copied()
            .unwrap_or(self.common.object);
        self.concrete(ty)
    }

    /// The type of a written type, such as the `Box<T>` of `new Box<T>(x)`,
    /// with the running type arguments filled in.
    pub(crate) fn written_type(&self, file: FileId, span: Span) -> TypeId {
        self.concrete(self.program.written_types[&(file, span)])
    }

    /// The declared type of a variable, parameter, field or property.
    pub(crate) fn symbol_type(&self, symbol: SymbolId) -> Option<TypeId> {
        let ty = self.program.symbol_types.get(&symbol).copied()?;
        Some(self.concrete(ty))
    }

    pub(crate) fn type_of(&self, id: TypeId) -> Type {
        self.types.borrow().get(id).clone()
    }

    // ----- The heap and its roots -----

    /// Puts a value on the shadow stack, so the collector keeps it.
    pub(crate) fn root(&mut self, value: Value) -> Value {
        if value.handle().is_some() {
            self.stack.push(value);
        }
        value
    }

    /// Stores a new object on the heap, collecting first when the heap
    /// asks for it. The new object is rooted at once. When the heap is full
    /// even after a collection, memory is exhausted: a fatal error.
    pub(crate) fn allocate(&mut self, object: Object) -> Value {
        if self.heap.wants_collection() {
            self.collect(&object);
        }
        if !self.heap.has_room() {
            self.collect(&object);
            if !self.heap.has_room() {
                self.fatal(exceptions::MEMORY_EXHAUSTED);
            }
        }
        let handle = self.heap.allocate(object);
        self.root(Value::Object(handle))
    }

    /// The roots: the shadow stack, the environment of every frame and the
    /// values its deferred calls hold, the script's variables, the statics,
    /// the exceptions in flight or caught, and whatever the object about to
    /// be allocated already points at.
    fn collect(&mut self, incoming: &Object) {
        let mut roots: Vec<Handle> = vec![self.globals];
        roots.extend(self.stack.iter().filter_map(|value| value.handle()));
        roots.extend(self.statics.values().filter_map(|value| value.handle()));
        roots.extend(self.in_flight.iter().filter_map(|value| value.handle()));
        for thrown in &self.caught {
            thrown.trace_handles(&mut roots);
        }
        for frame in &self.frames {
            roots.push(frame.env);
            for deferred in &frame.defers {
                deferred.trace(&mut roots);
            }
        }
        incoming.trace(&mut roots);
        self.heap.collect(roots);
    }

    // ----- Buffers that grow -----
    //
    // A String or a List grows as the program runs. Rust's `push` asks the
    // allocator for more memory and, when there is none, ends the process
    // with a message of its own. So every place where a buffer grows with
    // the program's data asks first, with `try_reserve`, which answers
    // instead of aborting; a refusal is the fatal error "memory is
    // exhausted" (spec chapter 10).

    /// Appends `piece` to `text`, or stops: memory is exhausted.
    pub(crate) fn push_text(&self, text: &mut String, piece: &str) {
        let too_long = text.len().saturating_add(piece.len()) > self.heap.buffer_limit();
        if too_long || text.try_reserve(piece.len()).is_err() {
            self.fatal(exceptions::MEMORY_EXHAUSTED);
        }
        text.push_str(piece);
    }

    /// A copy of `text`, made the same careful way.
    pub(crate) fn copy_text(&self, text: &str) -> String {
        let mut copy = String::new();
        self.push_text(&mut copy, text);
        copy
    }

    /// Makes room for `extra` more elements in a List's items.
    pub(crate) fn grow_items<T>(&self, items: &mut Vec<T>, extra: usize) {
        let too_long = items.len().saturating_add(extra) > self.heap.buffer_limit();
        if too_long || items.try_reserve(extra).is_err() {
            self.fatal(exceptions::MEMORY_EXHAUSTED);
        }
    }

    /// `parts` joined with `separator`, as `List.Join` and showing a List
    /// do.
    pub(crate) fn join_texts(&self, parts: &[String], separator: &str) -> String {
        let mut text = String::new();
        for (position, part) in parts.iter().enumerate() {
            if position > 0 {
                self.push_text(&mut text, separator);
            }
            self.push_text(&mut text, part);
        }
        text
    }

    pub(crate) fn new_string(&mut self, text: String) -> Value {
        self.allocate(Object::String(text))
    }

    /// The text of a String value.
    pub(crate) fn string(&self, value: Value) -> &str {
        match value.handle().map(|handle| self.heap.get(handle)) {
            Some(Object::String(text)) => text,
            _ => unreachable!("the checker only lets a String through here"),
        }
    }

    // ----- Variables -----

    /// Runs `body` in a new environment inside the current one: the
    /// variables of a block, or of one round of a loop.
    pub(crate) fn in_scope<T>(&mut self, body: impl FnOnce(&mut Self) -> Run<T>) -> Run<T> {
        let outer = self.frame().env;
        let inner = self.new_environment(Some(outer), None);
        self.frame_mut().env = inner;
        let result = body(self);
        self.frame_mut().env = outer;
        result
    }

    pub(crate) fn new_environment(
        &mut self,
        parent: Option<Handle>,
        this: Option<Value>,
    ) -> Handle {
        let value = self.allocate(Object::Environment(Environment {
            parent,
            this,
            variables: HashMap::new(),
            types: Vec::new(),
        }));
        value.handle().expect("an environment is an object")
    }

    fn environment(&self, handle: Handle) -> &Environment {
        match self.heap.get(handle) {
            Object::Environment(environment) => environment,
            _ => unreachable!("frames hold environments"),
        }
    }

    fn environment_mut(&mut self, handle: Handle) -> &mut Environment {
        match self.heap.get_mut(handle) {
            Object::Environment(environment) => environment,
            _ => unreachable!("frames hold environments"),
        }
    }

    /// A new variable in the innermost environment.
    pub(crate) fn declare(&mut self, symbol: SymbolId, value: Value) {
        let env = self.frame().env;
        self.environment_mut(env).variables.insert(symbol, value);
    }

    /// The environment, from the innermost outwards, that holds `symbol`.
    fn holder(&self, symbol: SymbolId) -> Option<Handle> {
        let mut current = Some(self.frame().env);
        while let Some(handle) = current {
            let environment = self.environment(handle);
            if environment.variables.contains_key(&symbol) {
                return Some(handle);
            }
            current = environment.parent;
        }
        None
    }

    pub(crate) fn variable(&self, symbol: SymbolId) -> Option<Value> {
        let holder = self.holder(symbol)?;
        self.environment(holder).variables.get(&symbol).copied()
    }

    pub(crate) fn set_variable(&mut self, symbol: SymbolId, value: Value) {
        match self.holder(symbol) {
            Some(holder) => {
                self.environment_mut(holder).variables.insert(symbol, value);
            }
            None => self.declare(symbol, value),
        }
    }

    /// `this`: the object the method or constructor runs on.
    pub(crate) fn this(&self) -> Value {
        let mut current = Some(self.frame().env);
        while let Some(handle) = current {
            let environment = self.environment(handle);
            if let Some(this) = environment.this {
                return this;
            }
            current = environment.parent;
        }
        unreachable!("the checker allows `this` only where there is an object (E0048)")
    }
}

#[cfg(test)]
mod tests;
