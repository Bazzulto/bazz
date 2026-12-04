//! Go to definition: where a name is declared. A name of the library goes
//! to its declaration file (`library_files.rs`).

use bazz_check::library;
use bazz_check::symbols::SymbolKind;
use bazz_syntax::ast::Item;
use lsp_types::{Location, Url};

use crate::index::FileIndex;
use crate::library_files;
use crate::lookup::{member_name_span, target_at, Target};
use crate::text::{Encoding, LineIndex};
use crate::workspace::Analysis;

pub fn definition(
    analysis: &Analysis,
    file: usize,
    offset: usize,
    encoding: Encoding,
) -> Vec<Location> {
    let parsed = &analysis.result.files[file];
    let index = FileIndex::build(&parsed.ast, &parsed.source);
    let Some(found) = target_at(analysis, file, &index, offset) else {
        return Vec::new();
    };
    let at = |uri: Option<Url>, source: &str, span: bazz_syntax::span::Span| {
        uri.map(|uri| {
            Location::new(
                uri,
                LineIndex::new(source, encoding).range(span.start, span.end),
            )
        })
    };
    let locations = match found.target {
        Target::Symbol(symbol) => {
            let data = analysis.result.program.symbol(symbol);
            match data.site {
                Some((target, span)) => {
                    let parsed = &analysis.result.files[target];
                    let uri = analysis.uris[target]
                        .clone()
                        .or_else(|| library_files::uri_of(&parsed.path));
                    vec![at(uri, &parsed.source, span)]
                }
                None if matches!(data.kind, SymbolKind::BuiltinType) => {
                    library::declared(&data.name)
                        .map(|declared| {
                            let span = match declared.item {
                                Item::Class(class) => class.name,
                                Item::Interface(interface) => interface.name,
                                Item::Enum(declaration) => declaration.name,
                                _ => return None,
                            };
                            at(
                                library_files::uri_of(declared.file.path),
                                declared.file.source,
                                span,
                            )
                        })
                        .into_iter()
                        .collect()
                }
                None => Vec::new(),
            }
        }
        Target::LibraryMembers(members) => members
            .iter()
            .map(|found| {
                at(
                    library_files::uri_of(found.declared.file.path),
                    found.declared.file.source,
                    member_name_span(found.member),
                )
            })
            .collect(),
        Target::Type(_) | Target::Expression(_) => Vec::new(),
    };
    locations.into_iter().flatten().collect()
}
