//! Enums and `switch`: values, methods, the conversion to Int, patterns
//! (E0066), the cases a switch leaves out (W0011) and the `_` a switch
//! over an open library enum needs (E0077), spec chapters 5, 6 and 13.

use super::type_of;
use crate::tests::{rendered, script_codes};

const OK: [&str; 0] = [];

const COLOR: &str = "enum Color {\n  Red,\n  Green = 5,\n  Blue\n\n  public function IsWarm() Bool { return this == Color.Red }\n  public static function Default() Color { return Color.Green }\n}\n";

fn with_color(line: &str) -> String {
    format!("{COLOR}{line}\n")
}

#[test]
fn an_enum_has_values_methods_and_an_int() {
    let source = with_color("var c = Color.Red\nvar warm = c.IsWarm()\nvar n: Int = Color.Blue.ToInt()\nvar text: String = c.ToString()\nvar d = Color.Default()\nvar same = c == Color.Red");
    assert_eq!(script_codes(&source), OK);
    assert_eq!(type_of(&source, "Color.Red"), "Color");
    assert_eq!(script_codes(&with_color("var c = Color.Purple")), ["E0010"]);
    assert_eq!(script_codes(&with_color("var c = new Color()")), ["E0047"]);
    assert_eq!(
        script_codes(&with_color("Color.Red = Color.Blue")),
        ["E0049"]
    );
    assert_eq!(
        script_codes(&with_color("var n: Int = Color.Red")),
        ["E0043"]
    );
    assert_eq!(
        script_codes(&with_color("var w = Color.IsWarm()")),
        ["E0048"]
    );
}

#[test]
fn an_enum_value_is_an_int_known_at_compile_time() {
    assert_eq!(script_codes("enum Door { Open = 1, Closed = 2 }\n"), OK);
    assert_eq!(script_codes("enum Door { Open = \"o\" }\n"), ["E0043"]);
    assert_eq!(
        script_codes("enum Door { Open = (try Int.Parse(\"1\")).OrElse(1) }\n"),
        ["E0033"]
    );
}

#[test]
fn a_switch_gives_the_type_of_its_arms() {
    let source = with_color("var c = Color.Red\nvar name = c switch {\n  Color.Red => \"red\",\n  Color.Green => \"green\",\n  Color.Blue => \"blue\"\n}");
    assert_eq!(script_codes(&source), OK);
    assert_eq!(type_of(&source, "c switch {\n  Color.Red => \"red\",\n  Color.Green => \"green\",\n  Color.Blue => \"blue\"\n}"), "String");
    let numbers = "var n = 2\nvar size = n switch { 1 => 1, 2 => 2.5, _ => 0 }\n";
    assert_eq!(
        type_of(numbers, "n switch { 1 => 1, 2 => 2.5, _ => 0 }"),
        "Float"
    );
    assert_eq!(
        script_codes("var n = 2\nvar s = n switch { 1 => \"one\", _ => 2 }\n"),
        ["E0043"]
    );
    assert_eq!(
        script_codes("var n = 2\nvar s: String? = n switch { 1 => \"one\", _ => null }\n"),
        OK
    );
}

#[test]
fn a_pattern_is_a_constant_an_enum_value_or_a_discard_e0066() {
    assert_eq!(
        script_codes("const MAX = 9\nvar n = 2\nvar s = n switch { MAX => 1, -1 => 2, _ => 3 }\n"),
        OK
    );
    assert_eq!(
        script_codes("var n = 2\nvar m = 3\nvar s = n switch { m => 1, _ => 2 }\n"),
        ["E0066"]
    );
    assert_eq!(
        script_codes("var n = 2\nvar s = n switch { \"two\" => 1, _ => 2 }\n"),
        ["E0043"]
    );
    assert_eq!(
        rendered(&[("main.bazz", "var n = 2\nvar m = 3\nvar s = n switch { m => 1, _ => 2 }\n")]),
        "\
error[E0066]: `m` cannot be a pattern
 --> main.bazz:3:20
  |
3 | var s = n switch { m => 1, _ => 2 }
  |                    ^ this is computed while the program runs
  |
  = help: a pattern is a constant, an enum value such as `Color.Red`, a type such as `Circle c`, or `_`; compare other values with `if`
"
    );
}

#[test]
fn a_switch_over_an_enum_that_leaves_out_a_value_is_w0011() {
    let partial =
        with_color("var c = Color.Red\nvar n = c switch { Color.Red => 1, Color.Green => 2 }");
    assert_eq!(script_codes(&partial), ["W0011"]);
    assert_eq!(
        script_codes(&with_color(
            "var c = Color.Red\nvar n = c switch { Color.Red => 1, _ => 2 }"
        )),
        OK
    );
    assert_eq!(
        rendered(&[("main.bazz", &partial)]),
        "\
warning[W0011]: this switch leaves out `Color.Blue`
  --> main.bazz:10:9
   |
10 | var n = c switch { Color.Red => 1, Color.Green => 2 }
   |         ^ a Color that no arm matches throws a SwitchError here
   |
   = help: add an arm for it, or `_ => ...` for every other value
"
    );
}

// `TestOpenKind` and `TestClosedSide` are library enums that only the unit
// tests see (`TEST_ENUMS` in `typecheck/library.rs`).

#[test]
fn a_switch_over_an_open_library_enum_needs_a_discard_e0077() {
    let every = "var k = TestOpenKind.First\nvar n = k switch { TestOpenKind.First => 1, TestOpenKind.Second => 2 }\n";
    assert_eq!(script_codes(every), ["E0077"]);
    assert_eq!(
        script_codes("var k = TestOpenKind.First\nvar n = k switch { TestOpenKind.First => 1 }\n"),
        ["E0077"]
    );
    assert_eq!(
        script_codes(
            "var k = TestOpenKind.First\nvar n = k switch { TestOpenKind.First => 1, _ => 0 }\n"
        ),
        OK
    );
    assert_eq!(
        rendered(&[("main.bazz", every)]),
        "\
error[E0077]: this switch on `TestOpenKind` needs a `_` arm
 --> main.bazz:2:9
  |
2 | var n = k switch { TestOpenKind.First => 1, TestOpenKind.Second => 2 }
  |         ^ `TestOpenKind` is open: a later version of the library may add values
  |
  = help: add `_ => ...` for the values no arm names, those of today and those to come
"
    );
}

#[test]
fn a_switch_over_a_closed_enum_is_exhaustive_without_a_discard() {
    let user = with_color(
        "var c = Color.Red\nvar n = c switch { Color.Red => 1, Color.Green => 2, Color.Blue => 3 }",
    );
    assert_eq!(script_codes(&user), OK);
    assert_eq!(
        script_codes("var s = TestClosedSide.Left\nvar n = s switch { TestClosedSide.Left => 1, TestClosedSide.Right => 2 }\n"),
        OK
    );
    assert_eq!(
        script_codes(
            "var s = TestClosedSide.Left\nvar n = s switch { TestClosedSide.Left => 1 }\n"
        ),
        ["W0011"]
    );
}

#[test]
fn values_may_share_numbers_and_from_int_finds_one() {
    assert_eq!(
        script_codes("enum Level { Low = 1, Minimum = 1, High }\n"),
        OK
    );
    // FromInt throws a ConversionError for a number no value has.
    let source =
        with_color("var c = Color.FromInt(5)\nvar d = (try Color.FromInt(1)).OrElse(Color.Red)");
    assert_eq!(script_codes(&source), OK);
    assert_eq!(type_of(&source, "Color.FromInt(5)"), "Color");
    assert_eq!(
        script_codes(&with_color(
            "function Pick() Color {\n  return Color.FromInt(5)\n}"
        )),
        ["E0071"]
    );
    assert_eq!(
        script_codes(&with_color("var c = Color.FromInt(\"5\")")),
        ["E0043"]
    );
}
