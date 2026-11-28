//! Where a piece of source code lives: the `Span` type.
//!
//! Entry points: `Span::new` (called by the lexer for every token),
//! `Span::start_position` (called by the diagnostic renderer).
//!
//! Every stage of the compiler needs to point back at the source. The lexer
//! marks where each token starts and ends, the parser joins token spans into
//! the span of a whole expression, and the checker reports an error at that
//! span. A span is the thread that ties an error message to the line you wrote.

/// A half-open range of byte offsets into one source file: `start..end`.
///
/// Why bytes and not characters? Rust strings are UTF-8, so slicing by byte
/// offset is cheap and exact: `&source[span.start..span.end]` gives the text
/// back. Line and column numbers, which people read, are computed only when a
/// diagnostic is shown (see `start_position`). That keeps every token small.
///
/// Why half-open? `end` is the first byte after the text, so the length is
/// simply `end - start`, and two spans that touch (`a.end == b.start`) do not
/// overlap. An empty span (`start == end`) is a valid point, for example the
/// end of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

/// A position people can read: 1-based line and 1-based column.
///
/// The column counts characters, not bytes, so a line with `"ñ"` in it still
/// puts the caret under the right letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

impl Span {
    /// Creates the span `start..end`.
    ///
    /// Panics if `end < start`: that would be a bug in the compiler, never a
    /// mistake in the program being compiled.
    pub fn new(start: usize, end: usize) -> Span {
        assert!(start <= end, "span end {end} is before its start {start}");
        Span { start, end }
    }

    pub fn len(&self) -> usize {
        self.end - self.start
    }

    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }

    /// The smallest span that covers both `self` and `other`.
    ///
    /// The parser uses it to build the span of `a + b` from the spans of `a`
    /// and `b`, so an error about the whole expression underlines all of it.
    pub fn merge(self, other: Span) -> Span {
        Span::new(self.start.min(other.start), self.end.max(other.end))
    }

    /// The source text this span covers.
    pub fn text<'source>(&self, source: &'source str) -> &'source str {
        &source[self.start..self.end]
    }

    /// The line and column where the span starts.
    ///
    /// It walks the source from the beginning and counts newlines. That is
    /// O(n), which is fine: it only runs when a diagnostic is printed, and a
    /// program prints a handful of those, not millions.
    pub fn start_position(&self, source: &str) -> Position {
        let before = &source[..self.start];
        let line = before.matches('\n').count() + 1;
        let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);
        let column = source[line_start..self.start].chars().count() + 1;
        Position { line, column }
    }
}

#[cfg(test)]
mod tests;
