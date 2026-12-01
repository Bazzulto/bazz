//! Tests for the lexer: one section per kind of token, then errors and
//! recovery, automatic semicolons, and the golden programs.
//!
//! They live in their own file so `lexer.rs` stays short enough to read.

use super::*;
use crate::token::TokenKind::*;

/// The kinds of the tokens of `source`, for tests that only care about
/// the sequence. Fails if the lexer reports anything.
fn kinds(source: &str) -> Vec<TokenKind> {
    let (tokens, _, diagnostics) = lex(source);
    assert!(diagnostics.is_empty(), "unexpected: {diagnostics:?}");
    tokens.iter().map(|token| token.kind).collect()
}

/// The source text of each token, without the final EndOfFile.
fn texts(source: &str) -> Vec<&str> {
    let (tokens, _, _) = lex(source);
    tokens[..tokens.len() - 1]
        .iter()
        .map(|token| token.span.text(source))
        .collect()
}

/// Every diagnostic of `source`, rendered as the CLI prints it.
fn rendered(source: &str) -> String {
    let (_, _, diagnostics) = lex(source);
    diagnostics
        .iter()
        .map(|diagnostic| diagnostic.render("main.bazz", source))
        .collect::<Vec<_>>()
        .join("\n")
}

fn codes(source: &str) -> Vec<&'static str> {
    lex(source)
        .2
        .iter()
        .map(|diagnostic| diagnostic.code)
        .collect()
}

const SEMI: TokenKind = Semicolon { automatic: true };

// ----- Space, comments, names, keywords -----

#[test]
fn an_empty_file_is_just_the_end() {
    assert_eq!(kinds(""), vec![EndOfFile]);
    assert_eq!(kinds("  \n\t // only a comment\n"), vec![EndOfFile]);
}

#[test]
fn spaces_and_comments_disappear() {
    assert_eq!(
        texts("var /* the year */ year = 2026 // now"),
        vec!["var", "year", "=", "2026", ""]
    );
}

#[test]
fn keywords_are_whole_words_only() {
    assert_eq!(
        kinds("if iffy variable var"),
        vec![
            Keyword(crate::token::Keyword::If),
            Identifier,
            Identifier,
            Keyword(crate::token::Keyword::Var),
            EndOfFile
        ]
    );
}

#[test]
fn contextual_keywords_are_names() {
    assert_eq!(
        kinds("as where dynamic"),
        vec![Identifier, Identifier, Identifier, SEMI, EndOfFile]
    );
}

#[test]
fn a_span_covers_exactly_its_token() {
    let source = "var year = 2026";
    let (tokens, _, _) = lex(source);
    assert_eq!(tokens[1].span, Span::new(4, 8));
    assert_eq!(tokens[3].span.text(source), "2026");
}

// ----- Operators -----

#[test]
fn the_longest_operator_wins() {
    assert_eq!(
        kinds("== != <= >= => .. && || += -= *= /="),
        vec![
            EqualEqual,
            BangEqual,
            LessEqual,
            GreaterEqual,
            Arrow,
            DotDot,
            AndAnd,
            OrOr,
            PlusEqual,
            MinusEqual,
            StarEqual,
            SlashEqual,
            EndOfFile
        ]
    );
}

#[test]
fn single_character_operators() {
    assert_eq!(
        kinds("( ) [ ] { } , . : ; ? + - * / % ! = < >"),
        vec![
            LeftParen,
            RightParen,
            LeftBracket,
            RightBracket,
            LeftBrace,
            RightBrace,
            Comma,
            Dot,
            Colon,
            Semicolon { automatic: false },
            Question,
            Plus,
            Minus,
            Star,
            Slash,
            Percent,
            Bang,
            Equal,
            Less,
            Greater,
            SEMI,
            EndOfFile
        ]
    );
}

#[test]
fn a_comparison_without_spaces_splits_correctly() {
    assert_eq!(texts("a>=b"), vec!["a", ">=", "b", ""]);
}

// ----- Numbers -----

#[test]
fn integers_in_every_base() {
    for source in [
        "2026",
        "0xFF",
        "0xff",
        "0b1010",
        "1_000_000",
        "0x_FF",
        "1__000",
        "0b_1010",
    ] {
        assert_eq!(kinds(source), vec![Integer, SEMI, EndOfFile], "{source}");
    }
}

#[test]
fn floats_need_a_digit_on_both_sides() {
    assert_eq!(kinds("3.14"), vec![Float, SEMI, EndOfFile]);
    assert_eq!(kinds("1_000.25"), vec![Float, SEMI, EndOfFile]);
    // `0..3` is a range, and `1.Round(2)` a method call on 1.
    assert_eq!(texts("0..3"), vec!["0", "..", "3", ""]);
    assert_eq!(
        texts("1.Round(2)"),
        vec!["1", ".", "Round", "(", "2", ")", ""]
    );
}

#[test]
fn a_huge_integer_is_not_the_lexers_problem() {
    // E0008 is reported later, by the parser and the checker, which know
    // about a unary minus and the type that is expected.
    assert_eq!(kinds("9223372036854775808"), vec![Integer, SEMI, EndOfFile]);
}

#[test]
fn malformed_numbers_are_e0007() {
    for source in [
        "0x", "0b", "0x_", "0b102", "0xFG", "12ab", "1000_", "0_x10", "0XFF", "1_.5", "1.5_",
        "3.5f",
    ] {
        assert_eq!(codes(source), vec!["E0007"], "{source}");
    }
}

#[test]
fn an_uppercase_prefix_gets_a_specific_hint() {
    assert!(rendered("var m = 0XFF").contains("write the prefix in lowercase: `0x`"));
}

#[test]
fn an_underscore_inside_the_prefix_points_at_the_underscore() {
    let text = rendered("var m = 0_x10");
    assert!(text.contains("`_` splits the prefix of `0_x10`"), "{text}");
    assert!(
        text.contains("1 | var m = 0_x10\n  |          ^ "),
        "{text}"
    );
}

// ----- Strings -----

#[test]
fn a_plain_string() {
    assert_eq!(
        kinds("\"Bazzulto\""),
        vec![StringStart, StringText, StringEnd, SEMI, EndOfFile]
    );
    assert_eq!(kinds("\"\""), vec![StringStart, StringEnd, SEMI, EndOfFile]);
}

#[test]
fn an_interpolation_is_ordinary_tokens() {
    assert_eq!(
        texts("\"Hi {name}!\""),
        vec!["\"", "Hi ", "{", "name", "}", "!", "\"", ""]
    );
    assert_eq!(
        kinds("\"Hi {name}!\""),
        vec![
            StringStart,
            StringText,
            InterpolationStart,
            Identifier,
            InterpolationEnd,
            StringText,
            StringEnd,
            SEMI,
            EndOfFile
        ]
    );
}

#[test]
fn braces_inside_an_interpolation_are_counted() {
    // The `}` after `1` closes the object; only the last one closes the
    // interpolation.
    let source = "\"{new { a = 1 }.a}\"";
    let (tokens, _, diagnostics) = lex(source);
    assert!(diagnostics.is_empty());
    let interpolation_ends = tokens
        .iter()
        .filter(|token| token.kind == InterpolationEnd)
        .count();
    let right_braces = tokens
        .iter()
        .filter(|token| token.kind == RightBrace)
        .count();
    assert_eq!((interpolation_ends, right_braces), (1, 1));
}

#[test]
fn a_string_can_sit_inside_an_interpolation() {
    assert_eq!(
        texts("\"a {f(\"b {x}\")} c\""),
        vec!["\"", "a ", "{", "f", "(", "\"", "b ", "{", "x", "}", "\"", ")", "}", " c", "\"", ""]
    );
}

#[test]
fn escapes_stay_in_the_text() {
    assert_eq!(
        texts(r#""tab\t quote\" brace\{ \\""#)[1],
        r#"tab\t quote\" brace\{ \\"#
    );
    assert!(codes(r#""\n \t \" \\ \{ \}""#).is_empty());
}

#[test]
fn any_utf8_is_fine_inside_strings_and_comments() {
    assert!(codes("Console.WriteLine(\"año ✓\") // ñandú").is_empty());
}

#[test]
fn an_unknown_escape_is_e0003() {
    let text = rendered("Console.WriteLine(\"\\q\")");
    assert!(
        text.contains("error[E0003]: `\\q` is not a valid escape"),
        "{text}"
    );
}

#[test]
fn a_string_must_close_on_its_line() {
    let (tokens, _, diagnostics) = lex("var s = \"open\nvar t = 1");
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code, "E0002");
    // The next line is code again: `var t = 1` lexes normally.
    assert!(tokens
        .iter()
        .any(|token| token.kind == Integer && token.span.start > 14));
}

#[test]
fn an_empty_interpolation_is_e0005() {
    assert_eq!(codes("\"{}\""), vec!["E0005"]);
    assert_eq!(codes("\"{   }\""), vec!["E0005"]);
}

#[test]
fn an_interpolation_must_close_on_its_line() {
    let (tokens, _, diagnostics) = lex("var s = \"{x\nvar t = 1");
    assert_eq!(
        diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
        vec!["E0005"],
        "only the interpolation is reported, not the string as well"
    );
    assert!(tokens.iter().any(|token| token.kind == StringEnd));
}

#[test]
fn a_block_comment_must_close() {
    assert_eq!(codes("var x = 1 /* forever"), vec!["E0004"]);
}

// ----- Errors and recovery -----

#[test]
fn an_unexpected_character_is_reported_and_skipped() {
    let (tokens, _, diagnostics) = lex("var # x = 1");
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code, "E0001");
    // Everything after the `#` is still lexed.
    let kinds: Vec<_> = tokens.iter().map(|token| token.kind).collect();
    assert_eq!(kinds[1..4], [Identifier, Equal, Integer]);
}

#[test]
fn a_single_ampersand_suggests_double() {
    assert!(rendered("a & b").contains("Bazz writes \"and\" as `&&`"));
}

#[test]
fn a_non_ascii_name_is_e0006() {
    let expected = "\
error[E0006]: the name `año` contains `ñ`, which is not an ASCII letter
 --> main.bazz:1:6
  |
1 | var año = 2026
  |      ^ names use only A-Z, a-z, 0-9 and _
  |
  = help: spell it with ASCII letters, for example `ano`, or choose another name
";
    assert_eq!(rendered("var año = 2026\n"), expected);
    // It is still lexed as a name, so the parser can go on.
    assert_eq!(lex("año").0[0].kind, Identifier);
}

#[test]
fn many_mistakes_are_all_reported() {
    assert_eq!(
        codes("var a = 0x\nvar b = #\nvar c = \"\\q\""),
        vec!["E0007", "E0001", "E0003"]
    );
}

// ----- Automatic semicolons -----

#[test]
fn each_line_gets_a_semicolon() {
    assert_eq!(
        kinds("var a = 1\nvar b = 2\n"),
        vec![
            Keyword(crate::token::Keyword::Var),
            Identifier,
            Equal,
            Integer,
            SEMI,
            Keyword(crate::token::Keyword::Var),
            Identifier,
            Equal,
            Integer,
            SEMI,
            EndOfFile
        ]
    );
}

#[test]
fn the_last_line_needs_no_newline() {
    assert_eq!(
        kinds("Console.WriteLine(1)").iter().rev().nth(1),
        Some(&SEMI)
    );
}

#[test]
fn a_typed_semicolon_is_kept_and_not_doubled() {
    assert_eq!(
        kinds("a = 1; b = 2\n"),
        vec![
            Identifier,
            Equal,
            Integer,
            Semicolon { automatic: false },
            Identifier,
            Equal,
            Integer,
            SEMI,
            EndOfFile
        ]
    );
}

#[test]
fn a_line_ending_in_an_operator_continues() {
    let tokens = kinds("var total = a +\n  b\n");
    assert_eq!(tokens.iter().filter(|kind| **kind == SEMI).count(), 1);
}

#[test]
fn a_chain_on_the_next_line_continues() {
    let source = "var loud = words\n  .Filter(w => w.Length > 4)\n  .Map(w => w.Upper())\n";
    assert_eq!(
        kinds(source).iter().filter(|kind| **kind == SEMI).count(),
        1
    );
}

#[test]
fn else_on_its_own_line_continues_the_if() {
    let source = "if ok {\n  Console.WriteLine(1)\n}\nelse {\n  Console.WriteLine(2)\n}\n";
    let tokens = kinds(source);
    let before_else = tokens
        .iter()
        .position(|kind| *kind == Keyword(crate::token::Keyword::Else))
        .unwrap();
    assert_eq!(tokens[before_else - 1], RightBrace);
}

#[test]
fn catch_and_finally_on_their_own_line_continue_the_try() {
    let source = "try {\n  F()\n}\ncatch (e: Error) {\n}\nfinally {\n}\n";
    let tokens = kinds(source);
    for keyword in [crate::token::Keyword::Catch, crate::token::Keyword::Finally] {
        let at = tokens
            .iter()
            .position(|kind| *kind == Keyword(keyword))
            .unwrap();
        assert_eq!(tokens[at - 1], RightBrace, "{keyword:?}");
    }
}

#[test]
fn throw_and_throws_can_end_a_line() {
    // `throw` alone throws again what a `catch` caught; `throws` ends a
    // signature with no body, as in an interface.
    let tokens = kinds("throw\nfunction Read() throws\n");
    let semicolons = tokens.iter().filter(|kind| **kind == SEMI).count();
    assert_eq!(semicolons, 2);
}

#[test]
fn a_line_starting_with_an_operator_continues() {
    assert_eq!(
        kinds("var ok = a\n  > b\n")
            .iter()
            .filter(|kind| **kind == SEMI)
            .count(),
        1
    );
    assert_eq!(
        kinds("var ok = a\n  && b\n")
            .iter()
            .filter(|kind| **kind == SEMI)
            .count(),
        1
    );
}

#[test]
fn types_can_end_a_line() {
    // `>` of a generic type and `?` of a nullable one end the statement.
    assert_eq!(
        kinds("var xs: List<Int>\nvar n: String?\n")
            .iter()
            .filter(|kind| **kind == SEMI)
            .count(),
        2
    );
}

#[test]
fn no_semicolons_inside_parentheses() {
    let source = "Console.WriteLine(first,\n  second\n)\n";
    assert_eq!(
        kinds(source).iter().filter(|kind| **kind == SEMI).count(),
        1
    );
    assert_eq!(
        kinds("var ok = (a >\n  b)\n")
            .iter()
            .filter(|kind| **kind == SEMI)
            .count(),
        1
    );
}

#[test]
fn a_block_inside_parentheses_gets_semicolons_again() {
    // The lambda body is a block: its statements end at their lines.
    let source = "xs.ForEach(x => {\n  Console.WriteLine(x)\n  Console.WriteLine(x)\n})\n";
    assert_eq!(
        kinds(source).iter().filter(|kind| **kind == SEMI).count(),
        3
    );
}

#[test]
fn a_multi_line_block_comment_counts_as_a_line_break() {
    assert_eq!(
        kinds("a /* one\ntwo */ b")
            .iter()
            .filter(|kind| **kind == SEMI)
            .count(),
        2
    );
}

// ----- The golden programs -----

fn golden(name: &str) -> String {
    let path = format!("{}/../../tests/golden/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

#[test]
fn the_valid_golden_programs_have_no_lexical_errors() {
    // 08 and 09 are broken on purpose, but only for the checker: as text
    // they are fine. 10 is broken for the lexer and is tested below.
    for name in [
        "01-hello",
        "02-classes",
        "03-anonymous-types",
        "04-errors-as-values",
        "05-try-orelse-orthrow",
        "06-fallible-constructor",
        "07-lambdas",
        "08-compile-checks",
        "09-type-checks",
    ] {
        let source = golden(&format!("{name}.bazz"));
        let (tokens, _, diagnostics) = lex(&source);
        assert!(diagnostics.is_empty(), "{name}: {diagnostics:?}");
        assert_eq!(tokens.last().map(|token| token.kind), Some(EndOfFile));
    }
}

#[test]
fn golden_10_starts_with_the_lexer_diagnostics() {
    // The .err file holds every diagnostic of the program. The lexer's
    // come first (E0006, E0007); the checker adds E0008 after them.
    let source = golden("10-literal-errors.bazz");
    let expected = golden("10-literal-errors.err");
    let (_, _, diagnostics) = lex(&source);
    let ours = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.render("10-literal-errors.bazz", &source))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        expected.starts_with(&ours),
        "the lexer printed:\n{ours}\nbut the golden file starts:\n{expected}"
    );
    assert_eq!(diagnostics.len(), 4);
}

mod characters;
