//! What a variable holds while the program runs: a `Value`.
//!
//! Entry point: `Value`. docs/05-interpreter.md, "Values", explains the
//! split between values and objects.
//!
//! A value is small and `Copy`: a number, a Bool, `null`, or a `Handle` to
//! an object on the heap (`heap.rs`). Numbers, Bools, Chars, Ranges, enum
//! values and `Type` values are stored right in the value, because they
//! never change and are never shared: copying `3` is the same as sharing
//! it. Strings, Lists, tuples, objects and closures live on the heap, and
//! the value holds their handle.
//!
//! Why keep the value `Copy`? The interpreter copies values all the time,
//! into variables, arguments and lists. A `Copy` value is a few bytes moved
//! around, with no reference counts to update, and the garbage collector
//! is the only owner of memory. The bytecode VM will push these same
//! values on its stack.

use bazz_check::symbols::SymbolId;
use bazz_check::types::{Number, TypeId};

use crate::heap::Handle;

#[derive(Clone, Copy, Debug)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    /// A sized integer (`Byte`, `Int32`, `UInt64`, ...): its type and its
    /// value, which always fits that type. An `i128` holds every one of
    /// them, the UInt64 maximum included.
    Sized(Number, i128),
    Float32(f32),
    Char(char),
    /// `a..b`: the Ints from `a` up to, not including, `b`.
    Range(i64, i64),
    /// What `typeof` gives: the type, as the checker interned it.
    Type(TypeId),
    /// A value of an enum: the symbol of `Red` in `Color.Red`. Its number
    /// and its enum are looked up in the program.
    Enum(SymbolId),
    /// A function, or a static method, used as a value: `Twice(Double, 1)`.
    Function(SymbolId),
    /// Anything on the heap.
    Object(Handle),
    /// What a field holds while its object is being built, before its
    /// initial value or its constructor sets it. Reading it throws an
    /// `UnsetFieldError` (spec chapter 6, "The order of construction"); no
    /// Bazz value is ever `Unset`.
    Unset,
}

impl Value {
    /// The handle, when the value is an object: what the garbage collector
    /// follows.
    pub fn handle(self) -> Option<Handle> {
        match self {
            Value::Object(handle) => Some(handle),
            _ => None,
        }
    }
}
