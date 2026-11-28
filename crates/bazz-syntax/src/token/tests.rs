//! Tests for `token.rs`.

use super::*;

#[test]
fn every_keyword_round_trips() {
    for (keyword, spelling) in Keyword::ALL {
        assert_eq!(Keyword::from_identifier(spelling), Some(keyword));
        assert_eq!(keyword.as_str(), spelling);
    }
}

#[test]
fn names_and_contextual_keywords_are_not_keywords() {
    for word in ["variable", "Var", "as", "where", "dynamic", "Console"] {
        assert_eq!(Keyword::from_identifier(word), None, "{word}");
    }
}
