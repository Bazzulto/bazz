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
//! `Bazzulto.Shapes`, and it needs to compare types quickly, thousands of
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

/// A type, as the checker sees it (spec chapter 3 lists them).
///
/// The parts of a compound type are `TypeId`s, not nested `Type`s, so the
/// table stores every part once too.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Type {
    Int,
    Float,
    Bool,
    String,
    Error,
    /// The type of `typeof x`: a value that describes a type.
    Type,
    /// `List<T>`.
    List(TypeId),
    /// `(String, Int)`: two or more elements.
    Tuple(Vec<TypeId>),
    /// `(Int, Int) => Int`.
    Function {
        parameters: Vec<TypeId>,
        result: TypeId,
    },
    /// `T?`: a `T`, or `null`.
    Nullable(TypeId),
    /// A class, with its type arguments: `Circle`, `Box<Int>`.
    Class {
        symbol: SymbolId,
        arguments: Vec<TypeId>,
    },
    /// An interface, with its type arguments: `Comparable<Version>`.
    Interface {
        symbol: SymbolId,
        arguments: Vec<TypeId>,
    },
    /// A type parameter such as the `T` of `Box<T>`, inside its generic.
    Parameter(SymbolId),
    /// The type of `new { name = "Ana", age = 30 }`: its fields, in order
    /// (spec chapter 8). Two objects with the same fields share one type.
    Anonymous(Vec<(String, TypeId)>),
    /// A type that could not be worked out, because of a mistake that was
    /// already reported. Later checks accept anything of this type, so one
    /// mistake does not cause a cascade of others.
    Unknown,
}

/// Every type of a program, each stored once.
#[derive(Debug, Default)]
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

    pub fn get(&self, id: TypeId) -> &Type {
        &self.types[id.0 as usize]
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
            Type::Bool => "Bool".into(),
            Type::String => "String".into(),
            Type::Error => "Error".into(),
            Type::Type => "Type".into(),
            Type::List(element) => format!("List<{}>", self.display(*element, program)),
            Type::Tuple(elements) => format!("({})", list(elements)),
            Type::Function { parameters, result } => {
                format!(
                    "({}) => {}",
                    list(parameters),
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
            Type::Parameter(symbol) => program.symbol(*symbol).name.clone(),
            Type::Anonymous(fields) => {
                let fields: Vec<String> = fields
                    .iter()
                    .map(|(name, ty)| format!("{name}: {}", self.display(*ty, program)))
                    .collect();
                format!("{{ {} }}", fields.join(", "))
            }
            Type::Unknown => "unknown".into(),
        }
    }
}

#[cfg(test)]
mod tests;
