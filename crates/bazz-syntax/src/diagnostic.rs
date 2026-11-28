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
//! error[E0012]: the Error from Divide(...) is discarded
//!   --> main.bazz:21:1
//!    |
//! 21 | Divide(10, 0)
//!    | ^^^^^^^^^^^^^ this returns (Int, Error)
//!    |
//!    = help: handle it, use .Try(), or write `_ = Divide(10, 0)`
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
mod tests {
    use super::*;

    fn span_of(source: &str, needle: &str) -> Span {
        let start = source.find(needle).expect("needle is in the source");
        Span::new(start, start + needle.len())
    }

    #[test]
    fn renders_the_reference_example() {
        let source = "\n".repeat(20) + "Divide(10, 0)\n";
        let diagnostic = Diagnostic::error(
            "E0012",
            "the Error from Divide(...) is discarded",
            span_of(&source, "Divide(10, 0)"),
            "this returns (Int, Error)",
        )
        .with_help("handle it, use .Try(), or write `_ = Divide(10, 0)`");

        let expected = "\
error[E0012]: the Error from Divide(...) is discarded
  --> main.bazz:21:1
   |
21 | Divide(10, 0)
   | ^^^^^^^^^^^^^ this returns (Int, Error)
   |
   = help: handle it, use .Try(), or write `_ = Divide(10, 0)`
";
        assert_eq!(diagnostic.render("main.bazz", &source), expected);
    }

    #[test]
    fn warning_without_help_ends_after_the_carets() {
        let source = "import Bazzulto.Utils\nPrint(1)\n";
        let diagnostic = Diagnostic::warning(
            "W0002",
            "the import of Bazzulto.Utils is never used",
            span_of(source, "import Bazzulto.Utils"),
            "nothing from Bazzulto.Utils is used in this file",
        );

        let expected = "\
warning[W0002]: the import of Bazzulto.Utils is never used
 --> main.bazz:1:1
  |
1 | import Bazzulto.Utils
  | ^^^^^^^^^^^^^^^^^^^^^ nothing from Bazzulto.Utils is used in this file
";
        assert_eq!(diagnostic.render("main.bazz", source), expected);
    }

    // The same text appears in spec/02-lexical-structure.md; keep them equal.
    #[test]
    fn carets_count_characters_in_a_non_ascii_name() {
        let source = "var año = 2026\n";
        let diagnostic = Diagnostic::error(
            "E0006",
            "the name `año` contains `ñ`, which is not an ASCII letter",
            span_of(source, "ñ"),
            "names use only A-Z, a-z, 0-9 and _",
        )
        .with_help(
            "spell it with ASCII letters, for example `ano`, or pick another word such as `year`",
        );

        let expected = "\
error[E0006]: the name `año` contains `ñ`, which is not an ASCII letter
 --> main.bazz:1:6
  |
1 | var año = 2026
  |      ^ names use only A-Z, a-z, 0-9 and _
  |
  = help: spell it with ASCII letters, for example `ano`, or pick another word such as `year`
";
        assert_eq!(diagnostic.render("main.bazz", source), expected);
    }

    #[test]
    fn carets_start_under_the_span() {
        let source = "var limit: Int\nPrint(limit)\n";
        let start = source.rfind("limit").unwrap();
        let diagnostic = Diagnostic::error(
            "E0013",
            "`limit` is read before it is assigned",
            Span::new(start, start + 5),
            "",
        );
        let rendered = diagnostic.render("main.bazz", source);
        assert!(rendered.contains("2 | Print(limit)\n  |       ^^^^^\n"));
    }

    #[test]
    fn tabs_in_the_line_keep_the_carets_aligned() {
        let source = "\tpath = to\n";
        let diagnostic = Diagnostic::error("E0014", "m", span_of(source, "path"), "here");
        assert!(diagnostic
            .render("f.bazz", source)
            .contains("1 | \tpath = to\n  | \t^^^^ here\n"));
    }

    #[test]
    fn a_span_past_the_line_end_is_cut_at_the_line() {
        let source = "class A {\n}\n";
        let diagnostic = Diagnostic::error("E0001", "m", Span::new(6, source.len()), "");
        assert!(diagnostic
            .render("f.bazz", source)
            .contains("1 | class A {\n  |       ^^^\n"));
    }

    #[test]
    fn an_empty_span_at_the_end_of_the_file_gets_one_caret() {
        let source = "class A {";
        let end = Span::new(source.len(), source.len());
        let diagnostic = Diagnostic::error("E0001", "m", end, "the class ends here");
        assert!(diagnostic
            .render("f.bazz", source)
            .contains("1 | class A {\n  |          ^ the class ends here\n"));
    }
}
