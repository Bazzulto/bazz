//! Tests for the walk: scopes, names declared twice in one scope, hidden
//! variables (W0005), `_`, and the side tables it fills in.

use crate::symbols::SymbolKind;
use crate::tests::{declared_on, rendered, resolved, run, script_codes};

const OK: [&str; 0] = [];

#[test]
fn a_variable_is_visible_from_its_declaration_to_the_end_of_its_block() {
    assert_eq!(
        script_codes(
            "var a = 1\nif true {\n  var b = a\n  Console.WriteLine(b)\n}\nConsole.WriteLine(b)\n"
        ),
        ["E0010"]
    );
    assert_eq!(
        script_codes("for i in 0..3 { Console.WriteLine(i) }\nConsole.WriteLine(i)\n"),
        ["E0010"]
    );
    assert_eq!(
        script_codes("var xs = [1]\nfor i, x in xs { Console.WriteLine(\"{i} {x}\") }\n"),
        OK
    );
}

#[test]
fn a_name_declared_twice_in_one_scope_is_e0018() {
    assert_eq!(
        script_codes("function F() {\n  var a = 1\n  var a = 2\n}\n"),
        ["E0018"]
    );
    // Parameters and the body share a scope, as loop variables and the
    // loop body do.
    assert_eq!(
        script_codes("function F(a: Int) {\n  var a = 2\n}\n"),
        ["E0018"]
    );
    assert_eq!(script_codes("function F(a: Int, a: Int) { }\n"), ["E0018"]);
    assert_eq!(script_codes("for i in 0..3 {\n  var i = 1\n}\n"), ["E0018"]);
    assert_eq!(
        script_codes("var f = (a: Int) => {\n  var a = 1\n  return a\n}\n"),
        ["E0018"]
    );
    assert_eq!(
        script_codes("var p = new { name = \"a\", name = \"b\" }\n"),
        ["E0018"]
    );
}

#[test]
fn a_variable_that_hides_an_outer_one_is_w0005() {
    assert_eq!(
        rendered(&[(
            "main.bazz",
            "var total = 0\nif true {\n  var total = 1\n}\n"
        )]),
        "\
warning[W0005]: `total` hides the variable declared on line 1
 --> main.bazz:3:7
  |
3 |   var total = 1
  |       ^^^^^ this is a new `total`
  |
  = help: give it its own name, such as `innerTotal`, or assign the outer one: `total = 1`
"
    );
    // A function's parameter or local hides a script variable it can see.
    assert_eq!(
        script_codes("var count = 0\nfunction F(count: Int) { }\n"),
        ["W0005"]
    );
    assert_eq!(
        script_codes("function F() {\n  var count = 1\n}\nvar count = 0\n"),
        ["W0005"]
    );
    // A lambda parameter hides a variable around the lambda.
    assert_eq!(
        script_codes("var n = 1\nvar f = (n: Int) => n * 2\n"),
        ["W0005"]
    );
}

#[test]
fn a_parameter_with_the_name_of_a_field_is_fine() {
    let source = "class Box {\n  label: String\n  new(label: String) { this.label = label }\n}\n";
    assert_eq!(script_codes(source), OK);
    let result = run(&[("main.bazz", source)]);
    assert!(matches!(
        resolved(&result, 0, "label", 3).unwrap().kind,
        SymbolKind::Parameter
    ));
}

#[test]
fn underscore_declares_nothing_and_is_never_looked_up() {
    assert_eq!(
        script_codes("var _, b = (1, 2)\n_ = b\nvar _, c = (3, 4)\n"),
        OK
    );
    assert_eq!(script_codes("Console.WriteLine(_)\n"), ["E0010"]);
}

#[test]
fn a_function_sees_every_script_variable_and_the_script_sees_them_in_order() {
    let source = "class File {\n  function Find() Int { return disk }\n}\nvar disk = 1\n";
    let result = run(&[("main.bazz", source)]);
    let disk = resolved(&result, 0, "disk", 0).unwrap();
    assert_eq!(declared_on(&result, disk), ("main.bazz".into(), 4));
    // A library file has no script variables to see.
    let library = [
        (
            "Lib/Lib.bazz",
            "namespace Lib\n\nfunction F() Int { return disk }\n",
        ),
        ("main.bazz", "var disk = 1\n"),
    ];
    assert_eq!(crate::tests::codes(&library), ["E0010"]);
}

#[test]
fn members_after_a_value_are_left_for_phase_c() {
    // `c.Anything` is not looked up by phase B: only the type of `c` can
    // say. Phase C then finds no such member on an Int (E0010), no `this`
    // outside a class (E0048), and no `y` on an Int (E0010).
    let result = run(&[(
        "main.bazz",
        "var c = 1\nConsole.WriteLine(\"{c.Anything.Else()} {this.x} {F().y}\")\nfunction F() Int { return 1 }\n",
    )]);
    assert!(resolved(&result, 0, "Anything", 0).is_none());
    assert_eq!(
        script_codes(
            "var c = 1\nConsole.WriteLine(\"{c.Anything.Else()} {this.x} {F().y}\")\nfunction F() Int { return 1 }\n"
        ),
        ["E0010", "E0048", "E0010"]
    );
}

#[test]
fn declarations_and_uses_land_in_the_side_table() {
    let result = run(&[("main.bazz", "var count = 1\nConsole.WriteLine(count + 1)\n")]);
    let declared = resolved(&result, 0, "count", 0).unwrap();
    let used = resolved(&result, 0, "count", 1).unwrap();
    assert_eq!(declared.site, used.site);
    assert!(matches!(
        resolved(&result, 0, "Console", 0).unwrap().kind,
        SymbolKind::BuiltinType
    ));
}
