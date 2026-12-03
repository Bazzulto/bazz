//! `Math` and `Random` run end to end: the numbers of the spec, and the
//! class and message of every mistake in the arguments (spec chapter 15).

use bazz_check::{check, SourceFile, MAIN};

use crate::heap::Heap;
use crate::vm::{run_keeping_heap, Options};

fn run(source: &str) -> String {
    let mut result = check(&[SourceFile {
        path: MAIN.to_string(),
        source: source.to_string(),
    }]);
    assert!(!result.has_errors(), "the program has errors");
    let mut out = Vec::new();
    let (outcome, _) = run_keeping_heap(
        &mut result.program,
        &result.files,
        &mut out,
        Options::default(),
        Heap::new(),
        Vec::new(),
    );
    assert!(outcome.is_ok(), "the program failed");
    String::from_utf8(out).expect("UTF-8 output")
}

/// What the catch of `class` shows for `call`: `Class: message`.
fn thrown(class: &str, call: &str) -> String {
    run(&format!(
        "try {{\n  {call}\n}} catch (e: {class}) {{\n  Console.WriteLine(e.Message)\n}}\n"
    ))
}

#[test]
fn the_seed_42_values_of_the_spec() {
    let out = run("var r = new Random(42)\nConsole.WriteLine(r.Next())\nConsole.WriteLine(r.Next())\nConsole.WriteLine(r.Next())\n");
    assert_eq!(
        out,
        "773499382201279371\n3495475846482271551\n6272293381124279504\n"
    );
    let dice = run("var r = new Random(42)\nvar xs: List<Int> = []\nfor i in 0..10 { xs.Add(r.Next(1, 7)) }\nConsole.WriteLine(xs)\n");
    assert_eq!(dice, "[1, 1, 6, 6, 5, 1, 5, 4, 5, 6]\n");
    let floats = run("var r = new Random(42)\nConsole.WriteLine(r.NextFloat())\nConsole.WriteLine(r.NextFloat())\n");
    assert_eq!(floats, "0.08386297105988216\n0.3789802506626686\n");
}

#[test]
fn every_seed_is_a_seed() {
    // Zero and a negative seed spread over the whole state too.
    let out = run(
        "var a = new Random(0)\nvar b = new Random(-1)\nConsole.WriteLine(a.Next() != b.Next())\n",
    );
    assert_eq!(out, "true\n");
}

#[test]
fn the_bounds_of_next() {
    let out = run("var r = new Random(3)\nConsole.WriteLine(r.Next(0))\nConsole.WriteLine(r.Next(4, 4))\nConsole.WriteLine(r.Next(-9223372036854775807 - 1, 9223372036854775807) != 0)\n");
    assert_eq!(out, "0\n4\ntrue\n");
}

#[test]
fn the_messages_of_random() {
    assert_eq!(
        thrown("ArgumentError", "new Random(1).Next(-5)"),
        "the maximum -5 is negative\n"
    );
    assert_eq!(
        thrown("ArgumentError", "new Random(1).Next(3, 2)"),
        "the minimum 3 is greater than the maximum 2\n"
    );
}

#[test]
fn the_messages_of_math() {
    let min = "-9223372036854775807 - 1";
    assert_eq!(
        thrown("OverflowError", &format!("Math.Abs({min})")),
        "the result does not fit in an Int\n"
    );
    assert_eq!(
        thrown("OverflowError", "Math.Pow(3, 100)"),
        "the result does not fit in an Int\n"
    );
    assert_eq!(
        thrown("ArgumentError", "Math.Pow(3, -2)"),
        "the exponent -2 is negative\n"
    );
    assert_eq!(
        thrown("ArgumentError", "Math.Sign(Math.Sqrt(-1))"),
        "NaN has no sign\n"
    );
    assert_eq!(
        thrown("ArgumentError", "Math.Clamp(1, 9, 8)"),
        "the minimum 9 is greater than the maximum 8\n"
    );
    assert_eq!(
        thrown("ArgumentError", "Math.Clamp(1.5, 2.5, 0.5)"),
        "the minimum 2.5 is greater than the maximum 0.5\n"
    );
}

#[test]
fn ints_and_floats_pick_their_form() {
    let out = run("Console.WriteLine(Math.Abs(-3))\nConsole.WriteLine(Math.Abs(-3.5))\nConsole.WriteLine(Math.Pow(2, 62))\nConsole.WriteLine(Math.Pow(-2, 63))\nConsole.WriteLine(Math.Sqrt(16))\nConsole.WriteLine(Math.Min(0.0, -0.0))\nConsole.WriteLine(Math.Max(Math.Sqrt(-1), 1.0))\nConsole.WriteLine(Math.Clamp(Math.Sqrt(-1), 0.0, 1.0))\n");
    assert_eq!(
        out,
        "3\n3.5\n4611686018427387904\n-9223372036854775808\n4.0\n-0.0\nNaN\nNaN\n"
    );
}

#[test]
fn a_class_of_static_functions_has_no_objects() {
    let result = check(&[SourceFile {
        path: MAIN.to_string(),
        source: "var m = new Math()\n".to_string(),
    }]);
    assert!(result
        .diagnostics
        .iter()
        .any(|found| found.diagnostic.code == "E0047"));
}
