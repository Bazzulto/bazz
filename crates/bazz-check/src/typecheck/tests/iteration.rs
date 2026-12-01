//! Chars, ranges and iteration: `s[i]` is a Char, `a..b` is a Range,
//! and `for` goes over any `IEnumerable<T>` (spec chapters 3 and 5).

use super::type_of;
use crate::tests::script_codes;

const OK: [&str; 0] = [];

#[test]
fn a_char_is_a_type_of_its_own() {
    let source = "var c = 'a'\nvar s = \"hey\"[1]\nvar n: Int = c.Code\nvar up = c.ToUpper()\nvar d = c.IsDigit()\nvar text = c.ToString()\n";
    assert_eq!(script_codes(source), OK);
    assert_eq!(type_of(source, "'a'"), "Char");
    assert_eq!(type_of(source, "\"hey\"[1]"), "Char");
    assert_eq!(type_of(source, "c.ToUpper()"), "Char");
    assert_eq!(script_codes("var c: Char = \"a\"\n"), ["E0043"]);
}

#[test]
fn char_from_code_throws() {
    let source = "var c = Char.FromCode(955)\nvar d, err = try Char.FromCode(-1)\n";
    assert_eq!(script_codes(source), OK);
    assert_eq!(type_of(source, "Char.FromCode(955)"), "Char");
    assert_eq!(
        script_codes("function Lambda() Char {\n  return Char.FromCode(955)\n}\n"),
        ["E0071"]
    );
}

#[test]
fn a_range_is_a_value_with_members() {
    let source = "var r = 0..10\nvar n: Int = r.Count + r.Start + r.End\nvar has = r.Contains(3)\n";
    assert_eq!(script_codes(source), OK);
    assert_eq!(type_of(source, "0..10"), "Range");
    assert_eq!(script_codes("var xs: List<Int> = 0..3\n"), ["E0043"]);
    assert_eq!(script_codes("var r = 0..2.5\n"), ["E0032"]);
}

#[test]
fn for_goes_over_strings_ranges_and_lists() {
    assert_eq!(
        script_codes("for c in \"abc\" {\n  var x: Char = c\n}\nfor i in 0..3 {\n  var k: Int = i\n}\nvar r = 0..3\nfor i in r { }\n"),
        OK
    );
}

#[test]
fn for_goes_over_any_ienumerable() {
    let classes = "class Numbers : IEnumerable<Int> {\n  public function GetEnumerator() IEnumerator<Int> { return new Counter() }\n}\nclass Counter : IEnumerator<Int> {\n  n: Int = 0\n  public function MoveNext() Bool {\n    n += 1\n    return n < 3\n  }\n  public Current: Int => n\n}\n";
    assert_eq!(
        script_codes(&format!("{classes}for n in new Numbers() {{\n  var k: Int = n\n}}\nvar all: IEnumerable<Int> = [1, 2]\nfor n in all {{ }}\n")),
        OK
    );
    assert_eq!(
        script_codes("class Empty : IEnumerable<Int> { }\n"),
        ["E0057"]
    );
    assert_eq!(
        script_codes("class Half : IEnumerator<Int> {\n  public function MoveNext() Bool { return false }\n}\n"),
        ["E0057"]
    );
    assert_eq!(
        script_codes("class Wrong : IEnumerator<Int> {\n  public function MoveNext() Bool { return false }\n  public Current: String => \"\"\n}\n"),
        ["E0057"]
    );
}

#[test]
fn two_names_take_a_position_over_a_list_and_pairs_elsewhere() {
    assert_eq!(
        script_codes("for i, x in [\"a\"] {\n  var n: Int = i\n  var s: String = x\n}\n"),
        OK
    );
    let pairs = "class Pairs : IEnumerable<(String, Int)> {\n  public function GetEnumerator() IEnumerator<(String, Int)> { return new Each() }\n}\nclass Each : IEnumerator<(String, Int)> {\n  public function MoveNext() Bool { return false }\n  public Current: (String, Int) => (\"a\", 1)\n}\n";
    assert_eq!(
        script_codes(&format!("{pairs}for key, value in new Pairs() {{\n  var k: String = key\n  var v: Int = value\n}}\n")),
        OK
    );
    assert_eq!(script_codes("for i, c in \"abc\" { }\n"), ["E0043"]);
}

#[test]
fn chars_compare_by_code_point() {
    assert_eq!(
        script_codes("var c = 'q'\nvar lower = c >= 'a' && c <= 'z'\n"),
        OK
    );
    assert_eq!(script_codes("var c = 'q'\nvar n = c < 5\n"), ["E0045"]);
    assert_eq!(script_codes("var c = 'q'\nvar n = c + 'a'\n"), ["E0045"]);
}
