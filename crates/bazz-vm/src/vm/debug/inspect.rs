//! What a stopped machine shows: scopes, variables, and the children of a
//! value (an object's fields, the elements of a List or a Dictionary).
//!
//! Entry points: `Machine::debug_scopes`, `debug_variables`,
//! `debug_evaluate`. Nothing here runs Bazz code: a `ToString` you wrote is
//! not called, so looking at a program never changes it. An object is shown
//! by its type and its first fields instead.

use super::{Debugger, Scope, Variable};
use crate::heap::Handle;
use crate::object::Object;
use crate::state::State;
use crate::value::Value;
use crate::vm::display::float_text;
use crate::vm::Machine;

/// What a `Scope` or a `Variable` with a reference expands to.
#[derive(Clone, Copy)]
pub(super) enum Reference {
    Scope(usize, Kind),
    Value(Value),
}

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Parameters,
    Locals,
    This,
    Globals,
}

/// How many children of a value are listed: a List of a million items
/// would otherwise be a million lines.
const CHILDREN_SHOWN: usize = 1000;
/// The longest text shown in a line.
const TEXT_SHOWN: usize = 1000;

impl<'a> Machine<'a> {
    pub(super) fn debug_scopes(&self, debugger: &mut Debugger, frame: usize) -> Vec<Scope> {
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
        kinds
            .into_iter()
            .map(|(name, kind)| Scope {
                name: name.into(),
                reference: self.reference(debugger, Reference::Scope(frame, kind)),
            })
            .collect()
    }

    fn reference(&self, debugger: &mut Debugger, what: Reference) -> u64 {
        debugger.references.push(what);
        debugger.references.len() as u64
    }

    pub(super) fn debug_variables(&self, debugger: &mut Debugger, reference: u64) -> Vec<Variable> {
        let Some(&what) = reference
            .checked_sub(1)
            .and_then(|at| debugger.references.get(at as usize))
        else {
            return Vec::new();
        };
        let named = match what {
            Reference::Scope(frame, kind) => self.scope_variables(frame, kind),
            Reference::Value(value) => self.children(value),
        };
        named
            .into_iter()
            .take(CHILDREN_SHOWN)
            .map(|(name, value)| self.variable(debugger, name, value))
            .collect()
    }

    pub(super) fn variable(&self, debugger: &mut Debugger, name: String, value: Value) -> Variable {
        let reference = match self.has_children(value) {
            true => self.reference(debugger, Reference::Value(value)),
            false => 0,
        };
        Variable {
            name,
            value: self.summary(value),
            type_name: self.type_name(self.dynamic_type(value)),
            reference,
        }
    }

    fn scope_variables(&self, frame: usize, kind: Kind) -> Vec<(String, Value)> {
        let running = &self.frames[frame];
        match kind {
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
        &self,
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
            }),
        }
    }
}
