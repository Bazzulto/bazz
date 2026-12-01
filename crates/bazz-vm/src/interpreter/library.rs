//! The library while the program runs: the namespace `Bazzulto` (spec
//! chapter 13), written in Rust.
//!
//! Entry points: `Interpreter::native` (a call of a library function or
//! method) and `Interpreter::library_property` (`text.Length`,
//! `err.Message`, `typeof(p).Name`).
//!
//! The checker knows the library's signatures (bazz-check,
//! `typecheck/library.rs`); this file knows what each one does. A library
//! member has no symbol of its own, so a call arrives here with its name
//! and the value before the dot, and the value says which type's member it
//! is: `Contains` on a String and `Contains` on a List are two functions.

use bazz_check::symbols::{SymbolId, SymbolKind};
use bazz_check::types::{Type, TypeId};
use bazz_syntax::span::Span;

use super::numbers::convert;
use super::{Interpreter, Run, Stop};
use crate::object::Object;
use crate::value::Value;

impl<'a> Interpreter<'a> {
    /// A call of the library: `Console.WriteLine(x)` (with `owner`) or
    /// `xs.Map(f)` (with `receiver`). `at` is where an exception points; `ty`
    /// is the type of the call, for the Lists and tuples it makes.
    pub(crate) fn native(
        &mut self,
        owner: Option<SymbolId>,
        receiver: Option<Value>,
        name: &str,
        at: Span,
        ty: TypeId,
        arguments: Vec<Value>,
    ) -> Run<Value> {
        match (owner, receiver) {
            (Some(owner), _) => self.static_native(owner, name, at, ty, arguments),
            (None, Some(receiver)) => self.method_native(receiver, name, at, ty, arguments),
            (None, None) => unreachable!("a library call has a type or a value before the dot"),
        }
    }

    fn static_native(
        &mut self,
        owner: SymbolId,
        name: &str,
        at: Span,
        ty: TypeId,
        arguments: Vec<Value>,
    ) -> Run<Value> {
        if let SymbolKind::Enum(_) = self.program.symbol(owner).kind {
            // `Color.FromInt(n)`, the one library member of every enum.
            let Value::Int(number) = arguments[0] else {
                unreachable!("FromInt takes an Int")
            };
            let enumeration = self.program.symbol(owner).name.clone();
            return match self.enum_from_int(owner, number)? {
                Some(value) => Ok(self.result(ty, value, Value::Null)),
                None => {
                    let error =
                        self.error(format!("no value of {enumeration} has the number {number}"));
                    Ok(self.result(ty, Value::Null, error))
                }
            };
        }
        let owner = self.program.symbol(owner).name.as_str();
        match (owner, name) {
            ("Console", "WriteLine" | "Write") => {
                let mut text = self.text_of(arguments[0], at)?;
                if name == "WriteLine" {
                    text.push('\n');
                }
                // A program whose output is closed has nobody to tell.
                let _ = self.out.write_all(text.as_bytes());
                Ok(Value::Null)
            }
            ("Debug", "Assert") => match arguments[0] {
                Value::Bool(false) => {
                    let message = self.string(arguments[1]).to_string();
                    self.throw_fault(super::faults::assertion(&message), at)
                }
                _ => Ok(Value::Null),
            },
            ("Int" | "Int64", "Parse") => {
                let text = self.string(arguments[0]).to_string();
                match text.parse::<i64>() {
                    Ok(number) => Ok(self.result(ty, Value::Int(number), Value::Null)),
                    Err(_) => {
                        let error = self.error(format!("invalid integer \"{text}\""));
                        Ok(self.result(ty, Value::Null, error))
                    }
                }
            }
            ("String", "Format") => {
                let template = self.string(arguments[0]).to_string();
                let text = self.format(&template, &arguments[1..], at)?;
                Ok(self.new_string(text))
            }
            ("Error", "Format") => {
                let template = self.string(arguments[0]).to_string();
                let text = self.format(&template, &arguments[1..], at)?;
                Ok(self.error(text))
            }
            ("Char", "FromCode") => {
                let Value::Int(code) = arguments[0] else {
                    unreachable!("FromCode takes an Int")
                };
                match u32::try_from(code).ok().and_then(char::from_u32) {
                    Some(character) => Ok(self.result(ty, Value::Char(character), Value::Null)),
                    None => {
                        let error =
                            self.error(format!("{code} is not the code of a Unicode character"));
                        Ok(self.result(ty, Value::Null, error))
                    }
                }
            }
            _ => unreachable!("the checker knows every static function of the library"),
        }
    }

    fn method_native(
        &mut self,
        receiver: Value,
        name: &str,
        at: Span,
        ty: TypeId,
        arguments: Vec<Value>,
    ) -> Run<Value> {
        if let Some(value) = self.result_method(receiver, name, at, ty, &arguments)? {
            return Ok(value);
        }
        match name {
            "ToString" => {
                let text = self.text_of(receiver, at)?;
                return Ok(self.new_string(text));
            }
            "Equals" => return Ok(Value::Bool(self.equals(receiver, arguments[0], at)?)),
            "HashCode" => return Ok(Value::Int(self.hash_code(receiver, at)?)),
            _ => {}
        }
        match receiver {
            Value::Enum(value) if name == "ToInt" => {
                return Ok(Value::Int(self.enum_number(value)?))
            }
            Value::Int(_) | Value::Float(_) | Value::Float32(_) | Value::Sized(..) => {
                return self.number_method(receiver, name, at, &arguments)
            }
            Value::Char(character) => return Ok(char_method(character, name)),
            Value::Range(start, end) => {
                let Value::Int(number) = arguments[0] else {
                    unreachable!("Contains takes an Int")
                };
                return Ok(Value::Bool((start..end).contains(&number)));
            }
            _ => {}
        }
        let handle = receiver.handle().expect("a library method of an object");
        match self.heap.get(handle) {
            Object::String(text) => {
                let text = text.clone();
                self.string_method(&text, name, at, &arguments)
            }
            Object::List { .. } => self.list_method(receiver, name, at, ty, arguments),
            _ => unreachable!("the checker knows every method of the library"),
        }
    }

    /// `.Try()`, `.OrElse(...)`, `.OrThrow(...)` and `.MapError(...)` on a
    /// result (spec chapter 9). `None` when the value is not a result or
    /// the name is not one of them.
    fn result_method(
        &mut self,
        receiver: Value,
        name: &str,
        at: Span,
        ty: TypeId,
        arguments: &[Value],
    ) -> Run<Option<Value>> {
        if !matches!(name, "Try" | "OrElse" | "OrThrow" | "MapError") {
            return Ok(None);
        }
        // A result is a tuple whose last element is the Error, or the bare
        // `Error?` of a function with no other result.
        let (values, error) = match receiver {
            Value::Null => (None, Value::Null),
            _ if self.error_part(receiver).is_some() => (None, receiver),
            Value::Object(handle) => match self.heap.get(handle) {
                Object::Tuple { items, .. } => {
                    let (error, values) = items.split_last().expect("a result has an Error");
                    (Some(values.to_vec()), *error)
                }
                _ => return Ok(None),
            },
            _ => return Ok(None),
        };
        let failed = !matches!(error, Value::Null);
        let value = |interpreter: &mut Self| match &values {
            None => Value::Null,
            Some(values) if values.len() == 1 => values[0],
            Some(values) => interpreter.allocate(Object::Tuple {
                ty,
                items: values.clone(),
            }),
        };
        Ok(Some(match name {
            "Try" if failed => return Err(Stop::Fail(error)),
            "Try" => value(self),
            "OrElse" if failed => arguments[0],
            "OrElse" => value(self),
            // An Error that wraps the one of the result: what was being
            // done, and why it failed, with the original as `Inner`.
            "OrThrow" if failed => {
                let message = self.string(arguments[0]).to_string();
                let reason = self.text_of(error, at)?;
                let wrapped = self.allocate(Object::Error {
                    class: None,
                    message: super::faults::or_throw(&message, &reason),
                    inner: error,
                });
                return self.throw_value(wrapped, at);
            }
            "OrThrow" => value(self),
            _ if failed => {
                let replaced = self.call_value(arguments[0], vec![error])?;
                let Object::Tuple { ty, items } =
                    self.heap.get(receiver.handle().expect("a result"))
                else {
                    unreachable!("MapError applies to a tuple result")
                };
                let (ty, mut items) = (*ty, items.clone());
                *items.last_mut().expect("a result has an Error") = replaced;
                self.allocate(Object::Tuple { ty, items })
            }
            _ => receiver,
        }))
    }

    fn number_method(
        &mut self,
        receiver: Value,
        name: &str,
        at: Span,
        arguments: &[Value],
    ) -> Run<Value> {
        if name == "Round" {
            let (Value::Float(number), Value::Int(digits)) = (receiver, arguments[0]) else {
                unreachable!("Round applies to a Float and takes an Int")
            };
            // Half away from zero, as Rust's `round`: 2.5 becomes 3.
            let scale = 10f64.powi(digits.clamp(0, 300) as i32);
            return Ok(Value::Float((number * scale).round() / scale));
        }
        let target = name.strip_prefix("To").expect("a conversion: To<Type>()");
        match convert(receiver, target) {
            Ok(value) => Ok(value),
            Err(message) => self.throw_fault(message, at),
        }
    }

    fn string_method(
        &mut self,
        text: &str,
        name: &str,
        at: Span,
        arguments: &[Value],
    ) -> Run<Value> {
        Ok(match name {
            "Upper" | "Lower" => {
                let mut changed = String::new();
                let mut buffer = [0; 4];
                for character in text.chars() {
                    let mut each = |piece: char| {
                        self.push_text(&mut changed, piece.encode_utf8(&mut buffer));
                    };
                    match name {
                        "Upper" => character.to_uppercase().for_each(&mut each),
                        _ => character.to_lowercase().for_each(&mut each),
                    }
                }
                self.new_string(changed)
            }
            "Contains" => Value::Bool(text.contains(self.string(arguments[0]))),
            "Split" => {
                let separator = self.string(arguments[0]).to_string();
                let mut items = Vec::new();
                for part in text.split(separator.as_str()) {
                    self.grow_items(&mut items, 1);
                    let part = self.copy_text(part);
                    items.push(self.new_string(part));
                }
                let ty = self.common.strings;
                self.allocate(Object::List { ty, items })
            }
            "Format" => {
                let formatted = self.format(text, arguments, at)?;
                self.new_string(formatted)
            }
            _ => unreachable!("the checker knows every method of String"),
        })
    }

    /// The methods of `List<T>` (spec chapter 5, "Lists"). The ones that
    /// take a function call it back with `call_value`.
    fn list_method(
        &mut self,
        list: Value,
        name: &str,
        at: Span,
        ty: TypeId,
        arguments: Vec<Value>,
    ) -> Run<Value> {
        let items = self.list_items(list);
        let list_type = match self.heap.get(list.handle().expect("a List")) {
            Object::List { ty, .. } => *ty,
            _ => unreachable!("a List"),
        };
        let element = match self.type_of(list_type) {
            Type::List(element) => element,
            _ => self.common.object,
        };
        let test = |interpreter: &mut Self, item: Value| -> Run<bool> {
            match arguments.first() {
                None => Ok(true),
                Some(&test) => Ok(matches!(
                    interpreter.call_value(test, vec![item])?,
                    Value::Bool(true)
                )),
            }
        };
        Ok(match name {
            "Map" => {
                let result = self.allocate(Object::List {
                    ty,
                    items: Vec::new(),
                });
                for item in items {
                    let mapped = self.call_value(arguments[0], vec![item])?;
                    self.push_item(result, mapped);
                }
                result
            }
            "Filter" => {
                let result = self.allocate(Object::List {
                    ty: list_type,
                    items: Vec::new(),
                });
                for item in items {
                    if test(self, item)? {
                        self.push_item(result, item);
                    }
                }
                result
            }
            "Reduce" => {
                let mut total = arguments[0];
                for item in items {
                    self.root(total);
                    total = self.call_value(arguments[1], vec![total, item])?;
                }
                total
            }
            "Sum" => {
                let mut total = match self.type_of(element) {
                    Type::Float => Value::Float(0.0),
                    _ => self.coerce(Value::Int(0), element),
                };
                for item in items {
                    total = match super::numbers::arithmetic(
                        bazz_syntax::ast::BinaryOperator::Add,
                        total,
                        item,
                    ) {
                        Ok(total) => total,
                        Err(message) => return self.throw_fault(message, at),
                    };
                }
                total
            }
            "Count" => {
                let mut count = 0;
                for item in items {
                    if test(self, item)? {
                        count += 1;
                    }
                }
                Value::Int(count)
            }
            "First" | "FirstOrNull" => {
                for item in items {
                    if test(self, item)? {
                        return Ok(item);
                    }
                }
                match (name, arguments.is_empty()) {
                    ("FirstOrNull", _) => Value::Null,
                    (_, true) => return self.throw_fault(super::faults::first_of_empty(), at),
                    _ => return self.throw_fault(super::faults::first_no_match(), at),
                }
            }
            "ForEach" => {
                for item in items {
                    self.call_value(arguments[0], vec![item])?;
                }
                Value::Null
            }
            "Add" => {
                let item = self.store(arguments[0], Some(element));
                self.push_item(list, item);
                Value::Null
            }
            "Join" => {
                let separator = self.string(arguments[0]).to_string();
                let mut parts = Vec::new();
                for item in items {
                    parts.push(self.text_of(item, at)?);
                }
                let joined = self.join_texts(&parts, &separator);
                self.new_string(joined)
            }
            "Contains" => {
                for item in items {
                    if self.equals(item, arguments[0], at)? {
                        return Ok(Value::Bool(true));
                    }
                }
                Value::Bool(false)
            }
            _ => unreachable!("the checker knows every method of List"),
        })
    }

    /// Appends to a List. A List that cannot grow is memory exhausted, a
    /// fatal error, and not a crash of the allocator inside `push`.
    fn push_item(&mut self, list: Value, item: Value) {
        let limit = self.heap.buffer_limit();
        let grown = match self.heap.get_mut(list.handle().expect("a List")) {
            Object::List { items, .. } if items.len() < limit => {
                items.try_reserve(1).map(|_| items.push(item)).is_ok()
            }
            _ => false,
        };
        if !grown {
            self.fatal(super::exceptions::MEMORY_EXHAUSTED);
        }
    }

    /// A property of a library type: `Length`, `Message`, `Name`...
    pub(crate) fn library_property(&mut self, receiver: Value, name: &str) -> Run<Value> {
        Ok(match (receiver, name) {
            (Value::Char(character), "Code") => Value::Int(character as i64),
            (Value::Range(start, _), "Start") => Value::Int(start),
            (Value::Range(_, end), "End") => Value::Int(end),
            (Value::Range(start, end), "Count") => Value::Int((end - start).max(0)),
            (Value::Type(ty), "Name") => {
                let name = self.type_name(ty);
                self.new_string(name)
            }
            (Value::Type(ty), "Fields") => {
                let mut items = Vec::new();
                for field in self.type_fields(ty) {
                    items.push(self.new_string(field));
                }
                let ty = self.common.strings;
                self.allocate(Object::List { ty, items })
            }
            (Value::Type(ty), "Base") => self.type_base(ty),
            // `Message` and `Inner` of an Error, or of an object of a class
            // derived from it, whose Error part holds them.
            (Value::Object(_), "Message" | "Inner") if self.error_part(receiver).is_some() => {
                let part = self.error_part(receiver).expect("an Error part");
                let Object::Error { message, inner, .. } = self.heap.get(part) else {
                    unreachable!("an Error part is an Error")
                };
                match name {
                    "Message" => {
                        let message = message.clone();
                        self.new_string(message)
                    }
                    _ => *inner,
                }
            }
            (Value::Object(handle), _) => match (self.heap.get(handle), name) {
                (Object::String(text), "Length") => Value::Int(text.chars().count() as i64),
                (Object::List { items, .. }, "Length") => Value::Int(items.len() as i64),
                _ => unreachable!("the checker knows every property of the library"),
            },
            _ => unreachable!("the checker knows every property of the library"),
        })
    }

    /// A new Error with this message.
    pub(crate) fn error(&mut self, message: String) -> Value {
        self.allocate(Object::Error {
            class: None,
            message,
            inner: Value::Null,
        })
    }

    /// A result `(value, error)` of type `ty`.
    fn result(&mut self, ty: TypeId, value: Value, error: Value) -> Value {
        self.allocate(Object::Tuple {
            ty,
            items: vec![value, error],
        })
    }
}

/// The methods of `Char` (spec chapter 13).
fn char_method(character: char, name: &str) -> Value {
    let single = |mut changed: std::char::ToUppercase| match (changed.next(), changed.next()) {
        (Some(one), None) => one,
        _ => character,
    };
    match name {
        "IsDigit" => Value::Bool(character.is_ascii_digit()),
        "IsLetter" => Value::Bool(character.is_alphabetic()),
        "IsWhiteSpace" => Value::Bool(character.is_whitespace()),
        "IsUpper" => Value::Bool(character.is_uppercase()),
        "IsLower" => Value::Bool(character.is_lowercase()),
        "ToUpper" => Value::Char(single(character.to_uppercase())),
        "ToLower" => {
            let mut changed = character.to_lowercase();
            Value::Char(match (changed.next(), changed.next()) {
                (Some(one), None) => one,
                _ => character,
            })
        }
        _ => unreachable!("the checker knows every method of Char"),
    }
}
