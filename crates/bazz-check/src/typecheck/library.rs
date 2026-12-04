//! The library, as the type checker sees it: the namespace `Bazzulto`,
//! which every file imports without writing it, and the members of its
//! types (spec chapter 13).
//!
//! Entry points: `library_type_names` (what the namespace declares),
//! `Checker::library_static` (`Console.WriteLine`, `Int.Parse`),
//! `Checker::library_member` (`xs.Map`, `name.Length`) and
//! `Checker::library_constructor` (`new Error(...)`).
//!
//! The signatures are not written here: they come from the library's
//! declaration files, `library/Bazzulto/*.bazz` (`crate::library`). This
//! file turns a declaration into what the rest of phase C works with: a
//! `Callee`, like the signature of any method you write, or the type of a
//! property. Changing the library is a change to a `.bazz` file, and the
//! checker follows.
//!
//! Some methods come in two forms, such as `Count()` and `Count(f)`. The
//! library is fixed, so here the number of arguments picks the form; your
//! own overloads go through `overloads.rs`.
//!
//! The library's own types, `Int`, `String` or `List<T>`, are built in:
//! each has its own `Type` (`Type::String`), not a class symbol, because
//! the language gives them literals and operators. The exceptions the
//! library throws itself are `Type::BuiltinError`, with the members and
//! the constructor of `Error`.
//!
//! Three library types are real interfaces, because your classes implement
//! them: `IEnumerable<T>` and `IEnumerator<T>`, which `for` uses (spec
//! chapter 5, "Iteration"), and `IParsable<T>`, whose static `Parse` the
//! numbers, `Bool` and `Char` implement (spec chapter 13).
//! `library_interfaces` declares them from their files as if you had
//! written them, so everything that works for your interfaces works for
//! them. The enums of the library are declared the same way, by
//! `library_enums`; an `open enum` is one a later version may give more
//! values (spec chapter 13, "Open and closed enums").
//!
//! Two kinds of members are the language's, not the library's, and stay
//! here in Rust: the methods of a result (`OrElse`, `OrThrow`,
//! `MapError`, spec chapter 9), which no type you can write has, and
//! `ToInt` of every enum (spec chapter 6).

use bazz_syntax::ast::{self, Deprecation, Item, Member};

use crate::library::{self, Declared};
use crate::symbols::{builtin, ClassInfo, Program, SymbolId, SymbolKind};
use crate::types::{BuiltinError, Number, Signature, Type, TypeId};

use super::calls::Callee;
use super::Checker;

/// The names of the types the namespace `Bazzulto` declares as built-in
/// types: every class and struct of the declaration files, and the other
/// names of three of them, `Int64`, `Float64` and `UInt8`.
pub(crate) fn library_type_names() -> Vec<&'static str> {
    let declared = library::declarations()
        .filter(|declared| matches!(declared.item, Item::Class(_)))
        .map(Declared::name);
    declared
        .chain(library::ALIASES.iter().map(|(alias, _)| *alias))
        .collect()
}

/// The type a library type name stands for, apart from `List<T>`, which
/// needs its argument, and the classes of static functions.
pub(crate) fn library_type(name: &str) -> Option<Type> {
    Some(match library::canonical(name) {
        "Object" => Type::Object,
        "Int" => Type::Int,
        "Float" => Type::Float,
        "Bool" => Type::Bool,
        "Char" => Type::Char,
        "String" => Type::String,
        "Error" => Type::Error,
        "Range" => Type::Range,
        "Type" => Type::Type,
        name => match BuiltinError::from_name(name) {
            Some(class) => Type::BuiltinError(class),
            None => {
                let (number, _) = Number::ALL.iter().find(|(_, spelled)| *spelled == name)?;
                Type::Sized(*number)
            }
        },
    })
}

/// The name of the library type a built-in type is declared as, the way
/// its file names it: `"List"` for any `List<T>`, `"Byte"` for a Byte.
pub(crate) fn declared_name(ty: &Type) -> Option<&'static str> {
    Some(match ty {
        Type::Object => "Object",
        Type::Int => "Int",
        Type::Float => "Float",
        Type::Sized(number) => number.name(),
        Type::Bool => "Bool",
        Type::Char => "Char",
        Type::String => "String",
        Type::Range => "Range",
        Type::Error => "Error",
        Type::BuiltinError(class) => class.name(),
        Type::Type => "Type",
        Type::List(_) => "List",
        _ => return None,
    })
}

/// A type written in a declaration file, as the checker's type.
/// `bindings` says what each type parameter in scope stands for: the `T`
/// of `List<T>` is the element type of the List at hand.
pub(crate) fn declared_type(
    program: &mut Program,
    source: &str,
    written: &ast::Type,
    bindings: &[(&str, TypeId)],
) -> TypeId {
    let ty = match &written.kind {
        ast::TypeKind::Named { path, arguments } => {
            let name = path.span.text(source);
            if let Some(&(_, bound)) = bindings.iter().find(|(parameter, _)| *parameter == name) {
                return bound;
            }
            let arguments: Vec<TypeId> = arguments
                .iter()
                .map(|argument| declared_type(program, source, argument, bindings))
                .collect();
            match (name, library_type(name)) {
                ("List", _) => Type::List(arguments[0]),
                (_, Some(ty)) => ty,
                _ => {
                    let symbol = *program
                        .library
                        .get(name)
                        .unwrap_or_else(|| panic!("the library declares no type `{name}`"));
                    match program.symbol(symbol).kind {
                        SymbolKind::Interface(_) => Type::Interface { symbol, arguments },
                        SymbolKind::Enum(_) => Type::Enum(symbol),
                        _ => unreachable!("a library type is built in, an interface or an enum"),
                    }
                }
            }
        }
        ast::TypeKind::Nullable(inner) => {
            let inner = declared_type(program, source, inner, bindings);
            return program.types.nullable(inner);
        }
        ast::TypeKind::Tuple(items) => Type::Tuple(
            items
                .iter()
                .map(|item| declared_type(program, source, item, bindings))
                .collect(),
        ),
        ast::TypeKind::Function {
            parameters,
            result,
            throws,
        } => Type::Function {
            parameters: parameters
                .iter()
                .map(|parameter| declared_type(program, source, parameter, bindings))
                .collect(),
            result: declared_type(program, source, result, bindings),
            throws: *throws,
        },
        ast::TypeKind::Error => unreachable!("a library file parses without mistakes"),
    };
    program.types.intern(ty)
}

/// Does `written` mention the type parameter `name`?
fn mentions(written: &ast::Type, source: &str, name: &str) -> bool {
    match &written.kind {
        ast::TypeKind::Named { path, arguments } => {
            path.span.text(source) == name
                || arguments
                    .iter()
                    .any(|argument| mentions(argument, source, name))
        }
        ast::TypeKind::Nullable(inner) => mentions(inner, source, name),
        ast::TypeKind::Tuple(items) => items.iter().any(|item| mentions(item, source, name)),
        ast::TypeKind::Function {
            parameters, result, ..
        } => {
            mentions(result, source, name)
                || parameters
                    .iter()
                    .any(|parameter| mentions(parameter, source, name))
        }
        ast::TypeKind::Error => false,
    }
}

/// Declares the interfaces of the library from their files, `IEnumerable`,
/// `IEnumerator` and `IParsable`, as if they were written in Bazz. All of
/// them get their symbol first, because a member of one can name another:
/// `GetEnumerator() IEnumerator<T>`.
pub(crate) fn library_interfaces(program: &mut Program) {
    let interfaces: Vec<(Declared, &ast::Interface)> = library::declarations()
        .filter_map(|declared| match declared.item {
            Item::Interface(interface) => Some((declared, interface)),
            _ => None,
        })
        .collect();
    let mut symbols = Vec::new();
    for &(declared, _) in &interfaces {
        let name = declared.name();
        let interface = program.add(builtin(name, SymbolKind::Interface(ClassInfo::default())));
        let mut parameters = Vec::new();
        for parameter_name in declared.type_parameters() {
            let parameter = program.add(builtin(parameter_name, SymbolKind::TypeParameter));
            program.symbol_mut(parameter).parent = Some(interface);
            parameters.push(parameter);
        }
        let info = program.class_info_mut(interface).expect("an interface");
        info.type_parameters = parameters.clone();
        program.library.insert(name, interface);
        symbols.push((interface, parameters));
    }
    for ((declared, interface), (owner, parameters)) in interfaces.into_iter().zip(symbols) {
        let source = declared.file.source;
        let bindings: Vec<(&str, TypeId)> = declared
            .type_parameters()
            .into_iter()
            .zip(parameters)
            .map(|(name, parameter)| (name, program.types.intern(Type::Parameter(parameter))))
            .collect();
        for method in &interface.methods {
            let name = method.name.text(source);
            let symbol = library_member(program, owner, name, SymbolKind::Method);
            let parameters = method
                .parameters
                .iter()
                .map(|parameter| {
                    let ty = parameter
                        .ty
                        .as_ref()
                        .expect("a declared parameter has a type");
                    declared_type(program, source, ty, &bindings)
                })
                .collect();
            let result = match &method.result {
                Some(result) => declared_type(program, source, result, &bindings),
                None => program.types.intern(Type::Nothing),
            };
            let signature = Signature {
                type_parameters: Vec::new(),
                parameters,
                result,
                params: method
                    .parameters
                    .last()
                    .is_some_and(|last| last.params.is_some()),
                throws: method.throws.is_some(),
                is_static: method.is_static,
            };
            program.signatures.insert(symbol, signature);
        }
        for property in &interface.properties {
            let name = property.name.text(source);
            let symbol = library_member(program, owner, name, SymbolKind::Property);
            let ty = declared_type(program, source, &property.ty, &bindings);
            program.symbol_types.insert(symbol, ty);
        }
    }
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

/// Declares every enum of the declaration files as if it were written in
/// Bazz: `public open enum FileMode { Open, Create }`. Each value has the
/// type of its enum, as `signatures.rs` gives the values of yours.
pub(crate) fn library_enums(program: &mut Program) {
    for declared in library::declarations() {
        let Item::Enum(enumeration) = declared.item else {
            continue;
        };
        let name = declared.name();
        let info = ClassInfo {
            is_open: enumeration.is_open,
            ..ClassInfo::default()
        };
        let symbol = program.add(builtin(name, SymbolKind::Enum(info)));
        program.library.insert(name, symbol);
        let ty = program.types.intern(Type::Enum(symbol));
        for value in &enumeration.values {
            let value = value.name.text(declared.file.source);
            let value = library_member(program, symbol, value, SymbolKind::EnumValue);
            program.symbol_types.insert(value, ty);
        }
    }
}

/// The interface `IEnumerable<T>` of the library.
pub(crate) fn enumerable(program: &Program) -> SymbolId {
    program.library["IEnumerable"]
}

/// A member of a built-in type: a property such as `Length`, or a method.
pub(crate) enum LibraryMember {
    Property(TypeId, Option<Deprecation>),
    Method(Callee),
}

impl Checker<'_> {
    /// A static function of a library type, reached through the type:
    /// `Console.WriteLine`, `Int.Parse`, `String.Format`, `Error.Format`.
    /// A static member is not inherited: `IndexError.Format` is not one.
    pub(crate) fn library_static(&mut self, ty: &str, name: &str) -> Option<Callee> {
        let declared = library::declared(ty)?;
        let Item::Class(class) = declared.item else {
            return None;
        };
        let method = class.members.iter().find_map(|member| match member {
            Member::Method(method)
                if method.is_static && method.name.text(declared.file.source) == name =>
            {
                Some(method)
            }
            _ => None,
        })?;
        Some(self.declared_callee(declared, method, &[]))
    }

    /// The constructor of a library type that has one: `new Error(message)`,
    /// and the same for each built-in exception, `new IndexError(message)`.
    pub(crate) fn library_constructor(&mut self, ty: TypeId) -> Option<Callee> {
        let declared = library::declared(declared_name(&self.get(ty))?)?;
        let Item::Class(class) = declared.item else {
            return None;
        };
        let constructor = class.members.iter().find_map(|member| match member {
            Member::Constructor(constructor) => Some(constructor),
            _ => None,
        })?;
        let source = declared.file.source;
        let parameters = constructor
            .parameters
            .iter()
            .map(|parameter| {
                let ty = parameter
                    .ty
                    .as_ref()
                    .expect("a declared parameter has a type");
                declared_type(&mut self.context.program, source, ty, &[])
            })
            .collect();
        Some(Callee {
            throws: constructor.throws.is_some(),
            deprecation: deprecated(&constructor.doc),
            ..Callee::new(&self.show(ty), parameters, self.common.nothing)
        })
    }

    /// The members every type has, because every type derives from
    /// `Object` (spec chapter 3): `ToString()`, `Equals(other)` and
    /// `HashCode()`, which a class may override.
    pub(crate) fn object_member(&mut self, name: &str) -> Option<Callee> {
        match self.library_declared_member("Object", &[], name, 0)? {
            LibraryMember::Method(callee) => Some(callee),
            LibraryMember::Property(..) => None,
        }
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
        let ty = self.get(receiver);
        if let (Type::Enum(_), "ToInt") = (&ty, name) {
            return Some(LibraryMember::Method(Callee::new(
                name,
                Vec::new(),
                self.common.int,
            )));
        }
        let type_arguments = match ty {
            Type::List(element) => vec![element],
            _ => Vec::new(),
        };
        self.library_declared_member(declared_name(&ty)?, &type_arguments, name, arguments)
    }

    /// The instance member `name` of the library type `owner`, or of a
    /// base it derives from, with the type's own arguments filled in:
    /// `type_arguments` are the `T` of `List<T>`. When the name has
    /// several forms, the one that takes `arguments` arguments is picked,
    /// or else the last, so a call with too many reports its count.
    fn library_declared_member(
        &mut self,
        owner: &str,
        type_arguments: &[TypeId],
        name: &str,
        arguments: usize,
    ) -> Option<LibraryMember> {
        let found: Vec<(Declared, &Member)> = library::members(owner)
            .into_iter()
            .filter(|&(declared, member)| {
                let is_static = match member {
                    Member::Method(method) => method.is_static,
                    Member::Property(property) => property.is_static,
                    _ => return false,
                };
                !is_static && library::member_name(declared.file.source, member) == name
            })
            .collect();
        let &(declared, member) = found
            .iter()
            .find(|(_, member)| match member {
                Member::Method(method) => method.parameters.len() == arguments,
                _ => true,
            })
            .or(found.last())?;
        let bindings: Vec<(&str, TypeId)> = declared
            .type_parameters()
            .into_iter()
            .zip(type_arguments.iter().copied())
            .collect();
        Some(match member {
            Member::Property(property) => LibraryMember::Property(
                declared_type(
                    &mut self.context.program,
                    declared.file.source,
                    &property.ty,
                    &bindings,
                ),
                deprecated(&property.doc),
            ),
            Member::Method(method) => {
                LibraryMember::Method(self.declared_callee(declared, method, &bindings))
            }
            _ => unreachable!("only methods and properties are kept"),
        })
    }

    /// A method of a declaration file as a `Callee`. A type parameter of
    /// the method, the `U` of `Map<U>`, becomes the checker's `U`, which
    /// each call infers; one that the result does not mention, the `U` of
    /// `ForEach<U>`, has nothing to infer, so it takes any type.
    fn declared_callee(
        &mut self,
        declared: Declared,
        method: &ast::Function,
        bindings: &[(&str, TypeId)],
    ) -> Callee {
        let source = declared.file.source;
        let mut bindings = bindings.to_vec();
        let mut type_parameters = Vec::new();
        for parameter in &method.type_parameters {
            let parameter = parameter.text(source);
            let inferred = method
                .result
                .as_ref()
                .is_some_and(|result| mentions(result, source, parameter));
            let ty = if inferred {
                type_parameters.push(self.common.u);
                self.intern(Type::Parameter(self.common.u))
            } else {
                self.common.unknown
            };
            bindings.push((parameter, ty));
        }
        assert!(
            type_parameters.len() <= 1,
            "a library method infers one type parameter at most, the checker's `U`"
        );
        let program = &mut self.context.program;
        let parameters = method
            .parameters
            .iter()
            .map(|parameter| {
                let ty = parameter
                    .ty
                    .as_ref()
                    .expect("a declared parameter has a type");
                declared_type(program, source, ty, &bindings)
            })
            .collect();
        let result = match &method.result {
            Some(result) => declared_type(program, source, result, &bindings),
            None => self.common.nothing,
        };
        Callee {
            type_parameters,
            params: method
                .parameters
                .last()
                .is_some_and(|last| last.params.is_some()),
            throws: method.throws.is_some(),
            deprecation: deprecated(&method.doc),
            ..Callee::new(method.name.text(source), parameters, result)
        }
    }

    /// The interfaces a built-in type implements, from the bases its
    /// declaration file writes: a List, a String and a Range are
    /// `IEnumerable` of their elements; a number, a Bool and a Char are
    /// `IParsable` of themselves. `None` for a type the library does not
    /// declare.
    pub(crate) fn library_supertypes(&mut self, ty: TypeId) -> Option<Vec<TypeId>> {
        let written = self.get(ty);
        let declared = library::declared(declared_name(&written)?)?;
        let arguments = match written {
            Type::List(element) => vec![element],
            _ => Vec::new(),
        };
        let bindings: Vec<(&str, TypeId)> = declared
            .type_parameters()
            .into_iter()
            .zip(arguments)
            .collect();
        let mut supertypes = Vec::new();
        for base in declared.bases() {
            let base = declared_type(
                &mut self.context.program,
                declared.file.source,
                base,
                &bindings,
            );
            if matches!(self.get(base), Type::Interface { .. }) {
                supertypes.push(base);
            }
        }
        Some(supertypes)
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

/// A function marked `throws`: a call of it is code that can throw (E0071).
/// The `- Deprecated` section of a member's doc comment, if it has one.
fn deprecated(doc: &Option<ast::Doc>) -> Option<Deprecation> {
    doc.as_ref()?.deprecated.clone()
}

pub(crate) fn throwing(callee: Callee) -> Callee {
    Callee {
        throws: true,
        ..callee
    }
}

/// Is this one of the numeric types: `Int`, `Float` or a sized number?
pub(crate) fn is_number(ty: &Type) -> bool {
    matches!(ty, Type::Int | Type::Float | Type::Sized(_))
}
