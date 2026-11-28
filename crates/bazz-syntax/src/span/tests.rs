//! Tests for `span.rs`.

use super::*;

#[test]
fn length_and_emptiness() {
    assert_eq!(Span::new(3, 8).len(), 5);
    assert!(!Span::new(3, 8).is_empty());
    assert!(Span::new(4, 4).is_empty());
}

#[test]
#[should_panic(expected = "before its start")]
fn end_before_start_is_a_bug() {
    Span::new(5, 2);
}

#[test]
fn merge_covers_both_spans_in_any_order() {
    let left = Span::new(2, 4);
    let right = Span::new(7, 9);
    assert_eq!(left.merge(right), Span::new(2, 9));
    assert_eq!(right.merge(left), Span::new(2, 9));
}

#[test]
fn text_slices_the_source() {
    let source = "var year = 2026";
    assert_eq!(Span::new(4, 8).text(source), "year");
}

#[test]
fn position_is_one_based() {
    let source = "var a = 1\nvar bb = 2\n";
    assert_eq!(
        Span::new(0, 3).start_position(source),
        Position { line: 1, column: 1 }
    );
    // `bb` starts at byte 14: line 2, column 5.
    assert_eq!(
        Span::new(14, 16).start_position(source),
        Position { line: 2, column: 5 }
    );
}

#[test]
fn column_counts_characters_not_bytes() {
    // "ñ" is two bytes in UTF-8, but one column on screen.
    let source = "var ñ = x";
    let x = source.find('x').unwrap();
    assert_eq!(
        Span::new(x, x + 1).start_position(source),
        Position { line: 1, column: 9 }
    );
}

#[test]
fn end_of_file_is_a_valid_point() {
    let source = "Console.WriteLine(1)\n";
    let end = Span::new(source.len(), source.len());
    assert_eq!(end.start_position(source), Position { line: 2, column: 1 });
}
