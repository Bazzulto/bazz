//! What a class promises and must keep: the abstract methods it inherits
//! and the methods of its interfaces (spec chapter 6).
//!
//! Entry point: `Checker::implementations`, called for each class by
//! `classes.rs`.
//!
//! A class that is not abstract must provide every abstract method of its
//! base classes and every method of every interface it implements, the
//! ones its interfaces extend included (E0057). An abstract class may
//! leave them to its derived classes, except the static methods of its
//! interfaces: a static method belongs to the class itself, so nothing
//! derived can provide it in its place. A static interface method is kept
//! by a static method, and an instance one by an instance method. Each
//! method that implements an interface method has exactly its visibility
//! (E0058): code that sees the interface method must see the
//! implementation the same way.

use bazz_syntax::ast;
use bazz_syntax::diagnostic::Diagnostic;

use crate::symbols::{SymbolId, SymbolKind};

use super::classes::visibility_word;
use super::Checker;

impl Checker<'_> {
    /// E0057 and E0058: what a class promises through its abstract bases
    /// and its interfaces.
    pub(crate) fn implementations(&mut self, class: SymbolId, node: &ast::Class) {
        let mut missing = Vec::new();
        let mut missing_static = Vec::new();
        let mut interfaces = Vec::new();
        let mut ancestors = vec![class];
        let mut current = self
            .context
            .program
            .class_info(class)
            .and_then(|info| info.base);
        while let Some(base) = current {
            ancestors.push(base);
            current = self
                .context
                .program
                .class_info(base)
                .and_then(|info| info.base);
        }
        for &ancestor in &ancestors {
            // `Error` and its built-in classes ask nothing of a class.
            let Some(info) = self.context.program.class_info(ancestor).cloned() else {
                continue;
            };
            for (name, &first) in &info.members {
                for member in self.context.program.overloads_of(first) {
                    let is_abstract = self
                        .tables
                        .functions
                        .get(&member)
                        .is_some_and(|(_, function)| function.is_abstract);
                    if is_abstract
                        && ancestor != class
                        && self
                            .implementation(class, member)
                            .is_none_or(|found| found == member)
                    {
                        missing.push(format!("{}.{name}", self.name_of(ancestor)));
                    }
                }
            }
            self.all_interfaces(&info.interfaces, &mut interfaces);
        }
        for interface in interfaces {
            let info = self
                .context
                .program
                .class_info(interface)
                .expect("an interface")
                .clone();
            let mut names: Vec<_> = info.members.iter().collect();
            names.sort();
            for (name, &first) in names {
                for required in self.context.program.overloads_of(first) {
                    let found = match self.context.program.symbol(required).kind {
                        SymbolKind::Property => self.property_implementation(class, required),
                        _ => self.implementation(class, required),
                    };
                    let into = match self.is_static_member(required) {
                        true => &mut missing_static,
                        false => &mut missing,
                    };
                    match found {
                        None => into.push(format!("{}.{name}", self.name_of(interface))),
                        Some(found) => self.implements(class, found, required, into),
                    }
                }
            }
        }
        missing_static.sort();
        missing_static.dedup();
        let name = self.text(node.name);
        if node.is_abstract && !missing_static.is_empty() {
            self.report(
                Diagnostic::error(
                    "E0057",
                    format!("`{name}` does not implement {}", list(&missing_static)),
                    node.name,
                    "a static method belongs to the class itself, so a derived class cannot provide it",
                )
                .with_help(format!(
                    "add the missing static method{} to {name}",
                    if missing_static.len() == 1 { "" } else { "s" }
                )),
            );
        }
        if !node.is_abstract {
            missing.extend(missing_static);
        }
        missing.sort();
        missing.dedup();
        if node.is_abstract || missing.is_empty() {
            return;
        }
        self.report(
            Diagnostic::error(
                "E0057",
                format!("`{name}` does not implement {}", list(&missing)),
                node.name,
                format!("{name} is not abstract, so nothing may be missing"),
            )
            .with_help(format!(
                "add the missing method{} to {name}, or make it `abstract class {name}`",
                if missing.len() == 1 { "" } else { "s" }
            )),
        );
    }

    /// Every interface in `direct`, and the ones they extend.
    pub(crate) fn all_interfaces(&self, direct: &[SymbolId], into: &mut Vec<SymbolId>) {
        for &interface in direct {
            if !into.contains(&interface) {
                into.push(interface);
                if let Some(info) = self.context.program.class_info(interface) {
                    self.all_interfaces(&info.interfaces, into);
                }
            }
        }
    }

    /// The method of `class` or of its base classes with the name and the
    /// parameters of `required`, an abstract or interface method. Its
    /// result is checked by whoever asks: a different one is an override
    /// that does not match (E0055), or a method still missing (E0057).
    pub(crate) fn implementation(
        &mut self,
        class: SymbolId,
        required: SymbolId,
    ) -> Option<SymbolId> {
        let name = self.name_of(required).to_string();
        let own = self
            .context
            .program
            .class_info(class)
            .and_then(|info| info.members.get(&name).copied())
            .map(|first| self.context.program.overloads_of(first))
            .unwrap_or_default();
        let candidates = [own, self.in_base_classes(class, &name)].concat();
        candidates.into_iter().find(|&candidate| {
            matches!(
                self.context.program.symbol(candidate).kind,
                SymbolKind::Method
            ) && self.same_parameters_as(class, candidate, required)
        })
    }

    /// The property of `class` or of its base classes that implements the
    /// interface property `required`: the same name, and the same type
    /// once the interface's type arguments are filled in.
    fn property_implementation(&mut self, class: SymbolId, required: SymbolId) -> Option<SymbolId> {
        let name = self.name_of(required).to_string();
        // `find_member` looks in the interfaces last, so a class that
        // declares no such property finds the interface's own.
        let found = self.context.program.find_member(class, &name)?;
        let program = &self.context.program;
        let owner_is_class = program
            .symbol(found)
            .parent
            .is_some_and(|owner| matches!(program.symbol(owner).kind, SymbolKind::Class(_)));
        if !owner_is_class || !matches!(program.symbol(found).kind, SymbolKind::Property) {
            return None;
        }
        let owner = self.context.program.symbol(required).parent?;
        let this = self.this_type(class);
        let map = match self.instance_of(this, owner) {
            Some(instance) => self.arguments_of(instance),
            None => Default::default(),
        };
        let wanted = self.symbol_type(required);
        let wanted = self.substitute(wanted, &map);
        let have = self.symbol_type(found);
        // An interface property with `set` needs a property that has one.
        let has_set = |property: Option<&&bazz_syntax::ast::Property>| {
            property.is_some_and(|property| {
                matches!(
                    property.body,
                    bazz_syntax::ast::PropertyBody::Accessors { set: Some(_), .. }
                )
            })
        };
        let settable = !has_set(self.tables.properties.get(&required))
            || has_set(self.tables.properties.get(&found));
        (settable && self.same(have, wanted)).then_some(found)
    }

    /// Does `found` implement the interface method `required`? An abstract
    /// one does not; another signature does not (E0057); another
    /// visibility is E0058; `throws` where the interface has none is
    /// E0075.
    pub(crate) fn implements(
        &mut self,
        class: SymbolId,
        found: SymbolId,
        required: SymbolId,
        missing: &mut Vec<String>,
    ) {
        let interface = self.owner_name(required);
        let name = self.name_of(required).to_string();
        let is_abstract = self
            .tables
            .functions
            .get(&found)
            .is_some_and(|(_, function)| function.is_abstract);
        let is_method = matches!(self.context.program.symbol(found).kind, SymbolKind::Method);
        if is_abstract
            || self.is_static_member(found) != self.is_static_member(required)
            || (is_method && !self.same_signature(class, found, required))
        {
            missing.push(format!("{interface}.{name}"));
            return;
        }
        let (own, wanted) = (
            self.context.program.symbol(found).visibility,
            self.context.program.symbol(required).visibility,
        );
        let declared_here = self.context.program.symbol(found).parent == Some(class);
        let required_throws = self
            .context
            .program
            .signatures
            .get(&required)
            .is_some_and(|signature| signature.throws);
        if let Some(&(file, function)) = self.tables.functions.get(&found) {
            // A method the class inherits, marked `throws`, cannot keep the
            // promise of an interface method that is not: it is missing.
            if function.throws.is_some() && !required_throws && !declared_here {
                missing.push(format!("{interface}.{name}"));
                return;
            }
            let here = self.file;
            self.enter(file);
            self.adds_throws(function, required_throws, &format!("{interface}.{name}"));
            self.enter(here);
        }
        if own != wanted && declared_here {
            let word = visibility_word(wanted);
            let site = self
                .context
                .program
                .symbol(found)
                .site
                .expect("a declared method");
            self.report(
                Diagnostic::error(
                    "E0058",
                    format!("`{name}` implements `{interface}.{name}` with another visibility"),
                    site.1,
                    format!("`{interface}.{name}` is {word}"),
                )
                .with_help(format!("make `{name}` {word}, like the interface method")),
            );
        }
    }
}

/// "`A.F`", "`A.F` and `B.G`", "`A.F`, `B.G` and `C.H`".
fn list(names: &[String]) -> String {
    let quoted: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    match quoted.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}
