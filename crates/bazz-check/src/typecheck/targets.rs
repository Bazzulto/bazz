//! The left side of an assignment: what may be changed, and the type a
//! value must have to go there.
//!
//! Entry point: `Checker::assignable`.
//!
//! The parser already knows the shape: a variable, a field, an element or
//! `_` (E0052). Here the checker knows what each one is, and some cannot
//! change: a constant or a method (E0049), a character of a String, which
//! is immutable (E0049), a readonly field outside its constructor (E0014),
//! and a field an anonymous object does not have (E0016).

use bazz_syntax::ast::{Expression, ExpressionKind};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::symbols::{SymbolId, SymbolKind};
use crate::types::{Type, TypeId};

use super::members::Member;
use super::Checker;

impl Checker<'_> {
    /// The type a value assigned to `target` must fit, or `None` when the
    /// target cannot be assigned (already reported).
    pub(crate) fn assignable(&mut self, target: &Expression) -> Option<TypeId> {
        match &target.kind {
            ExpressionKind::Name => {
                let symbol = self.symbol_at(target.span)?;
                match self.context.program.symbol(symbol).kind {
                    SymbolKind::Variable | SymbolKind::Parameter => {
                        let ty = self.symbol_type(symbol);
                        self.context
                            .program
                            .expression_types
                            .insert((self.file, target.span), ty);
                        Some(ty)
                    }
                    SymbolKind::Field => {
                        let Member::Value(ty) = self.this_member(symbol, target.span) else {
                            return None;
                        };
                        self.readonly(symbol, target, true);
                        Some(ty)
                    }
                    SymbolKind::Property => {
                        let Member::Value(ty) = self.this_member(symbol, target.span) else {
                            return None;
                        };
                        self.settable(symbol, target.span, true).then_some(ty)
                    }
                    _ => self.cannot_assign(symbol, target.span),
                }
            }
            ExpressionKind::Member { object, name } => self.assignable_member(object, *name),
            ExpressionKind::Index { object, index } => {
                let object_type = self.expression(object, None);
                if self.get(self.context.program.types.non_null(object_type)) == Type::String {
                    self.expression(index, None);
                    self.report(
                        Diagnostic::error(
                            "E0049",
                            "a character of a String cannot be assigned",
                            target.span,
                            "Strings are immutable",
                        )
                        .with_help("build a new String instead, such as with `+`"),
                    );
                    return None;
                }
                // `index` checks the object again; its type is already known.
                let ty = self.index_of(object_type, object, index);
                let plain = self.context.program.types.non_null(object_type);
                if let Type::Class { symbol, .. } = self.get(plain) {
                    if let Some(indexer) = self.context.program.find_member(symbol, "this") {
                        return self.settable(indexer, target.span, false).then_some(ty);
                    }
                }
                Some(ty)
            }
            _ => None,
        }
    }

    /// `object.name = ...`.
    fn assignable_member(&mut self, object: &Expression, name: Span) -> Option<TypeId> {
        let is_this = matches!(object.kind, ExpressionKind::This);
        // `Geo.PI`, `Shape.LIMIT`, `Color.Red`: a member reached through a
        // namespace, a class or an enum, not through a value.
        let qualified = self.final_symbol(object).is_some_and(|symbol| {
            matches!(
                self.context.program.symbol(symbol).kind,
                SymbolKind::Namespace(_)
                    | SymbolKind::Class(_)
                    | SymbolKind::Interface(_)
                    | SymbolKind::Enum(_)
                    | SymbolKind::BuiltinType
            )
        });
        let member = if qualified || matches!(object.kind, ExpressionKind::Base) {
            self.member(object, name, 0)
        } else {
            let receiver = self.expression(object, None);
            if let Type::Anonymous(fields) = self.get(receiver) {
                let text = self.text(name);
                if !fields.iter().any(|(field, _)| field == text) {
                    self.new_field(receiver, name);
                    return None;
                }
            }
            self.member_of(receiver, object, name, 0)
        };
        let ty = match member {
            Member::Value(ty) => ty,
            Member::Method(_) | Member::Overloads(_) => {
                let symbol = self.symbol_at(name)?;
                return self.cannot_assign(symbol, name);
            }
        };
        match self.symbol_at(name) {
            Some(symbol)
                if matches!(
                    self.context.program.symbol(symbol).kind,
                    SymbolKind::Property
                ) =>
            {
                self.settable(symbol, name, is_this).then_some(ty)
            }
            Some(symbol)
                if matches!(self.context.program.symbol(symbol).kind, SymbolKind::Field) =>
            {
                self.readonly(
                    symbol,
                    &Expression {
                        kind: ExpressionKind::Name,
                        span: name,
                    },
                    is_this,
                );
                Some(ty)
            }
            Some(symbol) => self.cannot_assign(symbol, name),
            // A field of an anonymous object, or nothing found (reported).
            None if self.library_property(object) => {
                let text = self.text(name);
                self.report(
                    Diagnostic::error(
                        "E0049",
                        format!("`{text}` cannot be assigned"),
                        name,
                        "this property can only be read",
                    )
                    .with_help("the library computes it; change the value it comes from instead"),
                );
                None
            }
            None => Some(ty),
        }
    }

    /// Is the object of a member a value of a built-in type, whose members
    /// are the library's properties?
    fn library_property(&self, object: &Expression) -> bool {
        let ty = self
            .context
            .program
            .expression_types
            .get(&(self.file, object.span))
            .map(|&ty| self.get(self.context.program.types.non_null(ty)));
        matches!(
            ty,
            Some(
                Type::String | Type::List(_) | Type::Error | Type::Type | Type::Char | Type::Range
            )
        )
    }

    /// E0016: `ana.email = ...` when `ana` has no `email`.
    fn new_field(&mut self, receiver: TypeId, name: Span) {
        let text = self.text(name);
        let shown = self.show(receiver);
        let fields = match self.get(receiver) {
            Type::Anonymous(fields) => fields
                .into_iter()
                .map(|(field, _)| format!("{field} = ..."))
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        self.report(
            Diagnostic::error(
                "E0016",
                format!("cannot add the field `{text}` to an anonymous type"),
                name,
                format!("{shown} has no field `{text}`"),
            )
            .with_help(format!(
                "list every field when you create the object: `new {{ {}, {text} = ... }}`",
                fields.join(", ")
            )),
        );
    }

    /// E0014: a readonly field may be set only by the constructor of its
    /// class, on the object being built (`this.x` or a bare `x`).
    pub(crate) fn readonly(&mut self, field: SymbolId, target: &Expression, on_this: bool) {
        let Some(declaration) = self.tables.fields.get(&field) else {
            return;
        };
        if !declaration.is_readonly {
            return;
        }
        let is_static = declaration.is_static;
        let owner = self.context.program.symbol(field).parent;
        if self.in_constructor && on_this && !is_static && owner == self.class {
            return;
        }
        let name = self.name_of(field).to_string();
        let class = owner
            .map(|owner| self.name_of(owner).to_string())
            .unwrap_or_default();
        let help = match is_static {
            true => format!("give `{name}` its value where it is declared, or remove `readonly` if it has to change later"),
            false => format!("set `{name}` in the constructor of {class}, or remove `readonly` if it has to change later"),
        };
        self.report(
            Diagnostic::error(
                "E0014",
                format!("the readonly field `{name}` is assigned outside the constructor"),
                target.span,
                format!("`{name}` is readonly"),
            )
            .with_help(help),
        );
    }

    /// E0049: a constant, a method, a function or a class on the left of
    /// `=`.
    pub(crate) fn cannot_assign(&mut self, symbol: SymbolId, span: Span) -> Option<TypeId> {
        let name = self.name_of(symbol).to_string();
        let (what, help) = match self.context.program.symbol(symbol).kind {
            SymbolKind::Const => (
                "a constant, which never changes",
                format!("declare `{name}` with `var` if it has to change"),
            ),
            SymbolKind::EnumValue => (
                "an enum value, which never changes",
                "assign to a variable that holds it instead".to_string(),
            ),
            SymbolKind::Method => ("a method", "assign to a variable or a field".to_string()),
            SymbolKind::Function => ("a function", "assign to a variable or a field".to_string()),
            _ => (
                "not a variable",
                "assign to a variable or a field".to_string(),
            ),
        };
        self.report(
            Diagnostic::error(
                "E0049",
                format!("`{name}` cannot be assigned"),
                span,
                format!("`{name}` is {what}"),
            )
            .with_help(help),
        );
        None
    }
}
