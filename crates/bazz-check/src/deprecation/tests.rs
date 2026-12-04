//! Tests for W0013: a use of a declaration whose doc comment has a
//! `- Deprecated` section (spec chapter 19, "Deprecation").

use crate::tests::{codes, rendered, script_codes};

#[test]
fn a_call_of_a_deprecated_function_is_w0013_with_its_text_as_help() {
    let source = "/// Shouts.\n/// - Deprecated 1.2: use `Yell` instead\nfunction Shout() { }\nfunction Yell() { }\nShout()\n";
    assert_eq!(
        rendered(&[("main.bazz", source)]),
        "warning[W0013]: `Shout` is deprecated since 1.2
 --> main.bazz:5:1
  |
5 | Shout()
  | ^^^^^ deprecated
  |
  = help: use `Yell` instead
"
    );
}

#[test]
fn without_a_version_or_a_text_the_message_still_helps() {
    let source = "/// - Deprecated:\nfunction Shout() { }\nShout()\n";
    let text = rendered(&[("main.bazz", source)]);
    assert!(
        text.starts_with("warning[W0013]: `Shout` is deprecated\n"),
        "{text}"
    );
    assert!(
        text.contains("= help: its documentation says what to use instead"),
        "{text}"
    );
}

#[test]
fn every_kind_of_declaration_warns_where_it_is_used() {
    let source = "\
/// - Deprecated 1.1: use `Shape`
class Old { }
class Box {
  /// - Deprecated: use `Width`
  public size: Int = 0
  /// - Deprecated: use `Area`
  public Size: Int { get { return 0 } }
  /// - Deprecated: use `Make`
  public static function Build() Box { return new Box() }
  /// - Deprecated: use `LIMIT`
  public const MAX = 3
}
enum Color {
  Red,
  /// - Deprecated: use `Red`
  Crimson
}
/// - Deprecated: use `LIMIT`
const TOP = 1
var o: Old? = null
var b = Box.Build()
var s = b.size + b.Size + Box.MAX + TOP
var c = Color.Crimson
";
    assert_eq!(script_codes(source), ["W0013"; 7]);
}

#[test]
fn a_deprecated_method_of_an_interface_warns_through_the_interface() {
    let source = "interface IGreeter {\n  /// - Deprecated: use `Greet`\n  function Hello() String\n}\nfunction Use(g: IGreeter) String { return g.Hello() }\n";
    assert_eq!(script_codes(source), ["W0013"]);
}

#[test]
fn a_deprecated_constructor_warns_for_new_and_for_base() {
    let source = "\
class Point {
  public new() { }
  /// - Deprecated: use `new Point()`
  public new(x: Int) { }
}
class Pixel : Point {
  public new() { base(1) }
}
var a = new Point()
var b = new Point(2)
";
    assert_eq!(script_codes(source), ["W0013", "W0013"]);
}

#[test]
fn uses_inside_deprecated_code_and_the_declaration_itself_are_quiet() {
    let source = "/// - Deprecated: use `Yell`\nfunction Shout() { Shout() }\n/// - Deprecated: use `Yell`\nfunction Holler() { Shout() }\n";
    assert_eq!(script_codes(source), Vec::<&str>::new());
}

#[test]
fn a_deprecated_declaration_of_another_namespace_warns_in_the_file_that_uses_it() {
    let files = [
        (
            "Text/Shout.bazz",
            "namespace Text\n/// - Deprecated 2.3: use `Text.Yell`\npublic function Shout() { }\n",
        ),
        ("main.bazz", "import Text\nShout()\n"),
    ];
    assert_eq!(codes(&files), ["W0013"]);
}

#[test]
fn a_deprecation_never_stops_the_program() {
    let source = "/// - Deprecated: use `Yell`\nfunction Shout() { }\nShout()\n";
    assert!(!crate::tests::run(&[("main.bazz", source)]).has_errors());
}

// No real member of the library is deprecated yet, so these use the
// members that `library.rs` adds to `String` and the enums it adds, in
// the unit tests only.

#[test]
fn a_deprecated_method_of_a_built_in_type_warns_with_its_text() {
    let text = rendered(&[("main.bazz", "var s = \"a\".TestOld()\n")]);
    assert_eq!(
        text,
        "warning[W0013]: `TestOld` is deprecated since 0.1
 --> main.bazz:1:13
  |
1 | var s = \"a\".TestOld()
  |             ^^^^^^^ deprecated
  |
  = help: use `Lower`
"
    );
}

#[test]
fn a_deprecated_property_and_static_function_of_a_built_in_type_warn() {
    let source = "var n = \"a\".TestOldSize\nvar s = String.TestOldStatic()\n";
    assert_eq!(script_codes(source), ["W0013", "W0013"]);
}

#[test]
fn a_deprecated_library_enum_and_value_warn() {
    assert_eq!(script_codes("var k = TestKind.Stale\n"), ["W0013"]);
    assert_eq!(script_codes("var k = TestKind.Fresh\n"), Vec::<&str>::new());
    assert!(script_codes("var k: TestOldKind? = null\n").contains(&"W0013"));
}

#[test]
fn a_deprecated_library_member_used_in_a_deprecated_declaration_is_quiet() {
    let source = "/// - Deprecated: gone soon\nfunction Old() String { return \"a\".TestOld() }\n";
    assert_eq!(script_codes(source), Vec::<&str>::new());
}

#[test]
fn a_deprecated_constructor_of_a_built_in_class_warns_for_new_and_base() {
    let text = rendered(&[("main.bazz", "var e = new OverflowError(\"no\")\n")]);
    assert!(
        text.starts_with(
            "warning[W0013]: this constructor of `OverflowError` is deprecated since 0.1\n"
        ),
        "{text}"
    );
    assert!(text.contains("= help: use `Error`"), "{text}");
    let derived = "class Mine : OverflowError {\n  public new() { base(\"x\") }\n}\n";
    assert_eq!(script_codes(derived), ["W0013"]);
}
