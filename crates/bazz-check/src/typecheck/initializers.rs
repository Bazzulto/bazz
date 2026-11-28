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
//! E0068.

use std::collections::HashMap;

use bazz_syntax::ast::{self, Expression, ExpressionKind, Member as AstMember, ObjectField};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::symbols::{SymbolId, SymbolKind};
use crate::types::{Type, TypeId};

use super::members::Member;
use super::relations::Bindings;
use super::report::Place;
use super::unstable::assignments;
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
        let listed: Vec<&str> = seen.into_keys().collect();
        self.unset_fields(symbol, &listed, written);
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

    /// E0068: the fields of the class that end up with no value: no initial
    /// value, not set by the constructor that takes no arguments, and not
    /// listed. A field of a base class is the base constructor's to set.
    fn unset_fields(&mut self, class: SymbolId, listed: &[&str], written: &ast::Type) {
        let Some(&(file, node)) = self.tables.classes.get(&class) else {
            return;
        };
        let constructor = node.members.iter().find_map(|member| match member {
            AstMember::Constructor(constructor) if constructor.parameters.is_empty() => {
                Some(constructor)
            }
            _ => None,
        });
        let source = &self.files[file].source;
        let resolutions = &self.context.program.resolutions;
        let mut set_by_constructor = Vec::new();
        if let Some(constructor) = constructor {
            assignments(
                &constructor.body.statements,
                false,
                &mut |target, _| match &target.kind {
                    ExpressionKind::Name => {
                        set_by_constructor.extend(resolutions.get(&(file, target.span)).copied());
                    }
                    ExpressionKind::Member { object, name }
                        if matches!(object.kind, ExpressionKind::This) =>
                    {
                        let field = node.members.iter().find_map(|member| match member {
                            AstMember::Field(field)
                                if field.name.text(source) == name.text(source) =>
                            {
                                resolutions.get(&(file, field.name)).copied()
                            }
                            _ => None,
                        });
                        set_by_constructor.extend(field);
                    }
                    _ => {}
                },
            );
        }
        let unset: Vec<String> = node
            .members
            .iter()
            .filter_map(|member| match member {
                AstMember::Field(field) if !field.is_static && field.value.is_none() => Some(field),
                _ => None,
            })
            .filter(|field| {
                let name = field.name.text(source);
                let symbol = resolutions.get(&(file, field.name));
                !listed.contains(&name)
                    && symbol.is_none_or(|symbol| !set_by_constructor.contains(symbol))
            })
            .map(|field| format!("`{}`", field.name.text(source)))
            .collect();
        let Some((last, rest)) = unset.split_last() else {
            return;
        };
        let names = match rest {
            [] => last.clone(),
            _ => format!("{} and {last}", rest.join(", ")),
        };
        let shown = self.text(written.span);
        let first = unset[0].trim_matches('`');
        self.report(
            Diagnostic::error(
                "E0068",
                format!("`new {shown} {{ ... }}` leaves {names} without a value"),
                written.span,
                format!(
                    "{} no initial value, and the constructor does not set {}",
                    if unset.len() == 1 { "it has" } else { "they have" },
                    if unset.len() == 1 { "it" } else { "them" }
                ),
            )
            .with_help(format!(
                "list it, as in `new {shown} {{ {first} = ... }}`, or give it a value where it is declared"
            )),
        );
    }
}
