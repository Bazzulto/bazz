//! What the instructions do to values that is more than a line: members
//! whose meaning depends on the value, Lists, tuples and anonymous
//! objects, indexing, `new`, storing a value, and stepping a `for` loop.
//!
//! Entry points: `Machine::member`, `Machine::static_member`,
//! `Machine::index_value`, `Machine::store`, `Machine::new_object`,
//! `Machine::iteration_start` and `Machine::iteration_next`. Each is the
//! body of one instruction of `bytecode.rs`; `run.rs` calls them with the
//! operands it took from the stack. The ones that may run Bazz code (a
//! `get`, a `set`, a constructor) give a `Reply`, so that code runs in the
//! loop (`calls.rs`).

use bazz_check::symbols::{SymbolId, SymbolKind};
use bazz_check::types::{Type, TypeId};
use bazz_syntax::span::Span;

use super::bytecode::{MemberInfo, NewInfo, Owner, StoreAs};
use super::{Machine, Reply, Run};
use crate::object::Object;
use crate::value::Value;

impl<'a> Machine<'a> {
    // ----- Members -----

    /// `receiver.name`, not called (`Op::Member`). The checker resolved
    /// the member, but a library member and a field of an anonymous object
    /// have no symbol, so what it means is settled by the value.
    pub(crate) fn member(&mut self, receiver: Value, info: &MemberInfo) -> Run<Reply> {
        if let Some(member) = info.member {
            if matches!(
                self.program.symbol(member).kind,
                SymbolKind::Field | SymbolKind::Property | SymbolKind::Method | SymbolKind::Const
            ) && (self.class_of(receiver).is_some() || self.is_static(member))
            {
                return self.read_member(receiver, member);
            }
            if let Value::Enum(_) = receiver {
                return self.read_member(receiver, member);
            }
        }
        if let Some(value) = self.anonymous_field(receiver, &info.name) {
            return Ok(value.into());
        }
        // A method of the library taken as a value: `xs.Add`.
        if let Type::Function { result, .. } = self.type_of(self.concrete(info.ty)) {
            return Ok(self
                .allocate(Object::Native {
                    owner: None,
                    receiver: Some(receiver),
                    name: info.name.to_string(),
                    result,
                })
                .into());
        }
        self.library_property(receiver, &info.name)
            .map(Reply::Value)
    }

    /// `base.name`: the base class's own member, never an override.
    pub(crate) fn base_member(&mut self, info: &MemberInfo) -> Run<Reply> {
        let this = self.this();
        let Some(member) = info.member else {
            // `base.Message`: a member of `Error`, from the library.
            return self.library_property(this, &info.name).map(Reply::Value);
        };
        match self.program.symbol(member).kind {
            SymbolKind::Property => self.get_property(Some(this), member),
            _ => self.read_member(this, member),
        }
    }

    /// `Type.name`: a static member reached through a type or a namespace
    /// (`Op::StaticMember`). `info.called` says that it is called, as in
    /// `Type.name(...)`, where a member that is not a method is read as
    /// any member, and the library's function gives the type of the call.
    pub(crate) fn static_member(&mut self, info: &MemberInfo, owner: Owner) -> Run<Reply> {
        let called = info.called;
        let owner = self.owner(owner);
        let member = info.member.and_then(|member| self.static_of(owner, member));
        let Some(member) = member else {
            // A static function of the library taken as a value:
            // `Console.WriteLine`.
            let result = match (called, self.type_of(self.concrete(info.ty))) {
                (true, _) => self.concrete(info.ty),
                (false, Type::Function { result, .. }) => result,
                _ => unreachable!("a static member of the library is a function"),
            };
            return Ok(self
                .allocate(Object::Native {
                    owner: Some(owner),
                    receiver: None,
                    name: info.name.to_string(),
                    result,
                })
                .into());
        };
        if called {
            return self.read_member(Value::Null, member);
        }
        match self.program.symbol(member).kind {
            SymbolKind::Property => self.get_property(None, member),
            SymbolKind::Function | SymbolKind::Method => Ok(Value::Function(member).into()),
            _ => self.read_member(Value::Null, member),
        }
    }

    /// The type an `Owner` names in the running code.
    pub(crate) fn owner(&self, owner: Owner) -> SymbolId {
        match owner {
            Owner::Symbol(symbol) => symbol,
            Owner::Parameter(parameter) => self.bound_owner(parameter),
        }
    }

    /// The class, enum or library type that the type parameter `parameter`
    /// stands for in the running code: the owner of `T.Parse(...)`.
    fn bound_owner(&self, parameter: SymbolId) -> SymbolId {
        let ty = self
            .bound_type(parameter)
            .expect("a type parameter is bound while its code runs");
        let library = |name: &str| self.program.library[name];
        match self.type_of(ty) {
            Type::Class { symbol, .. } | Type::Enum(symbol) => symbol,
            Type::Int => library("Int"),
            Type::Float => library("Float"),
            Type::Sized(number) => library(number.name()),
            Type::Bool => library("Bool"),
            Type::Char => library("Char"),
            _ => unreachable!("only a type with static methods meets such a constraint"),
        }
    }

    // ----- Lists, tuples and anonymous objects -----

    pub(crate) fn list_items(&self, list: Value) -> Vec<Value> {
        match self.heap.get(list.handle().expect("a List")) {
            Object::List { items, .. } => items.clone(),
            _ => unreachable!("a List"),
        }
    }

    pub(crate) fn tuple_items(&self, tuple: Value) -> Vec<Value> {
        match self.heap.get(tuple.handle().expect("a tuple")) {
            Object::Tuple { items, .. } => items.clone(),
            _ => unreachable!("a tuple"),
        }
    }

    /// The field `name` of an anonymous object; `None` for any other value.
    pub(crate) fn anonymous_field(&self, receiver: Value, name: &str) -> Option<Value> {
        let Object::Anonymous { ty, fields } = self.heap.get(receiver.handle()?) else {
            return None;
        };
        let Type::Anonymous(types) = self.type_of(*ty) else {
            return None;
        };
        let position = types.iter().position(|(field, _)| field == name)?;
        Some(fields[position])
    }

    pub(crate) fn set_anonymous_field(&mut self, receiver: Value, name: &str, value: Value) {
        let handle = receiver.handle().expect("an anonymous object");
        let Object::Anonymous { ty, .. } = self.heap.get(handle) else {
            unreachable!("an anonymous object")
        };
        let Type::Anonymous(types) = self.type_of(*ty) else {
            unreachable!("an anonymous type")
        };
        let position = types
            .iter()
            .position(|(field, _)| field == name)
            .expect("a field of the type (E0016)");
        let value = self.store(value, Some(types[position].1));
        if let Object::Anonymous { fields, .. } = self.heap.get_mut(handle) {
            fields[position] = value;
        }
    }

    /// `object[index]`: an element of a List, a Char of a String, or an
    /// object's indexer.
    pub(crate) fn index_value(&mut self, object: Value, index: Value, span: Span) -> Run<Reply> {
        if self.class_of(object).is_some() {
            self.at = span;
            return Ok(self.get_indexer(object, index));
        }
        let Value::Int(position) = index else {
            unreachable!("a List or a String is indexed by an Int (E0043)")
        };
        match self.heap.get(object.handle().expect("a List or a String")) {
            Object::List { items, .. } => match usize::try_from(position)
                .ok()
                .and_then(|position| items.get(position))
            {
                Some(&item) => Ok(item.into()),
                None => {
                    let length = items.len();
                    self.throw_fault(super::faults::list_index(position, length), span)
                }
            },
            Object::String(text) => match usize::try_from(position)
                .ok()
                .and_then(|position| text.chars().nth(position))
            {
                Some(character) => Ok(Value::Char(character).into()),
                None => {
                    let length = text.chars().count();
                    self.throw_fault(super::faults::string_index(position, length), span)
                }
            },
            _ => unreachable!("only Lists, Strings and objects with an indexer are indexed"),
        }
    }

    pub(crate) fn set_index(
        &mut self,
        object: Value,
        index: Value,
        value: Value,
        span: Span,
    ) -> Run<Reply> {
        if self.class_of(object).is_some() {
            self.at = span;
            return Ok(self.set_indexer(object, index, value));
        }
        let Value::Int(position) = index else {
            unreachable!("a List is indexed by an Int (E0043)")
        };
        let handle = object.handle().expect("a List");
        let (ty, length) = match self.heap.get(handle) {
            Object::List { ty, items } => (*ty, items.len()),
            _ => unreachable!("only a List element can be assigned (E0049)"),
        };
        let element = match self.type_of(ty) {
            Type::List(element) => Some(element),
            _ => None,
        };
        let value = self.store(value, element);
        match usize::try_from(position).ok().filter(|&p| p < length) {
            Some(position) => {
                if let Object::List { items, .. } = self.heap.get_mut(handle) {
                    items[position] = value;
                }
                Ok(Value::Null.into())
            }
            None => self.throw_fault(super::faults::list_index(position, length), span),
        }
    }

    // ----- Storing -----

    /// A value about to be stored in a variable, a field, a parameter or a
    /// List of type `ty`: an Int becomes a Float where a Float is expected
    /// (the one implicit conversion, spec chapter 3), and a struct is
    /// copied, because a struct is a value (spec chapter 6, "Structs").
    pub(crate) fn store(&mut self, value: Value, ty: Option<TypeId>) -> Value {
        let value = match ty {
            Some(ty) => self.coerce(value, ty),
            None => value,
        };
        self.copy_struct(value)
    }

    /// `store`, with the type an instruction names (`Op::Store`).
    pub(crate) fn store_as(&mut self, value: Value, store: StoreAs) -> Value {
        let element = |machine: &Self, ty: TypeId, position: usize| match machine
            .type_of(machine.concrete(ty))
        {
            Type::Tuple(types) => types.get(position).copied(),
            _ => None,
        };
        let ty = match store {
            StoreAs::Declared(ty) => ty,
            StoreAs::Element(ty) => match self.type_of(self.concrete(ty)) {
                Type::List(element) => Some(element),
                _ => None,
            },
            StoreAs::Item(ty, position) => element(self, ty, position),
            StoreAs::Field(ty, position) => match self.type_of(self.concrete(ty)) {
                Type::Anonymous(fields) => fields.get(position).map(|(_, ty)| *ty),
                _ => None,
            },
            StoreAs::ReturnItem(position) => {
                let result = self
                    .frame()
                    .result
                    .expect("a function that returns several values");
                match self.type_of(result) {
                    Type::Tuple(types) => types.get(position).copied(),
                    _ => None,
                }
            }
        };
        self.store(value, ty)
    }

    fn copy_struct(&mut self, value: Value) -> Value {
        let Some(class) = self.class_of(value) else {
            return value;
        };
        if !self.program.is_struct(class) {
            return value;
        }
        let Object::Instance { ty, fields, .. } = self.heap.get(value.handle().expect("a struct"))
        else {
            unreachable!("a struct is an instance")
        };
        let (ty, fields) = (*ty, fields.clone());
        let mut copied = Vec::new();
        for field in fields {
            // A struct inside a struct is part of its value: copy it too.
            copied.push(self.copy_struct(field));
        }
        self.allocate(Object::Instance {
            class,
            ty,
            fields: copied,
        })
    }

    // ----- Making objects -----

    /// `new C(arguments)`: the object, or the first step of building it
    /// (`classes.rs`). A constructor that can fail throws (spec chapter
    /// 6).
    pub(crate) fn new_object(&mut self, info: &NewInfo, values: Vec<Value>) -> Reply {
        let ty = self.concrete(info.ty);
        let Type::Class { symbol, .. } = self.type_of(ty) else {
            // `new Error(message)`, or one of its built-in classes, such as
            // `new IndexError(message)`: the library types with a
            // constructor.
            let class = match self.type_of(ty) {
                Type::BuiltinError(class) => Some(class),
                _ => None,
            };
            let message = self.string(values[0]).to_string();
            return self
                .allocate(Object::Error {
                    class,
                    message,
                    inner: Value::Null,
                })
                .into();
        };
        let values = match self.constructor_params(symbol, info.constructor) {
            Some((fixed, list)) => self.collect_rest(fixed, list, info.last_argument, values),
            None => values,
        };
        self.at = info.span;
        self.construct(symbol, ty, info.constructor, values)
    }

    // ----- Iteration -----

    /// Starts a `for` over `iterable` (`Op::IterStart`): an `IEnumerable`,
    /// a List, a String, a Range, or an object of a class that implements
    /// it (spec chapter 5, "Iteration"). Gives what the two slots of the
    /// loop hold: what it goes over (for a class, its enumerator), and the
    /// position, or the next number of a Range.
    pub(crate) fn iteration_start(&mut self, iterable: Value, span: Span) -> Run<(Value, Value)> {
        if let Value::Range(start, _) = iterable {
            return Ok((iterable, Value::Int(start)));
        }
        if let Some(class) = self.class_of(iterable) {
            let get = self
                .find_member(class, "GetEnumerator")
                .expect("an IEnumerable");
            let get = self.dispatch(iterable, get);
            self.at = span;
            let walker = self.call_function(get, Some(iterable), Vec::new())?;
            return Ok((walker, Value::Int(0)));
        }
        Ok((iterable, Value::Int(0)))
    }

    /// The next element of a `for` (`Op::IterNext`), and the position it
    /// was at; `None` at the end. A List or a String is read again at each
    /// step, so a List that grows inside the loop is gone over to its new
    /// end.
    pub(crate) fn iteration_next(
        &mut self,
        walker: Value,
        position: Value,
        span: Span,
    ) -> Run<Option<Value>> {
        let Value::Int(position) = position else {
            unreachable!("a loop keeps its position as an Int")
        };
        if let Value::Range(_, end) = walker {
            return Ok((position < end).then_some(Value::Int(position)));
        }
        if let Some(class) = self.class_of(walker) {
            let next = self.find_member(class, "MoveNext").expect("MoveNext");
            let next = self.dispatch(walker, next);
            let current = self.find_member(class, "Current").expect("Current");
            self.at = span;
            let Value::Bool(more) = self.call_function(next, Some(walker), Vec::new())? else {
                unreachable!("MoveNext gives a Bool")
            };
            if !more {
                return Ok(None);
            }
            self.at = span;
            let reply = self.read_member(walker, current)?;
            return self.wait(reply).map(Some);
        }
        let position = position as usize;
        Ok(
            match self.heap.get(walker.handle().expect("a List or a String")) {
                Object::List { items, .. } => items.get(position).copied(),
                Object::String(text) => text.chars().nth(position).map(Value::Char),
                _ => unreachable!("`for` goes over an IEnumerable (E0043), at {span:?}"),
            },
        )
    }

    /// Is this what a `for` goes over a List? Over a List, `for i, x in xs`
    /// gives the position; over anything else, the two parts of a pair.
    pub(crate) fn is_list(&self, value: Value) -> bool {
        matches!(
            value.handle().map(|handle| self.heap.get(handle)),
            Some(Object::List { .. })
        )
    }
}
