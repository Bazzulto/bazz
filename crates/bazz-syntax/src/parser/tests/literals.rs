//! Tests for literals: numbers, E0008 and strings.

use super::*;

// ----- Literals -----

#[test]
fn literals() {
    assert_eq!(
        tree("Console.WriteLine(42, 0xFF, 0b1010, 1_000, 3.5, true, false, null, this)"),
        "(call (. Console WriteLine) 42 255 10 1000 3.5 true false null this)"
    );
}

#[test]
fn a_minus_sign_is_an_operator() {
    assert_eq!(tree("-1"), "(- 1)");
    assert_eq!(tree("(-2.9).ToInt()"), "(call (. (paren (- 2.9)) ToInt))");
}

#[test]
fn the_largest_and_smallest_int_are_accepted() {
    assert_eq!(tree("9223372036854775807"), "9223372036854775807");
    assert_eq!(tree("0x7FFF_FFFF_FFFF_FFFF"), "9223372036854775807");
    assert_eq!(tree("-9223372036854775808"), "-9223372036854775808");
    assert_eq!(tree("-9_223_372_036_854_775_808"), "-9223372036854775808");
}

#[test]
fn an_integer_above_every_integer_type_is_e0008() {
    // Between the largest Int and the largest UInt64 the parser keeps the
    // value: only the checker knows whether a UInt64 is expected there.
    for source in [
        "9223372036854775808",
        "0x8000_0000_0000_0000",
        "18446744073709551615",
    ] {
        assert_eq!(codes(source), Vec::<&str>::new(), "{source}");
    }
    for source in ["18446744073709551616", "99999999999999999999999"] {
        assert_eq!(codes(source), vec!["E0008"], "{source}");
    }
}

#[test]
fn the_smallest_int_with_a_method_needs_parentheses() {
    assert_eq!(
        tree("(-9223372036854775808).ToString()"),
        "(call (. (paren -9223372036854775808) ToString))"
    );
}

#[test]
fn e0008_for_a_decimal_literal() {
    assert_eq!(
        rendered("var big = 99999999999999999999999"),
        "\
error[E0008]: `99999999999999999999999` is too large for any integer type
 --> main.bazz:1:11
  |
1 | var big = 99999999999999999999999
  |           ^^^^^^^^^^^^^^^^^^^^^^^ the largest integer, a UInt64, is 18446744073709551615
  |
  = help: use a smaller number; for a value this large, use a Float
"
    );
}

#[test]
fn a_malformed_number_is_reported_once_by_the_lexer() {
    assert_eq!(codes("var mask = 0x"), vec!["E0007"]);
}

// ----- Strings -----

#[test]
fn a_string_with_interpolations() {
    assert_eq!(
        tree(r#""a {b} c {d + 1}""#),
        r#"(string "a " b " c " (+ d 1))"#
    );
    assert_eq!(tree(r#""""#), "(string)");
}

#[test]
fn escapes_are_decoded() {
    let (file, _) = parse(r#""tab\t\{x\}\n""#);
    let Item::Statement(Statement {
        kind: StatementKind::Expression(string),
        ..
    }) = &file.items[0]
    else {
        panic!("expected an expression statement");
    };
    let ExpressionKind::String(parts) = &string.kind else {
        panic!("expected a string");
    };
    assert!(matches!(&parts[0], StringPart::Text { value, .. } if value == "tab\t{x}\n"));
}

#[test]
fn an_interpolation_can_hold_a_string_and_a_lambda() {
    assert_eq!(
        tree(r#""{f("b {x}")} {nums.Filter(n => n > 1)}""#),
        r#"(string (call f (string "b " x)) " " (call (. nums Filter) (lambda (n) (> n 1))))"#
    );
}

#[test]
fn an_empty_interpolation_is_reported_only_by_the_lexer() {
    assert_eq!(codes(r#"Console.WriteLine("{}")"#), vec!["E0005"]);
}
