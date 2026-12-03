//! The library namespace `Bazzulto` (spec chapter 13): its static
//! functions, `Object` and `ToString`, `params`, and formatting.

use super::type_of;
use crate::tests::{rendered, script_codes};

const OK: [&str; 0] = [];

#[test]
fn the_static_functions_are_reached_through_their_types() {
    let source = "Console.WriteLine(\"hi\")\nConsole.Write(1)\nvar n = Int.Parse(\"12\")\nvar e = new Error(\"x\")\nvar m = e.Message\n";
    assert_eq!(script_codes(source), OK);
    assert_eq!(type_of(source, "Int.Parse(\"12\")"), "Int");
    assert_eq!(type_of(source, "new Error(\"x\")"), "Error");
    assert_eq!(script_codes("var n = Int.Nope(\"1\")\n"), ["E0010"]);
    assert_eq!(script_codes("var c = new Console()\n"), ["E0047"]);
    assert_eq!(script_codes("var m = new Math()\n"), ["E0047"]);
    assert_eq!(script_codes("var r = new Random(1)\n"), OK);
    assert_eq!(type_of("var x = Math.Abs(-2)\n", "Math.Abs(-2)"), "Int");
    assert_eq!(
        type_of("var x = Math.Abs(-2.5)\n", "Math.Abs(-2.5)"),
        "Float"
    );
    assert_eq!(type_of("var x = Math.Sqrt(16)\n", "Math.Sqrt(16)"), "Float");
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
fn a_throw_always_leaves() {
    let source = "function F(s: String?) Int throws {\n  if s == null { throw new Error(\"no\") }\n  return s.Length\n}\n";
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

#[test]
fn a_known_template_needs_an_argument_for_each_placeholder_e0069() {
    let ok = "const TEMPLATE = \"\\{0} of \\{1}\"\nvar a = String.Format(\"\\{0} and \\{1}\", 1, 2)\nvar b = TEMPLATE.Format(1, 2)\nvar c = Error.Format(TEMPLATE, 1, 2)\nvar d = String.Format(\"\\{\\{2}} \\{0}\", 1)\n";
    assert_eq!(script_codes(ok), OK);
    assert_eq!(
        script_codes("var a = String.Format(\"\\{0} and \\{1}\", 1)\n"),
        ["E0069"]
    );
    assert_eq!(
        script_codes("const T = \"\\{3}\"\nvar a = T.Format(1)\n"),
        ["E0069"]
    );
    // A template read while the program runs is checked then.
    assert_eq!(
        script_codes("function Read() String { return \"\" }\nvar a = String.Format(Read(), 1)\n"),
        OK
    );
    assert_eq!(
        rendered(&[("main.bazz", "var line = String.Format(\"\\{0} has \\{1} items\", \"cart\")\n")]),
        "\
error[E0069]: the template has a placeholder {1}, but 1 argument is given
 --> main.bazz:1:26
  |
1 | var line = String.Format(\"\\{0} has \\{1} items\", \"cart\")
  |                          ^^^^^^^^^^^^^^^^^^^^^ placeholder {1} needs argument number 1, counting from 0
  |
  = help: pass one argument for each placeholder, or number the placeholders from 0
"
    );
}

#[test]
fn a_library_name_can_be_qualified_with_bazzulto() {
    let own = "class Console {\n  public static function WriteLine(value: Int) { }\n}\n";
    let source = format!("{own}Console.WriteLine(1)\nBazzulto.Console.WriteLine(\"text\")\nvar n: Bazzulto.Int = Bazzulto.Int.Parse(\"1\")\nvar e = new Bazzulto.Error(\"no\")\n");
    assert_eq!(script_codes(&source), OK);
    assert_eq!(
        script_codes(&format!("{own}Console.WriteLine(\"text\")\n")),
        ["E0043"]
    );
    assert_eq!(script_codes("Bazzulto.Nothing.F()\n"), ["E0010"]);
}

#[test]
fn typeof_takes_a_type_name_too() {
    let source = "class Shape { }\nenum Color { Red }\nvar a = typeof(Object).Base\nvar b = typeof(List<Int>).Name\nvar c = typeof Int\nvar d = typeof(Shape).Fields\nvar e = typeof(Color)\nvar f = typeof(Bazzulto.Console).Name\n";
    assert_eq!(script_codes(source), OK);
    assert_eq!(type_of(source, "typeof(List<Int>)"), "Type");
    // Anywhere else a type name is not a value.
    assert_eq!(script_codes("var a = Object\n"), ["E0043"]);
}

#[test]
fn a_known_template_has_no_stray_brace_e0069() {
    for wrong in ["\\{x}", "a \\{ b", "a \\} b", "\\{0:N2}"] {
        let source = format!("var a = String.Format(\"{wrong}\", 1)\n");
        assert_eq!(script_codes(&source), ["E0069"], "{wrong}");
    }
    assert_eq!(
        rendered(&[("main.bazz", "var a = String.Format(\"\\{name}\", 1)\n")]),
        "\
error[E0069]: the template has `{name}`, which is not a placeholder
 --> main.bazz:1:23
  |
1 | var a = String.Format(\"\\{name}\", 1)
  |                       ^^^^^^^^^ a placeholder is a number in braces, such as {0}
  |
  = help: write a literal brace twice, {{ or }}, or number the placeholder: {0}
"
    );
}

#[test]
fn typeof_takes_a_type_parameter() {
    let source = "class Box<T> {\n  public function Kind() Type { return typeof(T) }\n}\nfunction Name<T>(x: T) String { return typeof(T).Name }\n";
    assert_eq!(script_codes(source), OK);
    assert_eq!(type_of(source, "typeof(T).Name"), "String");
}

#[test]
fn a_library_class_of_static_functions_has_no_instances() {
    let source = "import Bazzulto.IO\nvar a = new Environment()\nvar b = new File()\n";
    assert_eq!(script_codes(source), ["E0047", "E0047"]);
}

#[test]
fn the_classes_the_library_declares_are_found_without_an_import() {
    assert_eq!(script_codes("var n: Int = Environment.Args.Length\n"), OK);
    assert_eq!(script_codes("var n = Bazzulto.Environment.ExitCode\n"), OK);
    assert_eq!(script_codes("var n = File.Exists(\"a\")\n"), ["E0010"]);
}

#[test]
fn a_property_of_another_file_can_be_assigned_when_it_has_a_set() {
    let files = [
        ("main.bazz", "var p = new Pen()\np.Width = 2\np.Name = \"x\"\n"),
        (
            "Pen.bazz",
            "public class Pen {\n  public Width: Int { get; set; }\n  public Name: String { get; }\n}\n",
        ),
    ];
    // A message that names the property must not read its name from the
    // wrong file.
    let text = rendered(&files);
    assert!(text.contains("`Name` cannot be assigned"), "{text}");
}
