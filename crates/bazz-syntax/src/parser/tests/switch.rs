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

#[test]
fn a_type_pattern_names_a_type_and_may_bind_it() {
    assert_eq!(
        tree("var a = shape switch { Circle c => c.Radius, Square => 1.0, List<Int> xs => 2.0, null => 0.0, _ => 3.0 }"),
        "(var a (switch shape (=> (Circle c) (. c Radius)) (=> Square 1.0) (=> (List<Int> xs) 2.0) (=> null 0.0) (=> _ 3.0)))"
    );
    assert_eq!(
        tree("var a = x switch { Shapes.Circle => 1, Circle? c => 2 }"),
        "(var a (switch x (=> (. Shapes Circle) 1) (=> (Circle? c) 2)))"
    );
}

#[test]
fn a_guard_follows_when_and_ends_at_the_arrow() {
    assert_eq!(
        tree("var a = x switch { Circle c when c.Radius > limit => 1, _ when ready => 2, _ => 3 }"),
        "(var a (switch x (=> (Circle c) (when (> (. c Radius) limit)) 1) (=> _ (when ready) 2) (=> _ 3)))"
    );
    // Inside brackets a lambda is a lambda again.
    assert_eq!(
        tree("var a = x switch { List<Int> xs when xs.Any(n => n > 0) => 1, _ => 2 }"),
        "(var a (switch x (=> (List<Int> xs) (when (call (. xs Any) (lambda (n) (> n 0)))) 1) (=> _ 2)))"
    );
}

#[test]
fn is_tests_a_pattern_on_the_level_of_comparisons() {
    assert_eq!(
        tree("var ok = shape is Circle c && c.Radius > 1"),
        "(var ok (&& (is shape (Circle c)) (> (. c Radius) 1)))"
    );
    assert_eq!(tree("var ok = a + b is Int"), "(var ok (is (+ a b) Int))");
    assert_eq!(tree("var ok = x is null"), "(var ok (is x null))");
    assert_eq!(
        tree("if shape is Circle c { }"),
        "(if (is shape (Circle c)) (block))"
    );
    assert_eq!(
        message("var ok = x is _"),
        "expected a type or a constant after `is`, found `_`"
    );
}

#[test]
fn is_stays_a_name_elsewhere() {
    assert_eq!(tree("var is = 1"), "(var is 1)");
}
