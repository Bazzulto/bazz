//! How types relate: when a value of one type fits where another is
//! expected, how a generic type is filled in, and how a call works out the
//! type arguments it was not given.
//!
//! Entry points: `Checker::fits`, `Checker::substitute`,
//! `Checker::instance_of` and `Checker::bind`.
//!
//! # When does a value fit?
//!
//! Spec chapter 3 gives the rules, and they are few on purpose:
//!
//! - a type fits itself;
//! - an `Int` fits where a `Float` is expected: the only implicit
//!   conversion;
//! - `null` fits a `T?`, and so does a `T`;
//! - an object fits its base classes and the interfaces it implements;
//! - a tuple fits a tuple whose elements it fits one by one;
//! - a `List<T>` fits `IEnumerable<T>`, and so do a String (of Chars) and
//!   a Range (of Ints): the library implements it for them. The same way,
//!   an Int fits `IParsable<Int>`, and so does every number, Bool and Char
//!   of its own type.
//!
//! Generic types fit only when their arguments are the same: a
//! `List<Circle>` is not a `List<Shape>`. If it were, code holding it as a
//! `List<Shape>` could add a `Rect` to a list of circles. This is called
//! *invariance*.

use std::collections::HashMap;

use crate::symbols::SymbolId;
use crate::types::{Type, TypeId};

use super::Checker;

/// The type arguments chosen so far for the type parameters of a generic
/// call, such as `T = Int` in `Swap((1, 2))`.
pub(crate) type Bindings = HashMap<SymbolId, TypeId>;

impl Checker<'_> {
    /// Does a value of type `value` fit where `expected` is expected?
    pub(crate) fn fits(&mut self, value: TypeId, expected: TypeId) -> bool {
        self.fits_with(value, expected, true)
    }

    /// `numbers` allows the Int to Float conversion. Inside a tuple it is
    /// off: converting a number in place inside a tuple is not a
    /// conversion the spec makes.
    pub(crate) fn fits_with(&mut self, value: TypeId, expected: TypeId, numbers: bool) -> bool {
        if value == expected {
            return true;
        }
        match (self.get(value), self.get(expected)) {
            (Type::Unknown, _) | (_, Type::Unknown) => true,
            (Type::Int, Type::Float) => numbers,
            (Type::Null, Type::Nullable(_)) => true,
            // Every value that is not null is an Object (spec chapter 3).
            (Type::Nothing | Type::Null | Type::Nullable(_), Type::Object) => false,
            (_, Type::Object) => true,
            (Type::Nullable(inner), Type::Nullable(outer)) => self.fits_with(inner, outer, numbers),
            (_, Type::Nullable(outer)) => self.fits_with(value, outer, numbers),
            // Every built-in exception derives from Error, and so does a
            // class of your own that names one as its base (spec chapter 9).
            (Type::BuiltinError(_), Type::Error) => true,
            (Type::Class { symbol, .. }, Type::Error) => {
                self.context.program.is_error_class(symbol)
            }
            (Type::Class { symbol, .. }, Type::BuiltinError(class)) => {
                let program = &self.context.program;
                program.derives_from(symbol, program.library[class.name()])
            }
            // A function that does not throw fits where one that may throw
            // is expected, never the other way (spec chapter 10).
            (
                Type::Function {
                    parameters,
                    result,
                    throws,
                },
                Type::Function {
                    parameters: expected_parameters,
                    result: expected_result,
                    throws: may_throw,
                },
            ) if !throws || may_throw => {
                let plain = |checker: &mut Self, parameters, result| {
                    checker.intern(Type::Function {
                        parameters,
                        result,
                        throws: false,
                    })
                };
                let value = plain(self, parameters, result);
                let expected = plain(self, expected_parameters, expected_result);
                self.same(value, expected)
            }
            (Type::Tuple(values), Type::Tuple(expected)) if values.len() == expected.len() => {
                values
                    .iter()
                    .zip(&expected)
                    .all(|(&value, &expected)| self.fits_with(value, expected, false))
            }
            (
                Type::Class { .. }
                | Type::Interface { .. }
                | Type::Parameter(_)
                | Type::List(_)
                | Type::String
                | Type::Range
                | Type::Int
                | Type::Float
                | Type::Sized(_)
                | Type::Bool
                | Type::Char,
                Type::Class { symbol, .. } | Type::Interface { symbol, .. },
            ) => self
                .instance_of(value, symbol)
                .is_some_and(|instance| self.same(instance, expected)),
            _ => self.same(value, expected),
        }
    }

    /// Are two types the same, where an `Unknown` part matches anything?
    /// A mistake inside a type was reported already; it should not make
    /// every use of the type a second mistake.
    pub(crate) fn same(&self, left: TypeId, right: TypeId) -> bool {
        if left == right {
            return true;
        }
        let list = |checker: &Self, left: &[TypeId], right: &[TypeId]| {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|(&left, &right)| checker.same(left, right))
        };
        match (self.get(left), self.get(right)) {
            (Type::Unknown, _) | (_, Type::Unknown) => true,
            (Type::List(left), Type::List(right))
            | (Type::Nullable(left), Type::Nullable(right)) => self.same(left, right),
            (Type::Tuple(left), Type::Tuple(right)) => list(self, &left, &right),
            (
                Type::Function {
                    parameters: left_parameters,
                    result: left_result,
                    throws: left_throws,
                },
                Type::Function {
                    parameters: right_parameters,
                    result: right_result,
                    throws: right_throws,
                },
            ) => {
                left_throws == right_throws
                    && list(self, &left_parameters, &right_parameters)
                    && self.same(left_result, right_result)
            }
            (
                Type::Class {
                    symbol: left_symbol,
                    arguments: left,
                },
                Type::Class {
                    symbol: right_symbol,
                    arguments: right,
                },
            )
            | (
                Type::Interface {
                    symbol: left_symbol,
                    arguments: left,
                },
                Type::Interface {
                    symbol: right_symbol,
                    arguments: right,
                },
            ) => left_symbol == right_symbol && list(self, &left, &right),
            _ => false,
        }
    }

    /// `ty` with every type parameter in `map` replaced: `List<T>` with
    /// `T = Int` is `List<Int>`.
    pub(crate) fn substitute(&mut self, ty: TypeId, map: &Bindings) -> TypeId {
        if map.is_empty() {
            return ty;
        }
        let all = |checker: &mut Self, ids: Vec<TypeId>| -> Vec<TypeId> {
            ids.into_iter()
                .map(|id| checker.substitute(id, map))
                .collect()
        };
        let replaced = match self.get(ty) {
            Type::Parameter(parameter) => return map.get(&parameter).copied().unwrap_or(ty),
            Type::List(element) => Type::List(self.substitute(element, map)),
            Type::Nullable(inner) => {
                let inner = self.substitute(inner, map);
                return self.context.program.types.nullable(inner);
            }
            Type::Tuple(elements) => Type::Tuple(all(self, elements)),
            Type::Result(inside) => Type::Result(self.substitute(inside, map)),
            Type::Function {
                parameters,
                result,
                throws,
            } => Type::Function {
                parameters: all(self, parameters),
                result: self.substitute(result, map),
                throws,
            },
            Type::Class { symbol, arguments } => Type::Class {
                symbol,
                arguments: all(self, arguments),
            },
            Type::Interface { symbol, arguments } => Type::Interface {
                symbol,
                arguments: all(self, arguments),
            },
            Type::Anonymous(fields) => Type::Anonymous(
                fields
                    .into_iter()
                    .map(|(name, ty)| (name, self.substitute(ty, map)))
                    .collect(),
            ),
            _ => return ty,
        };
        self.intern(replaced)
    }

    /// The type parameters of a class or interface, paired with the
    /// arguments of `ty`, one of its types: for `Box<Int>`, `T = Int`.
    pub(crate) fn arguments_of(&self, ty: TypeId) -> Bindings {
        match self.get(ty) {
            Type::Class { symbol, arguments } | Type::Interface { symbol, arguments } => self
                .context
                .program
                .class_info(symbol)
                .map(|info| {
                    info.type_parameters
                        .iter()
                        .copied()
                        .zip(arguments)
                        .collect()
                })
                .unwrap_or_default(),
            _ => Bindings::new(),
        }
    }

    /// The bases of a type, with its arguments filled in: for
    /// `Version`, `IComparable<Version>`. A type parameter's bases are its
    /// constraints. A List, a String and a Range are `IEnumerable` of their
    /// elements; a number, a Bool and a Char are `IParsable` of themselves.
    fn direct_supertypes(&mut self, ty: TypeId) -> Vec<TypeId> {
        if super::library::is_parsable(&self.get(ty)) {
            let parsable = super::library::parsable(&self.context.program);
            return vec![self.intern(Type::Interface {
                symbol: parsable,
                arguments: vec![ty],
            })];
        }
        let element = match self.get(ty) {
            Type::List(element) => Some(element),
            Type::String => Some(self.intern(Type::Char)),
            Type::Range => Some(self.common.int),
            _ => None,
        };
        if let Some(element) = element {
            let enumerable = super::library::enumerable(&self.context.program);
            return vec![self.intern(Type::Interface {
                symbol: enumerable,
                arguments: vec![element],
            })];
        }
        match self.get(ty) {
            Type::Class { symbol, .. } | Type::Interface { symbol, .. } => {
                let map = self.arguments_of(ty);
                let bases = self
                    .tables
                    .supertypes
                    .get(&symbol)
                    .cloned()
                    .unwrap_or_default();
                bases
                    .into_iter()
                    .map(|base| self.substitute(base, &map))
                    .collect()
            }
            Type::Parameter(parameter) => self
                .tables
                .constraints
                .get(&parameter)
                .cloned()
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// The class or interface `target` as `ty` sees it, with arguments:
    /// for `Version` and `IComparable`, `IComparable<Version>`. `None` when
    /// `ty` does not derive from `target` or implement it.
    ///
    /// It never loops: phase B broke every inheritance cycle (E0041).
    pub(crate) fn instance_of(&mut self, ty: TypeId, target: SymbolId) -> Option<TypeId> {
        if let Type::Class { symbol, .. } | Type::Interface { symbol, .. } = self.get(ty) {
            if symbol == target {
                return Some(ty);
            }
        }
        self.direct_supertypes(ty)
            .into_iter()
            .find_map(|base| self.instance_of(base, target))
    }

    /// Type argument inference, one argument at a time: lines up the type
    /// of a parameter, `pattern`, with the type of the argument, `actual`,
    /// and binds each type parameter of `variables` it meets for the
    /// first time. `Larger(new Circle(1.0), ...)` lines up `T` with
    /// `Circle`, so `T = Circle`.
    pub(crate) fn bind(
        &mut self,
        pattern: TypeId,
        actual: TypeId,
        variables: &[SymbolId],
        bindings: &mut Bindings,
    ) {
        match (self.get(pattern), self.get(actual)) {
            (_, Type::Unknown | Type::Null | Type::Nothing) => {}
            (Type::Parameter(parameter), _) if variables.contains(&parameter) => {
                bindings.entry(parameter).or_insert(actual);
            }
            (Type::List(pattern), Type::List(actual)) => {
                self.bind(pattern, actual, variables, bindings)
            }
            (Type::Nullable(pattern), Type::Nullable(actual)) => {
                self.bind(pattern, actual, variables, bindings)
            }
            (Type::Nullable(pattern), _) => self.bind(pattern, actual, variables, bindings),
            (Type::Tuple(patterns), Type::Tuple(actuals)) if patterns.len() == actuals.len() => {
                for (pattern, actual) in patterns.into_iter().zip(actuals) {
                    self.bind(pattern, actual, variables, bindings);
                }
            }
            (
                Type::Function {
                    parameters, result, ..
                },
                Type::Function {
                    parameters: actual_parameters,
                    result: actual_result,
                    ..
                },
            ) if parameters.len() == actual_parameters.len() => {
                for (pattern, actual) in parameters.into_iter().zip(actual_parameters) {
                    self.bind(pattern, actual, variables, bindings);
                }
                self.bind(result, actual_result, variables, bindings);
            }
            (
                Type::Class {
                    symbol, arguments, ..
                }
                | Type::Interface {
                    symbol, arguments, ..
                },
                _,
            ) => {
                let Some(instance) = self.instance_of(actual, symbol) else {
                    return;
                };
                if let Type::Class {
                    arguments: actuals, ..
                }
                | Type::Interface {
                    arguments: actuals, ..
                } = self.get(instance)
                {
                    for (pattern, actual) in arguments.into_iter().zip(actuals) {
                        self.bind(pattern, actual, variables, bindings);
                    }
                }
            }
            _ => {}
        }
    }

    /// Does `ty` mention one of `variables`? A lambda's expected type that
    /// still holds an unbound type parameter says nothing yet about it.
    pub(crate) fn mentions(&self, ty: TypeId, variables: &[SymbolId]) -> bool {
        let any = |ids: &[TypeId]| ids.iter().any(|&id| self.mentions(id, variables));
        match self.get(ty) {
            Type::Parameter(parameter) => variables.contains(&parameter),
            Type::List(inner) | Type::Nullable(inner) | Type::Result(inner) => {
                self.mentions(inner, variables)
            }
            Type::Tuple(elements) => any(&elements),
            Type::Function {
                parameters, result, ..
            } => any(&parameters) || self.mentions(result, variables),
            Type::Class { arguments, .. } | Type::Interface { arguments, .. } => any(&arguments),
            Type::Anonymous(fields) => fields.iter().any(|&(_, ty)| self.mentions(ty, variables)),
            _ => false,
        }
    }
}
