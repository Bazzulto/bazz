//! Calls: arguments, generic functions and classes, type argument
//! inference and `where` constraints (spec chapters 4 and 7).

use super::type_of;
use crate::tests::{rendered, script_codes};

const OK: [&str; 0] = [];

#[test]
fn a_call_takes_one_argument_of_the_right_type_per_parameter() {
    let divide = "function Divide(a: Int, b: Int) Int { return a / b }\n";
    assert_eq!(script_codes(&format!("{divide}var q = Divide(1, 2)\n")), OK);
    assert_eq!(
        rendered(&[("main.bazz", &format!("{divide}var q = Divide(1)\n"))]),
        "\
error[E0044]: `Divide` takes 2 arguments, but 1 is given
 --> main.bazz:2:9
  |
2 | var q = Divide(1)
  |         ^^^^^^^^^ this call has 1 argument
  |
  = help: pass one value for each parameter: Divide(Int, Int)
"
    );
    assert_eq!(
        script_codes(&format!("{divide}var q = Divide(1, \"2\")\n")),
        ["E0043"]
    );
    assert_eq!(
        script_codes(&format!("{divide}var q = Divide(1, 2.5)\n")),
        ["E0032"]
    );
    assert_eq!(script_codes("var n = 1\nn(2)\n"), ["E0043"]);
}

#[test]
fn type_arguments_are_inferred_from_the_arguments() {
    let swap = "function Swap<T>(pair: (T, T)) (T, T) {\n  var a, b = pair\n  return b, a\n}\n";
    let source = format!("{swap}var s = Swap((1, 2))\nvar t = Swap<String>((\"a\", \"b\"))\n");
    assert_eq!(script_codes(&source), OK);
    assert_eq!(type_of(&source, "Swap((1, 2))"), "(Int, Int)");
    assert_eq!(
        script_codes(&format!(
            "{swap}var s = Swap<String, Int>((\"a\", \"b\"))\n"
        )),
        ["E0044"]
    );
    assert_eq!(
        script_codes("function Make<T>() List<T> { return [] }\nvar m = Make()\n"),
        ["E0046"]
    );
    assert_eq!(
        script_codes("function Make<T>() List<T> { return [] }\nvar m: List<Int> = Make<Int>()\n"),
        OK
    );
}

#[test]
fn a_generic_class_needs_its_type_arguments_e0044() {
    let class = "class Box<T> {\n  public new(value: T) { }\n}\n";
    assert_eq!(
        script_codes(&format!("{class}var b = new Box<Int>(1)\n")),
        OK
    );
    assert_eq!(
        script_codes(&format!("{class}var b = new Box(1)\n")),
        ["E0044"]
    );
    assert_eq!(script_codes("var xs: List<Int, Int> = []\n"), ["E0044"]);
    assert_eq!(
        script_codes(&format!("{class}var b = new Box<Int>(\"a\")\n")),
        ["E0043"]
    );
}

#[test]
fn a_type_argument_must_meet_its_constraint_e0034() {
    let larger = "interface IHasArea {\n  function Area() Float\n}\nfunction Larger<T>(a: T, b: T) T where T : IHasArea {\n  return a\n}\nclass Circle : IHasArea {\n  public new() { }\n  public function Area() Float { return 1.0 }\n}\n";
    let source = format!("{larger}var big = Larger(new Circle(), new Circle())\n");
    assert_eq!(script_codes(&source), OK);
    assert_eq!(
        type_of(&source, "Larger(new Circle(), new Circle())"),
        "Circle"
    );
    assert_eq!(
        script_codes(&format!("{larger}var big = Larger(\"a\", \"b\")\n")),
        ["E0034"]
    );
}

#[test]
fn a_generic_interface_is_implemented_with_its_argument() {
    let source = "interface IComparable<T> {\n  function CompareTo(other: T) Int\n}\nfunction Max<T>(a: T, b: T) T where T : IComparable<T> {\n  if a.CompareTo(b) >= 0 { return a }\n  return b\n}\nclass Version : IComparable<Version> {\n  major: Int\n  public new(major: Int) { this.major = major }\n  public function CompareTo(other: Version) Int { return major - other.major }\n}\nclass Plain {\n  public new() { }\n}\nclass SortedList<T> where T : IComparable<T> {\n  public new() { }\n}\n";
    assert_eq!(script_codes(&format!("{source}var v: Version = Max(new Version(2), new Version(3))\nvar s = new SortedList<Version>()\n")), OK);
    assert_eq!(
        script_codes(&format!("{source}var p = Max(new Plain(), new Plain())\n")),
        ["E0034"]
    );
    assert_eq!(
        script_codes(&format!("{source}var s = new SortedList<Plain>()\n")),
        ["E0034"]
    );
}

#[test]
fn a_generic_function_is_no_value_without_a_call() {
    assert_eq!(
        script_codes("function Id<T>(x: T) T { return x }\nvar f = Id\n"),
        ["E0046"]
    );
    assert_eq!(
        script_codes("function Inc(x: Int) Int { return x + 1 }\nvar f: (Int) => Int = Inc\n"),
        OK
    );
}

#[test]
fn a_list_of_exactly_the_params_type_is_passed_as_it_is() {
    let sum = "function Sum(params xs: List<Int>) Int { return 0 }\n";
    assert_eq!(
        script_codes(&format!(
            "{sum}var a = Sum(1, 2)\nvar all = [1, 2]\nvar b = Sum(all)\nvar c = Sum([])\n"
        )),
        Vec::<&str>::new()
    );
    assert_eq!(
        script_codes(&format!("{sum}var b = Sum([1.5])\n")),
        ["E0032"]
    );
    // A List<Int> is not a List<Object>: it is one argument, an Object.
    let source = "var xs = [1, 2]\nvar text = String.Format(\"\\{0}\", xs)\nvar objects: List<Object> = [1, \"a\"]\nvar t = String.Format(\"\\{0} \\{1}\", objects)\n";
    assert_eq!(script_codes(source), Vec::<&str>::new());
}

#[test]
fn a_function_that_returns_nothing_fits_a_callback_with_a_free_result() {
    let run = "function Run<U>(f: () => U) { f() }\n";
    assert_eq!(
        script_codes(&format!("{run}Run(() => {{ Console.WriteLine(\"x\") }})\n")),
        OK
    );
    // A callback that gives a value still tells `U`; a call with no
    // callback at all still cannot infer it.
    assert_eq!(script_codes(&format!("{run}Run(() => 1)\n")), OK);
    assert_eq!(script_codes("function Make<U>() { }\nMake()\n"), ["E0046"]);
}

#[test]
fn a_function_that_returns_nothing_answers_only_its_own_result_type() {
    let two = "function Run<T, U>(f: () => U) { f() }\n";
    assert_eq!(
        script_codes(&format!("{two}Run(() => {{ Console.WriteLine(\"x\") }})\n")),
        ["E0046"]
    );
}
