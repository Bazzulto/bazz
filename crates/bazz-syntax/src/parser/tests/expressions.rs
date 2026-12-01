//! Tests for expressions: precedence, calls, lists, `new`, lambdas, and
//! the rule that tells type arguments from less-than.

use super::*;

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
    for source in [
        "a < b < c",
        "a == b != c",
        "0..1..2",
        "a <= b > c",
        "a < b < c < d",
        "a < b > c",
    ] {
        assert_eq!(codes(source), vec!["E0050"], "{source}");
    }
    assert_eq!(message("a < b < c"), "unexpected `<` after `a < b`");
    // Parentheses say which comes first, so they are fine.
    assert_eq!(tree("(a < b) == c"), "(== (paren (< a b)) c)");
}

#[test]
fn a_chained_comparison_suggests_two_joined_with_and() {
    assert_eq!(
        rendered("var ok = low < x < high"),
        "\
error[E0050]: unexpected `<` after `low < x`
 --> main.bazz:1:18
  |
1 | var ok = low < x < high
  |                  ^ comparisons do not chain
  |
  = help: compare twice and join with `&&`: `low < x && x < high`
"
    );
    let text = rendered("a == b == c");
    assert!(text.contains("`a == b && b == c`"), "{text}");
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
fn a_trailing_comma_in_an_expression_is_an_error() {
    assert_eq!(
        rendered("F(a, b,)"),
        "\
error[E0050]: unexpected `,` at the end of the list
 --> main.bazz:1:7
  |
1 | F(a, b,)
  |       ^ nothing comes after this comma
  |
  = help: remove the `,`; a list does not end with a comma
"
    );
    for source in [
        "[1, 2, 3,]",
        "(a, b,)",
        "(a,)",
        "Swap<String,>(p)",
        "(a, b,) => a",
        "var xs = [\n  1,\n  2,\n]",
        "new {\n  name = \"Ana\",\n  age = 30,\n}",
    ] {
        assert_eq!(codes(source), vec!["E0050"], "{source}");
    }
    // Reported, then read as if the comma were not there.
    assert_eq!(tree_anyway("(a,)"), "(paren a)");
}

#[test]
fn the_fields_of_new_need_commas_even_on_separate_lines() {
    assert_eq!(
        message("var p = new {\n  name = \"Ana\"\n  age = 30\n}"),
        "expected `,` or `}`, found the name `age`"
    );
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
        tree("new File(path).Size()"),
        "(call (. (new File path) Size))"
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
    // A type after the `)` but no `=>`: still a call.
    assert_eq!(tree("(f)(x)"), "(call (paren f) x)");
    assert_eq!(tree("(f)(x)(y)"), "(call (call (paren f) x) y)");
}

#[test]
fn a_lambda_with_a_return_type() {
    assert_eq!(
        tree("(a: Int) Int => a * 2"),
        "(lambda (a:Int) Int (* a 2))"
    );
    assert_eq!(
        tree("(a: Int, b: Int) (Int, Error) => Divide(a, b)"),
        "(lambda (a:Int b:Int) (Int, Error) (call Divide a b))"
    );
    assert_eq!(
        tree("(name: String) String? => { return null }"),
        "(lambda (name:String) String? (block (return null)))"
    );
    assert_eq!(tree("() List<Int> => []"), "(lambda () List<Int> (list))");
    // The first `=>` after the return type starts the body, so a lambda
    // that returns a function groups its return type in parentheses.
    assert_eq!(
        tree("() ((Int) => Int) => x => x + 1"),
        "(lambda () (Int) => Int (lambda (x) (+ x 1)))"
    );
    assert_eq!(tree("(x: Int) (Int) => x"), "(lambda (x:Int) Int x)");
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
fn an_empty_list_parses() {
    // Its element type comes from where it is used; that is the checker's.
    assert_eq!(tree("var xs: List<Int> = []"), "(var xs:List<Int> (list))");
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
