//! Properties and indexers (spec chapter 6): the code of their
//! accessors, and what reading and assigning them may do.
//!
//! Entry points: `Checker::accessors` (the bodies of a property or an
//! indexer), `Checker::indexer` (`c[i]` on an object whose class declares
//! one) and `Checker::settable` (whether `p.Name = ...` may assign).
//!
//! A property is read like a field, so phase C sees it as a value of its
//! type wherever it is used. The differences are all about assignment: a
//! property without `set` cannot be assigned, except an auto property in
//! the constructor of its class, which is how it gets its value; and a
//! `private set` can be used only inside the class.

use bazz_syntax::ast::{self, Expression, PropertyBody};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::symbols::SymbolId;
use crate::types::TypeId;

use super::classes::visibility_word;
use super::relations::Bindings;
use super::report::Place;
use super::{Checker, Frame};

impl Checker<'_> {
    /// The bodies of the accessors of a property or an indexer of type
    /// `ty`: a `get` returns a `ty`, a `set` returns nothing and has
    /// `value`, and `=> expression` is a `get` of one expression.
    pub(crate) fn accessors(&mut self, name: &str, body: &PropertyBody, ty: TypeId) {
        let (get, set) = match body {
            PropertyBody::Expression(value) => {
                self.frames
                    .push(Frame::new(format!("the getter of {name}"), Some(ty)));
                self.known.clear();
                let found = self.expression(value, Some(ty));
                self.expect(found, ty, value, Place::Return);
                self.frames.pop();
                return;
            }
            PropertyBody::Accessors { get, set } => (get, set),
        };
        let accessors = [
            (get, format!("the getter of {name}"), ty),
            (set, format!("the setter of {name}"), self.common.nothing),
        ];
        for (accessor, frame, result) in accessors {
            if let Some(block) = accessor
                .as_ref()
                .and_then(|accessor| accessor.body.as_ref())
            {
                self.frames.push(Frame::new(frame, Some(result)));
                self.known.clear();
                self.block(block);
                self.frames.pop();
            }
        }
    }

    /// `c[i]` where the class of `c` declares an indexer: the index must
    /// fit its parameter, and the value has its type, with the class's
    /// type arguments filled in.
    pub(crate) fn indexer(
        &mut self,
        object: TypeId,
        indexer: SymbolId,
        index: &Expression,
    ) -> TypeId {
        let owner = self.context.program.symbol(indexer).parent;
        let map = match owner.and_then(|owner| self.instance_of(object, owner)) {
            Some(instance) => self.arguments_of(instance),
            None => Bindings::new(),
        };
        let Some(declaration) = self.tables.indexers.get(&indexer).copied() else {
            self.expression(index, None);
            return self.common.unknown;
        };
        let parameter = match &declaration.parameter.ty {
            Some(written) => self.written(written),
            None => self.common.unknown,
        };
        let parameter = self.substitute(parameter, &map);
        let found = self.expression(index, Some(parameter));
        self.expect(found, parameter, index, Place::Argument("the indexer"));
        let visible = {
            let program = &self.context.program;
            let target = program.symbol(indexer);
            program.is_visible(target.visibility, target.parent, self.class, self.namespace)
        };
        if !visible {
            let class = owner
                .map(|owner| self.name_of(owner).to_string())
                .unwrap_or_default();
            let word = visibility_word(self.context.program.symbol(indexer).visibility);
            self.report(
                Diagnostic::error(
                    "E0021",
                    format!("the indexer of `{class}` is {word}"),
                    index.span,
                    "it cannot be used from here",
                )
                .with_help(format!("make the indexer `public` in {class}")),
            );
        }
        let ty = self.symbol_type(indexer);
        self.substitute(ty, &map)
    }

    /// Can `member`, a property or an indexer, be assigned here (at `span`)?
    /// It needs a `set` this code can see. An auto property with only a
    /// `get` is set by the constructor of its class, on its own object
    /// (`on_this`), like a readonly field.
    pub(crate) fn settable(&mut self, member: SymbolId, span: Span, on_this: bool) -> bool {
        let property = self.tables.properties.get(&member).copied();
        let body = match (property, self.tables.indexers.get(&member)) {
            (Some(property), _) => &property.body,
            (None, Some(indexer)) => &indexer.body,
            (None, None) => return true,
        };
        let owner = self.context.program.symbol(member).parent;
        // The property may be declared in another file than this code.
        let name = match property {
            Some(_) => self.context.program.symbol(member).name.clone(),
            None => "this[...]".to_string(),
        };
        let (get, set) = match body {
            PropertyBody::Accessors { get, set } => (get.as_ref(), set.as_ref()),
            PropertyBody::Expression(_) => (None, None),
        };
        let Some(set) = set else {
            let auto = get.is_some_and(|get| get.body.is_none());
            if auto && self.in_constructor && on_this && owner == self.class {
                return true;
            }
            self.report(
                Diagnostic::error(
                    "E0049",
                    format!("`{name}` cannot be assigned"),
                    span,
                    format!("`{name}` has no `set`"),
                )
                .with_help(match auto {
                    true => "give it its value in the constructor, or add `set;` to the property",
                    false => "add a `set` accessor, or assign what the value comes from",
                }),
            );
            return false;
        };
        self.visible_setter(set, owner, &name, span)
    }

    /// E0021 for a `private set` (or another narrower `set`) used where
    /// it cannot be seen.
    fn visible_setter(
        &mut self,
        set: &ast::Accessor,
        owner: Option<SymbolId>,
        name: &str,
        span: Span,
    ) -> bool {
        let Some(written) = set.visibility else {
            return true;
        };
        let visibility = match written.kind {
            ast::VisibilityKind::Private => crate::symbols::Visibility::Private,
            ast::VisibilityKind::Protected => crate::symbols::Visibility::Protected,
            ast::VisibilityKind::Internal => crate::symbols::Visibility::Internal,
            ast::VisibilityKind::Public => return true,
        };
        if self
            .context
            .program
            .is_visible(visibility, owner, self.class, self.namespace)
        {
            return true;
        }
        let class = owner
            .map(|owner| self.name_of(owner).to_string())
            .unwrap_or_default();
        let word = visibility_word(visibility);
        self.report(
            Diagnostic::error(
                "E0021",
                format!("the `set` of `{name}` is {word} to {class}"),
                span,
                "it can be read here, but not assigned",
            )
            .with_help(format!(
                "assign it inside {class}, or make the `set` public"
            )),
        );
        false
    }
}
