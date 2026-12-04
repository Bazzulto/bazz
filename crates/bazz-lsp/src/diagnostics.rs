//! The checker's diagnostics as LSP diagnostics.
//!
//! Entry point: `convert`. A `bazz` diagnostic has a code, a message, a
//! span with a short label, and an optional help line. LSP has a code, a
//! message, a range and related information, so: the message stays the
//! message, the label becomes a related-information entry at the same
//! place (clients that show related information list it under the
//! message), and the help line is appended to the message so every client
//! shows it.

use std::collections::HashMap;

use bazz_syntax::diagnostic::Severity;
use lsp_types::{
    Diagnostic, DiagnosticRelatedInformation, DiagnosticSeverity, DiagnosticTag, Location,
    NumberOrString, Url,
};

use crate::text::{Encoding, LineIndex};
use crate::workspace::Analysis;

/// The deprecation warning (STYLE.md registry): editors strike the name.
const DEPRECATED: &str = "W0013";

/// The diagnostics of every file of the program, by URI. A file with none
/// is in the map with an empty list, so the client clears what it showed.
pub fn convert(analysis: &Analysis, encoding: Encoding) -> HashMap<Url, Vec<Diagnostic>> {
    let mut by_file: HashMap<Url, Vec<Diagnostic>> = analysis.uris[..analysis.user_files]
        .iter()
        .flatten()
        .map(|uri| (uri.clone(), Vec::new()))
        .collect();
    for found in &analysis.result.diagnostics {
        let Some(Some(uri)) = analysis.uris.get(found.file) else {
            continue;
        };
        if found.file >= analysis.user_files {
            continue;
        }
        let lines = LineIndex::new(analysis.source(found.file), encoding);
        let diagnostic = &found.diagnostic;
        let range = lines.range(diagnostic.span.start, diagnostic.span.end);
        let mut message = diagnostic.message.clone();
        if let Some(help) = &diagnostic.help {
            message.push_str(&format!("\nhelp: {help}"));
        }
        let related = (!diagnostic.label.is_empty()).then(|| {
            vec![DiagnosticRelatedInformation {
                location: Location::new(uri.clone(), range),
                message: diagnostic.label.clone(),
            }]
        });
        by_file.entry(uri.clone()).or_default().push(Diagnostic {
            range,
            severity: Some(match diagnostic.severity {
                Severity::Error => DiagnosticSeverity::ERROR,
                Severity::Warning => DiagnosticSeverity::WARNING,
            }),
            code: Some(NumberOrString::String(diagnostic.code.to_string())),
            code_description: None,
            source: Some("bazz".to_string()),
            message,
            related_information: related,
            tags: (diagnostic.code == DEPRECATED).then(|| vec![DiagnosticTag::DEPRECATED]),
            data: None,
        });
    }
    by_file
}
