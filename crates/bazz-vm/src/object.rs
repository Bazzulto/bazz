//! What lives on the heap: Strings, Lists, tuples, class instances,
//! anonymous objects, Errors, closures and environments.
//!
//! Entry points: `Object`, and `Object::trace`, which tells the garbage
//! collector (`heap.rs`) where the handles inside an object are.
//!
//! Every object that can hold other values knows its type, as a `TypeId`
//! of the checker: a `List<Int>`, a `Point`, a `{ name: String, age: Int }`.
//! This is the *header* spec chapter 8 speaks of: `typeof` reads it, and so
//! does `ToString`, to name the class. The checker already wrote the type
//! of every expression, so storing it costs nothing to work out.

use std::collections::HashMap;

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
    /// slot of the class layout (`Layout` in `interpreter/classes.rs`),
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
    /// A lambda and the environment it was written in: the variables it
    /// captured stay alive as long as the closure does.
    Closure {
        lambda: usize,
        ty: TypeId,
        env: Handle,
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
    Environment(Environment),
}

/// The variables of one block, one call or the script.
///
/// Environments are objects too, because a closure keeps its environment
/// alive after the function that made it has returned: the `n` of
/// `MakeCounter` in tests/golden/07-lambdas.bazz. Each variable is keyed
/// by its symbol, which the checker made unique for every declaration, so
/// two variables named `i` in two blocks never clash.
pub struct Environment {
    /// The block or function around this one, where a name not found here
    /// is looked up next.
    pub parent: Option<Handle>,
    /// `this`, in a method or a constructor (and in the lambdas written
    /// inside one).
    pub this: Option<Value>,
    pub variables: HashMap<SymbolId, Value>,
    /// The type arguments of a generic call, for the code inside it: the
    /// `Int` of `T` in `Box<Int>`, or in `Describe<Int>(42)`.
    pub types: Vec<(SymbolId, TypeId)>,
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
            Object::Closure { env, .. } => found.push(*env),
            Object::Bound { receiver, .. } => value(receiver),
            Object::Native { receiver, .. } => receiver.iter().for_each(value),
            Object::Environment(environment) => {
                environment.this.iter().for_each(&mut value);
                environment.variables.values().for_each(&mut value);
                found.extend(environment.parent);
            }
        }
    }
}
