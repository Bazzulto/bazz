//! Imports: what each `import` line brings in, the graph of which
//! namespace imports which, its cycles, and the imports nothing uses.
//!
//! Entry points: `Walker::import` resolves one `import` line, at the top of
//! a file or inside a block; `finish` runs once every name is resolved and
//! reports cycles (E0023) and unused imports (W0002). Name lookup reads the
//! resolved imports in `lookup.rs`. The rules come from spec chapter 11.
//!
//! The parser cannot tell `import A.B` (a whole namespace) from `import
//! A.B.X` (one name of `A.B`): both are dotted names. Here the namespaces
//! are known, so the path is read as a namespace first, and as a namespace
//! followed by one name only when it is not a namespace itself.

use std::collections::HashMap;

use bazz_syntax::ast::{self, ImportKind};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::resolve::Walker;
use crate::symbols::{NamespaceId, Site, SymbolId, Visibility};
use crate::{Context, ParsedFile};

/// The position of an import in `Context::imports`.
pub(crate) type ImportId = usize;

/// One import, or one name of a selective import: each name of
/// `import A.B.{X, Y}` is an `Import` of its own, so W0002 can point at
/// the one name nothing uses.
pub(crate) struct Import {
    /// What W0002 underlines: the `import` line, or the one listed name.
    pub(crate) site: Site,
    /// The path as written, such as `Bazzulto.Geometry`, or the listed
    /// name, for messages.
    pub(crate) path: String,
    /// True for one name of a `{X, Y}` list.
    pub(crate) listed: bool,
    pub(crate) target: Target,
    /// Set when a lookup finds a name through this import.
    pub(crate) used: bool,
}

/// What an import brings in.
pub(crate) enum Target {
    /// `import A.B`: every public name of `A.B`, bare or qualified with
    /// `B.` or `A.B.`.
    Whole(NamespaceId),
    /// `import A.B as N`: nothing bare, only `N.Circle`.
    Alias {
        namespace: NamespaceId,
        name: String,
    },
    /// `import A.B.{X, Y}`, `import A.B.X` and `import A.B.X as Z`: these
    /// names, each under the name it is used by.
    Names(Vec<(String, SymbolId)>),
    /// An import that could not be resolved. It was reported; it brings in
    /// nothing and is never reported as unused.
    Broken,
}

/// "Namespace `from` imports namespace `to`, at `site`." The edges of the
/// import graph, checked for cycles at the end.
pub(crate) struct ImportEdge {
    from: NamespaceId,
    to: NamespaceId,
    site: Site,
}

impl Walker<'_> {
    /// Resolves the import at `span` and returns its ids: one, or one per
    /// listed name. The caller decides where they are visible: in the whole
    /// file, or in one block.
    pub(crate) fn import(&mut self, import: &ast::Import, span: Span) -> Vec<ImportId> {
        let segments: Vec<&str> = import.path.segments.iter().map(|&s| self.text(s)).collect();
        let full = segments.join(".");
        let namespace = self.context.namespaces_by_name.get(&full).copied();
        // The target, and the namespace it comes from for the import graph.
        let (target, to) = match (&import.kind, namespace) {
            (ImportKind::Whole, Some(namespace)) => (Target::Whole(namespace), Some(namespace)),
            (ImportKind::Alias(alias), Some(namespace)) => {
                self.record(*alias, self.context.program.namespace(namespace).symbol);
                let name = self.text(*alias).to_string();
                (Target::Alias { namespace, name }, Some(namespace))
            }
            (ImportKind::Selective(names), Some(namespace)) => {
                self.import_edge(namespace, span);
                let mut ids = Vec::new();
                for &name in names {
                    if let Some(found) = self.imported_name(namespace, name, name) {
                        let path = found.0.clone();
                        ids.push(self.add_import(name, path, true, Target::Names(vec![found])));
                    }
                }
                return ids;
            }
            (ImportKind::Selective(_), None) => {
                (self.unknown_namespace(&full, import.path.span), None)
            }
            // `import A.B.X` or `import A.B.X as Z`: one name of `A.B`.
            (kind, None) => {
                let (&name, qualifier) = import
                    .path
                    .segments
                    .split_last()
                    .expect("a path has a name");
                // The global namespace has no name, so `import X` alone
                // never means "X of the global namespace".
                let prefix = segments[..qualifier.len()].join(".");
                let found = self.context.namespaces_by_name.get(&prefix).copied();
                match found.filter(|_| !qualifier.is_empty()) {
                    Some(namespace) => {
                        let used_as = match kind {
                            ImportKind::Alias(alias) => *alias,
                            _ => name,
                        };
                        let found = self.imported_name(namespace, name, used_as);
                        (Target::Names(found.into_iter().collect()), Some(namespace))
                    }
                    None => (self.unknown_namespace(&full, import.path.span), None),
                }
            }
        };
        // Every name of it was reported already: nothing to call unused.
        let target = match target {
            Target::Names(names) if names.is_empty() => Target::Broken,
            target => target,
        };
        if let Some(to) = to {
            self.import_edge(to, span);
        }
        vec![self.add_import(span, full, false, target)]
    }

    fn import_edge(&mut self, to: NamespaceId, span: Span) {
        self.context.import_edges.push(ImportEdge {
            from: self.namespace,
            to,
            site: (self.file, span),
        });
    }

    fn add_import(&mut self, span: Span, path: String, listed: bool, target: Target) -> ImportId {
        self.context.imports.push(Import {
            site: (self.file, span),
            path,
            listed,
            target,
            used: false,
        });
        self.context.imports.len() - 1
    }

    /// One name brought in by a selective or one-name import: it must
    /// exist (E0010) and be public, unless it is in this very namespace
    /// (E0021). It is used by the name `used_as`.
    fn imported_name(
        &mut self,
        namespace: NamespaceId,
        name: Span,
        used_as: Span,
    ) -> Option<(String, SymbolId)> {
        let text = self.text(name);
        let found = self
            .context
            .program
            .namespace(namespace)
            .declarations
            .get(text)
            .copied();
        let Some(symbol) = found else {
            self.not_in_namespace(namespace, name);
            return None;
        };
        let visible = self.context.program.symbol(symbol).visibility == Visibility::Public
            || namespace == self.namespace;
        if !visible {
            self.hidden(symbol, name);
            return None;
        }
        self.record(name, symbol);
        self.record(used_as, symbol);
        Some((self.text(used_as).to_string(), symbol))
    }

    /// E0020: no file declares the namespace `name`.
    fn unknown_namespace(&mut self, name: &str, span: Span) -> Target {
        self.report(
            Diagnostic::error(
                "E0020",
                format!("the namespace `{name}` does not exist"),
                span,
                "no file of the program declares this namespace",
            )
            .with_help(format!(
                "check the spelling; a namespace exists once a file starts with `namespace {name}`"
            )),
        );
        Target::Broken
    }
}

/// The checks that need every import of the program: cycles and unused
/// imports. They run after every name is resolved, because only then is
/// it known which imports were used.
pub(crate) fn finish(files: &[ParsedFile], context: &mut Context) {
    report_cycles(context);
    let unused: Vec<(Site, String, bool)> = context
        .imports
        .iter()
        .filter(|import| !import.used && !matches!(import.target, Target::Broken))
        .map(|import| (import.site, import.path.clone(), import.listed))
        .collect();
    for (site, path, listed) in unused {
        let diagnostic = if listed {
            Diagnostic::warning(
                "W0002",
                format!("`{path}` is imported but never used"),
                site.1,
                "nothing here uses it",
            )
            .with_help(format!("remove `{path}` from the import"))
        } else {
            let line = site.1.text(&files[site.0].source);
            Diagnostic::warning(
                "W0002",
                format!("the import of `{path}` is never used"),
                site.1,
                "no name here comes from it",
            )
            .with_help(format!("remove `{line}`"))
        };
        context.report(site.0, diagnostic);
    }
}

/// E0023: namespaces that import each other, directly or through others.
///
/// It is a depth-first search: from each namespace, follow its imports as
/// deep as they go, keeping the path walked so far. An import that leads
/// back into that path closes a cycle, and the path from there is the
/// cycle to show. A namespace whose imports were all followed is "done"
/// and never walked again, so each cycle is reported once.
fn report_cycles(context: &mut Context) {
    let mut edges: HashMap<NamespaceId, Vec<(NamespaceId, Site)>> = HashMap::new();
    for edge in &context.import_edges {
        edges
            .entry(edge.from)
            .or_default()
            .push((edge.to, edge.site));
    }
    let mut starts: Vec<NamespaceId> = edges.keys().copied().collect();
    starts.sort_by_key(|&id| context.program.namespace(id).name.clone());
    let mut done = Vec::new();
    let mut found = Vec::new();
    for start in starts {
        let mut path = Vec::new();
        walk(start, &edges, &mut path, &mut done, &mut found);
    }
    for (cycle, site) in found {
        let names: Vec<&str> = cycle
            .iter()
            .map(|&id| context.program.namespace_name(id))
            .collect();
        let diagnostic = Diagnostic::error(
            "E0023",
            format!(
                "namespaces import each other in a cycle: {}",
                names.join(" -> ")
            ),
            site.1,
            "this import closes the cycle",
        )
        .with_help("move what they share to a third namespace that both import");
        context.report(site.0, diagnostic);
    }
}

fn walk(
    namespace: NamespaceId,
    edges: &HashMap<NamespaceId, Vec<(NamespaceId, Site)>>,
    path: &mut Vec<NamespaceId>,
    done: &mut Vec<NamespaceId>,
    found: &mut Vec<(Vec<NamespaceId>, Site)>,
) {
    if done.contains(&namespace) {
        return;
    }
    path.push(namespace);
    for &(to, site) in edges.get(&namespace).into_iter().flatten() {
        if let Some(position) = path.iter().position(|&id| id == to) {
            let mut cycle = path[position..].to_vec();
            cycle.push(to);
            found.push((cycle, site));
        } else {
            walk(to, edges, path, done, found);
        }
    }
    path.pop();
    done.push(namespace);
}

#[cfg(test)]
mod tests;
