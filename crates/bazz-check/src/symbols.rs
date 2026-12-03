//! What a name can stand for: symbols, namespaces, and `Program`, the
//! tables the checker fills in and hands to later stages.
//!
//! Entry points: `Program` (all the tables), `Symbol` (one declaration),
//! `Program::find_member` and `Program::derives_from` (the questions about
//! classes that name lookup asks). docs/04-checker.md, "Symbols and
//! scopes", explains the ideas.
//!
//! A *symbol* is one thing a name can refer to: a class, a function, a
//! local variable, a namespace. Each declaration in the program becomes
//! exactly one symbol, stored in one big list and referred to by its
//! number, a `SymbolId`. Every use of a name is then answered with a
//! `SymbolId`: "this `Circle` is symbol 12".
//!
//! Why numbers and not references? A class refers to its base, the base to
//! its members, a member back to its class. With numbers, those links are
//! just integers, and Rust's borrow rules stay out of the way.

use std::collections::HashMap;

use bazz_syntax::span::Span;

use crate::types::{Signature, TypeId, TypeTable};

/// The position of a file in the list given to `check`.
pub type FileId = usize;

/// A place in the program: a file and a span in it. Name uses and
/// declarations are both identified by the site of their name.
pub type Site = (FileId, Span);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SymbolId(u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NamespaceId(u32);

// A bytecode file (bazz-vm, `bytecode_file.rs`) writes ids down as their
// numbers and reads them back: these two functions are the only way to see
// the number inside an id, or to make an id from one.
impl SymbolId {
    pub fn from_index(index: u32) -> SymbolId {
        SymbolId(index)
    }

    pub fn index(self) -> u32 {
        self.0
    }
}

impl NamespaceId {
    pub fn from_index(index: u32) -> NamespaceId {
        NamespaceId(index)
    }

    pub fn index(self) -> u32 {
        self.0
    }
}

/// Who may see a symbol, already worked out from the written modifier and
/// from where the declaration is (spec chapter 11). A member written
/// without a modifier is `Private`; a top-level declaration, `Internal`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Private,
    Protected,
    Internal,
    Public,
}

#[derive(Clone, Debug)]
pub struct Symbol {
    pub name: String,
    pub kind: SymbolKind,
    /// Locals and built-ins are `Public`: only their scope limits them.
    pub visibility: Visibility,
    /// Where the name is declared. `None` for the built-ins.
    pub site: Option<Site>,
    /// What holds it: the class of a member, the namespace of a top-level
    /// declaration. `None` for locals, built-ins and namespaces.
    pub parent: Option<SymbolId>,
}

#[derive(Clone, Debug)]
pub enum SymbolKind {
    Namespace(NamespaceId),
    /// A class or a struct (`ClassInfo::is_struct`).
    Class(ClassInfo),
    Interface(ClassInfo),
    /// An enum: its values and its methods are its members.
    Enum(ClassInfo),
    /// `Red` in `enum Color { Red, Green }`.
    EnumValue,
    Function,
    Method,
    Field,
    /// `Name: String { get; set; }`, in a class, a struct or an interface.
    Property,
    /// `this[index: Int]: T { ... }`. It is a member called `this`, a
    /// name no other member can have, since `this` is a keyword.
    Indexer,
    Const,
    TypeParameter,
    /// A `var`, or the variable of a `for`.
    Variable,
    /// A parameter of a function, a constructor or a lambda.
    Parameter,
    /// A type of the library namespace `Bazzulto`, such as `Int`, `List`,
    /// `Error` or `Console` (spec chapter 13). Its members are in
    /// `typecheck/library.rs`.
    BuiltinType,
}

/// What a class, a struct, an interface or an enum holds. An interface
/// uses `interfaces` for the interfaces it extends and never has a `base`.
#[derive(Clone, Debug, Default)]
pub struct ClassInfo {
    pub type_parameters: Vec<SymbolId>,
    /// Fields, properties, methods and constants by name, and the indexer
    /// as `this`. A name with several overloads maps to the first one; the
    /// others are in `Program::overloads`. The constructor has no name to
    /// look up, so it is not here.
    pub members: HashMap<String, SymbolId>,
    pub base: Option<SymbolId>,
    pub interfaces: Vec<SymbolId>,
    /// A struct: a value type, which neither inherits nor is inherited.
    pub is_struct: bool,
    /// An open enum: one the library may give more values in a later
    /// version, so a `switch` over it needs a `_` arm (spec chapter 13,
    /// "Open and closed enums"). Only the library sets it; every enum you
    /// declare is closed.
    pub is_open: bool,
}

/// A namespace: every file that starts with the same `namespace` line.
///
/// The files with no `namespace` line, `main.bazz` among them, make up the
/// global namespace, whose `name` is empty. Every file sees it without an
/// import (spec chapter 11).
#[derive(Clone, Debug)]
pub struct Namespace {
    pub name: String,
    pub symbol: SymbolId,
    /// Top-level declarations by name, from every file of the namespace.
    pub declarations: HashMap<String, SymbolId>,
}

/// Everything the checker knows about a program. Later stages read it.
#[derive(Debug)]
pub struct Program {
    pub symbols: Vec<Symbol>,
    pub namespaces: Vec<Namespace>,
    /// The declarations of `Bazzulto`, the library namespace every file
    /// imports without writing it (spec chapter 11, lookup step 7).
    pub library: HashMap<&'static str, SymbolId>,
    /// `Bazzulto` itself, as a namespace, for the qualified names that
    /// reach the library past a declaration of your own with the same
    /// name: `Bazzulto.Console`.
    pub library_namespace: NamespaceId,
    /// The answer of name resolution: the symbol of every name, keyed by
    /// the site of the name. Declarations are in it too, so the site of a
    /// declared name leads to its own symbol.
    pub resolutions: HashMap<Site, SymbolId>,
    pub types: TypeTable,
    /// The type of every type written in the source, keyed by its site.
    pub written_types: HashMap<Site, TypeId>,
    /// The type of every expression, keyed by its site (phase C). See
    /// docs/04-checker.md, "Type checking", for why a side table.
    pub expression_types: HashMap<Site, TypeId>,
    /// The type of every variable, parameter, field and constant (phase C).
    pub symbol_types: HashMap<SymbolId, TypeId>,
    /// The signature of every function and method (phase C).
    pub signatures: HashMap<SymbolId, Signature>,
    /// The functions and methods that share a name (spec chapter 4,
    /// "Overloading"), keyed by the first one, which is the one name lookup
    /// finds. Each list holds the first one too, in source order.
    pub overloads: HashMap<SymbolId, Vec<SymbolId>>,
    /// The constructor each `new C(...)` and `base(...)` calls, keyed by
    /// the site of the `new` expression or of the word `base`: its
    /// position among the constructors of the class, in source order. A
    /// constructor has no name, so it cannot go in `resolutions`.
    pub constructor_calls: HashMap<Site, usize>,
    /// The type arguments of each call of a generic function or method of
    /// the program, written or inferred, in the order of its type
    /// parameters, keyed by the site of the call: `Int` for
    /// `Describe(42)` with `function Describe<T>(value: T)`.
    pub type_arguments: HashMap<Site, Vec<TypeId>>,
    /// The bases of each class and interface, with their type arguments in
    /// terms of its own type parameters: `IComparable<T>` (phase C). A
    /// type pattern asks it while the program runs: is a `Version` an
    /// `IComparable<Version>`?
    pub supertypes: HashMap<SymbolId, Vec<TypeId>>,
}

impl Program {
    pub(crate) fn new() -> Program {
        let mut program = Program {
            symbols: Vec::new(),
            namespaces: Vec::new(),
            library: HashMap::new(),
            library_namespace: NamespaceId(0),
            resolutions: HashMap::new(),
            types: TypeTable::default(),
            written_types: HashMap::new(),
            expression_types: HashMap::new(),
            symbol_types: HashMap::new(),
            signatures: HashMap::new(),
            overloads: HashMap::new(),
            constructor_calls: HashMap::new(),
            type_arguments: HashMap::new(),
            supertypes: HashMap::new(),
        };
        for name in crate::typecheck::library_type_names() {
            let id = program.add(builtin(name, SymbolKind::BuiltinType));
            program.library.insert(name, id);
        }
        crate::typecheck::library_interfaces(&mut program);
        crate::typecheck::library_enums(&mut program);
        program.library_namespace = program.add_namespace("Bazzulto");
        let declarations = program
            .library
            .iter()
            .map(|(&name, &symbol)| (name.to_string(), symbol))
            .collect();
        program
            .namespace_mut(program.library_namespace)
            .declarations = declarations;
        program
    }

    /// Every function or method called like `symbol`: its overloads, or
    /// just itself.
    pub fn overloads_of(&self, symbol: SymbolId) -> Vec<SymbolId> {
        self.overloads
            .get(&symbol)
            .cloned()
            .unwrap_or_else(|| vec![symbol])
    }

    pub(crate) fn add(&mut self, symbol: Symbol) -> SymbolId {
        self.symbols.push(symbol);
        SymbolId(self.symbols.len() as u32 - 1)
    }

    pub fn symbol(&self, id: SymbolId) -> &Symbol {
        &self.symbols[id.0 as usize]
    }

    pub(crate) fn symbol_mut(&mut self, id: SymbolId) -> &mut Symbol {
        &mut self.symbols[id.0 as usize]
    }

    /// Every symbol id, in the order the symbols were made.
    pub fn symbol_ids(&self) -> impl Iterator<Item = SymbolId> {
        (0..self.symbols.len() as u32).map(SymbolId)
    }

    pub(crate) fn add_namespace(&mut self, name: &str) -> NamespaceId {
        let id = NamespaceId(self.namespaces.len() as u32);
        let symbol = self.add(Symbol {
            name: name.to_string(),
            kind: SymbolKind::Namespace(id),
            visibility: Visibility::Public,
            site: None,
            parent: None,
        });
        self.namespaces.push(Namespace {
            name: name.to_string(),
            symbol,
            declarations: HashMap::new(),
        });
        id
    }

    pub fn namespace(&self, id: NamespaceId) -> &Namespace {
        &self.namespaces[id.0 as usize]
    }

    pub(crate) fn namespace_mut(&mut self, id: NamespaceId) -> &mut Namespace {
        &mut self.namespaces[id.0 as usize]
    }

    /// The namespace as people read it in a message.
    pub fn namespace_name(&self, id: NamespaceId) -> &str {
        match self.namespace(id) {
            namespace if namespace.name.is_empty() => "the global namespace",
            namespace => &namespace.name,
        }
    }

    /// The namespace a symbol belongs to, through its parents: a method
    /// belongs to its class, which belongs to a namespace.
    pub fn namespace_of(&self, id: SymbolId) -> Option<NamespaceId> {
        let mut current = id;
        loop {
            let symbol = self.symbol(current);
            if let SymbolKind::Namespace(namespace) = symbol.kind {
                return Some(namespace);
            }
            current = symbol.parent?;
        }
    }

    /// The class, struct, interface or enum data of a symbol, if it is one.
    /// The type a pattern tests, when it is a type pattern: one the
    /// parser knew (`Circle c`, `List<Int>`), or a bare name that phase B
    /// found to be a type (`Circle`), recorded under its span (spec
    /// chapter 5, "Type patterns"). `None` for `_` and for a value.
    pub fn pattern_type(
        &self,
        file: FileId,
        pattern: &bazz_syntax::ast::Pattern,
    ) -> Option<TypeId> {
        use bazz_syntax::ast::Pattern;
        let span = match pattern {
            Pattern::Discard(_) => return None,
            Pattern::Value(value) => value.span,
            Pattern::Type { ty, .. } => ty.span,
        };
        self.written_types.get(&(file, span)).copied()
    }

    pub fn class_info(&self, id: SymbolId) -> Option<&ClassInfo> {
        match &self.symbol(id).kind {
            SymbolKind::Class(info) | SymbolKind::Interface(info) | SymbolKind::Enum(info) => {
                Some(info)
            }
            _ => None,
        }
    }

    pub(crate) fn class_info_mut(&mut self, id: SymbolId) -> Option<&mut ClassInfo> {
        match &mut self.symbol_mut(id).kind {
            SymbolKind::Class(info) | SymbolKind::Interface(info) | SymbolKind::Enum(info) => {
                Some(info)
            }
            _ => None,
        }
    }

    /// Is this symbol a struct?
    pub fn is_struct(&self, id: SymbolId) -> bool {
        self.class_info(id).is_some_and(|info| info.is_struct)
    }

    /// May code in `class` (if any) of namespace `from` see a declaration
    /// with `visibility` held by `owner`? This is spec chapter 11,
    /// "Visibility", in one place: name lookup asks it for symbols, and
    /// the type checker for members and constructors.
    pub fn is_visible(
        &self,
        visibility: Visibility,
        owner: Option<SymbolId>,
        class: Option<SymbolId>,
        from: NamespaceId,
    ) -> bool {
        match visibility {
            Visibility::Public => true,
            Visibility::Internal => owner.and_then(|owner| self.namespace_of(owner)) == Some(from),
            Visibility::Private => class.is_some() && owner == class,
            Visibility::Protected => match (class, owner) {
                (Some(class), Some(owner)) => self.derives_from(class, owner),
                _ => false,
            },
        }
    }

    /// Is `class` the class `ancestor`, or derived from it? This is what
    /// `protected` asks, and what a `catch` asks of an exception. It
    /// follows base classes only: interfaces have no protected members.
    pub fn derives_from(&self, class: SymbolId, ancestor: SymbolId) -> bool {
        let mut current = Some(class);
        while let Some(id) = current {
            if id == ancestor {
                return true;
            }
            current = self.base_of(id);
        }
        false
    }

    /// The base class of a class. The built-in exception classes, such as
    /// `IndexError`, are library types with no `ClassInfo`; their base is
    /// `Error` (spec chapter 10).
    pub fn base_of(&self, class: SymbolId) -> Option<SymbolId> {
        match self.class_info(class) {
            Some(info) => info.base,
            None => {
                let symbol = self.symbol(class);
                let is_builtin_error = matches!(symbol.kind, SymbolKind::BuiltinType)
                    && crate::types::BuiltinError::from_name(&symbol.name).is_some();
                is_builtin_error.then(|| self.error_class())
            }
        }
    }

    /// The library's `Error`, the root of every exception class.
    pub fn error_class(&self) -> SymbolId {
        self.library["Error"]
    }

    /// Does `class` derive from `Error`, so its objects can be thrown?
    pub fn is_error_class(&self, class: SymbolId) -> bool {
        self.library
            .get("Error")
            .is_some_and(|&error| self.derives_from(class, error))
    }

    /// The member `name` of a class or interface: its own first, then its
    /// base class and that class's bases, then its interfaces. An abstract
    /// class may call a method its interface declares and it does not
    /// write itself, so interfaces count.
    ///
    /// It never loops: the checker breaks inheritance cycles (E0041)
    /// before anything looks members up.
    pub fn find_member(&self, class: SymbolId, name: &str) -> Option<SymbolId> {
        let info = self.class_info(class)?;
        if let Some(&member) = info.members.get(name) {
            return Some(member);
        }
        info.base
            .into_iter()
            .chain(info.interfaces.iter().copied())
            .find_map(|base| self.find_member(base, name))
    }
}

pub(crate) fn builtin(name: &str, kind: SymbolKind) -> Symbol {
    Symbol {
        name: name.to_string(),
        kind,
        visibility: Visibility::Public,
        site: None,
        parent: None,
    }
}

#[cfg(test)]
mod tests;
