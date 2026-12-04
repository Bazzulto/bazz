//! Exceptions while the program runs (spec chapter 10): the stack trace of
//! an exception, the `catch` test, the result of a `try` expression, the
//! report of an exception nobody caught, and the two fatal errors of the
//! machine.
//!
//! Entry points: `Machine::throw_fault` and `Machine::throw_value`
//! (start an exception), `Machine::catches`, `Machine::try_value` and
//! `Machine::try_error` (stop one), `Machine::uncaught` and
//! `Failure::render` (report one), `Machine::check_stack` and
//! `Machine::fatal` (stop the machine). How an exception finds its
//! handler is in `run.rs`, `unwind`.
//!
//! # An exception is a Rust `Result` until the loop sees it
//!
//! An exception starts as `Stop::Throw`, the error of the `Run<T>` that
//! Rust code returns: the library, a getter run by `read_member`, a `throw`
//! instruction. `?` passes it out of the Rust code to the loop, which
//! *unwinds*: it looks for a handler of the running frame, and leaves
//! frames, running their deferred calls, until it finds one (`run.rs`).
//!
//! # A fault becomes an object only when caught
//!
//! The library throws its own exceptions, such as an `IndexError`, from
//! places that only read the heap. So a built-in exception travels as a
//! `Fault`, a class and a message, and becomes an Error object on the heap
//! only when a `catch` or a `try` expression needs one (`materialize`).
//!
//! # Fatal errors do not unwind through Bazz
//!
//! When the call stack is full, or memory is exhausted, no more Bazz code
//! can run: not even a `finally`. So a fatal error does not travel as a
//! `Result`. It ends the program's thread with Rust's own unwinding
//! (`std::panic::resume_unwind`, which prints nothing), and `run` turns it
//! into a `Failure::Fatal`.

use bazz_check::symbols::{FileId, Program, Site, SymbolId};
use bazz_check::types::{BuiltinError, Type, TypeId};
use bazz_syntax::span::Span;

use super::faults::Fault;
use super::{Machine, Run, Stop};
use crate::heap::Handle;
use crate::object::Object;
use crate::value::Value;

/// The message of the fatal error for a full call stack.
pub(crate) const STACK_FULL: &str = "the call stack is full";
/// The message of the fatal error for a full heap.
pub(crate) const MEMORY_EXHAUSTED: &str = "memory is exhausted";

/// More frames than this, and a stack trace shows the innermost and the
/// outermost half of it only, with `...` between them.
const TRACE_SHOWN: usize = 20;

/// What a frame runs, so a stack trace can name it (`Machine::code_name`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Code {
    /// The statements of `main.bazz`.
    Script,
    /// A function or a method.
    Function(SymbolId),
    /// A constructor of this class.
    Constructor(SymbolId),
    /// The `get` or the `set` of this property or indexer.
    Getter(SymbolId),
    Setter(SymbolId),
    Lambda,
    /// The initial value of this field, constant or enum value.
    Value(SymbolId),
}

/// One line of a stack trace, before it is named: the code, and where in
/// it the exception was thrown or the next call made.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Line {
    code: Code,
    file: FileId,
    span: Span,
}

/// What is thrown: an Error object, or a built-in exception not on the
/// heap yet.
#[derive(Clone, Debug)]
pub(crate) enum Exception {
    Object(Value),
    Fault(Fault),
}

/// An exception on its way out, and the calls it was thrown through,
/// innermost first.
#[derive(Clone, Debug)]
pub(crate) struct Thrown {
    pub(crate) error: Exception,
    pub(crate) trace: Vec<Line>,
}

impl Thrown {
    /// The handle of its Error object, for the collector.
    pub(crate) fn trace_handles(&self, found: &mut Vec<Handle>) {
        if let Exception::Object(value) = &self.error {
            found.extend(value.handle());
        }
    }
}

/// One call of a stack trace: the function, and the place in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraceLine {
    /// `Divide`, `Stack.Pop`, `Stack.new`, `Shape.Area.get`, `a lambda`,
    /// `the script`.
    pub function: String,
    pub site: Site,
}

/// Why a program stopped before its end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// An exception left the script: nothing caught it. Every `finally`
    /// and deferred call on its way already ran.
    Uncaught {
        /// `Error`, or a built-in class such as `IndexError`.
        class: String,
        message: String,
        trace: Vec<TraceLine>,
    },
    /// The machine cannot go on: the call stack is full, or memory is
    /// exhausted. Nothing can catch it, and nothing more runs.
    Fatal {
        message: String,
        trace: Vec<TraceLine>,
    },
}

impl Failure {
    pub fn message(&self) -> &str {
        match self {
            Failure::Uncaught { message, .. } | Failure::Fatal { message, .. } => message,
        }
    }

    pub fn trace(&self) -> &[TraceLine] {
        match self {
            Failure::Uncaught { trace, .. } | Failure::Fatal { trace, .. } => trace,
        }
    }

    fn headline(&self) -> String {
        match self {
            Failure::Uncaught { class, message, .. } => format!("uncaught {class}: {message}"),
            Failure::Fatal { message, .. } => format!("fatal error: {message}"),
        }
    }

    /// What `bazz` prints for a program built with `--release`: the
    /// headline and a note, since a release build has no source text and
    /// no positions to make a stack trace from (spec chapter 20).
    pub fn render_release(&self) -> String {
        let headline = self.headline();
        format!(
            "{headline}\nnote: this is a release build, so it has no stack trace; build it without --release to see where\n"
        )
    }

    /// The text `bazz` prints on stderr, in the format of spec chapter
    /// 10: the headline, then one `at` line per call, innermost first.
    /// `sources` holds the text of each file, by `FileId`, and `names` is
    /// how each file is shown, as diagnostics show it.
    pub fn render(&self, sources: &[&str], names: &[String]) -> String {
        let headline = self.headline();
        let lines: Vec<String> = self
            .trace()
            .iter()
            .map(|line| {
                let (file, span) = line.site;
                let position = span.start_position(sources[file]);
                format!(
                    "  at {} ({}:{}:{})",
                    line.function, names[file], position.line, position.column
                )
            })
            .collect();
        let mut text = vec![headline];
        if lines.len() > TRACE_SHOWN {
            let half = TRACE_SHOWN / 2;
            text.extend_from_slice(&lines[..half]);
            text.push("  ...".into());
            text.extend_from_slice(&lines[lines.len() - half..]);
        } else {
            text.extend(lines);
        }
        text.join("\n") + "\n"
    }
}

/// How a stack trace, and the listing of `--dump-bytecode`, name what a
/// frame runs.
pub(crate) fn code_name(program: &Program, code: Code) -> String {
    let symbol = |id: SymbolId| program.symbol(id);
    // A member is named with its class: `Stack.Pop`.
    let qualified = |id: SymbolId| {
        let owner = symbol(id)
            .parent
            .filter(|&owner| program.class_info(owner).is_some());
        match owner {
            Some(owner) => format!("{}.{}", symbol(owner).name, symbol(id).name),
            None => symbol(id).name.clone(),
        }
    };
    match code {
        Code::Script => "the script".into(),
        Code::Function(id) | Code::Value(id) => qualified(id),
        Code::Constructor(class) => format!("{}.new", symbol(class).name),
        Code::Getter(id) => format!("{}.get", qualified(id)),
        Code::Setter(id) => format!("{}.set", qualified(id)),
        Code::Lambda => "a lambda".into(),
    }
}

/// The payload a fatal error unwinds the program's thread with.
pub(crate) struct Fatal(pub(crate) Failure);

impl<'a> Machine<'a> {
    // ----- Throwing -----

    /// The stack trace from here: the innermost frame at `span`, every
    /// other one where it is calling the next.
    pub(crate) fn trace(&self, span: Span) -> Vec<Line> {
        self.frames
            .iter()
            .rev()
            .enumerate()
            .map(|(depth, frame)| Line {
                code: frame.code,
                file: frame.file,
                span: if depth == 0 { span } else { frame.site },
            })
            .collect()
    }

    /// Throws a built-in exception at `span` in the current file.
    pub(crate) fn throw_fault<T>(&self, fault: Fault, span: Span) -> Run<T> {
        Err(Stop::Throw(Box::new(Thrown {
            error: Exception::Fault(fault),
            trace: self.trace(span),
        })))
    }

    /// Throws an Error object at `span`, with a new trace: `throw e`
    /// starts the trace again from here, even for an `e` thrown before.
    pub(crate) fn throw_value<T>(&self, error: Value, span: Span) -> Run<T> {
        Err(Stop::Throw(Box::new(Thrown {
            error: Exception::Object(error),
            trace: self.trace(span),
        })))
    }

    /// The Error object of an exception: the object thrown, or a new one
    /// for a built-in exception.
    pub(crate) fn materialize(&mut self, exception: &Exception) -> Value {
        match exception {
            Exception::Object(value) => self.root(*value),
            Exception::Fault(fault) => self.allocate(Object::Error {
                class: Some(fault.class),
                message: fault.message.clone(),
                inner: Value::Null,
            }),
        }
    }

    /// The class of an exception, as a symbol: `Error`, a built-in class
    /// such as `IndexError`, or a class of the program derived from one.
    pub(crate) fn exception_class(&self, exception: &Exception) -> SymbolId {
        let builtin = |class: Option<BuiltinError>| match class {
            Some(class) => self.program.library[class.name()],
            None => self.program.error_class(),
        };
        match exception {
            Exception::Fault(fault) => builtin(Some(fault.class)),
            Exception::Object(value) => match value.handle().map(|handle| self.heap.get(handle)) {
                Some(Object::Error { class, .. }) => builtin(*class),
                Some(Object::Instance { class, .. }) => *class,
                _ => unreachable!("the checker lets only an Error be thrown"),
            },
        }
    }

    /// The `Failure` of an exception that left the script.
    pub(crate) fn uncaught(&self, thrown: Thrown) -> Failure {
        let class = self.exception_class(&thrown.error);
        let message = match &thrown.error {
            Exception::Fault(fault) => fault.message.clone(),
            Exception::Object(value) => {
                match self.error_part(*value).map(|part| self.heap.get(part)) {
                    Some(Object::Error { message, .. }) => message.clone(),
                    // An object whose `base(message)` never ran.
                    _ => String::new(),
                }
            }
        };
        Failure::Uncaught {
            class: self.program.symbol(class).name.clone(),
            message,
            trace: self.trace_lines(&thrown.trace),
        }
    }

    fn trace_lines(&self, trace: &[Line]) -> Vec<TraceLine> {
        trace
            .iter()
            .map(|line| TraceLine {
                function: code_name(self.program, line.code),
                site: (line.file, line.span),
            })
            .collect()
    }

    // ----- Catching -----

    /// Does a `catch` of type `ty` (with the running type arguments filled
    /// in) take an exception of `class`: is it that class, or derived from
    /// it?
    pub(crate) fn catches(&self, ty: TypeId, class: SymbolId) -> bool {
        let wanted = match self.type_of(self.concrete(ty)) {
            Type::Error => self.program.error_class(),
            Type::BuiltinError(wanted) => self.program.library[wanted.name()],
            Type::Class { symbol, .. } => symbol,
            _ => return false,
        };
        self.program.derives_from(class, wanted)
    }

    /// The class of the exception in flight.
    pub(crate) fn in_flight_class(&self) -> SymbolId {
        let thrown = self.in_flight.last().expect("an exception in flight");
        self.exception_class(&thrown.error)
    }

    /// The types inside the result of a `try` expression of type `ty`: the
    /// tuple, and its elements; no elements for the bare `Error?` of code
    /// that gives nothing.
    fn result_parts(&self, ty: TypeId) -> (TypeId, Option<Vec<TypeId>>) {
        match self.type_of(ty) {
            Type::Result(inside) => match self.type_of(inside) {
                Type::Tuple(elements) => (inside, Some(elements)),
                _ => (inside, None),
            },
            _ => (ty, None),
        }
    }

    /// `try value` when the code gave `value` (spec chapter 9). A result is
    /// a tuple of the values with the Error last, or the bare `Error?` of
    /// code that gives nothing. A value that is a result already stays
    /// one; a tuple gets the Error after its values.
    pub(crate) fn try_value(&mut self, ty: TypeId, inner: TypeId, value: Value) -> Value {
        let ty = self.concrete(ty);
        let inner_type = self.concrete(inner);
        let (tuple, elements) = self.result_parts(ty);
        if matches!(self.type_of(inner_type), Type::Result(_)) {
            return value;
        }
        let Some(elements) = elements else {
            // Code that gives nothing: its result is a bare `Error?`.
            return Value::Null;
        };
        let values = match self.type_of(inner_type) {
            Type::Tuple(_) => self.tuple_items(value),
            _ => vec![value],
        };
        let mut items: Vec<Value> = values
            .into_iter()
            .zip(&elements)
            .map(|(item, &element)| self.store(item, Some(element)))
            .collect();
        items.push(Value::Null);
        self.allocate(Object::Tuple { ty: tuple, items })
    }

    /// `try value` when the code threw the exception in flight: a result
    /// with `null` for every value, and the Error last.
    pub(crate) fn try_error(&mut self, ty: TypeId) -> Value {
        let ty = self.concrete(ty);
        let (tuple, elements) = self.result_parts(ty);
        let thrown = self
            .in_flight
            .last()
            .expect("an exception in flight")
            .clone();
        let error = self.materialize(&thrown.error);
        self.in_flight.pop();
        let Some(elements) = elements else {
            return error;
        };
        let mut items = vec![Value::Null; elements.len() - 1];
        items.push(error);
        self.allocate(Object::Tuple { ty: tuple, items })
    }

    // ----- Fatal errors -----

    /// Stops the machine: no `catch`, `finally` or deferred call runs. The
    /// trace starts at the expression being evaluated.
    pub(crate) fn fatal(&self, message: &str) -> ! {
        let failure = Failure::Fatal {
            message: message.into(),
            trace: self.trace_lines(&self.trace(self.at)),
        };
        std::panic::resume_unwind(Box::new(Fatal(failure)))
    }

    /// The call stack is full when this thread's stack has grown past its
    /// limit (`stack.rs`: its size less a share kept free). How far it has
    /// grown is
    /// the distance from the address of a local of the thread's first
    /// function to the address of a local here: a stack is one block of
    /// memory, and every call takes the next part of it. Asking before
    /// every call, and before every step of a value shown or compared
    /// (they nest as deep as the value), turns what would crash the Rust
    /// stack into a fatal error with a trace.
    pub(crate) fn check_stack(&self) {
        let here = 0u8;
        let here = std::hint::black_box(&here) as *const u8 as usize;
        if self.stack_base.abs_diff(here) > self.stack_limit {
            self.fatal(STACK_FULL);
        }
    }
}
