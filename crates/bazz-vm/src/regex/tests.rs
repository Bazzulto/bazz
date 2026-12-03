//! Tests for the pattern language, one for each row of spec chapter 18.

use super::*;

fn find(pattern: &str, text: &str) -> Option<Vec<Option<String>>> {
    let regex = Regex::new(pattern, false).expect("a pattern");
    let chars: Vec<char> = text.chars().collect();
    regex.find(&chars, 0).map(|caps| {
        caps.into_iter()
            .map(|group| group.map(|(s, e)| chars[s..e].iter().collect()))
            .collect()
    })
}

fn whole(pattern: &str, text: &str) -> Option<String> {
    find(pattern, text).map(|groups| groups[0].clone().expect("the match"))
}

fn reason(pattern: &str) -> String {
    Regex::new(pattern, false).expect_err("a mistake")
}

#[test]
fn characters_dots_and_escapes() {
    assert_eq!(whole("b.d", "abcd"), Some("bcd".into()));
    assert_eq!(whole("a\\.b", "a.b axb"), Some("a.b".into()));
    assert_eq!(whole(".", "\n"), None);
    assert_eq!(whole("\\n\\t", "\n\t"), Some("\n\t".into()));
    assert_eq!(whole("\\\\", "a\\b"), Some("\\".into()));
}

#[test]
fn classes_and_sets() {
    assert_eq!(whole("\\d+", "ab123c"), Some("123".into()));
    assert_eq!(whole("\\D+", "12ab3"), Some("ab".into()));
    assert_eq!(whole("\\w+", "  hé_1 "), Some("hé_1".into()));
    assert_eq!(whole("\\s+", "a \t\nb"), Some(" \t\n".into()));
    assert_eq!(whole("[abc]+", "xxbcaz"), Some("bca".into()));
    assert_eq!(whole("[a-c]+", "xxbcaz"), Some("bca".into()));
    assert_eq!(whole("[^a-c]+", "abxyc"), Some("xy".into()));
    assert_eq!(whole("[[:alpha:]]+", "12ab3"), Some("ab".into()));
    assert_eq!(whole("[[:digit:][:space:]]+", "a1 2b"), Some("1 2".into()));
    assert_eq!(whole("[\\]]", "a]"), Some("]".into()));
    assert_eq!(whole("[-a]+", "x-a-"), Some("-a-".into()));
    assert_eq!(whole("[a-]+", "x-a-"), Some("-a-".into()));
}

#[test]
fn anchors_and_boundaries() {
    assert_eq!(whole("^a", "ba"), None);
    assert_eq!(whole("a$", "a\n"), None);
    assert_eq!(whole("a$", "ba"), Some("a".into()));
    assert_eq!(find("\\bcat\\b", "concat cat").map(|g| g.len()), Some(1));
    assert_eq!(whole("\\Bat", "cat at"), Some("at".into()));
    assert_eq!(whole("^$", ""), Some("".into()));
}

#[test]
fn greedy_repetition_and_ordered_alternation() {
    assert_eq!(whole("a*", "aaab"), Some("aaa".into()));
    assert_eq!(whole("cat|category", "category"), Some("cat".into()));
    assert_eq!(whole("category|cat", "category"), Some("category".into()));
    assert_eq!(whole("a{2,3}", "aaaa"), Some("aaa".into()));
    assert_eq!(whole("a{2}", "aaaa"), Some("aa".into()));
    assert_eq!(whole("a{2,}", "aaaa"), Some("aaaa".into()));
    assert_eq!(whole("colou?r", "color colour"), Some("color".into()));
    assert_eq!(whole("(a|ab)(c|bcd)", "abcd"), Some("abcd".into()));
}

#[test]
fn groups_remember_their_last_time_and_null_when_absent() {
    assert_eq!(
        find("(a)|(b)", "a"),
        Some(vec![Some("a".into()), Some("a".into()), None])
    );
    assert_eq!(
        find("(a|b)*", "abab"),
        Some(vec![Some("abab".into()), Some("b".into())])
    );
    let date = find("^([0-9]{4})-([0-9]{2})-([0-9]{2})$", "2026-12-03").unwrap();
    assert_eq!(date[1].as_deref(), Some("2026"));
    assert_eq!(date[3].as_deref(), Some("03"));
}

#[test]
fn a_search_is_bounded_in_time() {
    let text = "a".repeat(5000);
    assert_eq!(find("(a*)*b", &text), None);
    assert_eq!(find("(a|aa)+$", &format!("{text}b")), None);
    assert_eq!(find("(x+x+)+y", &"x".repeat(5000)), None);
}

#[test]
fn ignore_case_follows_to_lower() {
    let regex = Regex::new("straße|[a-c]+", true).unwrap();
    let text: Vec<char> = "XABCx".chars().collect();
    assert_eq!(regex.find(&text, 0).unwrap()[0], Some((1, 4)));
    let regex = Regex::new("É", true).unwrap();
    let text: Vec<char> = "é".chars().collect();
    assert!(regex.find(&text, 0).is_some());
}

#[test]
fn matches_go_on_one_character_after_an_empty_match() {
    let regex = Regex::new("a*", false).unwrap();
    let text: Vec<char> = "baac".chars().collect();
    let spans: Vec<_> = regex
        .find_all(&text)
        .into_iter()
        .map(|m| m[0].unwrap())
        .collect();
    assert_eq!(spans, [(0, 0), (1, 3), (3, 3), (4, 4)]);
}

#[test]
fn every_reason_in_the_spec() {
    assert_eq!(reason("(a"), "a ( is not closed");
    assert_eq!(reason("a)"), "a ) closes no group");
    assert_eq!(reason("[a"), "a [ is not closed");
    assert_eq!(reason("*a"), "a `*` has nothing to repeat");
    assert_eq!(reason("(+a)"), "a `+` has nothing to repeat");
    assert_eq!(reason("a|?"), "a `?` has nothing to repeat");
    assert_eq!(reason("a**"), "a `*` has nothing to repeat");
    assert_eq!(reason("a*?"), "a `?` has nothing to repeat");
    assert_eq!(reason("{2}"), "a `{` has nothing to repeat");
    assert_eq!(reason("a{x}"), "a { is not a repetition");
    assert_eq!(reason("a{2"), "a { is not a repetition");
    assert_eq!(reason("a{300}"), "{300} repeats more than 255 times");
    assert_eq!(reason("a{1,256}"), "{1,256} repeats more than 255 times");
    assert_eq!(reason("a{5,2}"), "{5,2} has its larger number first");
    assert_eq!(reason("[z-a]"), "the range z-a goes backwards");
    assert_eq!(reason("[[:word:]]"), "[:word:] is not a class");
    assert_eq!(reason("\\q"), "\\q is not an escape");
    assert_eq!(reason("ab\\"), "a \\ ends the pattern");
    assert_eq!(reason("((((((((((a))))))))))"), "it has more than 9 groups");
}

#[test]
fn the_first_mistake_from_the_left_is_the_one_reported() {
    assert_eq!(reason("a{5,2}("), "{5,2} has its larger number first");
    assert_eq!(reason("\\q)"), "\\q is not an escape");
}

#[test]
fn escape_quotes_every_special_character() {
    assert_eq!(escape("a.b*(c)"), "a\\.b\\*\\(c\\)");
    let text: Vec<char> = "1+1=2".chars().collect();
    let regex = Regex::new(&escape("1+1"), false).unwrap();
    assert_eq!(regex.find(&text, 0).unwrap()[0], Some((0, 3)));
}
