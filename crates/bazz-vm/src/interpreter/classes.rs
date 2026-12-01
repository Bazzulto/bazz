//! Declarations while the program runs: where each function's code is,
//! how an object of each class is laid out, and the members that are not
//! plain variables (fields, properties, indexers, constructors, statics,
//! constants and enum values).
//!
//! Entry points: `prepare` (build the `Index` before the program starts),
//! `Interpreter::construct`, `Interpreter::read_member` and
//! `Interpreter::write_member`.
//!
//! # The layout of an object
//!
//! An object of a class is a row of slots, one per field (and per auto
//! property, whose value the compiler stores for you). The slots of the
//! base class come first, so a `Circle` starts with the `label` of
//! `Shape`, then adds its `radius`. A field is found by its symbol, which
//! the layout maps to a slot number: no name is looked up while the
//! program runs. The bytecode VM will use the same numbers as operands.

use std::collections::HashMap;

use bazz_check::symbols::{FileId, Program, SymbolId, SymbolKind};
use bazz_check::types::{BuiltinError, Number, Type, TypeId};
use bazz_check::ParsedFile;
use bazz_syntax::ast::{self, Item, Member, PropertyBody, StatementKind};
use bazz_syntax::span::Span;

use super::calls::{Body, Call};
use super::{Code, Common, Interpreter, Run};
use crate::object::Object;
use crate::value::Value;

/// A class or a struct, ready to make objects of.
pub(crate) struct ClassData<'a> {
    pub(crate) file: FileId,
    pub(crate) ast: &'a ast::Class,
    /// In source order: the position `Program::constructor_calls` gives.
    pub(crate) constructors: Vec<&'a ast::Constructor>,
    /// The symbol stored in each slot, the base class's slots first.
    pub(crate) slots: Vec<SymbolId>,
    pub(crate) slot_of: HashMap<SymbolId, usize>,
    /// The fields `ToString` shows, by name and slot, in layout order.
    pub(crate) shown: Vec<(String, usize)>,
}

/// Where everything is declared, by symbol.
#[derive(Default)]
pub(crate) struct Index<'a> {
    pub(crate) functions: HashMap<SymbolId, (FileId, &'a ast::Function)>,
    pub(crate) classes: HashMap<SymbolId, ClassData<'a>>,
    pub(crate) fields: HashMap<SymbolId, (FileId, &'a ast::Field)>,
    pub(crate) properties: HashMap<SymbolId, (FileId, &'a ast::Property)>,
    pub(crate) indexers: HashMap<SymbolId, (FileId, &'a ast::Indexer)>,
    pub(crate) constants: HashMap<SymbolId, (FileId, &'a ast::Const)>,
    /// The values of each enum, in order.
    pub(crate) enums: HashMap<SymbolId, Vec<SymbolId>>,
    pub(crate) enum_values: HashMap<SymbolId, (FileId, &'a ast::EnumValue)>,
    /// The type a declared or library type name stands for, for `typeof`.
    pub(crate) named_types: HashMap<SymbolId, TypeId>,
}

/// Builds the index, and interns every type the interpreter will name.
pub(crate) fn prepare<'a>(program: &mut Program, files: &'a [ParsedFile]) -> (Index<'a>, Common) {
    let mut index = Index::default();
    let mut classes = Vec::new();
    for (file, parsed) in files.iter().enumerate() {
        let symbol = |span: Span| program.resolutions.get(&(file, span)).copied();
        for item in &parsed.ast.items {
            match item {
                Item::Function(function) => {
                    if let Some(id) = symbol(function.name) {
                        index.functions.insert(id, (file, function));
                    }
                }
                Item::Class(class) => {
                    let Some(id) = symbol(class.name) else {
                        continue;
                    };
                    classes.push((id, file, class));
                    for member in &class.members {
                        match member {
                            Member::Method(method) => {
                                if let Some(m) = symbol(method.name) {
                                    index.functions.insert(m, (file, method));
                                }
                            }
                            Member::Field(field) => {
                                if let Some(f) = symbol(field.name) {
                                    index.fields.insert(f, (file, field));
                                }
                            }
                            Member::Property(property) => {
                                if let Some(p) = symbol(property.name) {
                                    index.properties.insert(p, (file, property));
                                }
                            }
                            Member::Indexer(indexer) => {
                                if let Some(i) = symbol(indexer.keyword) {
                                    index.indexers.insert(i, (file, indexer));
                                }
                            }
                            Member::Const(constant) => {
                                if let Some(c) = symbol(constant.name) {
                                    index.constants.insert(c, (file, constant));
                                }
                            }
                            Member::Constructor(_) => {}
                        }
                    }
                }
                Item::Interface(interface) => {
                    for property in &interface.properties {
                        if let Some(p) = symbol(property.name) {
                            index.properties.insert(p, (file, property));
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
                            index.enum_values.insert(v, (file, value));
                        }
                    }
                    index.enums.insert(id, values);
                    for method in &declaration.methods {
                        if let Some(m) = symbol(method.name) {
                            index.functions.insert(m, (file, method));
                        }
                    }
                }
                Item::Statement(statement) => {
                    if let StatementKind::Const(constant) = &statement.kind {
                        if let Some(c) = symbol(constant.name) {
                            index.constants.insert(c, (file, constant));
                        }
                    }
                }
            }
        }
    }
    for &(id, file, class) in &classes {
        let data = layout(program, &classes, id, file, class);
        index.classes.insert(id, data);
    }
    let common = intern_types(program, &mut index);
    (index, common)
}

/// The layout of one class: its base's slots, then its own fields and
/// auto properties. It is worked out from scratch for each class, which
/// costs a little at start-up and keeps the code free of ordering rules.
fn layout<'a>(
    program: &Program,
    classes: &[(SymbolId, FileId, &'a ast::Class)],
    id: SymbolId,
    file: FileId,
    class: &'a ast::Class,
) -> ClassData<'a> {
    let base = program.class_info(id).and_then(|info| info.base);
    let mut data = match base.and_then(|base| classes.iter().find(|(c, _, _)| *c == base)) {
        Some(&(base, base_file, base_class)) => {
            let inherited = layout(program, classes, base, base_file, base_class);
            ClassData {
                constructors: Vec::new(),
                file,
                ast: class,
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
                file,
                ast: class,
                constructors: Vec::new(),
                slots,
                slot_of,
                shown: Vec::new(),
            }
        }
    };
    for member in &class.members {
        let symbol = |span: Span| program.resolutions.get(&(file, span)).copied();
        let (slot, shown) = match member {
            Member::Field(field) if !field.is_static => (symbol(field.name), true),
            Member::Property(property) if !property.is_static && is_auto(&property.body) => {
                (symbol(property.name), false)
            }
            Member::Constructor(constructor) => {
                data.constructors.push(constructor);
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

/// Interns the types the interpreter names itself, and the type of every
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

impl<'a> Interpreter<'a> {
    /// The class of an object, when the value is one.
    pub(crate) fn class_of(&self, value: Value) -> Option<SymbolId> {
        match self.heap.get(value.handle()?) {
            Object::Instance { class, .. } => Some(*class),
            _ => None,
        }
    }

    pub(crate) fn is_static(&self, member: SymbolId) -> bool {
        if let Some((_, field)) = self.index.fields.get(&member) {
            return field.is_static;
        }
        if let Some((_, property)) = self.index.properties.get(&member) {
            return property.is_static;
        }
        if let Some((_, function)) = self.index.functions.get(&member) {
            return function.is_static;
        }
        matches!(
            self.program.symbol(member).kind,
            SymbolKind::Const | SymbolKind::EnumValue | SymbolKind::Function
        )
    }

    /// The member `name` of a class, found from the class up through its
    /// bases: what a call on an object of that class means.
    pub(crate) fn find_member(&self, class: SymbolId, name: &str) -> Option<SymbolId> {
        self.program.find_member(class, name)
    }

    // ----- Making objects -----

    /// `new C(arguments)`: a new object of `class`, typed `ty`, built by
    /// the constructor at `constructor`. Returns the object, and the Error
    /// of a constructor that failed (or `null`).
    pub(crate) fn construct(
        &mut self,
        class: SymbolId,
        ty: TypeId,
        constructor: Option<usize>,
        arguments: Vec<Value>,
    ) -> Run<(Value, Value)> {
        let object = self.blank_object(class, ty)?;
        let error = self.run_constructor(class, constructor, object, arguments)?;
        Ok((object, error))
    }

    /// A new object of `class` whose slots are all unset: construction
    /// fills them (`run_constructor`).
    pub(crate) fn blank_object(&mut self, class: SymbolId, ty: TypeId) -> Run<Value> {
        let slots = self.index.classes[&class].slots.len();
        Ok(self.allocate(Object::Instance {
            class,
            ty,
            fields: vec![Value::Unset; slots],
        }))
    }

    /// Gives the fields `class` declares itself their initial values, in
    /// source order.
    pub(crate) fn initialize_fields(&mut self, class: SymbolId, object: Value) -> Run<()> {
        let Some(data) = self.index.classes.get(&class) else {
            return Ok(());
        };
        let (file, members) = (data.file, &data.ast.members);
        for member in members {
            if let Member::Field(field) = member {
                if let (false, Some(value)) = (field.is_static, &field.value) {
                    let symbol = self.program.resolutions[&(file, field.name)];
                    let value = self.call_body(Call {
                        code: Code::Value(symbol),
                        file,
                        class: Some(class),
                        parent: self.globals,
                        this: Some(object),
                        arguments: Vec::new(),
                        types: Vec::new(),
                        body: Body::Expression(value),
                        result: self.program.symbol_types.get(&symbol).copied(),
                    })?;
                    self.set_field(object, symbol, value);
                }
            }
        }
        Ok(())
    }

    /// Runs constructor number `constructor` of `class` on `object`, and
    /// gives back its Error, or `null`. The order is spec chapter 6, "The
    /// order of construction": the base class completely first (its own
    /// initial values and constructor, and so on up), then the initial
    /// values of `class`'s fields, then the body of its constructor. When
    /// the body calls `base(...)`, that call runs the first part, and the
    /// initial values come right after it (`invoke`).
    pub(crate) fn run_constructor(
        &mut self,
        class: SymbolId,
        constructor: Option<usize>,
        object: Value,
        arguments: Vec<Value>,
    ) -> Run<Value> {
        let data = &self.index.classes[&class];
        let file = data.file;
        let base = self.program.class_info(class).and_then(|info| info.base);
        let chosen = match constructor {
            Some(position) => data.constructors.get(position).copied(),
            // An object initializer, or a base constructor that runs by
            // itself: the one that takes nothing.
            None => data
                .constructors
                .iter()
                .copied()
                .find(|constructor| constructor.parameters.is_empty()),
        };
        let calls_base = chosen.is_some_and(|constructor| calls_base(&constructor.body));
        if !calls_base {
            if let Some(base) = base.filter(|base| self.index.classes.contains_key(base)) {
                let error = self.run_constructor(base, None, object, Vec::new())?;
                if !matches!(error, Value::Null) {
                    return Ok(error);
                }
            }
            self.initialize_fields(class, object)?;
        }
        let Some(constructor) = chosen else {
            return Ok(Value::Null);
        };
        let parameters = self.parameter_symbols(file, &constructor.parameters);
        // A constructor that can fail gives back its Error, or `null`.
        let result = constructor.result.as_ref().map(|_| self.common.error);
        let bindings = self.bind(parameters, arguments);
        self.call_body(Call {
            code: Code::Constructor(class),
            file,
            class: Some(class),
            parent: self.globals,
            this: Some(object),
            arguments: bindings,
            types: Vec::new(),
            body: Body::Block(&constructor.body),
            result,
        })
    }

    /// Where the arguments of constructor `constructor` of `class` that a
    /// `params` parameter collects start, and the List type they make.
    pub(crate) fn constructor_params(
        &self,
        class: SymbolId,
        constructor: Option<usize>,
    ) -> Option<(usize, TypeId)> {
        let data = self.index.classes.get(&class)?;
        let constructor = data.constructors.get(constructor?)?;
        let last = constructor.parameters.last()?;
        last.params?;
        let ty = self.program.written_types[&(data.file, last.ty.as_ref()?.span)];
        Some((constructor.parameters.len() - 1, ty))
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
        let (file, declaration) = self.index.fields[&field];
        let Some(value) = &declaration.value else {
            return Ok(Value::Null);
        };
        let class = self.program.symbol(field).parent;
        let value = self.call_body(Call {
            code: Code::Value(field),
            file,
            class,
            parent: self.globals,
            this: None,
            arguments: Vec::new(),
            types: Vec::new(),
            body: Body::Expression(value),
            result: self.program.symbol_types.get(&field).copied(),
        })?;
        self.statics.insert(field, value);
        Ok(value)
    }

    /// A top-level or class constant, computed once.
    pub(crate) fn constant(&mut self, constant: SymbolId) -> Run<Value> {
        if let Some(&value) = self.statics.get(&constant) {
            return Ok(value);
        }
        let Some(&(file, declaration)) = self.index.constants.get(&constant) else {
            // A constant declared in a block is a variable of that block.
            return Ok(self.variable(constant).unwrap_or(Value::Null));
        };
        let class = self.program.symbol(constant).parent;
        let class = class.filter(|class| self.index.classes.contains_key(class));
        let value = self.call_body(Call {
            code: Code::Value(constant),
            file,
            class,
            parent: self.globals,
            this: None,
            arguments: Vec::new(),
            types: Vec::new(),
            body: Body::Expression(&declaration.value),
            result: self.program.symbol_types.get(&constant).copied(),
        })?;
        self.statics.insert(constant, value);
        Ok(value)
    }

    // ----- Members by symbol -----

    /// `receiver.member`, for a member the checker resolved: a field, a
    /// property, or a method taken as a value.
    pub(crate) fn read_member(&mut self, receiver: Value, member: SymbolId) -> Run<Value> {
        match self.program.symbol(member).kind {
            SymbolKind::Field if self.is_static(member) => self.static_field(member),
            SymbolKind::Field => self.field(receiver, member),
            SymbolKind::Property => {
                let member = self.dispatch(receiver, member);
                self.get_property(Some(receiver), member)
            }
            SymbolKind::Method => Ok(self.allocate(Object::Bound {
                receiver,
                method: member,
            })),
            SymbolKind::Const => self.constant(member),
            SymbolKind::EnumValue => Ok(Value::Enum(member)),
            _ => unreachable!("a member of an object"),
        }
    }

    pub(crate) fn write_member(
        &mut self,
        receiver: Option<Value>,
        member: SymbolId,
        value: Value,
    ) -> Run<()> {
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
                Ok(())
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

    pub(crate) fn get_property(&mut self, this: Option<Value>, property: SymbolId) -> Run<Value> {
        let Some(&(file, declaration)) = self.index.properties.get(&property) else {
            unreachable!("a property of the program")
        };
        let ty = self.program.symbol_types.get(&property).copied();
        let class = self.program.symbol(property).parent;
        let body = match &declaration.body {
            PropertyBody::Expression(value) => Body::Expression(value),
            PropertyBody::Accessors { get, .. } => {
                match get.as_ref().and_then(|get| get.body.as_ref()) {
                    Some(block) => Body::Block(block),
                    None => return self.auto_property(this, property),
                }
            }
        };
        self.call_body(Call {
            code: Code::Getter(property),
            file,
            class,
            parent: self.globals,
            this,
            arguments: Vec::new(),
            types: Vec::new(),
            body,
            result: ty,
        })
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
    ) -> Run<()> {
        let (file, declaration) = self.index.properties[&property];
        // An auto property, `{ get; set; }`, or `{ get; }` set by its
        // constructor: the value goes in its slot.
        let block = match &declaration.body {
            PropertyBody::Accessors { set: Some(set), .. } => {
                set.body.as_ref().map(|block| (set, block))
            }
            PropertyBody::Accessors { set: None, .. } => None,
            PropertyBody::Expression(_) => {
                unreachable!("the checker allows assignments to a property with `set` only")
            }
        };
        let Some((set, block)) = block else {
            match this {
                Some(this) => self.set_field(this, property, value),
                None => {
                    self.statics.insert(property, value);
                }
            }
            return Ok(());
        };
        let parameter = self.program.resolutions[&(file, set.keyword)];
        let class = self.program.symbol(property).parent;
        self.call_body(Call {
            code: Code::Setter(property),
            file,
            class,
            parent: self.globals,
            this,
            arguments: vec![(parameter, value)],
            types: Vec::new(),
            body: Body::Block(block),
            result: None,
        })?;
        Ok(())
    }

    /// `object[index]` on an object whose class declares an indexer.
    pub(crate) fn get_indexer(&mut self, object: Value, index: Value) -> Run<Value> {
        let class = self.class_of(object).expect("an object with an indexer");
        let indexer = self.find_member(class, "this").expect("an indexer");
        let (file, declaration) = self.index.indexers[&indexer];
        let parameter = self.program.resolutions[&(file, declaration.parameter.name)];
        let body = match &declaration.body {
            PropertyBody::Expression(value) => Body::Expression(value),
            PropertyBody::Accessors { get, .. } => Body::Block(
                get.as_ref()
                    .and_then(|get| get.body.as_ref())
                    .expect("an indexer's get has a body"),
            ),
        };
        let ty = self.program.symbol_types.get(&indexer).copied();
        let class = self.program.symbol(indexer).parent;
        self.call_body(Call {
            code: Code::Getter(indexer),
            file,
            class,
            parent: self.globals,
            this: Some(object),
            arguments: vec![(parameter, index)],
            types: Vec::new(),
            body,
            result: ty,
        })
    }

    pub(crate) fn set_indexer(&mut self, object: Value, index: Value, value: Value) -> Run<()> {
        let class = self.class_of(object).expect("an object with an indexer");
        let indexer = self.find_member(class, "this").expect("an indexer");
        let (file, declaration) = self.index.indexers[&indexer];
        let PropertyBody::Accessors { set: Some(set), .. } = &declaration.body else {
            unreachable!("the checker allows assignments to an indexer with `set` only")
        };
        let block = set.body.as_ref().expect("an indexer's set has a body");
        let index_parameter = self.program.resolutions[&(file, declaration.parameter.name)];
        let value_parameter = self.program.resolutions[&(file, set.keyword)];
        let value = self.store(value, self.program.symbol_types.get(&indexer).copied());
        let class = self.program.symbol(indexer).parent;
        self.call_body(Call {
            code: Code::Setter(indexer),
            file,
            class,
            parent: self.globals,
            this: Some(object),
            arguments: vec![(index_parameter, index), (value_parameter, value)],
            types: Vec::new(),
            body: Body::Block(block),
            result: None,
        })?;
        Ok(())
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
            let (file, declaration) = self.index.enum_values[&id];
            let number = match &declaration.value {
                Some(written) => match self.call_body(Call {
                    code: Code::Value(id),
                    file,
                    class: None,
                    parent: self.globals,
                    this: None,
                    arguments: Vec::new(),
                    types: Vec::new(),
                    body: Body::Expression(written),
                    result: None,
                })? {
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
