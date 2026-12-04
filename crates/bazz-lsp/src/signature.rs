//! Signature help: the parameters of the call the cursor is inside, with
//! the current one marked.

use bazz_check::library;
use bazz_check::symbols::SymbolKind;
use bazz_syntax::ast::{Doc, ExpressionKind, Member, TypeKind};
use lsp_types::{ParameterInformation, ParameterLabel, SignatureHelp, SignatureInformation};

use crate::describe::{doc_text, Format};
use crate::index::{library_index, FileIndex, Indexes};
use crate::lookup::library_members;
use crate::workspace::Analysis;

struct Candidate {
    header: String,
    parameters: Vec<String>,
    doc: Option<Doc>,
}

pub fn signature_help(
    analysis: &Analysis,
    file: usize,
    offset: usize,
    format: Format,
) -> Option<SignatureHelp> {
    let parsed = &analysis.result.files[file];
    let source = parsed.source.as_str();
    let index = FileIndex::build(&parsed.ast, source);
    // The innermost call whose parentheses hold the cursor.
    let (call, open) = index
        .calls
        .iter()
        .filter_map(|&call| {
            let before = match &call.kind {
                ExpressionKind::Call { callee, .. } => callee.span.end,
                ExpressionKind::New { ty, .. } => ty.span.end,
                _ => return None,
            };
            let open = before + source[before..].find('(')?;
            (open < offset && offset < call.span.end).then_some((call, open))
        })
        .min_by_key(|(call, _)| call.span.len())?;
    let mut indexes = Indexes::new(&analysis.result.files);
    let program = &analysis.result.program;
    let mut candidates = Vec::new();
    match &call.kind {
        ExpressionKind::Call { callee, .. } => {
            let name = match &callee.kind {
                ExpressionKind::Member { name, .. } => *name,
                _ => callee.span,
            };
            if let Some(&symbol) = program.resolutions.get(&(file, name)) {
                for overload in program.overloads_of(symbol) {
                    let Some((target, span)) = program.symbol(overload).site else {
                        continue;
                    };
                    if let Some(declaration) = indexes.get(target).decls.get(&span) {
                        candidates.push(Candidate {
                            header: declaration.header.clone(),
                            parameters: declaration.parameters.clone(),
                            doc: declaration.doc.cloned(),
                        });
                    }
                }
            } else if let ExpressionKind::Member { object, name } = &callee.kind {
                let text = name.text(source);
                for found in
                    library_members(analysis, file, object, text, source).unwrap_or_default()
                {
                    let Member::Method(method) = found.member else {
                        continue;
                    };
                    if let Some(declaration) =
                        library_index(found.declared.file).decls.get(&method.name)
                    {
                        candidates.push(Candidate {
                            header: declaration.header.clone(),
                            parameters: declaration.parameters.clone(),
                            doc: declaration.doc.cloned(),
                        });
                    }
                }
            }
        }
        ExpressionKind::New { ty, .. } => {
            let TypeKind::Named { path, .. } = &ty.kind else {
                return None;
            };
            let segment = *path.segments.last()?;
            let symbol = *program.resolutions.get(&(file, segment))?;
            let data = program.symbol(symbol);
            let constructors = match (data.site, &data.kind) {
                (Some((target, name)), _) => indexes
                    .get(target)
                    .constructors
                    .get(&name)
                    .map(|list| list.iter().map(candidate_of).collect::<Vec<_>>()),
                (None, SymbolKind::BuiltinType) => {
                    library::declared(&data.name).and_then(|declared| {
                        let name = match declared.item {
                            bazz_syntax::ast::Item::Class(class) => class.name,
                            _ => return None,
                        };
                        library_index(declared.file)
                            .constructors
                            .get(&name)
                            .map(|list| list.iter().map(candidate_of).collect())
                    })
                }
                _ => None,
            };
            candidates.extend(constructors.unwrap_or_default());
        }
        _ => {}
    }
    if candidates.is_empty() {
        return None;
    }
    let active = commas_before(source, open + 1, offset);
    let chosen = candidates
        .iter()
        .position(|candidate| candidate.parameters.len() > active)
        .unwrap_or(candidates.len() - 1);
    let signatures = candidates
        .into_iter()
        .map(|candidate| SignatureInformation {
            label: candidate.header,
            documentation: candidate
                .doc
                .map(|doc| format.documentation(doc_text(&doc, format))),
            parameters: Some(
                candidate
                    .parameters
                    .into_iter()
                    .map(|parameter| ParameterInformation {
                        label: ParameterLabel::Simple(parameter),
                        documentation: None,
                    })
                    .collect(),
            ),
            active_parameter: None,
        })
        .collect();
    Some(SignatureHelp {
        signatures,
        active_signature: Some(chosen as u32),
        active_parameter: Some(active as u32),
    })
}

fn candidate_of(declaration: &crate::index::Decl) -> Candidate {
    Candidate {
        header: declaration.header.clone(),
        parameters: declaration.parameters.clone(),
        doc: declaration.doc.cloned(),
    }
}

/// How many arguments are complete before `end`: the commas between
/// `start` and `end` that are not inside a string, a bracket or a nested
/// call.
fn commas_before(source: &str, start: usize, end: usize) -> usize {
    let (mut depth, mut commas, mut in_string) = (0usize, 0usize, false);
    let mut escaped = false;
    for character in source[start..end].chars() {
        if in_string {
            match (escaped, character) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '"') => in_string = false,
                _ => {}
            }
            continue;
        }
        match character {
            '"' => in_string = true,
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => commas += 1,
            _ => {}
        }
    }
    commas
}
