//! Object initializers: `new Circle { radius = 2 }` (spec chapter 6,
//! "Object initializers").
//!
//! Entry point: `Checker::initializer`.
//!
//! An initializer runs the constructor that takes no arguments, then sets
//! each field or property it lists, as an assignment would. So each listed
//! name is checked as the left side of an assignment, from outside the
//! class: it must exist (E0010), be visible (E0021), and be settable there
//! (E0014, E0049).
//!
//! Bazz has no implicit default values. A field with no initial value must
//! get one from the constructor or from the initializer; one that gets
//! none would be read before it holds anything, so leaving it out is
//! E0068. Whether the constructor sets it on every path is a question of
//! flow, so phase D reports it (`flow/fields.rs`).

use std::collections::HashMap;

use bazz_syntax::ast::{self, Expression, ExpressionKind, ObjectField};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::symbols::{SymbolId, SymbolKind};
use crate::types::{Type, TypeId};

use super::members::Member;
use super::relations::Bindings;
use super::report::Place;
use super::Checker;

impl Checker<'_> {
    /// `new T { fields }`: the object `new T()` makes, with the listed
    /// fields and properties set. A type that cannot be created with
    /// `new T()` is reported by `new_object`, as for a call.
    pub(crate) fn initializer(&mut self, written: &ast::Type, fields: &[ObjectField]) -> TypeId {
        let ty = self.written(written);
        let made = self.new_object(written, &[], written.span);
        let symbol = match self.get(ty) {
            Type::Class { symbol, .. } if self.tables.classes.contains_key(&symbol) => symbol,
            _ => {
                for field in fields {
                    self.expression(&field.value, None);
                }
                return made;
            }
        };
        let map = self.arguments_of(ty);
        let mut seen: HashMap<&str, Span> = HashMap::new();
        for field in fields {
            let text = self.text(field.name);
            if let Some(&first) = seen.get(text) {
                let diagnostic = crate::duplicate(
                    self.files,
                    (self.file, field.name),
                    text,
                    (self.file, first),
                );
                self.report(diagnostic);
            }
            seen.insert(text, field.name);
            let expected = self.initialized(symbol, field.name, &map);
            let found = self.expression(&field.value, expected);
            if let Some(expected) = expected {
                self.expect(found, expected, &field.value, Place::Variable(text));
            }
        }
        // The fields left with no value (E0068) depend on the paths
        // through the constructor: phase D checks them (`flow/fields.rs`).
        made
    }

    /// The type a field of an initializer must have, or `None` when it
    /// cannot be set there (reported).
    fn initialized(&mut self, class: SymbolId, name: Span, map: &Bindings) -> Option<TypeId> {
        let text = self.text(name);
        let Some(member) = self.context.program.find_member(class, text) else {
            let shown = self.name_of(class).to_string();
            self.report(
                Diagnostic::error(
                    "E0010",
                    format!("`{text}` is not defined in {shown}"),
                    name,
                    format!("{shown} has no field with this name"),
                )
                .with_help("check the spelling; an initializer sets the fields the type declares"),
            );
            return None;
        };
        self.visible_member(member, name);
        match self.context.program.symbol(member).kind {
            SymbolKind::Field => {
                let target = Expression {
                    kind: ExpressionKind::Name,
                    span: name,
                };
                self.readonly(member, &target, false);
            }
            SymbolKind::Property => {
                self.settable(member, name, false);
            }
            _ => {
                self.cannot_assign(member, name);
                return None;
            }
        }
        match self.declared_member(member, map) {
            Member::Value(ty) => Some(ty),
            _ => None,
        }
    }
}
