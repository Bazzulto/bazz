//! The natives of `Bazzulto.Text.Json` (spec chapter 26).
//!
//! A node is an object of one of four library classes. The base class
//! `JsonNode` has one field, slot 0, the node that holds it (`Null` for a
//! root). Then each class adds its own:
//!
//! | Class | Slot 1 | Slot 2 |
//! |-------|--------|--------|
//! | `JsonValue` | the kind: 0 null, 1 Bool, 2 Int, 3 Float, 4 String | the value |
//! | `JsonArray` | a `State::Items` | |
//! | `JsonObject` | a `State::Table` from the key to its node | |
//!
//! Why keep the parent and not the path? A path stored in each node goes
//! wrong when an element is removed; the parent is always where the node is
//! now, and `path_of` finds the key or the position by looking in it, which
//! only happens when a message needs the path.
//!
//! Reading and writing go level by level with a stack of their own, never
//! by recursion, so a deep text cannot overflow the stack of the machine.

use std::collections::{HashSet, VecDeque};

use bazz_check::types::{Type, TypeId};
use bazz_syntax::span::Span;

use super::collections::{key_hash, snapshot};
use super::{Native, NativeCall};
use crate::state::{State, Table};
use crate::value::Value;
use crate::vm::display::float_text;
use crate::vm::faults;
use crate::vm::{Machine, Reply, Run};

/// The most levels of arrays and objects `Parse` reads.
const MAX_DEPTH: usize = 512;

pub(super) fn bind(bind: &mut dyn FnMut(String, Native)) {
    for name in [
        "Parse",
        "Path",
        "IsNull",
        "IsInt",
        "GetString",
        "GetInt",
        "GetFloat",
        "GetBool",
        "AsObject",
        "AsArray",
        "Get",
        "ToString",
        "ToJson",
    ] {
        bind(format!("JsonNode.{name}"), node);
    }
    for name in [
        "new",
        "FromString",
        "FromInt",
        "FromFloat",
        "FromBool",
        "Null",
    ] {
        bind(format!("JsonValue.{name}"), value);
    }
    for name in ["new", "Count", "this", "Add", "RemoveAt", "GetEnumerator"] {
        bind(format!("JsonArray.{name}"), array);
    }
    for name in [
        "new",
        "Count",
        "this",
        "Add",
        "Remove",
        "ContainsKey",
        "GetOrNull",
        "Keys",
        "GetEnumerator",
    ] {
        bind(format!("JsonObject.{name}"), object);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Null,
    Bool,
    Int,
    Float,
    Text,
    Object,
    Array,
}

impl Kind {
    /// The kind as a message says it, with its article.
    fn described(self) -> &'static str {
        match self {
            Kind::Null => "null",
            Kind::Bool => "a Bool",
            Kind::Int => "an Int",
            Kind::Float => "a Float",
            Kind::Text => "a String",
            Kind::Object => "an Object",
            Kind::Array => "an Array",
        }
    }
}

fn kind_of(machine: &Machine, node: Value) -> Kind {
    let class = machine.class_of(node).expect("a JSON node is an object");
    match machine.program.symbol(class).name.as_str() {
        "JsonObject" => Kind::Object,
        "JsonArray" => Kind::Array,
        _ => match machine.slot(node, 1) {
            Value::Int(0) => Kind::Null,
            Value::Int(1) => Kind::Bool,
            Value::Int(2) => Kind::Int,
            Value::Int(3) => Kind::Float,
            _ => Kind::Text,
        },
    }
}

// ----- Making nodes -----

fn make_value(machine: &mut Machine, kind: i64, data: Value) -> Value {
    machine.make_object(
        "JsonValue",
        Vec::new(),
        vec![Value::Null, Value::Int(kind), data],
    )
}

fn make_array(machine: &mut Machine, items: VecDeque<Value>) -> Value {
    let array = machine.make_object("JsonArray", Vec::new(), vec![Value::Null, Value::Null]);
    machine.new_state(array, 1, State::Items(items));
    array
}

fn make_object(machine: &mut Machine) -> Value {
    let object = machine.make_object("JsonObject", Vec::new(), vec![Value::Null, Value::Null]);
    machine.new_state(object, 1, State::Table(Table::default()));
    object
}

fn node_type(machine: &mut Machine) -> TypeId {
    let symbol = machine.library_class("JsonNode");
    machine.types.borrow_mut().intern(Type::Class {
        symbol,
        arguments: Vec::new(),
    })
}

// ----- Looking inside -----

fn items<'m>(machine: &'m mut Machine<'_>, array: Value) -> &'m mut VecDeque<Value> {
    match machine.state_mut(array, 1) {
        State::Items(items) => items,
        _ => unreachable!("a JsonArray keeps Items"),
    }
}

fn table<'m>(machine: &'m mut Machine<'_>, object: Value) -> &'m mut Table {
    match machine.state_mut(object, 1) {
        State::Table(table) => table,
        _ => unreachable!("a JsonObject keeps a Table"),
    }
}

/// The position of `key` in an object.
fn find(machine: &mut Machine, object: Value, key: Value, at: Span) -> Run<Option<usize>> {
    let hash = key_hash(machine, key, at)?;
    let wanted = machine.string(key).to_string();
    for (position, candidate) in table(machine, object).candidates(hash) {
        if machine.string(candidate) == wanted {
            return Ok(Some(position));
        }
    }
    Ok(None)
}

/// The children of a node, in order.
fn children(machine: &mut Machine, node: Value) -> Vec<Value> {
    match kind_of(machine, node) {
        Kind::Array => items(machine, node).iter().copied().collect(),
        Kind::Object => table(machine, node)
            .live()
            .map(|entry| entry.value)
            .collect(),
        _ => Vec::new(),
    }
}

fn plain_name(key: &str) -> bool {
    let mut characters = key.chars();
    characters
        .next()
        .is_some_and(|first| first.is_alphabetic() || first == '_')
        && characters.all(|character| character.is_alphanumeric() || character == '_')
}

/// `$`, `$.items[2].name`: the way down from the root to `node`.
fn path_of(machine: &mut Machine, node: Value) -> String {
    let mut segments = Vec::new();
    let mut current = node;
    loop {
        let parent = machine.slot(current, 0);
        if matches!(parent, Value::Null) {
            break;
        }
        let segment = match kind_of(machine, parent) {
            Kind::Array => {
                let position = items(machine, parent)
                    .iter()
                    .position(|item| item.handle() == current.handle());
                position.map(|position| format!("[{position}]"))
            }
            _ => {
                let found = table(machine, parent)
                    .live()
                    .find(|entry| entry.value.handle() == current.handle())
                    .map(|entry| entry.key);
                found.map(|key| {
                    let key = machine.string(key).to_string();
                    match plain_name(&key) {
                        true => format!(".{key}"),
                        false => format!("[{}]", machine.quote(&key)),
                    }
                })
            }
        };
        // A node taken out of its parent is the root of what is left.
        let Some(segment) = segment else { break };
        segments.push(segment);
        current = parent;
    }
    segments.reverse();
    format!("${}", segments.concat())
}

/// Puts `child` under `parent`, unless that would make a node hold itself.
fn adopt(machine: &mut Machine, parent: Value, child: Value, at: Span) -> Run<()> {
    let mut seen = HashSet::new();
    let mut pending = vec![child];
    while let Some(node) = pending.pop() {
        if node.handle() == parent.handle() {
            return machine.throw_fault(faults::json_cycle(), at);
        }
        if seen.insert(node.handle().map(|handle| handle.index())) {
            pending.extend(children(machine, node));
        }
    }
    machine.set_slot(child, 0, parent);
    Ok(())
}

fn wrong_kind<T>(machine: &mut Machine, node: Value, wanted: &str, at: Span) -> Run<T> {
    let path = path_of(machine, node);
    let found = kind_of(machine, node).described();
    machine.throw_fault(faults::json_wrong_kind(&path, found, wanted), at)
}

// ----- JsonNode -----

fn node(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let at = call.at;
    if call.name == "Parse" {
        let text = machine.string(call.arguments[0]).to_string();
        return match parse(machine, &text) {
            Ok(root) => Ok(root.into()),
            Err((reason, index)) => {
                let (line, column) = position(&text, index);
                machine.throw_fault(faults::json_syntax(&reason, line, column), at)
            }
        };
    }
    let this = call.receiver;
    let kind = kind_of(machine, this);
    let value = match call.name {
        "Path" => {
            let path = path_of(machine, this);
            machine.new_string(path)
        }
        "IsNull" => Value::Bool(kind == Kind::Null),
        "IsInt" => Value::Bool(kind == Kind::Int),
        "GetString" | "GetInt" | "GetBool" => {
            let (wanted, name) = match call.name {
                "GetString" => (Kind::Text, "a String"),
                "GetInt" => (Kind::Int, "an Int"),
                _ => (Kind::Bool, "a Bool"),
            };
            if kind != wanted {
                return wrong_kind(machine, this, name, at);
            }
            machine.slot(this, 2)
        }
        "GetFloat" => match kind {
            Kind::Float => machine.slot(this, 2),
            Kind::Int => match machine.slot(this, 2) {
                Value::Int(number) => Value::Float(number as f64),
                _ => unreachable!("an integer node holds an Int"),
            },
            _ => return wrong_kind(machine, this, "a Float", at),
        },
        "AsObject" | "AsArray" => {
            let (wanted, name) = match call.name {
                "AsObject" => (Kind::Object, "an Object"),
                _ => (Kind::Array, "an Array"),
            };
            if kind != wanted {
                return wrong_kind(machine, this, name, at);
            }
            this
        }
        "Get" => {
            let keyed = matches!(call.arguments[0], Value::Object(_));
            return match (keyed, kind) {
                (true, Kind::Object) => object_get(machine, this, call.arguments[0], at),
                (false, Kind::Array) => array_get(machine, this, call.arguments[0], at),
                (true, _) => wrong_kind(machine, this, "an Object", at),
                (false, _) => wrong_kind(machine, this, "an Array", at),
            };
        }
        "ToString" | "ToJson" => {
            let indented = matches!(call.arguments.first(), Some(Value::Bool(true)));
            let text = write(machine, this, indented);
            machine.new_string(text)
        }
        _ => unreachable!("every member of JsonNode is bound"),
    };
    Ok(value.into())
}

// ----- JsonValue -----

fn value(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let node = match (call.name, call.arguments.first().copied()) {
        ("FromString", Some(text)) => make_value(machine, 4, text),
        ("FromInt", Some(number)) => make_value(machine, 2, number),
        ("FromBool", Some(flag)) => make_value(machine, 1, flag),
        ("FromFloat", Some(Value::Float(number))) => {
            if !number.is_finite() {
                return machine.throw_fault(faults::json_not_finite(), call.at);
            }
            make_value(machine, 3, Value::Float(number))
        }
        ("FromFloat", Some(Value::Int(number))) => {
            make_value(machine, 3, Value::Float(number as f64))
        }
        ("new", _) => return Ok(Value::Null.into()),
        _ => make_value(machine, 0, Value::Null),
    };
    Ok(node.into())
}

// ----- JsonArray -----

fn array_get(machine: &mut Machine, array: Value, index: Value, at: Span) -> Run<Reply> {
    let Value::Int(position) = index else {
        unreachable!("an index is an Int")
    };
    let found = usize::try_from(position)
        .ok()
        .and_then(|position| items(machine, array).get(position).copied());
    match found {
        Some(item) => Ok(item.into()),
        None => outside(machine, array, position, at),
    }
}

fn outside<T>(machine: &mut Machine, array: Value, index: i64, at: Span) -> Run<T> {
    let (path, length) = (path_of(machine, array), items(machine, array).len());
    machine.throw_fault(faults::json_index(index, &path, length), at)
}

fn array(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let (this, at) = (call.receiver, call.at);
    let value = match call.name {
        "new" => {
            machine.set_slot(this, 0, Value::Null);
            machine.new_state(this, 1, State::Items(VecDeque::new()));
            Value::Null
        }
        "Count" => Value::Int(items(machine, this).len() as i64),
        "this" if call.arguments.len() == 1 => {
            return array_get(machine, this, call.arguments[0], at)
        }
        "this" => {
            let Value::Int(position) = call.arguments[0] else {
                unreachable!("an index is an Int")
            };
            let length = items(machine, this).len();
            let Some(slot) = usize::try_from(position).ok().filter(|&slot| slot < length) else {
                return outside(machine, this, position, at);
            };
            adopt(machine, this, call.arguments[1], at)?;
            items(machine, this)[slot] = call.arguments[1];
            Value::Null
        }
        "Add" => {
            adopt(machine, this, call.arguments[0], at)?;
            items(machine, this).push_back(call.arguments[0]);
            Value::Null
        }
        "RemoveAt" => {
            let Value::Int(position) = call.arguments[0] else {
                unreachable!("an index is an Int")
            };
            let length = items(machine, this).len();
            let Some(slot) = usize::try_from(position).ok().filter(|&slot| slot < length) else {
                return outside(machine, this, position, at);
            };
            items(machine, this).remove(slot);
            Value::Null
        }
        _ => {
            let element = node_type(machine);
            let copy = items(machine, this).iter().copied().collect();
            snapshot(machine, element, copy)
        }
    };
    Ok(value.into())
}

// ----- JsonObject -----

fn object_get(machine: &mut Machine, object: Value, key: Value, at: Span) -> Run<Reply> {
    match find(machine, object, key, at)? {
        Some(position) => Ok(table(machine, object)
            .get(position)
            .expect("found")
            .value
            .into()),
        None => {
            let (shown, path) = (machine.quote(machine.string(key)), path_of(machine, object));
            let message = format!("the key {shown} is not in the JsonObject at {path}");
            machine.throw_library_error("KeyNotFoundError", message, at)
        }
    }
}

/// Sets `key` to `node`: replaces the node of a key that is there, or adds
/// the key at the end.
fn put(machine: &mut Machine, object: Value, key: Value, node: Value, at: Span) -> Run<()> {
    adopt(machine, object, node, at)?;
    match find(machine, object, key, at)? {
        Some(position) => table(machine, object).set_value(position, node),
        None => {
            let hash = key_hash(machine, key, at)?;
            table(machine, object).push(hash, key, node);
        }
    }
    Ok(())
}

fn object(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let (this, at) = (call.receiver, call.at);
    let value = match call.name {
        "new" => {
            machine.set_slot(this, 0, Value::Null);
            machine.new_state(this, 1, State::Table(Table::default()));
            Value::Null
        }
        "Count" => Value::Int(table(machine, this).len() as i64),
        "this" if call.arguments.len() == 1 => {
            return object_get(machine, this, call.arguments[0], at)
        }
        "this" => {
            put(machine, this, call.arguments[0], call.arguments[1], at)?;
            Value::Null
        }
        "Add" => {
            if find(machine, this, call.arguments[0], at)?.is_some() {
                let shown = machine.quote(machine.string(call.arguments[0]));
                let path = path_of(machine, this);
                return machine.throw_fault(faults::json_key_twice(&shown, &path), at);
            }
            put(machine, this, call.arguments[0], call.arguments[1], at)?;
            Value::Null
        }
        "Remove" => match find(machine, this, call.arguments[0], at)? {
            Some(position) => {
                table(machine, this).remove(position);
                Value::Bool(true)
            }
            None => Value::Bool(false),
        },
        "ContainsKey" => Value::Bool(find(machine, this, call.arguments[0], at)?.is_some()),
        "GetOrNull" => match find(machine, this, call.arguments[0], at)? {
            Some(position) => table(machine, this).get(position).expect("found").value,
            None => Value::Null,
        },
        "Keys" => {
            let keys = table(machine, this).live().map(|entry| entry.key).collect();
            let string = machine.common.string;
            machine.make_list(string, keys)
        }
        _ => {
            let (string, element) = (machine.common.string, node_type(machine));
            let pair = machine
                .types
                .borrow_mut()
                .intern(Type::Tuple(vec![string, element]));
            let table = machine.slot(this, 1);
            machine.make_object(
                "TableEnumerator",
                vec![pair],
                vec![table, Value::Int(-1), Value::Null, Value::Bool(true)],
            )
        }
    };
    Ok(value.into())
}

// ----- Writing -----

fn write_string(out: &mut String, text: &str) {
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if control < ' ' => out.push_str(&format!("\\u{:04x}", control as u32)),
            other => out.push(other),
        }
    }
    out.push('"');
}

/// A frame of the writer: the children of an open array or object, and the
/// position of the next one.
enum Open {
    Array(Vec<Value>, usize),
    Object(Vec<(Value, Value)>, usize),
}

fn write(machine: &mut Machine, root: Value, indented: bool) -> String {
    let mut out = String::new();
    let mut stack: Vec<Open> = Vec::new();
    let mut next = Some(root);
    let line = |out: &mut String, depth: usize| {
        if indented {
            out.push('\n');
            out.push_str(&"  ".repeat(depth));
        }
    };
    loop {
        if let Some(node) = next.take() {
            match kind_of(machine, node) {
                Kind::Null => out.push_str("null"),
                Kind::Bool => out.push_str(if matches!(machine.slot(node, 2), Value::Bool(true)) {
                    "true"
                } else {
                    "false"
                }),
                Kind::Int => {
                    if let Value::Int(number) = machine.slot(node, 2) {
                        out.push_str(&number.to_string());
                    }
                }
                Kind::Float => {
                    if let Value::Float(number) = machine.slot(node, 2) {
                        let text = float_text(number);
                        out.push_str(&text);
                        // A big Float has no point in its text: JSON would
                        // read it back as an integer.
                        if !text.contains('.') {
                            out.push_str(".0");
                        }
                    }
                }
                Kind::Text => write_string(&mut out, machine.string(machine.slot(node, 2))),
                Kind::Array => {
                    let elements = children(machine, node);
                    match elements.is_empty() {
                        true => out.push_str("[]"),
                        false => {
                            out.push('[');
                            stack.push(Open::Array(elements, 0));
                        }
                    }
                }
                Kind::Object => {
                    let pairs: Vec<(Value, Value)> = table(machine, node)
                        .live()
                        .map(|entry| (entry.key, entry.value))
                        .collect();
                    match pairs.is_empty() {
                        true => out.push_str("{}"),
                        false => {
                            out.push('{');
                            stack.push(Open::Object(pairs, 0));
                        }
                    }
                }
            }
        }
        let depth = stack.len();
        let Some(frame) = stack.last_mut() else { break };
        match frame {
            Open::Array(elements, position) if *position == elements.len() => {
                stack.pop();
                line(&mut out, depth - 1);
                out.push(']');
            }
            Open::Array(elements, position) => {
                if *position > 0 {
                    out.push(',');
                }
                line(&mut out, depth);
                next = Some(elements[*position]);
                *position += 1;
            }
            Open::Object(pairs, position) if *position == pairs.len() => {
                stack.pop();
                line(&mut out, depth - 1);
                out.push('}');
            }
            Open::Object(pairs, position) => {
                if *position > 0 {
                    out.push(',');
                }
                line(&mut out, depth);
                let (key, node) = pairs[*position];
                *position += 1;
                write_string(&mut out, machine.string(key));
                out.push_str(if indented { ": " } else { ":" });
                next = Some(node);
            }
        }
    }
    out
}

// ----- Reading -----

/// The line and the column, from 1, of the character at `index`.
fn position(text: &str, index: usize) -> (usize, usize) {
    let mut line = 1;
    let mut column = 1;
    for character in text.chars().take(index) {
        match character {
            '\n' => {
                line += 1;
                column = 1;
            }
            _ => column += 1,
        }
    }
    (line, column)
}

/// A mistake in a text: its reason, and the index of the character.
type Mistake = (String, usize);

/// An open array or object of the reader. An object also holds the key
/// whose value is being read.
enum Level {
    Array(Value),
    Object(Value, Value),
}

struct Reader {
    chars: Vec<char>,
    at: usize,
}

impl Reader {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn blanks(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.at += 1;
        }
    }

    fn found(&self) -> String {
        match self.peek() {
            Some(character) => format!("`{character}`"),
            None => "the end of the text".into(),
        }
    }

    fn expected<T>(&self, what: &str) -> Result<T, Mistake> {
        Err((format!("expected {what}, found {}", self.found()), self.at))
    }

    fn hex4(&mut self) -> Result<u32, Mistake> {
        let mut number = 0;
        for _ in 0..4 {
            let Some(digit) = self.peek().and_then(|character| character.to_digit(16)) else {
                return Err(("a \\u escape needs four hex digits".into(), self.at));
            };
            number = number * 16 + digit;
            self.at += 1;
        }
        Ok(number)
    }

    /// A string, from its opening quote.
    fn string(&mut self) -> Result<String, Mistake> {
        self.at += 1;
        let mut text = String::new();
        loop {
            let Some(character) = self.peek() else {
                return Err(("the string is not closed".into(), self.at));
            };
            match character {
                '"' => {
                    self.at += 1;
                    return Ok(text);
                }
                '\\' => {
                    let start = self.at;
                    self.at += 1;
                    let Some(escape) = self.peek() else {
                        return Err(("the string is not closed".into(), self.at));
                    };
                    self.at += 1;
                    match escape {
                        '"' | '\\' | '/' => text.push(escape),
                        'b' => text.push('\u{8}'),
                        'f' => text.push('\u{c}'),
                        'n' => text.push('\n'),
                        'r' => text.push('\r'),
                        't' => text.push('\t'),
                        'u' => text.push(self.unicode(start)?),
                        other => {
                            return Err((format!("\\{other} is not an escape"), start));
                        }
                    }
                }
                control if control < ' ' => {
                    let reason = format!(
                        "a `\\u{:04x}` in a string must be written as an escape",
                        control as u32
                    );
                    return Err((reason, self.at));
                }
                other => {
                    text.push(other);
                    self.at += 1;
                }
            }
        }
    }

    /// The character of a `\u` escape that starts at `start`; a high
    /// surrogate takes the low one that follows it.
    fn unicode(&mut self, start: usize) -> Result<char, Mistake> {
        let first = self.hex4()?;
        match first {
            0xD800..=0xDBFF => {
                let missing = || {
                    (
                        format!("the surrogate \\u{first:04X} needs a low surrogate after it"),
                        start,
                    )
                };
                if self.peek() != Some('\\') || self.chars.get(self.at + 1) != Some(&'u') {
                    return Err(missing());
                }
                let saved = self.at;
                self.at += 2;
                let low = self.hex4()?;
                if !(0xDC00..=0xDFFF).contains(&low) {
                    self.at = saved;
                    return Err(missing());
                }
                let code = 0x10000 + ((first - 0xD800) << 10) + (low - 0xDC00);
                Ok(char::from_u32(code).expect("a surrogate pair is a character"))
            }
            0xDC00..=0xDFFF => Err((
                format!("the surrogate \\u{first:04X} has no high surrogate before it"),
                start,
            )),
            _ => Ok(char::from_u32(first).expect("not a surrogate")),
        }
    }

    /// A number, from its first character: an integer node when it has no
    /// fraction or exponent and fits an Int.
    fn number(&mut self, machine: &mut Machine) -> Result<Value, Mistake> {
        let start = self.at;
        if self.peek() == Some('-') {
            self.at += 1;
        }
        match self.peek() {
            Some('0') => {
                self.at += 1;
                if self.peek().is_some_and(|next| next.is_ascii_digit()) {
                    return Err(("a number cannot have a leading zero".into(), self.at));
                }
            }
            Some('1'..='9') => self.digits(),
            _ => return self.expected("a digit"),
        }
        let mut integral = true;
        if self.peek() == Some('.') {
            integral = false;
            self.at += 1;
            if !self.peek().is_some_and(|next| next.is_ascii_digit()) {
                return self.expected("a digit after the `.`");
            }
            self.digits();
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            integral = false;
            self.at += 1;
            if matches!(self.peek(), Some('+' | '-')) {
                self.at += 1;
            }
            if !self.peek().is_some_and(|next| next.is_ascii_digit()) {
                return self.expected("a digit in the exponent");
            }
            self.digits();
        }
        let text: String = self.chars[start..self.at].iter().collect();
        if integral {
            if let Ok(number) = text.parse::<i64>() {
                return Ok(make_value(machine, 2, Value::Int(number)));
            }
        }
        match text.parse::<f64>() {
            Ok(number) if number.is_finite() => Ok(make_value(machine, 3, Value::Float(number))),
            _ => Err((format!("the number {text} is too large"), start)),
        }
    }

    fn digits(&mut self) {
        while self.peek().is_some_and(|next| next.is_ascii_digit()) {
            self.at += 1;
        }
    }

    fn word(&mut self, word: &str) -> bool {
        let matches = word
            .chars()
            .enumerate()
            .all(|(offset, character)| self.chars.get(self.at + offset) == Some(&character));
        if matches {
            self.at += word.len();
        }
        matches
    }

    /// A key and its colon, for the object `object`.
    fn key(&mut self, machine: &mut Machine, object: Value) -> Result<Value, Mistake> {
        self.blanks();
        if self.peek() != Some('"') {
            return self.expected("a string key");
        }
        let start = self.at;
        let text = self.string()?;
        let key = machine.new_string(text.clone());
        let hash = machine_hash(machine, key);
        let repeated = table(machine, object)
            .candidates(hash)
            .into_iter()
            .any(|(_, candidate)| machine.string(candidate) == text);
        if repeated {
            let shown = machine.quote(&text);
            return Err((format!("the key {shown} appears twice"), start));
        }
        self.blanks();
        if self.peek() != Some(':') {
            return self.expected("a `:`");
        }
        self.at += 1;
        Ok(key)
    }
}

/// The hash a string key is filed under (a String needs no code of the
/// program, so this cannot fail).
fn machine_hash(machine: &mut Machine, key: Value) -> i64 {
    match key_hash(machine, key, Span::new(0, 0)) {
        Ok(hash) => hash,
        Err(_) => unreachable!("a String hashes without running code"),
    }
}

/// Reads a text: the root node, or the first mistake.
fn parse(machine: &mut Machine, text: &str) -> Result<Value, Mistake> {
    let mut reader = Reader {
        chars: text.chars().collect(),
        at: 0,
    };
    reader.blanks();
    if reader.peek().is_none() {
        return Err(("the text is empty".into(), reader.at));
    }
    let mut levels: Vec<Level> = Vec::new();
    loop {
        reader.blanks();
        let mut done = match reader.peek() {
            Some(open @ ('{' | '[')) => {
                if levels.len() + 1 > MAX_DEPTH {
                    return Err((
                        format!("the nesting is deeper than {MAX_DEPTH} levels"),
                        reader.at,
                    ));
                }
                reader.at += 1;
                reader.blanks();
                let close = if open == '{' { '}' } else { ']' };
                let node = match open {
                    '{' => make_object(machine),
                    _ => make_array(machine, VecDeque::new()),
                };
                if reader.peek() == Some(close) {
                    reader.at += 1;
                    node
                } else {
                    levels.push(match open {
                        '{' => Level::Object(node, reader.key(machine, node)?),
                        _ => Level::Array(node),
                    });
                    continue;
                }
            }
            Some('"') => {
                let text = reader.string()?;
                let text = machine.new_string(text);
                make_value(machine, 4, text)
            }
            Some('-' | '0'..='9') => reader.number(machine)?,
            Some('t') if reader.word("true") => make_value(machine, 1, Value::Bool(true)),
            Some('f') if reader.word("false") => make_value(machine, 1, Value::Bool(false)),
            Some('n') if reader.word("null") => make_value(machine, 0, Value::Null),
            _ => return reader.expected("a value"),
        };
        // `done` is complete: it goes into the level that holds it, and a
        // level that is closed by this becomes the next `done`.
        loop {
            let Some(level) = levels.last_mut() else {
                reader.blanks();
                if let Some(character) = reader.peek() {
                    let reason = format!("unexpected `{character}` after the value");
                    return Err((reason, reader.at));
                }
                return Ok(done);
            };
            reader.blanks();
            match level {
                Level::Array(array) => {
                    let array = *array;
                    machine.set_slot(done, 0, array);
                    items(machine, array).push_back(done);
                    match reader.peek() {
                        Some(',') => {
                            reader.at += 1;
                            break;
                        }
                        Some(']') => {
                            reader.at += 1;
                            levels.pop();
                            done = array;
                        }
                        _ => return reader.expected("a `,` or `]`"),
                    }
                }
                Level::Object(object, key) => {
                    let (object, key) = (*object, *key);
                    machine.set_slot(done, 0, object);
                    let hash = machine_hash(machine, key);
                    table(machine, object).push(hash, key, done);
                    match reader.peek() {
                        Some(',') => {
                            reader.at += 1;
                            let next = reader.key(machine, object)?;
                            levels.pop();
                            levels.push(Level::Object(object, next));
                            break;
                        }
                        Some('}') => {
                            reader.at += 1;
                            levels.pop();
                            done = object;
                        }
                        _ => return reader.expected("a `,` or `}`"),
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
