//! The same byte offset in the three encodings.

use super::{Encoding, LineIndex};
use lsp_types::{Position, PositionEncodingKind};

#[test]
fn a_column_counts_the_units_of_the_encoding() {
    // `é` is 2 bytes, 1 UTF-16 unit; `😀` is 4 bytes, 2 UTF-16 units, 1 UTF-32.
    let text = "aé😀b\nline2";
    let b = text.find('b').unwrap();
    let columns = [
        (Encoding::Utf8, 7),
        (Encoding::Utf16, 4),
        (Encoding::Utf32, 3),
    ];
    for (encoding, column) in columns {
        let index = LineIndex::new(text, encoding);
        assert_eq!(index.position(b), Position::new(0, column), "{encoding:?}");
        assert_eq!(index.offset(Position::new(0, column)), b, "{encoding:?}");
        assert_eq!(index.offset(Position::new(1, 2)), text.find("ne2").unwrap());
    }
}

#[test]
fn positions_past_the_end_are_clamped() {
    let index = LineIndex::new("ab\ncd", Encoding::Utf16);
    assert_eq!(index.offset(Position::new(0, 99)), 2);
    assert_eq!(index.offset(Position::new(9, 0)), 5);
}

#[test]
fn the_clients_first_listed_encoding_wins() {
    let list = [PositionEncodingKind::UTF32, PositionEncodingKind::UTF16];
    assert_eq!(Encoding::negotiate(Some(&list)), Encoding::Utf32);
    assert_eq!(Encoding::negotiate(None), Encoding::Utf16);
}
