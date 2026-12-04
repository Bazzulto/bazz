//! The natives of `Bazzulto.Collections` (spec chapter 14).
//!
//! A Stack or a Queue keeps its values in slot 0 of its object, as a
//! `State::Items` (the Stack's top, and the Queue's newest value, last); a
//! Dictionary or a Set keeps a `State::Table` there. The enumerator a
//! `for` loop over a Stack or a Queue uses holds a List made when the loop
//! starts (slot 0) and its position (slot 1). The one over a table holds
//! the table (slot 0), the sequence of the entry it showed last (slot 1,
//! `-1` before the first), that entry's value (slot 2) and whether it
//! shows `(key, value)` pairs (slot 3), so it sees what changes while the
//! loop runs (`state.rs`).

use std::collections::VecDeque;

use bazz_check::types::{Type, TypeId};

use super::{Native, NativeCall};
use crate::heap::Handle;
use crate::object::Object;
use crate::state::{State, Table};
use crate::value::Value;
use crate::vm::faults;
use crate::vm::{Machine, Reply, Run};

pub(super) fn bind(bind: &mut dyn FnMut(String, Native)) {
    bind("KeyNotFoundError.new".into(), library_error);
    for name in [
        "new",
        "Count",
        "Contains",
        "ToList",
        "Clear",
        "GetEnumerator",
        "ToString",
    ] {
        bind(format!("Stack.{name}"), stack);
        bind(format!("Queue.{name}"), queue);
    }
    for name in ["Push", "Pop", "Peek", "PopOrNull", "PeekOrNull"] {
        bind(format!("Stack.{name}"), stack);
    }
    for name in ["Enqueue", "Dequeue", "Peek", "DequeueOrNull", "PeekOrNull"] {
        bind(format!("Queue.{name}"), queue);
    }
    bind("SnapshotEnumerator.MoveNext".into(), snapshot_move);
    bind("SnapshotEnumerator.Current".into(), snapshot_current);
    for name in [
        "new",
        "Count",
        "this",
        "Add",
        "Remove",
        "ContainsKey",
        "GetOrNull",
        "GetOrDefault",
        "Keys",
        "Values",
        "Clear",
        "GetEnumerator",
        "ToString",
    ] {
        bind(format!("Dictionary.{name}"), dictionary);
    }
    for name in [
        "new",
        "Count",
        "Add",
        "Remove",
        "Contains",
        "UnionWith",
        "IntersectWith",
        "ExceptWith",
        "ToList",
        "Clear",
        "GetEnumerator",
        "ToString",
    ] {
        bind(format!("Set.{name}"), set);
    }
    bind("TableEnumerator.MoveNext".into(), table_move);
    bind("TableEnumerator.Current".into(), table_current);
}

/// `new KeyNotFoundError(message)`, and the other classes of the library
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

// ----- Stack and Queue -----

fn items<'m>(machine: &'m mut Machine<'_>, object: Value) -> &'m mut VecDeque<Value> {
    match machine.state_mut(object, 0) {
        State::Items(items) => items,
        _ => unreachable!("a Stack or a Queue keeps Items"),
    }
}

fn stack(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    linear(machine, call, "Stack")
}

fn queue(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    linear(machine, call, "Queue")
}

/// The values of a Stack or a Queue in the order a `for` loop visits them:
/// the Stack's newest first, the Queue's oldest first.
fn in_order(machine: &mut Machine, this: Value, is_queue: bool) -> Vec<Value> {
    let values = items(machine, this);
    match is_queue {
        true => values.iter().copied().collect(),
        false => values.iter().rev().copied().collect(),
    }
}

fn linear(machine: &mut Machine, call: NativeCall, collection: &str) -> Run<Reply> {
    let this = call.receiver;
    let is_queue = collection == "Queue";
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
        "Push" | "Enqueue" => {
            let item = machine.store(call.arguments[0], Some(element));
            items(machine, this).push_back(item);
            Value::Null
        }
        "Pop" | "PopOrNull" | "Dequeue" | "DequeueOrNull" => {
            let values = items(machine, this);
            let taken = if is_queue {
                values.pop_front()
            } else {
                values.pop_back()
            };
            match taken {
                Some(item) => item,
                None if call.name.ends_with("OrNull") => Value::Null,
                None => return machine.throw_fault(faults::empty(call.name, collection), at),
            }
        }
        "Peek" | "PeekOrNull" => {
            let values = items(machine, this);
            let seen = if is_queue {
                values.front()
            } else {
                values.back()
            };
            match seen.copied() {
                Some(item) => item,
                None if call.name.ends_with("OrNull") => Value::Null,
                None => return machine.throw_fault(faults::empty("Peek", collection), at),
            }
        }
        "Contains" => {
            let all = in_order(machine, this, is_queue);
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
            let all = in_order(machine, this, is_queue);
            machine.make_list(element, all)
        }
        "Clear" => {
            items(machine, this).clear();
            Value::Null
        }
        "GetEnumerator" => {
            let all = in_order(machine, this, is_queue);
            snapshot(machine, element, all)
        }
        _ => {
            let all = in_order(machine, this, is_queue);
            let list = machine.make_list(element, all);
            let text = machine.text_of(list, at)?;
            machine.new_string(text)
        }
    };
    Ok(value.into())
}

/// The enumerator of a `for` loop over a copy of `values`.
pub(super) fn snapshot(machine: &mut Machine, element: TypeId, values: Vec<Value>) -> Value {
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

// ----- Dictionary and Set -----

fn table<'m>(machine: &'m mut Machine<'_>, object: Value) -> &'m mut Table {
    match machine.state_mut(object, 0) {
        State::Table(table) => table,
        _ => unreachable!("a Dictionary or a Set keeps a Table"),
    }
}

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

/// The number a key is filed under. The common keys are hashed here, with
/// no text made; a Float with no fraction hashes as the Int it equals,
/// because `Equals` says `1` and `1.0` are one key. Anything else asks the
/// value (`HashCode()`, which may be code of your program).
pub(super) fn key_hash(machine: &mut Machine, key: Value, at: bazz_syntax::span::Span) -> Run<i64> {
    Ok(match key {
        Value::Null => 0,
        Value::Int(number) => number,
        Value::Bool(flag) => i64::from(flag),
        Value::Char(character) => character as i64,
        Value::Float(number) if number.fract() == 0.0 && number.abs() < 9.0e18 => number as i64,
        Value::Float(number) => number.to_bits() as i64,
        Value::Object(handle) if matches!(machine.heap.get(handle), Object::String(_)) => {
            let mut hash = FNV_OFFSET;
            for byte in machine.string(key).bytes() {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(FNV_PRIME);
            }
            hash as i64
        }
        _ => machine.hash_code(key, at)?,
    })
}

/// The position of the entry whose key `Equals` `key`.
fn find(
    machine: &mut Machine,
    this: Value,
    key: Value,
    at: bazz_syntax::span::Span,
) -> Run<Option<usize>> {
    let hash = key_hash(machine, key, at)?;
    for (position, candidate) in table(machine, this).candidates(hash) {
        if machine.equals(candidate, key, at)? {
            return Ok(Some(position));
        }
    }
    Ok(None)
}

/// Sets `key` to `value`: replaces the value of a key that is there, or
/// adds the key at the end. Gives whether the key was new.
fn put(
    machine: &mut Machine,
    this: Value,
    key: Value,
    value: Value,
    at: bazz_syntax::span::Span,
) -> Run<bool> {
    match find(machine, this, key, at)? {
        Some(position) => {
            table(machine, this).set_value(position, value);
            Ok(false)
        }
        None => {
            let hash = key_hash(machine, key, at)?;
            table(machine, this).push(hash, key, value);
            Ok(true)
        }
    }
}

/// A new `Dictionary<String, String>` of `pairs`, in their order
/// (`Environment.GetVariables`).
pub(super) fn string_dictionary(
    machine: &mut Machine,
    pairs: Vec<(String, String)>,
    at: bazz_syntax::span::Span,
) -> Run<Value> {
    let string = machine.common.string;
    let dictionary = machine.make_object("Dictionary", vec![string, string], vec![Value::Null]);
    machine.new_state(dictionary, 0, State::Table(Table::default()));
    for (name, value) in pairs {
        let (name, value) = (machine.new_string(name), machine.new_string(value));
        put(machine, dictionary, name, value, at)?;
    }
    Ok(dictionary)
}

/// The names and values of a `Dictionary<String, String>`, in order.
pub(super) fn string_pairs(machine: &mut Machine, dictionary: Value) -> Vec<(String, String)> {
    entries(machine, dictionary)
        .into_iter()
        .map(|(name, value)| {
            (
                machine.string(name).to_string(),
                machine.string(value).to_string(),
            )
        })
        .collect()
}

fn entries(machine: &mut Machine, this: Value) -> Vec<(Value, Value)> {
    table(machine, this)
        .live()
        .map(|entry| (entry.key, entry.value))
        .collect()
}

fn dictionary(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let this = call.receiver;
    let types = machine.type_arguments(this);
    let (key_type, value_type) = (types[0], types[1]);
    let at = call.at;
    let key = |machine: &mut Machine| machine.store(call.arguments[0], Some(key_type));
    let value = match call.name {
        "new" => {
            machine.new_state(this, 0, State::Table(Table::default()));
            Value::Null
        }
        "Count" => Value::Int(table(machine, this).len() as i64),
        "this" if call.arguments.len() == 1 => {
            let key = key(machine);
            match find(machine, this, key, at)? {
                Some(position) => table(machine, this).get(position).expect("found").value,
                None => {
                    let shown = machine.show(key, at)?;
                    let message = format!("the key {shown} is not in the Dictionary");
                    return machine.throw_library_error("KeyNotFoundError", message, at);
                }
            }
        }
        "this" => {
            let key = key(machine);
            let value = machine.store(call.arguments[1], Some(value_type));
            put(machine, this, key, value, at)?;
            Value::Null
        }
        "Add" => {
            let key = key(machine);
            let value = machine.store(call.arguments[1], Some(value_type));
            if find(machine, this, key, at)?.is_some() {
                let shown = machine.show(key, at)?;
                return machine.throw_fault(faults::key_added_twice(&shown), at);
            }
            put(machine, this, key, value, at)?;
            Value::Null
        }
        "Remove" => {
            let key = key(machine);
            match find(machine, this, key, at)? {
                Some(position) => {
                    table(machine, this).remove(position);
                    Value::Bool(true)
                }
                None => Value::Bool(false),
            }
        }
        "ContainsKey" => {
            let key = key(machine);
            Value::Bool(find(machine, this, key, at)?.is_some())
        }
        "GetOrNull" | "GetOrDefault" => {
            let key = key(machine);
            match find(machine, this, key, at)? {
                Some(position) => table(machine, this).get(position).expect("found").value,
                None if call.name == "GetOrNull" => Value::Null,
                None => machine.store(call.arguments[1], Some(value_type)),
            }
        }
        "Keys" => {
            let keys = entries(machine, this).into_iter().map(|(key, _)| key);
            let keys = keys.collect();
            machine.make_list(key_type, keys)
        }
        "Values" => {
            let values = entries(machine, this).into_iter().map(|(_, value)| value);
            let values = values.collect();
            machine.make_list(value_type, values)
        }
        "Clear" => {
            table(machine, this).clear();
            Value::Null
        }
        "GetEnumerator" => {
            let pair = machine
                .types
                .borrow_mut()
                .intern(Type::Tuple(vec![key_type, value_type]));
            table_enumerator(machine, this, pair, true)
        }
        _ => {
            let mut parts = Vec::new();
            for (key, value) in entries(machine, this) {
                let (key, value) = (machine.show(key, at)?, machine.show(value, at)?);
                parts.push(format!("{key}: {value}"));
            }
            let text = format!("{{{}}}", machine.join_texts(&parts, ", "));
            machine.new_string(text)
        }
    };
    Ok(value.into())
}

fn set(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let this = call.receiver;
    let element = machine.type_arguments(this)[0];
    let at = call.at;
    let value = match call.name {
        "new" => {
            machine.new_state(this, 0, State::Table(Table::default()));
            if let Some(&source) = call.arguments.first() {
                for item in machine.items_of(source, at)? {
                    let item = machine.store(item, Some(element));
                    put(machine, this, item, Value::Null, at)?;
                }
            }
            Value::Null
        }
        "Count" => Value::Int(table(machine, this).len() as i64),
        "Add" => {
            let item = machine.store(call.arguments[0], Some(element));
            let fresh = match find(machine, this, item, at)? {
                Some(_) => false,
                None => put(machine, this, item, Value::Null, at)?,
            };
            Value::Bool(fresh)
        }
        "Remove" => {
            let item = machine.store(call.arguments[0], Some(element));
            match find(machine, this, item, at)? {
                Some(position) => {
                    table(machine, this).remove(position);
                    Value::Bool(true)
                }
                None => Value::Bool(false),
            }
        }
        "Contains" => {
            let item = machine.store(call.arguments[0], Some(element));
            Value::Bool(find(machine, this, item, at)?.is_some())
        }
        "UnionWith" => {
            for item in machine.items_of(call.arguments[0], at)? {
                let item = machine.store(item, Some(element));
                if find(machine, this, item, at)?.is_none() {
                    put(machine, this, item, Value::Null, at)?;
                }
            }
            Value::Null
        }
        "IntersectWith" | "ExceptWith" => {
            // The other collection goes into a Set of its own first, so
            // each of our values is looked up by hash, not by a scan.
            let other = machine.items_of(call.arguments[0], at)?;
            let mut lookup = Table::default();
            for item in other {
                let hash = key_hash(machine, item, at)?;
                lookup.push(hash, item, Value::Null);
            }
            let keep_common = call.name == "IntersectWith";
            for (item, _) in entries(machine, this) {
                let hash = key_hash(machine, item, at)?;
                let mut common = false;
                for (_, candidate) in lookup.candidates(hash) {
                    if machine.equals(candidate, item, at)? {
                        common = true;
                        break;
                    }
                }
                if common != keep_common {
                    if let Some(position) = find(machine, this, item, at)? {
                        table(machine, this).remove(position);
                    }
                }
            }
            Value::Null
        }
        "ToList" => {
            let all = entries(machine, this).into_iter().map(|(key, _)| key);
            let all = all.collect();
            machine.make_list(element, all)
        }
        "Clear" => {
            table(machine, this).clear();
            Value::Null
        }
        "GetEnumerator" => table_enumerator(machine, this, element, false),
        _ => {
            let mut parts = Vec::new();
            for (key, _) in entries(machine, this) {
                parts.push(machine.show(key, at)?);
            }
            let text = format!("{{{}}}", machine.join_texts(&parts, ", "));
            machine.new_string(text)
        }
    };
    Ok(value.into())
}

fn table_enumerator(machine: &mut Machine, this: Value, shown: TypeId, pairs: bool) -> Value {
    let table = machine.slot(this, 0);
    machine.make_object(
        "TableEnumerator",
        vec![shown],
        vec![table, Value::Int(-1), Value::Null, Value::Bool(pairs)],
    )
}

fn table_move(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let this = call.receiver;
    let handle: Handle = machine.slot(this, 0).handle().expect("a table");
    let Value::Int(last) = machine.slot(this, 1) else {
        unreachable!("the sequence is an Int")
    };
    let after = u64::try_from(last).ok();
    let found = match machine.heap.get(handle) {
        Object::State(State::Table(table)) => table
            .after(after)
            .map(|entry| (entry.sequence, entry.key, entry.value)),
        _ => unreachable!("the slot holds a Table"),
    };
    let Some((sequence, key, value)) = found else {
        return Ok(Value::Bool(false).into());
    };
    let current = match machine.slot(this, 3) {
        Value::Bool(true) => {
            let ty = machine.type_arguments(this)[0];
            machine.allocate(Object::Tuple {
                ty,
                items: vec![key, value],
            })
        }
        _ => key,
    };
    machine.set_slot(this, 1, Value::Int(sequence as i64));
    machine.set_slot(this, 2, current);
    Ok(Value::Bool(true).into())
}

fn table_current(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    Ok(machine.slot(call.receiver, 2).into())
}
