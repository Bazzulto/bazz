//! Tests for syntax errors (E0050) and recovery, then the golden programs.

use super::*;

// ----- Syntax errors (E0050) -----

#[test]
fn a_missing_closing_parenthesis() {
    assert_eq!(
        rendered("Console.WriteLine(a"),
        "\
error[E0050]: expected `,` or `)`, found end of file
 --> main.bazz:1:20
  |
1 | Console.WriteLine(a
  |                    ^ expected `,` or `)`
  |
  = help: separate the items with `,`, and close the `(` on line 1 with `)`
"
    );
}

#[test]
fn two_values_without_a_comma() {
    assert_eq!(
        message("Console.WriteLine(a b)"),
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
        message("if ok Console.WriteLine(x)"),
        "expected `{`, found the name `Console`"
    );
}

#[test]
fn an_assignment_in_a_condition_suggests_double_equals() {
    let text = rendered("if x = 1 { }");
    assert!(text.contains("expected `{`, found `=`"), "{text}");
    assert!(text.contains("write `==`"), "{text}");
}

#[test]
fn a_comma_needs_an_element_on_each_side() {
    // Reported once: the missing element puts the parser in panic mode.
    for source in ["F(,)", "[,]", "F(a,,b)"] {
        assert_eq!(codes(source), vec!["E0050"], "{source}");
    }
    assert_eq!(message("F(,)"), "expected an expression, found `,`");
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
        ("var t: () = x", "expected `=>`, found `=`"),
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
    let text = rendered("if ok {\n  Console.WriteLine(1)\n");
    assert!(text.contains("expected `}`, found end of file"), "{text}");
    assert!(text.contains("close the `{` on line 1"), "{text}");
}

// ----- Recovery -----

#[test]
fn each_broken_statement_is_reported_once_and_the_rest_parses() {
    let source = "\
var a = 1 2
Console.WriteLine(a b)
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
  Console.WriteLine(x)
}
var y = 2";
    assert_eq!(codes(source), vec!["E0050"]);
    assert_eq!(
        tree_anyway(source),
        "(function F () (block (var x <error>) (call (. Console WriteLine) x)))\n(var y 2)"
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
var huge = 99999999999999999999999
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
    assert_eq!(
        codes("Console.WriteLine((1 + 2)\nvar x = 1\nvar y = 2"),
        vec!["E0050"]
    );
}

#[test]
fn an_error_inside_an_interpolation_stays_there() {
    let source = "Console.WriteLine(\"{a b}\", c)\nvar x = 1";
    assert_eq!(codes(source), vec!["E0050"]);
    assert_eq!(
        tree_anyway(source),
        "(call (. Console WriteLine) (string a) c)\n(var x 1)"
    );
    // Each interpolation is a fresh start, so two mistakes are two reports.
    assert_eq!(
        codes(r#"Console.WriteLine("{a b} and {c d}")"#),
        vec!["E0050", "E0050"]
    );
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
        "04-errors",
        "05-try-orelse-orthrow",
        "06-throwing-constructor",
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
fn golden_10_starts_with_the_lexer_and_parser_diagnostics() {
    // The checker adds E0008 for the hexadecimal literal: only it knows
    // that no UInt64 is expected there.
    let source = golden("10-literal-errors.bazz");
    let expected = golden("10-literal-errors.err");
    let (file, diagnostics) = parse(&source);
    let ours = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.render("10-literal-errors.bazz", &source))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(expected.starts_with(&ours), "{ours}");
    assert_eq!(diagnostics.len(), 4);
    assert!(dump::file(&file, &source).ends_with("(var lowest -9223372036854775808)"));
}

#[test]
fn a_golden_tree_reads_like_the_program() {
    let source = golden("04-errors.bazz");
    let text = tree(&source);
    assert!(text.starts_with(
        "(function ParsePort (text:String) Int throws (block (var n (call (. Int Parse) text)) (if (> n 65535) (block (throw (new Error (string \"port \" n \" out of range\"))))) (return n)))"
    ));
    assert!(text.contains("\n(var (p err) (try (call ParsePort (string \"443\"))))\n"));
    assert!(text.ends_with(
        "(= _ (try (call ParsePort (string \"0\"))))\n(call (. Console WriteLine) (string \"done\"))"
    ));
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
