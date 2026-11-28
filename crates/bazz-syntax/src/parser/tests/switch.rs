//! Tests for the newer expressions: `switch`, character literals and
//! object initializers (spec chapter 5).

use super::*;

#[test]
fn a_switch_lists_its_arms() {
    assert_eq!(
        tree("var name = color switch {\n  Color.Red => \"red\",\n  Color.Green => \"green\",\n  _ => \"other\"\n}"),
        "(var name (switch color (=> (. Color Red) (string \"red\")) (=> (. Color Green) (string \"green\")) (=> _ (string \"other\"))))"
    );
    assert_eq!(
        tree("var n = x switch { 1 => 'a', -1 => 'b', MAX => 'c' }"),
        "(var n (switch x (=> 1 'a') (=> (- 1) 'b') (=> MAX 'c')))"
    );
}

#[test]
fn switch_binds_looser_than_prefix_and_tighter_than_arithmetic() {
    assert_eq!(
        tree("var n = a + -b switch { _ => 1 } * 2"),
        "(var n (+ a (* (switch (- b) (=> _ 1)) 2)))"
    );
}

#[test]
fn switch_arms_follow_the_comma_rule() {
    assert_eq!(codes("var n = x switch { 1 => 2, }"), ["E0050"]);
    assert_eq!(
        codes("var n = x switch {\n  1 => 2\n  _ => 3\n}"),
        ["E0050"]
    );
    assert_eq!(codes("var n = x switch { }"), ["E0050"]);
    assert_eq!(
        message("var n = x switch { y + 1 => 2 }"),
        "expected `=>`, found `+`"
    );
    assert_eq!(
        message("var n = x switch { (1) => 2 }"),
        "expected a pattern, found `(`"
    );
}

#[test]
fn an_object_initializer_follows_a_type() {
    assert_eq!(
        tree("var p = new Point { x = 1, y = 2 }"),
        "(var p (init Point (x 1) (y 2)))"
    );
}

#[test]
fn typeof_takes_a_written_type_in_parentheses() {
    assert_eq!(
        tree("var t = typeof(List<Int>).Name"),
        "(var t (. (typeof (type List<Int>)) Name))"
    );
    assert_eq!(
        tree("var t = typeof(String?)"),
        "(var t (typeof (type String?)))"
    );
    // A plain name, or names in a tuple, stay expressions.
    assert_eq!(
        tree("var t = typeof(Object).Base"),
        "(var t (. (typeof Object) Base))"
    );
    assert_eq!(
        tree("var t = typeof((a, b))"),
        "(var t (typeof (tuple a b)))"
    );
}
