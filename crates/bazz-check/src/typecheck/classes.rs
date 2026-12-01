//! The rules about classes that need types: overrides, abstract methods,
//! interfaces, static fields and base constructors (spec chapter 6), and
//! the `where` constraints of generic types written in the code (spec
//! chapter 7).
//!
//! Entry points: `Checker::classes`, `Checker::written_type_constraints`
//! and `Checker::base_call_required`.
//!
//! An override must replace a base method the derived class can see
//! (E0036), with the same signature (E0055) and the same visibility
//! (E0040); a method that replaces one without saying `override` is
//! E0056. A class that is not abstract must provide every abstract method
//! it inherits and every method of its interfaces (E0057), each with the
//! visibility of the interface method (E0058).
//!
//! "The same signature" is checked after the generic types are filled in:
//! in `class Version : IComparable<Version>`, the `CompareTo(other: T)` of
//! the interface is `CompareTo(other: Version)`.
//!
//! With overloading (spec chapter 4), a method replaces a base method only
//! when it takes the same parameter types. With other parameters, it is a
//! new overload of the same name, and needs no `override`.

use bazz_syntax::ast::{self, Member};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::symbols::{SymbolId, SymbolKind, Visibility};
use crate::types::{Signature, Type};

use super::relations::Bindings;
use super::Checker;

impl Checker<'_> {
    pub(crate) fn classes(&mut self) {
        let mut classes: Vec<_> = self
            .tables
            .classes
            .iter()
            .map(|(&symbol, &(file, class))| (symbol, file, class))
            .collect();
        classes.sort_by_key(|&(symbol, _, _)| symbol);
        for (symbol, file, class) in classes {
            self.enter(file);
            self.class = Some(symbol);
            self.class_rules(symbol, class);
        }
        self.class = None;
    }

    fn class_rules(&mut self, symbol: SymbolId, class: &ast::Class) {
        for member in &class.members {
            match member {
                Member::Field(field) if field.is_static && !field.is_readonly => {
                    let name = self.text(field.name);
                    self.report(
                        Diagnostic::error(
                            "E0039",
                            format!("the static field `{name}` is not readonly"),
                            field.name,
                            "a static field must be `readonly`",
                        )
                        .with_help("make it `static readonly`, or keep the value in an object and pass the object around"),
                    );
                }
                Member::Method(method) => self.method_rules(symbol, class, method),
                Member::Property(property) if property.is_static => {
                    let settable = matches!(
                        &property.body,
                        ast::PropertyBody::Accessors { set: Some(set), .. } if set.body.is_none()
                    );
                    if settable {
                        let name = self.text(property.name);
                        self.report(
                            Diagnostic::error(
                                "E0039",
                                format!("the static property `{name}` can be set"),
                                property.name,
                                "a static auto property with `set` is a static field that can change",
                            )
                            .with_help("remove `set`, or keep the value in an object and pass the object around"),
                        );
                    }
                }
                Member::Constructor(constructor) => {
                    if let Some(result) = &constructor.result {
                        let ty = self.written(result);
                        if !matches!(self.get(ty), Type::Error | Type::Unknown) {
                            let shown = self.show(ty);
                            self.report(
                                Diagnostic::error("E0043", format!("a constructor cannot return {}", super::report::a(&shown)), result.span, "only `Error` can come here")
                                    .with_help("write `new(...) Error` for a constructor that can fail, or nothing"),
                            );
                        }
                    }
                }
                _ => {}
            }
        }
        if !class
            .members
            .iter()
            .any(|member| matches!(member, Member::Constructor(_)))
        {
            self.base_call_required(class, None);
        }
        self.implementations(symbol, class);
    }

    /// The span of a modifier word written before a method's name.
    fn modifier(&self, method: &ast::Function, word: &str) -> Span {
        let source = &self.files[self.file].source;
        let head = &source[method.span.start..method.name.start];
        match head.find(word) {
            Some(at) => Span::new(method.span.start + at, method.span.start + at + word.len()),
            None => method.name,
        }
    }

    /// E0053 for a modifier that does not fit this method.
    fn misplaced(
        &mut self,
        method: &ast::Function,
        word: &str,
        what: &str,
        label: &str,
        help: &str,
    ) {
        let span = self.modifier(method, word);
        self.report(
            Diagnostic::error(
                "E0053",
                format!("`{word}` does not apply to {what}"),
                span,
                label,
            )
            .with_help(help),
        );
    }

    fn method_rules(&mut self, class: SymbolId, node: &ast::Class, method: &ast::Function) {
        if method.is_abstract {
            if !node.is_abstract {
                let name = self.text(node.name);
                self.misplaced(
                    method,
                    "abstract",
                    "a method of a class that is not abstract",
                    "only an abstract class may hold abstract methods",
                    &format!("make the class `abstract class {name}`, or give the method a body"),
                );
            }
            if method.is_static {
                self.misplaced(
                    method,
                    "abstract",
                    "a static method",
                    "a static method belongs to the class, so nothing overrides it",
                    "remove `abstract`, or `static`",
                );
            }
            if matches!(
                method.visibility.map(|written| written.kind),
                None | Some(ast::VisibilityKind::Private)
            ) {
                self.misplaced(
                    method,
                    "abstract",
                    "a private method",
                    "derived classes could not see it to provide it",
                    "make it `protected abstract`",
                );
            }
        }
        if method.is_override && method.is_static {
            self.misplaced(
                method,
                "override",
                "a static method",
                "a static method belongs to the class, so it replaces nothing",
                "remove `override`, or `static`",
            );
        }
        let Some(symbol) = self.symbol_at(method.name) else {
            return;
        };
        let name = self.text(method.name);
        let candidates = self.in_base_classes(class, name);
        if candidates.is_empty() && self.object_member(name).is_some() {
            self.object_override(symbol, method);
            return;
        }
        // The base method this one replaces: the one with its parameters.
        let replaced = candidates
            .iter()
            .copied()
            .find(|&candidate| self.same_parameters_as(class, symbol, candidate));
        let base = replaced.or_else(|| match method.is_override {
            true => candidates.first().copied(),
            false => None,
        });
        match (method.is_override, base) {
            (true, None) => {
                self.report(
                    Diagnostic::error(
                        "E0055",
                        format!("`{name}` overrides nothing"),
                        method.name,
                        "no base class has a method with this name",
                    )
                    .with_help("check the name, or remove `override`"),
                );
            }
            (true, Some(base)) => self.override_rules(class, symbol, base, method),
            (false, Some(base))
                if !method.is_static && self.is_instance_method(base) && self.sees(base, class) =>
            {
                let owner = self.owner_name(base);
                self.report(
                    Diagnostic::error(
                        "E0056",
                        format!("`{name}` replaces `{owner}.{name}` without `override`"),
                        method.name,
                        format!("{owner} already has a method `{name}`"),
                    )
                    .with_help("write `override` to replace it, or give this method its own name"),
                );
            }
            _ => {}
        }
    }

    /// A method that replaces one every class inherits from `Object`:
    /// `public override function ToString() String`. The same rules as
    /// for any override hold: `override` is written (E0056), and the
    /// signature (E0055) and the visibility, public, are kept (E0040). A
    /// method with other parameters, such as `Equals(other: Point)`, is a
    /// new overload instead.
    fn object_override(&mut self, method: SymbolId, node: &ast::Function) {
        let name = self.name_of(method).to_string();
        let wanted = self.object_member(&name).expect("an Object member");
        let signature = self.context.program.signatures.get(&method).cloned();
        let same_parameters = signature.as_ref().is_none_or(|signature| {
            signature.parameters.len() == wanted.parameters.len()
                && signature
                    .parameters
                    .iter()
                    .zip(&wanted.parameters)
                    .all(|(&left, &right)| self.same(left, right))
        });
        let shown: Vec<String> = wanted.parameters.iter().map(|&ty| self.show(ty)).collect();
        let parameters = match shown.as_slice() {
            [] => String::new(),
            [one] => format!("other: {one}"),
            _ => shown.join(", "),
        };
        let usual = format!(
            "public override function {name}({parameters}) {}",
            self.show(wanted.result)
        );
        if node.is_static || (!same_parameters && !node.is_override) {
            return;
        }
        if !node.is_override {
            self.report(
                Diagnostic::error(
                    "E0056",
                    format!("`{name}` replaces `Object.{name}` without `override`"),
                    node.name,
                    format!("every class inherits `{name}` from Object"),
                )
                .with_help(format!("write `{usual}`")),
            );
            return;
        }
        self.adds_throws(node, false, &format!("Object.{name}"));
        let fits = same_parameters
            && signature.is_none_or(|signature| self.same(signature.result, wanted.result));
        if !fits {
            self.report(
                Diagnostic::error(
                    "E0055",
                    format!("`{name}` does not match the signature of `Object.{name}`"),
                    node.name,
                    "the parameters or the result differ",
                )
                .with_help(format!("write `{usual}`")),
            );
        } else if self.context.program.symbol(method).visibility != Visibility::Public {
            let span = node.visibility.map_or(node.name, |written| written.span);
            self.report(
                Diagnostic::error(
                    "E0040",
                    format!("the override of `{name}` changes its visibility"),
                    span,
                    format!("`Object.{name}` is public"),
                )
                .with_help(format!("keep the same visibility: `{usual}`")),
            );
        }
    }

    /// E0075: a method marked `throws` that replaces one that is not, the
    /// `replaced` method. Code that calls the base method was told it
    /// cannot throw, and the override would break that promise. Dropping
    /// `throws` is fine: the override then promises more.
    pub(crate) fn adds_throws(&mut self, node: &ast::Function, base_throws: bool, replaced: &str) {
        let Some(throws) = node.throws.filter(|_| !base_throws) else {
            return;
        };
        let name = self.text(node.name);
        self.report(
            Diagnostic::error(
                "E0075",
                format!("`{name}` is marked `throws`, but `{replaced}` is not"),
                throws,
                format!("code that calls `{replaced}` does not expect an exception"),
            )
            .with_help(format!(
                "remove `throws` and handle the exception inside `{name}`, or mark `{replaced}` `throws` too"
            )),
        );
    }

    pub(crate) fn is_instance_method(&self, member: SymbolId) -> bool {
        matches!(self.context.program.symbol(member).kind, SymbolKind::Method)
            && !self.is_static_member(member)
    }

    pub(crate) fn sees(&self, member: SymbolId, class: SymbolId) -> bool {
        let program = &self.context.program;
        let target = program.symbol(member);
        program.is_visible(
            target.visibility,
            target.parent,
            Some(class),
            self.namespace,
        )
    }

    pub(crate) fn owner_name(&self, member: SymbolId) -> String {
        let owner = self
            .context
            .program
            .symbol(member)
            .parent
            .expect("a member");
        self.name_of(owner).to_string()
    }

    /// The members called `name` of the base classes of `class`, every
    /// overload, nearest class first.
    pub(crate) fn in_base_classes(&self, class: SymbolId, name: &str) -> Vec<SymbolId> {
        let program = &self.context.program;
        let mut found = Vec::new();
        let mut current = program.class_info(class).and_then(|info| info.base);
        while let Some(base) = current {
            let Some(info) = program.class_info(base) else {
                break;
            };
            if let Some(&member) = info.members.get(name) {
                found.extend(program.overloads_of(member));
            }
            current = info.base;
        }
        found
    }

    fn override_rules(
        &mut self,
        class: SymbolId,
        method: SymbolId,
        base: SymbolId,
        node: &ast::Function,
    ) {
        let name = self.name_of(method).to_string();
        let owner = self.owner_name(base);
        let here = self.name_of(class).to_string();
        if !self.is_instance_method(base) {
            self.report(
                Diagnostic::error("E0055", format!("`{name}` overrides nothing"), node.name, format!("`{owner}.{name}` is not an instance method"))
                    .with_help("only an instance method of a base class can be overridden; give this one its own name"),
            );
            return;
        }
        if !self.sees(base, class) {
            let visibility = self.context.program.symbol(base).visibility;
            let label = match visibility {
                Visibility::Private => format!("`{owner}.{name}` is private to {owner}"),
                _ => format!("`{owner}.{name}` is internal to its namespace"),
            };
            self.report(
                Diagnostic::error("E0036", format!("`{name}` overrides a method that {here} cannot see"), node.name, label)
                    .with_help(format!("make `{name}` protected in {owner}, or drop `override` and give this method its own name")),
            );
            return;
        }
        if !self.same_signature(class, method, base) {
            self.report(
                Diagnostic::error(
                    "E0055",
                    format!("`{name}` does not match the signature of `{owner}.{name}`"),
                    node.name,
                    "the parameters or the result differ",
                )
                .with_help(format!(
                    "write the same parameters and result as `{owner}.{name}`"
                )),
            );
            return;
        }
        let base_throws = self
            .context
            .program
            .signatures
            .get(&base)
            .is_some_and(|signature| signature.throws);
        self.adds_throws(node, base_throws, &format!("{owner}.{name}"));
        let (own, wanted) = (
            self.context.program.symbol(method).visibility,
            self.context.program.symbol(base).visibility,
        );
        if own != wanted {
            let word = visibility_word(wanted);
            let span = node.visibility.map_or(node.name, |written| written.span);
            let source = &self.files[self.file].source;
            let head = &source[node.span.start
                ..node
                    .body
                    .as_ref()
                    .map_or(node.span.end, |body| body.span.start)];
            let head = match node.visibility {
                Some(written) => head.trim_end().replacen(written.span.text(source), word, 1),
                None => format!("{word} {}", head.trim_end()),
            };
            self.report(
                Diagnostic::error(
                    "E0040",
                    format!("the override of `{name}` changes its visibility"),
                    span,
                    format!("`{owner}.{name}` is {word}"),
                )
                .with_help(format!("keep the same visibility: `{head}`")),
            );
        }
    }

    /// The signature of `member` as `class` sees it: the type arguments of
    /// its class filled in, and its own type parameters renamed to `like`'s.
    fn seen_from(
        &mut self,
        class: SymbolId,
        member: SymbolId,
        like: &[SymbolId],
    ) -> Option<Signature> {
        let signature = self.context.program.signatures.get(&member)?.clone();
        let owner = self.context.program.symbol(member).parent?;
        let this = self.this_type(class);
        let mut map = match self.instance_of(this, owner) {
            Some(instance) => self.arguments_of(instance),
            None => Bindings::new(),
        };
        if signature.type_parameters.len() != like.len() {
            return None;
        }
        for (&from, &to) in signature.type_parameters.iter().zip(like) {
            map.insert(from, self.intern(Type::Parameter(to)));
        }
        Some(Signature {
            type_parameters: like.to_vec(),
            parameters: signature
                .parameters
                .iter()
                .map(|&ty| self.substitute(ty, &map))
                .collect(),
            result: self.substitute(signature.result, &map),
            params: signature.params,
            throws: signature.throws,
        })
    }

    /// Do `method` of `class` and `other`, a method of a base or an
    /// interface, take the same parameters and give the same result?
    pub(crate) fn same_signature(
        &mut self,
        class: SymbolId,
        method: SymbolId,
        other: SymbolId,
    ) -> bool {
        self.compare_signatures(class, method, other)
            .is_none_or(|(parameters, result)| parameters && result)
    }

    /// Do they take the same parameters, whatever their results?
    pub(crate) fn same_parameters_as(
        &mut self,
        class: SymbolId,
        method: SymbolId,
        other: SymbolId,
    ) -> bool {
        self.compare_signatures(class, method, other)
            .is_none_or(|(parameters, _)| parameters)
    }

    /// Whether the parameters, and the results, of two methods are the
    /// same, as `class` sees them. `None` when `method` has no signature
    /// (a mistake already reported).
    fn compare_signatures(
        &mut self,
        class: SymbolId,
        method: SymbolId,
        other: SymbolId,
    ) -> Option<(bool, bool)> {
        let own = self.context.program.signatures.get(&method).cloned()?;
        let Some(seen) = self.seen_from(class, other, &own.type_parameters) else {
            return Some((false, false));
        };
        let parameters = own.parameters.len() == seen.parameters.len()
            && own.params == seen.params
            && own
                .parameters
                .iter()
                .zip(&seen.parameters)
                .all(|(&left, &right)| self.same(left, right));
        Some((parameters, self.same(own.result, seen.result)))
    }

    /// E0034 for the type arguments written in the code: `new
    /// SortedList<Shape>()` when Shape is not `IComparable<Shape>`.
    pub(crate) fn written_type_constraints(&mut self) {
        let mut written: Vec<_> = self
            .context
            .program
            .written_types
            .iter()
            .map(|(&site, &ty)| (site, ty))
            .collect();
        written.sort_by_key(|&((file, span), _)| (file, span.start, span.end));
        for ((file, span), ty) in written {
            let (Type::Class { symbol, arguments } | Type::Interface { symbol, arguments }) =
                self.get(ty)
            else {
                continue;
            };
            let parameters = self
                .context
                .program
                .class_info(symbol)
                .map(|info| info.type_parameters.clone())
                .unwrap_or_default();
            let map: Bindings = parameters
                .iter()
                .copied()
                .zip(arguments.iter().copied())
                .collect();
            self.enter(file);
            for (&parameter, &argument) in parameters.iter().zip(&arguments) {
                for written in self
                    .tables
                    .constraints
                    .get(&parameter)
                    .cloned()
                    .unwrap_or_default()
                {
                    let constraint = self.substitute(written, &map);
                    if !self.fits(argument, constraint) {
                        let owner = self.name_of(symbol).to_string();
                        self.unmet_constraint(
                            &owner,
                            parameter,
                            argument,
                            (written, constraint),
                            span,
                        );
                    }
                }
            }
        }
    }
}

pub(crate) fn visibility_word(visibility: Visibility) -> &'static str {
    match visibility {
        Visibility::Private => "private",
        Visibility::Protected => "protected",
        Visibility::Internal => "internal",
        Visibility::Public => "public",
    }
}
