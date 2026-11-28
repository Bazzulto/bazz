//! Sized numbers: literals that take a sized type (E0063), arithmetic
//! between equal types (E0045), and the conversions (spec chapter 3).

use super::type_of;
use crate::tests::{rendered, script_codes};

const OK: [&str; 0] = [];

#[test]
fn every_sized_type_has_a_name_and_the_everyday_ones_have_two() {
    let source = "var a: Byte = 1\nvar b: UInt8 = a\nvar c: Int64 = 1\nvar d: Int = c\nvar e: Float64 = 1.5\nvar f: Float = e\nvar g: Int8 = -128\nvar h: Int16 = 1\nvar i: Int32 = 1\nvar j: UInt16 = 1\nvar k: UInt32 = 1\nvar l: UInt64 = 9223372036854775807\nvar m: Float32 = 1.5\nvar n = (b)\n";
    assert_eq!(script_codes(source), OK);
    assert_eq!(type_of(source, "(b)"), "Byte");
}

#[test]
fn a_literal_takes_the_sized_type_it_fits_e0063() {
    assert_eq!(
        script_codes("var b: Byte = 255\nvar s: Int8 = -1\nvar f: Float32 = 3\n"),
        OK
    );
    assert_eq!(script_codes("var b: Byte = 256\n"), ["E0063"]);
    assert_eq!(script_codes("var b: Byte = -1\n"), ["E0063"]);
    assert_eq!(
        script_codes("var f: Float32 = 999999999999999999999999999999999999999999.0\n"),
        ["E0063"]
    );
    // E0032 is about Int itself; another integer type gets the general E0043.
    assert_eq!(script_codes("var i: Int32 = 1.5\n"), ["E0043"]);
    assert_eq!(
        rendered(&[("main.bazz", "var level: Int8 = 200\n")]),
        "\
error[E0063]: `200` does not fit in an Int8
 --> main.bazz:1:19
  |
1 | var level: Int8 = 200
  |                   ^^^ an Int8 holds -128 to 127
  |
  = help: use a value in that range, or a wider type such as `Int`
"
    );
}

#[test]
fn an_integer_literal_on_its_own_is_an_int_and_a_float_literal_a_float() {
    assert_eq!(type_of("var n = 7\n", "7"), "Int");
    assert_eq!(type_of("var x = 7.5\n", "7.5"), "Float");
}

#[test]
fn arithmetic_is_between_equal_types_e0045() {
    let declarations = "var a: Int32 = 1\nvar b: Int32 = 2\nvar w: Int = 3\n";
    let check = |line: &str| script_codes(&format!("{declarations}{line}\n"));
    assert_eq!(check("var c: Int32 = a + b * 2"), OK);
    assert_eq!(check("var c = 1 + a"), OK);
    assert_eq!(
        type_of(&format!("{declarations}var c = 1 + a\n"), "1 + a"),
        "Int32"
    );
    assert_eq!(check("var ok = a < 10 && a == 1"), OK);
    assert_eq!(check("var c = a + w"), ["E0045"]);
    assert_eq!(check("var c = a.ToInt64() + w"), OK);
    assert_eq!(check("a += 1"), OK);
    assert_eq!(check("a += w"), ["E0045"]);
    assert_eq!(
        rendered(&[("main.bazz", &format!("{declarations}var c = a + w\n"))]),
        "\
error[E0045]: `+` does not apply to an Int32 and an Int
 --> main.bazz:4:9
  |
4 | var c = a + w
  |         ^^^^^ an Int32 + an Int
  |
  = help: both sides need the same type: convert one, such as `a.ToInt64()`
"
    );
}

#[test]
fn the_int_to_float_rule_still_holds_only_for_int_and_float() {
    assert_eq!(
        script_codes("var x: Float = 1 + 2.5\nvar y: Float = 3\n"),
        OK
    );
    assert_eq!(
        script_codes("var a: Int32 = 1\nvar y: Float = a\n"),
        ["E0043"]
    );
    assert_eq!(script_codes("var a: Float32 = 1.5\nvar y = a + 2.5\n"), OK);
}

#[test]
fn conversions_are_named_after_the_type_they_give() {
    let source = "var a: Int32 = 1\nvar b = a.ToByte()\nvar c = a.ToFloat32()\nvar d = 2.5.ToInt32()\nvar e = a.ToUInt64()\n";
    assert_eq!(script_codes(source), OK);
    assert_eq!(type_of(source, "a.ToByte()"), "Byte");
    assert_eq!(type_of(source, "2.5.ToInt32()"), "Int32");
    // `ToInt` and `Round` belong to Float only.
    assert_eq!(
        script_codes("var a: Int32 = 1\nvar n = a.ToInt()\n"),
        ["E0010"]
    );
    assert_eq!(script_codes("var n = 5.ToInt()\n"), ["E0010"]);
    assert_eq!(script_codes("var n = 5.Round(2)\n"), ["E0010"]);
}

#[test]
fn an_unsigned_number_has_no_minus() {
    assert_eq!(script_codes("var a: Int16 = 1\nvar b = -a\n"), OK);
    assert_eq!(script_codes("var a: UInt16 = 1\nvar b = -a\n"), ["E0045"]);
}

#[test]
fn an_integer_above_the_largest_int_fits_only_a_uint64_e0008() {
    assert_eq!(script_codes("var n: UInt64 = 18446744073709551615\n"), OK);
    assert_eq!(script_codes("var n: UInt64 = 0x8000_0000_0000_0000\n"), OK);
    for source in [
        "var n = 9223372036854775808\n",
        "var n = 0x8000_0000_0000_0000\n",
        "var n = 0b1000000000000000000000000000000000000000000000000000000000000000\n",
        "var n = -9223372036854775809\n",
        // Only the decimal digits of 2^63 right after a minus are the smallest Int.
        "var n = -0x8000_0000_0000_0000\n",
        // Postfix binds tighter than `-`, so the literal stands alone here.
        "var n = -9223372036854775808.ToInt64()\n",
        "var n: UInt64 = -9223372036854775809\n",
    ] {
        assert_eq!(script_codes(source), ["E0008"], "{source}");
    }
    assert_eq!(script_codes("var n = -9223372036854775808\n"), OK);
    assert_eq!(
        rendered(&[("main.bazz", "var big = 9223372036854775808\n")]),
        "\
error[E0008]: `9223372036854775808` is too large for an Int
 --> main.bazz:1:11
  |
1 | var big = 9223372036854775808
  |           ^^^^^^^^^^^^^^^^^^^ the largest Int is 9223372036854775807
  |
  = help: use a smaller number, or declare a UInt64 for a larger one: `var n: UInt64 = ...`
"
    );
}

#[test]
fn a_constant_expression_adapts_like_a_literal() {
    let source = "const MAX = 200\nvar b: Byte = MAX\nvar c: Byte = 5 + 3\nvar d: Int16 = MAX * 2\nvar e: Byte = (MAX)\n";
    assert_eq!(script_codes(source), OK);
    assert_eq!(
        script_codes("const MAX = 200\nvar b: Int8 = MAX\n"),
        ["E0063"]
    );
    assert_eq!(script_codes("var b: Byte = 255 + 1\n"), ["E0063"]);
    assert_eq!(
        script_codes("const MAX = 200\nvar b: Byte = 1\nvar c = b + MAX\nvar d: Byte = MAX + b\n"),
        OK
    );
    // A variable is not a constant: its value is not known.
    assert_eq!(script_codes("var n = 5\nvar b: Byte = n\n"), ["E0043"]);
}
