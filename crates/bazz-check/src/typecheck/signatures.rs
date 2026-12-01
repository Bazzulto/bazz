//! The types of declarations, read before any body is checked: the
//! signature of every function, method and constructor, the type of every
//! field and parameter, what each class derives from (with its type
//! arguments), and the `where` constraints.
//!
//! Entry point: `collect`, which returns the `Tables` the rest of phase C
//! reads, and fills `Program::signatures` and `Program::symbol_types`.
//!
//! Why first? A body may call a function declared further down, or in
//! another file. Its signature is all the call needs, and it is written
//! out in full (spec chapter 3: signatures are never inferred), so every
//! signature can be read before a single body is.

use std::collections::{HashMap, HashSet};

use bazz_syntax::ast::{self, Item, Member, StatementKind};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::symbols::{FileId, SymbolId, Visibility};
use crate::types::{Signature, Type, TypeId};
use crate::{Context, ParsedFile};

/// What phase C knows about declarations, beyond what `Program` keeps.
#[derive(Default)]
pub(crate) struct Tables<'a> {
    pub(crate) classes: HashMap<SymbolId, (FileId, &'a ast::Class)>,
    pub(crate) interfaces: HashMap<SymbolId, (FileId, &'a ast::Interface)>,
    /// Functions, methods and interface methods.
    pub(crate) functions: HashMap<SymbolId, (FileId, &'a ast::Function)>,
    pub(crate) fields: HashMap<SymbolId, &'a ast::Field>,
    /// Properties of classes, structs and interfaces.
    pub(crate) properties: HashMap<SymbolId, &'a ast::Property>,
    /// Indexers, by their symbol (the member `this` of their class).
    pub(crate) indexers: HashMap<SymbolId, &'a ast::Indexer>,
    pub(crate) enums: HashMap<SymbolId, (FileId, &'a ast::Enum)>,
    /// Top-level and class constants; constants in blocks are checked
    /// where they are.
    pub(crate) constants: HashMap<SymbolId, (FileId, &'a ast::Const)>,
    /// The constants being checked right now, to catch `const A = B` and
    /// `const B = A`.
    pub(crate) constants_in_progress: HashSet<SymbolId>,
    /// The constructors of each class that declares any, by class, in
    /// source order.
    pub(crate) constructors: HashMap<SymbolId, Vec<Constructor>>,
    /// The bases of each class and interface, with their type arguments
    /// written in terms of its own type parameters: `IComparable<T>`.
    pub(crate) supertypes: HashMap<SymbolId, Vec<TypeId>>,
    /// The interfaces each type parameter must implement (`where`).
    pub(crate) constraints: HashMap<SymbolId, Vec<TypeId>>,
    /// The values of results taken apart, and the Error that guards each
    /// (E0037, `narrowing`).
    pub(crate) guards: HashMap<SymbolId, Guard>,
    /// Variables that may change behind the checker's back: assigned in a
    /// lambda, or, for a variable of the script, in a declaration. A check
    /// for `null` says nothing lasting about them (`narrowing`).
    pub(crate) unstable: HashSet<SymbolId>,
}

/// A constructor: what `new C(...)` takes, and whether it can fail.
#[derive(Clone)]
pub(crate) struct Constructor {
    pub(crate) parameters: Vec<TypeId>,
    pub(crate) fallible: bool,
    /// Marked `throws` (spec chapter 10).
    pub(crate) throws: bool,
    /// The last parameter is `params`.
    pub(crate) params: bool,
    pub(crate) visibility: Visibility,
    /// Where it is written, for messages.
    pub(crate) span: Span,
}

/// A value taken from a result, `q` in `var q, err = Divide(1, 0)`: it
/// means something only where `err` is known to be `null`.
#[derive(Clone)]
pub(crate) struct Guard {
    /// `err`; `None` when the Error was skipped with `_`.
    pub(crate) error: Option<SymbolId>,
    /// What may have failed, for the message: `Divide`.
    pub(crate) origin: String,
    /// Another way to take the value, for the help line, when there is a
    /// simple one: `Divide(1, 0).OrElse(0)`.
    pub(crate) fallback: Option<String>,
}

pub(crate) fn collect<'a>(files: &'a [ParsedFile], context: &mut Context) -> Tables<'a> {
    let mut reader = Reader {
        context,
        tables: Tables::default(),
        file: 0,
    };
    for (file, parsed) in files.iter().enumerate() {
        reader.file = file;
        for item in &parsed.ast.items {
            match item {
                Item::Function(function) => reader.function(function),
                Item::Class(class) => reader.class(class),
                Item::Interface(interface) => reader.interface(interface),
                Item::Enum(declaration) => reader.enumeration(declaration),
                Item::Statement(ast::Statement {
                    kind: StatementKind::Const(constant),
                    ..
                }) => reader.constant(constant),
                Item::Statement(_) => {}
            }
        }
    }
    reader.tables.unstable = super::unstable::unstable_variables(files, reader.context);
    reader.tables
}

struct Reader<'a, 'c> {
    context: &'c mut Context,
    tables: Tables<'a>,
    file: FileId,
}

impl<'a> Reader<'a, '_> {
    fn symbol(&self, span: Span) -> Option<SymbolId> {
        self.context
            .program
            .resolutions
            .get(&(self.file, span))
            .copied()
    }

    fn written(&mut self, ty: &ast::Type) -> TypeId {
        match self
            .context
            .program
            .written_types
            .get(&(self.file, ty.span))
        {
            Some(&id) => id,
            None => self.context.program.types.intern(Type::Unknown),
        }
    }

    /// The parameter types, each also stored as the type of its symbol.
    fn parameters(&mut self, parameters: &[ast::Parameter]) -> Vec<TypeId> {
        let mut types = Vec::new();
        for parameter in parameters {
            let ty = match &parameter.ty {
                Some(ty) => self.written(ty),
                None => self.context.program.types.intern(Type::Unknown),
            };
            if let Some(symbol) = self.symbol(parameter.name) {
                self.context.program.symbol_types.insert(symbol, ty);
            }
            types.push(ty);
        }
        types
    }

    fn function(&mut self, function: &'a ast::Function) {
        let Some(symbol) = self.symbol(function.name) else {
            return;
        };
        self.tables.functions.insert(symbol, (self.file, function));
        let type_parameters = function
            .type_parameters
            .iter()
            .filter_map(|&span| self.symbol(span))
            .collect();
        let parameters = self.parameters(&function.parameters);
        let result = match &function.result {
            Some(ty) => {
                let written = self.written(ty);
                self.context.program.types.result(written)
            }
            None => self.context.program.types.intern(Type::Nothing),
        };
        self.constraints(&function.constraints);
        let params = self.params(&function.parameters, &parameters);
        let signature = Signature {
            type_parameters,
            parameters,
            result,
            params,
            throws: function.throws.is_some(),
        };
        self.context.program.signatures.insert(symbol, signature);
    }

    /// Whether the last parameter is `params`. Its type must be a List,
    /// which it fills with the arguments left over (E0043 otherwise). The
    /// parser already reported `params` anywhere but last.
    fn params(&mut self, parameters: &[ast::Parameter], types: &[TypeId]) -> bool {
        let (Some(last), Some(&ty)) = (parameters.last(), types.last()) else {
            return false;
        };
        let Some(span) = last.params else {
            return false;
        };
        let types = &self.context.program.types;
        if !matches!(types.get(ty), Type::List(_) | Type::Unknown) {
            let shown = types.display(ty, &self.context.program);
            let written = last.ty.as_ref().map_or(span, |ty| ty.span);
            self.context.report(
                self.file,
                Diagnostic::error(
                    "E0043",
                    format!(
                        "a `params` parameter must be a List, and this is {}",
                        super::report::a(&shown)
                    ),
                    written,
                    "`params` collects the arguments left over into a List",
                )
                .with_help(format!("write `List<{shown}>`")),
            );
        }
        true
    }

    fn constraints(&mut self, constraints: &[ast::Constraint]) {
        for constraint in constraints {
            let Some(parameter) = self.symbol(constraint.parameter) else {
                continue;
            };
            let interfaces: Vec<TypeId> = constraint
                .interfaces
                .iter()
                .map(|ty| self.written(ty))
                .collect();
            self.tables
                .constraints
                .entry(parameter)
                .or_default()
                .extend(interfaces);
        }
    }

    /// The bases phase B accepted: the base class and the interfaces, with
    /// their type arguments. A base that was an error is left out.
    fn supertypes(&mut self, owner: SymbolId, bases: &[ast::Type]) {
        let info = self.context.program.class_info(owner).expect("a class");
        let accepted: Vec<SymbolId> = info
            .base
            .into_iter()
            .chain(info.interfaces.clone())
            .collect();
        let mut supertypes = Vec::new();
        for base in bases {
            let ty = self.written(base);
            let program = &self.context.program;
            let symbol = match program.types.get(ty) {
                Type::Class { symbol, .. } | Type::Interface { symbol, .. } => Some(*symbol),
                // `Error` and its built-in classes, as a base class.
                Type::Error => Some(program.error_class()),
                Type::BuiltinError(class) => Some(program.library[class.name()]),
                _ => None,
            };
            if symbol.is_some_and(|symbol| accepted.contains(&symbol)) && !supertypes.contains(&ty)
            {
                supertypes.push(ty);
            }
        }
        self.tables.supertypes.insert(owner, supertypes);
    }

    fn class(&mut self, class: &'a ast::Class) {
        let Some(owner) = self.symbol(class.name) else {
            return;
        };
        self.tables.classes.insert(owner, (self.file, class));
        self.supertypes(owner, &class.bases);
        self.constraints(&class.constraints);
        for member in &class.members {
            match member {
                Member::Field(field) => {
                    let ty = self.written(&field.ty);
                    if let Some(symbol) = self.symbol(field.name) {
                        self.context.program.symbol_types.insert(symbol, ty);
                        self.tables.fields.insert(symbol, field);
                    }
                }
                Member::Method(method) => self.function(method),
                Member::Const(constant) => self.constant(constant),
                Member::Constructor(constructor) => {
                    let parameters = self.parameters(&constructor.parameters);
                    let params = self.params(&constructor.parameters, &parameters);
                    let visibility = match constructor.visibility.map(|written| written.kind) {
                        None | Some(ast::VisibilityKind::Private) => Visibility::Private,
                        Some(ast::VisibilityKind::Protected) => Visibility::Protected,
                        Some(ast::VisibilityKind::Internal) => Visibility::Internal,
                        Some(ast::VisibilityKind::Public) => Visibility::Public,
                    };
                    self.tables
                        .constructors
                        .entry(owner)
                        .or_default()
                        .push(Constructor {
                            parameters,
                            fallible: constructor.result.is_some(),
                            throws: constructor.throws.is_some(),
                            params,
                            visibility,
                            span: constructor.span,
                        });
                }
                Member::Property(property) => self.property(property),
                Member::Indexer(indexer) => {
                    let ty = self.written(&indexer.ty);
                    self.parameters(std::slice::from_ref(&indexer.parameter));
                    if let Some(symbol) = self.symbol(indexer.keyword) {
                        self.context.program.symbol_types.insert(symbol, ty);
                        self.tables.indexers.insert(symbol, indexer);
                    }
                    self.setter_value(&indexer.body, ty);
                }
            }
        }
    }

    fn interface(&mut self, interface: &'a ast::Interface) {
        let Some(owner) = self.symbol(interface.name) else {
            return;
        };
        self.tables.interfaces.insert(owner, (self.file, interface));
        self.supertypes(owner, &interface.bases);
        self.constraints(&interface.constraints);
        for method in &interface.methods {
            self.function(method);
        }
        for property in &interface.properties {
            self.property(property);
        }
    }

    /// A property: its type is the type of its symbol, as for a field.
    fn property(&mut self, property: &'a ast::Property) {
        let ty = self.written(&property.ty);
        if let Some(symbol) = self.symbol(property.name) {
            self.context.program.symbol_types.insert(symbol, ty);
            self.tables.properties.insert(symbol, property);
        }
        self.setter_value(&property.body, ty);
    }

    /// `value` in a `set` has the type of its property or indexer. Phase B
    /// recorded its symbol at the word `set`.
    fn setter_value(&mut self, body: &ast::PropertyBody, ty: TypeId) {
        let ast::PropertyBody::Accessors { set: Some(set), .. } = body else {
            return;
        };
        if let Some(value) = self.symbol(set.keyword) {
            self.context.program.symbol_types.insert(value, ty);
        }
    }

    /// An enum: each value has the type of the enum, and its methods have
    /// signatures like any method.
    fn enumeration(&mut self, declaration: &'a ast::Enum) {
        let Some(owner) = self.symbol(declaration.name) else {
            return;
        };
        self.tables.enums.insert(owner, (self.file, declaration));
        let ty = self.context.program.types.intern(Type::Enum(owner));
        for value in &declaration.values {
            if let Some(symbol) = self.symbol(value.name) {
                self.context.program.symbol_types.insert(symbol, ty);
            }
        }
        for method in &declaration.methods {
            self.function(method);
        }
    }

    fn constant(&mut self, constant: &'a ast::Const) {
        if let Some(symbol) = self.symbol(constant.name) {
            self.tables.constants.insert(symbol, (self.file, constant));
        }
    }
}
