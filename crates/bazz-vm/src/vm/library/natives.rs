//! The binding between the library's declarations and their Rust code:
//! one function for each member key, such as `"String.Upper"`.
//!
//! Entry points: `find`, which gives the function of a member, and
//! `NativeCall`, what that function gets.
//!
//! The library is declared in `library/Bazzulto/*.bazz` (bazz-check,
//! `library.rs`); this table is where each declared member meets the Rust
//! that does it. A key is the type and the member, as the declaration file
//! writes them: `"Int.Parse"`, `"List.Map"`, `"Error.new"` for a
//! constructor. Members with several forms, such as `Count()` and
//! `Count(f)`, share a key, and the function tells them apart. Several keys
//! can share a function too: `string_method` does every method of String.
//!
//! The table and the declarations are checked against each other by the
//! tests in `natives/tests.rs`: a member declared with no function here,
//! or a function bound to a key no file declares, fails them. At run time
//! a missing key cannot happen, since the checker only lets declared
//! members through; if it did, `find` panics with the key, loudly.

use std::collections::HashMap;
use std::sync::OnceLock;

use bazz_check::symbols::SymbolId;
use bazz_check::types::{Type, TypeId};
use bazz_syntax::span::Span;

mod collections;
mod commandline;
mod console;
mod glob;
mod io;
mod json;
mod math;
mod streaming;
mod process;
mod support;
mod terminal;
mod text;
mod time;

use super::super::numbers::parse;
use super::super::{Machine, Reply, Run};
use crate::object::Object;
use crate::value::Value;

/// A call of a library member, as its function gets it.
pub(crate) struct NativeCall<'n> {
    /// The type before the dot of a static call: `Int` in `Int.Parse(t)`.
    pub(crate) owner: Option<SymbolId>,
    /// The value before the dot of a method or a property; `Null` for a
    /// static call or a constructor.
    pub(crate) receiver: Value,
    pub(crate) name: &'n str,
    /// Where an exception points.
    pub(crate) at: Span,
    /// The type of the call's result, for the Lists it makes; for a
    /// constructor, the type it makes.
    pub(crate) ty: TypeId,
    pub(crate) arguments: Vec<Value>,
}

/// The Rust function of a library member.
pub(crate) type Native = for<'m, 'n> fn(&mut Machine<'m>, NativeCall<'n>) -> Run<Reply>;

/// The number types of the library, and the conversions each one has:
/// `ToByte` up to `ToFloat64` (spec chapter 13, "Numbers").
const NUMBERS: [&str; 10] = [
    "Int", "Float", "Byte", "Int8", "Int16", "Int32", "UInt16", "UInt32", "UInt64", "Float32",
];
const CONVERSIONS: [&str; 10] = [
    "Byte", "Int8", "Int16", "Int32", "Int64", "UInt16", "UInt32", "UInt64", "Float32", "Float64",
];

/// Every key and its function, made once.
pub(crate) fn table() -> &'static HashMap<String, Native> {
    static TABLE: OnceLock<HashMap<String, Native>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table: HashMap<String, Native> = HashMap::new();
        let mut bind = |key: String, native: Native| {
            let repeated = table.insert(key.clone(), native).is_some();
            assert!(!repeated, "the library member {key} is bound twice");
        };
        for name in ["ToString", "Equals", "HashCode"] {
            bind(format!("Object.{name}"), object_method);
        }
        for number in NUMBERS {
            bind(format!("{number}.Parse"), parse_text);
            for target in CONVERSIONS {
                bind(format!("{number}.To{target}"), number_method);
            }
        }
        bind("Float.Round".into(), number_method);
        bind("Float.ToInt".into(), number_method);
        bind("Bool.Parse".into(), parse_text);
        bind("Char.Parse".into(), parse_text);
        bind("Char.FromCode".into(), char_from_code);
        bind("Char.Code".into(), char_code);
        for name in [
            "IsDigit",
            "IsLetter",
            "IsWhiteSpace",
            "IsUpper",
            "IsLower",
            "ToUpper",
            "ToLower",
        ] {
            bind(format!("Char.{name}"), char_method);
        }
        for name in ["Start", "End", "Count"] {
            bind(format!("Range.{name}"), range_property);
        }
        bind("Range.Contains".into(), range_contains);
        bind("String.Length".into(), length);
        for name in ["Upper", "Lower", "Split", "Contains", "Format"] {
            bind(format!("String.{name}"), string_method);
        }
        // The same key names the static `String.Format(template, ...)`
        // and the method `template.Format(...)`: the owner tells them apart.
        bind("List.Length".into(), length);
        for name in [
            "Map",
            "Filter",
            "Reduce",
            "Sum",
            "Count",
            "First",
            "FirstOrNull",
            "ForEach",
            "Add",
            "Join",
            "Contains",
        ] {
            bind(format!("List.{name}"), list_method);
        }
        bind("Error.new".into(), new_error);
        for (_, name) in bazz_check::types::BuiltinError::ALL {
            bind(format!("{name}.new"), new_error);
        }
        bind("Error.Message".into(), error_property);
        bind("Error.Inner".into(), error_property);
        bind("Error.Format".into(), error_format);
        for name in ["Name", "Fields", "Base"] {
            bind(format!("Type.{name}"), type_property);
        }
        collections::bind(&mut bind);
        commandline::bind(&mut bind);
        json::bind(&mut bind);
        text::bind(&mut bind);
        io::bind(&mut bind);
        time::bind(&mut bind);
        terminal::bind(&mut bind);
        console::bind(&mut bind);
        math::bind(&mut bind);
        glob::bind(&mut bind);
        streaming::bind(&mut bind);
        process::bind(&mut bind);
        bind("Console.WriteLine".into(), console_write);
        bind("Console.Write".into(), console_write);
        bind("Debug.Assert".into(), debug_assert);
        table
    })
}

/// The function of the member `name` of the library type `ty`. A member
/// the type does not declare itself is one of `Object`'s, which every
/// value has.
pub(crate) fn find(ty: &str, name: &str) -> Native {
    let table = table();
    table
        .get(&format!("{ty}.{name}"))
        .or_else(|| table.get(&format!("Object.{name}")))
        .copied()
        .unwrap_or_else(|| {
            panic!("bazz-vm has no implementation of the library member {ty}.{name}")
        })
}

/// The string a value holds, which the checker promised is a String.
fn text(machine: &Machine, value: Value) -> String {
    machine.string(value).to_string()
}

fn object_method(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let value = match call.name {
        "ToString" => {
            let text = machine.text_of(call.receiver, call.at)?;
            machine.new_string(text)
        }
        "Equals" => Value::Bool(machine.equals(call.receiver, call.arguments[0], call.at)?),
        _ => Value::Int(machine.hash_code(call.receiver, call.at)?),
    };
    Ok(value.into())
}

/// `Int.Parse`, `Byte.Parse`, `Bool.Parse`...: the Parse of every type that
/// implements `IParsable<T>`.
fn parse_text(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let owner = call.owner.expect("Parse is called through its type");
    let parsed = machine.type_of(machine.index.named_types[&owner]);
    let written = text(machine, call.arguments[0]);
    let shown = machine.show(call.arguments[0], call.at)?;
    match parse(&written, &parsed, &shown) {
        Ok(value) => Ok(value.into()),
        Err(fault) => machine.throw_fault(fault, call.at),
    }
}

fn number_method(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    machine
        .number_method(call.receiver, call.name, call.at, &call.arguments)
        .map(Reply::from)
}

fn char_from_code(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let Value::Int(code) = call.arguments[0] else {
        unreachable!("FromCode takes an Int")
    };
    match u32::try_from(code).ok().and_then(char::from_u32) {
        Some(character) => Ok(Value::Char(character).into()),
        None => machine.throw_fault(super::super::faults::not_a_character_code(code), call.at),
    }
}

fn char_code(_: &mut Machine, call: NativeCall) -> Run<Reply> {
    let Value::Char(character) = call.receiver else {
        unreachable!("Code is a property of a Char")
    };
    Ok(Value::Int(character as i64).into())
}

fn char_method(_: &mut Machine, call: NativeCall) -> Run<Reply> {
    let Value::Char(character) = call.receiver else {
        unreachable!("a method of Char")
    };
    Ok(super::char_method(character, call.name).into())
}

fn range_property(_: &mut Machine, call: NativeCall) -> Run<Reply> {
    let Value::Range(start, end) = call.receiver else {
        unreachable!("a property of a Range")
    };
    let value = match call.name {
        "Start" => start,
        "End" => end,
        _ => (end - start).max(0),
    };
    Ok(Value::Int(value).into())
}

fn range_contains(_: &mut Machine, call: NativeCall) -> Run<Reply> {
    let (Value::Range(start, end), Value::Int(number)) = (call.receiver, call.arguments[0]) else {
        unreachable!("Contains of a Range takes an Int")
    };
    Ok(Value::Bool((start..end).contains(&number)).into())
}

/// `Length` of a String, in characters, or of a List.
fn length(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let handle = call.receiver.handle().expect("a String or a List");
    let length = match machine.heap.get(handle) {
        Object::String(text) => text.chars().count(),
        Object::List { items, .. } => items.len(),
        _ => unreachable!("Length of a String or a List"),
    };
    Ok(Value::Int(length as i64).into())
}

/// The methods of String, and the static `String.Format`.
fn string_method(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    if call.owner.is_some() {
        let template = text(machine, call.arguments[0]);
        let filled = machine.format(&template, &call.arguments[1..], call.at)?;
        return Ok(machine.new_string(filled).into());
    }
    let receiver = text(machine, call.receiver);
    machine
        .string_method(&receiver, call.name, call.at, &call.arguments)
        .map(Reply::from)
}

fn list_method(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    machine.list_method(call.receiver, call.name, call.at, call.ty, call.arguments)
}

/// `new Error(message)` and `new IndexError(message)`: an Error, of the
/// built-in class the type names, if any.
fn new_error(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let class = match machine.type_of(call.ty) {
        Type::BuiltinError(class) => Some(class),
        _ => None,
    };
    let message = text(machine, call.arguments[0]);
    Ok(machine
        .allocate(Object::Error {
            class,
            message,
            inner: Value::Null,
        })
        .into())
}

/// `Message` and `Inner` of an Error, or of an object of a class derived
/// from it, whose Error part holds them.
fn error_property(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let part = machine.error_part(call.receiver).expect("an Error part");
    let Object::Error { message, inner, .. } = machine.heap.get(part) else {
        unreachable!("an Error part is an Error")
    };
    let value = match call.name {
        "Message" => {
            let message = message.clone();
            machine.new_string(message)
        }
        _ => *inner,
    };
    Ok(value.into())
}

fn error_format(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let template = text(machine, call.arguments[0]);
    let filled = machine.format(&template, &call.arguments[1..], call.at)?;
    Ok(machine.error(filled).into())
}

fn type_property(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let Value::Type(ty) = call.receiver else {
        unreachable!("a property of a Type")
    };
    let value = match call.name {
        "Name" => {
            let name = machine.type_name(ty);
            machine.new_string(name)
        }
        "Fields" => {
            let mut items = Vec::new();
            for field in machine.type_fields(ty) {
                items.push(machine.new_string(field));
            }
            let ty = machine.common.strings;
            machine.allocate(Object::List { ty, items })
        }
        _ => machine.type_base(ty),
    };
    Ok(value.into())
}

fn console_write(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let mut text = machine.text_of(call.arguments[0], call.at)?;
    if call.name == "WriteLine" {
        text.push('\n');
    }
    // A program whose output is closed has nobody to tell.
    let _ = machine.out.write_all(text.as_bytes());
    Ok(Value::Null.into())
}

fn debug_assert(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    match call.arguments[0] {
        Value::Bool(false) => {
            let message = text(machine, call.arguments[1]);
            machine.throw_fault(super::super::faults::assertion(&message), call.at)
        }
        _ => Ok(Value::Null.into()),
    }
}

#[cfg(test)]
mod tests;
