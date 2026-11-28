//! Phase A, the members: what each class, struct, interface and enum
//! holds, by name.
//!
//! Entry points: `Collector::class_body`, `interface_body` and
//! `enum_body`, called by `item` for each declaration; `add_unique`, which
//! every list of names goes through, and reports a name declared twice
//! (E0018) unless the two are overloads.

use std::collections::HashMap;

use bazz_syntax::ast::{self, Member, VisibilityKind};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use super::Collector;
use crate::naming;
use crate::symbols::{ClassInfo, SymbolId, SymbolKind, Visibility};

impl Collector<'_> {
    /// May `second` be an overload of `first`? Two functions, or two
    /// methods, may share a name; anything else may not (spec chapter 4).
    /// Whether their parameters differ is checked in phase C.
    pub(super) fn overloads(&self, first: SymbolId, second: SymbolId) -> bool {
        let program = &self.context.program;
        let callable = |id| {
            matches!(
                program.symbol(id).kind,
                SymbolKind::Function | SymbolKind::Method
            )
        };
        callable(first) && callable(second)
    }

    /// Adds `id` to `names`: as a new name, as an overload of a method of
    /// the same name, or, for anything else, as a duplicate (E0018).
    pub(super) fn add_unique(
        &mut self,
        names: &mut HashMap<String, SymbolId>,
        span: Span,
        id: SymbolId,
    ) {
        let text = self.text(span).to_string();
        let Some(&first) = names.get(&text) else {
            names.insert(text, id);
            return;
        };
        if self.overloads(first, id) {
            let program = &mut self.context.program;
            program
                .overloads
                .entry(first)
                .or_insert_with(|| vec![first])
                .push(id);
            return;
        }
        let site = self
            .context
            .program
            .symbol(first)
            .site
            .expect("declared here");
        self.duplicate(span, &text, site);
    }

    /// The type parameters of a class or an interface, each a symbol.
    pub(super) fn type_parameters(&mut self, owner: SymbolId, spans: &[Span]) -> Vec<SymbolId> {
        let mut seen = HashMap::new();
        let mut parameters = Vec::new();
        for &span in spans {
            self.naming(span, &naming::TYPE_PARAMETER);
            let id = self.symbol(
                span,
                SymbolKind::TypeParameter,
                Visibility::Public,
                Some(owner),
            );
            self.add_unique(&mut seen, span, id);
            parameters.push(id);
        }
        parameters
    }

    /// The members of a class or a struct. Each starts private unless it
    /// says otherwise (spec chapter 6). Constructors have no name; phase C
    /// checks that two of them differ in their parameters.
    pub(super) fn class_body(&mut self, class: SymbolId, node: &ast::Class) -> ClassInfo {
        let mut info = ClassInfo {
            type_parameters: self.type_parameters(class, &node.type_parameters),
            is_struct: node.is_struct,
            ..ClassInfo::default()
        };
        for member in &node.members {
            let (name, kind, written, rule) = match member {
                Member::Field(field) => {
                    let rule = match field.is_static && field.is_readonly {
                        true => &naming::STATIC_READONLY_FIELD,
                        false => &naming::FIELD,
                    };
                    (field.name, SymbolKind::Field, field.visibility, rule)
                }
                Member::Method(method) => (
                    method.name,
                    SymbolKind::Method,
                    method.visibility,
                    &naming::METHOD,
                ),
                Member::Const(constant) => (
                    constant.name,
                    SymbolKind::Const,
                    constant.visibility,
                    &naming::CONSTANT,
                ),
                Member::Property(property) => (
                    property.name,
                    SymbolKind::Property,
                    property.visibility,
                    &naming::PROPERTY,
                ),
                Member::Indexer(indexer) => {
                    let visibility = member_visibility(indexer.visibility);
                    let id = self.symbol(
                        indexer.keyword,
                        SymbolKind::Indexer,
                        visibility,
                        Some(class),
                    );
                    self.add_unique(&mut info.members, indexer.keyword, id);
                    continue;
                }
                Member::Constructor(_) => continue,
            };
            if node.is_struct {
                self.protected_in_struct(written);
            }
            self.naming(name, rule);
            let id = self.symbol(name, kind, member_visibility(written), Some(class));
            self.add_unique(&mut info.members, name, id);
        }
        info
    }

    /// E0053: `protected` opens a member to derived classes, and nothing
    /// derives from a struct.
    fn protected_in_struct(&mut self, written: Option<ast::Visibility>) {
        let Some(written) = written.filter(|written| written.kind == VisibilityKind::Protected)
        else {
            return;
        };
        self.report(
            Diagnostic::error(
                "E0053",
                "`protected` does not apply to a member of a struct",
                written.span,
                "nothing derives from a struct",
            )
            .with_help("use `private`, `internal` or `public`"),
        );
    }

    /// The methods and properties of an interface. Each is public unless it
    /// is marked `internal` (spec chapter 6); the parser already reported
    /// any other modifier.
    pub(super) fn interface_body(
        &mut self,
        interface: SymbolId,
        node: &ast::Interface,
    ) -> ClassInfo {
        let mut info = ClassInfo {
            type_parameters: self.type_parameters(interface, &node.type_parameters),
            ..ClassInfo::default()
        };
        let methods = node.methods.iter().map(|method| {
            (
                method.name,
                method.visibility,
                SymbolKind::Method,
                &naming::METHOD,
            )
        });
        let properties = node.properties.iter().map(|property| {
            (
                property.name,
                property.visibility,
                SymbolKind::Property,
                &naming::PROPERTY,
            )
        });
        for (name, written, kind, rule) in methods.chain(properties) {
            self.naming(name, rule);
            let visibility = match written.map(|written| written.kind) {
                Some(VisibilityKind::Internal) => Visibility::Internal,
                _ => Visibility::Public,
            };
            let id = self.symbol(name, kind, visibility, Some(interface));
            self.add_unique(&mut info.members, name, id);
        }
        info
    }

    /// The values and methods of an enum. Its values are public, as in C#:
    /// an enum exists to name them. Its methods start private, like a
    /// class's.
    pub(super) fn enum_body(&mut self, owner: SymbolId, node: &ast::Enum) -> ClassInfo {
        let mut info = ClassInfo::default();
        for value in &node.values {
            self.naming(value.name, &naming::ENUM_VALUE);
            let id = self.symbol(
                value.name,
                SymbolKind::EnumValue,
                Visibility::Public,
                Some(owner),
            );
            self.add_unique(&mut info.members, value.name, id);
        }
        for method in &node.methods {
            self.naming(method.name, &naming::METHOD);
            let visibility = member_visibility(method.visibility);
            let id = self.symbol(method.name, SymbolKind::Method, visibility, Some(owner));
            self.add_unique(&mut info.members, method.name, id);
        }
        info
    }
}

/// The visibility of a member: private unless it says otherwise.
fn member_visibility(written: Option<ast::Visibility>) -> Visibility {
    match written.map(|written| written.kind) {
        None | Some(VisibilityKind::Private) => Visibility::Private,
        Some(VisibilityKind::Protected) => Visibility::Protected,
        Some(VisibilityKind::Internal) => Visibility::Internal,
        Some(VisibilityKind::Public) => Visibility::Public,
    }
}
