//! The pieces of the pattern language, the dot rule, `**`, and the time
//! bound.

use super::Pattern;

fn yes(pattern: &str, path: &str) {
    assert!(Pattern::new(pattern).matches(path), "{pattern} on {path}");
}

fn no(pattern: &str, path: &str) {
    assert!(!Pattern::new(pattern).matches(path), "{pattern} on {path}");
}

#[test]
fn the_pieces_match_what_the_spec_says() {
    yes("*.bazz", "main.bazz");
    no("*.bazz", "src/main.bazz");
    yes("a?c", "abc");
    no("a?c", "ac");
    yes("[a-c]x", "bx");
    no("[a-c]x", "dx");
    yes("[!a-c]?", "dx");
    yes("[^a-c]?", "dx");
    yes("[]a]", "]");
    yes("[-a]", "-");
    yes("\\*", "*");
    no("\\*", "a");
    no("[z-a]", "m");
    yes("[abc", "[abc");
    yes("a\\", "a\\");
    yes("src//*.md/", "src/a.md");
    yes("/etc/*", "/etc/hosts");
    no("/etc/*", "etc/hosts");
    yes("é?", "éa");
}

#[test]
fn hidden_names_need_a_dot_of_their_own() {
    no("*", ".profile");
    no("?profile", ".profile");
    no("[.]profile", ".profile");
    yes(".*", ".profile");
    yes(".pro*", ".profile");
    yes("\\.profile", ".profile");
}

#[test]
fn double_star_crosses_parts() {
    yes("**/*.bazz", "a/b/c.bazz");
    yes("**/*.bazz", "c.bazz");
    yes("src/**/*.bazz", "src/a.bazz");
    yes("src/**/*.bazz", "src/x/y/a.bazz");
    no("src/**", "src");
    yes("src/**", "src/a");
    yes("src/**", "src/a/b");
    no("**/*.bazz", ".git/a.bazz");
    no("a**b/c", "axx/yyb/c");
    yes("a**b/c", "axxb/c");
}

#[test]
fn a_pattern_with_many_stars_takes_polynomial_time() {
    let name = "a".repeat(5000);
    no("*a*a*a*a*a*a*a*a*b", &name);
    no("**/*a*a*a*a*a*a*b/**/**/x", &format!("{name}/{name}"));
}
