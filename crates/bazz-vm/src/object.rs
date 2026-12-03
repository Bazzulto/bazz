//! What lives on the heap: Strings, Lists, tuples, class instances,
//! anonymous objects, Errors, closures and the cells of captured variables.
//!
//! Entry points: `Object`, and `Object::trace`, which tells the garbage
//! collector (`heap.rs`) where the handles inside an object are.
//!
//! Every object that can hold other values knows its type, as a `TypeId`
//! of the checker: a `List<Int>`, a `Point`, a `{ name: String, age: Int }`.
//! This is the *header* spec chapter 8 speaks of: `typeof` reads it, and so
//! does `ToString`, to name the class. The checker already wrote the type
//! of every expression, so storing it costs nothing to work out.

use bazz_check::symbols::SymbolId;
use bazz_check::types::{BuiltinError, TypeId};

use crate::heap::Handle;
use crate::value::Value;

pub enum Object {
    /// Strings are immutable (spec chapter 3), so one object is shared by
    /// every value that holds its handle.
    String(String),
    List {
        ty: TypeId,
        items: Vec<Value>,
    },
    /// A tuple, `(3, null)`, results included. Immutable, like a String.
    Tuple {
        ty: TypeId,
        items: Vec<Value>,
    },
    /// An object of a class, or a struct. `fields` holds one value per
    /// slot of the class layout (`layout` in `vm/classes.rs`),
    /// the fields of its base classes first.
    Instance {
        class: SymbolId,
        ty: TypeId,
        fields: Vec<Value>,
    },
    /// `new { name = "Ana", age = 30 }`: the field names are in its type.
    Anonymous {
        ty: TypeId,
        fields: Vec<Value>,
    },
    /// An Error: `new Error("...")`, or one of the built-in exceptions,
    /// such as an `IndexError` (`class`). `inner` is the Error it wraps,
    /// or `null`: `.OrThrow(...)` wraps the Error of the result.
    Error {
        class: Option<BuiltinError>,
        message: String,
        inner: Value,
    },
    /// A lambda and what it needs from the code that made it: the cells of
    /// the variables it captured, which stay alive as long as the closure
    /// does, `this`, and the type arguments of the generic code around it.
    /// `unit` is its compiled code (`vm/bytecode.rs`).
    Closure {
        unit: usize,
        ty: TypeId,
        captures: Vec<Value>,
        this: Option<Value>,
        types: Vec<(SymbolId, TypeId)>,
    },
    /// A method taken as a value, `shape.Area` without the call: the method
    /// and the object it runs on.
    Bound {
        receiver: Value,
        method: SymbolId,
    },
    /// A function of the library taken as a value: `xs.Add`, with the List
    /// it runs on, or `Console.WriteLine`, with its type (`owner`).
    /// `result` is the type a call gives.
    Native {
        owner: Option<SymbolId>,
        receiver: Option<Value>,
        name: String,
        result: TypeId,
    },
    /// A variable that a lambda captures. It lives here, on the heap,
    /// instead of in a slot of its call, so the lambda and the code that
    /// made it read and write the same variable, even after that code has
    /// returned: the `n` of `MakeCounter` in tests/golden/07-lambdas.bazz.
    Cell(Value),
    /// What a class of the library keeps in Rust (`state.rs`).
    State(crate::state::State),
}

impl Object {
    /// Adds the handle of every object this one holds to `found`.
    pub fn trace(&self, found: &mut Vec<Handle>) {
        let mut value = |value: &Value| {
            if let Some(handle) = value.handle() {
                found.push(handle);
            }
        };
        match self {
            Object::String(_) => {}
            Object::Error { inner, .. } => value(inner),
            Object::List { items, .. } | Object::Tuple { items, .. } => {
                items.iter().for_each(value)
            }
            Object::Instance { fields, .. } | Object::Anonymous { fields, .. } => {
                fields.iter().for_each(value)
            }
            Object::Closure { captures, this, .. } => {
                captures.iter().chain(this.iter()).for_each(value)
            }
            Object::Cell(inner) => value(inner),
            Object::State(state) => state.trace(found),
            Object::Bound { receiver, .. } => value(receiver),
            Object::Native { receiver, .. } => receiver.iter().for_each(value),
        }
    }
}
