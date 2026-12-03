//! Type patterns and `is` (spec chapter 5, "Type patterns"): what a type
//! pattern may test (E0082, E0086), arms that can never run (E0083), a
//! switch that leaves values out (E0084), and the bindings' types and
//! scopes. The flow rule for bindings (E0085) is tested in `flow/tests.rs`.

use super::type_of;
use crate::tests::{rendered, script_codes};

const OK: [&str; 0] = [];

const SHAPES: &str = "interface IShape {\n  function Area() Float\n}\nclass Shape {\n}\nclass Circle : Shape {\n  public radius: Float = 1.0\n}\nclass Square : Shape, IShape {\n  public function Area() Float { return 1.0 }\n}\nstruct Point {\n  public x: Int = 0\n}\nclass Box<T> {\n}\n";

fn shapes(code: &str) -> String {
    format!("{SHAPES}{code}\n")
}

#[test]
fn a_type_pattern_binds_a_variable_of_its_type() {
    let source = shapes("var s: Shape = new Circle()\nvar r = s switch {\n  Circle c => c.radius,\n  Square => 2.0,\n  _ => 0.0\n}");
    assert_eq!(script_codes(&source), OK);
    assert_eq!(type_of(&source, "c.radius"), "Float");
    let source = shapes(
        "var s: Shape = new Circle()\nif s is Circle c && c.radius > 0.5 {\n  var r = c.radius\n}",
    );
    assert_eq!(script_codes(&source), OK);
    assert_eq!(type_of(&source, "s is Circle c"), "Bool");
}

#[test]
fn any_value_can_be_tested_from_object_and_generics_keep_their_arguments() {
    let source = shapes("var things: List<Object?> = [1, \"two\", [3], null]\nfor t in things {\n  var d = t switch {\n    Int i => i + 1,\n    String text => text.Length,\n    List<Int> xs => xs[0],\n    Box<String> => 4,\n    null => 0,\n    _ => -1\n  }\n}");
    assert_eq!(script_codes(&source), OK);
}

#[test]
fn a_bare_name_is_a_type_when_it_names_one_and_a_constant_otherwise() {
    let source = shapes("const LIMIT = 3\nvar n: Object = 3\nvar d = n switch { LIMIT => 1, Int => 2, Shape => 3, _ => 4 }");
    assert_eq!(script_codes(&source), OK);
    assert_eq!(
        script_codes(&shapes("var n: Object = 3\nvar ok = n is Box")),
        ["E0044"]
    );
}

#[test]
fn a_type_the_value_can_never_have_is_e0082() {
    assert_eq!(
        script_codes(&shapes("var s: Shape = new Circle()\nvar ok = s is Point")),
        ["E0082"]
    );
    assert_eq!(
        script_codes(&shapes("var n = 3\nvar ok = n is Float")),
        ["E0082"]
    );
    assert_eq!(
        script_codes(&shapes("var p = new Point()\nvar ok = p is IShape")),
        ["E0082"]
    );
    // A class you can derive from may implement any interface, and an
    // interface may be implemented by any class: both are possible.
    assert_eq!(
        script_codes(&shapes("var s: Shape = new Circle()\nvar i: IShape = new Square()\nvar a = s is IShape\nvar b = i is Circle\nvar c = i is Shape")),
        OK
    );
    assert_eq!(
        rendered(&[("main.bazz", &shapes("var s: Shape = new Circle()\nvar ok = s is Point"))]),
        "\
error[E0082]: a Shape is never a Point
  --> main.bazz:18:15
   |
18 | var ok = s is Point
   |               ^^^^^ this pattern can never match
   |
   = help: a type pattern tests what the value may be while the program runs: `Shape` itself, a class derived from it, or an interface
"
    );
}

#[test]
fn a_nullable_type_pattern_is_e0086() {
    assert_eq!(
        script_codes(&shapes(
            "var s: Shape? = null\nvar d = s switch { Circle? c => 1, _ => 2 }"
        )),
        ["E0086"]
    );
    assert_eq!(
        rendered(&[(
            "main.bazz",
            &shapes("var s: Shape? = null\nvar ok = s is Circle?")
        )]),
        "\
error[E0086]: a type pattern cannot be nullable: `Circle?`
  --> main.bazz:18:15
   |
18 | var ok = s is Circle?
   |               ^^^^^^^ `null` is never of any type, so this `?` changes nothing
   |
   = help: test `Circle`, and match `null` in an arm of its own: `null => ...`
"
    );
}

#[test]
fn an_arm_after_a_broader_one_is_e0083() {
    assert_eq!(
        script_codes(&shapes(
            "var s: Shape = new Circle()\nvar d = s switch { Shape x => 1, Circle c => 2 }"
        )),
        ["E0083"]
    );
    assert_eq!(
        script_codes(&shapes(
            "var s: Shape = new Circle()\nvar d = s switch { _ => 1, Circle c => 2 }"
        )),
        ["E0083"]
    );
    assert_eq!(
        script_codes(&shapes(
            "var o: Object = 1\nvar d = o switch { Int i => 1, 3 => 2, _ => 3 }"
        )),
        ["E0083"]
    );
    // A guarded arm takes only some values, so the arms after it run.
    assert_eq!(
        script_codes(&shapes("var s: Shape = new Circle()\nvar d = s switch { Circle c when c.radius > 2.0 => 1, Circle c => 2, _ => 3 }")),
        OK
    );
    assert_eq!(
        rendered(&[("main.bazz", &shapes("var s: Shape = new Circle()\nvar d = s switch {\n  Shape x => 1,\n  Circle c => 2\n}"))]),
        "\
error[E0083]: this arm can never run
  --> main.bazz:20:3
   |
20 |   Circle c => 2
   |   ^^^^^^^^ `Shape x` on line 19 matches every value this arm matches
   |
   = help: the arms are tried in order: move this arm above the broader one, or remove it
"
    );
}

#[test]
fn a_switch_with_type_patterns_must_match_every_value_e0084() {
    assert_eq!(
        script_codes(&shapes(
            "var s: Shape = new Circle()\nvar d = s switch { Circle c => 1, Square => 2 }"
        )),
        ["E0084"]
    );
    assert_eq!(
        script_codes(&shapes(
            "var s: Shape? = null\nvar d = s switch { Circle c => 1, Shape => 2 }"
        )),
        ["E0084"]
    );
    assert_eq!(
        script_codes(&shapes(
            "var s: Shape? = null\nvar d = s switch { Circle c => 1, Shape => 2, null => 3 }"
        )),
        OK
    );
    // A guarded catch-all does not close the switch.
    assert_eq!(
        script_codes(&shapes(
            "var s: Shape = new Circle()\nvar d = s switch { Circle c => 1, _ when true => 2 }"
        )),
        ["E0084"]
    );
    assert_eq!(
        rendered(&[(
            "main.bazz",
            &shapes("var s: Shape = new Circle()\nvar d = s switch { Circle c => 1 }")
        )]),
        "\
error[E0084]: this switch does not match every Shape
  --> main.bazz:18:9
   |
18 | var d = s switch { Circle c => 1 }
   |         ^ a value no arm matches would throw a SwitchError here
   |
   = help: add `_ => ...` as the last arm, or an arm for `Shape` itself
"
    );
}

#[test]
fn a_guard_is_a_bool_condition() {
    assert_eq!(
        script_codes(&shapes(
            "var s: Shape = new Circle()\nvar d = s switch { Circle c when c.radius => 1, _ => 2 }"
        )),
        ["E0043"]
    );
}

#[test]
fn bindings_follow_the_rules_of_local_names() {
    // Each arm, and each statement, is a scope of its own.
    assert_eq!(
        script_codes(&shapes("var s: Shape = new Circle()\nvar d = s switch { Circle c => 1, Square c => 2, _ => 3 }\nif s is Circle c { }\nif s is Circle c { }")),
        OK
    );
    assert_eq!(
        script_codes(&shapes(
            "var s: Shape = new Circle()\nvar ok = s is Circle c && s is Circle c"
        )),
        ["E0018"]
    );
    assert_eq!(
        script_codes(&shapes(
            "var s: Shape = new Circle()\nvar c = 1\nif s is Circle c { }"
        )),
        ["W0005"]
    );
    assert_eq!(
        script_codes(&shapes(
            "var s: Shape = new Circle()\nif s is Circle c { }\nvar r = c"
        )),
        ["E0010"]
    );
}

#[test]
fn is_takes_constants_too_and_null_must_be_possible() {
    assert_eq!(
        script_codes("var n = 3\nvar s: String? = null\nvar a = n is 0\nvar b = s is null"),
        OK
    );
    assert_eq!(script_codes("var n = 3\nvar a = n is null"), ["E0043"]);
    assert_eq!(script_codes("var n = 3\nvar a = n is \"three\""), ["E0043"]);
}

#[test]
fn is_null_and_a_type_test_narrow_the_variable() {
    assert_eq!(
        script_codes(&shapes("function F(s: Shape?) Int {\n  if s is null {\n    return 0\n  }\n  return s.ToString().Length\n}")),
        OK
    );
    assert_eq!(
        script_codes(&shapes("function F(s: Shape?) Int {\n  if s is Circle {\n    return s.ToString().Length\n  }\n  return 0\n}")),
        OK
    );
}
