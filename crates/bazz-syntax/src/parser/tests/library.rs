//! Tests for library declaration files (`parse_library`): members with no
//! body and `open` enums, which only the library may write.

use super::*;

fn library_tree(source: &str) -> String {
    let (file, diagnostics) = parse_library(source);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    dump::file(&file, source)
}

#[test]
fn a_library_method_and_constructor_have_no_body() {
    let tree = library_tree(
        "public class Error {\n  public new(message: String)\n  public function Upper() String\n  public static function Parse(text: String) Int throws\n}\n",
    );
    assert!(tree.contains("(function public Upper"), "{tree}");
    assert!(tree.contains("Parse"), "{tree}");
}

#[test]
fn a_body_in_a_library_file_is_an_error() {
    let (_, diagnostics) = parse_library("public class C {\n  public function F() { }\n}\n");
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code, "E0050");
}

#[test]
fn only_the_library_declares_an_open_enum() {
    let tree = library_tree(
        "public open enum FileMode { Open, Create }\npublic enum Side { Left, Right }\n",
    );
    assert!(tree.contains("(open-enum public FileMode"), "{tree}");
    assert!(tree.contains("(enum public Side"), "{tree}");
    assert!(!codes("public open enum FileMode { Open }").is_empty());
}

#[test]
fn a_program_still_needs_method_bodies() {
    assert_eq!(codes("class C {\n  public function F()\n}\n"), ["E0050"]);
}
