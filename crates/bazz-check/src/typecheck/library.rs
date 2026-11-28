//! The library, as the type checker sees it: the namespace `Bazzulto`,
//! which every file imports without writing it, and the members of its
//! types (spec chapter 13).
//!
//! Entry points: `LIBRARY_TYPES` (what the namespace declares),
//! `Checker::library_static` (`Console.WriteLine`, `Int.Parse`),
//! `Checker::library_member` (`xs.Map`, `name.Length`) and
//! `Checker::library_constructor` (`new Error(...)`).
//!
//! This is the one place that knows the library's names and signatures.
//! The rest of phase C asks it "what is `Map` on a `List<Int>`?" and gets
//! a `Callee` back, like the signature of any method you write. Keeping
//! the surface in one table means changing the library is a change here,
//! not a hunt through the checker.
//!
//! Some methods come in two forms, such as `Count()` and `Count(f)`. Bazz
//! has no overloading for your own code, but the library is fixed, so the
//! number of arguments picks the form.

use bazz_syntax::ast::{Expression, ExpressionKind};

use crate::types::{Type, TypeId};

use super::calls::Callee;
use super::Checker;

/// The types the namespace `Bazzulto` declares. `Object` is the root of
/// every type; `Console` and `Runtime` hold only static functions.
pub(crate) const LIBRARY_TYPES: [&str; 10] = [
    "Object", "Int", "Float", "Bool", "String", "Error", "List", "Type", "Console", "Runtime",
];

/// A member of a built-in type: a property such as `Length`, or a method.
pub(crate) enum LibraryMember {
    Property(TypeId),
    Method(Callee),
}

impl Checker<'_> {
    /// Is this a call of `Runtime.Panic`, which stops the program? A block
    /// that ends with one always leaves (`narrowing::leaves`).
    pub(crate) fn is_panic(&self, expression: &Expression) -> bool {
        let ExpressionKind::Call { callee, .. } = &expression.kind else {
            return false;
        };
        let ExpressionKind::Member { object, name } = &callee.kind else {
            return false;
        };
        let runtime = self.context.program.library.get("Runtime").copied();
        matches!(object.kind, ExpressionKind::Name)
            && self.symbol_at(object.span) == runtime
            && self.text(*name) == "Panic"
    }

    /// `List<Object>`, the type of the arguments a format collects.
    fn objects(&mut self) -> TypeId {
        let object = self.intern(Type::Object);
        self.intern(Type::List(object))
    }

    /// A static function of a library type, reached through the type:
    /// `Console.WriteLine`, `Runtime.Panic`, `Int.Parse`, `String.Format`,
    /// `Error.Format`.
    pub(crate) fn library_static(&mut self, ty: &str, name: &str) -> Option<Callee> {
        let (string, nothing, error) = (self.common.string, self.common.nothing, self.common.error);
        let object = self.intern(Type::Object);
        Some(match (ty, name) {
            // `Object?`: printing a nullable value needs no check, since
            // `null` prints as `null` (spec chapter 3).
            ("Console", "WriteLine" | "Write") => {
                let anything = self.context.program.types.nullable(object);
                Callee::new(name, vec![anything], nothing)
            }
            ("Runtime", "Panic") => Callee::new(name, vec![string], nothing),
            ("Int", "Parse") => {
                let pair = self.intern(Type::Tuple(vec![self.common.int, error]));
                let result = self.context.program.types.result(pair);
                Callee::new(name, vec![string], result)
            }
            ("String", "Format") => {
                let objects = self.objects();
                Callee::with_params(name, vec![string, objects], string)
            }
            ("Error", "Format") => {
                let objects = self.objects();
                Callee::with_params(name, vec![string, objects], error)
            }
            _ => return None,
        })
    }

    /// The constructor of a library type that has one: `new Error(message)`.
    pub(crate) fn library_constructor(&mut self, ty: TypeId) -> Option<Callee> {
        match self.get(ty) {
            Type::Error => Some(Callee::new(
                "Error",
                vec![self.common.string],
                self.common.nothing,
            )),
            _ => None,
        }
    }

    /// The members every type has, because every type derives from
    /// `Object`: `ToString()`, which a class may override.
    pub(crate) fn object_member(&mut self, name: &str) -> Option<LibraryMember> {
        (name == "ToString")
            .then(|| LibraryMember::Method(Callee::new(name, Vec::new(), self.common.string)))
    }

    /// The member `name` of a value of the built-in type `receiver`, used
    /// with `arguments` arguments (0 when it is not called).
    pub(crate) fn library_member(
        &mut self,
        receiver: TypeId,
        name: &str,
        arguments: usize,
    ) -> Option<LibraryMember> {
        let common = &self.common;
        let (int, float, bool, string, type_) = (
            common.int,
            common.float,
            common.bool,
            common.string,
            common.type_,
        );
        let property = LibraryMember::Property;
        let method = |parameters: Vec<TypeId>, result: TypeId| {
            LibraryMember::Method(Callee::new(name, parameters, result))
        };
        if self.context.program.types.is_result(receiver) {
            if let Some(member) = self.result_member(receiver, name) {
                return Some(member);
            }
        }
        if !matches!(self.get(receiver), Type::Nullable(_)) {
            if let Some(member) = self.object_member(name) {
                return Some(member);
            }
        }
        Some(match (self.get(receiver), name) {
            (Type::String, "Length") => property(int),
            (Type::String, "Format") => {
                let objects = self.objects();
                LibraryMember::Method(Callee::with_params(name, vec![objects], string))
            }
            (Type::String, "Upper" | "Lower") => method(vec![], string),
            (Type::String, "Split") => {
                let strings = self.intern(Type::List(string));
                method(vec![string], strings)
            }
            (Type::String, "Contains") => method(vec![string], bool),
            (Type::Float, "Round") => method(vec![int], float),
            (Type::Float, "ToInt") => method(vec![], int),
            (Type::Error, "Message") => property(string),
            (Type::Type, "Name") => property(string),
            (Type::Type, "Fields") => property(self.intern(Type::List(string))),
            (Type::Type, "Base") => property(self.context.program.types.nullable(type_)),
            (Type::List(element), _) => return self.list_member(element, name, arguments),
            _ => return None,
        })
    }

    /// The methods of `List<T>` (spec chapter 5, "Lists").
    fn list_member(
        &mut self,
        element: TypeId,
        name: &str,
        arguments: usize,
    ) -> Option<LibraryMember> {
        let (int, bool, string, nothing, unknown) = (
            self.common.int,
            self.common.bool,
            self.common.string,
            self.common.nothing,
            self.common.unknown,
        );
        let u = self.intern(Type::Parameter(self.common.u));
        let test = self.intern(Type::Function {
            parameters: vec![element],
            result: bool,
        });
        // With no argument, the forms of Count, First and FirstOrNull that
        // look at every element; with one, the forms that take a test.
        let test_or_none = match arguments {
            0 => vec![],
            _ => vec![test],
        };
        let maybe_element = self.context.program.types.nullable(element);
        let method = |parameters: Vec<TypeId>, result: TypeId| {
            LibraryMember::Method(Callee::new(name, parameters, result))
        };
        let generic = |parameters: Vec<TypeId>, result: TypeId, u| {
            LibraryMember::Method(Callee {
                type_parameters: vec![u],
                ..Callee::new(name, parameters, result)
            })
        };
        Some(match name {
            "Length" => LibraryMember::Property(int),
            "Map" => {
                let map = self.intern(Type::Function {
                    parameters: vec![element],
                    result: u,
                });
                let list = self.intern(Type::List(u));
                generic(vec![map], list, self.common.u)
            }
            "Filter" => method(vec![test], self.intern(Type::List(element))),
            "Reduce" => {
                let fold = self.intern(Type::Function {
                    parameters: vec![u, element],
                    result: u,
                });
                generic(vec![u, fold], u, self.common.u)
            }
            // Only a list of numbers has a sum; `calls` checks the element.
            "Sum" => method(vec![], element),
            "Count" => method(test_or_none, int),
            "First" => method(test_or_none, element),
            "FirstOrNull" => method(test_or_none, maybe_element),
            "ForEach" => {
                // The result of `f` is thrown away, so any result will do.
                let action = self.intern(Type::Function {
                    parameters: vec![element],
                    result: unknown,
                });
                method(vec![action], nothing)
            }
            "Add" => method(vec![element], nothing),
            "Join" => method(vec![string], string),
            "Contains" => method(vec![element], bool),
            _ => return None,
        })
    }

    /// The methods of a result (spec chapter 9): `Try`, `OrElse`,
    /// `OrPanic` and `MapError` on `(T, Error)`, and `Try` on the `Error?`
    /// of a function that has no other result.
    fn result_member(&mut self, receiver: TypeId, name: &str) -> Option<LibraryMember> {
        let string = self.common.string;
        let values = match self.get(receiver) {
            Type::Tuple(mut elements) => {
                elements.pop();
                Some(elements)
            }
            _ => None,
        };
        let value = match &values {
            None => self.common.nothing,
            Some(values) if values.len() == 1 => values[0],
            Some(values) => self.intern(Type::Tuple(values.clone())),
        };
        let method = |parameters: Vec<TypeId>, result: TypeId| {
            Some(LibraryMember::Method(Callee::new(name, parameters, result)))
        };
        match (name, values.is_some()) {
            ("Try", _) => method(vec![], value),
            ("OrElse", true) => method(vec![value], value),
            ("OrPanic", true) => method(vec![string], value),
            ("MapError", true) => {
                let error = self.common.error;
                let map = self.intern(Type::Function {
                    parameters: vec![error],
                    result: error,
                });
                method(vec![map], receiver)
            }
            _ => None,
        }
    }
}
