//! Doc comments and declaration headers as the text of a hover, a
//! completion item or a signature.
//!
//! Entry points: `Described` and `Format`. A client says in its
//! capabilities whether it renders Markdown or only plain text; `Format`
//! carries that choice, and the same content comes out either way.

use bazz_syntax::ast::Doc;
use lsp_types::{Documentation, MarkupContent, MarkupKind};

/// What the client can render.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    pub markdown: bool,
}

impl Format {
    /// The first kind of `preferred` that this server can produce, as LSP
    /// lists a client's formats in order of preference.
    pub fn from_client(preferred: Option<&[MarkupKind]>) -> Format {
        let markdown = preferred.is_some_and(|kinds| {
            kinds
                .iter()
                .find(|kind| matches!(kind, MarkupKind::Markdown | MarkupKind::PlainText))
                == Some(&MarkupKind::Markdown)
        });
        Format { markdown }
    }

    pub fn kind(self) -> MarkupKind {
        match self.markdown {
            true => MarkupKind::Markdown,
            false => MarkupKind::PlainText,
        }
    }

    pub fn content(self, value: String) -> MarkupContent {
        MarkupContent {
            kind: self.kind(),
            value,
        }
    }

    pub fn documentation(self, value: String) -> Documentation {
        Documentation::MarkupContent(self.content(value))
    }
}

/// A declaration: its header and its doc comment.
pub struct Described {
    pub header: String,
    pub doc: Option<Doc>,
}

impl Described {
    pub fn hover(&self, format: Format) -> String {
        let mut text = match format.markdown {
            true => format!("```bazz\n{}\n```", self.header),
            false => self.header.clone(),
        };
        if let Some(doc) = &self.doc {
            text.push_str("\n\n");
            text.push_str(&doc_text(doc, format));
        }
        text
    }

    /// The doc alone, for a completion item that shows the header apart.
    pub fn documentation(&self, format: Format) -> Option<String> {
        self.doc.as_ref().map(|doc| doc_text(doc, format))
    }
}

/// The sections of a doc comment, in the order the spec lists them
/// (chapter 2, "Doc comments").
pub fn doc_text(doc: &Doc, format: Format) -> String {
    let code = |text: &str| match format.markdown {
        true => format!("`{text}`"),
        false => text.to_string(),
    };
    let heading = |text: &str| match format.markdown {
        true => format!("**{text}**"),
        false => format!("{text}:"),
    };
    let mut parts = vec![doc.summary.trim().to_string()];
    if let Some(deprecation) = &doc.deprecated {
        let since = deprecation
            .since
            .as_ref()
            .map_or(String::new(), |since| format!(" since {since}"));
        parts.push(format!(
            "{} {}",
            heading(&format!("Deprecated{since}")),
            deprecation.text
        ));
    }
    if !doc.parameters.is_empty() {
        let lines: Vec<String> = doc
            .parameters
            .iter()
            .map(|parameter| format!("- {}: {}", code(&parameter.name), parameter.text))
            .collect();
        parts.push(format!("{}\n{}", heading("Parameters"), lines.join("\n")));
    }
    if let Some(returns) = &doc.returns {
        parts.push(format!("{} {returns}", heading("Returns")));
    }
    if !doc.throws.is_empty() {
        let lines: Vec<String> = doc
            .throws
            .iter()
            .map(|thrown| format!("- {}: {}", code(&thrown.class), thrown.text))
            .collect();
        parts.push(format!("{}\n{}", heading("Throws"), lines.join("\n")));
    }
    if let Some(remarks) = &doc.remarks {
        parts.push(remarks.trim().to_string());
    }
    if let Some(example) = &doc.example {
        // The example is kept with its own code fence.
        let lines: Vec<&str> = example.trim().lines().collect();
        let body = match format.markdown {
            true => example.trim().to_string(),
            false => lines
                .into_iter()
                .filter(|line| !line.trim_start().starts_with("```"))
                .collect::<Vec<_>>()
                .join("\n"),
        };
        parts.push(format!("{}\n{body}", heading("Example")));
    }
    parts.retain(|part| !part.is_empty());
    parts.join("\n\n")
}
