//! Generics while the program runs: which type each type parameter stands
//! for in the code running now.
//!
//! Entry points: `Interpreter::concrete` (a type with the running type
//! arguments filled in), `Interpreter::class_type_arguments` (what the type
//! parameters of a class are for one object) and `Interpreter::substitute`.
//!
//! The checker types the body of `Box<T>` once, in terms of `T`. Running
//! it, `T` is `Int` for one object and `String` for another. Most code does
//! not care: a `T` is just a value. Two things do: `typeof(T)`, and the
//! types an object, a List or a tuple records in its header, so that
//! `typeof(new Box<T>(x))` inside a `Pair<Int>` says `Box<Int>`.
//!
//! So each call of generic code puts its type arguments in the environment
//! of the call, next to its variables (`Environment::types`):
//!
//! - a method of a generic class takes them from the type of `this`: a
//!   `Box<Int>` gives `T = Int`. A method of a generic *base* class takes
//!   them through the bases: `class IntBox : Box<Int>` gives `T = Int` to
//!   the methods of `Box`;
//! - a generic function takes the type arguments the checker wrote down
//!   for the call (`Program::type_arguments`).
//!
//! Lambdas look them up through their environment, like variables.

use bazz_check::symbols::SymbolId;
use bazz_check::types::{Type, TypeId};

use super::Interpreter;
use crate::object::Object;
use crate::value::Value;

impl<'a> Interpreter<'a> {
    /// `ty` with every type parameter bound in the running code replaced
    /// by its type argument.
    pub(crate) fn concrete(&self, ty: TypeId) -> TypeId {
        let Some(frame) = self.frames.last() else {
            return ty;
        };
        let mut bindings = Vec::new();
        let mut current = Some(frame.env);
        while let Some(handle) = current {
            let Object::Environment(environment) = self.heap.get(handle) else {
                break;
            };
            bindings.extend(environment.types.iter().copied());
            current = environment.parent;
        }
        match bindings.is_empty() {
            true => ty,
            false => self.substitute(ty, &bindings),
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
}
