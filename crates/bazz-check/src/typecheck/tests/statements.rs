//! Statements: loops, `return`, destructuring and the left side of an
//! assignment (spec chapters 4, 5 and 6).

use crate::tests::{rendered, script_codes};

const OK: [&str; 0] = [];

#[test]
fn for_goes_over_lists_and_ranges() {
    assert_eq!(
        script_codes("var names = [\"a\"]\nfor i, name in names {\n  var n: Int = i\n  var s: String = name\n}\nfor i in 0..3 {\n  var k: Int = i\n}\n"),
        OK
    );
    assert_eq!(script_codes("for x in 5 { }\n"), ["E0043"]);
    assert_eq!(script_codes("for x in 0..2.5 { }\n"), ["E0032"]);
}

#[test]
fn for_with_a_position_over_a_range_is_an_error() {
    assert_eq!(
        rendered(&[("main.bazz", "for i, x in 0..10 { }\n")]),
        "\
error[E0043]: `for i, x` needs a List, and `0..10` is a range
 --> main.bazz:1:5
  |
1 | for i, x in 0..10 { }
  |     ^ a range has no positions apart from its own numbers
  |
  = help: write `for x in 0..10`
"
    );
}

#[test]
fn return_matches_the_declared_result() {
    assert_eq!(
        script_codes("function F() Int { return 1 }\nfunction G() { return }\n"),
        OK
    );
    assert_eq!(
        script_codes("function F() Int { return \"a\" }\n"),
        ["E0043"]
    );
    assert_eq!(script_codes("function F() { return 1 }\n"), ["E0043"]);
    assert_eq!(script_codes("function F() Int { return }\n"), ["E0043"]);
    assert_eq!(
        script_codes("function F() (Int, String) { return 1, \"a\" }\n"),
        OK
    );
    assert_eq!(
        script_codes("function F() (Int, String) { return 1, 2, 3 }\n"),
        ["E0043"]
    );
}

#[test]
fn destructuring_needs_one_name_per_value() {
    assert_eq!(
        script_codes("var a, b = (1, \"x\")\nvar s: String = b\n"),
        OK
    );
    assert_eq!(script_codes("var a, b, c = (1, 2)\n"), ["E0043"]);
    assert_eq!(script_codes("var a, b = 1\n"), ["E0043"]);
}

#[test]
fn a_readonly_field_is_set_only_by_its_constructor_e0014() {
    let class = "class Config {\n  readonly path: String\n  new(path: String) { this.path = path }\n  function Move(to: String) {\n    path = to\n  }\n}\n";
    assert_eq!(
        rendered(&[("main.bazz", class)]),
        "\
error[E0014]: the readonly field `path` is assigned outside the constructor
 --> main.bazz:5:5
  |
5 |     path = to
  |     ^^^^ `path` is readonly
  |
  = help: set `path` in the constructor of Config, or remove `readonly` if it has to change later
"
    );
    let static_field =
        "class C {\n  public static readonly LIMIT: Int = 1\n  public new() { LIMIT = 2 }\n}\n";
    assert_eq!(script_codes(static_field), ["E0014"]);
}

#[test]
fn methods_functions_and_properties_cannot_be_assigned_e0049() {
    assert_eq!(script_codes("function F() { }\nF = 1\n"), ["E0049"]);
    assert_eq!(script_codes("var xs = [1]\nxs.Length = 2\n"), ["E0049"]);
}
