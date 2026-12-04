//! The natives of the standard error and the standard input, and of
//! `IOError` (spec chapter 13, "Console").
//!
//! Before the program writes on the standard error, or waits for input, it
//! writes out what it printed on the standard output, so a prompt shows
//! before the wait and a terminal shows the two outputs in the order they
//! were written.

use std::io::{BufRead, ErrorKind, Write};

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
    // Under a debugger the client shows it (`debug.rs`).
    match &machine.debugger {
        Some(debugger) => debugger.output(true, text),
        None => {
            let _ = std::io::stderr().write_all(text.as_bytes());
        }
    }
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
    let read = read_until_newline(machine, &mut bytes)?;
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

/// Reads up to the next line feed, as `read_until` does, but wakes up when
/// a signal interrupts the wait, so `Environment.OnInterrupt` can run its
/// handler (spec chapter 23). The standard library buffers the input for
/// the whole process, so a line read now and one read later share what the
/// system gave.
// ponytail: a signal between the check and the blocking read waits for the
// next byte; closing that window needs ppoll, which std does not offer.
fn read_until_newline(machine: &mut Machine, bytes: &mut Vec<u8>) -> Run<std::io::Result<usize>> {
    // Under a debugger the standard input carries the client's messages:
    // the program sees an input that has ended.
    if machine.debugger.is_some() {
        return Ok(Ok(bytes.len()));
    }
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    loop {
        machine.deliver_signal()?;
        let available = match input.fill_buf() {
            Ok(available) => available,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Ok(Err(error)),
        };
        if available.is_empty() {
            return Ok(Ok(bytes.len()));
        }
        let found = available.iter().position(|&byte| byte == b'\n');
        let used = found.map_or(available.len(), |at| at + 1);
        bytes.extend_from_slice(&available[..used]);
        input.consume(used);
        if found.is_some() {
            return Ok(Ok(bytes.len()));
        }
    }
}
