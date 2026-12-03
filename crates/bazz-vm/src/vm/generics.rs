//! Generics while the program runs: which type each type parameter stands
//! for in the code running now.
//!
//! Entry points: `Machine::concrete` (a type with the running type
//! arguments filled in), `Machine::class_type_arguments` (what the type
//! parameters of a class are for one object) and `Machine::substitute`.
//!
//! The checker types the body of `Box<T>` once, in terms of `T`. Running
//! it, `T` is `Int` for one object and `String` for another. Most code does
//! not care: a `T` is just a value. Two things do: `typeof(T)`, and the
//! types an object, a List or a tuple records in its header, so that
//! `typeof(new Box<T>(x))` inside a `Pair<Int>` says `Box<Int>`.
//!
//! So each call of generic code keeps its type arguments in its frame
//! (`Frame::types`):
//!
//! - a method of a generic class takes them from the type of `this`: a
//!   `Box<Int>` gives `T = Int`. A method of a generic *base* class takes
//!   them through the bases: `class IntBox : Box<Int>` gives `T = Int` to
//!   the methods of `Box`;
//! - a generic function takes the type arguments the checker wrote down
//!   for the call (`Program::type_arguments`).
//!
//! A lambda keeps the type arguments of the code that made it in its
//! closure, and its calls start with them.
//!
//! The same header answers a type pattern, `shape is Circle c` or
//! `List<Int> xs => ...` (spec chapter 5, "Type patterns"):
//! `Machine::is_instance`. Every object knows its whole type, type
//! arguments included, so `List<Int>` and `List<String>` are told apart
//! while the program runs, as in C#.

use bazz_check::symbols::SymbolId;
use bazz_check::types::{BuiltinError, Type, TypeId};

use super::Machine;
use crate::object::Object;
use crate::value::Value;

impl<'a> Machine<'a> {
    /// `ty` with every type parameter bound in the running code replaced
    /// by its type argument.
    pub(crate) fn concrete(&self, ty: TypeId) -> TypeId {
        match self.frames.last() {
            Some(frame) if !frame.types.is_empty() => self.substitute(ty, &frame.types),
            _ => ty,
        }
    }

    /// The type a type parameter stands for here, if the running code
    /// binds it.
    pub(crate) fn bound_type(&self, parameter: SymbolId) -> Option<TypeId> {
        let named = *self.index.named_types.get(&parameter)?;
        let found = self.concrete(named);
        (found != named).then_some(found)
    }

    /// `ty` with the type parameters of `map` replaced.
    pub(crate) fn substitute(&self, ty: TypeId, map: &[(SymbolId, TypeId)]) -> TypeId {
        let each = |types: &[TypeId]| -> Vec<TypeId> {
            types.iter().map(|&ty| self.substitute(ty, map)).collect()
        };
        let replaced = match self.type_of(ty) {
            Type::Parameter(parameter) => {
                return map
                    .iter()
                    .find(|(bound, _)| *bound == parameter)
                    .map_or(ty, |&(_, argument)| argument)
            }
            Type::List(element) => Type::List(self.substitute(element, map)),
            Type::Tuple(elements) => Type::Tuple(each(&elements)),
            Type::Result(inside) => Type::Result(self.substitute(inside, map)),
            Type::Function {
                parameters,
                result,
                throws,
            } => Type::Function {
                parameters: each(&parameters),
                result: self.substitute(result, map),
                throws,
            },
            Type::Nullable(inner) => {
                let inner = self.substitute(inner, map);
                return self.types.borrow_mut().nullable(inner);
            }
            Type::Class { symbol, arguments } => Type::Class {
                symbol,
                arguments: each(&arguments),
            },
            Type::Interface { symbol, arguments } => Type::Interface {
                symbol,
                arguments: each(&arguments),
            },
            Type::Anonymous(fields) => Type::Anonymous(
                fields
                    .into_iter()
                    .map(|(name, ty)| (name, self.substitute(ty, map)))
                    .collect(),
            ),
            _ => return ty,
        };
        self.types.borrow_mut().intern(replaced)
    }

    /// The type arguments of `class`'s type parameters for the object
    /// `this`: from its own type when it is a `class`, or through its
    /// bases when `class` is one of them.
    pub(crate) fn class_type_arguments(
        &self,
        this: Value,
        class: SymbolId,
    ) -> Vec<(SymbolId, TypeId)> {
        let parameters = match self.program.class_info(class) {
            Some(info) if !info.type_parameters.is_empty() => &info.type_parameters,
            _ => return Vec::new(),
        };
        let Some(Object::Instance { ty, .. }) = this.handle().map(|handle| self.heap.get(handle))
        else {
            return Vec::new();
        };
        let mut current = *ty;
        loop {
            let Type::Class { symbol, arguments } = self.type_of(current) else {
                return Vec::new();
            };
            if symbol == class {
                return parameters.iter().copied().zip(arguments).collect();
            }
            // The base as the class wrote it, `Box<Int>` or `Box<U>`, with
            // this class's own type arguments filled in.
            let Some(data) = self.index.classes.get(&symbol) else {
                return Vec::new();
            };
            let Some(base) = data.ast.bases.first() else {
                return Vec::new();
            };
            let written = self.program.written_types[&(data.file, base.span)];
            let own = self
                .program
                .class_info(symbol)
                .map(|info| info.type_parameters.clone())
                .unwrap_or_default();
            let map: Vec<_> = own.into_iter().zip(arguments).collect();
            current = self.substitute(written, &map);
        }
    }

    /// Does a type pattern for `ty` match `value`? `null` never does.
    /// Otherwise the type the value has while the program runs must be
    /// `ty`, with the running type arguments filled in, or derive from it.
    pub(crate) fn is_instance(&self, value: Value, ty: TypeId) -> bool {
        if matches!(value, Value::Null) {
            return false;
        }
        self.derives(self.dynamic_type(value), self.concrete(ty))
    }

    /// Is `actual` the type `wanted`, or derived from it? The rules of the
    /// checker's `fits` (`bazz-check`, `relations.rs`), without the Int to
    /// Float conversion: an Int is never a Float. Generic types match
    /// only with the same type arguments.
    fn derives(&self, actual: TypeId, wanted: TypeId) -> bool {
        if actual == wanted {
            return true;
        }
        let library = |class: BuiltinError| self.program.library[class.name()];
        match self.type_of(wanted) {
            Type::Object => true,
            Type::Nullable(inner) => self.derives(actual, inner),
            Type::Error => match self.type_of(actual) {
                Type::BuiltinError(_) => true,
                Type::Class { symbol, .. } => self.program.is_error_class(symbol),
                _ => false,
            },
            Type::BuiltinError(class) => match self.type_of(actual) {
                Type::BuiltinError(own) => self.program.derives_from(library(own), library(class)),
                Type::Class { symbol, .. } => self.program.derives_from(symbol, library(class)),
                _ => false,
            },
            Type::Class { .. } | Type::Interface { .. } => self
                .supertypes(actual)
                .into_iter()
                .any(|base| self.derives(base, wanted)),
            _ => false,
        }
    }

    /// The bases of a type, with its type arguments filled in: for a
    /// `Box<Int>` declared `class Box<T> : IHolder<T>`, `IHolder<Int>`.
    /// The library's own: a List, a String and a Range are `IEnumerable`
    /// of their elements, and a number, a Bool and a Char are `IParsable`
    /// of themselves.
    fn supertypes(&self, ty: TypeId) -> Vec<TypeId> {
        let interface = |name: &str, argument: TypeId| {
            self.types.borrow_mut().intern(Type::Interface {
                symbol: self.program.library[name],
                arguments: vec![argument],
            })
        };
        match self.type_of(ty) {
            Type::List(element) => vec![interface("IEnumerable", element)],
            Type::String => vec![interface("IEnumerable", self.common.char)],
            Type::Range => vec![interface("IEnumerable", self.common.int)],
            Type::Int | Type::Float | Type::Sized(_) | Type::Bool | Type::Char => {
                vec![interface("IParsable", ty)]
            }
            Type::Class { symbol, arguments } | Type::Interface { symbol, arguments } => {
                let parameters = self
                    .program
                    .class_info(symbol)
                    .map(|info| info.type_parameters.clone())
                    .unwrap_or_default();
                let map: Vec<_> = parameters.into_iter().zip(arguments).collect();
                self.program
                    .supertypes
                    .get(&symbol)
                    .into_iter()
                    .flatten()
                    .map(|&base| self.substitute(base, &map))
                    .collect()
            }
            _ => Vec::new(),
        }
    }
}
