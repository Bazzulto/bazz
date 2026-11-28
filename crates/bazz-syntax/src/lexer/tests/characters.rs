//! Tests for character literals (E0064) and doc comments, the two kinds of
//! text the lexer learned after strings.

use super::*;

#[test]
fn a_character_is_one_token_with_its_quotes() {
    assert_eq!(
        kinds("var c = 'a'"),
        vec![
            Keyword(crate::token::Keyword::Var),
            Identifier,
            Equal,
            Char,
            SEMI,
            EndOfFile
        ]
    );
    assert_eq!(
        texts("'a' '\\n' '\\'' 'ñ'"),
        vec!["'a'", "'\\n'", "'\\''", "'ñ'", ""]
    );
}

#[test]
fn a_character_takes_the_string_escapes_and_one_more() {
    assert_eq!(
        codes("'\\t' '\\\"' '\\\\' '\\{' '\\}' '\\''"),
        Vec::<&str>::new()
    );
    assert_eq!(codes("'\\q'"), vec!["E0003"]);
    // `\'` belongs to characters: a string has no use for it.
    assert_eq!(codes("\"it\\'s\""), vec!["E0003"]);
}

#[test]
fn a_character_holds_exactly_one_character_e0064() {
    assert_eq!(codes("''"), vec!["E0064"]);
    assert_eq!(codes("'ab'"), vec!["E0064"]);
    assert_eq!(codes("var c = 'a\nvar d = 1"), vec!["E0064"]);
    assert_eq!(
        rendered("var s = 'hello'"),
        "error[E0064]: `'hello'` holds 5 characters, but a Char holds one
 --> main.bazz:1:9
  |
1 | var s = 'hello'
  |         ^^^^^^^ single quotes make one Char
  |
  = help: for text, use double quotes: \"hello\"
"
    );
}

#[test]
fn a_character_ends_a_statement() {
    assert_eq!(kinds("'a'\n'b'"), vec![Char, SEMI, Char, SEMI, EndOfFile]);
}

#[test]
fn doc_comments_are_kept_apart_from_the_tokens() {
    let source = "/// Adds two numbers.\n///\n/// - Returns: the sum\nfunction Add() { }\n// not a doc\n//// not one either";
    let (tokens, docs, diagnostics) = lex(source);
    assert!(diagnostics.is_empty());
    assert_eq!(tokens[0].kind, Keyword(crate::token::Keyword::Function));
    assert_eq!(docs.len(), 1);
    assert_eq!(
        docs[0].lines,
        vec!["Adds two numbers.", "", "- Returns: the sum"]
    );
    assert_eq!(docs[0].span.text(source).lines().count(), 3);
}

#[test]
fn a_blank_line_starts_another_doc_comment() {
    let (_, docs, _) = lex("/// one\n\n/// two\nvar x = 1");
    assert_eq!(docs.len(), 2);
}
