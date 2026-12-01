//! Static methods in interfaces (spec chapter 6) and the calls a generic
//! makes through its type parameter, `T.Parse(text)` (spec chapter 7):
//! `IParsable<T>` and the library types that implement it (chapter 13).

use super::type_of;
use crate::tests::{rendered, script_codes};

const OK: [&str; 0] = [];

const VERSION: &str = "class Version : IParsable<Version> {\n  public major: Int\n  public new(major: Int) { this.major = major }\n  public static function Parse(text: String) Version throws {\n    return new Version(Int.Parse(text))\n  }\n}\n";

const READ: &str =
    "function Read<T>(text: String) T throws where T : IParsable<T> {\n  return T.Parse(text)\n}\n";

#[test]
fn a_generic_calls_the_static_method_through_its_type_parameter() {
    let source = format!("{VERSION}{READ}var v = Read<Version>(\"3\")\nvar n = Read<Int>(\"4\")\nvar b = Read<Byte>(\"5\")\nvar f = Read<Float>(\"0.5\")\nvar t = Read<Bool>(\"true\")\nvar c = Read<Char>(\"c\")\nvar m = Version.Parse(\"1\").major\n");
    assert_eq!(script_codes(&source), OK);
    assert_eq!(type_of(&source, "T.Parse(text)"), "T");
    assert_eq!(type_of(&source, "Read<Version>(\"3\")"), "Version");
    assert_eq!(type_of(&source, "Read<Byte>(\"5\")"), "Byte");
    // A number fits the interface of its own type, as a value too.
    assert_eq!(script_codes("var p: IParsable<Int> = 5\n"), OK);
    assert_eq!(script_codes("var p: IParsable<Float> = 5\n"), ["E0043"]);
}

#[test]
fn every_parsable_library_type_has_parse() {
    for ty in [
        "Int", "Int64", "Float", "Float64", "Byte", "UInt8", "Int8", "Int16", "Int32", "UInt16",
        "UInt32", "UInt64", "Float32", "Bool", "Char",
    ] {
        let source = format!("var x = {ty}.Parse(\"1\")\n");
        assert_eq!(script_codes(&source), OK, "{ty}");
    }
    assert_eq!(script_codes("var x = String.Parse(\"1\")\n"), ["E0010"]);
}

#[test]
fn a_static_call_throws_when_the_interface_method_does() {
    let quiet =
        "function Read<T>(text: String) T where T : IParsable<T> {\n  return T.Parse(text)\n}\n";
    assert_eq!(script_codes(quiet), ["E0071"]);
}

#[test]
fn a_static_interface_method_is_kept_by_a_static_method() {
    let instance = "class Version : IParsable<Version> {\n  public function Parse(text: String) Version { return this }\n}\n";
    assert_eq!(script_codes(instance), ["E0057"]);
    let missing = "class Version : IParsable<Version> { }\n";
    assert_eq!(script_codes(missing), ["E0057"]);
    let hidden = "class Version : IParsable<Version> {\n  static function Parse(text: String) Version { return new Version() }\n}\n";
    assert_eq!(script_codes(hidden), ["E0058"]);
    // And an instance interface method is not kept by a static one.
    let static_for_instance = "interface IShape {\n  function Area() Float\n}\nclass Circle : IShape {\n  public static function Area() Float { return 1.0 }\n}\n";
    assert_eq!(script_codes(static_for_instance), ["E0057"]);
}

#[test]
fn an_abstract_class_still_provides_its_static_methods() {
    let source = "abstract class Shape : IParsable<Shape> { }\n";
    assert_eq!(
        rendered(&[("main.bazz", source)]),
        "\
error[E0057]: `Shape` does not implement `IParsable.Parse`
 --> main.bazz:1:16
  |
1 | abstract class Shape : IParsable<Shape> { }
  |                ^^^^^ a static method belongs to the class itself, so a derived class cannot provide it
  |
  = help: add the missing static method to Shape
"
    );
    let kept = "abstract class Shape : IParsable<Shape> {\n  public static function Parse(text: String) Shape throws { throw new Error(\"abstract\") }\n}\n";
    assert_eq!(script_codes(kept), OK);
}

#[test]
fn an_interface_has_no_body_to_run_e0081() {
    let source = "interface IMake {\n  static function Make() IMake\n}\nvar m = IMake.Make()\n";
    assert_eq!(
        rendered(&[("main.bazz", source)]),
        "\
error[E0081]: `IMake.Make` is a static method of an interface, called through the interface
 --> main.bazz:4:15
  |
4 | var m = IMake.Make()
  |               ^^^^ `IMake.Make` has no body to run
  |
  = help: call it through a class that implements IMake, or through a type parameter constrained by it: `T.Make(...)`
"
    );
}

#[test]
fn an_interface_cannot_stand_for_a_type_parameter_with_statics_e0034() {
    let source =
        format!("{READ}interface IShape : IParsable<IShape> {{ }}\nvar s = Read<IShape>(\"x\")\n");
    assert_eq!(
        rendered(&[("main.bazz", &source)]),
        "\
error[E0034]: `IShape` is an interface, and has no `IParsable.Parse` of its own
 --> main.bazz:5:9
  |
5 | var s = Read<IShape>(\"x\")
  |         ^^^^^^^^^^^^^^^^^ here `T` is IShape
  |
  = help: Read may call `T.Parse`: pass a type that implements IParsable<IShape> itself, such as a class
"
    );
    // An interface with no static method may stand for one.
    let plain = "interface IHasArea {\n  function Area() Float\n}\nfunction Same<T>(x: T) T where T : IHasArea { return x }\nfunction Pass(s: IHasArea) IHasArea { return Same<IHasArea>(s) }\n";
    assert_eq!(script_codes(plain), OK);
    let class_type = format!("{READ}interface IShape : IParsable<IShape> {{ }}\nclass Box<T> where T : IParsable<T> {{ }}\nvar b = new Box<IShape>()\n");
    assert_eq!(script_codes(&class_type), ["E0034"]);
}

#[test]
fn what_a_type_parameter_does_not_promise() {
    assert_eq!(
        script_codes(
            "function Read<T>(text: String) T where T : IParsable<T> {\n  return T.Make(text)\n}\n"
        ),
        ["E0035"]
    );
    let instance = "interface IShape {\n  function Area() Float\n}\nfunction Measure<T>() Float where T : IShape {\n  return T.Area()\n}\n";
    assert_eq!(script_codes(instance), ["E0048"]);
    let through_value =
        "function Again<T>(x: T) T throws where T : IParsable<T> {\n  return x.Parse(\"1\")\n}\n";
    let text = rendered(&[("main.bazz", through_value)]);
    assert!(text.contains("error[E0048]"), "{text}");
    assert!(
        text.contains("use it through the class: `T.Parse`"),
        "{text}"
    );
    // Alone, without a dot, a type parameter is not a value.
    assert_eq!(
        script_codes("function F<T>() where T : IParsable<T> {\n  var t = T\n}\n"),
        ["E0010"]
    );
}
