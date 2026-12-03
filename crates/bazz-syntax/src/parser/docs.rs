//! Doc comments: the `///` lines before a declaration, attached to it.
//!
//! Entry points: `take_doc`, which every declaration calls with the span
//! it starts at, and `unused_docs`, which reports the doc comments no
//! declaration took (W0010). The lexer collected the comments (spec
//! chapter 2, "Doc comments"); `doc` reads their sections.
//!
//! Why attach by position, and not by a token in the token list? A doc
//! comment may stand before any declaration, and the parser reads
//! declarations in a dozen places. If the comment were a token, every one
//! of those places, and every place that does not expect one, would have
//! to step over it. By position, a declaration asks one question when it
//! starts: "does a doc comment end right before me?"

use super::Parser;
use crate::ast::{Deprecation, Doc, DocParameter, DocThrows};
use crate::diagnostic::Diagnostic;
use crate::span::Span;
use crate::token::DocComment;

impl<'source> Parser<'source> {
    /// The doc comment that ends on the line right before `start`, with
    /// nothing but spaces between, if there is one and no declaration took
    /// it yet. A blank line in between separates them: the comment is then
    /// about nothing (spec chapter 2).
    pub(super) fn take_doc(&mut self, start: Span) -> Option<Doc> {
        let index = self
            .docs
            .iter()
            .rposition(|comment| comment.span.end <= start.start)?;
        let comment = &self.docs[index];
        let between = &self.source[comment.span.end..start.start];
        let adjacent =
            between.chars().all(char::is_whitespace) && between.matches('\n').count() <= 1;
        if self.used_docs[index] || !adjacent {
            return None;
        }
        self.used_docs[index] = true;
        Some(doc(comment))
    }

    /// W0010: a doc comment that documents nothing, because no declaration
    /// follows it. It points at the first line only, which is enough to
    /// find it.
    pub(super) fn unused_docs(&mut self) {
        for index in 0..self.docs.len() {
            if self.used_docs[index] {
                continue;
            }
            let span = self.docs[index].span;
            let first_line = self.source[span.start..span.end]
                .find('\n')
                .map_or(span.end, |end| span.start + end);
            self.error(
                Diagnostic::warning(
                    "W0010",
                    "this doc comment documents nothing",
                    Span::new(span.start, first_line),
                    "no declaration follows it",
                )
                .with_help(
                    "put it right before a declaration, or write `//` for an ordinary comment",
                ),
            );
        }
    }
}

/// Which part of a doc comment a line belongs to.
enum Section {
    Summary,
    Parameter,
    Returns,
    Throws,
    Remarks,
    Example,
    Deprecated,
}

/// Cuts the lines of a doc comment into its sections. A line that starts
/// a section is `- Parameter name: ...`, `- Returns: ...`,
/// `- Throws Class: ...`, `- Deprecated version: ...`, `Remarks:` or
/// `Example:`; every other line
/// continues the section above it.
fn doc(comment: &DocComment) -> Doc {
    let mut doc = Doc {
        summary: String::new(),
        parameters: Vec::new(),
        returns: None,
        throws: Vec::new(),
        remarks: None,
        example: None,
        deprecated: None,
        span: comment.span,
    };
    let mut section = Section::Summary;
    for line in &comment.lines {
        let parameter = line
            .strip_prefix("- Parameter ")
            .and_then(|rest| rest.split_once(':'));
        let throws = line
            .strip_prefix("- Throws ")
            .and_then(|rest| rest.split_once(':'));
        if let Some((class, text)) = throws {
            doc.throws.push(DocThrows {
                class: class.trim().to_string(),
                text: text.trim().to_string(),
            });
            section = Section::Throws;
        } else if let Some((name, text)) = parameter {
            doc.parameters.push(DocParameter {
                name: name.trim().to_string(),
                text: text.trim().to_string(),
            });
            section = Section::Parameter;
        } else if let Some(text) = line.strip_prefix("- Returns:") {
            doc.returns = Some(text.trim().to_string());
            section = Section::Returns;
        } else if let Some((since, text)) = deprecated(line) {
            doc.deprecated = Some(Deprecation {
                since,
                text: text.trim().to_string(),
            });
            section = Section::Deprecated;
        } else if let Some(text) = line.strip_prefix("Remarks:") {
            doc.remarks = Some(text.trim().to_string());
            section = Section::Remarks;
        } else if let Some(text) = line.strip_prefix("Example:") {
            doc.example = Some(text.trim().to_string());
            section = Section::Example;
        } else {
            let text = match section {
                Section::Summary => &mut doc.summary,
                Section::Parameter => &mut doc.parameters.last_mut().expect("one").text,
                Section::Returns => doc.returns.get_or_insert_with(String::new),
                Section::Throws => &mut doc.throws.last_mut().expect("one").text,
                Section::Remarks => doc.remarks.get_or_insert_with(String::new),
                Section::Example => doc.example.get_or_insert_with(String::new),
                Section::Deprecated => &mut doc.deprecated.as_mut().expect("one").text,
            };
            append(text, line);
        }
    }
    for text in [&mut doc.returns, &mut doc.remarks, &mut doc.example]
        .into_iter()
        .flatten()
    {
        *text = text.trim().to_string();
    }
    if let Some(deprecation) = &mut doc.deprecated {
        deprecation.text = deprecation.text.trim().to_string();
    }
    doc.summary = doc.summary.trim().to_string();
    doc
}

/// `- Deprecated 1.2: text` or `- Deprecated: text`: the version, if one
/// is written between the word and the colon, and the text after it.
fn deprecated(line: &str) -> Option<(Option<String>, &str)> {
    let rest = line.strip_prefix("- Deprecated")?;
    let (since, text) = rest.split_once(':')?;
    // `- Deprecated` must end the word: `- Deprecatedness: ...` is text.
    if !(since.is_empty() || since.starts_with(' ')) {
        return None;
    }
    let since = since.trim();
    Some(((!since.is_empty()).then(|| since.to_string()), text))
}

/// Adds a line to a section's text, keeping the line breaks of Markdown.
fn append(text: &mut String, line: &str) {
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(line);
}
