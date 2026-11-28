//! What a class promises and must keep: the abstract methods it inherits
//! and the methods of its interfaces (spec chapter 6).
//!
//! Entry point: `Checker::implementations`, called for each class by
//! `classes.rs`.
//!
//! A class that is not abstract must provide every abstract method of its
//! base classes and every method of every interface it implements, the
//! ones its interfaces extend included (E0057). An abstract class may
//! leave them to its derived classes. Each method that implements an
//! interface method has exactly its visibility (E0058): code that sees
//! the interface method must see the implementation the same way.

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
            let info = self
                .context
                .program
                .class_info(ancestor)
                .expect("a class")
                .clone();
            for (name, &member) in &info.members {
                let is_abstract = self
                    .tables
                    .functions
                    .get(&member)
                    .is_some_and(|(_, function)| function.is_abstract);
                if is_abstract
                    && ancestor != class
                    && self
                        .implementation(class, name)
                        .is_none_or(|found| found == member)
                {
                    missing.push(format!("{}.{name}", self.name_of(ancestor)));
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
            for (name, &required) in names {
                match self.implementation(class, name) {
                    None => missing.push(format!("{}.{name}", self.name_of(interface))),
                    Some(found) => self.implements(class, found, required, &mut missing),
                }
            }
        }
        missing.sort();
        missing.dedup();
        if node.is_abstract || missing.is_empty() {
            return;
        }
        let name = self.text(node.name);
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

    /// The method of `class` or of its base classes called `name`.
    pub(crate) fn implementation(&self, class: SymbolId, name: &str) -> Option<SymbolId> {
        let program = &self.context.program;
        program
            .class_info(class)?
            .members
            .get(name)
            .copied()
            .or_else(|| self.in_base_classes(class, name))
            .filter(|&member| matches!(program.symbol(member).kind, SymbolKind::Method))
    }

    /// Does `found` implement the interface method `required`? An abstract
    /// one does not; another signature does not (E0057); another
    /// visibility is E0058.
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
        if is_abstract
            || self.is_static_member(found)
            || !self.same_signature(class, found, required)
        {
            missing.push(format!("{interface}.{name}"));
            return;
        }
        let (own, wanted) = (
            self.context.program.symbol(found).visibility,
            self.context.program.symbol(required).visibility,
        );
        let declared_here = self.context.program.symbol(found).parent == Some(class);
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
