//! Completion: what you can type at the cursor.
//!
//! Entry points: `members` (after a `.`), `scope` (a plain name),
//! `namespaces` (after `import`).
//!
//! Three situations, three sources:
//!
//! - after `value.`: the members of the value's type, from the checker's
//!   `expression_types` for the receiver. The text being typed does not
//!   parse (`list.` has no name after the dot), so the server first puts a
//!   placeholder name there and checks that copy (`server.rs`);
//! - a plain name: the keywords, the locals and parameters in scope, the
//!   members of the class you are in, and the declarations the file can
//!   see;
//! - after `import`: the namespaces of the program and of the library.

use std::collections::HashSet;

use bazz_check::library::{self, Declared};
use bazz_check::symbols::{NamespaceId, Program, SymbolId, SymbolKind, Visibility};
use bazz_check::types::Type;
use bazz_syntax::ast::{self, Expression, ExpressionKind, Item, Member, StatementKind};
use bazz_syntax::span::Span;
use bazz_syntax::token::Keyword;
use lsp_types::{CompletionItem, CompletionItemKind, InsertTextFormat};

use crate::describe::{Described, Format};
use crate::index::{library_index, FileIndex, Indexes};
use crate::lookup::{describe, member_name_span, receiver_owner};
use crate::workspace::Analysis;

/// What the client accepts.
#[derive(Clone, Copy)]
pub struct Options {
    pub format: Format,
    /// The client said it renders snippets (`snippetSupport`): only then
    /// does a call insert its parentheses with the cursor between them.
    pub snippets: bool,
}

fn item(label: &str, kind: CompletionItemKind, sort: &str) -> CompletionItem {
    CompletionItem {
        label: label.to_string(),
        kind: Some(kind),
        sort_text: Some(format!("{sort}_{label}")),
        ..CompletionItem::default()
    }
}

fn with_description(
    mut item: CompletionItem,
    described: &Described,
    options: Options,
) -> CompletionItem {
    item.detail = Some(described.header.clone());
    item.documentation = described
        .documentation(options.format)
        .map(|text| options.format.documentation(text));
    item
}

fn callable(mut item: CompletionItem, has_parameters: bool, options: Options) -> CompletionItem {
    if options.snippets {
        let name = item.label.clone();
        item.insert_text = Some(match has_parameters {
            true => format!("{name}($0)"),
            false => format!("{name}()"),
        });
        item.insert_text_format = Some(InsertTextFormat::SNIPPET);
    }
    item
}

fn kind_of(kind: &SymbolKind) -> CompletionItemKind {
    match kind {
        SymbolKind::Class(_) | SymbolKind::BuiltinType => CompletionItemKind::CLASS,
        SymbolKind::Interface(_) => CompletionItemKind::INTERFACE,
        SymbolKind::Enum(_) => CompletionItemKind::ENUM,
        SymbolKind::EnumValue => CompletionItemKind::ENUM_MEMBER,
        SymbolKind::Function => CompletionItemKind::FUNCTION,
        SymbolKind::Method => CompletionItemKind::METHOD,
        SymbolKind::Field => CompletionItemKind::FIELD,
        SymbolKind::Property | SymbolKind::Indexer => CompletionItemKind::PROPERTY,
        SymbolKind::Const => CompletionItemKind::CONSTANT,
        SymbolKind::TypeParameter => CompletionItemKind::TYPE_PARAMETER,
        SymbolKind::Namespace(_) => CompletionItemKind::MODULE,
        SymbolKind::Variable | SymbolKind::Parameter => CompletionItemKind::VARIABLE,
    }
}

/// The members offered after `object.`, where `name_start` is where the
/// name after the dot begins in `file`.
pub fn members(
    analysis: &Analysis,
    file: usize,
    name_start: usize,
    options: Options,
) -> Vec<CompletionItem> {
    let parsed = &analysis.result.files[file];
    let source = parsed.source.as_str();
    let index = FileIndex::build(&parsed.ast, source);
    let Some(object) = index
        .members
        .iter()
        .find_map(|expression| match &expression.kind {
            ExpressionKind::Member { object, name } if name.start == name_start => Some(object),
            _ => None,
        })
    else {
        return Vec::new();
    };
    let program = &analysis.result.program;
    let mut indexes = Indexes::new(&analysis.result.files);
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    let current = index
        .class_at(name_start)
        .and_then(|name| program.resolutions.get(&(file, name)).copied());
    let namespace = file_namespace(analysis, file);
    // `Circle.` and `Color.` list static members; `circle.` the others.
    let named = program
        .resolutions
        .get(&(file, object.span))
        .map(|&symbol| (symbol, program.symbol(symbol)));
    if let Some((symbol, data)) = named {
        match data.kind {
            SymbolKind::Namespace(id) => {
                let mut declared: Vec<_> = program
                    .namespace(id)
                    .declarations
                    .values()
                    .copied()
                    .collect();
                declared.sort();
                for symbol in declared {
                    let data = program.symbol(symbol);
                    if seen.insert(data.name.clone())
                        && program.is_visible(data.visibility, data.parent, current, namespace)
                    {
                        items.push(with_description(
                            item(&data.name, kind_of(&data.kind), "2"),
                            &describe(analysis, &mut indexes, symbol),
                            options,
                        ));
                    }
                }
                return items;
            }
            SymbolKind::Class(_) | SymbolKind::Interface(_) | SymbolKind::Enum(_) => {
                class_members(
                    analysis,
                    &mut indexes,
                    symbol,
                    Some(true),
                    current,
                    namespace,
                    options,
                    &mut seen,
                    &mut items,
                );
                return items;
            }
            SymbolKind::BuiltinType => {
                library_items(
                    analysis, file, object, source, true, options, &mut seen, &mut items,
                );
                return items;
            }
            _ => {}
        }
    }
    let Some(&ty) = program.expression_types.get(&(file, object.span)) else {
        return items;
    };
    let ty = program.types.non_null(ty);
    match program.types.get(ty) {
        Type::Class { symbol, .. } | Type::Interface { symbol, .. } | Type::Enum(symbol) => {
            class_members(
                analysis,
                &mut indexes,
                *symbol,
                Some(false),
                current,
                namespace,
                options,
                &mut seen,
                &mut items,
            );
            // Everything derives from `Object`: `ToString`, `Equals`.
            library_items_of("Object", false, options, &mut seen, &mut items);
        }
        Type::Anonymous(fields) => {
            for (name, field) in fields {
                let mut entry = item(name, CompletionItemKind::FIELD, "1");
                entry.detail = Some(format!(
                    "{name}: {}",
                    program.types.display(*field, program)
                ));
                items.push(entry);
            }
        }
        _ => library_items(
            analysis, file, object, source, false, options, &mut seen, &mut items,
        ),
    }
    items
}

/// The members of a class of the program (or of the library, when it is
/// declared like one) and of its bases. `want_static` is `Some(true)` for
/// `Class.`, `Some(false)` for `value.` and `None` inside the class.
#[allow(clippy::too_many_arguments)]
fn class_members(
    analysis: &Analysis,
    indexes: &mut Indexes,
    class: SymbolId,
    want_static: Option<bool>,
    from_class: Option<SymbolId>,
    from_namespace: NamespaceId,
    options: Options,
    seen: &mut HashSet<String>,
    items: &mut Vec<CompletionItem>,
) {
    let program = &analysis.result.program;
    let Some(info) = program.class_info(class) else {
        return;
    };
    let mut names: Vec<(&String, &SymbolId)> = info.members.iter().collect();
    names.sort();
    for (name, &member) in names {
        let data = program.symbol(member);
        if name == "this"
            || !program.is_visible(data.visibility, data.parent, from_class, from_namespace)
        {
            continue;
        }
        let is_static = data
            .site
            .and_then(|(file, span)| {
                indexes
                    .get(file)
                    .decls
                    .get(&span)
                    .map(|decl| decl.is_static)
            })
            .unwrap_or(false);
        if want_static.is_some_and(|wanted| wanted != is_static) || !seen.insert(name.clone()) {
            continue;
        }
        let described = describe(analysis, indexes, member);
        let entry = item(name, kind_of(&data.kind), "1");
        let entry = match data.kind {
            SymbolKind::Method | SymbolKind::Function => {
                let has_parameters = !program
                    .signatures
                    .get(&member)
                    .is_none_or(|s| s.parameters.is_empty());
                callable(entry, has_parameters, options)
            }
            _ => entry,
        };
        items.push(with_description(entry, &described, options));
    }
    for base in info.base.into_iter().chain(info.interfaces.iter().copied()) {
        class_members(
            analysis,
            indexes,
            base,
            want_static,
            from_class,
            from_namespace,
            options,
            seen,
            items,
        );
    }
}

/// The members of the built-in type of `object` (or named by it).
#[allow(clippy::too_many_arguments)]
fn library_items(
    analysis: &Analysis,
    file: usize,
    object: &Expression,
    source: &str,
    want_static: bool,
    options: Options,
    seen: &mut HashSet<String>,
    items: &mut Vec<CompletionItem>,
) {
    if let Some(owner) = receiver_owner(analysis, file, object, source) {
        library_items_of(owner, want_static, options, seen, items);
    }
    // Only a value inherits `Object`'s members; a type name does not.
    if !want_static {
        library_items_of("Object", false, options, seen, items);
    }
}

fn library_items_of(
    owner: &str,
    want_static: bool,
    options: Options,
    seen: &mut HashSet<String>,
    items: &mut Vec<CompletionItem>,
) {
    let mut forms: Vec<(Declared, &'static Member)> = library::members(owner);
    forms.retain(|(_, member)| matches!(member, Member::Method(_) | Member::Property(_)));
    for (declared, member) in forms {
        let (is_static, is_method) = match member {
            Member::Method(method) => (method.is_static, true),
            Member::Property(property) => (property.is_static, false),
            _ => continue,
        };
        let name = library::member_name(declared.file.source, member);
        if is_static != want_static || !seen.insert(name.to_string()) {
            continue;
        }
        let Some(declaration) = library_index(declared.file)
            .decls
            .get(&member_name_span(member))
        else {
            continue;
        };
        let kind = match is_method {
            true => CompletionItemKind::METHOD,
            false => CompletionItemKind::PROPERTY,
        };
        let entry = item(name, kind, "1");
        let entry = match is_method {
            true => callable(entry, !declaration.parameters.is_empty(), options),
            false => entry,
        };
        let described = Described {
            header: declaration.header.clone(),
            doc: declaration.doc.cloned(),
        };
        items.push(with_description(entry, &described, options));
    }
}

fn file_namespace(analysis: &Analysis, file: usize) -> NamespaceId {
    let program = &analysis.result.program;
    let parsed = &analysis.result.files[file];
    let name = parsed
        .ast
        .namespace
        .as_ref()
        .map_or(String::new(), |namespace| dotted(namespace, &parsed.source));
    program
        .namespaces
        .iter()
        .position(|namespace| namespace.name == name)
        .map_or(NamespaceId::from_index(0), |at| {
            NamespaceId::from_index(at as u32)
        })
}

fn dotted(path: &ast::Path, source: &str) -> String {
    let parts: Vec<&str> = path
        .segments
        .iter()
        .map(|segment| segment.text(source))
        .collect();
    parts.join(".")
}

/// The names you can type at `offset` with no dot before them.
pub fn scope(
    analysis: &Analysis,
    file: usize,
    offset: usize,
    options: Options,
) -> Vec<CompletionItem> {
    let parsed = &analysis.result.files[file];
    let index = FileIndex::build(&parsed.ast, &parsed.source);
    let program = &analysis.result.program;
    let mut indexes = Indexes::new(&analysis.result.files);
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    // Locals and parameters: declared before the cursor, in a scope that
    // still holds it. Variables of the script are also visible in its
    // functions, wherever they are declared (spec chapter 11, lookup 3).
    let script_scope = parsed.ast.span;
    let mut locals: Vec<(Span, SymbolId)> = program
        .symbol_ids()
        .filter_map(|symbol| {
            let data = program.symbol(symbol);
            let (site_file, span) = data.site?;
            let local = matches!(data.kind, SymbolKind::Variable | SymbolKind::Parameter)
                || (matches!(data.kind, SymbolKind::Const) && data.parent.is_none());
            if site_file != file || !local {
                return None;
            }
            let scope = index.scope_of(span);
            let in_scope = scope.start <= offset && offset <= scope.end;
            let seen_yet =
                span.end <= offset || (scope == script_scope && index.inside_function(offset));
            (in_scope && seen_yet).then_some((span, symbol))
        })
        .collect();
    // A later declaration shadows an earlier one of the same name.
    locals.sort_by_key(|(span, _)| std::cmp::Reverse(span.start));
    for (_, symbol) in locals {
        let data = program.symbol(symbol);
        if seen.insert(data.name.clone()) {
            let described = describe(analysis, &mut indexes, symbol);
            items.push(with_description(
                item(&data.name, kind_of(&data.kind), "0"),
                &described,
                options,
            ));
        }
    }
    let namespace = file_namespace(analysis, file);
    let current = index
        .class_at(offset)
        .and_then(|name| program.resolutions.get(&(file, name)).copied());
    if let Some(class) = current {
        class_members(
            analysis,
            &mut indexes,
            class,
            None,
            current,
            namespace,
            options,
            &mut seen,
            &mut items,
        );
    }
    let visible = visible_namespaces(program, &parsed.ast, &parsed.source, namespace);
    for symbol in program.symbol_ids() {
        let data = program.symbol(symbol);
        let top_level = match (&data.kind, data.parent) {
            (SymbolKind::BuiltinType, _) => true,
            (
                SymbolKind::Class(_)
                | SymbolKind::Interface(_)
                | SymbolKind::Enum(_)
                | SymbolKind::Function,
                Some(parent),
            ) => {
                matches!(program.symbol(parent).kind, SymbolKind::Namespace(id) if visible.contains(&id))
            }
            _ => false,
        };
        let allowed = data.visibility == Visibility::Public
            || program.is_visible(data.visibility, data.parent, None, namespace);
        if top_level && allowed && seen.insert(data.name.clone()) {
            let described = describe(analysis, &mut indexes, symbol);
            let entry = item(&data.name, kind_of(&data.kind), "2");
            let entry = match data.kind {
                SymbolKind::Function => callable(entry, true, options),
                _ => entry,
            };
            items.push(with_description(entry, &described, options));
        }
    }
    for keyword in Keyword::spellings() {
        if seen.insert(keyword.to_string()) {
            items.push(item(keyword, CompletionItemKind::KEYWORD, "3"));
        }
    }
    items
}

/// The namespaces whose declarations the file can name without a path:
/// the global one, its own, the library's, and those it imports.
fn visible_namespaces(
    program: &Program,
    file: &ast::File,
    source: &str,
    own: NamespaceId,
) -> HashSet<NamespaceId> {
    let mut wanted: HashSet<String> = HashSet::from([String::new(), "Bazzulto".to_string()]);
    wanted.insert(program.namespace(own).name.clone());
    for item in &file.items {
        if let Item::Statement(statement) = item {
            if let StatementKind::Import(import) = &statement.kind {
                wanted.insert(dotted(&import.path, source));
            }
        }
    }
    program
        .namespaces
        .iter()
        .enumerate()
        .filter(|(_, namespace)| wanted.contains(&namespace.name))
        .map(|(at, _)| NamespaceId::from_index(at as u32))
        .collect()
}

/// After `import `: the next segment of every namespace that starts with
/// what is typed so far (`typed` is `Bazzulto.Col` while typing that).
pub fn namespaces(analysis: &Analysis, typed: &str) -> Vec<CompletionItem> {
    let program = &analysis.result.program;
    let (done, _) = typed
        .rsplit_once('.')
        .map_or(("", typed), |(done, rest)| (done, rest));
    let prefix = if done.is_empty() {
        String::new()
    } else {
        format!("{done}.")
    };
    let mut next: Vec<String> = program
        .namespaces
        .iter()
        .filter_map(|namespace| namespace.name.strip_prefix(&prefix))
        .filter(|rest| !rest.is_empty())
        .map(|rest| rest.split('.').next().unwrap_or(rest).to_string())
        .collect();
    next.sort();
    next.dedup();
    next.iter()
        .map(|name| item(name, CompletionItemKind::MODULE, "0"))
        .collect()
}
