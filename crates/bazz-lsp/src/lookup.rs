//! What is under the cursor: the one question hover, go to definition
//! and signature help all start from.
//!
//! Entry points: `target_at` and `describe`.
//!
//! The checker leaves three tables keyed by the span of what it looked at:
//! `resolutions` (a name to its symbol), `written_types` (a type you wrote)
//! and `expression_types` (the type of each expression). The smallest span
//! of a table that holds the cursor is the answer. The members of the
//! built-in types (`String.Upper`, `List.Map`) have no symbols, so a
//! member access that resolves to nothing is looked up in the library's
//! declaration files by the type of its receiver.

use bazz_check::library::{self, Declared, LibraryFile};
use bazz_check::library_type_name;
use bazz_check::symbols::{Site, SymbolId, SymbolKind};
use bazz_check::types::TypeId;
use bazz_syntax::ast::{Expression, ExpressionKind, Member};
use bazz_syntax::span::Span;

use crate::describe::Described;
use crate::index::{library_index, FileIndex, Indexes};
use crate::workspace::Analysis;

/// A member of a built-in type, with the declaration file it is in.
pub struct LibraryMember {
    pub declared: Declared,
    pub member: &'static Member,
}

pub enum Target {
    /// A name the checker resolved to a declaration or a local.
    Symbol(SymbolId),
    /// Every form (overload) of a member of a built-in type.
    LibraryMembers(Vec<LibraryMember>),
    /// A type written in the source that is no declaration: `List<Int>`.
    Type(TypeId),
    /// An expression and its type.
    Expression(TypeId),
}

pub struct Found {
    pub target: Target,
    /// What to underline in the editor.
    pub span: Span,
}

fn contains(span: Span, offset: usize) -> bool {
    span.start <= offset && offset < span.end
}

/// The target at `offset` of `file`. A cursor just after a name counts as
/// on it, as editors place it after you type.
pub fn target_at(
    analysis: &Analysis,
    file: usize,
    index: &FileIndex,
    offset: usize,
) -> Option<Found> {
    target_exact(analysis, file, index, offset).or_else(|| {
        offset
            .checked_sub(1)
            .and_then(|before| target_exact(analysis, file, index, before))
    })
}

fn target_exact(
    analysis: &Analysis,
    file: usize,
    index: &FileIndex,
    offset: usize,
) -> Option<Found> {
    let program = &analysis.result.program;
    let smallest = |sites: &mut dyn Iterator<Item = &Site>| {
        sites
            .filter(|(f, span)| *f == file && contains(*span, offset))
            .map(|&(_, span)| span)
            .min_by_key(Span::len)
    };
    if let Some(span) = smallest(&mut program.resolutions.keys()) {
        let symbol = program.resolutions[&(file, span)];
        return Some(Found {
            target: Target::Symbol(symbol),
            span,
        });
    }
    for expression in &index.members {
        let ExpressionKind::Member { object, name } = &expression.kind else {
            continue;
        };
        if contains(*name, offset) {
            let text = name.text(index.source);
            if let Some(members) = library_members(analysis, file, object, text, index.source) {
                return Some(Found {
                    target: Target::LibraryMembers(members),
                    span: *name,
                });
            }
        }
    }
    if let Some(span) = smallest(&mut program.written_types.keys()) {
        return Some(Found {
            target: Target::Type(program.written_types[&(file, span)]),
            span,
        });
    }
    let span = smallest(&mut program.expression_types.keys())?;
    Some(Found {
        target: Target::Expression(program.expression_types[&(file, span)]),
        span,
    })
}

/// The members called `name` of the built-in type that `object` is, or
/// that it names (`Console.WriteLine`), or of `Object`, which every type
/// derives from.
pub fn library_members(
    analysis: &Analysis,
    file: usize,
    object: &Expression,
    name: &str,
    source: &str,
) -> Option<Vec<LibraryMember>> {
    let program = &analysis.result.program;
    let owner = receiver_owner(analysis, file, object, source)?;
    let named = |owner: &str| -> Vec<LibraryMember> {
        library::members(owner)
            .into_iter()
            .filter(|&(declared, member)| {
                !matches!(member, Member::Constructor(_))
                    && library::member_name(declared.file.source, member) == name
            })
            .map(|(declared, member)| LibraryMember { declared, member })
            .collect()
    };
    let mut found = named(owner);
    if found.is_empty() {
        found = named("Object");
    }
    let _ = program;
    (!found.is_empty()).then_some(found)
}

/// The library type whose members `object.` offers: the type of the value,
/// or the type itself when the object is its name.
pub fn receiver_owner(
    analysis: &Analysis,
    file: usize,
    object: &Expression,
    source: &str,
) -> Option<&'static str> {
    let program = &analysis.result.program;
    if matches!(object.kind, ExpressionKind::Name) {
        let symbol = program.resolutions.get(&(file, object.span));
        let named = symbol
            .map(|&symbol| program.symbol(symbol))
            .filter(|symbol| matches!(symbol.kind, SymbolKind::BuiltinType));
        if let Some(symbol) = named {
            return program
                .library
                .get_key_value(symbol.name.as_str())
                .map(|(&name, _)| name);
        }
        if let Some((&name, _)) = program.library.get_key_value(object.span.text(source)) {
            return Some(name);
        }
    }
    let ty = *program.expression_types.get(&(file, object.span))?;
    let ty = program.types.non_null(ty);
    library_type_name(program.types.get(ty))
}

/// The header and the doc of a symbol.
pub fn describe(analysis: &Analysis, indexes: &mut Indexes, symbol: SymbolId) -> Described {
    let program = &analysis.result.program;
    let data = program.symbol(symbol);
    if let Some((file, name)) = data.site {
        if let Some(declaration) = indexes.get(file).decls.get(&name) {
            return Described {
                header: declaration.header.clone(),
                doc: declaration.doc.cloned(),
            };
        }
    }
    if matches!(data.kind, SymbolKind::BuiltinType) {
        if let Some(declared) = library::declared(&data.name) {
            return library_declaration(declared.file, type_name_span(declared));
        }
    }
    let shown = program
        .symbol_types
        .get(&symbol)
        .map(|&ty| program.types.display(ty, program));
    let typed = |label: &str| match &shown {
        Some(shown) => format!("{label}{}: {shown}", data.name),
        None => format!("{label}{}", data.name),
    };
    let header = match data.kind {
        SymbolKind::Parameter => typed("(parameter) "),
        SymbolKind::Variable => typed("var "),
        SymbolKind::Const => typed("const "),
        SymbolKind::TypeParameter => format!("(type parameter) {}", data.name),
        SymbolKind::Namespace(_) => format!("namespace {}", data.name),
        _ => typed(""),
    };
    Described { header, doc: None }
}

fn type_name_span(declared: Declared) -> Span {
    use bazz_syntax::ast::Item;
    match declared.item {
        Item::Class(class) => class.name,
        Item::Interface(interface) => interface.name,
        Item::Enum(declaration) => declaration.name,
        _ => unreachable!("a library file declares types"),
    }
}

/// The header and the doc of the declaration named at `name` in a library
/// file.
pub fn library_declaration(file: &'static LibraryFile, name: Span) -> Described {
    match library_index(file).decls.get(&name) {
        Some(declaration) => Described {
            header: declaration.header.clone(),
            doc: declaration.doc.cloned(),
        },
        None => Described {
            header: name.text(file.source).to_string(),
            doc: None,
        },
    }
}

/// The span of the name of a member of the library.
pub fn member_name_span(member: &Member) -> Span {
    match member {
        Member::Method(function) => function.name,
        Member::Property(property) => property.name,
        Member::Field(field) => field.name,
        Member::Const(constant) => constant.name,
        Member::Indexer(indexer) => indexer.keyword,
        Member::Constructor(constructor) => constructor.span,
    }
}

/// The type of an expression as people write it.
pub fn show_type(analysis: &Analysis, ty: TypeId) -> String {
    let program = &analysis.result.program;
    program.types.display(ty, program)
}
