//! The natives of `Terminal` and `Environment.OnInterrupt` (spec chapter
//! 23), and how the machine delivers a signal.
//!
//! The system's signal handler only writes the signal's number into
//! `signal::PENDING`. The machine reads it at its safe points, before an
//! instruction (`vm/run.rs`) and inside the calls that wait
//! (`Time.Sleep`, `Console.ReadLine`): `deliver_signal` runs the program's
//! handler there, on the program's own thread, and ends the program.

use std::sync::atomic::Ordering;

use super::{Native, NativeCall};
use crate::signal;
use crate::value::Value;
use crate::vm::{Exit, Machine, Reply, Run};

pub(super) fn bind(bind: &mut dyn FnMut(String, Native)) {
    for name in [
        "IsInputTerminal",
        "IsOutputTerminal",
        "IsErrorTerminal",
        "Width",
        "Height",
        "ColorEnabled",
        "Colorize",
        "Bold",
    ] {
        bind(format!("Terminal.{name}"), terminal);
    }
    bind("Environment.OnInterrupt".into(), on_interrupt);
}

/// `NO_COLOR` (no-color.org) and `TERM=dumb`, on a standard output that is
/// a terminal.
fn color_enabled() -> bool {
    let set = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    signal::is_terminal(1) && set("NO_COLOR").is_none() && set("TERM").is_none_or(|v| v != "dumb")
}

fn terminal(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let value = match call.name {
        "IsInputTerminal" => Value::Bool(signal::is_terminal(0)),
        "IsOutputTerminal" => Value::Bool(signal::is_terminal(1)),
        "IsErrorTerminal" => Value::Bool(signal::is_terminal(2)),
        "Width" => signal::terminal_size().map_or(Value::Null, |(columns, _)| Value::Int(columns)),
        "Height" => signal::terminal_size().map_or(Value::Null, |(_, rows)| Value::Int(rows)),
        "ColorEnabled" => Value::Bool(color_enabled()),
        name => {
            let text = machine.string(call.arguments[0]).to_string();
            // `Colorize` is ESC [ 3N m, the text, ESC [ 0 m; bold is code 1.
            let code = match (name, call.arguments.get(1)) {
                ("Colorize", Some(&Value::Enum(color))) => 30 + machine.enum_number(color)?,
                _ => 1,
            };
            if color_enabled() {
                machine.new_string(format!("\x1b[{code}m{text}\x1b[0m"))
            } else {
                call.arguments[0]
            }
        }
    };
    Ok(value.into())
}

fn on_interrupt(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    machine.interrupt = Some(call.arguments[0]);
    signal::install();
    Ok(Value::Null.into())
}

impl Machine<'_> {
    /// Looks at the note a signal left. When one came and the program has a
    /// handler, runs it and ends the program with the status of the
    /// signal, or with `ExitCode` if the handler changed it. Gives back
    /// only when nothing came, or when the handler throws.
    pub(crate) fn deliver_signal(&mut self) -> Run<()> {
        let number = signal::PENDING.swap(0, Ordering::Relaxed);
        let Some(handler) = self.interrupt.filter(|_| number != 0 && !self.interrupted) else {
            return Ok(());
        };
        // A signal that comes while the handler runs is swallowed above:
        // the handler never runs twice.
        self.interrupted = true;
        let _ = self.out.flush();
        let before = self.exit_code;
        let reply = self.value_reply(handler, Vec::new())?;
        if let Err(thrown) = self.wait(reply) {
            self.interrupted = false;
            return Err(thrown);
        }
        let _ = self.out.flush();
        let code = if self.exit_code == before {
            128 + i64::from(number)
        } else {
            self.exit_code
        };
        std::panic::resume_unwind(Box::new(Exit(code)))
    }

    /// Waits `duration`, waking every few milliseconds to look for a
    /// signal when the program has a handler.
    pub(crate) fn sleep(&mut self, duration: std::time::Duration) -> Run<()> {
        if self.interrupt.is_none() {
            std::thread::sleep(duration);
            return Ok(());
        }
        let end = std::time::Instant::now() + duration;
        loop {
            self.deliver_signal()?;
            let left = end.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                return Ok(());
            }
            std::thread::sleep(left.min(std::time::Duration::from_millis(10)));
        }
    }
}
