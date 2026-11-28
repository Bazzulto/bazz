//! Tests for statements, and for what can be assigned (E0052).

use super::*;

// ----- Statements -----

#[test]
fn var_in_its_three_forms() {
    assert_eq!(tree("var year = 2026"), "(var year 2026)");
    assert_eq!(tree("var count: Int"), "(var count:Int)");
    assert_eq!(tree("var ratio: Float = 1"), "(var ratio:Float 1)");
    // No type and no value is E0011, a checker error: it parses.
    assert_eq!(tree("var mystery"), "(var mystery)");
}

#[test]
fn var_takes_a_result_apart() {
    assert_eq!(
        tree("var q, err = Divide(10, 2)"),
        "(var (q err) (call Divide 10 2))"
    );
    assert_eq!(tree("var _, wrapped = r"), "(var (_ wrapped) r)");
}

#[test]
fn a_const_in_any_block_with_or_without_a_type() {
    assert_eq!(
        tree("function F() {\n  if ok {\n    const LIMIT: Int = 3\n    const NAME = \"x\"\n  }\n}"),
        "(function F () (block (if ok (block (const LIMIT:Int 3) (const NAME (string \"x\"))))))"
    );
}

#[test]
fn const_statement() {
    assert_eq!(tree("const MAX = 3"), "(const MAX 3)");
    assert_eq!(
        tree("public const PI = 3.14159"),
        "(const public PI 3.14159)"
    );
}

#[test]
fn assignments() {
    assert_eq!(
        tree("total = 0\ntotal += p\ntotal -= 1\ntotal *= 2\ntotal /= 3\n_ = Divide(5, 0)\nthis.x = x"),
        "(= total 0)\n(+= total p)\n(-= total 1)\n(*= total 2)\n(/= total 3)\n(= _ (call Divide 5 0))\n(= (. this x) x)"
    );
}

#[test]
fn if_else_if_else() {
    assert_eq!(
        tree("if p > 5 {\n  break\n} else if p == 5 {\n  Console.WriteLine(\"five\")\n} else {\n  total += p\n}"),
        "(if (> p 5) (block (break)) (if (== p 5) (block (call (. Console WriteLine) (string \"five\"))) (block (+= total p))))"
    );
}

#[test]
fn else_on_its_own_line() {
    assert_eq!(
        tree("if ok {\n  a()\n}\nelse {\n  b()\n}"),
        "(if ok (block (call a)) (block (call b)))"
    );
}

#[test]
fn loops() {
    assert_eq!(
        tree("while i < 10 { i += 1 }"),
        "(while (< i 10) (block (+= i 1)))"
    );
    assert_eq!(
        tree("for p in primes { Console.WriteLine(p) }"),
        "(for p primes (block (call (. Console WriteLine) p)))"
    );
    assert_eq!(
        tree("for i in 0..3 { continue }"),
        "(for i (.. 0 3) (block (continue)))"
    );
}

#[test]
fn return_with_none_one_or_several_values() {
    assert_eq!(
        tree("function F() {\n  return\n}"),
        "(function F () (block (return)))"
    );
    assert_eq!(
        tree("function F() Int { return 1 }"),
        "(function F () Int (block (return 1)))"
    );
    assert_eq!(
        tree("function F() (Int, Error) { return 0, Error(\"x\") }"),
        "(function F () (Int, Error) (block (return 0 (call Error (string \"x\")))))"
    );
}

#[test]
fn for_with_the_index_and_the_element() {
    assert_eq!(
        tree("for i, name in names { Console.WriteLine(i, name) }"),
        "(for (i name) names (block (call (. Console WriteLine) i name)))"
    );
    // Whether a range has positions is the checker's question: it parses.
    assert_eq!(
        tree("for i, x in 0..10 { }"),
        "(for (i x) (.. 0 10) (block))"
    );
    assert_eq!(
        message("for i, in xs { }"),
        "expected a loop variable for the element, found `in`"
    );
}

#[test]
fn stray_semicolons_are_ignored() {
    assert_eq!(
        tree(";;\nvar a = 1;;\n;\nfunction F() { ; return; ; }\nclass C { ; x: Int; ; }\ninterface I { ; }"),
        "(var a 1)\n(function F () (block (return)))\n(class C (field x:Int))\n(interface I)"
    );
}

#[test]
fn defer_a_call() {
    assert_eq!(
        tree("defer source.Close()"),
        "(defer (call (. source Close)))"
    );
}

#[test]
fn a_block_statement() {
    assert_eq!(tree("{\n  var x = 1\n}"), "(block (var x 1))");
}

#[test]
fn two_statements_on_one_line() {
    assert_eq!(tree("var a = 1; var b = 2"), "(var a 1)\n(var b 2)");
}

#[test]
fn imports_in_every_form() {
    assert_eq!(
        tree(
            "import Bazzulto.Shapes\n\
             import Bazzulto.Geometry as Geo\n\
             import Bazzulto.Geometry.{PI, Square}\n\
             import Bazzulto.Net.Stream as NetStream"
        ),
        "(import Bazzulto.Shapes)\n\
         (import Bazzulto.Geometry as Geo)\n\
         (import Bazzulto.Geometry {PI Square})\n\
         (import Bazzulto.Net.Stream as NetStream)"
    );
}

#[test]
fn an_import_inside_a_block() {
    assert_eq!(
        tree("function Backup(path: String) String {\n  import Bazzulto.Files\n  return Open(path).Read()\n}"),
        "(function Backup (path:String) String (block (import Bazzulto.Files) (return (call (. (call Open path) Read)))))"
    );
}

#[test]
fn a_chain_continues_across_lines() {
    assert_eq!(
        tree("var loud = words\n  .Filter(w => w.Length > 4)\n  .Map(w => w.Upper())\n  .Join(\", \")"),
        "(var loud (call (. (call (. (call (. words Filter) (lambda (w) (> (. w Length) 4))) Map) (lambda (w) (call (. w Upper)))) Join) (string \", \")))"
    );
    assert_eq!(
        tree("var ok = width > 10\n  && height > 10"),
        "(var ok (&& (> width 10) (> height 10)))"
    );
    assert_eq!(
        tree("Console.WriteLine(first,\n      second)"),
        "(call (. Console WriteLine) first second)"
    );
}

// ----- What can be assigned (E0052) -----

#[test]
fn only_variables_fields_and_list_elements_can_be_assigned() {
    assert_eq!(
        rendered("F() = 1"),
        "\
error[E0052]: `F()` cannot be assigned to
 --> main.bazz:1:1
  |
1 | F() = 1
  | ^^^ this is on the left of `=`
  |
  = help: assign to a variable, a field, a list element or `_`, such as `total = 0` or `xs[i] = 0`
"
    );
    for source in ["a + b = c", "(a) += 1", "1 = x", "F()[0].Name() = 2"] {
        assert_eq!(codes(source), vec!["E0052"], "{source}");
    }
}

#[test]
fn a_trailing_comma_after_return_or_var_is_an_error() {
    for source in [
        "function F() (Int, Int) {\n  return 1, 2,\n}",
        "var a, b, = Pair()",
    ] {
        assert_eq!(codes(source), vec!["E0050"], "{source}");
    }
}

#[test]
fn a_string_is_read_by_index_like_a_list() {
    assert_eq!(tree("var first = name[0]"), "(var first (index name 0))");
}

#[test]
fn a_list_element_can_be_assigned() {
    assert_eq!(tree("xs[i] = v"), "(= (index xs i) v)");
    assert_eq!(tree("xs[i] += v"), "(+= (index xs i) v)");
    assert_eq!(
        tree("grid[row][col] *= 2"),
        "(*= (index (index grid row) col) 2)"
    );
    assert_eq!(tree("this.items[0] = x"), "(= (index (. this items) 0) x)");
}
