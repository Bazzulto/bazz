//! Tests for the parser: one section per part of the grammar, then the
//! syntax errors and recovery, then the golden programs.
//!
//! Most tests compare the tree as an S-expression (see `ast::dump`), so a
//! test reads like the structure it checks: `a + b * c` is `(+ a (* b c))`.

use super::*;
use crate::ast::dump;

/// The tree of `source` as text. Fails if anything was reported.
fn tree(source: &str) -> String {
    let (file, diagnostics) = parse(source);
    assert!(
        diagnostics.is_empty(),
        "unexpected diagnostics for {source:?}:\n{}",
        rendered(source)
    );
    dump::file(&file, source)
}

/// The tree even when there are diagnostics, to check what recovery kept.
fn tree_anyway(source: &str) -> String {
    dump::file(&parse(source).0, source)
}

fn codes(source: &str) -> Vec<&'static str> {
    parse(source)
        .1
        .iter()
        .map(|diagnostic| diagnostic.code)
        .collect()
}

/// Every diagnostic, rendered as the CLI prints it.
fn rendered(source: &str) -> String {
    parse(source)
        .1
        .iter()
        .map(|diagnostic| diagnostic.render("main.bazz", source))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The first diagnostic's headline, for tests about one message.
fn message(source: &str) -> String {
    parse(source)
        .1
        .first()
        .map(|diagnostic| diagnostic.message.clone())
        .unwrap_or_default()
}

// ----- Operator precedence and associativity -----

#[test]
fn every_level_binds_tighter_than_the_one_before() {
    // From spec chapter 5, loosest first: || && ==/!= comparisons .. +- */%
    assert_eq!(tree("a || b && c"), "(|| a (&& b c))");
    assert_eq!(tree("a && b == c"), "(&& a (== b c))");
    assert_eq!(tree("a != b < c"), "(!= a (< b c))");
    assert_eq!(tree("a < b..c"), "(< a (.. b c))");
    assert_eq!(tree("a..b + c"), "(.. a (+ b c))");
    assert_eq!(tree("a + b * c"), "(+ a (* b c))");
    assert_eq!(tree("a * -b"), "(* a (- b))");
    assert_eq!(tree("-a.b"), "(- (. a b))");
}

#[test]
fn looser_operators_on_the_right_still_group_correctly() {
    assert_eq!(tree("a && b || c"), "(|| (&& a b) c)");
    assert_eq!(tree("a * b + c"), "(+ (* a b) c)");
    assert_eq!(tree("a + b * c - d"), "(- (+ a (* b c)) d)");
    assert_eq!(
        tree("x > 1 && x < 10 || done"),
        "(|| (&& (> x 1) (< x 10)) done)"
    );
}

#[test]
fn arithmetic_and_logic_group_to_the_left() {
    assert_eq!(tree("a - b - c"), "(- (- a b) c)");
    assert_eq!(tree("a / b % c * d"), "(* (% (/ a b) c) d)");
    assert_eq!(tree("a || b || c"), "(|| (|| a b) c)");
    assert_eq!(tree("a && b && c"), "(&& (&& a b) c)");
}

#[test]
fn every_comparison_operator() {
    assert_eq!(tree("a <= b == c >= d"), "(== (<= a b) (>= c d))");
    assert_eq!(tree("a > b != c < d"), "(!= (> a b) (< c d))");
}

#[test]
fn comparisons_equality_and_ranges_do_not_chain() {
    for source in ["a < b < c", "a == b != c", "0..1..2", "a <= b > c"] {
        assert_eq!(codes(source), vec!["E0050"], "{source}");
    }
    assert_eq!(message("a < b < c"), "unexpected `<` after `a < b`");
    // Parentheses say which comes first, so they are fine.
    assert_eq!(tree("(a < b) == c"), "(== (paren (< a b)) c)");
}

#[test]
fn parentheses_override_precedence() {
    assert_eq!(tree("(a + b) * c"), "(* (paren (+ a b)) c)");
}

#[test]
fn prefix_operators_bind_tighter_than_binary_ones() {
    assert_eq!(tree("!a && b"), "(&& (! a) b)");
    assert_eq!(tree("- -x"), "(- (- x))");
    assert_eq!(tree("typeof a == typeof b"), "(== (typeof a) (typeof b))");
}

#[test]
fn postfix_operators_bind_tightest() {
    assert_eq!(tree("-a.b(c)[d]"), "(- (index (call (. a b) c) d))");
    assert_eq!(tree("f(x)(y)"), "(call (call f x) y)");
}

#[test]
fn typeof_with_parentheses_reads_a_member_of_the_type() {
    // Spec chapter 8: "Use the parentheses when you go on to read a member".
    assert_eq!(tree("typeof(p).Name"), "(. (typeof p) Name)");
    assert_eq!(tree("typeof p.Name"), "(typeof (. p Name))");
}

// ----- Literals -----

#[test]
fn literals() {
    assert_eq!(
        tree("Print(42, 0xFF, 0b1010, 1_000, 3.5, true, false, null, this)"),
        "(call Print 42 255 10 1000 3.5 true false null this)"
    );
}

#[test]
fn a_minus_sign_is_an_operator() {
    assert_eq!(tree("-1"), "(- 1)");
    assert_eq!(tree("(-2.9).ToInt()"), "(call (. (paren (- 2.9)) ToInt))");
}

#[test]
fn the_largest_and_smallest_int_are_accepted() {
    assert_eq!(tree("9223372036854775807"), "9223372036854775807");
    assert_eq!(tree("0x7FFF_FFFF_FFFF_FFFF"), "9223372036854775807");
    assert_eq!(tree("-9223372036854775808"), "-9223372036854775808");
    assert_eq!(tree("-9_223_372_036_854_775_808"), "-9223372036854775808");
}

#[test]
fn an_integer_above_the_int_maximum_is_e0008() {
    for source in [
        "9223372036854775808",
        "99999999999999999999999",
        "0x8000_0000_0000_0000",
        "0b1000000000000000000000000000000000000000000000000000000000000000",
        "-9223372036854775809",
        // Only the decimal digits of 2^63 right after a minus are the smallest Int.
        "-0x8000_0000_0000_0000",
        // Postfix binds tighter than `-`, so the literal stands alone here.
        "-9223372036854775808.ToString()",
    ] {
        assert_eq!(codes(source), vec!["E0008"], "{source}");
    }
}

#[test]
fn e0008_for_a_decimal_literal() {
    assert_eq!(
        rendered("var big = 9223372036854775808"),
        "\
error[E0008]: `9223372036854775808` is too large for an Int
 --> main.bazz:1:11
  |
1 | var big = 9223372036854775808
  |           ^^^^^^^^^^^^^^^^^^^ the largest Int is 9223372036854775807
  |
  = help: use a smaller number; an Int is 64-bit and signed
"
    );
}

#[test]
fn a_malformed_number_is_reported_once_by_the_lexer() {
    assert_eq!(codes("var mask = 0x"), vec!["E0007"]);
}

// ----- Strings -----

#[test]
fn a_string_with_interpolations() {
    assert_eq!(
        tree(r#""a {b} c {d + 1}""#),
        r#"(string "a " b " c " (+ d 1))"#
    );
    assert_eq!(tree(r#""""#), "(string)");
}

#[test]
fn escapes_are_decoded() {
    let (file, _) = parse(r#""tab\t\{x\}\n""#);
    let Item::Statement(Statement {
        kind: StatementKind::Expression(string),
        ..
    }) = &file.items[0]
    else {
        panic!("expected an expression statement");
    };
    let ExpressionKind::String(parts) = &string.kind else {
        panic!("expected a string");
    };
    assert!(matches!(&parts[0], StringPart::Text { value, .. } if value == "tab\t{x}\n"));
}

#[test]
fn an_interpolation_can_hold_a_string_and_a_lambda() {
    assert_eq!(
        tree(r#""{f("b {x}")} {nums.Filter(n => n > 1)}""#),
        r#"(string (call f (string "b " x)) " " (call (. nums Filter) (lambda (n) (> n 1))))"#
    );
}

#[test]
fn an_empty_interpolation_is_reported_only_by_the_lexer() {
    assert_eq!(codes(r#"Print("{}")"#), vec!["E0005"]);
}

// ----- Other expressions -----

#[test]
fn calls_members_and_indexes() {
    assert_eq!(
        tree("Shape.Largest(shapes)[0].label"),
        "(. (index (call (. Shape Largest) shapes) 0) label)"
    );
    assert_eq!(tree("f()"), "(call f)");
}

#[test]
fn lists_and_tuples() {
    assert_eq!(tree("[1, 2, 3]"), "(list 1 2 3)");
    assert_eq!(tree("[]"), "(list)");
    assert_eq!(tree("(a, b, c)"), "(tuple a b c)");
}

#[test]
fn new_objects() {
    assert_eq!(tree("new Point(3, 4)"), "(new Point 3 4)");
    assert_eq!(tree("new Disk()"), "(new Disk)");
    assert_eq!(tree("new Box<Int>(42)"), "(new Box<Int> 42)");
    assert_eq!(
        tree("new Bazzulto.Net.Stream(\"x\")"),
        "(new Bazzulto.Net.Stream (string \"x\"))"
    );
    assert_eq!(
        tree("new File(path).Try()"),
        "(call (. (new File path) Try))"
    );
}

#[test]
fn anonymous_and_dynamic_objects() {
    assert_eq!(
        tree(r#"new { name = "Ana", age = 30 }"#),
        r#"(object (name (string "Ana")) (age 30))"#
    );
    assert_eq!(
        tree("new {\n  name = \"Ana\",\n  age = 30\n}"),
        r#"(object (name (string "Ana")) (age 30))"#
    );
    // Parsed, so the checker can say it is not available yet (E0017).
    assert_eq!(tree("new dynamic {}"), "(dynamic)");
    // Outside `new`, `dynamic` is an ordinary name.
    assert_eq!(tree("dynamic + 1"), "(+ dynamic 1)");
}

#[test]
fn base_calls_the_constructor_or_a_method() {
    assert_eq!(tree("base(\"circle\")"), "(call base (string \"circle\"))");
    assert_eq!(tree("base.Describe()"), "(call (. base Describe))");
}

// ----- Lambdas -----

#[test]
fn a_lambda_with_one_parameter_needs_no_parentheses() {
    assert_eq!(tree("n => n * 2"), "(lambda (n) (* n 2))");
}

#[test]
fn a_lambda_with_several_or_typed_parameters() {
    assert_eq!(tree("(a, b) => a + b"), "(lambda (a b) (+ a b))");
    assert_eq!(tree("(x: Int) => x * 2"), "(lambda (x:Int) (* x 2))");
    assert_eq!(tree("() => 42"), "(lambda () 42)");
}

#[test]
fn a_lambda_with_a_block_body() {
    assert_eq!(
        tree("var next = () => {\n  n += 1\n  return n\n}"),
        "(var next (lambda () (block (+= n 1) (return n))))"
    );
    assert_eq!(
        tree("(a: Int) => { return a }"),
        "(lambda (a:Int) (block (return a)))"
    );
}

#[test]
fn a_lambda_body_takes_the_whole_expression() {
    assert_eq!(
        tree("nums.Reduce(0, (acc, n) => acc + n)"),
        "(call (. nums Reduce) 0 (lambda (acc n) (+ acc n)))"
    );
}

#[test]
fn a_parenthesized_expression_is_not_a_lambda() {
    assert_eq!(tree("(a) + b"), "(+ (paren a) b)");
}

// ----- Generics and the `<` rule -----

#[test]
fn type_arguments_on_a_call() {
    assert_eq!(
        tree(r#"Swap<String>(("a", "b"))"#),
        r#"(call Swap<String> (tuple (string "a") (string "b")))"#
    );
    assert_eq!(tree("list.Cast<Shape>()"), "(call (. list Cast)<Shape>)");
    assert_eq!(
        tree("Make<List<Int>, Int?>(x)"),
        "(call Make<List<Int>, Int?> x)"
    );
}

#[test]
fn a_less_than_is_a_comparison_when_no_call_follows() {
    assert_eq!(tree("count < limit"), "(< count limit)");
    assert_eq!(tree("n < 1 || n > 65535"), "(|| (< n 1) (> n 65535))");
    assert_eq!(tree("if a < b { }"), "(if (< a b) (block))");
    assert_eq!(tree("a < b.c"), "(< a (. b c))");
}

#[test]
fn the_rule_reads_types_then_a_parenthesis_as_type_arguments() {
    // `a < b > (c)` reads as a generic call, as in C#. Two comparisons in a
    // row would be a mistake anyway, because comparisons do not chain.
    assert_eq!(tree("a < b > (c)"), "(call a<b> c)");
}

#[test]
fn generic_declarations() {
    assert_eq!(
        tree("function Max<T>(a: T, b: T) T where T : Comparable<T> { }"),
        "(function Max<T> (a:T b:T) T (where T Comparable<T>) (block))"
    );
    assert_eq!(
        tree("class Pair<TFirst, TSecond> { }"),
        "(class Pair<TFirst, TSecond>)"
    );
    assert_eq!(
        tree("interface Comparable<T> {\n  function CompareTo(other: T) Int\n}"),
        "(interface Comparable<T> (function CompareTo (other:T) Int))"
    );
}

#[test]
fn several_constraints_and_several_wheres() {
    assert_eq!(
        tree("function Show<T>(item: T) String where T : HasArea, Describable { }"),
        "(function Show<T> (item:T) String (where T HasArea Describable) (block))"
    );
    assert_eq!(
        tree("function Pick<K, V>(k: K, v: V) where K : A where V : B { }"),
        "(function Pick<K, V> (k:K v:V) (where K A) (where V B) (block))"
    );
}

// ----- Types -----

#[test]
fn types() {
    assert_eq!(tree("var xs: List<Int>"), "(var xs:List<Int>)");
    assert_eq!(tree("var m: List<List<Int>>"), "(var m:List<List<Int>>)");
    assert_eq!(tree("var p: (String, Int)"), "(var p:(String, Int))");
    assert_eq!(
        tree("var f: (Int, Int) => Int"),
        "(var f:(Int, Int) => Int)"
    );
    assert_eq!(tree("var g: () => Int"), "(var g:() => Int)");
    assert_eq!(
        tree("var c: Bazzulto.Shapes.Circle"),
        "(var c:Bazzulto.Shapes.Circle)"
    );
}

#[test]
fn nullable_types() {
    assert_eq!(tree("var nick: String? = null"), "(var nick:String? null)");
    assert_eq!(tree("var xs: List<Int?>?"), "(var xs:List<Int?>?)");
    // `?` belongs to the result of a function type.
    let (file, _) = parse("var f: (Int) => Int?");
    let Item::Statement(Statement {
        kind: StatementKind::Var { ty: Some(ty), .. },
        ..
    }) = &file.items[0]
    else {
        panic!("expected a var");
    };
    let TypeKind::Function { result, .. } = &ty.kind else {
        panic!("expected a function type");
    };
    assert!(matches!(result.kind, TypeKind::Nullable(_)));
}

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
        tree("if p > 5 {\n  break\n} else if p == 5 {\n  Print(\"five\")\n} else {\n  total += p\n}"),
        "(if (> p 5) (block (break)) (if (== p 5) (block (call Print (string \"five\"))) (block (+= total p))))"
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
        tree("for p in primes { Print(p) }"),
        "(for p primes (block (call Print p)))"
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
        tree("Print(first,\n      second)"),
        "(call Print first second)"
    );
}

// ----- Declarations -----

#[test]
fn a_file_with_a_namespace() {
    assert_eq!(
        tree("namespace Bazzulto.Shapes\n\nimport Bazzulto.Geometry\n\npublic class Circle : Shape { }"),
        "(namespace Bazzulto.Shapes)\n(import Bazzulto.Geometry)\n(class public Circle (: Shape))"
    );
}

#[test]
fn functions_and_their_return_types() {
    assert_eq!(
        tree("function Log(msg: String) { }"),
        "(function Log (msg:String) (block))"
    );
    assert_eq!(
        tree("function Area() Float { }"),
        "(function Area () Float (block))"
    );
    assert_eq!(
        tree("function MakeCounter() () => Int { }"),
        "(function MakeCounter () () => Int (block))"
    );
    assert_eq!(
        tree("function Twice(f: (Int) => Int, x: Int) Int { }"),
        "(function Twice (f:(Int) => Int x:Int) Int (block))"
    );
    assert_eq!(
        tree("public function Find() String? { }"),
        "(function public Find () String? (block))"
    );
}

#[test]
fn a_class_with_every_kind_of_member() {
    let source = "\
public abstract class Shape : Base, Describable {
  public readonly label: String
  count: Int = 0
  public static readonly DEFAULT: String = \"x\"
  const SIDES = 4

  protected new(label: String) {
    this.label = label
  }

  public abstract function Area() Float
  public override function Describe() String { return label }
  public static function Largest(list: List<Shape>) Shape { return list[0] }
}";
    assert_eq!(
        tree(source),
        "(class public abstract Shape (: Base Describable) \
         (field public readonly label:String) \
         (field count:Int 0) \
         (field public static readonly DEFAULT:String (string \"x\")) \
         (const SIDES 4) \
         (new protected (label:String) (block (= (. this label) label))) \
         (function public abstract Area () Float) \
         (function public override Describe () String (block (return label))) \
         (function public static Largest (list:List<Shape>) Shape (block (return (index list 0)))))"
    );
}

#[test]
fn a_constructor_that_can_fail() {
    assert_eq!(
        tree("class File {\n  public new(path: String) Error {\n    base(path).Try()\n  }\n}"),
        "(class File (new public (path:String) Error (block (call (. (call base path) Try)))))"
    );
}

#[test]
fn every_visibility() {
    assert_eq!(
        tree("class C {\n  private a: Int\n  protected b: Int\n  internal c: Int\n  public d: Int\n}"),
        "(class C (field private a:Int) (field protected b:Int) (field internal c:Int) (field public d:Int))"
    );
}

#[test]
fn modifiers_in_any_order() {
    assert_eq!(
        tree("class C {\n  readonly static public x: Int\n}"),
        "(class C (field public static readonly x:Int))"
    );
}

// ----- Syntax errors (E0050) -----

#[test]
fn a_missing_closing_parenthesis() {
    assert_eq!(
        rendered("Print(a"),
        "\
error[E0050]: expected `,` or `)`, found end of file
 --> main.bazz:1:8
  |
1 | Print(a
  |        ^ expected `,` or `)`
  |
  = help: separate the items with `,`, and close the `(` on line 1 with `)`
"
    );
}

#[test]
fn two_values_without_a_comma() {
    assert_eq!(
        message("Print(a b)"),
        "expected `,` or `)`, found the name `b`"
    );
}

#[test]
fn two_statements_on_one_line_need_a_semicolon() {
    assert_eq!(
        rendered("var a = 1 var b = 2"),
        "\
error[E0050]: expected end of line, found `var`
 --> main.bazz:1:11
  |
1 | var a = 1 var b = 2
  |           ^^^ expected end of line
  |
  = help: put each statement on its own line, or separate them with `;`
"
    );
}

#[test]
fn a_block_needs_braces() {
    assert_eq!(
        message("if ok Print(x)"),
        "expected `{`, found the name `Print`"
    );
}

#[test]
fn an_assignment_in_a_condition_suggests_double_equals() {
    let text = rendered("if x = 1 { }");
    assert!(text.contains("expected `{`, found `=`"), "{text}");
    assert!(text.contains("write `==`"), "{text}");
}

#[test]
fn a_trailing_comma_is_reported() {
    let text = rendered("F(a, )");
    assert!(text.contains("expected an expression, found `)`"), "{text}");
    assert!(text.contains("remove the `,` before `)`"), "{text}");
    assert_eq!(codes("[1, 2,]"), vec!["E0050"]);
}

#[test]
fn a_keyword_is_not_a_name() {
    let text = rendered("var class = 1");
    assert!(
        text.contains("expected a variable name, found `class`"),
        "{text}"
    );
    assert!(text.contains("`class` is a keyword"), "{text}");
}

#[test]
fn a_return_type_has_no_colon() {
    let text = rendered("function Area(): Float { }");
    assert!(
        text.contains("expected the return type, found `:`"),
        "{text}"
    );
    assert!(text.contains("with no colon"), "{text}");
}

#[test]
fn small_grammar_mistakes() {
    for (source, expected) in [
        (
            "var x = base",
            "expected `(` or `.` after `base`, found end of file",
        ),
        ("var p = new Point", "expected `(`, found end of line"),
        ("defer count", "expected a call after `defer`"),
        ("var a, b", "expected `=` and a value, found end of line"),
        ("var a, b: Int = f()", "expected `=`, found `:`"),
        ("var t: (Int) = x", "expected `=>`, found `=`"),
        (
            "function F<>() { }",
            "expected a type parameter inside `<>`",
        ),
        ("var x = ()", "expected an expression inside `()`"),
        ("for i 0..3 { }", "expected `in`, found the number `0`"),
        ("function F()", "expected `{`, found end of line"),
        (
            "import A.{X} as Y",
            "expected end of line, found the name `as`",
        ),
        (
            "class C {\n  x Int\n}",
            "expected `:` and the field's type, found the name `Int`",
        ),
        ("}", "expected a declaration or a statement, found `}`"),
    ] {
        assert_eq!(message(source), expected, "{source}");
        assert!(
            codes(source).iter().all(|code| *code == "E0050"),
            "{source}"
        );
    }
}

#[test]
fn function_bodies_follow_the_kind_of_function() {
    assert_eq!(
        message("interface I {\n  function F() Int { return 1 }\n}"),
        "expected end of line, found `{`"
    );
    assert_eq!(
        message("abstract class S {\n  public abstract function Area() Float { }\n}"),
        "expected end of line, found `{`"
    );
    assert_eq!(
        message("class S {\n  public function Area() Float\n}"),
        "expected `{`, found end of line"
    );
}

#[test]
fn a_function_inside_a_block_suggests_a_lambda() {
    let text = rendered("if true {\n  function F() { }\n}");
    assert!(
        text.contains("expected an expression, found `function`"),
        "{text}"
    );
    assert!(text.contains("use a lambda"), "{text}");
}

#[test]
fn an_unclosed_block_points_at_the_end_of_the_file() {
    let text = rendered("if ok {\n  Print(1)\n");
    assert!(text.contains("expected `}`, found end of file"), "{text}");
    assert!(text.contains("close the `{` on line 1"), "{text}");
}

// ----- The namespace line (E0051) -----

#[test]
fn the_namespace_line_must_come_first() {
    assert_eq!(
        rendered("import A\nnamespace B"),
        "\
error[E0051]: the `namespace` line must come before any other code
 --> main.bazz:2:1
  |
2 | namespace B
  | ^^^^^^^^^^^ this comes after other code
  |
  = help: a file has one `namespace` line, at the top; move it there or remove it
"
    );
    assert_eq!(codes("namespace A\nnamespace B"), vec!["E0051"]);
    // The first one is kept; the rest of the file parses normally.
    assert_eq!(
        tree_anyway("namespace A\nnamespace B\nvar x = 1"),
        "(namespace A)\n(var x 1)"
    );
}

// ----- What can be assigned (E0052) -----

#[test]
fn only_names_and_fields_can_be_assigned() {
    assert_eq!(
        rendered("F() = 1"),
        "\
error[E0052]: `F()` cannot be assigned to
 --> main.bazz:1:1
  |
1 | F() = 1
  | ^^^ this is on the left of `=`
  |
  = help: assign to a variable, a field or `_`, such as `total = 0` or `this.x = x`
"
    );
    for source in ["a + b = c", "xs[0] = 1", "(a) += 1", "1 = x"] {
        assert_eq!(codes(source), vec!["E0052"], "{source}");
    }
}

// ----- Modifiers (E0053) -----

#[test]
fn a_modifier_that_does_not_apply() {
    assert_eq!(
        rendered("class C {\n  readonly function F() { }\n}"),
        "\
error[E0053]: `readonly` does not apply to a method
 --> main.bazz:2:3
  |
2 |   readonly function F() { }
  |   ^^^^^^^^ only fields can be readonly
  |
  = help: remove `readonly`
"
    );
    for source in [
        "static class C { }",
        "override function F() { }",
        "abstract interface I { }",
        "class C {\n  override x: Int\n}",
        "class C {\n  static new() { }\n}",
        "interface I {\n  public function F()\n}",
        "public var x = 1",
        "function F() {\n  public var x = 1\n}",
    ] {
        assert_eq!(codes(source), vec!["E0053"], "{source}");
    }
}

#[test]
fn a_repeated_modifier_or_a_second_visibility() {
    assert_eq!(
        message("class C {\n  static static x: Int\n}"),
        "`static` is written twice"
    );
    assert_eq!(
        message("public private class C { }"),
        "`public` and `private` are both written here"
    );
}

#[test]
fn modifier_checks_left_to_the_checker_still_parse() {
    // `protected` at the top level is E0024 and a static field that is not
    // readonly is E0039: both are the checker's, so they parse.
    assert_eq!(
        tree("protected function Helper() { }"),
        "(function protected Helper () (block))"
    );
    assert_eq!(
        tree("class C {\n  static hits: Int = 0\n}"),
        "(class C (field static hits:Int 0))"
    );
}

// ----- Recovery -----

#[test]
fn each_broken_statement_is_reported_once_and_the_rest_parses() {
    let source = "\
var a = 1 2
Print(a b)
var c = * 3
var d = 4";
    assert_eq!(codes(source), vec!["E0050", "E0050", "E0050"]);
    assert!(tree_anyway(source).ends_with("(var d 4)"));
}

#[test]
fn recovery_stays_inside_the_block() {
    let source = "\
function F() {
  var x = )
  Print(x)
}
var y = 2";
    assert_eq!(codes(source), vec!["E0050"]);
    assert_eq!(
        tree_anyway(source),
        "(function F () (block (var x <error>) (call Print x)))\n(var y 2)"
    );
}

#[test]
fn recovery_in_a_class_goes_on_with_the_next_member() {
    let source = "\
class C {
  x Int
  function F() Int { return 1 }
  y: = 3
  z: Int
}";
    assert_eq!(codes(source), vec!["E0050", "E0050"]);
    assert_eq!(
        tree_anyway(source),
        "(class C (field x:<error>) (function F () Int (block (return 1))) (field y:<error> 3) (field z:Int))"
    );
}

#[test]
fn several_kinds_of_error_in_one_file() {
    let source = "\
namespace A
var huge = 0x8000_0000_0000_0000
namespace B
static var s = 1
F() = 2
var ok = (1 +
var last = 3";
    assert_eq!(
        codes(source),
        vec!["E0008", "E0051", "E0053", "E0052", "E0050"]
    );
}

#[test]
fn a_missing_parenthesis_does_not_cascade() {
    // Inside an open `(` the lexer inserts no `;`, so the rest of the file
    // belongs to the parentheses: one error, not one per line.
    assert_eq!(codes("Print((1 + 2)\nvar x = 1\nvar y = 2"), vec!["E0050"]);
}

#[test]
fn an_error_inside_an_interpolation_stays_there() {
    let source = "Print(\"{a b}\", c)\nvar x = 1";
    assert_eq!(codes(source), vec!["E0050"]);
    assert_eq!(tree_anyway(source), "(call Print (string a) c)\n(var x 1)");
    // Each interpolation is a fresh start, so two mistakes are two reports.
    assert_eq!(codes(r#"Print("{a b} and {c d}")"#), vec!["E0050", "E0050"]);
}

// ----- The golden programs -----

fn golden(name: &str) -> String {
    let path = format!("{}/../../tests/golden/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

#[test]
fn the_golden_programs_have_no_syntax_errors() {
    // 08 and 09 are broken on purpose, but only for the checker.
    for name in [
        "01-hello",
        "02-classes",
        "03-anonymous-types",
        "04-errors-as-values",
        "05-try-orelse-orpanic",
        "06-fallible-constructor",
        "07-lambdas",
        "08-compile-checks",
        "09-type-checks",
    ] {
        let source = golden(&format!("{name}.bazz"));
        let (file, diagnostics) = parse(&source);
        assert!(diagnostics.is_empty(), "{name}: {diagnostics:?}");
        assert!(!file.items.is_empty(), "{name}");
    }
}

#[test]
fn golden_10_prints_exactly_its_err_file() {
    let source = golden("10-literal-errors.bazz");
    let expected = golden("10-literal-errors.err");
    let (file, diagnostics) = parse(&source);
    let ours = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.render("10-literal-errors.bazz", &source))
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(ours, expected);
    assert!(dump::file(&file, &source).ends_with("(var lowest -9223372036854775808)"));
}

#[test]
fn a_golden_tree_reads_like_the_program() {
    let source = golden("04-errors-as-values.bazz");
    let text = tree(&source);
    assert!(text.starts_with(
        "(function Divide (a:Int b:Int) (Int, Error) (block (if (== b 0) (block (return 0 (call Error (string \"division by zero\"))))) (return (/ a b) null)))\n(var (q err) (call Divide 10 2))"
    ));
    assert!(text.ends_with("(= _ (call Divide 5 0))\n(call Print (string \"done\"))"));
}

#[test]
fn spans_cover_the_whole_node() {
    let source = "var total = price * 2 + Tax(price)";
    let (file, _) = parse(source);
    let Item::Statement(statement) = &file.items[0] else {
        panic!("expected a statement");
    };
    assert_eq!(statement.span.text(source), source);
    let StatementKind::Var {
        value: Some(value), ..
    } = &statement.kind
    else {
        panic!("expected a var with a value");
    };
    assert_eq!(value.span.text(source), "price * 2 + Tax(price)");
    let ExpressionKind::Binary { left, right, .. } = &value.kind else {
        panic!("expected a binary expression");
    };
    assert_eq!(left.span.text(source), "price * 2");
    assert_eq!(right.span.text(source), "Tax(price)");
}
