//! Compiler messages for people: the `Diagnostic` type and its renderer.
//!
//! Entry points: `Diagnostic::error` and `Diagnostic::warning` (called by
//! every stage that finds a problem), `Diagnostic::render` (called by the CLI
//! to print it). See STYLE.md, "Diagnostics", for how to write the words.
//!
//! A diagnostic answers four questions, in this order:
//!
//! 1. What happened? The headline, with a stable code: `error[E0012]: ...`.
//! 2. Where? The file, line and column, then the line itself.
//! 3. Which part? Carets under the exact code, with a short label.
//! 4. How do I fix it? The `help` line.
//!
//! Here is a complete one, as `render` prints it:
//!
//! ```text
//! error[E0012]: the Error from `try Divide(10, 0)` is discarded
//!   --> main.bazz:21:1
//!    |
//! 21 | try Divide(10, 0)
//!    | ^^^^^^^^^^^^^^^^^ this gives (Int, Error)
//!    |
//!    = help: check it: `var value, err = try Divide(10, 0)`, or discard it on purpose: `_ = try Divide(10, 0)`
//! ```
//!
//! The layout follows Rust's compiler on purpose: many readers already know
//! it, and editors already know how to jump to `file:line:column`.

use crate::span::Span;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    /// The program is wrong and does not run.
    Error,
    /// The program runs, but something looks like a mistake.
    Warning,
}

impl Severity {
    fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    /// A stable code such as `E0012` or `W0001`. Codes never change meaning
    /// and are never reused, so people can search for them. The registry is
    /// the table in STYLE.md.
    pub code: &'static str,
    /// What happened, in plain words. Starts lowercase, no final period.
    pub message: String,
    /// The code the message is about. The carets go under it.
    pub span: Span,
    /// A few words printed after the carets, about that exact code.
    pub label: String,
    /// How to fix it. Optional, but nearly every error should have one.
    pub help: Option<String>,
}

impl Diagnostic {
    pub fn error(
        code: &'static str,
        message: impl Into<String>,
        span: Span,
        label: impl Into<String>,
    ) -> Diagnostic {
        Diagnostic::new(Severity::Error, code, message.into(), span, label.into())
    }

    pub fn warning(
        code: &'static str,
        message: impl Into<String>,
        span: Span,
        label: impl Into<String>,
    ) -> Diagnostic {
        Diagnostic::new(Severity::Warning, code, message.into(), span, label.into())
    }

    fn new(
        severity: Severity,
        code: &'static str,
        message: String,
        span: Span,
        label: String,
    ) -> Diagnostic {
        Diagnostic {
            severity,
            code,
            message,
            span,
            label,
            help: None,
        }
    }

    /// Adds the help line. Written as a builder so a diagnostic reads in the
    /// same order it prints: `Diagnostic::error(...).with_help(...)`.
    pub fn with_help(mut self, help: impl Into<String>) -> Diagnostic {
        self.help = Some(help.into());
        self
    }

    /// Renders the diagnostic as text, ending with a newline.
    ///
    /// `file_name` is printed as given, so the caller decides whether people
    /// see `main.bazz` or a longer path. `source` must be the text the span
    /// points into.
    pub fn render(&self, file_name: &str, source: &str) -> String {
        let position = self.span.start_position(source);
        let line_start = source[..self.span.start]
            .rfind('\n')
            .map_or(0, |newline| newline + 1);
        let line_end = source[line_start..]
            .find('\n')
            .map_or(source.len(), |newline| line_start + newline);
        let line_text = source[line_start..line_end].trim_end_matches('\r');

        // The gutter is as wide as the line number, so `9 |` and `120 |`
        // both keep the bars in one column.
        let line_number = position.line.to_string();
        let gutter = " ".repeat(line_number.len());

        // Copy tabs from the line so the carets line up under the code no
        // matter how wide the terminal draws a tab.
        let indent: String = source[line_start..self.span.start]
            .chars()
            .map(|character| if character == '\t' { '\t' } else { ' ' })
            .collect();

        // A span that runs past the end of its line is underlined to the end
        // of that line. An empty span still gets one caret, so it is visible.
        let underlined_end = self.span.end.min(line_end);
        let caret_count = source[self.span.start..underlined_end]
            .chars()
            .count()
            .max(1);
        let carets = "^".repeat(caret_count);

        let mut text = format!(
            "{severity}[{code}]: {message}\n\
             {gutter}--> {file_name}:{line}:{column}\n\
             {gutter} |\n\
             {line_number} | {line_text}\n",
            severity = self.severity.as_str(),
            code = self.code,
            message = self.message,
            line = position.line,
            column = position.column,
        );
        let caret_line = format!("{gutter} | {indent}{carets} {}", self.label);
        text.push_str(caret_line.trim_end());
        text.push('\n');
        if let Some(help) = &self.help {
            text.push_str(&format!("{gutter} |\n{gutter} = help: {help}\n"));
        }
        text
    }
}

#[cfg(test)]
mod tests;
