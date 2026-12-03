//! The natives of the standard error and the standard input, and of
//! `IOError` (spec chapter 13, "Console").
//!
//! Before the program writes on the standard error, or waits for input, it
//! writes out what it printed on the standard output, so a prompt shows
//! before the wait and a terminal shows the two outputs in the order they
//! were written.

use std::io::{BufRead, Write};

use super::{Native, NativeCall};
use bazz_syntax::span::Span;

use crate::value::Value;
use crate::vm::{Machine, Reply, Run};

pub(super) fn bind(bind: &mut dyn FnMut(String, Native)) {
    bind("Console.WriteError".into(), write_error);
    bind("Console.WriteErrorLine".into(), write_error);
    bind("Console.ReadLine".into(), read_line);
}

fn write_error(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let mut text = machine.text_of(call.arguments[0], call.at)?;
    if call.name == "WriteErrorLine" {
        text.push('\n');
    }
    // A program whose streams are closed has nobody to tell.
    let _ = machine.out.flush();
    let _ = std::io::stderr().write_all(text.as_bytes());
    Ok(Value::Null.into())
}

fn read_line(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    match stdin_line(machine, call.at)? {
        Some(line) => Ok(machine.new_string(line).into()),
        None => Ok(Value::Null.into()),
    }
}

/// The next line of the standard input, or `None` at its end. `ReadLine`
/// and the lines of `Console.ReadLines` both come from here, so they share
/// the buffer.
pub(super) fn stdin_line(machine: &mut Machine, at: Span) -> Run<Option<String>> {
    let _ = machine.out.flush();
    let mut bytes = Vec::new();
    // The standard library buffers the input for the whole process, so a
    // line read now and one read later share what the system gave.
    let read = std::io::stdin().lock().read_until(b'\n', &mut bytes);
    match read {
        Ok(0) => Ok(None),
        Ok(_) => {
            if bytes.last() == Some(&b'\n') {
                bytes.pop();
                if bytes.last() == Some(&b'\r') {
                    bytes.pop();
                }
            }
            Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
        }
        Err(_) => {
            machine.throw_library_error("IOError", "the standard input cannot be read".into(), at)
        }
    }
}
