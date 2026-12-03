//! Declarations while the program runs: where each function's code is,
//! how an object of each class is laid out, and the members that are not
//! plain variables (fields, properties, indexers, constructors, statics,
//! constants and enum values).
//!
//! Entry points: `prepare` (build the `Index` before the program starts),
//! `Machine::construct`, `Machine::read_member` and
//! `Machine::write_member`.
//!
//! # The layout of an object
//!
//! An object of a class is a row of slots, one per field (and per auto
//! property, whose value the compiler stores for you). The slots of the
//! base class come first, so a `Circle` starts with the `label` of
//! `Shape`, then adds its `radius`. A field is found by its symbol, which
//! the layout maps to a slot number: no name is looked up while the
//! program runs.
//!
//! The code of constructors, accessors and initial values is compiled like
//! any function (`compiler.rs`); this file decides when each one runs. It
//! does not run them itself: it gives the loop a `Call` to push (see
//! `calls.rs`, "One loop for every call").
//!
//! # Building an object, step by step
//!
//! `new Circle(2)` runs several pieces of code in a fixed order (spec
//! chapter 6, "The order of construction"): the base class completely
//! first, its initial values and its constructor, and so on up; then the
//! initial values of `Circle`'s own fields; then the body of its
//! constructor. `plan` writes that order down as a list of `Step`s before
//! any of it runs, and `Build` carries the list from one step's frame to
//! the next: when a frame of an initial value returns, its result goes in
//! its field and the next step starts (`built`). The object is the result
//! of the last step. So a constructor that builds another object of its
//! class, as a recursive structure does, takes frames, not Rust stack.

use std::collections::{HashMap, HashSet};

use bazz_check::symbols::{FileId, Program, SymbolId, SymbolKind};
use bazz_check::types::{BuiltinError, Number, Type, TypeId};
use bazz_check::ParsedFile;
use bazz_syntax::ast::{self, Item, Member, PropertyBody, StatementKind};
use bazz_syntax::span::Span;

use super::{After, Call, Common, Machine, Reply, Run};
use crate::heap::Handle;
use crate::object::Object;
use crate::value::Value;

/// A class or a struct, ready to make objects of.
#[derive(Debug, Default)]
pub(crate) struct ClassData {
    /// In source order: the position `Program::constructor_calls` gives.
    pub(crate) constructors: Vec<ConstructorData>,
    /// The symbol stored in each slot, the base class's slots first.
    pub(crate) slots: Vec<SymbolId>,
    pub(crate) slot_of: HashMap<SymbolId, usize>,
    /// The fields `ToString` shows, by name and slot, in layout order.
    pub(crate) shown: Vec<(String, usize)>,
    /// The fields this class declares itself, not `static`, that have an
    /// initial value, in source order.
    pub(crate) initialized: Vec<SymbolId>,
    /// The first base the class names, as it wrote it: `Box<Int>` or
    /// `Box<U>`, for the type arguments of `this` (`generics.rs`).
    pub(crate) written_base: Option<TypeId>,
}

/// What building an object needs to know about one constructor.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ConstructorData {
    pub(crate) takes_nothing: bool,
    /// Its body calls `base(...)` (`calls_base`).
    pub(crate) calls_base: bool,
    /// A last parameter marked `params`: its position, and the List type
    /// the arguments from there make.
    pub(crate) params: Option<(usize, TypeId)>,
}

/// What a function or method is, for the calls that reach it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FunctionData {
    pub(crate) is_static: bool,
    /// An abstract method, or one of an interface, has no body.
    pub(crate) has_body: bool,
    pub(crate) parameters: usize,
}

/// Where everything is declared, by symbol: the facts about declarations
/// that the compiler and the running program need, taken out of the
/// syntax tree once by `prepare`.
///
/// Why facts and not the syntax nodes themselves? A program loaded from a
/// bytecode file has no syntax tree (`bytecode_file.rs`): everything the
/// machine reads while it runs must be plain data it can write down.
#[derive(Debug, Default)]
pub(crate) struct Index {
    pub(crate) functions: HashMap<SymbolId, FunctionData>,
    pub(crate) classes: HashMap<SymbolId, ClassData>,
    /// Fields and properties, and whether each one is `static`.
    pub(crate) fields: HashMap<SymbolId, bool>,
    pub(crate) properties: HashMap<SymbolId, bool>,
    /// Top-level and class constants; a constant declared in a block is a
    /// variable of that block.
    pub(crate) constants: HashSet<SymbolId>,
    /// The values of each enum, in order.
    pub(crate) enums: HashMap<SymbolId, Vec<SymbolId>>,
    /// The type a declared or library type name stands for, for `typeof`.
    pub(crate) named_types: HashMap<SymbolId, TypeId>,
    /// The methods, properties and indexers of the library's classes: they
    /// have no body, and Rust runs them (`library.rs`, `native_member`).
    pub(crate) natives: HashSet<SymbolId>,
    /// The classes declared in the library's files, by name: their
    /// constructors, which have no body either, are Rust too.
    pub(crate) native_classes: HashMap<String, SymbolId>,
}

impl Index {
    /// Does `member` belong to its type rather than to each object?
    pub(crate) fn is_static(&self, program: &Program, member: SymbolId) -> bool {
        if let Some(&is_static) = self.fields.get(&member) {
            return is_static;
        }
        if let Some(&is_static) = self.properties.get(&member) {
            return is_static;
        }
        if let Some(function) = self.functions.get(&member) {
            return function.is_static;
        }
        matches!(
            program.symbol(member).kind,
            SymbolKind::Const | SymbolKind::EnumValue | SymbolKind::Function
        )
    }

    /// What a static `member` reached through `owner` runs. Most often
    /// `member` itself. A static method of an interface, reached through a
    /// type parameter (`T.Parse` with `T = Version`), runs the class's own
    /// (`Version.Parse`), or `None`: the library's, for a type of the
    /// library (`T = Int`).
    pub(crate) fn static_of(
        &self,
        program: &Program,
        owner: SymbolId,
        member: SymbolId,
    ) -> Option<SymbolId> {
        let is_interface =
            |symbol: SymbolId| matches!(program.symbol(symbol).kind, SymbolKind::Interface(_));
        let declared_by_interface = program.symbol(member).parent.is_some_and(is_interface);
        if !declared_by_interface || is_interface(owner) {
            return Some(member);
        }
        match self.classes.contains_key(&owner) {
            true => Some(self.find_in_class(program, owner, member)),
            false => None,
        }
    }

    /// The method, or property, of `class` or its nearest base class with
    /// the name and parameter types of `member`, and a body: what a call
    /// of `member` runs on that class. `member` itself when none has.
    pub(crate) fn find_in_class(
        &self,
        program: &Program,
        class: SymbolId,
        member: SymbolId,
    ) -> SymbolId {
        let name = &program.symbol(member).name;
        let is_property = matches!(program.symbol(member).kind, SymbolKind::Property);
        let wanted = program
            .signatures
            .get(&member)
            .map(|signature| &signature.parameters);
        let has_body = |symbol: &SymbolId| match is_property {
            true => self.properties.contains_key(symbol),
            // A method of a class of the library has no body, and Rust runs it.
            false => {
                self.natives.contains(symbol)
                    || self
                        .functions
                        .get(symbol)
                        .is_some_and(|function| function.has_body)
            }
        };
        let parameters = |symbol: &SymbolId| {
            program
                .signatures
                .get(symbol)
                .map(|signature| &signature.parameters)
        };
        let mut current = Some(class);
        while let Some(id) = current {
            let info = program.class_info(id);
            if let Some(&first) = info.and_then(|info| info.members.get(name)) {
                let overloads = program.overloads_of(first);
                let exact = overloads
                    .iter()
                    .find(|symbol| has_body(symbol) && parameters(symbol) == wanted);
                // A generic interface method, `CompareTo(other: T)`, is
                // implemented with the type filled in: same count suffices.
                let same_count = || {
                    overloads.iter().find(|symbol| {
                        has_body(symbol) && parameters(symbol).map(Vec::len) == wanted.map(Vec::len)
                    })
                };
                if let Some(&found) = exact.or_else(same_count) {
                    return found;
                }
            }
            current = info.and_then(|info| info.base);
        }
        member
    }
}

/// Builds the index, and interns every type the machine will name.
pub(crate) fn prepare(program: &mut Program, files: &[ParsedFile]) -> (Index, Common) {
    let mut index = Index::default();
    let mut classes = Vec::new();
    for (file, parsed) in files.iter().enumerate() {
        let symbol = |span: Span| program.resolutions.get(&(file, span)).copied();
        let function_data = |function: &ast::Function| FunctionData {
            is_static: function.is_static,
            has_body: function.body.is_some(),
            parameters: function.parameters.len(),
        };
        for item in &parsed.ast.items {
            match item {
                Item::Function(function) => {
                    if let Some(id) = symbol(function.name) {
                        index.functions.insert(id, function_data(function));
                    }
                }
                Item::Class(class) => {
                    let Some(id) = symbol(class.name) else {
                        continue;
                    };
                    classes.push((id, file, class));
                    if parsed.library {
                        index
                            .native_classes
                            .insert(program.symbol(id).name.clone(), id);
                    }
                    for member in &class.members {
                        match member {
                            Member::Method(method) => {
                                if let Some(m) = symbol(method.name) {
                                    index.functions.insert(m, function_data(method));
                                    if parsed.library {
                                        index.natives.insert(m);
                                    }
                                }
                            }
                            Member::Field(field) => {
                                if let Some(f) = symbol(field.name) {
                                    index.fields.insert(f, field.is_static);
                                }
                            }
                            Member::Property(property) => {
                                if let Some(p) = symbol(property.name) {
                                    index.properties.insert(p, property.is_static);
                                    if parsed.library {
                                        index.natives.insert(p);
                                    }
                                }
                            }
                            Member::Const(constant) => {
                                if let Some(c) = symbol(constant.name) {
                                    index.constants.insert(c);
                                }
                            }
                            Member::Indexer(indexer) => {
                                if let (true, Some(i)) = (parsed.library, symbol(indexer.keyword)) {
                                    index.natives.insert(i);
                                }
                            }
                            Member::Constructor(_) => {}
                        }
                    }
                }
                Item::Interface(interface) => {
                    for property in &interface.properties {
                        if let Some(p) = symbol(property.name) {
                            index.properties.insert(p, property.is_static);
                        }
                    }
                }
                Item::Enum(declaration) => {
                    let Some(id) = symbol(declaration.name) else {
                        continue;
                    };
                    let mut values = Vec::new();
                    for value in &declaration.values {
                        if let Some(v) = symbol(value.name) {
                            values.push(v);
                        }
                    }
                    index.enums.insert(id, values);
                    for method in &declaration.methods {
                        if let Some(m) = symbol(method.name) {
                            index.functions.insert(m, function_data(method));
                        }
                    }
                }
                Item::Statement(statement) => {
                    if let StatementKind::Const(constant) = &statement.kind {
                        if let Some(c) = symbol(constant.name) {
                            index.constants.insert(c);
                        }
                    }
                }
            }
        }
    }
    for &(id, file, class) in &classes {
        let data = layout(program, &index.native_classes, &classes, id, file, class);
        index.classes.insert(id, data);
    }
    let common = intern_types(program, &mut index);
    (index, common)
}

/// The layout of one class: its base's slots, then its own fields and
/// auto properties. It is worked out from scratch for each class, which
/// costs a little at start-up and keeps the code free of ordering rules.
fn layout(
    program: &Program,
    natives: &HashMap<String, SymbolId>,
    classes: &[(SymbolId, FileId, &ast::Class)],
    id: SymbolId,
    file: FileId,
    class: &ast::Class,
) -> ClassData {
    let base = program.class_info(id).and_then(|info| info.base);
    let mut data = match base.and_then(|base| classes.iter().find(|(c, _, _)| *c == base)) {
        Some(&(base, base_file, base_class)) => {
            let inherited = layout(program, natives, classes, base, base_file, base_class);
            ClassData {
                constructors: Vec::new(),
                initialized: Vec::new(),
                ..inherited
            }
        }
        None => {
            // A class derived from `Error`, or one of its built-in classes,
            // keeps what `Error` holds, its message and its inner Error, in
            // an `Object::Error` in a first slot of its own. The slot is
            // keyed by the symbol of `Error`, which no field has, and is
            // not shown. `base(message)` fills it (`invoke`).
            let mut slots = Vec::new();
            let mut slot_of = HashMap::new();
            if base.is_some_and(|base| program.is_error_class(base)) {
                slots.push(program.error_class());
                slot_of.insert(program.error_class(), 0);
            }
            ClassData {
                slots,
                slot_of,
                ..ClassData::default()
            }
        }
    };
    let written = |ty: Option<&ast::Type>| {
        ty.and_then(|ty| program.written_types.get(&(file, ty.span)).copied())
    };
    data.written_base = written(class.bases.first());
    for member in &class.members {
        let symbol = |span: Span| program.resolutions.get(&(file, span)).copied();
        let (slot, shown) = match member {
            Member::Field(field) if !field.is_static => {
                if field.value.is_some() {
                    data.initialized.extend(symbol(field.name));
                }
                (symbol(field.name), true)
            }
            // The properties of a library class are Rust's: nothing is stored.
            Member::Property(property)
                if !property.is_static
                    && is_auto(&property.body)
                    && natives.get(&program.symbol(id).name) != Some(&id) =>
            {
                (symbol(property.name), false)
            }
            Member::Constructor(constructor) => {
                let last = constructor.parameters.last();
                let params = last
                    .filter(|last| last.params.is_some())
                    .and_then(|last| written(last.ty.as_ref()))
                    .map(|ty| (constructor.parameters.len() - 1, ty));
                data.constructors.push(ConstructorData {
                    takes_nothing: constructor.parameters.is_empty(),
                    calls_base: calls_base(&constructor.body),
                    params,
                });
                (None, false)
            }
            _ => (None, false),
        };
        if let Some(slot) = slot {
            let position = data.slots.len();
            data.slots.push(slot);
            data.slot_of.insert(slot, position);
            if shown {
                data.shown
                    .push((program.symbol(slot).name.clone(), position));
            }
        }
    }
    data
}

/// An auto property, `{ get; set; }`: the compiler stores its value.
pub(crate) fn is_auto(body: &PropertyBody) -> bool {
    match body {
        PropertyBody::Accessors { get, set } => get
            .iter()
            .chain(set)
            .all(|accessor| accessor.body.is_none()),
        PropertyBody::Expression(_) => false,
    }
}

/// Interns the types the machine names itself, and the type of every
/// class, interface, enum and library type, for `typeof(Point)`.
fn intern_types(program: &mut Program, index: &mut Index) -> Common {
    let types = &mut program.types;
    let string = types.intern(Type::String);
    let common = Common {
        int: types.intern(Type::Int),
        float: types.intern(Type::Float),
        bool: types.intern(Type::Bool),
        char: types.intern(Type::Char),
        string,
        range: types.intern(Type::Range),
        error: types.intern(Type::Error),
        type_: types.intern(Type::Type),
        object: types.intern(Type::Object),
        null: types.intern(Type::Null),
        strings: types.intern(Type::List(string)),
    };
    for id in program.symbol_ids().collect::<Vec<_>>() {
        let symbol = program.symbol(id).clone();
        let ty = match &symbol.kind {
            SymbolKind::Class(info) | SymbolKind::Interface(info) => {
                let arguments = info
                    .type_parameters
                    .iter()
                    .map(|&parameter| program.types.intern(Type::Parameter(parameter)))
                    .collect();
                match symbol.kind {
                    SymbolKind::Interface(_) => Type::Interface {
                        symbol: id,
                        arguments,
                    },
                    _ => Type::Class {
                        symbol: id,
                        arguments,
                    },
                }
            }
            SymbolKind::Enum(_) => Type::Enum(id),
            SymbolKind::TypeParameter => Type::Parameter(id),
            SymbolKind::BuiltinType => match library_type(&symbol.name) {
                Some(ty) => ty,
                None => continue,
            },
            _ => continue,
        };
        let ty = program.types.intern(ty);
        index.named_types.insert(id, ty);
    }
    common
}

/// The type a library type name stands for; `None` for `List`, which needs
/// an argument, and for `Console` and `Debug`, which are not types of
/// values.
fn library_type(name: &str) -> Option<Type> {
    if let Some(class) = BuiltinError::from_name(name) {
        return Some(Type::BuiltinError(class));
    }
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
        _ => Type::Sized(Number::ALL.iter().find(|(_, spelled)| *spelled == name)?.0),
    })
}

/// An object being built, between two of its steps (see the top of this
/// file).
pub(crate) struct Build {
    object: Value,
    /// The field whose initial value the running step computes.
    field: Option<SymbolId>,
    /// The steps still to run, the next one last.
    steps: Vec<Step>,
    /// What the whole build gives: the object for `new`, `null` for
    /// `base(...)`, which is a call that gives nothing.
    gives: Value,
}

/// One piece of code that building an object runs.
enum Step {
    /// The initial value of this field.
    Initial(SymbolId),
    /// The body of a constructor, with its arguments.
    Body { unit: usize, arguments: Vec<Value> },
}

impl Build {
    pub(crate) fn trace(&self, found: &mut Vec<Handle>) {
        let arguments = self.steps.iter().flat_map(|step| match step {
            Step::Body { arguments, .. } => arguments.as_slice(),
            Step::Initial(_) => &[],
        });
        let values = [self.object, self.gives]
            .into_iter()
            .chain(arguments.copied());
        found.extend(values.filter_map(Value::handle));
    }
}

impl<'a> Machine<'a> {
    /// The class of an object, when the value is one.
    pub(crate) fn class_of(&self, value: Value) -> Option<SymbolId> {
        match self.heap.get(value.handle()?) {
            Object::Instance { class, .. } => Some(*class),
            _ => None,
        }
    }

    pub(crate) fn is_static(&self, member: SymbolId) -> bool {
        self.index.is_static(self.program, member)
    }

    /// The member `name` of a class, found from the class up through its
    /// bases: what a call on an object of that class means.
    pub(crate) fn find_member(&self, class: SymbolId, name: &str) -> Option<SymbolId> {
        self.program.find_member(class, name)
    }

    // ----- Making objects -----

    /// `new C(arguments)`: a new object of `class`, typed `ty`, built by
    /// the constructor at `constructor`.
    pub(crate) fn construct(
        &mut self,
        class: SymbolId,
        ty: TypeId,
        constructor: Option<usize>,
        arguments: Vec<Value>,
    ) -> Run<Reply> {
        let object = self.blank_object(class, ty);
        // A class of the library has no constructor body: Rust fills it.
        if self.is_native_class(class) {
            let name = Some(class);
            let at = self.at;
            // The object is rooted while Rust builds it.
            self.stack.push(object);
            let made = self.native(name, Some(object), "new", at, ty, arguments);
            let made = made.and_then(|reply| self.wait(reply));
            self.stack.pop();
            made?;
            return Ok(object.into());
        }
        let mut steps = Vec::new();
        self.plan(class, constructor, arguments, &mut steps);
        Ok(self.next_step(Build {
            object,
            field: None,
            steps,
            gives: object,
        }))
    }

    /// Is this a class of the library's declaration files?
    pub(crate) fn is_native_class(&self, class: SymbolId) -> bool {
        self.index
            .native_classes
            .get(&self.program.symbol(class).name)
            == Some(&class)
    }

    /// A new object of `class` whose slots are all unset: construction
    /// fills them.
    pub(crate) fn blank_object(&mut self, class: SymbolId, ty: TypeId) -> Value {
        let slots = self.index.classes[&class].slots.len();
        self.allocate(Object::Instance {
            class,
            ty,
            fields: vec![Value::Unset; slots],
        })
    }

    /// `base(arguments)` in a constructor of a class derived from `class`:
    /// the base is built completely, then the fields of the class whose
    /// constructor called it get their initial values (spec chapter 6).
    pub(crate) fn base_call(
        &mut self,
        class: SymbolId,
        constructor: Option<usize>,
        this: Value,
        arguments: Vec<Value>,
    ) -> Reply {
        // The steps are a stack: what runs last goes on first.
        let mut steps = Vec::new();
        if let Some(derived) = self.frame().class {
            self.initial_values(derived, &mut steps);
        }
        if self.index.classes.contains_key(&class) {
            self.plan(class, constructor, arguments, &mut steps);
        } else {
            // `base(message)` of a class derived from `Error` or one of its
            // built-in classes: the Error part gets its message.
            let message = self.string(arguments[0]).to_string();
            let error = self.allocate(Object::Error {
                class: None,
                message,
                inner: Value::Null,
            });
            self.set_field(this, self.program.error_class(), error);
        }
        self.next_step(Build {
            object: this,
            field: None,
            steps,
            gives: Value::Null,
        })
    }

    /// Writes down the steps that constructor number `constructor` of
    /// `class` runs, in the order of spec chapter 6, "The order of
    /// construction": the base class completely first (its own initial
    /// values and constructor, and so on up), then the initial values of
    /// `class`'s fields, then the body of its constructor. When the body
    /// calls `base(...)`, that call does the first two (`base_call`).
    /// `steps` is a stack: the step to run first goes on last.
    fn plan(
        &self,
        class: SymbolId,
        constructor: Option<usize>,
        arguments: Vec<Value>,
        steps: &mut Vec<Step>,
    ) {
        let data = &self.index.classes[&class];
        let chosen = match constructor {
            Some(position) => data.constructors.get(position).map(|_| position),
            // An object initializer, or a base constructor that runs by
            // itself: the one that takes nothing.
            None => data
                .constructors
                .iter()
                .position(|constructor| constructor.takes_nothing),
        };
        if let Some(position) = chosen {
            let unit = self.code.constructors[&(class, position)];
            steps.push(Step::Body { unit, arguments });
        }
        if chosen.is_some_and(|position| data.constructors[position].calls_base) {
            return;
        }
        self.initial_values(class, steps);
        let base = self.program.class_info(class).and_then(|info| info.base);
        if let Some(base) = base.filter(|base| self.index.classes.contains_key(base)) {
            self.plan(base, None, Vec::new(), steps);
        }
    }

    /// The steps that give the fields `class` declares itself their
    /// initial values, in source order (the first one runs first, so it
    /// goes on the stack of steps last).
    fn initial_values(&self, class: SymbolId, steps: &mut Vec<Step>) {
        let Some(data) = self.index.classes.get(&class) else {
            return;
        };
        steps.extend(
            data.initialized
                .iter()
                .rev()
                .map(|&field| Step::Initial(field)),
        );
    }

    /// The next step of a build: its frame to push, or, when no step is
    /// left, what the build gives.
    fn next_step(&self, mut build: Build) -> Reply {
        let this = Some(build.object);
        let (unit, arguments, field) = match build.steps.pop() {
            None => return Reply::Value(build.gives),
            Some(Step::Initial(field)) => (self.code.values[&field], Vec::new(), Some(field)),
            Some(Step::Body { unit, arguments }) => (unit, arguments, None),
        };
        build.field = field;
        Call::of(unit, this, arguments, After::Build(Box::new(build)))
    }

    /// A step of a build returned `value`: an initial value goes in its
    /// field, then the next step runs.
    pub(crate) fn built(&mut self, build: Build, value: Value) -> Reply {
        if let Some(field) = build.field {
            self.set_field(build.object, field, value);
        }
        self.next_step(build)
    }

    /// Where the arguments of constructor `constructor` of `class` that a
    /// `params` parameter collects start, and the List type they make.
    pub(crate) fn constructor_params(
        &self,
        class: SymbolId,
        constructor: Option<usize>,
    ) -> Option<(usize, TypeId)> {
        let data = self.index.classes.get(&class)?;
        data.constructors.get(constructor?)?.params
    }

    // ----- Fields -----

    /// The value of a field of `object`. A field read while the object is
    /// being built, before it is set, throws an `UnsetFieldError`.
    pub(crate) fn field(&self, object: Value, field: SymbolId) -> Run<Value> {
        let handle = object.handle().expect("an object");
        let value = match self.heap.get(handle) {
            Object::Instance { class, fields, .. } => {
                fields[self.index.classes[class].slot_of[&field]]
            }
            _ => unreachable!("a field of an object"),
        };
        match value {
            Value::Unset => {
                let name = &self.program.symbol(field).name;
                self.throw_fault(super::faults::unset_field(name), self.at)
            }
            _ => Ok(value),
        }
    }

    /// The `Object::Error` that holds the message and the inner Error of
    /// an Error value: the value itself, or the first slot of an object of
    /// a class derived from `Error` (`layout`). `None` for any other value,
    /// and for an object whose `base(message)` has not run yet.
    pub(crate) fn error_part(&self, value: Value) -> Option<crate::heap::Handle> {
        let handle = value.handle()?;
        match self.heap.get(handle) {
            Object::Error { .. } => Some(handle),
            Object::Instance { class, fields, .. } => {
                let error = self.program.error_class();
                let slot = *self.index.classes.get(class)?.slot_of.get(&error)?;
                fields[slot].handle()
            }
            _ => None,
        }
    }

    pub(crate) fn set_field(&mut self, object: Value, field: SymbolId, value: Value) {
        let handle = object.handle().expect("an object");
        let slot = match self.heap.get(handle) {
            Object::Instance { class, .. } => self.index.classes[class].slot_of[&field],
            _ => unreachable!("a field of an object"),
        };
        if let Object::Instance { fields, .. } = self.heap.get_mut(handle) {
            fields[slot] = value;
        }
    }

    /// A `static readonly` field: its initializer runs the first time it
    /// is read, and its value is kept (spec chapter 6, "static").
    pub(crate) fn static_field(&mut self, field: SymbolId) -> Run<Value> {
        if let Some(&value) = self.statics.get(&field) {
            return Ok(value);
        }
        let Some(&unit) = self.code.values.get(&field) else {
            return Ok(Value::Null);
        };
        let value = self.run_unit(unit, None, Vec::new())?;
        self.statics.insert(field, value);
        Ok(value)
    }

    /// A top-level or class constant, computed once.
    pub(crate) fn constant(&mut self, constant: SymbolId) -> Run<Value> {
        if let Some(&value) = self.statics.get(&constant) {
            return Ok(value);
        }
        // A constant declared in a block is a variable of that block, and
        // the compiler makes it one: only the others come here.
        let unit = self.code.values[&constant];
        let value = self.run_unit(unit, None, Vec::new())?;
        self.statics.insert(constant, value);
        Ok(value)
    }

    // ----- Members by symbol -----

    /// `receiver.member`, for a member the checker resolved: a field, a
    /// property (whose `get` runs in the loop), or a method taken as a
    /// value.
    pub(crate) fn read_member(&mut self, receiver: Value, member: SymbolId) -> Run<Reply> {
        let value = match self.program.symbol(member).kind {
            SymbolKind::Field if self.is_static(member) => self.static_field(member)?,
            SymbolKind::Field => self.field(receiver, member)?,
            SymbolKind::Property => {
                let member = self.dispatch(receiver, member);
                return self.get_property(Some(receiver), member);
            }
            SymbolKind::Method => self.allocate(Object::Bound {
                receiver,
                method: member,
            }),
            SymbolKind::Const => self.constant(member)?,
            SymbolKind::EnumValue => Value::Enum(member),
            _ => unreachable!("a member of an object"),
        };
        Ok(value.into())
    }

    /// `receiver.member = value`: a field, or a property, whose `set` runs
    /// in the loop. The reply's value means nothing: an assignment gives
    /// nothing.
    pub(crate) fn write_member(
        &mut self,
        receiver: Option<Value>,
        member: SymbolId,
        value: Value,
    ) -> Run<Reply> {
        // The member's type as the object sees it: `T` in a `Box<Float>`
        // is a Float, so an Int stored there becomes one.
        let declared = self.program.symbol_types.get(&member).copied();
        let declared = match (declared, receiver, self.program.symbol(member).parent) {
            (Some(ty), Some(receiver), Some(owner)) => {
                let map = self.class_type_arguments(receiver, owner);
                Some(self.substitute(self.concrete(ty), &map))
            }
            (ty, _, _) => ty.map(|ty| self.concrete(ty)),
        };
        let value = self.store(value, declared);
        match self.program.symbol(member).kind {
            SymbolKind::Field => {
                self.set_field(receiver.expect("an instance field"), member, value);
                Ok(Value::Null.into())
            }
            SymbolKind::Property => {
                let member = match receiver {
                    Some(receiver) => self.dispatch(receiver, member),
                    None => member,
                };
                self.set_property(receiver, member, value)
            }
            _ => unreachable!("the checker allows assignments to fields and properties only"),
        }
    }

    // ----- Properties and indexers -----

    pub(crate) fn get_property(&mut self, this: Option<Value>, property: SymbolId) -> Run<Reply> {
        if self.index.natives.contains(&property) {
            return self.native_member(property, this, Vec::new());
        }
        match self.code.getters.get(&property) {
            Some(&unit) => Ok(Call::of(unit, this, Vec::new(), After::Give)),
            None => self.auto_property(this, property).map(Reply::Value),
        }
    }

    fn auto_property(&self, this: Option<Value>, property: SymbolId) -> Run<Value> {
        match this {
            Some(this) => self.field(this, property),
            None => Ok(self.statics.get(&property).copied().unwrap_or(Value::Null)),
        }
    }

    pub(crate) fn set_property(
        &mut self,
        this: Option<Value>,
        property: SymbolId,
        value: Value,
    ) -> Run<Reply> {
        if self.index.natives.contains(&property) {
            return self.native_member(property, this, vec![value]);
        }
        Ok(self.set_program_property(this, property, value))
    }

    fn set_program_property(
        &mut self,
        this: Option<Value>,
        property: SymbolId,
        value: Value,
    ) -> Reply {
        // An auto property, `{ get; set; }`, or `{ get; }` set by its
        // constructor: the value goes in its slot.
        let Some(&unit) = self.code.setters.get(&property) else {
            match this {
                Some(this) => self.set_field(this, property, value),
                None => {
                    self.statics.insert(property, value);
                }
            }
            return Value::Null.into();
        };
        Call::of(unit, this, vec![value], After::Nothing)
    }

    /// `object[index]` on an object whose class declares an indexer.
    pub(crate) fn get_indexer(&mut self, object: Value, index: Value) -> Run<Reply> {
        let class = self.class_of(object).expect("an object with an indexer");
        let indexer = self.find_member(class, "this").expect("an indexer");
        if self.index.natives.contains(&indexer) {
            return self.native_member(indexer, Some(object), vec![index]);
        }
        let unit = self.code.getters[&indexer];
        Ok(Call::of(unit, Some(object), vec![index], After::Give))
    }

    pub(crate) fn set_indexer(&mut self, object: Value, index: Value, value: Value) -> Run<Reply> {
        let class = self.class_of(object).expect("an object with an indexer");
        let indexer = self.find_member(class, "this").expect("an indexer");
        if self.index.natives.contains(&indexer) {
            return self.native_member(indexer, Some(object), vec![index, value]);
        }
        let value = self.store(value, self.program.symbol_types.get(&indexer).copied());
        let unit = self.code.setters[&indexer];
        Ok(Call::of(
            unit,
            Some(object),
            vec![index, value],
            After::Nothing,
        ))
    }

    // ----- Enums -----

    /// The number behind an enum value: the one written, or the one after
    /// the value before it, starting at 0 (spec chapter 6, "Enums").
    pub(crate) fn enum_number(&mut self, value: SymbolId) -> Run<i64> {
        if let Some(Value::Int(number)) = self.statics.get(&value) {
            return Ok(*number);
        }
        let enumeration = self.program.symbol(value).parent.expect("an enum value");
        let values = self.index.enums[&enumeration].clone();
        let mut next = 0;
        for id in values {
            let number = match self.code.values.get(&id) {
                Some(&unit) => match self.run_unit(unit, None, Vec::new())? {
                    Value::Int(number) => number,
                    _ => next,
                },
                None => next,
            };
            self.statics.insert(id, Value::Int(number));
            if id == value {
                return Ok(number);
            }
            next = number + 1;
        }
        unreachable!("the value is one of its enum's")
    }

    /// `Color.FromInt(n)`: the first value with number `n`, or an Error.
    pub(crate) fn enum_from_int(
        &mut self,
        enumeration: SymbolId,
        number: i64,
    ) -> Run<Option<Value>> {
        for id in self.index.enums[&enumeration].clone() {
            if self.enum_number(id)? == number {
                return Ok(Some(Value::Enum(id)));
            }
        }
        Ok(None)
    }
}

/// Does a constructor body call `base(...)`? A constructor that does not
/// runs its base's constructor that takes nothing first, by itself.
fn calls_base(block: &ast::Block) -> bool {
    fn calls(expression: &ast::Expression) -> bool {
        match &expression.kind {
            ast::ExpressionKind::Call { callee, .. } => match &callee.kind {
                ast::ExpressionKind::Base => true,
                ast::ExpressionKind::Member { object, .. } => calls(object),
                _ => false,
            },
            _ => false,
        }
    }
    block
        .statements
        .iter()
        .any(|statement| match &statement.kind {
            StatementKind::Expression(expression) => calls(expression),
            StatementKind::Assign { value, .. } => calls(value),
            _ => false,
        })
}
