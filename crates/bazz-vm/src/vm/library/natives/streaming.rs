//! The natives of `File.ReadLines`, `Console.ReadLines` and `FileWriter`
//! (spec chapter 24).
//!
//! A `LineReader` keeps its input in slot 0 as a `State::Reader`; the
//! enumerator a `for` loop uses holds the reader (slot 0) and the line it
//! stands on (slot 1). A `FileWriter` keeps a `State::Writer` in slot 0.

use std::fs;
use std::io::{BufRead, BufReader, BufWriter, ErrorKind, Write};

use bazz_syntax::span::Span;

use super::console::stdin_line;
use super::io::text;
use super::{Native, NativeCall};
use crate::state::{Source, State, Writer};
use crate::value::Value;
use crate::vm::faults;
use crate::vm::{Machine, Reply, Run};

pub(super) fn bind(bind: &mut dyn FnMut(String, Native)) {
    bind("File.ReadLines".into(), read_lines);
    bind("Console.ReadLines".into(), read_lines);
    bind("LineReader.GetEnumerator".into(), get_enumerator);
    bind("LineEnumerator.MoveNext".into(), move_next);
    bind("LineEnumerator.Current".into(), current);
    bind("File.OpenWrite".into(), open_writer);
    bind("File.OpenAppend".into(), open_writer);
    for name in ["Write", "WriteLine", "Flush", "Close"] {
        bind(format!("FileWriter.{name}"), writer);
    }
}

/// `File.ReadLines(path)`, which opens the file now, and `Console.ReadLines()`.
fn read_lines(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let source = match call.arguments.first() {
        None => Source::Stdin,
        Some(&path) => {
            let path = text(machine, path);
            if fs::metadata(&path).is_ok_and(|metadata| metadata.is_dir()) {
                return machine.fail_with(ErrorKind::IsADirectory, &path, call.at);
            }
            match fs::File::open(&path) {
                Ok(file) => Source::File {
                    reader: BufReader::new(file),
                    path,
                    first: true,
                },
                Err(error) => return machine.fail(&error, &path, call.at),
            }
        }
    };
    let reader = machine.make_object("LineReader", Vec::new(), vec![Value::Null]);
    machine.new_state(reader, 0, State::Reader(source));
    Ok(reader.into())
}

fn get_enumerator(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let fields = vec![call.receiver, Value::Null];
    Ok(machine
        .make_object("LineEnumerator", Vec::new(), fields)
        .into())
}

fn current(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    Ok(machine.slot(call.receiver, 1).into())
}

/// The next line of a reader, or `None` at its end. An input that is over,
/// or failed, stays over.
fn next_line(machine: &mut Machine, reader: Value, at: Span) -> Run<Option<String>> {
    let State::Reader(source) = machine.state_mut(reader, 0) else {
        unreachable!("a LineReader keeps a Reader")
    };
    let (path, first, read, mut bytes) = match source {
        Source::Done => return Ok(None),
        Source::Stdin => return stdin_line(machine, at),
        Source::File {
            reader,
            path,
            first,
        } => {
            let mut bytes = Vec::new();
            let read = reader.read_until(b'\n', &mut bytes);
            let first = std::mem::replace(first, false);
            (path.clone(), first, read, bytes)
        }
    };
    let finish = |machine: &mut Machine| {
        // Dropping the source closes the file.
        if let State::Reader(source) = machine.state_mut(reader, 0) {
            *source = Source::Done;
        }
    };
    match read {
        Err(error) => {
            finish(machine);
            machine.fail(&error, &path, at)
        }
        Ok(0) => {
            finish(machine);
            Ok(None)
        }
        Ok(_) => {
            if bytes.last() == Some(&b'\n') {
                bytes.pop();
                if bytes.last() == Some(&b'\r') {
                    bytes.pop();
                }
            }
            let start = if first && bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
                3
            } else {
                0
            };
            match String::from_utf8(bytes[start..].to_vec()) {
                Ok(line) => Ok(Some(line)),
                Err(_) => {
                    finish(machine);
                    let shown = machine.quote(&path);
                    machine.throw_fault(faults::not_utf8(&shown), at)
                }
            }
        }
    }
}

fn move_next(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let reader = machine.slot(call.receiver, 0);
    match next_line(machine, reader, call.at)? {
        Some(line) => {
            let line = machine.new_string(line);
            machine.set_slot(call.receiver, 1, line);
            Ok(Value::Bool(true).into())
        }
        None => Ok(Value::Bool(false).into()),
    }
}

/// `File.OpenWrite(path)` and `File.OpenAppend(path)`.
fn open_writer(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let path = text(machine, call.arguments[0]);
    if fs::metadata(&path).is_ok_and(|metadata| metadata.is_dir()) {
        return machine.fail_with(ErrorKind::IsADirectory, &path, call.at);
    }
    let mut options = fs::OpenOptions::new();
    options.create(true);
    match call.name {
        "OpenAppend" => options.append(true),
        _ => options.write(true).truncate(true),
    };
    let file = match options.open(&path) {
        Ok(file) => file,
        Err(error) => return machine.fail(&error, &path, call.at),
    };
    let object = machine.make_object("FileWriter", Vec::new(), vec![Value::Null]);
    let state = Writer {
        file: Some(BufWriter::new(file)),
        path,
    };
    machine.new_state(object, 0, State::Writer(state));
    Ok(object.into())
}

fn writer(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let at = call.at;
    let mut piece = match call.name {
        "Write" | "WriteLine" => machine.text_of(call.arguments[0], at)?,
        _ => String::new(),
    };
    if call.name == "WriteLine" {
        piece.push('\n');
    }
    let State::Writer(state) = machine.state_mut(call.receiver, 0) else {
        unreachable!("a FileWriter keeps a Writer")
    };
    let path = state.path.clone();
    let outcome = match (&mut state.file, call.name) {
        (None, "Close") => Ok(()),
        (None, _) => {
            let shown = machine.quote(&path);
            return machine.throw_library_error(
                "IOError",
                format!("the writer of {shown} is closed"),
                at,
            );
        }
        (Some(file), "Close") => {
            let outcome = file.flush();
            state.file = None;
            outcome
        }
        (Some(file), "Flush") => file.flush(),
        (Some(file), _) => file.write_all(piece.as_bytes()),
    };
    match outcome {
        Ok(()) => Ok(Value::Null.into()),
        Err(error) => machine.fail(&error, &path, at),
    }
}
