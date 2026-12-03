//! Tests for doc comments: which declaration takes each one, its
//! sections, and W0010 for one that documents nothing.

use super::*;

/// The doc of the first item of `source`, which must be a function.
fn function_doc(source: &str) -> Doc {
    let (file, diagnostics) = parse(source);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    match &file.items[0] {
        Item::Function(function) => function.doc.clone().expect("a doc"),
        _ => panic!("not a function"),
    }
}

#[test]
fn a_doc_comment_is_cut_into_sections() {
    let doc = function_doc(
        "/// Divides two numbers.\n///\n/// - Parameter a: the dividend\n/// - Parameter b: the divisor,\n///   never zero\n/// - Returns: the quotient\n///\n/// Remarks: rounds toward zero.\n///\n/// Example:\n/// ```bazz\n/// var q = Divide(7, 2)\n/// ```\nfunction Divide(a: Int, b: Int) Int { return a / b }",
    );
    assert_eq!(doc.summary, "Divides two numbers.");
    let parameters: Vec<(&str, &str)> = doc
        .parameters
        .iter()
        .map(|parameter| (parameter.name.as_str(), parameter.text.as_str()))
        .collect();
    assert_eq!(
        parameters,
        [("a", "the dividend"), ("b", "the divisor,\n  never zero")]
    );
    assert_eq!(doc.returns.as_deref(), Some("the quotient"));
    assert_eq!(doc.remarks.as_deref(), Some("rounds toward zero."));
    assert_eq!(
        doc.example.as_deref(),
        Some("```bazz\nvar q = Divide(7, 2)\n```")
    );
}

#[test]
fn a_doc_comment_lists_what_it_throws() {
    let doc = function_doc(
        "/// Reads a port.\n///\n/// - Throws FormatError: when the text\n///   is not a number\n/// - Throws ConversionError: above 65535\nfunction Port(text: String) Int throws { return Int.Parse(text) }",
    );
    let throws: Vec<(&str, &str)> = doc
        .throws
        .iter()
        .map(|thrown| (thrown.class.as_str(), thrown.text.as_str()))
        .collect();
    assert_eq!(
        throws,
        [
            ("FormatError", "when the text\n  is not a number"),
            ("ConversionError", "above 65535")
        ]
    );
}

#[test]
fn every_kind_of_declaration_takes_its_doc() {
    let source = "/// A shape.\npublic class Shape {\n  /// The label.\n  label: String\n  /// Makes one.\n  public new() { this.label = \"\" }\n  /// The area.\n  public Area: Float { get { return 1.0 } }\n  /// One element.\n  public this[i: Int]: Int { get { return i } }\n  /// A method.\n  public function F() { }\n  /// A constant.\n  const MAX = 1\n}\n/// Colors.\nenum Color {\n  /// The first.\n  Red\n}\n/// Things.\ninterface IThing { }\n/// The top.\nconst TOP = 1";
    let (file, diagnostics) = parse(source);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let Item::Class(class) = &file.items[0] else {
        panic!("a class")
    };
    assert_eq!(
        class.doc.as_ref().map(|doc| doc.summary.as_str()),
        Some("A shape.")
    );
    let member_docs: Vec<Option<&str>> = class
        .members
        .iter()
        .map(|member| {
            let doc = match member {
                Member::Field(field) => &field.doc,
                Member::Constructor(constructor) => &constructor.doc,
                Member::Property(property) => &property.doc,
                Member::Indexer(indexer) => &indexer.doc,
                Member::Method(method) => &method.doc,
                Member::Const(constant) => &constant.doc,
            };
            doc.as_ref().map(|doc| doc.summary.as_str())
        })
        .collect();
    assert_eq!(
        member_docs,
        [
            Some("The label."),
            Some("Makes one."),
            Some("The area."),
            Some("One element."),
            Some("A method."),
            Some("A constant.")
        ]
    );
    let Item::Enum(colors) = &file.items[1] else {
        panic!("an enum")
    };
    assert_eq!(
        colors.values[0]
            .doc
            .as_ref()
            .map(|doc| doc.summary.as_str()),
        Some("The first.")
    );
    assert!(matches!(&file.items[2], Item::Interface(interface) if interface.doc.is_some()));
}

#[test]
fn a_doc_that_documents_nothing_is_w0010() {
    assert_eq!(codes("/// Stray.\nvar x = 1"), ["W0010"]);
    assert_eq!(codes("/// Stray.\n\nfunction F() { }"), ["W0010"]);
    assert_eq!(
        codes("function F() {\n  /// Inside.\n  return\n}"),
        ["W0010"]
    );
    assert_eq!(codes("/// At the end."), ["W0010"]);
    assert_eq!(
        rendered("/// Stray.\n/// Two lines.\nvar x = 1"),
        "warning[W0010]: this doc comment documents nothing
 --> main.bazz:1:1
  |
1 | /// Stray.
  | ^^^^^^^^^^ no declaration follows it
  |
  = help: put it right before a declaration, or write `//` for an ordinary comment
"
    );
}

#[test]
fn a_deprecated_section_keeps_its_version_and_text() {
    let doc = function_doc(
        "/// Shouts.\n/// - Deprecated 1.2: use `Yell`,\n///   which is louder\nfunction Shout() { }",
    );
    let deprecation = doc.deprecated.expect("deprecated");
    assert_eq!(deprecation.since.as_deref(), Some("1.2"));
    assert_eq!(deprecation.text, "use `Yell`,\n  which is louder");
    let doc = function_doc("/// - Deprecated: use `Yell`\nfunction Shout() { }");
    assert_eq!(doc.deprecated.expect("deprecated").since, None);
    let doc = function_doc("/// - Deprecatedness: not a section\nfunction Shout() { }");
    assert_eq!(doc.deprecated, None);
}
