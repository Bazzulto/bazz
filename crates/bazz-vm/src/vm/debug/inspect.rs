//! What a stopped machine shows: scopes, variables, and the children of a
//! value (an object's fields, the elements of a List or a Dictionary).
//!
//! Entry points: `Machine::debug_scopes`, `debug_variables`,
//! `debug_evaluate`. Nothing here runs Bazz code: a `ToString` you wrote is
//! not called, so looking at a program never changes it. An object is shown
//! by its type and its first fields instead.

use super::evaluation::Computation;
use super::{Debugger, Scope, Variable};
use crate::heap::Handle;
use crate::object::Object;
use crate::state::State;
use crate::value::Value;
use crate::vm::display::float_text;
use crate::vm::Machine;
use bazz_check::symbols::SymbolId;

/// What a `Scope` or a `Variable` with a reference expands to.
#[derive(Clone, Copy)]
pub(super) enum Reference {
    Scope(usize, Kind),
    Value(Value),
    /// The static members of a class.
    Class(SymbolId),
    /// The library classes with something safe to read.
    Library,
    /// A property that has to run to be shown: expanding it runs it and
    /// lists the one variable with its value (a lazy variable).
    Computed(Computation),
}

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Parameters,
    Locals,
    This,
    Globals,
    Environment,
    Statics,
}

/// How many children of a value are listed: a List of a million items
/// would otherwise be a million lines.
const CHILDREN_SHOWN: usize = 1000;
/// The longest text shown in a line.
const TEXT_SHOWN: usize = 1000;

impl<'a> Machine<'a> {
    pub(super) fn debug_scopes(&mut self, debugger: &mut Debugger, frame: usize) -> Vec<Scope> {
        let Some(running) = self.frames.get(frame) else {
            return Vec::new();
        };
        let unit = &self.code.units[running.unit];
        let mut kinds = Vec::new();
        if !unit.parameters.is_empty() {
            kinds.push(("Parameters", Kind::Parameters));
        }
        kinds.push(("Locals", Kind::Locals));
        if running.this.is_some() {
            kinds.push(("This", Kind::This));
        }
        if !self.code.global_symbols.is_empty() {
            kinds.push(("Globals", Kind::Globals));
        }
        kinds.push(("Environment", Kind::Environment));
        kinds.push(("Statics", Kind::Statics));
        kinds
            .into_iter()
            .map(|(name, kind)| Scope {
                name: name.into(),
                reference: self.reference(debugger, Reference::Scope(frame, kind)),
            })
            .collect()
    }

    pub(super) fn reference(&self, debugger: &mut Debugger, what: Reference) -> u64 {
        debugger.references.push(what);
        debugger.references.len() as u64
    }

    pub(super) fn debug_variables(
        &mut self,
        debugger: &mut Debugger,
        reference: u64,
    ) -> Vec<Variable> {
        let Some(&what) = reference
            .checked_sub(1)
            .and_then(|at| debugger.references.get(at as usize))
        else {
            return Vec::new();
        };
        let (named, computed) = match what {
            Reference::Scope(_, Kind::Environment) => {
                let class = self.find_library_class("Environment");
                return class.map_or_else(Vec::new, |class| self.class_statics(debugger, class));
            }
            Reference::Scope(_, Kind::Statics) => return self.statics_variables(debugger),
            Reference::Class(class) => return self.class_statics(debugger, class),
            Reference::Library => {
                return self
                    .library_statics()
                    .into_iter()
                    .map(|class| self.class_variable(debugger, class))
                    .collect()
            }
            Reference::Computed(what) => {
                let name = self.program.symbol(what.symbol()).name.clone();
                return vec![self.computed_variable(debugger, name, what)];
            }
            Reference::Scope(frame, kind) => {
                let this = matches!(kind, Kind::This);
                let named = self.scope_variables(frame, kind);
                match (this, self.frames[frame].this) {
                    (true, Some(this)) => (named, self.getter_variables(debugger, this)),
                    _ => (named, Vec::new()),
                }
            }
            Reference::Value(value) => {
                (self.children(value), self.getter_variables(debugger, value))
            }
        };
        let mut shown: Vec<Variable> = named
            .into_iter()
            .take(CHILDREN_SHOWN)
            .map(|(name, value)| self.variable(debugger, name, value))
            .collect();
        shown.extend(computed);
        shown
    }

    /// The computed properties of an object, as lazy variables: nothing
    /// runs until the client expands one.
    fn getter_variables(&mut self, debugger: &mut Debugger, value: Value) -> Vec<Variable> {
        if !debugger.settings.getters {
            return Vec::new();
        }
        let mut shown = Vec::new();
        for property in self.getter_symbols(value) {
            let name = self.program.symbol(property).name.clone();
            shown.push(self.lazy_variable(
                debugger,
                name,
                Computation::Getter(Some(value), property),
            ));
        }
        shown
    }

    /// A class, as a variable to expand into its static members.
    pub(super) fn class_variable(&self, debugger: &mut Debugger, class: SymbolId) -> Variable {
        Variable {
            name: self.program.symbol(class).name.clone(),
            value: "class".into(),
            type_name: String::new(),
            reference: self.reference(debugger, Reference::Class(class)),
            lazy: false,
        }
    }

    /// The Statics scope: the classes of the program with static state,
    /// and the library's under `Bazzulto`.
    fn statics_variables(&self, debugger: &mut Debugger) -> Vec<Variable> {
        let mut shown: Vec<Variable> = self
            .classes_with_statics()
            .into_iter()
            .map(|class| self.class_variable(debugger, class))
            .collect();
        shown.push(Variable {
            name: "Bazzulto".into(),
            value: "library".into(),
            type_name: String::new(),
            reference: self.reference(debugger, Reference::Library),
            lazy: false,
        });
        shown
    }

    pub(super) fn variable(&self, debugger: &mut Debugger, name: String, value: Value) -> Variable {
        let expandable = self.has_children(value)
            || (debugger.settings.getters && !self.getter_symbols(value).is_empty());
        let reference = match expandable {
            true => self.reference(debugger, Reference::Value(value)),
            false => 0,
        };
        Variable {
            name,
            value: self.summary(value),
            type_name: self.type_name(self.dynamic_type(value)),
            reference,
            lazy: false,
        }
    }

    fn scope_variables(&self, frame: usize, kind: Kind) -> Vec<(String, Value)> {
        let running = &self.frames[frame];
        match kind {
            Kind::Environment | Kind::Statics => Vec::new(),
            Kind::Globals => self
                .code
                .global_symbols
                .iter()
                .zip(&self.globals)
                .map(|(&symbol, &value)| (self.program.symbol(symbol).name.clone(), value))
                .collect(),
            Kind::This => running
                .this
                .map_or_else(Vec::new, |this| self.children(this)),
            Kind::Parameters => {
                let unit = &self.code.units[running.unit];
                unit.parameters
                    .iter()
                    .map(|p| {
                        let name = self.program.symbol(p.symbol).name.clone();
                        (name, self.slot_value(frame, p.slot, p.boxed))
                    })
                    .collect()
            }
            Kind::Locals => {
                let unit = &self.code.units[running.unit];
                let parameters: Vec<&str> = unit
                    .parameters
                    .iter()
                    .map(|p| self.program.symbol(p.symbol).name.as_str())
                    .collect();
                self.visible(frame)
                    .into_iter()
                    .filter(|(name, _, own)| *own && !parameters.contains(&name.as_str()))
                    .map(|(name, value, _)| (name, value))
                    .collect()
            }
        }
    }

    /// The value in a slot of a frame; a variable a lambda captures is in a
    /// cell.
    fn slot_value(&self, frame: usize, slot: usize, boxed: bool) -> Value {
        let running = &self.frames[frame];
        let value = self
            .stack
            .get(running.base + slot)
            .copied()
            .unwrap_or(Value::Null);
        match (boxed, value) {
            (true, Value::Object(handle)) => match self.heap.get(handle) {
                Object::Cell(inner) => *inner,
                _ => value,
            },
            _ => value,
        }
    }

    /// The variables a frame can see by name, the nearest first: its own
    /// (`true`: parameters and the variables alive at its position) and
    /// then the ones its lambda captured.
    pub(super) fn visible(&self, frame: usize) -> Vec<(String, Value, bool)> {
        let running = &self.frames[frame];
        let unit = &self.code.units[running.unit];
        // The top frame is about to run `pc`; the others are inside the
        // call that ended at the instruction before it.
        let pc = match frame + 1 == self.frames.len() {
            true => running.pc,
            false => running.pc.saturating_sub(1),
        };
        let mut found = Vec::new();
        for local in unit.debug.locals.iter().rev() {
            let name = &self.program.symbol(local.symbol).name;
            if local.from <= pc && pc < local.to && !name.is_empty() && name != "_" {
                found.push((
                    name.clone(),
                    self.slot_value(frame, local.slot, local.boxed),
                    true,
                ));
            }
        }
        // Declaration order reads better than the nearest-first order used
        // to let a later variable hide an earlier one in `evaluate`.
        found.reverse();
        if let Some(closure) = running.closure {
            if let Object::Closure { captures, .. } = self.heap.get(closure) {
                for (&symbol, &cell) in unit.debug.captured.iter().zip(captures) {
                    let value = match cell {
                        Value::Object(handle) => match self.heap.get(handle) {
                            Object::Cell(inner) => *inner,
                            _ => cell,
                        },
                        _ => cell,
                    };
                    found.push((self.program.symbol(symbol).name.clone(), value, false));
                }
            }
        }
        found
    }

    // ----- Values -----

    pub(super) fn object(&self, value: Value) -> Option<(Handle, &Object)> {
        let handle = value.handle()?;
        Some((handle, self.heap.get(handle)))
    }

    /// The state a library class keeps: its first field.
    pub(super) fn state_of(&self, value: Value) -> Option<&State> {
        let Some((_, Object::Instance { fields, .. })) = self.object(value) else {
            return None;
        };
        match self.object(*fields.first()?)? {
            (_, Object::State(state)) => Some(state),
            _ => None,
        }
    }

    pub(super) fn has_children(&self, value: Value) -> bool {
        match self.object(value) {
            Some((_, Object::String(_))) => true,
            Some(_) => !self.children(value).is_empty(),
            None => false,
        }
    }

    /// The fields of an object, the elements of a List, a tuple or a
    /// collection, as (name, value).
    pub(super) fn children(&self, value: Value) -> Vec<(String, Value)> {
        let indexed = |items: &[Value]| -> Vec<(String, Value)> {
            items
                .iter()
                .enumerate()
                .map(|(at, &item)| (format!("[{at}]"), item))
                .collect()
        };
        let Some((_, object)) = self.object(value) else {
            return Vec::new();
        };
        match object {
            Object::String(text) => {
                vec![("Length".into(), Value::Int(text.chars().count() as i64))]
            }
            Object::List { items, .. } | Object::Tuple { items, .. } => indexed(items),
            Object::Anonymous { ty, fields } => self
                .type_fields(*ty)
                .into_iter()
                .zip(fields.iter().copied())
                .collect(),
            Object::Error { inner, .. } => match inner {
                Value::Null => Vec::new(),
                inner => vec![("Inner".to_string(), *inner)],
            },
            Object::Instance { class, fields, .. } => match self.state_of(value) {
                Some(State::Table(table)) => table
                    .live()
                    .map(|entry| (self.summary(entry.key), entry.value))
                    .collect(),
                Some(State::Items(items)) => {
                    indexed(&items.iter().copied().collect::<Vec<Value>>())
                }
                Some(_) => Vec::new(),
                None => match self.index.classes.get(class) {
                    Some(data) => data
                        .shown
                        .iter()
                        .map(|(name, slot)| (name.clone(), fields[*slot]))
                        .collect(),
                    None => Vec::new(),
                },
            },
            _ => Vec::new(),
        }
    }

    /// One value as one line.
    pub(super) fn summary(&self, value: Value) -> String {
        if let Some(text) = self.scalar(value) {
            return text;
        }
        let Some((_, object)) = self.object(value) else {
            return String::new();
        };
        let shown_type = || self.type_name(self.dynamic_type(value));
        match object {
            Object::String(text) => self.quote_shown(text),
            Object::Error { message, .. } => message.clone(),
            Object::List { items, .. } => format!("[{}]", self.preview(items, 8)),
            Object::Tuple { items, .. } => format!("({})", self.preview(items, 8)),
            Object::Anonymous { .. } => self.fields_preview(value),
            Object::Instance { .. } => match self.state_of(value) {
                Some(State::Table(table)) => format!("{} ({} entries)", shown_type(), table.len()),
                Some(State::Items(items)) => format!("{} ({} items)", shown_type(), items.len()),
                Some(State::Text(text)) => self.quote_shown(text),
                Some(_) => shown_type(),
                None => self.fields_preview(value),
            },
            _ => shown_type(),
        }
    }

    fn quote_shown(&self, text: &str) -> String {
        let cut: String = text.chars().take(TEXT_SHOWN).collect();
        let more = if cut.len() < text.len() { "…" } else { "" };
        format!("{}{more}", self.quote(&cut))
    }

    /// Numbers, Bools, Chars, `null` and the other values that are not on
    /// the heap, as text.
    fn scalar(&self, value: Value) -> Option<String> {
        Some(match value {
            Value::Null => "null".into(),
            Value::Bool(value) => value.to_string(),
            Value::Int(number) => number.to_string(),
            Value::Sized(_, number) => number.to_string(),
            Value::Float(number) => float_text(number),
            Value::Float32(number) => float_text(number.into()),
            Value::Char(character) => format!("'{}'", character.escape_default()),
            Value::Range(start, end) => format!("{start}..{end}"),
            Value::Type(ty) => self.type_name(ty),
            Value::Enum(symbol) | Value::Function(symbol) => {
                self.program.symbol(symbol).name.clone()
            }
            Value::Unset => "<not set yet>".into(),
            Value::Object(_) => return None,
        })
    }

    fn preview(&self, items: &[Value], most: usize) -> String {
        let mut shown: Vec<String> = items.iter().take(most).map(|&v| self.shallow(v)).collect();
        if items.len() > most {
            shown.push("…".into());
        }
        shown.join(", ")
    }

    /// A value inside another one: scalars and Strings as they are, any
    /// other object by its type.
    fn shallow(&self, value: Value) -> String {
        match self.object(value) {
            None => self.scalar(value).unwrap_or_default(),
            Some((_, Object::String(text))) => self.quote_shown(text),
            Some(_) => self.type_name(self.dynamic_type(value)),
        }
    }

    /// `Point { x: 1, y: 2 }`: the type and its first fields.
    fn fields_preview(&self, value: Value) -> String {
        let fields = self.children(value);
        let mut parts: Vec<String> = fields
            .iter()
            .take(4)
            .map(|(name, field)| format!("{name}: {}", self.shallow(*field)))
            .collect();
        if fields.len() > 4 {
            parts.push("…".into());
        }
        let name = self.type_name(self.dynamic_type(value));
        match parts.is_empty() {
            true => name,
            false => format!("{name} {{ {} }}", parts.join(", ")),
        }
    }

    pub(super) fn debug_evaluate(
        &mut self,
        debugger: &mut Debugger,
        frame: usize,
        text: &str,
    ) -> Result<Variable, String> {
        if frame >= self.frames.len() {
            return Err("there is no such frame".into());
        }
        match self.evaluate_text(debugger, frame, text)? {
            super::expression::Val::Value(value) => {
                Ok(self.variable(debugger, text.to_string(), value))
            }
            super::expression::Val::Text(text_value) => Ok(Variable {
                name: text.to_string(),
                value: self.quote_shown(&text_value),
                type_name: "String".into(),
                reference: 0,
                lazy: false,
            }),
            super::expression::Val::Class(class) => {
                let mut shown = self.class_variable(debugger, class);
                shown.name = text.to_string();
                Ok(shown)
            }
            super::expression::Val::Namespace(path) => Ok(Variable {
                name: text.to_string(),
                value: format!("namespace {path}"),
                type_name: String::new(),
                reference: 0,
                lazy: false,
            }),
        }
    }
}
