//! Results, what a `try` expression gives: taking one apart, E0012, E0037
//! and the result methods (spec chapter 9). A tuple you write, even one
//! that holds an Error, is ordinary data, and a constructor has no result.

use super::type_of;
use crate::tests::{rendered, script_codes};

const OK: [&str; 0] = [];

const DIVIDE: &str = "function Divide(a: Int, b: Int) Int throws {\n  if b == 0 { throw new Error(\"division by zero\") }\n  return a / b\n}\n";

fn with_divide(script: &str) -> Vec<&'static str> {
    script_codes(&format!("{DIVIDE}{script}"))
}

#[test]
fn a_result_is_taken_apart_with_a_nullable_error() {
    let source = format!("{DIVIDE}var q, err = try Divide(10, 2)\nif err != null {{\n  Console.WriteLine(err.Message)\n}} else {{\n  Console.WriteLine(q)\n}}\nvar r = try Divide(7, 2)\n");
    assert_eq!(script_codes(&source), OK);
    assert_eq!(type_of(&source, "try Divide(7, 2)"), "(Int, Error)");
    assert_eq!(
        with_divide("var q, err = try Divide(1, 2)\nConsole.WriteLine(err.Message)\n"),
        ["E0031"]
    );
    // The approved way to pass it on: `throw err`, after the check.
    let passed_on = "function Half(n: Int) Int throws {\n  var q, err = try Divide(n, 2)\n  if err != null { throw err }\n  return q\n}\n";
    assert_eq!(with_divide(passed_on), OK);
    // `return err` from a function that gives an Int is a type error.
    let returned = "function Half(n: Int) Int {\n  var q, err = try Divide(n, 2)\n  if err != null { return err }\n  return q\n}\n";
    assert_eq!(with_divide(returned), ["E0043"]);
    let text = rendered(&[("main.bazz", &format!("{DIVIDE}{returned}"))]);
    assert!(
        text.contains(
            "help: to pass the Error on, throw it: `throw err`, in a function marked `throws`"
        ),
        "{text}"
    );
}

#[test]
fn a_result_with_no_value_is_its_error() {
    let source = "function Save() throws { }\nvar err = try Save()\nif err != null { Console.WriteLine(err.Message) }\n";
    assert_eq!(script_codes(source), OK);
    assert_eq!(type_of(source, "try Save()"), "Error?");
}

#[test]
fn a_tuple_with_an_error_is_ordinary_data() {
    // Declared, returned and taken apart like any tuple: its Error is not
    // nullable, it has no result methods, and dropping it is no mistake.
    let source = "function Last() (Int, Error) { return 1, new Error(\"x\") }\nvar n, e = Last()\nConsole.WriteLine(n + e.Message.Length)\nLast()\n";
    assert_eq!(script_codes(source), OK);
    assert_eq!(
        script_codes("function Last() (Int, Error) { return 1, null }\n"),
        ["E0030"]
    );
    assert_eq!(
        script_codes(
            "function Last() (Int, Error?) { return 1, null }\nvar n = Last().OrElse(0)\n"
        ),
        ["E0010"]
    );
    assert_eq!(
        script_codes("function Check() Error? { return null }\nCheck()\n"),
        OK
    );
}

#[test]
fn a_discarded_error_is_e0012() {
    assert_eq!(
        rendered(&[("main.bazz", &format!("{DIVIDE}try Divide(10, 0)\n"))]),
        "\
error[E0012]: the Error from `try Divide(10, 0)` is discarded
 --> main.bazz:5:1
  |
5 | try Divide(10, 0)
  | ^^^^^^^^^^^^^^^^^ this gives (Int, Error)
  |
  = help: check it: `var value, err = try Divide(10, 0)`, or discard it on purpose: `_ = try Divide(10, 0)`
"
    );
    assert_eq!(with_divide("_ = try Divide(5, 0)\n"), OK);
    assert_eq!(
        script_codes("function Check() throws { }\ntry Check()\n"),
        ["E0012"]
    );
    assert_eq!(with_divide("(try Divide(5, 0))\n"), ["E0012"]);
}

#[test]
fn the_value_of_a_result_waits_for_its_error_e0037() {
    assert_eq!(
        with_divide("var q, err = try Divide(1, 0)\nConsole.WriteLine(q)\n"),
        ["E0037"]
    );
    assert_eq!(
        with_divide("var q, err = try Divide(1, 0)\nif err == null { Console.WriteLine(q) }\n"),
        OK
    );
    let early = "function F() Int {\n  var q, err = try Divide(1, 0)\n  if err != null { return 0 }\n  return q\n}\n";
    assert_eq!(with_divide(early), OK);
    assert_eq!(
        with_divide("var r = try Divide(7, 2)\nvar v, e = r\nConsole.WriteLine(v)\n"),
        ["E0037"]
    );
    // `_` in the place of the Error discards it on purpose; the value
    // next to it then means nothing.
    assert_eq!(
        with_divide("var q, _ = try Divide(1, 0)\nConsole.WriteLine(q)\n"),
        ["E0037"]
    );
    assert_eq!(with_divide("var q, _ = try Divide(1, 0)\n"), OK);
}

#[test]
fn try_is_not_a_method_any_more() {
    assert_eq!(with_divide("var n = (try Divide(1, 2)).Try()\n"), ["E0010"]);
}

#[test]
fn or_else_or_throw_and_map_error_have_their_types() {
    let source = format!("{DIVIDE}var x = (try Divide(1, 0)).OrElse(-1)\nvar y = (try Divide(4, 2)).OrThrow(\"bad\")\nvar z = (try Divide(1, 0)).MapError(e => new Error(\"calc: \" + e.Message))\n");
    assert_eq!(script_codes(&source), OK);
    assert_eq!(type_of(&source, "(try Divide(1, 0)).OrElse(-1)"), "Int");
    assert_eq!(
        type_of(
            &source,
            "(try Divide(1, 0)).MapError(e => new Error(\"calc: \" + e.Message))"
        ),
        "(Int, Error)"
    );
    assert_eq!(
        with_divide("var x = (try Divide(1, 0)).OrElse(\"x\")\n"),
        ["E0043"]
    );
}

#[test]
fn or_throw_throws_so_it_needs_a_place_that_handles_it() {
    let inside =
        "function Half(n: Int) Int {\n  return (try Divide(n, 2)).OrThrow(\"halving\")\n}\n";
    assert_eq!(with_divide(inside), ["E0071"]);
    let marked =
        "function Half(n: Int) Int throws {\n  return (try Divide(n, 2)).OrThrow(\"halving\")\n}\n";
    assert_eq!(with_divide(marked), OK);
    // OrElse never throws.
    let fallback = "function Half(n: Int) Int {\n  return (try Divide(n, 2)).OrElse(0)\n}\n";
    assert_eq!(with_divide(fallback), OK);
}

#[test]
fn or_throw_works_on_a_bare_error_too() {
    let source = "function Save() throws { }\n(try Save()).OrThrow(\"cannot save\")\n";
    assert_eq!(script_codes(source), OK);
    assert_eq!(
        type_of(source, "(try Save()).OrThrow(\"cannot save\")"),
        "nothing"
    );
    assert_eq!(
        script_codes("function Save() throws { }\nvar x = (try Save()).OrElse(1)\n"),
        ["E0010"]
    );
}

#[test]
fn a_result_of_two_values_gives_both() {
    let source = "function Split(s: String) (String, String) throws { return s, s }\nvar a, b, err = try Split(\"a\")\nvar parts = (try Split(\"a\")).OrElse((\"\", \"\"))\n";
    assert_eq!(script_codes(source), OK);
    assert_eq!(
        type_of(source, "(try Split(\"a\")).OrElse((\"\", \"\"))"),
        "(String, String)"
    );
}

#[test]
fn a_constructor_has_no_result() {
    let source = "class File {\n  public new(path: String) Error { }\n}\n";
    assert_eq!(
        rendered(&[("main.bazz", source)]),
        "\
error[E0050]: expected `{` or `throws`, found the name `Error`
 --> main.bazz:2:28
  |
2 |   public new(path: String) Error { }
  |                            ^^^^^ expected `{` or `throws`
  |
  = help: a constructor has no result; one that can fail is marked `throws` and throws: `new(path: String) throws { ... }`
"
    );
    let throwing = "class File {\n  public new(path: String) throws {\n    if path == \"\" { throw new Error(\"empty\") }\n  }\n}\nvar f, err = try new File(\"/etc\")\n";
    assert_eq!(script_codes(throwing), OK);
    assert_eq!(type_of(throwing, "try new File(\"/etc\")"), "(File, Error)");
    let returned = "class File {\n  public new(path: String) {\n    if path == \"\" { return new Error(\"empty\") }\n  }\n}\n";
    assert_eq!(script_codes(returned), ["E0043"]);
}
