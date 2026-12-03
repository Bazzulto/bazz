//! The library while the program runs: the namespace `Bazzulto` (spec
//! chapter 13), written in Rust.
//!
//! Entry points: `Machine::native` (a call of a library function or
//! method) and `Machine::library_property` (`text.Length`,
//! `err.Message`, `typeof(p).Name`).
//!
//! The checker knows the library's signatures (bazz-check,
//! `typecheck/library.rs`); this file knows what each one does. A library
//! member has no symbol of its own, so a call arrives here with its name
//! and the value before the dot, and the value says which type's member it
//! is: `Contains` on a String and `Contains` on a List are two functions.
//!
//! # Calling a function back from the loop
//!
//! `Map`, `Filter`, `Reduce`, `Count`, `First`, `FirstOrNull`, `ForEach`
//! and a result's `MapError` take a function and call it back. They do not
//! call it from Rust: each is a `Walk`, which knows what is done so far
//! and which element is next. `walk` gives the loop the function's next
//! call, and the frame of that call carries the walk (`After::Walk`); when
//! the frame returns, `walk` takes its result and gives the call after it,
//! or, at the end, the method's result. A lambda that recurses through
//! `Map` is then as deep as any recursion (`calls.rs`, "One loop for every
//! call").

use bazz_check::symbols::{SymbolId, SymbolKind};
use bazz_check::types::{Type, TypeId};
use bazz_syntax::span::Span;

use super::calls::Callee;
use super::numbers::{convert, parse};
use super::{After, Call, Machine, Reply, Run};
use crate::heap::Handle;
use crate::object::Object;
use crate::value::Value;

/// A library method calling its function back, between two calls (see the
/// top of this file).
pub(crate) struct Walk {
    method: Method,
    function: Value,
    /// The elements it goes over, and the position of the next one.
    items: Vec<Value>,
    next: usize,
    /// What it has so far: the List `Map` or `Filter` builds, the total of
    /// `Reduce`, the number `Count` counts; for `MapError`, the result
    /// whose Error is replaced.
    total: Value,
    /// Where an exception of the method points: the call's name.
    at: Span,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Method {
    Map,
    Filter,
    Reduce,
    Count,
    First,
    FirstOrNull,
    ForEach,
    MapError,
}

impl Walk {
    pub(crate) fn trace(&self, found: &mut Vec<Handle>) {
        let values = [self.function, self.total]
            .into_iter()
            .chain(self.items.iter().copied());
        found.extend(values.filter_map(Value::handle));
    }
}

impl<'a> Machine<'a> {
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
    ) -> Run<Reply> {
        match (owner, receiver) {
            (Some(owner), _) => self
                .static_native(owner, name, at, arguments)
                .map(Reply::Value),
            (None, Some(receiver)) => self.method_native(receiver, name, at, ty, arguments),
            (None, None) => unreachable!("a library call has a type or a value before the dot"),
        }
    }

    fn static_native(
        &mut self,
        owner: SymbolId,
        name: &str,
        at: Span,
        arguments: Vec<Value>,
    ) -> Run<Value> {
        if let SymbolKind::Enum(_) = self.program.symbol(owner).kind {
            // `Color.FromInt(n)`, the one library member of every enum.
            let Value::Int(number) = arguments[0] else {
                unreachable!("FromInt takes an Int")
            };
            return match self.enum_from_int(owner, number)? {
                Some(value) => Ok(value),
                None => {
                    let enumeration = &self.program.symbol(owner).name;
                    self.throw_fault(super::faults::no_enum_value(enumeration, number), at)
                }
            };
        }
        if name == "Parse" {
            // `Int.Parse`, `Byte.Parse`, `Bool.Parse`...: the Parse of every
            // type that implements `IParsable<T>`.
            let parsed = self.type_of(self.index.named_types[&owner]);
            let text = self.string(arguments[0]).to_string();
            let shown = self.show(arguments[0], at)?;
            return match parse(&text, &parsed, &shown) {
                Ok(value) => Ok(value),
                Err(fault) => self.throw_fault(fault, at),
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
                    Some(character) => Ok(Value::Char(character)),
                    None => self.throw_fault(super::faults::not_a_character_code(code), at),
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
    ) -> Run<Reply> {
        if let Some(reply) = self.result_method(receiver, name, at, ty, &arguments)? {
            return Ok(reply);
        }
        let value = match name {
            "ToString" => {
                let text = self.text_of(receiver, at)?;
                self.new_string(text)
            }
            "Equals" => Value::Bool(self.equals(receiver, arguments[0], at)?),
            "HashCode" => Value::Int(self.hash_code(receiver, at)?),
            _ => match receiver {
                Value::Enum(value) if name == "ToInt" => Value::Int(self.enum_number(value)?),
                Value::Int(_) | Value::Float(_) | Value::Float32(_) | Value::Sized(..) => {
                    self.number_method(receiver, name, at, &arguments)?
                }
                Value::Char(character) => char_method(character, name),
                Value::Range(start, end) => {
                    let Value::Int(number) = arguments[0] else {
                        unreachable!("Contains takes an Int")
                    };
                    Value::Bool((start..end).contains(&number))
                }
                _ => {
                    let handle = receiver.handle().expect("a library method of an object");
                    match self.heap.get(handle) {
                        Object::String(text) => {
                            let text = text.clone();
                            self.string_method(&text, name, at, &arguments)?
                        }
                        Object::List { .. } => {
                            return self.list_method(receiver, name, at, ty, arguments)
                        }
                        _ => unreachable!("the checker knows every method of the library"),
                    }
                }
            },
        };
        Ok(value.into())
    }

    /// `.OrElse(...)`, `.OrThrow(...)` and `.MapError(...)` on a result,
    /// what a `try` expression gives (spec chapter 9). `None` when the
    /// value is not a result or the name is not one of them.
    fn result_method(
        &mut self,
        receiver: Value,
        name: &str,
        at: Span,
        ty: TypeId,
        arguments: &[Value],
    ) -> Run<Option<Reply>> {
        if !matches!(name, "OrElse" | "OrThrow" | "MapError") {
            return Ok(None);
        }
        // A result is a tuple whose last element is the Error, or the bare
        // `Error?` of code that gives nothing.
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
        let value = |machine: &mut Self| match &values {
            None => Value::Null,
            Some(values) if values.len() == 1 => values[0],
            Some(values) => machine.allocate(Object::Tuple {
                ty,
                items: values.clone(),
            }),
        };
        Ok(Some(
            match name {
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
                    let walk = Walk {
                        method: Method::MapError,
                        function: arguments[0],
                        items: vec![error],
                        next: 0,
                        total: receiver,
                        at,
                    };
                    return self.walk(Box::new(walk), None).map(Some);
                }
                _ => receiver,
            }
            .into(),
        ))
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
    /// take a function start a `Walk`.
    fn list_method(
        &mut self,
        list: Value,
        name: &str,
        at: Span,
        ty: TypeId,
        arguments: Vec<Value>,
    ) -> Run<Reply> {
        // The methods that go over the List go over a copy, so a callback
        // that changes the List does not change what they go over. `Add`
        // goes over nothing, and copying would make each `Add` as slow as
        // the List is long.
        let items = match name {
            "Add" => Vec::new(),
            _ => self.list_items(list),
        };
        let list_type = match self.heap.get(list.handle().expect("a List")) {
            Object::List { ty, .. } => *ty,
            _ => unreachable!("a List"),
        };
        let element = match self.type_of(list_type) {
            Type::List(element) => element,
            _ => self.common.object,
        };
        let method = match (name, arguments.is_empty()) {
            ("Map", _) => Some(Method::Map),
            ("Filter", _) => Some(Method::Filter),
            ("Reduce", _) => Some(Method::Reduce),
            ("ForEach", _) => Some(Method::ForEach),
            // Without a function, these three test nothing.
            ("Count", false) => Some(Method::Count),
            ("First", false) => Some(Method::First),
            ("FirstOrNull", false) => Some(Method::FirstOrNull),
            _ => None,
        };
        if let Some(method) = method {
            let (function, total) = match method {
                Method::Map => (
                    arguments[0],
                    self.allocate(Object::List {
                        ty,
                        items: Vec::new(),
                    }),
                ),
                Method::Filter => {
                    let ty = list_type;
                    (
                        arguments[0],
                        self.allocate(Object::List {
                            ty,
                            items: Vec::new(),
                        }),
                    )
                }
                Method::Reduce => (arguments[1], arguments[0]),
                Method::Count => (arguments[0], Value::Int(0)),
                _ => (arguments[0], Value::Null),
            };
            let walk = Walk {
                method,
                function,
                items,
                next: 0,
                total,
                at,
            };
            return self.walk(Box::new(walk), None);
        }
        let value = match name {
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
            "Count" => Value::Int(items.len() as i64),
            "First" | "FirstOrNull" => match (items.first(), name) {
                (Some(&item), _) => item,
                (None, "FirstOrNull") => Value::Null,
                (None, _) => return self.throw_fault(super::faults::first_of_empty(), at),
            },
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
                let mut found = false;
                for item in items {
                    if self.equals(item, arguments[0], at)? {
                        found = true;
                        break;
                    }
                }
                Value::Bool(found)
            }
            _ => unreachable!("the checker knows every method of List"),
        };
        Ok(value.into())
    }

    /// One turn of a `Walk`: takes `answer`, what the function gave for
    /// the element before, and gives the function's next call, or the
    /// method's result when it is done. A function of the library, such as
    /// `Console.WriteLine` passed to `ForEach`, runs here at once.
    pub(crate) fn walk(&mut self, mut walk: Box<Walk>, mut answer: Option<Value>) -> Run<Reply> {
        loop {
            if let Some(answer) = answer.take() {
                let item = walk.items[walk.next - 1];
                let yes = matches!(answer, Value::Bool(true));
                match walk.method {
                    Method::Map => self.push_item(walk.total, answer),
                    Method::Filter if yes => self.push_item(walk.total, item),
                    Method::Reduce => walk.total = answer,
                    Method::Count if yes => {
                        if let Value::Int(count) = walk.total {
                            walk.total = Value::Int(count + 1);
                        }
                    }
                    Method::First | Method::FirstOrNull if yes => return Ok(item.into()),
                    Method::MapError => {
                        let Object::Tuple { ty, items } =
                            self.heap.get(walk.total.handle().expect("a result"))
                        else {
                            unreachable!("MapError applies to a result with values")
                        };
                        let (ty, mut items) = (*ty, items.clone());
                        *items.last_mut().expect("a result has an Error") = answer;
                        return Ok(self.allocate(Object::Tuple { ty, items }).into());
                    }
                    _ => {}
                }
            }
            let Some(&item) = walk.items.get(walk.next) else {
                return match walk.method {
                    Method::First => self.throw_fault(super::faults::first_no_match(), walk.at),
                    Method::FirstOrNull | Method::ForEach => Ok(Value::Null.into()),
                    _ => Ok(walk.total.into()),
                };
            };
            walk.next += 1;
            let arguments = match walk.method {
                Method::Reduce => vec![walk.total, item],
                _ => vec![item],
            };
            self.at = walk.at;
            match self.callee(walk.function) {
                Callee::Unit {
                    unit,
                    this,
                    types,
                    closure,
                } => {
                    return Ok(Reply::Call(Call {
                        unit,
                        this,
                        arguments,
                        types,
                        closure,
                        after: After::Walk(walk),
                    }))
                }
                Callee::Native {
                    owner,
                    receiver,
                    name,
                    result,
                } => {
                    // The walk is held by Rust while the library runs:
                    // its values go on the stack for the collector.
                    let height = self.stack.len();
                    let mut roots = Vec::new();
                    walk.trace(&mut roots);
                    self.stack.extend(roots.into_iter().map(Value::Object));
                    self.stack.extend(arguments.iter().copied());
                    let reply = self.native(owner, receiver, &name, walk.at, result, arguments)?;
                    answer = Some(self.wait(reply)?);
                    self.stack.truncate(height);
                }
            }
        }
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
