//! The debugger of the machine: stops at statements, breakpoints, steps,
//! and lets a client look at the stack and the variables.
//!
//! Entry points: `channel`, which makes the two ends of a debugging
//! session (`Link` for the client, `Host` for the machine), `debug_program`
//! and `Bytecode::debug`, which run a program under a `Host`. The client is
//! `bazz debug` (a Debug Adapter Protocol server), spec chapter 20.
//!
//! # Zero cost when not debugging
//!
//! The loop of `run.rs` is written once and compiled twice: `run_loop::<false>`
//! is the loop you always had, with no debugger code in it, and
//! `run_loop::<true>` calls `debug_instruction` before each instruction.
//! `execute` picks one when it starts, by asking whether the machine has a
//! debugger. A program that is not debugged runs the first copy.
//!
//! # What a stop is
//!
//! A debugger stops *between statements*. The compiler notes where each
//! statement starts (`DebugInfo::statements`), so the machine looks up, for
//! each instruction, whether a statement starts there. If it does, and the
//! line is not the one the machine just left, it asks: is there a
//! breakpoint on this line, or does the step in progress end here?
//!
//! - **step in** stops at the next statement of any frame;
//! - **step over** at the next statement of this frame or of one below it
//!   (the frame count did not grow);
//! - **step out** at the next statement of a frame below this one.
//!
//! Two kinds of stop are not at a statement: a **pause** (the client sets a
//! flag that the machine reads before every instruction) and an
//! **exception**, which stops where it was thrown, before the machine
//! starts to unwind, so the stack is still there to look at.
//!
//! # A stopped machine serves requests
//!
//! While stopped, the program's thread waits for commands from the client
//! and answers them with the machine at hand: the stack trace, the scopes,
//! the variables and `evaluate` (`inspect.rs`, `expression.rs`). The
//! machine runs no Bazz code to answer: a `ToString` that you wrote is not
//! called to show an object, so looking never changes the program.
//!
//! The one exception is *function evaluation* (`evaluation.rs`): a
//! computed property you ask for by name is run, in a guarded way, and the
//! machine is put back as it was. It is on by default and the client can
//! turn it off (`Settings::getters`).
//!
//! The client talks to the machine over two channels, and over `Shared`,
//! a few atomics and the breakpoints, which it can change while the program
//! runs.

mod evaluation;
mod expression;
mod inspect;

use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use bazz_check::symbols::Program;
use bazz_check::ParsedFile;

use super::bytecode::Compiled;
use super::{
    classes, compiler, execute, no_thread, on_program_thread, Bytecode, Exit, Failure, Machine,
    Options, Thrown,
};
use crate::heap::Heap;

/// How the client asks the machine to go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resume {
    Continue,
    /// To the next statement of this frame, or of a caller.
    Over,
    /// To the next statement anywhere.
    In,
    /// To the next statement of the caller.
    Out,
}

/// Why the machine stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopReason {
    Entry,
    Breakpoint,
    Step,
    Pause,
    Exception,
}

/// A line breakpoint. `line` is a line that has code (the client finds
/// the nearest one from `Ready`), counted from 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineBreakpoint {
    pub id: u64,
    pub file: usize,
    pub line: usize,
    /// An expression, evaluated in the frame: the breakpoint stops only
    /// when it gives `true`.
    pub condition: Option<String>,
    /// `5`, `==5`, `>=5`, `>5`, `<5` or `%5`: which hits stop.
    pub hit_condition: Option<String>,
}

/// What the client can change while the program runs.
#[derive(Clone, Debug)]
pub struct Settings {
    pub breakpoints: Vec<LineBreakpoint>,
    /// Stop at every exception, not only at the ones nothing catches.
    pub caught: bool,
    /// May `evaluate` and the Variables view run the code of a property
    /// (`get { ... }`) or the initial value of a static field? Off, they
    /// read only what is stored (`evaluation.rs`).
    pub getters: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            breakpoints: Vec::new(),
            caught: false,
            getters: true,
        }
    }
}

/// The lines of one file that have code, once the program is compiled.
#[derive(Clone, Debug)]
pub struct FileLines {
    /// Counted from 1, in order, each once.
    pub code_lines: Vec<usize>,
}

/// One frame of the stack, innermost first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackFrame {
    /// Valid while the machine is stopped.
    pub id: usize,
    pub name: String,
    pub file: usize,
    pub line: usize,
    pub column: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scope {
    pub name: String,
    pub reference: u64,
}

/// A variable, a field or an element, as the client shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variable {
    pub name: String,
    pub value: String,
    pub type_name: String,
    /// Not 0: it has children, which `Command::Variables` lists.
    pub reference: u64,
    /// A property whose code has not run: `Command::Variables` of its
    /// `reference` runs it and answers with this variable, now with its
    /// value (DAP `presentationHint.lazy`).
    pub lazy: bool,
}

/// Client to machine.
#[derive(Clone, Debug)]
pub enum Command {
    /// Starts the program, after the client set its breakpoints.
    Start {
        stop_on_entry: bool,
    },
    Resume(Resume),
    StackTrace {
        start: usize,
        levels: usize,
    },
    Scopes(usize),
    Variables(u64),
    Evaluate {
        frame: Option<usize>,
        expression: String,
    },
    /// Ends the program now: no `finally` runs.
    Terminate,
}

/// Machine to client.
#[derive(Clone, Debug)]
pub enum Event {
    /// The program is compiled and waits for `Command::Start`.
    Ready(Vec<FileLines>),
    Stopped {
        reason: StopReason,
        text: String,
        breakpoints: Vec<u64>,
    },
    /// What the program wrote on the standard output (`error` false) or
    /// the standard error.
    Output {
        error: bool,
        text: String,
    },
    // The answers, in the order of the commands.
    StackTrace {
        frames: Vec<StackFrame>,
        total: usize,
    },
    Scopes(Vec<Scope>),
    Variables(Vec<Variable>),
    Evaluated(Result<Variable, String>),
}

const PAUSE: u32 = 1;
const TERMINATE: u32 = 2;
const SETTINGS: u32 = 4;

/// What the client changes while the program runs.
#[derive(Default)]
pub struct Shared {
    flags: AtomicU32,
    settings: Mutex<Settings>,
}

impl Shared {
    /// Asks the machine to stop before its next instruction.
    pub fn pause(&self) {
        self.flags.fetch_or(PAUSE, Ordering::Relaxed);
    }

    /// Asks the machine to end the program before its next instruction.
    pub fn terminate(&self) {
        self.flags.fetch_or(TERMINATE, Ordering::Relaxed);
    }

    pub fn set(&self, settings: Settings) {
        *self.settings.lock().unwrap_or_else(|e| e.into_inner()) = settings;
        self.flags.fetch_or(SETTINGS, Ordering::Relaxed);
    }
}

/// The client's end.
pub struct Link {
    pub commands: Sender<Command>,
    pub events: Receiver<Event>,
    pub shared: Arc<Shared>,
}

/// The machine's end.
pub struct Host {
    commands: Receiver<Command>,
    events: Sender<Event>,
    shared: Arc<Shared>,
}

/// Makes the two ends of a debugging session.
pub fn channel() -> (Link, Host) {
    let (command_sender, command_receiver) = mpsc::channel();
    let (event_sender, event_receiver) = mpsc::channel();
    let shared = Arc::new(Shared::default());
    (
        Link {
            commands: command_sender,
            events: event_receiver,
            shared: Arc::clone(&shared),
        },
        Host {
            commands: command_receiver,
            events: event_sender,
            shared,
        },
    )
}

/// Why a program cannot be debugged: the message `bazz debug` prints.
pub const RELEASE_REFUSAL: &str = "this is a release build, which keeps no source text, positions or variable names: build it without --release to debug it";

/// Runs a checked program under a debugger. `Err` when it cannot be
/// debugged (a release build); the program's own outcome is the `Ok`.
pub fn debug_program(
    program: &mut Program,
    files: &[ParsedFile],
    out: &mut (dyn Write + Send),
    options: Options,
    arguments: Vec<String>,
    host: Host,
) -> Result<Result<u8, Failure>, String> {
    if options.release {
        return Err(RELEASE_REFUSAL.into());
    }
    crate::child::detach_standard_streams();
    let (index, common) = classes::prepare(program, files);
    let program: &Program = program;
    let sources: Vec<String> = files.iter().map(|file| file.source.clone()).collect();
    Ok(on_program_thread(move || {
        let code = compiler::compile(program, files, &index, &common, options);
        let debugger = Debugger::new(host, &code, &sources);
        execute(
            program,
            index,
            common,
            code,
            out,
            Heap::new(),
            arguments,
            Some(debugger),
        )
        .0
    })
    .unwrap_or_else(|| Err(no_thread())))
}

/// Where the machine last passed a statement: a stop is not repeated while
/// the program stays on the same line of the same frame (`a(); b()` on one
/// line is one step).
#[derive(Clone, Copy)]
struct Place {
    depth: usize,
    unit: usize,
    line: usize,
    /// The instruction the statement started at.
    pc: usize,
}

impl Place {
    /// The same statement line still running, as opposed to a new round
    /// of a loop or a new call of the same code, which start at an
    /// instruction before the last one or in a frame of another depth.
    fn continues(&self, last: &Place) -> bool {
        (self.depth, self.unit, self.line) == (last.depth, last.unit, last.line)
            && self.pc > last.pc
    }
}

/// Where a stop is, for the top frame of a stack trace.
#[derive(Clone, Copy)]
pub(super) struct StopAt {
    pub(super) file: usize,
    pub(super) line: usize,
    pub(super) column: usize,
}

#[derive(Clone, Copy)]
enum Mode {
    Continue,
    Entry,
    Over(usize),
    In,
    Out(usize),
}

/// The lines of a file: where each starts, so a byte offset becomes a
/// line and a column without reading the text again.
pub(super) struct Lines {
    text: String,
    starts: Vec<usize>,
}

impl Lines {
    fn new(text: &str) -> Lines {
        let mut starts = vec![0];
        starts.extend(text.match_indices('\n').map(|(at, _)| at + 1));
        Lines {
            text: text.to_string(),
            starts,
        }
    }

    /// Line and column, both from 1.
    pub(super) fn position(&self, offset: usize) -> (usize, usize) {
        let offset = offset.min(self.text.len());
        let line = self.starts.partition_point(|&start| start <= offset) - 1;
        let from = self.starts[line];
        let column = self.text.get(from..offset).map_or(0, |s| s.chars().count());
        (line + 1, column + 1)
    }
}

pub(crate) struct Debugger {
    host: Host,
    files: Vec<Lines>,
    /// By unit, then by instruction: the line and column of the statement
    /// that starts there.
    starts: Vec<Vec<Option<(usize, usize)>>>,
    settings: Settings,
    hits: HashMap<u64, u64>,
    mode: Mode,
    last: Option<Place>,
    /// The last exception stopped at, so one that crosses several loops
    /// is reported once.
    reported: usize,
    /// What the client was shown, to expand later (`inspect.rs`).
    references: Vec<inspect::Reference>,
    /// What function evaluations gave since the last stop: the collector
    /// must keep it while the client may still expand it.
    pinned: Vec<crate::value::Value>,
    stop_at: Option<StopAt>,
}

impl Debugger {
    fn new(host: Host, code: &Compiled, sources: &[String]) -> Box<Debugger> {
        let files: Vec<Lines> = sources.iter().map(|text| Lines::new(text)).collect();
        let mut code_lines: Vec<Vec<usize>> = vec![Vec::new(); files.len()];
        let starts = code
            .units
            .iter()
            .map(|unit| {
                let mut row = vec![None; unit.ops.len()];
                for start in &unit.debug.statements {
                    let Some(lines) = files.get(unit.file) else {
                        continue;
                    };
                    let position = lines.position(start.span.start);
                    row[start.pc] = Some(position);
                    code_lines[unit.file].push(position.0);
                }
                row
            })
            .collect();
        for lines in &mut code_lines {
            lines.sort_unstable();
            lines.dedup();
        }
        let _ = host.events.send(Event::Ready(
            code_lines
                .into_iter()
                .map(|code_lines| FileLines { code_lines })
                .collect(),
        ));
        Box::new(Debugger {
            host,
            files,
            starts,
            settings: Settings::default(),
            hits: HashMap::new(),
            mode: Mode::Continue,
            last: None,
            reported: 0,
            references: Vec::new(),
            pinned: Vec::new(),
            stop_at: None,
        })
    }

    pub(crate) fn output(&self, error: bool, text: String) {
        let _ = self.host.events.send(Event::Output { error, text });
    }

    fn refresh(&mut self) {
        let settings = self.host.shared.settings.lock();
        self.settings = settings.unwrap_or_else(|e| e.into_inner()).clone();
    }

    /// Does the hit condition of a breakpoint let this hit stop?
    fn hit_allows(&mut self, breakpoint: &LineBreakpoint) -> bool {
        let count = self.hits.entry(breakpoint.id).or_insert(0);
        *count += 1;
        let Some(condition) = &breakpoint.hit_condition else {
            return true;
        };
        let condition = condition.trim();
        let (operator, number) = match condition.find(|c: char| c.is_ascii_digit()) {
            Some(at) => condition.split_at(at),
            None => return true,
        };
        let Ok(number) = number.trim().parse::<u64>() else {
            return true;
        };
        match operator.trim() {
            "" | "==" | "=" => *count == number,
            ">" => *count > number,
            ">=" => *count >= number,
            "<" => *count < number,
            "<=" => *count <= number,
            "%" => number != 0 && count.is_multiple_of(number),
            _ => true,
        }
    }
}

impl<'a> Machine<'a> {
    /// Waits for the client to start the program, once it is ready.
    pub(super) fn debug_start(&mut self) {
        let Some(mut debugger) = self.debugger.take() else {
            return;
        };
        loop {
            match debugger.host.commands.recv() {
                Ok(Command::Start { stop_on_entry }) => {
                    debugger.refresh();
                    if stop_on_entry {
                        debugger.mode = Mode::Entry;
                    }
                    break;
                }
                Ok(Command::Terminate) | Err(_) => self.debug_exit(),
                Ok(_) => {}
            }
        }
        self.debugger = Some(debugger);
    }

    /// Ends the program, as `Environment.Exit` does: no `finally` runs.
    fn debug_exit(&self) -> ! {
        std::panic::resume_unwind(Box::new(Exit(0)))
    }

    /// Called before each instruction of `run_loop::<true>`.
    pub(super) fn debug_instruction(&mut self) {
        let frame = self.frames.last().expect("code runs inside a frame");
        let (unit, pc) = (frame.unit, frame.pc);
        let debugger = self.debugger.as_ref().expect("a debugger");
        let flags = debugger.host.shared.flags.load(Ordering::Relaxed);
        let start = debugger.starts[unit][pc];
        if flags == 0 && start.is_none() {
            return;
        }
        let mut debugger = self.debugger.take().expect("a debugger");
        self.debug_decide(&mut debugger, flags, start);
        self.debugger = Some(debugger);
    }

    fn debug_decide(&mut self, debugger: &mut Debugger, flags: u32, start: Option<(usize, usize)>) {
        if flags & TERMINATE != 0 {
            self.debug_exit();
        }
        if flags & SETTINGS != 0 {
            debugger
                .host
                .shared
                .flags
                .fetch_and(!SETTINGS, Ordering::Relaxed);
            debugger.refresh();
        }
        let frame = self.frames.last().expect("code runs inside a frame");
        let (unit, pc, file) = (frame.unit, frame.pc, frame.file);
        let depth = self.frames.len();
        if flags & PAUSE != 0 {
            debugger
                .host
                .shared
                .flags
                .fetch_and(!PAUSE, Ordering::Relaxed);
            let span = self.code.units[unit].spans[pc];
            let (line, column) = debugger.files[file].position(span.start);
            let at = StopAt { file, line, column };
            return self.debug_serve(debugger, StopReason::Pause, String::new(), vec![], at);
        }
        let Some((line, column)) = start else {
            return;
        };
        let place = Place {
            depth,
            unit,
            line,
            pc,
        };
        if debugger.last.is_some_and(|last| place.continues(&last)) {
            return;
        }
        debugger.last = Some(place);
        let at = StopAt { file, line, column };
        // A breakpoint of this line, whose condition and hit count allow.
        let candidates: Vec<LineBreakpoint> = debugger
            .settings
            .breakpoints
            .iter()
            .filter(|b| b.file == file && b.line == line)
            .cloned()
            .collect();
        let mut stopped = Vec::new();
        let mut text = String::new();
        for breakpoint in candidates {
            if let Some(condition) = &breakpoint.condition {
                match self.debug_condition(debugger, condition) {
                    Ok(true) => {}
                    Ok(false) => continue,
                    Err(message) => text = format!("the condition failed: {message}"),
                }
            }
            if debugger.hit_allows(&breakpoint) {
                stopped.push(breakpoint.id);
            }
        }
        if !stopped.is_empty() {
            return self.debug_serve(debugger, StopReason::Breakpoint, text, stopped, at);
        }
        let reason = match debugger.mode {
            Mode::Continue => return,
            Mode::Entry => StopReason::Entry,
            Mode::In => StopReason::Step,
            Mode::Over(from) if depth <= from => StopReason::Step,
            Mode::Out(from) if depth < from => StopReason::Step,
            Mode::Over(_) | Mode::Out(_) => return,
        };
        self.debug_serve(debugger, reason, String::new(), vec![], at);
    }

    /// An exception was thrown and the loop is about to unwind.
    pub(super) fn debug_exception(&mut self, thrown: &Thrown) {
        let address = thrown as *const Thrown as usize;
        let Some(mut debugger) = self.debugger.take() else {
            return;
        };
        let flags = debugger.host.shared.flags.load(Ordering::Relaxed);
        if flags & SETTINGS != 0 {
            debugger
                .host
                .shared
                .flags
                .fetch_and(!SETTINGS, Ordering::Relaxed);
            debugger.refresh();
        }
        let caught = !self.handlers.is_empty();
        if debugger.reported != address && (!caught || debugger.settings.caught) {
            debugger.reported = address;
            let text = self.describe_thrown(thrown);
            let file = self.frame().file;
            let (line, column) = debugger.files[file].position(self.at.start);
            let at = StopAt { file, line, column };
            let text = match caught {
                true => text,
                false => format!("uncaught {text}"),
            };
            self.debug_serve(&mut debugger, StopReason::Exception, text, vec![], at);
        }
        self.debugger = Some(debugger);
    }

    /// `IndexError: the index 5 is out of range`.
    fn describe_thrown(&self, thrown: &Thrown) -> String {
        match self.uncaught(thrown.clone()) {
            Failure::Uncaught { class, message, .. } => format!("{class}: {message}"),
            Failure::Fatal { message, .. } => message,
        }
    }

    /// Does the condition of a breakpoint give `true` in the top frame?
    fn debug_condition(
        &mut self,
        debugger: &mut Debugger,
        condition: &str,
    ) -> Result<bool, String> {
        let outcome = self.evaluate_text(debugger, self.frames.len() - 1, condition);
        // Nobody keeps what a condition computed.
        debugger.pinned.clear();
        match outcome? {
            expression::Val::Value(crate::value::Value::Bool(truth)) => Ok(truth),
            _ => Err("it is not a Bool".into()),
        }
    }

    /// Tells the client the machine stopped, and answers its commands until
    /// it says to go on.
    fn debug_serve(
        &mut self,
        debugger: &mut Debugger,
        reason: StopReason,
        text: String,
        breakpoints: Vec<u64>,
        at: StopAt,
    ) {
        let _ = self.out.flush();
        debugger.references.clear();
        debugger.pinned.clear();
        debugger.stop_at = Some(at);
        let _ = debugger.host.events.send(Event::Stopped {
            reason,
            text,
            breakpoints,
        });
        loop {
            let Ok(command) = debugger.host.commands.recv() else {
                self.debug_exit();
            };
            let depth = self.frames.len();
            let reply = match command {
                Command::Terminate => self.debug_exit(),
                Command::Start { .. } => continue,
                Command::Resume(how) => {
                    debugger.mode = match how {
                        Resume::Continue => Mode::Continue,
                        Resume::Over => Mode::Over(depth),
                        Resume::In => Mode::In,
                        Resume::Out => Mode::Out(depth),
                    };
                    return;
                }
                Command::StackTrace { start, levels } => self.debug_stack(debugger, start, levels),
                Command::Scopes(frame) => Event::Scopes(self.debug_scopes(debugger, frame)),
                Command::Variables(reference) => {
                    Event::Variables(self.debug_variables(debugger, reference))
                }
                Command::Evaluate { frame, expression } => {
                    let frame = frame.unwrap_or(depth - 1);
                    Event::Evaluated(self.debug_evaluate(debugger, frame, &expression))
                }
            };
            let _ = debugger.host.events.send(reply);
        }
    }

    fn debug_stack(&self, debugger: &Debugger, start: usize, levels: usize) -> Event {
        let total = self.frames.len();
        let levels = if levels == 0 { total } else { levels };
        let frames = (0..total)
            .rev()
            .skip(start)
            .take(levels)
            .map(|index| {
                let frame = &self.frames[index];
                let (file, line, column) = match (index + 1 == total, debugger.stop_at) {
                    (true, Some(at)) => (at.file, at.line, at.column),
                    _ => {
                        let span = self.code.units[frame.unit].spans[frame.pc.saturating_sub(1)];
                        let (line, column) = debugger.files[frame.file].position(span.start);
                        (frame.file, line, column)
                    }
                };
                StackFrame {
                    id: index,
                    name: super::exceptions::code_name(self.program, frame.code),
                    file,
                    line,
                    column,
                }
            })
            .collect();
        Event::StackTrace { frames, total }
    }
}

impl Bytecode {
    /// Runs the program under a debugger, as `debug_program` does for a
    /// checked program. `Err` for a release build, which has nothing to
    /// debug with, or for the failure of the program, rendered as
    /// `Bytecode::run` renders it.
    pub fn debug(
        self,
        out: &mut (dyn Write + Send),
        arguments: Vec<String>,
        host: Host,
    ) -> Result<u8, String> {
        if self.release {
            return Err(RELEASE_REFUSAL.into());
        }
        crate::child::detach_standard_streams();
        let Bytecode {
            files,
            program,
            index,
            common,
            code,
            ..
        } = self;
        let sources: Vec<String> = files.iter().map(|(_, source)| source.clone()).collect();
        let program = &program;
        let outcome = on_program_thread(move || {
            let debugger = Debugger::new(host, &code, &sources);
            execute(
                program,
                index,
                common,
                code,
                out,
                Heap::new(),
                arguments,
                Some(debugger),
            )
            .0
        })
        .unwrap_or_else(|| Err(no_thread()));
        outcome.map_err(|failure| {
            let sources: Vec<&str> = files.iter().map(|(_, source)| source.as_str()).collect();
            let names: Vec<String> = files.iter().map(|(name, _)| name.clone()).collect();
            failure.render(&sources, &names)
        })
    }
}

#[cfg(test)]
mod tests;
