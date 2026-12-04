//! Hover: the type of the value under the cursor, or the declaration of
//! the name, with its `///` doc.

use crate::describe::{Described, Format};
use crate::index::{FileIndex, Indexes};
use crate::lookup::{
    describe, library_declaration, member_name_span, show_type, target_at, Target,
};
use crate::workspace::Analysis;
use bazz_syntax::span::Span;

/// The text to show and the span it is about.
pub fn hover(
    analysis: &Analysis,
    file: usize,
    offset: usize,
    format: Format,
) -> Option<(String, Span)> {
    let parsed = &analysis.result.files[file];
    let index = FileIndex::build(&parsed.ast, &parsed.source);
    let found = target_at(analysis, file, &index, offset)?;
    let mut indexes = Indexes::new(&analysis.result.files);
    let described = match found.target {
        Target::Symbol(symbol) => describe(analysis, &mut indexes, symbol),
        Target::LibraryMembers(members) => {
            let forms: Vec<Described> = members
                .iter()
                .map(|found| {
                    library_declaration(found.declared.file, member_name_span(found.member))
                })
                .collect();
            Described {
                header: forms
                    .iter()
                    .map(|form| form.header.as_str())
                    .collect::<Vec<_>>()
                    .join("\n"),
                doc: forms.into_iter().find_map(|form| form.doc),
            }
        }
        Target::Type(ty) | Target::Expression(ty) => {
            let header = show_type(analysis, ty);
            // `unknown` is the checker giving up after an error: not worth a hover.
            if header == "unknown" {
                return None;
            }
            Described { header, doc: None }
        }
    };
    Some((described.hover(format), found.span))
}
