//! Local inference: `var`, constants, lists and lambdas take their types
//! from their values, or from where they go (spec chapter 3).

use super::type_of;
use crate::tests::{codes, rendered, script_codes};

const OK: [&str; 0] = [];

#[test]
fn a_variable_takes_the_type_of_its_value() {
    let source = "var name = \"Bazzulto\"\nvar pi = 3.14\nvar primes = [2, 3]\nvar pair = (name, 1)\nConsole.WriteLine(\"{name} {pi} {primes} {pair}\")\n";
    assert_eq!(type_of(source, "\"Bazzulto\""), "String");
    assert_eq!(type_of(source, "[2, 3]"), "List<Int>");
    assert_eq!(type_of(source, "(name, 1)"), "(String, Int)");
    assert_eq!(type_of(source, "3.14"), "Float");
}

#[test]
fn every_expression_gets_a_type_in_the_side_table() {
    let source = "var xs = [1, 2]\nvar n = xs.Map(x => x * 2.5).Sum()\n";
    assert_eq!(type_of(source, "x * 2.5"), "Float");
    assert_eq!(type_of(source, "xs.Map(x => x * 2.5)"), "List<Float>");
    assert_eq!(type_of(source, "x => x * 2.5"), "(Int) => Float");
    assert_eq!(type_of(source, "xs.Map(x => x * 2.5).Sum()"), "Float");
}

#[test]
fn var_with_neither_a_type_nor_a_value_is_e0011() {
    assert_eq!(
        rendered(&[("main.bazz", "var mystery\n")]),
        "\
error[E0011]: `var mystery` has neither a type nor a value
 --> main.bazz:1:5
  |
1 | var mystery
  |     ^^^^^^^ Bazz cannot tell what type this is
  |
  = help: write `var mystery: Int` or `var mystery = ...`
"
    );
}

#[test]
fn a_written_type_takes_a_value_that_fits() {
    assert_eq!(
        script_codes("var f: Float = 3\nvar shapes: List<Int> = []\n"),
        OK
    );
    assert_eq!(script_codes("var s: String = 3\n"), ["E0043"]);
    assert_eq!(
        script_codes("var ratio = 2.5\nvar n: Int = ratio\n"),
        ["E0032"]
    );
    assert_eq!(script_codes("var m: Int = 2.5.ToInt()\n"), OK);
}

#[test]
fn nothing_to_infer_from_is_e0046() {
    assert_eq!(script_codes("var xs = []\n"), ["E0046"]);
    assert_eq!(script_codes("var nick = null\n"), ["E0046"]);
    assert_eq!(script_codes("var double = x => x * 2\n"), ["E0046"]);
    assert_eq!(script_codes("var double = (x: Int) => x * 2\n"), OK);
}

#[test]
fn a_list_takes_the_type_of_its_first_element_or_the_expected_one() {
    assert_eq!(script_codes("var xs = [1, \"a\"]\n"), ["E0043"]);
    assert_eq!(script_codes("var xs: List<Float> = [1, 2.5]\n"), OK);
    assert_eq!(script_codes("var xs: List<String?> = [\"a\", null]\n"), OK);
    assert_eq!(
        script_codes("var xs: List<String> = [\"a\", null]\n"),
        ["E0030"]
    );
}

#[test]
fn lambda_parameters_come_from_the_expected_function_type() {
    let source = "function Twice(f: (Int) => Int, x: Int) Int {\n  return f(f(x))\n}\nConsole.WriteLine(Twice(x => x + 10, 1))\n";
    assert_eq!(script_codes(source), OK);
    assert_eq!(type_of(source, "x => x + 10"), "(Int) => Int");
    assert_eq!(
        script_codes("var f: (Int) => Int = (a, b) => a\n"),
        ["E0044"]
    );
    assert_eq!(
        script_codes("var g = (x: Int) String => x * 2\n"),
        ["E0043"]
    );
}

#[test]
fn a_block_lambda_infers_its_result_from_its_first_return() {
    let source = "function MakeCounter() () => Int {\n  var n = 0\n  return () => {\n    n += 1\n    return n\n  }\n}\nvar next = MakeCounter()\nvar k: Int = next()\n";
    assert_eq!(script_codes(source), OK);
}

#[test]
fn constants_are_known_at_compile_time_e0033() {
    assert_eq!(
        script_codes("const KB = 1024\nconst MAX_SIZE = 64 * KB\nconst RATIO: Float = 1\nconst GREETING = \"hello\" + \"!\"\n"),
        OK
    );
    assert_eq!(
        script_codes("const START = (try Int.Parse(\"1\")).OrElse(0)\n"),
        ["E0033"]
    );
    assert_eq!(script_codes("var n = 1\nconst TWICE = n * 2\n"), ["E0033"]);
    // In a namespace, a constant may use one declared later, but not
    // itself.
    let later = [(
        "Lib.bazz",
        "namespace Lib\n\nconst A = B + 1\nconst B = 2\n",
    )];
    assert_eq!(codes(&later), OK);
    let cycle = [("Lib.bazz", "namespace Lib\n\nconst A = B\nconst B = A\n")];
    assert_eq!(codes(&cycle), ["E0033"]);
    assert_eq!(script_codes("const MAX = 3\nMAX = 4\n"), ["E0049"]);
}

#[test]
fn ints_and_floats_together_make_floats() {
    assert_eq!(type_of("var xs = [1, 2.5]\n", "[1, 2.5]"), "List<Float>");
    assert_eq!(type_of("var xs = [2.5, 1]\n", "[2.5, 1]"), "List<Float>");
    assert_eq!(script_codes("var xs = [1, \"a\"]\n"), ["E0043"]);
}
