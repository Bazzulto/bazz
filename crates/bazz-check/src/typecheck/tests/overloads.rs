//! Overloading: which overload a call means (E0061, E0062), overloads
//! that cannot be told apart (E0018), and overriding among overloads
//! (spec chapters 4 and 6).

use super::type_of;
use crate::tests::{rendered, script_codes};

const OK: [&str; 0] = [];

const SHOW: &str = "function Show(x: Int) String { return \"int\" }\nfunction Show(x: Float) Int { return 1 }\nfunction Show(x: String, times: Int) Bool { return true }\n";

fn with_show(line: &str) -> String {
    format!("{SHOW}{line}\n")
}

#[test]
fn a_call_picks_the_overload_that_fits_best() {
    let source = with_show("var a = Show(1)\nvar b = Show(1.5)\nvar c = Show(\"x\", 2)");
    assert_eq!(script_codes(&source), OK);
    // An exact match beats the Int to Float conversion.
    assert_eq!(type_of(&source, "Show(1)"), "String");
    assert_eq!(type_of(&source, "Show(1.5)"), "Int");
    assert_eq!(type_of(&source, "Show(\"x\", 2)"), "Bool");
}

#[test]
fn no_overload_that_fits_is_e0062() {
    assert_eq!(script_codes(&with_show("Show(true)")), ["E0062"]);
    assert_eq!(script_codes(&with_show("Show()")), ["E0062"]);
    assert_eq!(
        rendered(&[("main.bazz", &with_show("Show(true)"))]),
        "\
error[E0062]: no overload of `Show` takes these arguments
 --> main.bazz:4:1
  |
4 | Show(true)
  | ^^^^^^^^^^ this passes (Bool)
  |
  = help: call one of `Show(Int)`, `Show(Float)` or `Show(String, Int)`
"
    );
}

#[test]
fn two_overloads_that_fit_equally_well_are_e0061() {
    let source =
        "function Pick(a: Int, b: Float) { }\nfunction Pick(a: Float, b: Int) { }\nPick(1, 2)\n";
    assert_eq!(script_codes(source), ["E0061"]);
    assert_eq!(
        rendered(&[("main.bazz", source)]),
        "\
error[E0061]: the call to `Pick` is ambiguous
 --> main.bazz:3:1
  |
3 | Pick(1, 2)
  | ^^^^^^^^^^ more than one overload fits equally well
  |
  = help: convert an argument so that one fits best: `Pick(Int, Float)` or `Pick(Float, Int)`
"
    );
    assert_eq!(script_codes("function Pick(a: Int, b: Float) { }\nfunction Pick(a: Float, b: Int) { }\nPick(1, 2.5)\n"), OK);
}

#[test]
fn overloads_with_the_same_parameters_are_e0018() {
    assert_eq!(
        script_codes(
            "function F(x: Int) Int { return x }\nfunction F(y: Int) String { return \"\" }\n"
        ),
        ["E0018"]
    );
    assert_eq!(
        script_codes("class C {\n  function M() { }\n  function M() { }\n}\n"),
        ["E0018"]
    );
    // A field and a method still cannot share a name.
    assert_eq!(
        script_codes("class C {\n  m: Int\n  function m() { }\n}\n"),
        ["W0006", "E0018"]
    );
}

#[test]
fn methods_and_constructors_are_overloaded_too() {
    let class = "class Box {\n  public new() { }\n  public new(size: Int) { }\n  public function Put(x: Int) Int { return x }\n  public function Put(x: String) String { return x }\n}\n";
    let source = format!(
        "{class}var a = new Box()\nvar b = new Box(3)\nvar n = b.Put(1)\nvar s = b.Put(\"x\")\n"
    );
    assert_eq!(script_codes(&source), OK);
    assert_eq!(type_of(&source, "b.Put(\"x\")"), "String");
    assert_eq!(
        script_codes(&format!("{class}var c = new Box(\"x\")\n")),
        ["E0062"]
    );
}

#[test]
fn an_overloaded_name_is_not_a_value_e0046() {
    assert_eq!(script_codes(&with_show("var f = Show")), ["E0046"]);
}

#[test]
fn a_method_with_other_parameters_is_an_overload_not_an_override() {
    let base = "class Base {\n  public function F(x: Int) { }\n}\n";
    assert_eq!(
        script_codes(&format!(
            "{base}class D : Base {{\n  public function F(x: String) {{ }}\n}}\n"
        )),
        OK
    );
    assert_eq!(
        script_codes(&format!(
            "{base}class D : Base {{\n  public function F(x: Int) {{ }}\n}}\n"
        )),
        ["E0056"]
    );
    assert_eq!(
        script_codes(&format!(
            "{base}class D : Base {{\n  public override function F(x: String) {{ }}\n}}\n"
        )),
        ["E0055"]
    );
}
