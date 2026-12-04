//! Static state, and *function evaluation*: how the debugger reads what
//! is not a plain field of a frame.
//!
//! Entry points: `Machine::static_state`, `compute`, `resolve_type`,
//! `getter_symbols`, `class_statics` and `spend_fuel`. `expression.rs`
//! and `inspect.rs` call them.
//!
//! # Three ways to read a value, from safest to riskiest
//!
//! 1. **A stored value.** A local, a global, a field of an object, an auto
//!    property (`Name: String { get; set; }`, whose value the compiler
//!    keeps in a slot) and a static field that was already read once are
//!    just numbers and objects in the machine. Looking at them touches
//!    nothing. This is all `expression.rs` did before.
//! 2. **Host state.** `Environment.Args` has no slot in the program: Rust
//!    answers it from `Machine::arguments`. The same goes for
//!    `DateTime.UtcNow` or `Terminal.Width`. Only an explicit allow-list
//!    (`NATIVE_STATICS`) of such properties is read: each one has no
//!    effect on the world. Anything else the library does (`Console.Read`,
//!    `Directory.Delete`) is a method, and methods are never called.
//! 3. **Function evaluation.** A computed property (`Area: Float { get {
//!    return ... } }`) or the initial value of a `static readonly` field
//!    that no one has read yet has no stored value: the value *is* the
//!    result of running code. The debugger runs it, as the .NET and Java
//!    debuggers do.
//!
//! # Why running code while stopped is risky
//!
//! The machine is stopped in the middle of the program's work: frames are
//! on the stack, a `try` may be open, an exception may be in flight, and
//! the collector has a heap full of objects that only the stack knows
//! about. Running the getter of a property on top of that can:
//!
//! - **never end** (`get { while true {} }`): the program would hang
//!   inside the debugger and the client could not even stop it;
//! - **throw**, and an exception that nothing catches would end the
//!   program as if you had done it;
//! - **stop at a breakpoint** inside the getter, which would need a second
//!   stopped state inside the first;
//! - **move the collector**, which frees objects the client still shows;
//! - **write** to a field or a global, because a getter is code like any
//!   other. This one cannot be undone: see "What is not restored".
//!
//! # What the guard guarantees
//!
//! `guarded` is the only place that runs program code for the debugger:
//!
//! - **A budget.** The instructions are counted (`FUEL` in `run.rs`: a
//!   third copy of the loop, so a program that is not being evaluated pays
//!   nothing). At `BUDGET` instructions the evaluation is abandoned with a
//!   Rust unwind and the client is told. A program that loops in a
//!   *library call* that never returns, like `Thread.Sleep`, is not
//!   counted: only instructions of Bazz code are.
//! - **No stops.** The debugger is taken out of the machine while it is
//!   stopped, so the loop that runs the getter is the one with no debugger
//!   in it: no breakpoint, no step, no pause.
//! - **Errors stay in the evaluation.** An exception that leaves the getter
//!   (or a fatal error such as a full call stack, or `Environment.Exit`)
//!   becomes the answer: `evaluate` fails with its message. The program is
//!   not ended and is still stopped where it was.
//! - **The machine is put back.** The frames, the value stack, the open
//!   `try` blocks, the exceptions in flight or caught, the position of the
//!   last instruction and the static values are cut back to what they were
//!   before, so the program continues as if nothing had run.
//! - **The collector keeps what the client holds.** Everything the client
//!   was shown (`Debugger::references`) and everything evaluations gave
//!   (`Debugger::pinned`) is put on the value stack for the duration, so
//!   a collection inside the getter frees none of it.
//!
//! # What is not restored
//!
//! The *data* of the program. A getter that adds to a list, assigns a
//! field or prints with `Console.WriteLine` has done it, and the debugger
//! cannot take it back: what it printed is already in the program's output
//! and what it wrote is in the heap. Getters are meant to be pure, and the
//! client can switch evaluation off (`Settings::getters`) for the ones that
//! are not. The initial value of a `static readonly` field is the same
//! case: it is run, but its result is not kept, so the program's own first
//! read runs it again, in its own time.
//!
//! # How it differs from reading a field
//!
//! A field read is a lookup in memory: it cannot fail, cannot take time
//! and cannot be seen by the program. A function evaluation is a call
//! made behind the program's back, so it needs a guard, a budget and a
//! way to undo itself. That is why a computed property appears lazily in
//! the Variables view (a click runs it) and why `evaluateGetters` exists.

use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};

use bazz_check::symbols::{SymbolId, SymbolKind};

use super::inspect::Reference;
use super::{Debugger, Variable};
use crate::value::Value;
use crate::vm::exceptions::{Code, Fatal};
use crate::vm::{Exit, Machine, Run, Stop};

/// How many instructions of Bazz code one evaluation may run. A getter
/// that needs more than two million is not a getter, it is a program.
pub(super) const BUDGET: u64 = 2_000_000;

/// The payload an evaluation that spent its budget unwinds with, like
/// `Exit` and `Fatal` do.
pub(crate) struct BudgetSpent;

/// The properties of the library that are native (Rust answers them) and
/// are read without effect on the world: the program's arguments and exit
/// code, the clock, the terminal's size and the fixed values. Any other
/// native property is refused by `evaluate`, so a future `Random.Next`
/// property would not be called by hovering over it.
pub(super) const NATIVE_STATICS: &[(&str, &str)] = &[
    ("Environment", "Args"),
    ("Environment", "ExitCode"),
    ("DateTime", "UtcNow"),
    ("DateTime", "UnixEpoch"),
    ("DateTimeLocal", "Now"),
    ("Duration", "Zero"),
    ("Time", "Midnight"),
    ("Timezone", "Utc"),
    ("Timezone", "Local"),
    ("Terminal", "IsInputTerminal"),
    ("Terminal", "IsOutputTerminal"),
    ("Terminal", "IsErrorTerminal"),
    ("Terminal", "Width"),
    ("Terminal", "Height"),
    ("Terminal", "ColorEnabled"),
    ("JsonValue", "Null"),
];

/// The library classes the Statics view lists under "Bazzulto": the ones
/// with something in `NATIVE_STATICS`, and `Math`, whose constants are
/// `static readonly` fields with a literal for a value.
const LIBRARY_STATICS: &[&str] = &[
    "Environment",
    "Math",
    "DateTime",
    "DateTimeLocal",
    "Duration",
    "Time",
    "Timezone",
    "Terminal",
    "JsonValue",
];

/// The namespace of the library: no program may declare it.
const LIBRARY_NAMESPACE: &str = "Bazzulto";

/// `Bazzulto` and the namespaces inside it (`Bazzulto.Text.Json`).
fn in_library_namespace(name: &str) -> bool {
    name == LIBRARY_NAMESPACE || name.starts_with("Bazzulto.")
}

/// What has to run to know a value.
#[derive(Clone, Copy, Debug)]
pub(super) enum Computation {
    /// The `get` of a property, on an object or (`None`) on a class.
    Getter(Option<Value>, SymbolId),
    /// The initial value of a static field or a constant no one read yet.
    Initializer(SymbolId),
    /// A native property of the allow-list.
    Native(SymbolId),
}

impl Computation {
    pub(super) fn symbol(&self) -> SymbolId {
        match *self {
            Computation::Getter(_, symbol)
            | Computation::Initializer(symbol)
            | Computation::Native(symbol) => symbol,
        }
    }
}

/// What a static member holds right now.
pub(super) enum Stored {
    Ready(Value),
    Compute(Computation),
}

impl<'a> Machine<'a> {
    // ----- Counting instructions -----

    /// Called before each instruction of a function evaluation.
    pub(crate) fn spend_fuel(&mut self) {
        if self.fuel == 0 {
            resume_unwind(Box::new(BudgetSpent));
        }
        self.fuel -= 1;
    }

    // ----- Finding types -----

    /// A class of the library: declared in a file of the namespace
    /// `Bazzulto`, or built in (`Int`, `List`).
    fn is_library(&self, class: SymbolId) -> bool {
        let name = self.program.symbol(class).name.as_str();
        let built_in = self.program.library.get(name) == Some(&class);
        let declared = self
            .program
            .symbol(class)
            .parent
            .is_some_and(|parent| in_library_namespace(&self.program.symbol(parent).name));
        built_in || declared
    }

    /// The library class called `name`.
    pub(super) fn find_library_class(&self, name: &str) -> Option<SymbolId> {
        let declared = self
            .program
            .namespaces
            .iter()
            .filter(|namespace| in_library_namespace(&namespace.name))
            .find_map(|namespace| namespace.declarations.get(name).copied());
        declared.or_else(|| self.program.library.get(name).copied())
    }

    /// Is `member` declared by the library?
    fn in_library(&self, member: SymbolId) -> bool {
        self.program
            .symbol(member)
            .parent
            .is_some_and(|class| self.is_library(class))
    }

    /// The namespace a frame's code belongs to, as a symbol.
    fn frame_namespace(&self, frame: usize) -> Option<SymbolId> {
        let mut at = match self.frames[frame].code {
            Code::Function(id)
            | Code::Constructor(id)
            | Code::Getter(id)
            | Code::Setter(id)
            | Code::Value(id) => Some(id),
            Code::Script | Code::Lambda => None,
        };
        while let Some(id) = at {
            if matches!(self.program.symbol(id).kind, SymbolKind::Namespace(_)) {
                return Some(id);
            }
            at = self.program.symbol(id).parent;
        }
        None
    }

    /// The class, struct or enum a bare name stands for: yours before the
    /// library's, as name lookup does (spec chapter 11). Two namespaces
    /// that declare the same name are told apart by the frame's own
    /// namespace; with neither, the name must be written with its
    /// namespace (`Geo.Point`).
    pub(super) fn resolve_type(
        &self,
        frame: usize,
        name: &str,
    ) -> Result<Option<SymbolId>, String> {
        let found: Vec<SymbolId> = self
            .program
            .namespaces
            .iter()
            .filter(|namespace| !in_library_namespace(&namespace.name))
            .filter_map(|namespace| namespace.declarations.get(name).copied())
            .filter(|&symbol| self.program.class_info(symbol).is_some())
            .collect();
        match found.as_slice() {
            [] => Ok(self.find_library_class(name)),
            [only] => Ok(Some(*only)),
            several => {
                let mine = self.frame_namespace(frame);
                let own: Vec<SymbolId> = several
                    .iter()
                    .copied()
                    .filter(|&symbol| self.program.symbol(symbol).parent == mine)
                    .collect();
                match own.as_slice() {
                    [one] => Ok(Some(*one)),
                    _ => Err(format!(
                        "`{name}` is declared in several namespaces: write it with its namespace"
                    )),
                }
            }
        }
    }

    /// Is `path` a namespace, or the start of one (`MyApp` of `MyApp.Geo`)?
    pub(super) fn is_namespace(&self, path: &str) -> bool {
        let prefix = format!("{path}.");
        !path.is_empty()
            && self
                .program
                .namespaces
                .iter()
                .any(|namespace| namespace.name == path || namespace.name.starts_with(&prefix))
    }

    /// The class `path.name` names, when `path` is a namespace.
    pub(super) fn namespace_member(&self, path: &str, name: &str) -> Option<SymbolId> {
        let declared = self
            .program
            .namespaces
            .iter()
            .find(|namespace| namespace.name == path)
            .and_then(|namespace| namespace.declarations.get(name).copied());
        let found = match path == LIBRARY_NAMESPACE {
            true => declared.or_else(|| self.find_library_class(name)),
            false => declared,
        }?;
        self.program.class_info(found).map(|_| found)
    }

    // ----- Static state -----

    /// What `class.name` holds, looking through its bases.
    pub(super) fn static_state(&self, class: SymbolId, name: &str) -> Result<Stored, String> {
        let member = self.program.find_member(class, name).ok_or_else(|| {
            let class = &self.program.symbol(class).name;
            format!("`{class}` has no member `{name}`")
        })?;
        let symbol = self.program.symbol(member);
        match symbol.kind {
            SymbolKind::EnumValue => Ok(Stored::Ready(Value::Enum(member))),
            SymbolKind::Field | SymbolKind::Const => {
                if matches!(symbol.kind, SymbolKind::Field) && !self.is_static(member) {
                    return Err(format!("`{name}` belongs to each object, not to the class"));
                }
                match self.statics.get(&member) {
                    Some(&value) => Ok(Stored::Ready(value)),
                    None if self.code.values.contains_key(&member) => {
                        Ok(Stored::Compute(Computation::Initializer(member)))
                    }
                    None => Ok(Stored::Ready(Value::Null)),
                }
            }
            SymbolKind::Property => {
                if !self.is_static(member) {
                    return Err(format!("`{name}` belongs to each object, not to the class"));
                }
                if self.index.natives.contains(&member) {
                    return match self.native_allowed(member) {
                        true => Ok(Stored::Compute(Computation::Native(member))),
                        false => Err(format!(
                            "`{name}` is a native property that is not on the debugger's list of safe ones"
                        )),
                    };
                }
                match self.code.getters.contains_key(&member) {
                    true => Ok(Stored::Compute(Computation::Getter(None, member))),
                    // An auto property keeps its value among the statics.
                    false => Ok(Stored::Ready(
                        self.statics.get(&member).copied().unwrap_or(Value::Null),
                    )),
                }
            }
            SymbolKind::Method => Err(format!("`{name}` is a method: methods are not called here")),
            _ => Err(format!("`{name}` is not a value")),
        }
    }

    fn native_allowed(&self, member: SymbolId) -> bool {
        let symbol = self.program.symbol(member);
        let Some(class) = symbol.parent else {
            return false;
        };
        let class = self.program.symbol(class).name.as_str();
        NATIVE_STATICS
            .iter()
            .any(|(owner, name)| *owner == class && *name == symbol.name)
    }

    // ----- Computed properties of objects -----

    /// The computed properties (those with a `get` body) an object has,
    /// from its class up, the most derived declaration of each name, as
    /// the symbol that runs for this object.
    pub(super) fn getter_symbols(&self, value: Value) -> Vec<SymbolId> {
        let mut at = self.class_of(value);
        let mut found: Vec<(String, SymbolId)> = Vec::new();
        while let Some(info) = at.and_then(|class| self.program.class_info(class)) {
            let mut here: Vec<(&String, &SymbolId)> = info.members.iter().collect();
            here.sort();
            for (name, &member) in here {
                let property = matches!(self.program.symbol(member).kind, SymbolKind::Property);
                if property && !self.is_static(member) && !found.iter().any(|(n, _)| n == name) {
                    let running = self.dispatch(value, member);
                    if self.code.getters.contains_key(&running) {
                        found.push((name.clone(), running));
                    }
                }
            }
            at = info.base;
        }
        found.into_iter().map(|(_, symbol)| symbol).collect()
    }

    /// The property `name` of an object when it is computed.
    pub(super) fn getter_named(&self, value: Value, name: &str) -> Option<SymbolId> {
        self.getter_symbols(value)
            .into_iter()
            .find(|&symbol| self.program.symbol(symbol).name == name)
    }

    // ----- Running it -----

    /// Runs what `what` says and gives its value, or why it could not.
    pub(super) fn compute(
        &mut self,
        debugger: &mut Debugger,
        what: Computation,
    ) -> Result<Value, String> {
        let trusted = match what {
            Computation::Native(_) => true,
            Computation::Initializer(symbol) => self.in_library(symbol),
            Computation::Getter(..) => false,
        };
        if !trusted && !debugger.settings.getters {
            return Err(
                "evaluating properties is off (the launch setting `evaluateGetters`)".into(),
            );
        }
        let name = self.program.symbol(what.symbol()).name.clone();
        self.guarded(debugger, &name, move |machine| match what {
            Computation::Getter(this, property) => {
                let unit = machine.code.getters[&property];
                machine.run_unit(unit, this, Vec::new())
            }
            Computation::Initializer(symbol) => {
                let unit = machine.code.values[&symbol];
                machine.run_unit(unit, None, Vec::new())
            }
            Computation::Native(property) => {
                let reply = machine.native_member(property, None, Vec::new())?;
                machine.wait(reply)
            }
        })
    }

    /// Runs `run` on top of the stopped machine and puts the machine back
    /// (the guarantees are in the top of this file).
    fn guarded(
        &mut self,
        debugger: &mut Debugger,
        name: &str,
        run: impl FnOnce(&mut Machine<'a>) -> Run<Value>,
    ) -> Result<Value, String> {
        let frames = self.frames.len();
        let stack = self.stack.len();
        let handlers = self.handlers.len();
        let in_flight = self.in_flight.len();
        let caught = self.caught.len();
        let at = self.at;
        let statics = self.statics.clone();

        // What the client holds stays alive while the collector may run.
        let mut roots: Vec<Value> = debugger.pinned.clone();
        for reference in &debugger.references {
            match *reference {
                Reference::Value(value) => roots.push(value),
                Reference::Computed(Computation::Getter(Some(this), _)) => roots.push(this),
                _ => {}
            }
        }
        self.stack.extend(roots);

        self.fuel = BUDGET;
        self.fuelled = true;
        let outcome = catch_unwind(AssertUnwindSafe(|| run(self)));
        self.fuelled = false;

        let answer = match outcome {
            Ok(Ok(value)) => Ok(value),
            Ok(Err(Stop::Throw(thrown))) => Err(format!(
                "`{name}` threw {}",
                self.describe_thrown(&thrown)
            )),
            Err(payload) if payload.is::<BudgetSpent>() => Err(format!(
                "`{name}` ran more than {BUDGET} instructions and was stopped: does it loop for ever?"
            )),
            Err(payload) if payload.is::<Exit>() => {
                Err(format!("`{name}` called Environment.Exit: it was ignored"))
            }
            Err(payload) => match payload.downcast::<Fatal>() {
                Ok(fatal) => Err(format!("`{name}` failed: {}", fatal_message(&fatal))),
                Err(payload) => resume_unwind(payload),
            },
        };

        self.frames.truncate(frames);
        self.stack.truncate(stack);
        self.handlers.truncate(handlers);
        self.in_flight.truncate(in_flight);
        self.caught.truncate(caught);
        self.at = at;
        self.statics = statics;
        if let Ok(value) = answer {
            debugger.pinned.push(value);
        }
        answer
    }

    // ----- Listing statics -----

    /// The static members of a class, by name: the ones the Statics view
    /// shows.
    fn static_names(&self, class: SymbolId) -> Vec<String> {
        let Some(info) = self.program.class_info(class) else {
            return Vec::new();
        };
        let mut names: Vec<String> = info
            .members
            .iter()
            .filter(|&(_, &member)| match self.program.symbol(member).kind {
                SymbolKind::Const => true,
                SymbolKind::Field | SymbolKind::Property => self.is_static(member),
                _ => false,
            })
            .map(|(name, _)| name.clone())
            .collect();
        names.sort();
        names
    }

    /// The classes of the program that have static state.
    pub(super) fn classes_with_statics(&self) -> Vec<SymbolId> {
        let mut classes: Vec<SymbolId> = self
            .program
            .symbol_ids()
            .filter(|&id| {
                matches!(self.program.symbol(id).kind, SymbolKind::Class(_))
                    && !self.is_library(id)
                    && self.program.symbol(id).site.is_some()
                    && !self.static_names(id).is_empty()
            })
            .collect();
        classes.sort_by_key(|&id| self.program.symbol(id).name.clone());
        classes
    }

    /// The library classes the Statics view lists.
    pub(super) fn library_statics(&self) -> Vec<SymbolId> {
        LIBRARY_STATICS
            .iter()
            .filter_map(|name| self.find_library_class(name))
            .collect()
    }

    /// The static members of a class as the client shows them. The
    /// library's and the ones already stored are read now; a property of
    /// yours is a lazy variable, run when the client asks.
    pub(super) fn class_statics(
        &mut self,
        debugger: &mut Debugger,
        class: SymbolId,
    ) -> Vec<Variable> {
        let library = self.is_library(class);
        let mut shown = Vec::new();
        for name in self.static_names(class) {
            let Ok(stored) = self.static_state(class, &name) else {
                continue;
            };
            let variable = match stored {
                Stored::Ready(value) => self.variable(debugger, name, value),
                Stored::Compute(what) if library => self.computed_variable(debugger, name, what),
                Stored::Compute(what) => self.lazy_variable(debugger, name, what),
            };
            shown.push(variable);
        }
        shown
    }

    /// A variable for something that has to run: its code runs now.
    pub(super) fn computed_variable(
        &mut self,
        debugger: &mut Debugger,
        name: String,
        what: Computation,
    ) -> Variable {
        match self.compute(debugger, what) {
            Ok(value) => self.variable(debugger, name, value),
            Err(message) => Variable {
                name,
                value: format!("<{message}>"),
                type_name: String::new(),
                reference: 0,
                lazy: false,
            },
        }
    }

    /// A variable for something that has to run: its code runs when the
    /// client expands it, unless evaluation is off.
    pub(super) fn lazy_variable(
        &mut self,
        debugger: &mut Debugger,
        name: String,
        what: Computation,
    ) -> Variable {
        let type_name = self
            .program
            .symbol_types
            .get(&what.symbol())
            .map(|&ty| self.type_name(ty))
            .unwrap_or_default();
        if !debugger.settings.getters {
            return Variable {
                name,
                value: "<evaluating properties is off>".into(),
                type_name,
                reference: 0,
                lazy: false,
            };
        }
        let reference = self.reference(debugger, Reference::Computed(what));
        Variable {
            name,
            value: String::new(),
            type_name,
            reference,
            lazy: true,
        }
    }
}

fn fatal_message(fatal: &Fatal) -> String {
    match &fatal.0 {
        crate::vm::Failure::Fatal { message, .. } => message.clone(),
        crate::vm::Failure::Uncaught { class, message, .. } => format!("{class}: {message}"),
    }
}
