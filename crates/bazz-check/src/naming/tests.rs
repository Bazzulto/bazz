//! Tests for the naming rule: spelling names in each case, acronyms as in
//! C#, and W0006 for every kind of declared name.

use super::*;
use crate::tests::{rendered, script_codes};

#[test]
fn names_are_spelled_in_each_case() {
    let cases = [
        ("parse_port", Case::Pascal, "ParsePort"),
        ("ParsePort", Case::Pascal, "ParsePort"),
        ("MAX", Case::Pascal, "Max"),
        ("Name", Case::Camel, "name"),
        ("odd_squares", Case::Camel, "oddSquares"),
        ("maxSize", Case::Upper, "MAX_SIZE"),
        ("MAX_SIZE", Case::Upper, "MAX_SIZE"),
        ("Vector3D", Case::Pascal, "Vector3D"),
        ("TKey", Case::Pascal, "TKey"),
    ];
    for (name, case, expected) in cases {
        assert_eq!(spelled(name, case), expected, "{name} in {case:?}");
    }
}

#[test]
fn acronyms_follow_csharp() {
    // Three letters or more: written as a word.
    assert_eq!(spelled("HTTPServer", Case::Pascal), "HttpServer");
    assert_eq!(spelled("XMLParser", Case::Pascal), "XmlParser");
    assert_eq!(spelled("HttpServer", Case::Pascal), "HttpServer");
    assert_eq!(spelled("parseHTTP", Case::Camel), "parseHttp");
    // Two letters: kept in capitals, except at the start of a camelCase name.
    assert_eq!(spelled("IOStream", Case::Pascal), "IOStream");
    assert_eq!(spelled("UIView", Case::Pascal), "UIView");
    assert_eq!(spelled("IOStream", Case::Camel), "ioStream");
    assert_eq!(spelled("ID", Case::Pascal), "ID");
}

#[test]
fn a_name_off_the_rule_reads_like_the_registry_example() {
    assert_eq!(
        rendered(&[("main.bazz", "function parse_port(text: String) { }\n")]),
        "\
warning[W0006]: the function `parse_port` does not follow the naming rule
 --> main.bazz:1:10
  |
1 | function parse_port(text: String) { }
  |          ^^^^^^^^^^ functions use PascalCase
  |
  = help: rename it to `ParsePort`
"
    );
}

#[test]
fn every_kind_of_name_is_checked() {
    let cases = [
        "class point { }",
        "interface shape { }",
        "class Box {\n  function area() { }\n}",
        "class Box {\n  Label: String\n}",
        "class Box {\n  const max = 1\n}",
        "class Box<t> { }",
        "function F<t>() { }",
        "function F(Text: String) { }",
        "function F() {\n  var Total = 0\n}",
        "function F() {\n  const max = 1\n}",
        "var Total = 0",
        "const max = 1",
        "var p = new { Name = 1 }",
        "var f = (X: Int) => X",
        "for I in 0..3 { }",
        "interface IShape {\n  function area() Float\n}",
        "class HTTPServer { }",
        "class Config {\n  static readonly defaultPath: String = \"/\"\n}",
        "interface Shape { }",
        "struct point { }",
        "enum color { Red }",
        "enum Color { red }",
        "class Box {\n  count: Int { get; }\n}",
    ];
    for source in cases {
        assert_eq!(script_codes(&format!("{source}\n")), ["W0006"], "{source}");
    }
}

#[test]
fn an_interface_is_i_and_a_pascal_case_name() {
    for (name, expected) in [
        ("Comparable", "IComparable"),
        ("Iterable", "IIterable"),
        ("IcomparAble", "IIcomparAble"),
        ("Ishape", "IIshape"),
    ] {
        assert_eq!(spelled(name, Case::Interface), expected, "{name}");
    }
    for name in ["IComparable", "IOStream", "IShape"] {
        assert_eq!(spelled(name, Case::Interface), name);
    }
    assert_eq!(
        rendered(&[("main.bazz", "interface Describable { }\n")]),
        "\
warning[W0006]: the interface `Describable` does not follow the naming rule
 --> main.bazz:1:11
  |
1 | interface Describable { }
  |           ^^^^^^^^^^^ interfaces are `I` followed by a PascalCase name
  |
  = help: rename it to `IDescribable`
"
    );
}

#[test]
fn names_that_follow_the_rule_get_no_warning() {
    let source = "class HttpServer<TKey> {
  public static readonly DEFAULT_PATH: String = \"/\"
  readonly cache: Int = 0
  const MAX_SIZE = 10
  label: String
  function ReadIO(ioStream: Int) { }
}
var _, x2 = (1, 2)
var p = new { name = 1 }
";
    assert_eq!(script_codes(source), [] as [&str; 0]);
}

#[test]
fn namespace_segments_use_pascal_case() {
    let files = [("Shapes/Circle.bazz", "namespace bazzulto.Shapes\n")];
    assert_eq!(
        crate::tests::messages(&files),
        ["the namespace segment `bazzulto` does not follow the naming rule"]
    );
}
