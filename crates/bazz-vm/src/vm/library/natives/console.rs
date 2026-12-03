//! The natives of the standard error and the standard input, and of
//! `IOError` (spec chapter 13, "Console").
//!
//! Before the program writes on the standard error, or waits for input, it
//! writes out what it printed on the standard output, so a prompt shows
//! before the wait and a terminal shows the two outputs in the order they
//! were written.

use std::io::{BufRead, Write};

use super::{Native, NativeCall};
use crate::object::Object;
use crate::value::Value;
use crate::vm::{Machine, Reply, Run};

pub(super) fn bind(bind: &mut dyn FnMut(String, Native)) {
    bind("Console.WriteError".into(), write_error);
    bind("Console.WriteErrorLine".into(), write_error);
    bind("Console.ReadLine".into(), read_line);
    bind("IOError.new".into(), library_error);
}

/// `new IOError(message)` and the other classes of the library that derive
/// from `Error` and are not built in: the message goes in the first slot,
/// as `base(message)` does for a class of yours.
fn library_error(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let message = machine.string(call.arguments[0]).to_string();
    let error = machine.allocate(Object::Error {
        class: None,
        message,
        inner: Value::Null,
    });
    machine.set_slot(call.receiver, 0, error);
    Ok(Value::Null.into())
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
    let _ = machine.out.flush();
    let mut bytes = Vec::new();
    // The standard library buffers the input for the whole process, so a
    // line read now and one read later share what the system gave.
    let read = std::io::stdin().lock().read_until(b'\n', &mut bytes);
    match read {
        Ok(0) => Ok(Value::Null.into()),
        Ok(_) => {
            if bytes.last() == Some(&b'\n') {
                bytes.pop();
                if bytes.last() == Some(&b'\r') {
                    bytes.pop();
                }
            }
            let line = String::from_utf8_lossy(&bytes).into_owned();
            Ok(machine.new_string(line).into())
        }
        Err(_) => machine.throw_library_error(
            "IOError",
            "the standard input cannot be read".into(),
            call.at,
        ),
    }
}
