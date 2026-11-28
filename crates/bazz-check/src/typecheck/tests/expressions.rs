//! Operators, indexing, conditions, `typeof` and anonymous objects (spec
//! chapters 3, 5 and 8).

use super::type_of;
use crate::tests::{rendered, script_codes};

const OK: [&str; 0] = [];

#[test]
fn arithmetic_on_ints_stays_int_and_a_float_makes_it_float() {
    let source =
        "var a = 7 / 2\nvar b = 7.0 / 2\nvar c = 1 < 2.5\nvar d = -3\nvar e = \"a\" + \"b\"\n";
    assert_eq!(type_of(source, "7 / 2"), "Int");
    assert_eq!(type_of(source, "7.0 / 2"), "Float");
    assert_eq!(type_of(source, "1 < 2.5"), "Bool");
    assert_eq!(type_of(source, "\"a\" + \"b\""), "String");
}

#[test]
fn an_operator_on_the_wrong_types_is_e0045() {
    assert_eq!(
        rendered(&[("main.bazz", "var s = \"a\" + 1\n")]),
        "\
error[E0045]: `+` does not apply to a String and an Int
 --> main.bazz:1:9
  |
1 | var s = \"a\" + 1
  |         ^^^^^^^ a String + an Int
  |
  = help: `+` adds two numbers or joins two Strings; to put a value in a String, write `\"{x}\"`
"
    );
    assert_eq!(script_codes("var b = !1\n"), ["E0045"]);
    assert_eq!(script_codes("var b = \"a\" < \"b\"\n"), ["E0045"]);
    assert_eq!(script_codes("var b = 1 == \"a\"\n"), ["E0045"]);
    assert_eq!(script_codes("var r = 0..3\n"), ["E0045"]);
    assert_eq!(script_codes("var ok = 1 == 1.0 && true || false\n"), OK);
}

#[test]
fn a_condition_must_be_a_bool() {
    assert_eq!(script_codes("var count = 1\nif count { }\n"), ["E0043"]);
    assert_eq!(script_codes("while 1 { }\n"), ["E0043"]);
    assert_eq!(script_codes("var count = 1\nif count > 0 { }\n"), OK);
}

#[test]
fn compound_assignment_follows_the_operator() {
    assert_eq!(
        script_codes("var i = 1\ni += 2\nvar s = \"a\"\ns += \"b\"\nvar f = 1.0\nf *= 2\n"),
        OK
    );
    assert_eq!(script_codes("var i = 1\ni += 1.5\n"), ["E0032"]);
    assert_eq!(script_codes("var s = \"a\"\ns -= \"b\"\n"), ["E0045"]);
}

#[test]
fn indexing_reads_lists_and_strings_but_changes_only_lists() {
    let source = "var xs = [1]\nvar n = xs[0]\nvar c = \"Bazz\"[1]\n";
    assert_eq!(type_of(source, "xs[0]"), "Int");
    assert_eq!(type_of(source, "\"Bazz\"[1]"), "String");
    assert_eq!(script_codes("var xs = [1]\nxs[0] = 2\nxs[0] += 1\n"), OK);
    assert_eq!(
        script_codes("var name = \"abc\"\nname[0] = \"b\"\n"),
        ["E0049"]
    );
    assert_eq!(script_codes("var xs = [1]\nvar n = xs[1.5]\n"), ["E0032"]);
    assert_eq!(script_codes("var n = 5[0]\n"), ["E0045"]);
}

#[test]
fn typeof_gives_a_type_with_its_members() {
    let source = "var p = (1, 2)\nvar n = typeof(p).Name\nvar f = typeof(p).Fields\nvar b = typeof(p).Base\n";
    assert_eq!(type_of(source, "typeof(p).Name"), "String");
    assert_eq!(type_of(source, "typeof(p).Fields"), "List<String>");
    assert_eq!(type_of(source, "typeof(p).Base"), "Type?");
}

#[test]
fn anonymous_objects_have_a_fixed_shape_e0016_and_dynamic_is_e0017() {
    let source = "var ana = new { name = \"Ana\", age = 30 }\nana.age = ana.age + 1\n";
    assert_eq!(script_codes(source), OK);
    assert_eq!(
        type_of(source, "new { name = \"Ana\", age = 30 }"),
        "{ name: String, age: Int }"
    );
    assert_eq!(
        script_codes("var ana = new { age = 30 }\nana.age = \"x\"\n"),
        ["E0043"]
    );
    assert_eq!(
        script_codes("var ana = new { age = 30 }\nana.email = \"x\"\n"),
        ["E0016"]
    );
    assert_eq!(
        script_codes("var ana = new { age = 30 }\nConsole.WriteLine(ana.email)\n"),
        ["E0010"]
    );
    assert_eq!(script_codes("var bag = new dynamic {}\n"), ["E0017"]);
}

#[test]
fn a_call_that_returns_nothing_has_no_value() {
    assert_eq!(script_codes("var x = Console.WriteLine(1)\n"), ["E0043"]);
    assert_eq!(
        script_codes("function Log() { }\nConsole.WriteLine(Log())\n"),
        ["E0043"]
    );
}
