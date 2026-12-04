//! The library while the program runs: the namespace `Bazzulto` (spec
//! chapter 13), written in Rust.
//!
//! Entry points: `Machine::native` (a call of a library function or
//! method) and `Machine::library_property` (`text.Length`,
//! `err.Message`, `typeof(p).Name`).
//!
//! The library is declared in Bazz, in `library/Bazzulto/*.bazz`, and the
//! checker reads its signatures from there (bazz-check, `library.rs`);
//! this file knows what each member does. A library member has no symbol
//! of its own, so a call arrives here with its name and the value before
//! the dot, and the value says which type's member it is: `Contains` on a
//! String and `Contains` on a List are two functions. `natives.rs` binds
//! each declared member, by its key `"String.Contains"`, to the Rust that
//! does it, and its tests check that every declared member has one.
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
use super::numbers::convert;
use super::{After, Call, Machine, Reply, Run};
use crate::heap::Handle;
use crate::object::Object;
use crate::value::Value;

use natives::NativeCall;

mod natives;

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
    ///
    /// The members of the language come first, because no declaration file
    /// holds them: `FromInt` and `ToInt` of every enum, and the methods of a
    /// result. Every other member is found by its key, `"String.Upper"`, in
    /// the table of `natives.rs`.
    pub(crate) fn native(
        &mut self,
        owner: Option<SymbolId>,
        receiver: Option<Value>,
        name: &str,
        at: Span,
        ty: TypeId,
        arguments: Vec<Value>,
    ) -> Run<Reply> {
        if let Some(owner) = owner {
            if let SymbolKind::Enum(_) = self.program.symbol(owner).kind {
                return self.enum_from_int_native(owner, at, &arguments);
            }
        }
        if let Some(receiver) = receiver {
            if let Some(reply) = self.result_method(receiver, name, at, ty, &arguments)? {
                return Ok(reply);
            }
            if let (Value::Enum(value), "ToInt") = (receiver, name) {
                return Ok(Value::Int(self.enum_number(value)?).into());
            }
        }
        let native = match (owner, receiver) {
            (Some(owner), _) => {
                let ty = bazz_check::library::canonical(&self.program.symbol(owner).name);
                natives::find(ty, name)
            }
            (None, Some(receiver)) => natives::find(self.declared_type_of(receiver), name),
            (None, None) => unreachable!("a library call has a type or a value before the dot"),
        };
        let call = NativeCall {
            owner,
            receiver: receiver.unwrap_or(Value::Null),
            name,
            at,
            ty,
            arguments,
        };
        native(self, call)
    }

    /// A member of a class declared in the library's files, which has no
    /// body: a method, a property (read with no arguments, written with
    /// one), an indexer (read with its index, written with the index and
    /// the value). The Rust function is found by its key, the class and the
    /// member's name, like any other member of the library.
    pub(crate) fn native_member(
        &mut self,
        member: SymbolId,
        this: Option<Value>,
        arguments: Vec<Value>,
    ) -> Run<Reply> {
        let symbol = self.program.symbol(member);
        let (owner, name) = (symbol.parent, symbol.name.clone());
        let (at, ty) = (self.at, self.common.object);
        self.native(owner, this, &name, at, ty, arguments)
    }

    /// `Color.FromInt(n)`, the one static member of every enum.
    fn enum_from_int_native(
        &mut self,
        owner: SymbolId,
        at: Span,
        arguments: &[Value],
    ) -> Run<Reply> {
        let Value::Int(number) = arguments[0] else {
            unreachable!("FromInt takes an Int")
        };
        match self.enum_from_int(owner, number)? {
            Some(value) => Ok(value.into()),
            None => {
                let enumeration = &self.program.symbol(owner).name;
                self.throw_fault(super::faults::no_enum_value(enumeration, number), at)
            }
        }
    }

    /// The library type a value is declared as, the name its declaration
    /// file has: `"String"`, `"Byte"`, `"Error"` for an Error or any object
    /// of a class derived from it, and `"Object"` for everything else, whose
    /// members are those of `Object`.
    fn declared_type_of(&self, value: Value) -> &'static str {
        match value {
            Value::Bool(_) => "Bool",
            Value::Int(_) => "Int",
            Value::Float(_) => "Float",
            Value::Float32(_) => "Float32",
            Value::Sized(number, _) => number.name(),
            Value::Char(_) => "Char",
            Value::Range(..) => "Range",
            Value::Type(_) => "Type",
            Value::Object(_) if self.error_part(value).is_some() => "Error",
            Value::Object(handle) => match self.heap.get(handle) {
                Object::String(_) => "String",
                Object::List { .. } => "List",
                _ => "Object",
            },
            _ => "Object",
        }
    }

    /// `new Error(message)`, or one of its built-in classes, such as
    /// `new IndexError(message)`: the library types with a constructor.
    pub(crate) fn library_constructor(
        &mut self,
        ty: TypeId,
        at: Span,
        arguments: Vec<Value>,
    ) -> Reply {
        let name = match self.type_of(ty) {
            Type::BuiltinError(class) => class.name(),
            _ => "Error",
        };
        let call = NativeCall {
            owner: None,
            receiver: Value::Null,
            name: "new",
            at,
            ty,
            arguments,
        };
        match natives::find(name, "new")(self, call) {
            Ok(reply) => reply,
            Err(_) => unreachable!("making an Error throws nothing"),
        }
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

    /// A property of a library type: `Length`, `Message`, `Name`...,
    /// found by its key like a method.
    pub(crate) fn library_property(&mut self, receiver: Value, name: &str) -> Run<Value> {
        let native = natives::find(self.declared_type_of(receiver), name);
        let call = NativeCall {
            owner: None,
            receiver,
            name,
            at: self.at,
            ty: self.common.object,
            arguments: Vec::new(),
        };
        match native(self, call)? {
            Reply::Value(value) => Ok(value),
            Reply::Call(_) => unreachable!("a property gives its value at once"),
        }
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
