//! Positions in a text: the bytes the compiler counts, and the units an
//! editor counts.
//!
//! Entry points: `Encoding` (what the client counts a column in) and
//! `LineIndex`, which turns a byte offset into a line and a column and
//! back.
//!
//! The compiler's spans are byte offsets into the source. The Language
//! Server Protocol says a position is a line and a column, and that the
//! column counts UTF-16 code units unless client and server agreed on
//! another encoding at start (`general.positionEncodings`, LSP 3.17). The
//! same text gives three different columns: in `"héllo"`, the `l` after
//! the `é` is at byte 3, UTF-16 unit 2 and UTF-32 unit 2, and the `é` has
//! two bytes but one unit in the other two.

use lsp_types::{Position, PositionEncodingKind};

/// What a column counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Utf16,
    Utf32,
}

impl Encoding {
    /// The first encoding the client lists that this server speaks, which
    /// is how LSP lets a client say what it prefers. A client that lists
    /// none gets UTF-16, the protocol's default.
    pub fn negotiate(offered: Option<&[PositionEncodingKind]>) -> Encoding {
        for kind in offered.unwrap_or_default() {
            if *kind == PositionEncodingKind::UTF8 {
                return Encoding::Utf8;
            }
            if *kind == PositionEncodingKind::UTF16 {
                return Encoding::Utf16;
            }
            if *kind == PositionEncodingKind::UTF32 {
                return Encoding::Utf32;
            }
        }
        Encoding::Utf16
    }

    pub fn kind(self) -> PositionEncodingKind {
        match self {
            Encoding::Utf8 => PositionEncodingKind::UTF8,
            Encoding::Utf16 => PositionEncodingKind::UTF16,
            Encoding::Utf32 => PositionEncodingKind::UTF32,
        }
    }

    fn units(self, character: char) -> usize {
        match self {
            Encoding::Utf8 => character.len_utf8(),
            Encoding::Utf16 => character.len_utf16(),
            Encoding::Utf32 => 1,
        }
    }
}

/// Where each line of a text starts.
pub struct LineIndex<'a> {
    text: &'a str,
    starts: Vec<usize>,
    encoding: Encoding,
}

impl<'a> LineIndex<'a> {
    pub fn new(text: &'a str, encoding: Encoding) -> LineIndex<'a> {
        let mut starts = vec![0];
        starts.extend(text.match_indices('\n').map(|(at, _)| at + 1));
        LineIndex {
            text,
            starts,
            encoding,
        }
    }

    pub fn position(&self, offset: usize) -> Position {
        let offset = offset.min(self.text.len());
        let line = self.starts.partition_point(|&start| start <= offset) - 1;
        let column: usize = self.text[self.starts[line]..offset]
            .chars()
            .map(|character| self.encoding.units(character))
            .sum();
        Position::new(line as u32, column as u32)
    }

    /// The byte offset of a position. A line or a column past the end is
    /// clamped, so a stale position from the client cannot panic.
    pub fn offset(&self, position: Position) -> usize {
        let Some(&start) = self.starts.get(position.line as usize) else {
            return self.text.len();
        };
        let end = self
            .starts
            .get(position.line as usize + 1)
            .map_or(self.text.len(), |next| next - 1);
        let mut units = 0;
        for (at, character) in self.text[start..end.max(start)].char_indices() {
            if units >= position.character as usize {
                return start + at;
            }
            units += self.encoding.units(character);
        }
        end.max(start)
    }

    pub fn range(&self, start: usize, end: usize) -> lsp_types::Range {
        lsp_types::Range::new(self.position(start), self.position(end))
    }
}

#[cfg(test)]
mod tests;
