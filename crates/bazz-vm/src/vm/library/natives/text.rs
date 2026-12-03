//! The natives of `Bazzulto.Text` (spec chapter 18): `StringBuilder`,
//! and `Regex` with `Match`.
//!
//! A StringBuilder keeps its characters in slot 0 of its object, as a
//! `State::Text`.

use super::{Native, NativeCall};
use crate::state::State;
use crate::value::Value;
use crate::vm::faults;
use crate::vm::{Machine, Reply, Run};

pub(super) fn bind(bind: &mut dyn FnMut(String, Native)) {
    for name in [
        "new",
        "Length",
        "this",
        "Append",
        "AppendLine",
        "Insert",
        "Remove",
        "Clear",
        "ToString",
    ] {
        bind(format!("StringBuilder.{name}"), string_builder);
    }
}

fn text_mut<'m>(machine: &'m mut Machine<'_>, builder: Value) -> &'m mut String {
    match machine.state_mut(builder, 0) {
        State::Text(text) => text,
        _ => unreachable!("a StringBuilder keeps Text"),
    }
}

/// The byte position of the character at `index`, or of the end when
/// `index` is the number of characters.
fn byte_of(text: &str, index: usize) -> usize {
    text.char_indices()
        .nth(index)
        .map_or(text.len(), |(byte, _)| byte)
}

/// Adds `piece` to the text of the builder, as a String does: memory that
/// cannot be had is a fatal error, not a crash.
fn push(machine: &mut Machine, builder: Value, piece: &str) {
    let mut text = std::mem::take(text_mut(machine, builder));
    machine.push_text(&mut text, piece);
    *text_mut(machine, builder) = text;
}

fn string_builder(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let this = call.receiver;
    let at = call.at;
    let arguments = &call.arguments;
    let value = match (call.name, arguments.len()) {
        ("new", count) => {
            let start = match count {
                0 => String::new(),
                _ => machine.copy_text(machine.string(arguments[0])),
            };
            machine.new_state(this, 0, State::Text(start));
            Value::Null
        }
        ("Length", _) => Value::Int(text_mut(machine, this).chars().count() as i64),
        ("ToString", _) => {
            let current = text_mut(machine, this).clone();
            let copy = machine.copy_text(&current);
            machine.new_string(copy)
        }
        ("this", count) => {
            let Value::Int(index) = arguments[0] else {
                unreachable!("an indexer of a StringBuilder takes an Int")
            };
            let length = text_mut(machine, this).chars().count();
            let Some(position) = usize::try_from(index).ok().filter(|&p| p < length) else {
                return machine.throw_fault(faults::builder_index(index, length), at);
            };
            if count == 1 {
                let character = text_mut(machine, this).chars().nth(position);
                Value::Char(character.expect("a character"))
            } else {
                let Value::Char(replacement) = arguments[1] else {
                    unreachable!("an indexer of a StringBuilder sets a Char")
                };
                let text = text_mut(machine, this);
                let start = byte_of(text, position);
                let old = text[start..].chars().next().expect("a character");
                text.replace_range(start..start + old.len_utf8(), &replacement.to_string());
                Value::Null
            }
        }
        ("Append", _) => {
            let piece = machine.text_of(arguments[0], at)?;
            push(machine, this, &piece);
            this
        }
        ("AppendLine", count) => {
            let mut piece = match count {
                0 => String::new(),
                _ => machine.text_of(arguments[0], at)?,
            };
            piece.push('\n');
            push(machine, this, &piece);
            this
        }
        ("Insert", _) => {
            let Value::Int(index) = arguments[0] else {
                unreachable!("Insert takes an Int")
            };
            let length = text_mut(machine, this).chars().count();
            let Some(position) = usize::try_from(index).ok().filter(|&p| p <= length) else {
                return machine.throw_fault(faults::builder_index(index, length), at);
            };
            let piece = machine.text_of(arguments[1], at)?;
            let mut text = std::mem::take(text_mut(machine, this));
            let byte = byte_of(&text, position);
            let mut tail = text.split_off(byte);
            machine.push_text(&mut text, &piece);
            machine.push_text(&mut text, &tail);
            tail.clear();
            *text_mut(machine, this) = text;
            this
        }
        ("Remove", _) => {
            let (Value::Int(start), Value::Int(count)) = (arguments[0], arguments[1]) else {
                unreachable!("Remove takes two Ints")
            };
            if count < 0 {
                return machine.throw_fault(faults::negative_count(count), at);
            }
            let length = text_mut(machine, this).chars().count();
            let end = start.saturating_add(count);
            if start < 0 || end > length as i64 {
                return machine.throw_fault(faults::builder_range(start, end, length), at);
            }
            let text = text_mut(machine, this);
            let from = byte_of(text, start as usize);
            let to = byte_of(text, end as usize);
            text.replace_range(from..to, "");
            this
        }
        _ => {
            text_mut(machine, this).clear();
            this
        }
    };
    Ok(value.into())
}
