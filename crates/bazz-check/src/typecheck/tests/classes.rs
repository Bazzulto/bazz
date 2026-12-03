//! The rules of classes that need types: overrides, abstract methods,
//! interfaces, static fields and constructors (spec chapter 6).

use crate::tests::{rendered, script_codes};

const OK: [&str; 0] = [];

const SHAPE: &str = "abstract class Shape {\n  protected abstract function Area() Float\n  public function Describe() String { return \"shape\" }\n  function Secret() Int { return 1 }\n}\n";

fn with_shape(rest: &str) -> Vec<&'static str> {
    script_codes(&format!("{SHAPE}{rest}"))
}

#[test]
fn an_override_replaces_a_visible_base_method_with_its_signature() {
    assert_eq!(with_shape("class Circle : Shape {\n  protected override function Area() Float { return 1.0 }\n}\n"), OK);
    assert_eq!(
        with_shape(
            "class Circle : Shape {\n  protected override function Area() Int { return 1 }\n}\n"
        ),
        ["E0055"]
    );
    assert_eq!(with_shape("class Circle : Shape {\n  protected override function Area() Float { return 1.0 }\n  override function Volume() { }\n}\n"), ["E0055"]);
    assert_eq!(with_shape("class Circle : Shape {\n  protected override function Area() Float { return 1.0 }\n  public override function Secret() Int { return 2 }\n}\n"), ["E0036"]);
}

#[test]
fn an_override_keeps_the_visibility_e0040() {
    let source = format!("{SHAPE}class Circle : Shape {{\n  public override function Area() Float {{ return 1.0 }}\n}}\n");
    let rendered = rendered(&[("main.bazz", &source)]);
    assert!(
        rendered.contains("error[E0040]: the override of `Area` changes its visibility"),
        "{rendered}"
    );
    assert!(
        rendered.contains(
            "= help: keep the same visibility: `protected override function Area() Float`"
        ),
        "{rendered}"
    );
}

#[test]
fn a_method_that_replaces_one_says_override_e0056() {
    assert_eq!(with_shape("class Circle : Shape {\n  protected override function Area() Float { return 1.0 }\n  public function Describe() String { return \"c\" }\n}\n"), ["E0056"]);
}

#[test]
fn a_class_that_is_not_abstract_implements_everything_e0057() {
    assert_eq!(
        rendered(&[("main.bazz", &format!("{SHAPE}class Circle : Shape {{ }}\n"))]),
        "\
error[E0057]: `Circle` does not implement `Shape.Area`
 --> main.bazz:6:7
  |
6 | class Circle : Shape { }
  |       ^^^^^^ Circle is not abstract, so nothing may be missing
  |
  = help: add the missing method to Circle, or make it `abstract class Circle`
"
    );
    let interface = "interface IDescribable {\n  function Describe() String\n}\n";
    assert_eq!(
        script_codes(&format!("{interface}class A : IDescribable {{ }}\n")),
        ["E0057"]
    );
    assert_eq!(
        script_codes(&format!(
            "{interface}abstract class A : IDescribable {{ }}\n"
        )),
        OK
    );
    assert_eq!(script_codes(&format!("{interface}class A : IDescribable {{\n  public function Describe() Int {{ return 1 }}\n}}\n")), ["E0057"]);
}

#[test]
fn an_interface_method_is_implemented_with_its_visibility_e0058() {
    let source = "interface IDescribable {\n  function Describe() String\n}\nclass A : IDescribable {\n  function Describe() String { return \"a\" }\n}\n";
    assert_eq!(script_codes(source), ["E0058"]);
}

#[test]
fn abstract_and_override_fit_only_some_methods_e0053() {
    assert_eq!(
        script_codes("class P {\n  protected abstract function X()\n}\n"),
        ["E0053"]
    );
    assert_eq!(
        script_codes("abstract class P {\n  abstract function X()\n}\n"),
        ["E0053"]
    );
    assert_eq!(
        script_codes("abstract class P {\n  protected static abstract function X()\n}\n"),
        ["E0053"]
    );
}

#[test]
fn a_static_field_must_be_readonly_e0039() {
    assert_eq!(
        script_codes("class Counter {\n  static hits: Int = 0\n}\n"),
        ["E0039"]
    );
    assert_eq!(
        script_codes("class Config {\n  public static readonly DEFAULT_PATH: String = \"/x\"\n}\n"),
        OK
    );
}

#[test]
fn abstract_classes_and_interfaces_have_no_instances_e0047() {
    assert_eq!(with_shape("var s = new Shape()\n"), ["E0047"]);
    assert_eq!(
        script_codes("interface IThing { }\nvar i = new IThing()\n"),
        ["E0047"]
    );
}

#[test]
fn a_base_constructor_that_needs_arguments_is_called_e0059() {
    let base = "class Base {\n  protected new(label: String) { }\n}\n";
    assert_eq!(
        script_codes(&format!(
            "{base}class D : Base {{\n  public new() {{ base(\"d\") }}\n}}\n"
        )),
        OK
    );
    assert_eq!(
        script_codes(&format!(
            "{base}class D : Base {{\n  public new() {{ }}\n}}\n"
        )),
        ["E0059"]
    );
    assert_eq!(
        script_codes(&format!("{base}class D : Base {{ }}\n")),
        ["E0059"]
    );
    assert_eq!(
        script_codes(&format!(
            "{base}class D : Base {{\n  public new() {{ base(1) }}\n}}\n"
        )),
        ["E0043"]
    );
}

#[test]
fn a_constructor_follows_its_visibility() {
    assert_eq!(
        script_codes("class K {\n  new() { }\n}\nvar k = new K()\n"),
        ["E0021"]
    );
    assert_eq!(script_codes("class K { }\nvar k = new K()\n"), OK);
}

#[test]
fn equals_and_hash_code_are_overridden_like_to_string() {
    let ok = "class P {\n  public override function Equals(other: Object?) Bool { return true }\n  public override function HashCode() Int { return 1 }\n}\n";
    assert_eq!(script_codes(ok), OK);
    assert_eq!(
        script_codes("class P {\n  public function HashCode() Int { return 1 }\n}\n"),
        ["E0056"]
    );
    assert_eq!(
        script_codes(
            "class P {\n  public override function Equals(other: Object?) Int { return 1 }\n}\n"
        ),
        ["E0055"]
    );
    // Other parameters make another overload, not an override.
    assert_eq!(
        script_codes("class P {\n  public function Equals(other: P) Bool { return true }\n}\n"),
        OK
    );
}

#[test]
fn base_calls_an_abstract_method_e0065() {
    let source = format!("{SHAPE}class Circle : Shape {{\n  protected override function Area() Float {{ return base.Area() }}\n}}\n");
    assert_eq!(script_codes(&source), ["E0065"]);
    assert_eq!(
        rendered(&[("main.bazz", &source)]),
        "\
error[E0065]: `base.Area` calls an abstract method
 --> main.bazz:7:58
  |
7 |   protected override function Area() Float { return base.Area() }
  |                                                          ^^^^ `Shape.Area` has no body to run
  |
  = help: call `Area()` without `base.`, or give `Shape.Area` a body
"
    );
}

#[test]
fn a_method_inherited_through_a_generic_base_implements_an_interface() {
    let source = "interface IHolder<T> {\n  function Get() T\n}\n\
        class Box<T> : IHolder<T> {\n  public function Get() T { return this.value }\n  value: T\n  public new(value: T) { this.value = value }\n}\n\
        class IntBox : Box<Int> {\n  public new() { base(1) }\n}\n";
    assert_eq!(script_codes(source), Vec::<&str>::new());
}
