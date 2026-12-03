//! The natives of `Bazzulto.Collections` (spec chapter 14).
//!
//! A Stack keeps its values in slot 0 of its object, as a `State::Items`
//! with the top last; the enumerator a `for` loop uses holds a List made
//! when the loop starts (slot 0) and its position (slot 1).

use std::collections::VecDeque;

use super::{Native, NativeCall};
use crate::object::Object;
use crate::state::State;
use crate::value::Value;
use crate::vm::faults;
use crate::vm::{Machine, Reply, Run};

pub(super) fn bind(bind: &mut dyn FnMut(String, Native)) {
    for name in [
        "new",
        "Count",
        "Push",
        "Pop",
        "Peek",
        "PopOrNull",
        "PeekOrNull",
        "Contains",
        "ToList",
        "Clear",
        "GetEnumerator",
        "ToString",
    ] {
        bind(format!("Stack.{name}"), stack);
    }
    bind("SnapshotEnumerator.MoveNext".into(), snapshot_move);
    bind("SnapshotEnumerator.Current".into(), snapshot_current);
}

/// `new KeyNotFoundError(message)` and the other classes of the library
/// that derive from `Error` and are not built in: the message goes in the
/// first slot, as `base(message)` does for a class of yours.
pub(super) fn library_error(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let message = machine.string(call.arguments[0]).to_string();
    let error = machine.allocate(Object::Error {
        class: None,
        message,
        inner: Value::Null,
    });
    machine.set_slot(call.receiver, 0, error);
    Ok(Value::Null.into())
}

fn items<'m>(machine: &'m mut Machine<'_>, object: Value) -> &'m mut VecDeque<Value> {
    match machine.state_mut(object, 0) {
        State::Items(items) => items,
        _ => unreachable!("a Stack keeps Items"),
    }
}

fn stack(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let this = call.receiver;
    let element = machine.type_arguments(this)[0];
    let at = call.at;
    let value = match call.name {
        "new" => {
            let mut values = VecDeque::new();
            if let Some(&source) = call.arguments.first() {
                for item in machine.items_of(source, at)? {
                    values.push_back(machine.store(item, Some(element)));
                }
            }
            machine.new_state(this, 0, State::Items(values));
            Value::Null
        }
        "Count" => Value::Int(items(machine, this).len() as i64),
        "Push" => {
            let item = machine.store(call.arguments[0], Some(element));
            items(machine, this).push_back(item);
            Value::Null
        }
        "Pop" | "PopOrNull" => match items(machine, this).pop_back() {
            Some(item) => item,
            None if call.name == "PopOrNull" => Value::Null,
            None => return machine.throw_fault(faults::empty("Pop", "Stack"), at),
        },
        "Peek" | "PeekOrNull" => match items(machine, this).back().copied() {
            Some(item) => item,
            None if call.name == "PeekOrNull" => Value::Null,
            None => return machine.throw_fault(faults::empty("Peek", "Stack"), at),
        },
        "Contains" => {
            let all: Vec<Value> = items(machine, this).iter().copied().collect();
            let mut found = false;
            for item in all {
                if machine.equals(item, call.arguments[0], at)? {
                    found = true;
                    break;
                }
            }
            Value::Bool(found)
        }
        "ToList" => {
            let newest_first: Vec<Value> = items(machine, this).iter().rev().copied().collect();
            machine.make_list(element, newest_first)
        }
        "Clear" => {
            items(machine, this).clear();
            Value::Null
        }
        "GetEnumerator" => {
            let newest_first: Vec<Value> = items(machine, this).iter().rev().copied().collect();
            snapshot(machine, element, newest_first)
        }
        _ => {
            let newest_first: Vec<Value> = items(machine, this).iter().rev().copied().collect();
            let list = machine.make_list(element, newest_first);
            let text = machine.text_of(list, at)?;
            machine.new_string(text)
        }
    };
    Ok(value.into())
}

/// The enumerator of a `for` loop over a copy of `values`.
pub(super) fn snapshot(
    machine: &mut Machine,
    element: bazz_check::types::TypeId,
    values: Vec<Value>,
) -> Value {
    let list = machine.make_list(element, values);
    machine.make_object(
        "SnapshotEnumerator",
        vec![element],
        vec![list, Value::Int(0)],
    )
}

fn snapshot_move(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let this = call.receiver;
    let (Value::Int(position), list) = (machine.slot(this, 1), machine.slot(this, 0)) else {
        unreachable!("the position is an Int")
    };
    let length = machine.list_items(list).len() as i64;
    let more = position < length;
    if more {
        machine.set_slot(this, 1, Value::Int(position + 1));
    }
    Ok(Value::Bool(more).into())
}

fn snapshot_current(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let this = call.receiver;
    let Value::Int(position) = machine.slot(this, 1) else {
        unreachable!("the position is an Int")
    };
    let items = machine.list_items(machine.slot(this, 0));
    Ok(items[(position - 1) as usize].into())
}
