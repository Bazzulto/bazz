//! The library namespace `Bazzulto` (spec chapter 13): its static
//! functions, `Object` and `ToString`, `params`, and formatting.

use super::type_of;
use crate::tests::{rendered, script_codes};

const OK: [&str; 0] = [];

#[test]
fn the_static_functions_are_reached_through_their_types() {
    let source = "Console.WriteLine(\"hi\")\nConsole.Write(1)\nvar n = Int.Parse(\"12\")\nvar e = new Error(\"x\")\nvar m = e.Message\n";
    assert_eq!(script_codes(source), OK);
    assert_eq!(type_of(source, "Int.Parse(\"12\")"), "(Int, Error)");
    assert_eq!(type_of(source, "new Error(\"x\")"), "Error");
    assert_eq!(script_codes("var n = Int.Nope(\"1\")\n"), ["E0010"]);
    assert_eq!(script_codes("var c = new Console()\n"), ["E0047"]);
}

#[test]
fn the_old_globals_are_gone() {
    assert_eq!(script_codes("Print(1)\n"), ["E0010"]);
    assert_eq!(script_codes("var n = ParseInt(\"1\")\n"), ["E0010"]);
    assert_eq!(script_codes("Panic(\"x\")\n"), ["E0010"]);
    assert_eq!(script_codes("var e = Error(\"x\")\n"), ["E0043"]);
}

#[test]
fn printing_takes_any_value_null_included() {
    assert_eq!(
        script_codes(
            "var nick: String? = null\nConsole.WriteLine(nick)\nConsole.WriteLine((1, \"a\"))\n"
        ),
        OK
    );
    assert_eq!(
        script_codes("function Log() { }\nConsole.WriteLine(Log())\n"),
        ["E0043"]
    );
}

#[test]
fn every_value_is_an_object_with_to_string() {
    let source = "class Point {\n  public new() { }\n}\nvar a: Object = 1\nvar b: Object = new Point()\nvar c: Object = [1]\nvar d: Object? = null\nvar s: String = new Point().ToString() + 2.5.ToString()\n";
    assert_eq!(script_codes(source), OK);
    assert_eq!(script_codes("var o: Object = null\n"), ["E0030"]);
    assert_eq!(
        script_codes("var s: String? = null\nvar o: Object = s\n"),
        ["E0043"]
    );
}

#[test]
fn a_class_overrides_to_string_like_any_base_method() {
    let good = "class Point {\n  public override function ToString() String { return \"p\" }\n}\n";
    assert_eq!(script_codes(good), OK);
    assert_eq!(
        script_codes("class Point {\n  public function ToString() String { return \"p\" }\n}\n"),
        ["E0056"]
    );
    assert_eq!(
        script_codes("class Point {\n  public override function ToString() Int { return 1 }\n}\n"),
        ["E0055"]
    );
    assert_eq!(
        script_codes("class Point {\n  override function ToString() String { return \"p\" }\n}\n"),
        ["E0040"]
    );
}

#[test]
fn params_collects_the_arguments_left_over() {
    let sum = "function Sum(label: String, params xs: List<Int>) Int {\n  return xs.Sum()\n}\n";
    assert_eq!(
        script_codes(&format!(
            "{sum}var a = Sum(\"a\")\nvar b = Sum(\"b\", 1, 2, 3)\n"
        )),
        OK
    );
    assert_eq!(
        script_codes(&format!("{sum}var c = Sum(\"c\", 1, \"2\")\n")),
        ["E0043"]
    );
    assert_eq!(
        rendered(&[("main.bazz", &format!("{sum}var d = Sum()\n"))]),
        "\
error[E0044]: `Sum` takes at least 1 argument, but 0 are given
 --> main.bazz:4:9
  |
4 | var d = Sum()
  |         ^^^^^ this call has 0 arguments
  |
  = help: pass one value for each parameter: Sum(String, params List<Int>)
"
    );
    assert_eq!(script_codes("function F(params x: Int) { }\n"), ["E0043"]);
    assert_eq!(
        script_codes("function F(params xs: List<Int>, y: Int) { }\n"),
        ["E0053"]
    );
}

#[test]
fn format_fills_numbered_placeholders() {
    let source = "var s = String.Format(\"\\{0} and \\{1}\", 1, \"a\")\nvar t = \"\\{0}!\".Format(2.5)\nvar e = Error.Format(\"port \\{0}\", 80)\n";
    assert_eq!(script_codes(source), OK);
    assert_eq!(type_of(source, "\"\\{0}!\".Format(2.5)"), "String");
    assert_eq!(type_of(source, "Error.Format(\"port \\{0}\", 80)"), "Error");
    assert_eq!(script_codes("var s = String.Format(1)\n"), ["E0043"]);
}

#[test]
fn a_call_of_runtime_panic_always_leaves() {
    let source = "function F(s: String?) Int {\n  if s == null { Runtime.Panic(\"no\") }\n  return s.Length\n}\n";
    assert_eq!(script_codes(source), OK);
}

#[test]
fn debug_assert_takes_a_condition_and_a_message() {
    assert_eq!(
        script_codes("Debug.Assert(1 < 2, \"math works\")\n"),
        Vec::<&str>::new()
    );
    assert_eq!(script_codes("Debug.Assert(1, \"no\")\n"), ["E0043"]);
}

#[test]
fn every_value_has_equals_hash_code_and_to_string() {
    let source = "class P { }\nvar p = new P()\nvar same: Bool = p.Equals(null)\nvar h: Int = 5.HashCode()\nvar t: String = 'c'.ToString()\nvar e = (1, 2).Equals((1, 2))\n";
    assert_eq!(script_codes(source), Vec::<&str>::new());
}
