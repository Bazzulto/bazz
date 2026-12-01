//! Exceptions while the program runs (spec chapter 10): `throw`, `try`
//! with `catch` and `finally`, the `try` expression, the stack trace of an
//! exception nobody caught, and the two fatal errors of the machine.
//!
//! Entry points: `Interpreter::throw_fault` and `Interpreter::throw_value`
//! (start an exception), `Interpreter::try_statement` and
//! `Interpreter::try_expression` (stop one), `Interpreter::uncaught` and
//! `Failure::render` (report one), `Interpreter::check_stack` and
//! `Interpreter::fatal` (stop the machine).
//!
//! # Unwinding is a Rust `Result`
//!
//! An exception is `Stop::Throw`, the error of the `Run<T>` every
//! statement and expression returns. `?` passes it to the caller, and the
//! caller's caller, so it goes out of expressions, statements and calls
//! with no extra machinery: that is *unwinding*. Three places look at it
//! on its way:
//!
//! - a `try` statement whose `catch` fits it stops it there;
//! - a `finally` runs, then the exception goes on (`try_statement`);
//! - a call runs its deferred calls, then the exception goes on
//!   (`call_body` in `calls.rs`).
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

use bazz_check::symbols::{FileId, Site, SymbolId};
use bazz_check::types::{BuiltinError, Type};
use bazz_check::ParsedFile;
use bazz_syntax::ast::{Block, Catch, Expression};
use bazz_syntax::span::Span;

use super::faults::Fault;
use super::{Flow, Interpreter, Run, Stop};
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

/// What a frame runs, so a stack trace can name it (`Interpreter::code_name`).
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

    /// The text `bazz` prints on stderr, in the format of spec chapter
    /// 10: the headline, then one `at` line per call, innermost first.
    /// `names` is how each file is shown, as diagnostics show it.
    pub fn render(&self, files: &[ParsedFile], names: &[String]) -> String {
        let headline = match self {
            Failure::Uncaught { class, message, .. } => format!("uncaught {class}: {message}"),
            Failure::Fatal { message, .. } => format!("fatal error: {message}"),
        };
        let lines: Vec<String> = self
            .trace()
            .iter()
            .map(|line| {
                let (file, span) = line.site;
                let position = span.start_position(&files[file].source);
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

/// The payload a fatal error unwinds the program's thread with.
pub(crate) struct Fatal(pub(crate) Failure);

impl<'a> Interpreter<'a> {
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

    /// `throw value`, or `throw` alone, which throws the exception the
    /// innermost `catch` running caught, with the trace it had.
    pub(crate) fn throw_statement(
        &mut self,
        value: Option<&'a Expression>,
        span: Span,
    ) -> Run<Flow> {
        match value {
            Some(value) => {
                let error = self.eval(value)?;
                self.throw_value(error, span)
            }
            None => {
                let thrown = self
                    .caught
                    .last()
                    .cloned()
                    .expect("the checker allows `throw` alone only inside `catch` (E0072)");
                Err(Stop::Throw(Box::new(thrown)))
            }
        }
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
    fn exception_class(&self, exception: &Exception) -> SymbolId {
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
                function: self.code_name(line.code),
                site: (line.file, line.span),
            })
            .collect()
    }

    /// How a stack trace names what a frame runs.
    fn code_name(&self, code: Code) -> String {
        let symbol = |id: SymbolId| self.program.symbol(id);
        // A member is named with its class: `Stack.Pop`.
        let qualified = |id: SymbolId| {
            let owner = symbol(id)
                .parent
                .filter(|&owner| self.program.class_info(owner).is_some());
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

    // ----- Catching -----

    /// `try { ... } catch (e: T) { ... } finally { ... }`.
    ///
    /// The block runs. An exception from it goes to the first `catch`
    /// whose class it is, or derives from; an exception the catches do not
    /// fit, or one thrown inside a `catch`, goes on. Then the `finally`
    /// runs, whatever happened: normal end, `return`, `break`, `continue`,
    /// or an exception. If the `finally` throws,
    /// its exception replaces what was going on (spec chapter 10).
    pub(crate) fn try_statement(
        &mut self,
        body: &'a Block,
        catches: &'a [Catch],
        finally: Option<&'a Block>,
    ) -> Run<Flow> {
        let outcome = match self.in_scope(|this| this.statements(&body.statements)) {
            Err(Stop::Throw(thrown)) => {
                let class = self.exception_class(&thrown.error);
                match catches.iter().find(|catch| self.catches(catch, class)) {
                    Some(catch) => self.run_catch(catch, *thrown),
                    None => Err(Stop::Throw(thrown)),
                }
            }
            outcome => outcome,
        };
        let Some(finally) = finally else {
            return outcome;
        };
        let rooted = self.in_flight.len();
        let carried = match &outcome {
            Ok(Flow::Return(value)) => Some(*value),
            Err(Stop::Throw(thrown)) => match thrown.error {
                Exception::Object(value) => Some(value),
                Exception::Fault(_) => None,
            },
            _ => None,
        };
        self.in_flight.extend(carried);
        let after = self.in_scope(|this| this.statements(&finally.statements));
        self.in_flight.truncate(rooted);
        match after {
            // The checker lets nothing jump out of a `finally` (E0076).
            Ok(_) => outcome,
            Err(stop) => Err(stop),
        }
    }

    /// Does `catch` take an exception of `class`: is it that class, or
    /// derived from it?
    fn catches(&self, catch: &Catch, class: SymbolId) -> bool {
        let ty = self.written_type(self.file(), catch.ty.span);
        let wanted = match self.type_of(ty) {
            Type::Error => self.program.error_class(),
            Type::BuiltinError(wanted) => self.program.library[wanted.name()],
            Type::Class { symbol, .. } => symbol,
            _ => return false,
        };
        self.program.derives_from(class, wanted)
    }

    /// Runs `catch` with the exception it caught, which `throw` alone
    /// throws again from inside it.
    fn run_catch(&mut self, catch: &'a Catch, mut thrown: Thrown) -> Run<Flow> {
        let error = self.materialize(&thrown.error);
        thrown.error = Exception::Object(error);
        self.caught.push(thrown);
        let outcome = self.in_scope(|this| {
            if this.text(catch.name) != "_" {
                let symbol = this
                    .symbol_at(catch.name)
                    .expect("a catch name has a symbol");
                this.declare(symbol, error);
            }
            this.statements(&catch.body.statements)
        });
        self.caught.pop();
        outcome
    }

    /// `try value`: the value, or the exception it threw, as a result
    /// (spec chapter 9). A result is a tuple of the values with the Error
    /// last, or the bare `Error?` of code that gives nothing. A value that
    /// is a result already stays one; a tuple gets the Error after its
    /// values.
    pub(crate) fn try_expression(&mut self, inner: &'a Expression, span: Span) -> Run<Value> {
        let ty = self.type_at(span);
        let inner_type = self.type_at(inner.span);
        // The tuple inside the result, and its elements; none for `Error?`.
        let (tuple, elements) = match self.type_of(ty) {
            Type::Result(inside) => match self.type_of(inside) {
                Type::Tuple(elements) => (inside, Some(elements)),
                _ => (inside, None),
            },
            _ => (ty, None),
        };
        match self.eval(inner) {
            Ok(value) if matches!(self.type_of(inner_type), Type::Result(_)) => Ok(value),
            Ok(value) => {
                let Some(elements) = elements else {
                    // Code that gives nothing: its result is a bare `Error?`.
                    return Ok(Value::Null);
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
                Ok(self.allocate(Object::Tuple { ty: tuple, items }))
            }
            Err(Stop::Throw(thrown)) => {
                let error = self.materialize(&thrown.error);
                let Some(elements) = elements else {
                    return Ok(error);
                };
                let mut items = vec![Value::Null; elements.len() - 1];
                items.push(error);
                Ok(self.allocate(Object::Tuple { ty: tuple, items }))
            }
        }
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
