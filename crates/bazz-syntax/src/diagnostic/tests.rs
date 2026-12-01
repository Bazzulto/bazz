//! Tests for `diagnostic.rs`.

use super::*;

fn span_of(source: &str, needle: &str) -> Span {
    let start = source.find(needle).expect("needle is in the source");
    Span::new(start, start + needle.len())
}

#[test]
fn renders_the_reference_example() {
    let source = "\n".repeat(20) + "try Divide(10, 0)\n";
    let diagnostic = Diagnostic::error(
        "E0012",
        "the Error from `try Divide(10, 0)` is discarded",
        span_of(&source, "try Divide(10, 0)"),
        "this gives (Int, Error)",
    )
    .with_help("check it: `var value, err = try Divide(10, 0)`, or discard it on purpose: `_ = try Divide(10, 0)`");

    let expected = "\
error[E0012]: the Error from `try Divide(10, 0)` is discarded
  --> main.bazz:21:1
   |
21 | try Divide(10, 0)
   | ^^^^^^^^^^^^^^^^^ this gives (Int, Error)
   |
   = help: check it: `var value, err = try Divide(10, 0)`, or discard it on purpose: `_ = try Divide(10, 0)`
";
    assert_eq!(diagnostic.render("main.bazz", &source), expected);
}

#[test]
fn warning_without_help_ends_after_the_carets() {
    let source = "import Bazzulto.Utils\nConsole.WriteLine(1)\n";
    let diagnostic = Diagnostic::warning(
        "W0002",
        "the import of Bazzulto.Utils is never used",
        span_of(source, "import Bazzulto.Utils"),
        "nothing from Bazzulto.Utils is used in this file",
    );

    let expected = "\
warning[W0002]: the import of Bazzulto.Utils is never used
 --> main.bazz:1:1
  |
1 | import Bazzulto.Utils
  | ^^^^^^^^^^^^^^^^^^^^^ nothing from Bazzulto.Utils is used in this file
";
    assert_eq!(diagnostic.render("main.bazz", source), expected);
}

// The same text appears in spec/02-lexical-structure.md; keep them equal.
#[test]
fn carets_count_characters_in_a_non_ascii_name() {
    let source = "var año = 2026\n";
    let diagnostic = Diagnostic::error(
        "E0006",
        "the name `año` contains `ñ`, which is not an ASCII letter",
        span_of(source, "ñ"),
        "names use only A-Z, a-z, 0-9 and _",
    )
    .with_help("spell it with ASCII letters, for example `ano`, or choose another name");

    let expected = "\
error[E0006]: the name `año` contains `ñ`, which is not an ASCII letter
 --> main.bazz:1:6
  |
1 | var año = 2026
  |      ^ names use only A-Z, a-z, 0-9 and _
  |
  = help: spell it with ASCII letters, for example `ano`, or choose another name
";
    assert_eq!(diagnostic.render("main.bazz", source), expected);
}

#[test]
fn carets_start_under_the_span() {
    let source = "var limit: Int\nConsole.WriteLine(limit)\n";
    let start = source.rfind("limit").unwrap();
    let diagnostic = Diagnostic::error(
        "E0013",
        "`limit` is read before it is assigned",
        Span::new(start, start + 5),
        "",
    );
    let rendered = diagnostic.render("main.bazz", source);
    assert!(rendered.contains("2 | Console.WriteLine(limit)\n  |                   ^^^^^\n"));
}

#[test]
fn tabs_in_the_line_keep_the_carets_aligned() {
    let source = "\tpath = to\n";
    let diagnostic = Diagnostic::error("E0014", "m", span_of(source, "path"), "here");
    assert!(diagnostic
        .render("f.bazz", source)
        .contains("1 | \tpath = to\n  | \t^^^^ here\n"));
}

#[test]
fn a_span_past_the_line_end_is_cut_at_the_line() {
    let source = "class A {\n}\n";
    let diagnostic = Diagnostic::error("E0001", "m", Span::new(6, source.len()), "");
    assert!(diagnostic
        .render("f.bazz", source)
        .contains("1 | class A {\n  |       ^^^\n"));
}

#[test]
fn an_empty_span_at_the_end_of_the_file_gets_one_caret() {
    let source = "class A {";
    let end = Span::new(source.len(), source.len());
    let diagnostic = Diagnostic::error("E0001", "m", end, "the class ends here");
    assert!(diagnostic
        .render("f.bazz", source)
        .contains("1 | class A {\n  |          ^ the class ends here\n"));
}
