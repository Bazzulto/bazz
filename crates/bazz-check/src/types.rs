//! How the checker represents a type: the `Type` data and the `TypeTable`
//! that hands out one `TypeId` per distinct type.
//!
//! Entry points: `TypeTable::intern` (turn a `Type` into its `TypeId`),
//! `TypeTable::get` (and back) and `TypeTable::display` (the type as people
//! write it, for messages). docs/04-checker.md, "Types are data", explains
//! the idea.
//!
//! In the syntax tree, a type is text with a span: `List<Shape>` is the name
//! `List` with the argument `Shape`. The checker needs more than text. It
//! needs to know that `Shape` here is *the* class `Shape` of namespace
//! `MyApp.Shapes`, and it needs to compare types quickly, thousands of
//! times: is the value of this `var` a `List<Shape>`?
//!
//! So a type here is plain data, and every distinct type is stored once.
//! `intern` looks the type up; if it is new, it gets the next number. From
//! then on, two types are equal exactly when their `TypeId`s are equal: one
//! integer comparison, however deep the type is. This is called
//! *interning*, and it is the same trick a compiler uses for names.
//!
//! Why not `Box<Type>` trees compared field by field? They work, but every
//! comparison walks both trees, and every copy allocates. With interning a
//! type costs four bytes wherever it is stored, and the table is the only
//! place that owns the data.

use std::collections::HashMap;

use crate::symbols::{Program, SymbolId};

/// The number of a type in its `TypeTable`. Equal ids, equal types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TypeId(u32);

// As `SymbolId::from_index`: for the bytecode files of bazz-vm.
impl TypeId {
    pub fn from_index(index: u32) -> TypeId {
        TypeId(index)
    }

    pub fn index(self) -> u32 {
        self.0
    }
}

/// A type, as the checker sees it (spec chapter 3 lists them).
///
/// The parts of a compound type are `TypeId`s, not nested `Type`s, so the
/// table stores every part once too.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Type {
    /// `Int`, also written `Int64`.
    Int,
    /// `Float`, also written `Float64`.
    Float,
    /// The other sized numbers: `Int32`, `Byte`, `Float32` and the rest
    /// (spec chapter 3, "Sized numbers").
    Sized(Number),
    Bool,
    /// One Unicode scalar value: `'a'`.
    Char,
    String,
    /// `a..b`: the Ints from `a` up to, not including, `b`.
    Range,
    /// The class of every failure: what `throw` throws (spec chapter 9).
    Error,
    /// One of the classes the library derives from `Error` for the
    /// exceptions it throws itself, such as `IndexError` (spec chapter 10).
    BuiltinError(BuiltinError),
    /// The type of `typeof x`: a value that describes a type.
    Type,
    /// The root of every type (spec chapter 3): any value that is not
    /// null fits an `Object`.
    Object,
    /// `List<T>`.
    List(TypeId),
    /// `(String, Int)`: two or more elements.
    Tuple(Vec<TypeId>),
    /// What a `try` expression gives, a *result* (spec chapter 9): the
    /// type inside is a tuple of the values with an `Error?` last, such
    /// as `(Int, Error?)`, or a lone `Error?` for code that gives nothing.
    /// Its own type, and not that tuple, because only a result has
    /// `.OrElse(...)` and the others, and only its Error may not be
    /// dropped (E0012, E0037): a tuple you write is ordinary data. Like an
    /// anonymous type, it cannot be written, only inferred.
    Result(TypeId),
    /// `(Int, Int) => Int`, or `(String) throws => Int` for a function
    /// that can throw (spec chapter 10).
    Function {
        parameters: Vec<TypeId>,
        result: TypeId,
        throws: bool,
    },
    /// `T?`: a `T`, or `null`.
    Nullable(TypeId),
    /// A class, with its type arguments: `Circle`, `Box<Int>`.
    Class {
        symbol: SymbolId,
        arguments: Vec<TypeId>,
    },
    /// An interface, with its type arguments: `IComparable<Version>`.
    Interface {
        symbol: SymbolId,
        arguments: Vec<TypeId>,
    },
    /// An enum: `Color`.
    Enum(SymbolId),
    /// A type parameter such as the `T` of `Box<T>`, inside its generic.
    Parameter(SymbolId),
    /// The type of `new { name = "Ana", age = 30 }`: its fields, in order
    /// (spec chapter 8). Two objects with the same fields share one type.
    Anonymous(Vec<(String, TypeId)>),
    /// What a function that returns nothing gives back, such as
    /// `Console.WriteLine`.
    /// No value has this type, so using one is a mistake (E0043).
    Nothing,
    /// The type of the literal `null` on its own. It fits every `T?` and
    /// nothing else; you cannot write it in a program.
    Null,
    /// A type that could not be worked out, because of a mistake that was
    /// already reported. Later checks accept anything of this type, so one
    /// mistake does not cause a cascade of others.
    Unknown,
}

/// A sized number other than `Int` and `Float`, which are the everyday
/// names of `Int64` and `Float64` (spec chapter 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Number {
    /// `Byte`, also written `UInt8`.
    Byte,
    Int8,
    Int16,
    Int32,
    UInt16,
    UInt32,
    UInt64,
    Float32,
}

impl Number {
    /// Every sized number, with the name each one is written with. `Int64`,
    /// `UInt8` and `Float64` are other names of `Int`, `Byte` and `Float`,
    /// so they are not here.
    pub const ALL: [(Number, &'static str); 8] = [
        (Number::Byte, "Byte"),
        (Number::Int8, "Int8"),
        (Number::Int16, "Int16"),
        (Number::Int32, "Int32"),
        (Number::UInt16, "UInt16"),
        (Number::UInt32, "UInt32"),
        (Number::UInt64, "UInt64"),
        (Number::Float32, "Float32"),
    ];

    pub fn name(self) -> &'static str {
        Number::ALL
            .iter()
            .find(|(number, _)| *number == self)
            .map(|(_, name)| *name)
            .expect("every number is in Number::ALL")
    }

    /// The smallest and the largest value of an integer type; `None` for
    /// `Float32`.
    pub fn range(self) -> Option<(i128, i128)> {
        Some(match self {
            Number::Byte => (0, u8::MAX.into()),
            Number::Int8 => (i8::MIN.into(), i8::MAX.into()),
            Number::Int16 => (i16::MIN.into(), i16::MAX.into()),
            Number::Int32 => (i32::MIN.into(), i32::MAX.into()),
            Number::UInt16 => (0, u16::MAX.into()),
            Number::UInt32 => (0, u32::MAX.into()),
            Number::UInt64 => (0, u64::MAX.into()),
            Number::Float32 => return None,
        })
    }
}

/// The classes the library derives from `Error`: what its own exceptions
/// are (spec chapter 10, "The built-in exceptions"). Each one derives
/// from `Error` directly, so `catch (e: Error)` catches them all.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BuiltinError {
    Argument,
    Assertion,
    Conversion,
    DivideByZero,
    Format,
    Index,
    NotFound,
    Overflow,
    Switch,
    UnsetField,
}

impl BuiltinError {
    /// Every built-in exception class, with its name.
    pub const ALL: [(BuiltinError, &'static str); 10] = [
        (BuiltinError::Argument, "ArgumentError"),
        (BuiltinError::Assertion, "AssertionError"),
        (BuiltinError::Conversion, "ConversionError"),
        (BuiltinError::DivideByZero, "DivideByZeroError"),
        (BuiltinError::Format, "FormatError"),
        (BuiltinError::Index, "IndexError"),
        (BuiltinError::NotFound, "NotFoundError"),
        (BuiltinError::Overflow, "OverflowError"),
        (BuiltinError::Switch, "SwitchError"),
        (BuiltinError::UnsetField, "UnsetFieldError"),
    ];

    pub fn name(self) -> &'static str {
        BuiltinError::ALL
            .iter()
            .find(|(class, _)| *class == self)
            .map(|(_, name)| *name)
            .expect("every built-in error is in BuiltinError::ALL")
    }

    pub fn from_name(name: &str) -> Option<BuiltinError> {
        BuiltinError::ALL
            .iter()
            .find(|(_, spelled)| *spelled == name)
            .map(|(class, _)| *class)
    }
}

/// What a function, a method or a constructor takes and gives: the types
/// of its parameters, its result, and its own type parameters, such as the
/// `T` of `function Swap<T>(...)`, which each call fills in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    pub type_parameters: Vec<SymbolId>,
    pub parameters: Vec<TypeId>,
    /// `Type::Nothing` for a function that returns nothing.
    pub result: TypeId,
    /// The last parameter is `params`: a List that collects the arguments
    /// left over (spec chapter 4).
    pub params: bool,
    /// Marked `throws`: a call of it can throw an exception to its caller
    /// (spec chapter 10).
    pub throws: bool,
    /// Marked `static`: it belongs to its class, or, in an interface, it
    /// is a promise about the class itself (spec chapter 6).
    pub is_static: bool,
}

/// Every type of a program, each stored once. It is `Clone` so the
/// virtual machine can keep its own copy and intern the types a generic
/// call makes while the program runs, such as `List<Int>` from `List<T>`.
#[derive(Clone, Debug, Default)]
pub struct TypeTable {
    types: Vec<Type>,
    ids: HashMap<Type, TypeId>,
}

impl TypeTable {
    /// The id of `ty`, adding it to the table the first time it is seen.
    pub fn intern(&mut self, ty: Type) -> TypeId {
        if let Some(&id) = self.ids.get(&ty) {
            return id;
        }
        let id = TypeId(self.types.len() as u32);
        self.types.push(ty.clone());
        self.ids.insert(ty, id);
        id
    }

    /// Every type, in the order of their ids: the type with id `n` is at
    /// position `n`. Interning them again in this order, into an empty
    /// table, gives each one the same id (bazz-vm's bytecode files).
    pub fn all(&self) -> &[Type] {
        &self.types
    }

    pub fn get(&self, id: TypeId) -> &Type {
        &self.types[id.0 as usize]
    }

    /// `T?`, without ever making a `T??`: a type that already holds null
    /// (`String?`, the type of `null`, `Unknown`) stays as it is.
    pub fn nullable(&mut self, inner: TypeId) -> TypeId {
        match self.get(inner) {
            Type::Nullable(_) | Type::Null | Type::Unknown | Type::Nothing => inner,
            _ => self.intern(Type::Nullable(inner)),
        }
    }

    /// The plain `T` of a `T?`; any other type is returned as it is.
    pub fn non_null(&self, id: TypeId) -> TypeId {
        match self.get(id) {
            Type::Nullable(inner) => *inner,
            _ => id,
        }
    }

    /// The result of a `try` expression whose code gives `values`: the
    /// values with an `Error?` after them, or a lone `Error?` when there
    /// are none (spec chapter 9).
    pub fn result(&mut self, values: Vec<TypeId>) -> TypeId {
        let error = self.intern(Type::Error);
        let error = self.nullable(error);
        let inside = match values.is_empty() {
            true => error,
            false => {
                let mut elements = values;
                elements.push(error);
                self.intern(Type::Tuple(elements))
            }
        };
        self.intern(Type::Result(inside))
    }

    /// Is this a result, what a `try` expression gives?
    pub fn is_result(&self, id: TypeId) -> bool {
        matches!(self.get(id), Type::Result(_))
    }

    /// The parts of a result, in order: its values, then its `Error?`.
    /// `None` for any other type.
    pub fn result_parts(&self, id: TypeId) -> Option<Vec<TypeId>> {
        let Type::Result(inside) = self.get(id) else {
            return None;
        };
        Some(match self.get(*inside) {
            Type::Tuple(elements) => elements.clone(),
            _ => vec![*inside],
        })
    }

    /// The type as you would write it in Bazz: `List<Int>`, `String?`,
    /// `(Int, Error)`, `{ name: String, age: Int }`.
    pub fn display(&self, id: TypeId, program: &Program) -> String {
        let list = |ids: &[TypeId]| {
            ids.iter()
                .map(|&id| self.display(id, program))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let generic = |symbol: SymbolId, arguments: &[TypeId]| {
            let name = &program.symbol(symbol).name;
            if arguments.is_empty() {
                name.clone()
            } else {
                format!("{name}<{}>", list(arguments))
            }
        };
        match self.get(id) {
            Type::Int => "Int".into(),
            Type::Float => "Float".into(),
            Type::Sized(number) => number.name().into(),
            Type::Bool => "Bool".into(),
            Type::Char => "Char".into(),
            Type::String => "String".into(),
            Type::Range => "Range".into(),
            Type::Error => "Error".into(),
            Type::BuiltinError(class) => class.name().into(),
            Type::Type => "Type".into(),
            Type::Object => "Object".into(),
            Type::List(element) => format!("List<{}>", self.display(*element, program)),
            Type::Tuple(elements) => format!("({})", list(elements)),
            // A result is shown the way the spec names it: `(Int, Error)`,
            // its Error being null on success, or `Error?` alone.
            Type::Result(inside) => match self.get(*inside) {
                Type::Tuple(elements) => {
                    let (_, values) = elements.split_last().expect("a tuple has elements");
                    let mut shown: Vec<String> =
                        values.iter().map(|&id| self.display(id, program)).collect();
                    shown.push("Error".into());
                    format!("({})", shown.join(", "))
                }
                _ => self.display(*inside, program),
            },
            Type::Function {
                parameters,
                result,
                throws,
            } => {
                format!(
                    "({}){} => {}",
                    list(parameters),
                    if *throws { " throws" } else { "" },
                    self.display(*result, program)
                )
            }
            // `(Int) => Int?` would read as a function that returns an
            // `Int?`, so a nullable function type keeps its parentheses.
            Type::Nullable(inner) => match self.get(*inner) {
                Type::Function { .. } => format!("({})?", self.display(*inner, program)),
                _ => format!("{}?", self.display(*inner, program)),
            },
            Type::Class { symbol, arguments } | Type::Interface { symbol, arguments } => {
                generic(*symbol, arguments)
            }
            Type::Parameter(symbol) | Type::Enum(symbol) => program.symbol(*symbol).name.clone(),
            Type::Anonymous(fields) => {
                let fields: Vec<String> = fields
                    .iter()
                    .map(|(name, ty)| format!("{name}: {}", self.display(*ty, program)))
                    .collect();
                format!("{{ {} }}", fields.join(", "))
            }
            Type::Nothing => "nothing".into(),
            Type::Null => "null".into(),
            Type::Unknown => "unknown".into(),
        }
    }
}

#[cfg(test)]
mod tests;
