//! The bytecode virtual machine: compiles a checked program to
//! instructions, then runs them.
//!
//! Entry point: `run`, which `lib.rs` re-exports. docs/06-vm.md explains
//! the ideas with diagrams; read it first.
//!
//! The work is split by topic:
//!
//! - this file: the `Machine` itself, its frames, the roots of the garbage
//!   collector and the buffers that grow;
//! - `bytecode`: the instructions, and the compiled program;
//! - `bytecode_file`: the compiled program written as bytes, and read
//!   back, for `bazz build` (docs/07-executables.md);
//! - `compiler`: the checked syntax tree to instructions;
//! - `run`: the loop that runs the instructions, and how an exception
//!   unwinds the frames;
//! - `calls`: entering and leaving frames, what happens when a frame
//!   returns (`After`), virtual dispatch, and the calls Rust code makes;
//! - `exceptions`: stack traces, the `Failure` of a program, the `try`
//!   expression and the fatal errors of the machine (spec chapter 10);
//! - `classes`: the index of declarations, object layouts, fields,
//!   properties, indexers, constructors, statics and enums;
//! - `library`: the namespace `Bazzulto` (spec chapter 13), written in Rust;
//! - `display`: `ToString`, `==`, `String.Format` and `typeof`;
//! - `numbers`: arithmetic, comparisons and conversions;
//! - `faults`: the class and text of every exception the library throws,
//!   as spec chapter 10 lists them;
//! - `generics`: the type arguments of a running generic call;
//! - `disassemble`: the instructions as text, for `bazz run
//!   --dump-bytecode`.
//!
//! # The checker did the thinking
//!
//! The machine never looks a name up by its text. Phase B and C of the
//! checker wrote the answer to every question into `Program`: which symbol
//! each name is (`resolutions`), which overload a call chose (also
//! `resolutions`), which constructor (`constructor_calls`), and the type of
//! every expression (`expression_types`). The compiler turns those answers
//! into instruction operands. The one question left for the running program
//! is the one only it can answer: which class an object really has, for a
//! call of a method that a derived class overrides.
//!
//! # Keeping values alive
//!
//! The garbage collector frees what the roots do not lead to. The roots are
//! the value stack (every frame's variables, and the values an expression
//! is working on), the frames, the script's variables, the statics and the
//! exceptions in flight. Rust code that holds a value while it allocates,
//! such as `Map` holding the List it builds, pushes it on the value stack
//! too (`root`); the instruction that called that code cuts the stack back
//! when it is done.

mod bytecode;
mod bytecode_file;
mod calls;
mod classes;
mod compiler;
pub mod debug;
mod disassemble;
mod display;
mod exceptions;
mod faults;
mod generics;
mod library;
mod numbers;
mod run;
mod values;

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Write;
use std::rc::Rc;

use bazz_check::symbols::{FileId, Program, SymbolId};
use bazz_check::types::{Type, TypeId, TypeTable};
use bazz_check::ParsedFile;
use bazz_syntax::span::Span;

use crate::heap::{Handle, Heap};
use crate::object::Object;
use crate::value::Value;

use bytecode::Compiled;
pub use bytecode_file::{compile_to_bytecode, Bytecode, BAZZ_VERSION, FORMAT_VERSION, MAGIC};
pub(crate) use calls::{After, Call, Prepared, Reply};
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
    /// An exception (spec chapter 10). It goes out through every frame,
    /// running each `finally` and deferred call on its way, until a
    /// `catch` or a `try` expression takes it. Boxed, because it carries a
    /// stack trace and most results are `Ok`.
    Throw(Box<Thrown>),
}

pub(crate) type Run<T> = Result<T, Stop>;

/// One running function, method, constructor, accessor, lambda, initial
/// value, or the script.
pub(crate) struct Frame {
    /// What runs, for the stack trace: `Divide`, `Stack.Pop`, a lambda.
    pub(crate) code: Code,
    /// Where this frame is calling the frame above it, for the stack trace
    /// (`Machine::trace`).
    pub(crate) site: Span,
    /// Where the caller called this frame from: `Machine::at` is put back
    /// to it when the frame ends.
    pub(crate) caller_at: Span,
    /// The file the code comes from: every span is a span of this file.
    pub(crate) file: FileId,
    /// The class whose code runs, for `base(...)`.
    pub(crate) class: Option<SymbolId>,
    /// The declared result, with the type arguments of this call filled in.
    pub(crate) result: Option<TypeId>,
    /// The calls of `defer`, already prepared, in the order they were
    /// deferred; they run backwards when the function returns.
    pub(crate) defers: Vec<Prepared>,
    /// The compiled code, and the next instruction to run in it.
    pub(crate) unit: usize,
    pub(crate) pc: usize,
    /// Where the frame's slots start on the value stack.
    pub(crate) base: usize,
    /// How high the value stack was before the call: it is cut back to
    /// this when the frame ends, and the result pushed.
    pub(crate) return_height: usize,
    pub(crate) this: Option<Value>,
    /// The closure that runs, whose cells `GetCapture` reads.
    pub(crate) closure: Option<Handle>,
    /// The type arguments of a generic call (`generics.rs`).
    pub(crate) types: Vec<(SymbolId, TypeId)>,
    /// Rust code called this frame and waits for its result (`wait`):
    /// the loop returns to it when the frame ends.
    pub(crate) entry: bool,
    /// What happens to the result when the frame returns: handed on, or
    /// one more step of the work that called it, such as building an
    /// object or a `Map` (`calls.rs`, `After`).
    pub(crate) after: After,
    /// How many handlers, caught exceptions and exceptions in flight there
    /// were when the frame started: an exception that leaves it drops the
    /// ones it added.
    pub(crate) handlers: usize,
    pub(crate) caught: usize,
    pub(crate) in_flight: usize,
}

/// A `try` waiting for an exception (`Op::PushHandler`).
pub(crate) struct Handler {
    /// The frame it belongs to, by position.
    pub(crate) frame: usize,
    /// Where the code that takes the exception starts.
    pub(crate) target: usize,
    /// The heights the value stack, `caught` and `in_flight` go back to.
    pub(crate) height: usize,
    pub(crate) caught: usize,
    pub(crate) in_flight: usize,
}

/// The ids of the types the machine names itself, interned before it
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

pub(crate) struct Machine<'a> {
    pub(crate) program: &'a Program,
    /// A copy of the checker's types, which grows while the program runs:
    /// a generic call makes `List<Int>` out of `List<T>` (`generics.rs`).
    pub(crate) types: RefCell<TypeTable>,
    /// The expression being evaluated: where an exception thrown away from
    /// any span, such as reading a field not set yet, points, and where the
    /// next call is made from. The loop sets it from the span of every
    /// instruction (`Unit::spans`).
    pub(crate) at: Span,
    pub(crate) index: Index,
    pub(crate) common: Common,
    pub(crate) code: Rc<Compiled>,
    pub(crate) heap: Heap,
    /// The value stack: the slots of every frame, and above each frame's
    /// slots the values its instructions work on.
    pub(crate) stack: Vec<Value>,
    pub(crate) frames: Vec<Frame>,
    pub(crate) handlers: Vec<Handler>,
    /// The variables of the script, which the functions see too.
    pub(crate) globals: Vec<Value>,
    /// `static readonly` fields and constants, once computed.
    pub(crate) statics: HashMap<SymbolId, Value>,
    /// Exceptions on their way: the one a handler just took, before a
    /// `catch` takes it, and the one going on while a `finally` runs.
    pub(crate) in_flight: Vec<Thrown>,
    /// The exceptions the `catch` blocks being run caught, innermost last:
    /// `throw` alone throws the last one again, with its own trace.
    pub(crate) caught: Vec<Thrown>,
    /// The address of a local of the thread's first function, and how far
    /// from it the stack may grow: the limit that makes a call "the call
    /// stack is full" (`exceptions.rs`, `check_stack`; `stack.rs`).
    pub(crate) stack_base: usize,
    pub(crate) stack_limit: usize,
    pub(crate) out: &'a mut (dyn Write + Send),
    /// `Environment.Args`: the words after the program's name.
    pub(crate) arguments: Vec<String>,
    /// `Environment.ExitCode`: what the program ends with when its script
    /// runs to the end.
    pub(crate) exit_code: i64,
    /// The function `Environment.OnInterrupt` registered (spec chapter 23),
    /// and whether it is running: a second signal waits for no one.
    pub(crate) interrupt: Option<Value>,
    pub(crate) interrupted: bool,
    /// The debugger, when the program runs under one (`debug.rs`).
    pub(crate) debugger: Option<Box<debug::Debugger>>,
    /// Instructions left to a function evaluation of the debugger, while
    /// one runs (`fuelled`): when they are spent it is abandoned
    /// (`debug/evaluation.rs`).
    pub(crate) fuel: u64,
    pub(crate) fuelled: bool,
}

/// The payload `Environment.Exit` unwinds the program's thread with, like
/// a fatal error does: no `finally` block and no deferred call runs.
pub(crate) struct Exit(pub(crate) i64);

/// Runs the script of a checked program, writing what it prints to `out`.
/// An exception nobody caught, or a fatal error, comes back as a
/// `Failure`, which the caller prints with `Failure::render`.
///
/// The program must have no errors. `program` is mutable only so the
/// types the machine needs can be interned before it starts.
pub fn run(
    program: &mut Program,
    files: &[ParsedFile],
    out: &mut (dyn Write + Send),
    options: Options,
) -> Result<(), Failure> {
    run_with_arguments(program, files, out, options, Vec::new()).map(|_| ())
}

/// `run` for a program that gets arguments (`Environment.Args`) and ends
/// with an exit code (spec chapter 16): the code the program ends with,
/// from `0` to `255`.
pub fn run_with_arguments(
    program: &mut Program,
    files: &[ParsedFile],
    out: &mut (dyn Write + Send),
    options: Options,
    arguments: Vec<String>,
) -> Result<u8, Failure> {
    run_keeping_heap(program, files, out, options, Heap::new(), arguments).0
}

/// The instructions the compiler makes for a checked program, as text: what
/// `bazz run --dump-bytecode` prints (docs/06-vm.md, "Reading bytecode").
pub fn disassemble(program: &mut Program, files: &[ParsedFile], options: Options) -> String {
    let (index, common) = classes::prepare(program, files);
    let compiled = compiler::compile(program, files, &index, &common, options);
    disassemble::listing(&compiled, program, files)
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
    arguments: Vec<String>,
) -> (Result<u8, Failure>, Heap) {
    let (index, common) = classes::prepare(program, files);
    let program: &Program = program;
    on_program_thread(move || {
        let code = compiler::compile(program, files, &index, &common, options);
        execute(program, index, common, code, out, heap, arguments, None)
    })
    .unwrap_or_else(|| (Err(no_thread()), Heap::new()))
}

/// Runs `work` on a thread with the stack of a program (`stack.rs`):
/// running a program, and compiling it too, since the compiler recurses
/// as deep as the expressions nest. `None` when the system has no memory
/// for that stack.
pub(crate) fn on_program_thread<T: Send>(work: impl FnOnce() -> T + Send) -> Option<T> {
    let stack = crate::stack::program_stack();
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new()
            .name("bazz".into())
            .stack_size(stack.bytes)
            .spawn_scoped(scope, work)
            .ok()?;
        match worker.join() {
            Ok(finished) => Some(finished),
            // A bug in the machine, not in the program: let it go on.
            Err(payload) => std::panic::resume_unwind(payload),
        }
    })
}

/// No memory for the program's thread: the machine cannot start.
pub(crate) fn no_thread() -> Failure {
    Failure::Fatal {
        message: exceptions::MEMORY_EXHAUSTED.into(),
        trace: Vec::new(),
    }
}

/// The body of the program's thread: runs the script of compiled code,
/// whether it was compiled just now or read from a bytecode file.
// One argument over clippy's limit: the debugger rides along with what a run needs.
#[allow(clippy::too_many_arguments)]
pub(crate) fn execute<'a>(
    program: &'a Program,
    index: Index,
    common: Common,
    code: Compiled,
    out: &'a mut (dyn Write + Send),
    heap: Heap,
    arguments: Vec<String>,
    debugger: Option<Box<debug::Debugger>>,
) -> (Result<u8, Failure>, Heap) {
    let base = 0u8;
    let stack_base = std::hint::black_box(&base) as *const u8 as usize;
    let mut machine = Machine {
        program,
        types: RefCell::new(program.types.clone()),
        at: Span::new(0, 0),
        index,
        common,
        globals: vec![Value::Null; code.globals],
        code: Rc::new(code),
        heap,
        stack: Vec::new(),
        frames: Vec::new(),
        handlers: Vec::new(),
        statics: HashMap::new(),
        in_flight: Vec::new(),
        caught: Vec::new(),
        stack_base,
        // The same size the thread was made with: asked once, kept.
        stack_limit: crate::stack::program_stack().limit(),
        out,
        arguments,
        exit_code: 0,
        interrupt: None,
        interrupted: false,
        debugger,
        fuel: 0,
        fuelled: false,
    };
    // A fatal error unwinds the Rust stack (`exceptions::fatal`); it stops
    // here, where the heap can still be handed back.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| machine.script()));
    let _ = machine.out.flush();
    let result = match result {
        Ok(Ok(())) => Ok(machine.exit_code as u8),
        Ok(Err(Stop::Throw(thrown))) => Err(machine.uncaught(*thrown)),
        Err(payload) => match payload.downcast::<exceptions::Fatal>() {
            Ok(fatal) => Err(fatal.0),
            Err(payload) => match payload.downcast::<Exit>() {
                Ok(exit) => Ok(exit.0 as u8),
                Err(payload) => std::panic::resume_unwind(payload),
            },
        },
    };
    (result, machine.heap)
}

impl<'a> Machine<'a> {
    /// Runs the statements of `main.bazz`, top to bottom.
    fn script(&mut self) -> Run<()> {
        let Some(script) = self.code.script else {
            return Ok(());
        };
        self.debug_start();
        self.run_unit(script, None, Vec::new())?;
        Ok(())
    }

    pub(crate) fn frame(&self) -> &Frame {
        self.frames.last().expect("code runs inside a frame")
    }

    pub(crate) fn frame_mut(&mut self) -> &mut Frame {
        self.frames.last_mut().expect("code runs inside a frame")
    }

    pub(crate) fn type_of(&self, id: TypeId) -> Type {
        self.types.borrow().get(id).clone()
    }

    /// `this`: the object the method or constructor runs on.
    pub(crate) fn this(&self) -> Value {
        self.frame()
            .this
            .expect("the checker allows `this` only where there is an object (E0048)")
    }

    // ----- The heap and its roots -----

    /// Puts a value on the value stack, so the collector keeps it while
    /// Rust code holds it.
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

    /// The roots: the value stack, what every frame holds (`this`, its
    /// closure, its deferred calls, the work waiting for its result), the
    /// script's variables, the statics, the exceptions in flight or
    /// caught, and whatever the object about to be allocated already
    /// points at.
    fn collect(&mut self, incoming: &Object) {
        let mut roots: Vec<Handle> = Vec::new();
        let values = self.stack.iter().chain(&self.globals);
        roots.extend(
            values
                .chain(self.statics.values())
                .chain(&self.interrupt)
                .filter_map(|value| value.handle()),
        );
        for thrown in self.in_flight.iter().chain(&self.caught) {
            thrown.trace_handles(&mut roots);
        }
        for frame in &self.frames {
            roots.extend(frame.this.and_then(Value::handle));
            roots.extend(frame.closure);
            for deferred in &frame.defers {
                deferred.trace(&mut roots);
            }
            frame.after.trace(&mut roots);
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

    /// The text of a value when it is a String, `None` for any other value.
    pub(crate) fn heap_string(&self, value: Value) -> Option<String> {
        match value.handle().map(|handle| self.heap.get(handle)) {
            Some(Object::String(text)) => Some(text.clone()),
            _ => None,
        }
    }

    /// The text of a String value.
    pub(crate) fn string(&self, value: Value) -> &str {
        match value.handle().map(|handle| self.heap.get(handle)) {
            Some(Object::String(text)) => text,
            _ => unreachable!("the checker only lets a String through here"),
        }
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod text_tests;
