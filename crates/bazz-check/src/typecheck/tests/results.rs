//! Errors as values: results, E0012, E0015, E0037 and the result methods
//! (spec chapter 9), and fallible constructors (chapter 6).

use super::type_of;
use crate::tests::{rendered, script_codes};

const OK: [&str; 0] = [];

const DIVIDE: &str = "function Divide(a: Int, b: Int) (Int, Error) {\n  if b == 0 { return 0, new Error(\"division by zero\") }\n  return a / b, null\n}\n";

fn with_divide(script: &str) -> Vec<&'static str> {
    script_codes(&format!("{DIVIDE}{script}"))
}

#[test]
fn a_result_is_taken_apart_with_a_nullable_error() {
    let source = format!("{DIVIDE}var q, err = Divide(10, 2)\nif err != null {{\n  Console.WriteLine(err.Message)\n}} else {{\n  Console.WriteLine(q)\n}}\nvar r = Divide(7, 2)\n");
    assert_eq!(script_codes(&source), OK);
    assert_eq!(type_of(&source, "Divide(7, 2)"), "(Int, Error)");
    assert_eq!(
        with_divide("var q, err = Divide(1, 2)\nConsole.WriteLine(err.Message)\n"),
        ["E0031"]
    );
}

#[test]
fn a_discarded_error_is_e0012() {
    assert_eq!(
        rendered(&[("main.bazz", &format!("{DIVIDE}Divide(10, 0)\n"))]),
        "\
error[E0012]: the Error from Divide(...) is discarded
 --> main.bazz:5:1
  |
5 | Divide(10, 0)
  | ^^^^^^^^^^^^^ this returns (Int, Error)
  |
  = help: handle it, use .Try(), or write `_ = Divide(10, 0)`
"
    );
    assert_eq!(with_divide("_ = Divide(5, 0)\n"), OK);
    assert_eq!(
        script_codes("function Check() Error { return null }\nCheck()\n"),
        ["E0012"]
    );
}

#[test]
fn the_value_of_a_result_waits_for_its_error_e0037() {
    assert_eq!(
        with_divide("var q, err = Divide(1, 0)\nConsole.WriteLine(q)\n"),
        ["E0037"]
    );
    assert_eq!(
        with_divide("var q, err = Divide(1, 0)\nif err == null { Console.WriteLine(q) }\n"),
        OK
    );
    let early = "function F() Int {\n  var q, err = Divide(1, 0)\n  if err != null { return 0 }\n  return q\n}\n";
    assert_eq!(with_divide(early), OK);
    assert_eq!(
        with_divide("var r = Divide(7, 2)\nvar v, e = r\nConsole.WriteLine(v)\n"),
        ["E0037"]
    );
    assert_eq!(
        with_divide("var q, _ = Divide(1, 0)\nConsole.WriteLine(q)\n"),
        ["E0037"]
    );
}

#[test]
fn try_needs_a_function_that_returns_an_error_e0015() {
    let good = "function F() (Int, Error) {\n  var n = Divide(1, 2).Try()\n  return n, null\n}\n";
    assert_eq!(with_divide(good), OK);
    assert_eq!(
        rendered(&[(
            "main.bazz",
            &format!("{DIVIDE}function Half(n: Int) Int {{\n  return Divide(n, 2).Try()\n}}\n")
        )]),
        "\
error[E0015]: `.Try()` is used in a function that does not return an Error
 --> main.bazz:6:23
  |
6 |   return Divide(n, 2).Try()
  |                       ^^^^^ Half returns Int, so there is no Error to pass back
  |
  = help: make Half return (Int, Error), or handle the Error here with .OrElse(...) or .OrThrow(...)
"
    );
    assert_eq!(with_divide("var n = Divide(1, 2).Try()\n"), ["E0015"]);
}

#[test]
fn or_else_or_throw_and_map_error_have_their_types() {
    let source = format!("{DIVIDE}var x = Divide(1, 0).OrElse(-1)\nvar y = Divide(4, 2).OrThrow(\"bad\")\nvar z = Divide(1, 0).MapError(e => new Error(\"calc: \" + e.Message))\n");
    assert_eq!(script_codes(&source), OK);
    assert_eq!(type_of(&source, "Divide(1, 0).OrElse(-1)"), "Int");
    assert_eq!(
        type_of(
            &source,
            "Divide(1, 0).MapError(e => new Error(\"calc: \" + e.Message))"
        ),
        "(Int, Error)"
    );
    assert_eq!(
        with_divide("var x = Divide(1, 0).OrElse(\"x\")\n"),
        ["E0043"]
    );
}

#[test]
fn a_fallible_constructor_gives_a_result() {
    let file = "class File {\n  public new(path: String) Error {\n    if path == \"\" { return new Error(\"empty\") }\n  }\n}\n";
    let source = format!("{file}var f, err = new File(\"/etc\")\nvar r = new File(\"x\")\n");
    assert_eq!(script_codes(&source), OK);
    assert_eq!(type_of(&source, "new File(\"x\")"), "(File, Error)");
    let logged = format!("{file}class Logged : File {{\n  public new(path: String) Error {{\n    base(path).Try()\n  }}\n}}\n");
    assert_eq!(script_codes(&logged), OK);
    let not_fallible = format!("{file}class Logged : File {{\n  public new(path: String) {{\n    base(path).Try()\n  }}\n}}\n");
    assert_eq!(script_codes(&not_fallible), ["E0015"]);
    let dropped = format!("{file}class Logged : File {{\n  public new(path: String) Error {{\n    base(path)\n  }}\n}}\n");
    assert_eq!(script_codes(&dropped), ["E0012"]);
}

#[test]
fn or_throw_works_on_a_bare_error_too() {
    let source = "function Save() Error { return null }\nSave().OrThrow(\"cannot save\")\n";
    assert_eq!(script_codes(source), Vec::<&str>::new());
    assert_eq!(
        type_of(source, "Save().OrThrow(\"cannot save\")"),
        "nothing"
    );
}

#[test]
fn try_in_a_lambda_needs_a_written_error_result_e0015() {
    let written = format!("{DIVIDE}var f = (n: Int) (Int, Error) => {{\n  var q = Divide(n, 2).Try()\n  return q, null\n}}\n");
    assert_eq!(script_codes(&written), OK);
    let inferred = format!("{DIVIDE}var f = (n: Int) => Divide(n, 2).Try()\n");
    assert_eq!(script_codes(&inferred), ["E0015"]);
    // Even where the place it goes expects an Error result.
    let expected = format!("{DIVIDE}function Run(f: (Int) => (Int, Error)) {{ }}\nRun(n => {{\n  var q = Divide(n, 2).Try()\n  return q, null\n}})\n");
    assert_eq!(script_codes(&expected), ["E0015"]);
    assert_eq!(
        rendered(&[("main.bazz", &inferred)]),
        "\
error[E0015]: `.Try()` is used in a lambda that does not declare an Error result
 --> main.bazz:5:34
  |
5 | var f = (n: Int) => Divide(n, 2).Try()
  |                                  ^^^^^ this lambda does not write its result
  |
  = help: write the result after the parameters, such as `(x: Int) (Int, Error) => ...`, or handle the Error here with .OrElse(...) or .OrThrow(...)
"
    );
}

#[test]
fn try_on_a_result_with_two_values_gives_both() {
    let source = "function Split(s: String) (String, String, Error) { return s, s, null }\nfunction F() Error {\n  var parts = Split(\"a\").Try()\n  return null\n}\n";
    assert_eq!(script_codes(source), OK);
    assert_eq!(type_of(source, "Split(\"a\").Try()"), "(String, String)");
}
