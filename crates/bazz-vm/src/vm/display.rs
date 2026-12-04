//! What every value has because it is an `Object` (spec chapter 3): its
//! text (`ToString`), equality (`Equals`, which `==` calls) and its hash
//! code; plus `typeof` and the templates of `String.Format`.
//!
//! Entry points: `Machine::text_of`, `Machine::show`,
//! `Machine::equals`, `Machine::dynamic_type` and
//! `Machine::format`.
//!
//! # Two ways to show a value
//!
//! `Console.WriteLine("Ana")` prints `Ana`, but a List of Strings prints
//! `["Ana", "Bob"]`, with quotes, so you can tell `["a, b"]` from
//! `["a", "b"]`. So there are two functions: `text_of` is `ToString`, the
//! text of the value itself; `show` is how a value looks *inside* another
//! one, where Strings and Chars keep their quotes. Every other value looks
//! the same both ways.

use bazz_check::symbols::SymbolKind;
use bazz_check::types::{Type, TypeId};
use bazz_syntax::span::Span;

use super::{faults, Machine, Run};
use crate::object::Object;
use crate::value::Value;

/// A Float as text: always with a decimal point, so `7.0` does not read as
/// the Int `7`; otherwise the shortest text that reads back as the same
/// number, which is what Rust's `Display` gives.
pub(crate) fn float_text(number: f64) -> String {
    if number.is_nan() {
        "NaN".into()
    } else if number.is_infinite() {
        if number > 0.0 {
            "Infinity"
        } else {
            "-Infinity"
        }
        .into()
    } else if number.fract() == 0.0 && number.abs() < 1e16 {
        format!("{number:.1}")
    } else {
        number.to_string()
    }
}

impl<'a> Machine<'a> {
    /// `value.ToString()`: what `Console.WriteLine` and `"{value}"` print.
    /// `at` is where an exception inside an overridden `ToString` points.
    pub(crate) fn text_of(&mut self, value: Value, at: Span) -> Run<String> {
        match value {
            Value::Char(character) => Ok(character.to_string()),
            Value::Object(handle) => match self.heap.get(handle) {
                Object::String(text) => Ok(self.copy_text(text)),
                _ => self.show(value, at),
            },
            _ => self.show(value, at),
        }
    }

    /// How `value` looks inside a List, a tuple or an object. A List may
    /// hold itself, so showing one can nest without end: the stack check
    /// makes that the fatal error of a full call stack, not a crash.
    pub(crate) fn show(&mut self, value: Value, at: Span) -> Run<String> {
        self.check_stack();
        Ok(match value {
            Value::Null => "null".into(),
            Value::Bool(value) => value.to_string(),
            Value::Int(number) => number.to_string(),
            Value::Sized(_, number) => number.to_string(),
            Value::Float(number) => float_text(number),
            Value::Float32(number) => float_text(number.into()),
            Value::Char(character) => format!("'{}'", character.escape_default()),
            Value::Range(start, end) => format!("{start}..{end}"),
            Value::Type(ty) => self.type_name(ty),
            Value::Enum(symbol) | Value::Function(symbol) => {
                self.program.symbol(symbol).name.clone()
            }
            Value::Object(handle) => return self.show_object(value, handle, at),
            Value::Unset => unreachable!("an unset field is never read: `field` throws"),
        })
    }

    fn show_object(&mut self, value: Value, handle: crate::heap::Handle, at: Span) -> Run<String> {
        let parts = |machine: &mut Self, items: Vec<Value>| -> Run<Vec<String>> {
            items
                .into_iter()
                .map(|item| machine.show(item, at))
                .collect()
        };
        match self.heap.get(handle) {
            Object::String(text) => Ok(self.quote(text)),
            Object::Error { message, .. } => Ok(message.clone()),
            Object::List { items, .. } => {
                let items = items.clone();
                let shown = parts(self, items)?;
                Ok(format!("[{}]", self.join_texts(&shown, ", ")))
            }
            Object::Tuple { items, .. } => {
                let items = items.clone();
                let shown = parts(self, items)?;
                Ok(format!("({})", self.join_texts(&shown, ", ")))
            }
            Object::Anonymous { ty, fields } => {
                let Type::Anonymous(types) = self.type_of(*ty) else {
                    unreachable!("an anonymous object has an anonymous type")
                };
                let names: Vec<String> = types.iter().map(|(name, _)| name.clone()).collect();
                let values = parts(self, fields.clone())?;
                Ok(self.braces(names.into_iter().zip(values)))
            }
            Object::Instance { class, ty, fields } => {
                let (class, ty, fields) = (*class, *ty, fields.clone());
                if let Some(method) = self.user_method(class, "ToString", 0) {
                    self.at = at;
                    let text = self.call_function(method, Some(value), Vec::new())?;
                    return Ok(self.string(text).to_string());
                }
                // The classes of the library write their own text in Rust.
                if let Some(method) = self.native_method(class, "ToString") {
                    self.at = at;
                    let text = self.call_function(method, Some(value), Vec::new())?;
                    return Ok(self.string(text).to_string());
                }
                // An object of a class derived from `Error` shows as an
                // Error does: its message.
                if let Some(part) = self.error_part(value) {
                    if let Object::Error { message, .. } = self.heap.get(part) {
                        return Ok(message.clone());
                    }
                }
                let shown = self.index.classes[&class].shown.clone();
                let mut pairs = Vec::new();
                for (name, slot) in shown {
                    if let Value::Unset = fields[slot] {
                        return self.throw_fault(super::faults::unset_field(&name), at);
                    }
                    pairs.push((name, self.show(fields[slot], at)?));
                }
                let name = self.type_name(ty);
                Ok(format!("{name} {}", self.braces(pairs.into_iter())))
            }
            Object::Closure { ty, .. } => Ok(self.type_name(*ty)),
            Object::Bound { method, .. } => Ok(self.program.symbol(*method).name.clone()),
            Object::Native { name, .. } => Ok(name.clone()),
            Object::Cell(_) | Object::State(_) => {
                unreachable!("a cell or a library state is never a value")
            }
        }
    }

    /// A String as it shows inside another value: in quotes, with the
    /// characters that need it escaped.
    pub(crate) fn quote(&self, text: &str) -> String {
        let mut quoted = String::new();
        self.push_text(&mut quoted, "\"");
        let mut buffer = [0; 4];
        for character in text.chars() {
            let piece = match character {
                '"' => "\\\"",
                '\\' => "\\\\",
                '\n' => "\\n",
                '\t' => "\\t",
                '\r' => "\\r",
                _ => character.encode_utf8(&mut buffer),
            };
            self.push_text(&mut quoted, piece);
        }
        self.push_text(&mut quoted, "\"");
        quoted
    }

    /// `{ name: value, ... }`, the fields of an object as it shows.
    fn braces(&self, pairs: impl Iterator<Item = (String, String)>) -> String {
        let pairs: Vec<String> = pairs
            .map(|(name, value)| format!("{name}: {value}"))
            .collect();
        match pairs.is_empty() {
            true => "{}".into(),
            false => format!("{{ {} }}", self.join_texts(&pairs, ", ")),
        }
    }

    /// A method of the program that `class` (or a base) declares with this
    /// name and number of parameters: an override of `ToString` or
    /// `Equals`.
    pub(crate) fn user_method(
        &self,
        class: bazz_check::symbols::SymbolId,
        name: &str,
        parameters: usize,
    ) -> Option<bazz_check::symbols::SymbolId> {
        let first = self.find_member(class, name)?;
        self.program
            .overloads_of(first)
            .into_iter()
            .find(|&method| {
                matches!(self.program.symbol(method).kind, SymbolKind::Method)
                    && self.index.functions.get(&method).is_some_and(|function| {
                        function.has_body && function.parameters == parameters
                    })
            })
    }

    /// The method `name` of a class of the library that Rust runs, such as
    /// the `ToString` of a Dictionary.
    pub(crate) fn native_method(
        &self,
        class: bazz_check::symbols::SymbolId,
        name: &str,
    ) -> Option<bazz_check::symbols::SymbolId> {
        let method = self.find_member(class, name)?;
        self.index.natives.contains(&method).then_some(method)
    }

    /// The type as people write it: `List<Int>`, `{ name: String }`.
    pub(crate) fn type_name(&self, ty: TypeId) -> String {
        self.types.borrow().display(ty, self.program)
    }

    /// `a == b` (spec chapter 3, "Equality"): by value for numbers, Bools,
    /// Chars, Strings, enum values, Types, tuples, anonymous objects and
    /// structs; by identity for objects of a class, unless the class
    /// overrides `Equals`.
    pub(crate) fn equals(&mut self, left: Value, right: Value, at: Span) -> Run<bool> {
        // Tuples inside tuples nest as deep as the values do.
        self.check_stack();
        Ok(match (left, right) {
            (Value::Null, Value::Null) => true,
            (Value::Null, _) | (_, Value::Null) => false,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Char(a), Value::Char(b)) => a == b,
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Sized(_, a), Value::Sized(_, b)) => a == b,
            (Value::Range(a, b), Value::Range(c, d)) => (a, b) == (c, d),
            (Value::Type(a), Value::Type(b)) => a == b,
            (Value::Enum(a), Value::Enum(b)) | (Value::Function(a), Value::Function(b)) => a == b,
            (Value::Object(a), Value::Object(b)) => return self.equal_objects(left, a, b, at),
            (Value::Float(_) | Value::Int(_) | Value::Float32(_), _) => {
                match (number(left), number(right)) {
                    (Some(a), Some(b)) => a == b,
                    _ => false,
                }
            }
            _ => false,
        })
    }

    fn equal_objects(
        &mut self,
        left: Value,
        a: crate::heap::Handle,
        b: crate::heap::Handle,
        at: Span,
    ) -> Run<bool> {
        if let Object::Instance { class, .. } = self.heap.get(a) {
            if let Some(method) = self.user_method(*class, "Equals", 1) {
                self.at = at;
                let result = self.call_function(method, Some(left), vec![Value::Object(b)])?;
                return Ok(matches!(result, Value::Bool(true)));
            }
        }
        let pairs = match (self.heap.get(a), self.heap.get(b)) {
            (Object::String(x), Object::String(y)) => return Ok(x == y),
            (Object::Tuple { items: x, .. }, Object::Tuple { items: y, .. })
            | (Object::Anonymous { fields: x, .. }, Object::Anonymous { fields: y, .. }) => {
                x.iter().copied().zip(y.iter().copied()).collect::<Vec<_>>()
            }
            (
                Object::Instance {
                    class: x_class,
                    fields: x,
                    ..
                },
                Object::Instance {
                    class: y_class,
                    fields: y,
                    ..
                },
            ) if x_class == y_class && self.program.is_struct(*x_class) => {
                x.iter().copied().zip(y.iter().copied()).collect()
            }
            _ => return Ok(a == b),
        };
        for (x, y) in pairs {
            if !self.equals(x, y, at)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// `HashCode()`: equal values give equal numbers. A class instance
    /// hashes its identity, the number of its slot on the heap, which is
    /// why spec chapter 13 leaves the number itself unspecified: it
    /// depends on what the heap held before.
    pub(crate) fn hash_code(&mut self, value: Value, at: Span) -> Run<i64> {
        // FNV-1a over the text `show` gives: equal values show the same.
        let hash_text = |text: &str| {
            let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
            for byte in text.bytes() {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x0100_0000_01b3);
            }
            hash as i64
        };
        if let Some(class) = self.class_of(value) {
            if let Some(method) = self.user_method(class, "HashCode", 0) {
                self.at = at;
                if let Value::Int(hash) = self.call_function(method, Some(value), Vec::new())? {
                    return Ok(hash);
                }
            }
            if !self.program.is_struct(class) {
                return Ok(value.handle().expect("an object").index() as i64);
            }
        }
        let text = self.show(value, at)?;
        Ok(hash_text(&text))
    }

    /// The type of a value while the program runs: what `typeof x` gives.
    pub(crate) fn dynamic_type(&self, value: Value) -> TypeId {
        let common = &self.common;
        match value {
            Value::Null => common.null,
            Value::Bool(_) => common.bool,
            Value::Int(_) => common.int,
            Value::Float(_) => common.float,
            Value::Char(_) => common.char,
            Value::Range(..) => common.range,
            Value::Type(_) => common.type_,
            Value::Sized(..) | Value::Float32(_) | Value::Function(_) | Value::Unset => {
                self.sized_type(value).unwrap_or(common.object)
            }
            Value::Enum(symbol) => {
                let enumeration = self.program.symbol(symbol).parent.expect("an enum value");
                self.index.named_types[&enumeration]
            }
            Value::Object(handle) => match self.heap.get(handle) {
                Object::String(_) => common.string,
                Object::Error { class: None, .. } => common.error,
                Object::Error {
                    class: Some(class), ..
                } => self.types.borrow_mut().intern(Type::BuiltinError(*class)),
                Object::List { ty, .. }
                | Object::Tuple { ty, .. }
                | Object::Instance { ty, .. }
                | Object::Anonymous { ty, .. }
                | Object::Closure { ty, .. } => *ty,
                Object::Bound { .. }
                | Object::Native { .. }
                | Object::Cell(_)
                | Object::State(_) => common.object,
            },
        }
    }

    fn sized_type(&self, value: Value) -> Option<TypeId> {
        let name = match value {
            Value::Sized(number, _) => number.name(),
            Value::Float32(_) => "Float32",
            _ => return None,
        };
        let symbol = self.program.library.get(name)?;
        self.index.named_types.get(symbol).copied()
    }

    /// `typeof(x).Fields`: the field names of a class, a struct or an
    /// anonymous type, in order; no names for any other type.
    pub(crate) fn type_fields(&self, ty: TypeId) -> Vec<String> {
        match self.type_of(ty) {
            Type::Class { symbol, .. } => self
                .index
                .classes
                .get(&symbol)
                .map(|class| class.shown.iter().map(|(name, _)| name.clone()).collect())
                .unwrap_or_default(),
            Type::Anonymous(fields) => fields.iter().map(|(name, _)| name.clone()).collect(),
            _ => Vec::new(),
        }
    }

    /// `typeof(x).Base`: the base class; `Object` for a class with none
    /// and for every type that is not a class; `null` for `Object` itself.
    pub(crate) fn type_base(&self, ty: TypeId) -> Value {
        match self.type_of(ty) {
            Type::Object => Value::Null,
            Type::BuiltinError(_) => Value::Type(self.common.error),
            Type::Class { symbol, .. } => {
                let base = self.program.class_info(symbol).and_then(|info| info.base);
                match base.and_then(|base| self.index.named_types.get(&base)) {
                    Some(&base) => Value::Type(base),
                    None => Value::Type(self.common.object),
                }
            }
            _ => Value::Type(self.common.object),
        }
    }

    /// Fills the numbered placeholders of `template` with `arguments`
    /// (spec chapter 5, "Formatting"). A template read while the program
    /// runs is checked here: a placeholder without its argument, or a
    /// brace that is not a placeholder, `{{` or `}}`, throws a `FormatError`.
    pub(crate) fn format(&mut self, template: &str, arguments: &[Value], at: Span) -> Run<String> {
        let mut text = String::new();
        let mut characters = template.chars().peekable();
        while let Some(character) = characters.next() {
            match character {
                '{' if characters.peek() == Some(&'{') => {
                    characters.next();
                    text.push('{');
                }
                '}' if characters.peek() == Some(&'}') => {
                    characters.next();
                    text.push('}');
                }
                '{' => {
                    let mut inside = String::new();
                    let mut closed = false;
                    for next in characters.by_ref() {
                        if next == '}' {
                            closed = true;
                            break;
                        }
                        inside.push(next);
                    }
                    if !closed {
                        return self.throw_fault(faults::unclosed_brace(), at);
                    }
                    let Ok(position) = inside.parse::<usize>() else {
                        return self.throw_fault(faults::not_a_placeholder(&inside), at);
                    };
                    let Some(&argument) = arguments.get(position) else {
                        return self
                            .throw_fault(faults::missing_argument(position, arguments.len()), at);
                    };
                    let argument = self.text_of(argument, at)?;
                    self.push_text(&mut text, &argument);
                }
                '}' => return self.throw_fault(faults::stray_brace(), at),
                _ => text.push(character),
            }
        }
        Ok(text)
    }
}

fn number(value: Value) -> Option<f64> {
    match value {
        Value::Int(number) => Some(number as f64),
        Value::Float(number) => Some(number),
        Value::Float32(number) => Some(number.into()),
        _ => None,
    }
}
