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
//! Some methods come in two forms, such as `Count()` and `Count(f)`. The
//! library is fixed, so here the number of arguments picks the form; your
//! own overloads go through `overloads.rs`.
//!
//! The exceptions the library throws itself are classes derived from
//! `Error`, such as `IndexError` (spec chapter 10). They are built-in types
//! like `Error`, `Type::BuiltinError`, with the members and the
//! constructor of `Error`.
//!
//! Three library types are real interfaces, because your classes implement
//! them: `IEnumerable<T>` and `IEnumerator<T>`, which `for` uses (spec
//! chapter 5, "Iteration"), and `IParsable<T>`, whose static `Parse` the
//! numbers, `Bool` and `Char` implement (spec chapter 13).
//! `library_interfaces` declares them as if they were written in Bazz, so
//! everything that works for your interfaces works for them.
//!
//! The enums of the library are declared the same way, by
//! `library_enums`, from the table `LIBRARY_ENUMS`. Each row says whether
//! the enum is open, one a later version may give more values, or closed
//! (spec chapter 13, "Open and closed enums"). Bazz has no syntax for an
//! open enum: the library is the only place that can declare one.

use crate::symbols::{builtin, ClassInfo, Program, SymbolId, SymbolKind};
use crate::types::{BuiltinError, Number, Signature, Type, TypeId};

use super::calls::Callee;
use super::Checker;

/// The types the namespace `Bazzulto` declares. `Object` is the root of
/// every type; `Console` and `Debug` hold only static functions. `Int64`,
/// `UInt8` and `Float64` are other names of `Int`, `Byte` and `Float`.
/// The last nine are the built-in exceptions, `BuiltinError::ALL`.
pub(crate) const LIBRARY_TYPES: [&str; 32] = [
    "Object",
    "Int",
    "Int64",
    "Float",
    "Float64",
    "Byte",
    "UInt8",
    "Int8",
    "Int16",
    "Int32",
    "UInt16",
    "UInt32",
    "UInt64",
    "Float32",
    "Bool",
    "Char",
    "String",
    "Error",
    "List",
    "Range",
    "Type",
    "Console",
    "Debug",
    "AssertionError",
    "ConversionError",
    "DivideByZeroError",
    "FormatError",
    "IndexError",
    "NotFoundError",
    "OverflowError",
    "SwitchError",
    "UnsetFieldError",
];

/// The type a library type name stands for, apart from `List<T>`, which
/// needs its argument, and the classes of static functions.
pub(crate) fn library_type(name: &str) -> Option<Type> {
    Some(match name {
        "Object" => Type::Object,
        "Int" | "Int64" => Type::Int,
        "Float" | "Float64" => Type::Float,
        "UInt8" => Type::Sized(Number::Byte),
        "Bool" => Type::Bool,
        "Char" => Type::Char,
        "String" => Type::String,
        "Error" => Type::Error,
        "Range" => Type::Range,
        "Type" => Type::Type,
        _ if BuiltinError::from_name(name).is_some() => {
            Type::BuiltinError(BuiltinError::from_name(name)?)
        }
        _ => {
            let (number, _) = Number::ALL.iter().find(|(_, spelled)| *spelled == name)?;
            Type::Sized(*number)
        }
    })
}

/// Declares `IEnumerable<T>`, `IEnumerator<T>` and `IParsable<T>` in the
/// library, with their members, as if they were written in Bazz:
///
/// ```bazz
/// public interface IEnumerable<T> {
///   function GetEnumerator() IEnumerator<T>
/// }
/// public interface IEnumerator<T> {
///   function MoveNext() Bool
///   Current: T { get; }
/// }
/// public interface IParsable<T> {
///   static function Parse(text: String) T throws
/// }
/// ```
pub(crate) fn library_interfaces(program: &mut Program) {
    let (enumerator, item) = library_interface(program, "IEnumerator");
    let item = program.types.intern(Type::Parameter(item));
    let bool = program.types.intern(Type::Bool);
    library_method(program, enumerator, "MoveNext", bool);
    let current = library_member(program, enumerator, "Current", SymbolKind::Property);
    program.symbol_types.insert(current, item);

    let (enumerable, element) = library_interface(program, "IEnumerable");
    let element = program.types.intern(Type::Parameter(element));
    let result = program.types.intern(Type::Interface {
        symbol: enumerator,
        arguments: vec![element],
    });
    library_method(program, enumerable, "GetEnumerator", result);

    let (parsable, parsed) = library_interface(program, "IParsable");
    let parsed = program.types.intern(Type::Parameter(parsed));
    let string = program.types.intern(Type::String);
    let parse = library_member(program, parsable, "Parse", SymbolKind::Method);
    let signature = Signature {
        type_parameters: Vec::new(),
        parameters: vec![string],
        result: parsed,
        params: false,
        throws: true,
        is_static: true,
    };
    program.signatures.insert(parse, signature);
}

/// A generic interface of the library with one type parameter, `T`.
fn library_interface(program: &mut Program, name: &'static str) -> (SymbolId, SymbolId) {
    let interface = program.add(builtin(name, SymbolKind::Interface(ClassInfo::default())));
    let parameter = program.add(builtin("T", SymbolKind::TypeParameter));
    program.symbol_mut(parameter).parent = Some(interface);
    let info = program.class_info_mut(interface).expect("an interface");
    info.type_parameters = vec![parameter];
    program.library.insert(name, interface);
    (interface, parameter)
}

fn library_member(
    program: &mut Program,
    owner: SymbolId,
    name: &str,
    kind: SymbolKind,
) -> SymbolId {
    let member = program.add(builtin(name, kind));
    program.symbol_mut(member).parent = Some(owner);
    let info = program
        .class_info_mut(owner)
        .expect("an interface or an enum");
    info.members.insert(name.to_string(), member);
    member
}

/// A method with no parameters.
fn library_method(program: &mut Program, owner: SymbolId, name: &str, result: TypeId) {
    let method = library_member(program, owner, name, SymbolKind::Method);
    let signature = Signature {
        type_parameters: Vec::new(),
        parameters: Vec::new(),
        result,
        params: false,
        throws: false,
        is_static: false,
    };
    program.signatures.insert(method, signature);
}

/// An enum of the library: its name, its values in order, numbered from
/// 0, and whether it is open.
pub(crate) struct LibraryEnum {
    name: &'static str,
    values: &'static [&'static str],
    is_open: bool,
}

/// The enums the namespace `Bazzulto` declares. The v1 surface has none
/// yet (spec chapter 13); each one the library adds gets a row here, and
/// its line in the table of chapter 13, open or closed.
const LIBRARY_ENUMS: [LibraryEnum; 0] = [];

/// Two enums only the unit tests see, one open and one closed, so the rule
/// for open enums is tested before the library declares its first one.
#[cfg(test)]
const TEST_ENUMS: [LibraryEnum; 2] = [
    LibraryEnum {
        name: "TestOpenKind",
        values: &["First", "Second"],
        is_open: true,
    },
    LibraryEnum {
        name: "TestClosedSide",
        values: &["Left", "Right"],
        is_open: false,
    },
];

/// Declares every enum of `LIBRARY_ENUMS` as if it were written in Bazz:
/// `public enum FileMode { Open, Create }`. Each value has the type of
/// its enum, as `signatures.rs` gives the values of yours.
pub(crate) fn library_enums(program: &mut Program) {
    let enums = LIBRARY_ENUMS.iter();
    #[cfg(test)]
    let enums = enums.chain(TEST_ENUMS.iter());
    for declared in enums {
        let info = ClassInfo {
            is_open: declared.is_open,
            ..ClassInfo::default()
        };
        let enumeration = program.add(builtin(declared.name, SymbolKind::Enum(info)));
        program.library.insert(declared.name, enumeration);
        let ty = program.types.intern(Type::Enum(enumeration));
        for value in declared.values {
            let symbol = library_member(program, enumeration, value, SymbolKind::EnumValue);
            program.symbol_types.insert(symbol, ty);
        }
    }
}

/// The interface `IEnumerable<T>` of the library.
pub(crate) fn enumerable(program: &Program) -> SymbolId {
    program.library["IEnumerable"]
}

/// The interface `IParsable<T>` of the library.
pub(crate) fn parsable(program: &Program) -> SymbolId {
    program.library["IParsable"]
}

/// The conversions every number has, one per type, named after the type
/// it gives: `x.ToInt32()`, `b.ToFloat()` (spec chapter 3, "Converting
/// between numbers").
fn conversion(name: &str) -> Option<Type> {
    let target = name.strip_prefix("To")?;
    match target {
        "Int" | "Float" => None,
        _ => {
            library_type(target).filter(|ty| matches!(ty, Type::Int | Type::Float | Type::Sized(_)))
        }
    }
}

/// A member of a built-in type: a property such as `Length`, or a method.
pub(crate) enum LibraryMember {
    Property(TypeId),
    Method(Callee),
}

impl Checker<'_> {
    /// `List<Object>`, the type of the arguments a format collects.
    fn objects(&mut self) -> TypeId {
        let object = self.intern(Type::Object);
        self.intern(Type::List(object))
    }

    /// A static function of a library type, reached through the type:
    /// `Console.WriteLine`, `Int.Parse`, `String.Format`, `Error.Format`.
    pub(crate) fn library_static(&mut self, ty: &str, name: &str) -> Option<Callee> {
        let (string, nothing, error) = (self.common.string, self.common.nothing, self.common.error);
        let object = self.intern(Type::Object);
        // `Int.Parse`, `Byte.Parse`, `Bool.Parse`...: the types that
        // implement `IParsable<T>` read themselves from text, or throw.
        if let Some(parsed) = library_type(ty).filter(is_parsable) {
            if name == "Parse" {
                let parsed = self.intern(parsed);
                return Some(throwing(Callee::new(name, vec![string], parsed)));
            }
        }
        Some(match (ty, name) {
            // `Object?`: printing a nullable value needs no check, since
            // `null` prints as `null` (spec chapter 3).
            ("Console", "WriteLine" | "Write") => {
                let anything = self.context.program.types.nullable(object);
                Callee::new(name, vec![anything], nothing)
            }
            ("String", "Format") => {
                let objects = self.objects();
                Callee::with_params(name, vec![string, objects], string)
            }
            ("Error", "Format") => {
                let objects = self.objects();
                Callee::with_params(name, vec![string, objects], error)
            }
            ("Char", "FromCode") => {
                let char = self.intern(Type::Char);
                throwing(Callee::new(name, vec![self.common.int], char))
            }
            ("Debug", "Assert") => Callee::new(name, vec![self.common.bool, string], nothing),
            _ => return None,
        })
    }

    /// The constructor of a library type that has one: `new Error(message)`,
    /// and the same for each built-in exception, `new IndexError(message)`.
    pub(crate) fn library_constructor(&mut self, ty: TypeId) -> Option<Callee> {
        match self.get(ty) {
            Type::Error | Type::BuiltinError(_) => Some(Callee::new(
                &self.show(ty),
                vec![self.common.string],
                self.common.nothing,
            )),
            _ => None,
        }
    }

    /// The members every type has, because every type derives from
    /// `Object` (spec chapter 3): `ToString()`, `Equals(other)` and
    /// `HashCode()`, which a class may override.
    pub(crate) fn object_member(&mut self, name: &str) -> Option<Callee> {
        let object = self.intern(Type::Object);
        let anything = self.context.program.types.nullable(object);
        Some(match name {
            "ToString" => Callee::new(name, Vec::new(), self.common.string),
            "Equals" => Callee::new(name, vec![anything], self.common.bool),
            "HashCode" => Callee::new(name, Vec::new(), self.common.int),
            _ => return None,
        })
    }

    /// The member `name` of a value of the built-in type `receiver`, used
    /// with `arguments` arguments (0 when it is not called).
    ///
    /// A method that takes a function, such as `Map`, takes one that may
    /// throw, and a call of it throws when that function can
    /// (`Callee::rethrows`, spec chapter 10).
    pub(crate) fn library_member(
        &mut self,
        receiver: TypeId,
        name: &str,
        arguments: usize,
    ) -> Option<LibraryMember> {
        let member = self.library_member_of(receiver, name, arguments)?;
        Some(match member {
            LibraryMember::Method(mut callee) => {
                callee.rethrows = callee
                    .parameters
                    .iter()
                    .any(|&parameter| matches!(self.get(parameter), Type::Function { .. }));
                LibraryMember::Method(callee)
            }
            property => property,
        })
    }

    fn library_member_of(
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
            if let Some(callee) = self.object_member(name) {
                return Some(LibraryMember::Method(callee));
            }
        }
        let char = self.intern(Type::Char);
        if let (true, Some(target)) = (is_number(&self.get(receiver)), conversion(name)) {
            return Some(method(vec![], self.intern(target)));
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
            (Type::Enum(_), "ToInt") => method(vec![], int),
            (Type::Char, "Code") => property(int),
            (Type::Char, "IsDigit" | "IsLetter" | "IsWhiteSpace" | "IsUpper" | "IsLower") => {
                method(vec![], bool)
            }
            (Type::Char, "ToUpper" | "ToLower") => method(vec![], char),
            (Type::Range, "Start" | "End" | "Count") => property(int),
            (Type::Range, "Contains") => method(vec![int], bool),
            (Type::Error | Type::BuiltinError(_), "Message") => property(string),
            (Type::Error | Type::BuiltinError(_), "Inner") => {
                property(self.context.program.types.nullable(self.common.error))
            }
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
            throws: true,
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
                    throws: true,
                });
                let list = self.intern(Type::List(u));
                generic(vec![map], list, self.common.u)
            }
            "Filter" => method(vec![test], self.intern(Type::List(element))),
            "Reduce" => {
                let fold = self.intern(Type::Function {
                    parameters: vec![u, element],
                    result: u,
                    throws: true,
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
                    throws: true,
                });
                method(vec![action], nothing)
            }
            "Add" => method(vec![element], nothing),
            "Join" => method(vec![string], string),
            "Contains" => method(vec![element], bool),
            _ => return None,
        })
    }

    /// The methods of a result, what a `try` expression gives (spec
    /// chapter 9): `OrElse`, `OrThrow` and `MapError` on `(T, Error)`, and
    /// `OrThrow` on the `Error?` of code that gives nothing. `OrThrow`
    /// throws, like `throw`, so it needs a place that handles it (E0071).
    fn result_member(&mut self, receiver: TypeId, name: &str) -> Option<LibraryMember> {
        let string = self.common.string;
        let mut values = self.context.program.types.result_parts(receiver)?;
        values.pop();
        let value = match values.len() {
            0 => self.common.nothing,
            1 => values[0],
            _ => self.intern(Type::Tuple(values.clone())),
        };
        let method = |callee: Callee| Some(LibraryMember::Method(callee));
        match (name, values.is_empty()) {
            ("OrElse", false) => method(Callee::new(name, vec![value], value)),
            // A bare `Error?` has no value, so `OrThrow` gives nothing.
            ("OrThrow", _) => method(throwing(Callee::new(name, vec![string], value))),
            ("MapError", false) => {
                let error = self.common.error;
                let map = self.intern(Type::Function {
                    parameters: vec![error],
                    result: error,
                    throws: true,
                });
                method(Callee::new(name, vec![map], receiver))
            }
            _ => None,
        }
    }
}

/// A library function marked `throws`, such as `Int.Parse` (spec
/// chapter 13): a call of it is code that can throw (E0071).
pub(crate) fn throwing(callee: Callee) -> Callee {
    Callee {
        throws: true,
        ..callee
    }
}

/// Does this type implement `IParsable<T>`: the numbers, `Bool` and
/// `Char` (spec chapter 13)?
pub(crate) fn is_parsable(ty: &Type) -> bool {
    is_number(ty) || matches!(ty, Type::Bool | Type::Char)
}

/// Is this one of the numeric types: `Int`, `Float` or a sized number?
pub(crate) fn is_number(ty: &Type) -> bool {
    matches!(ty, Type::Int | Type::Float | Type::Sized(_))
}
