//! What the natives of the library's classes share: reading and writing
//! the slots of their objects, the type arguments of an object, making
//! Lists and objects of library classes, and throwing the classes that
//! are not built in.
//!
//! A class declared in `library/` has the layout of any class
//! (`vm/classes.rs`): its fields, in order, one slot each. The natives
//! know which slot is which because the declaration file lists the fields
//! in that order, and say so next to each use.

use bazz_check::symbols::SymbolId;
use bazz_check::types::{Type, TypeId};
use bazz_syntax::span::Span;

use super::super::super::{Machine, Run};
use crate::heap::Handle;
use crate::object::Object;
use crate::state::State;
use crate::value::Value;

impl<'a> Machine<'a> {
    /// The value in slot `slot` of an object of a library class.
    pub(crate) fn slot(&self, object: Value, slot: usize) -> Value {
        match self.heap.get(object.handle().expect("an object")) {
            Object::Instance { fields, .. } => fields[slot],
            _ => unreachable!("a library class is an Instance"),
        }
    }

    pub(crate) fn set_slot(&mut self, object: Value, slot: usize, value: Value) {
        if let Object::Instance { fields, .. } =
            self.heap.get_mut(object.handle().expect("an object"))
        {
            fields[slot] = value;
        }
    }

    /// The `State` an object keeps in slot `slot`.
    pub(crate) fn state_handle(&self, object: Value, slot: usize) -> Handle {
        self.slot(object, slot).handle().expect("a State")
    }

    pub(crate) fn state(&self, object: Value, slot: usize) -> &State {
        match self.heap.get(self.state_handle(object, slot)) {
            Object::State(state) => state,
            _ => unreachable!("the slot holds a State"),
        }
    }

    pub(crate) fn state_mut(&mut self, object: Value, slot: usize) -> &mut State {
        let handle = self.state_handle(object, slot);
        match self.heap.get_mut(handle) {
            Object::State(state) => state,
            _ => unreachable!("the slot holds a State"),
        }
    }

    /// Gives an object a new `State` in slot `slot`.
    pub(crate) fn new_state(&mut self, object: Value, slot: usize, state: State) {
        let value = self.allocate(Object::State(state));
        self.set_slot(object, slot, value);
    }

    /// The type arguments of an object of a generic library class: the
    /// `TKey` and `TValue` of a `Dictionary<String, Int>`.
    pub(crate) fn type_arguments(&self, object: Value) -> Vec<TypeId> {
        let ty = self.dynamic_type(object);
        match self.type_of(ty) {
            Type::Class { arguments, .. } => arguments,
            _ => Vec::new(),
        }
    }

    pub(crate) fn list_type(&mut self, element: TypeId) -> TypeId {
        self.types.borrow_mut().intern(Type::List(element))
    }

    /// A new List of `element`s.
    pub(crate) fn make_list(&mut self, element: TypeId, items: Vec<Value>) -> Value {
        let ty = self.list_type(element);
        self.allocate(Object::List { ty, items })
    }

    /// A new List of Strings.
    /// A new List of Strings.
    pub(crate) fn make_strings(&mut self, texts: Vec<String>) -> Value {
        let mut items = Vec::new();
        for text in texts {
            self.grow_items(&mut items, 1);
            items.push(self.new_string(text));
        }
        let ty = self.common.strings;
        self.allocate(Object::List { ty, items })
    }

    /// The symbol of a class declared in `library/`.
    pub(crate) fn library_class(&self, name: &str) -> SymbolId {
        *self
            .index
            .native_classes
            .get(name)
            .unwrap_or_else(|| panic!("the library declares no class {name}"))
    }

    /// A new object of a library class, with `fields` in its slots and
    /// these type arguments.
    pub(crate) fn make_object(
        &mut self,
        name: &str,
        arguments: Vec<TypeId>,
        fields: Vec<Value>,
    ) -> Value {
        let class = self.library_class(name);
        let ty = self.types.borrow_mut().intern(Type::Class {
            symbol: class,
            arguments,
        });
        self.allocate(Object::Instance { class, ty, fields })
    }

    /// Throws an object of a class of the library that is not a built-in
    /// The values of anything `for` goes over, in order: a List, a String,
    /// a Range, or an object that implements `IEnumerable`.
    pub(crate) fn items_of(&mut self, iterable: Value, at: Span) -> Run<Vec<Value>> {
        let (walker, mut position) = self.iteration_start(iterable, at)?;
        let mut items = Vec::new();
        while let Some(item) = self.iteration_next(walker, position, at)? {
            self.grow_items(&mut items, 1);
            items.push(item);
            let Value::Int(next) = position else {
                unreachable!("a loop keeps its position as an Int")
            };
            position = Value::Int(next + 1);
        }
        Ok(items)
    }

    /// Throws an object of a class of the library that is not a built-in
    /// exception, such as `IOError`: an object whose first slot holds its
    /// message (`vm/classes.rs`, `layout`).
    pub(crate) fn throw_library_error<T>(
        &mut self,
        name: &str,
        message: String,
        at: Span,
    ) -> Run<T> {
        let error = self.allocate(Object::Error {
            class: None,
            message,
            inner: Value::Null,
        });
        let object = self.make_object(name, Vec::new(), vec![error]);
        self.throw_value(object, at)
    }
}
