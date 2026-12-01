//! Tests for the questions `Program` answers about symbols: built-ins,
//! namespaces, inheritance and members.

use crate::symbols::{SymbolKind, Visibility};
use crate::tests::{resolved, run};

#[test]
fn the_library_namespace_holds_the_built_in_types() {
    let program = run(&[("main.bazz", "")]).program;
    for name in [
        "Object",
        "Int",
        "Float",
        "Bool",
        "String",
        "Error",
        "List",
        "Type",
        "Console",
        "Debug",
        "IndexError",
        "UnsetFieldError",
    ] {
        assert!(program.library.contains_key(name), "{name}");
    }
    for gone in ["Print", "Panic", "ParseInt", "Runtime"] {
        assert!(!program.library.contains_key(gone), "{gone}");
    }
}

#[test]
fn a_member_belongs_to_the_namespace_of_its_class() {
    let result = run(&[(
        "Shapes/Shape.bazz",
        "namespace Shapes\n\nclass Shape {\n  function Area() Float { return 1.0 }\n}\n",
    )]);
    let program = &result.program;
    let area = *program
        .resolutions
        .get(&(0, span_of(&result, "Area")))
        .unwrap();
    let namespace = program.namespace_of(area).unwrap();
    assert_eq!(program.namespace_name(namespace), "Shapes");
    assert_eq!(program.symbol(area).visibility, Visibility::Private);
}

#[test]
fn members_are_found_through_bases_and_interfaces() {
    let result = run(&[(
        "main.bazz",
        "interface INamed {\n  function Name() String\n}\nclass Base {\n  protected size: Int\n}\nclass Derived : Base, INamed {\n  public function Name() String { return \"d\" }\n}\n",
    )]);
    let program = &result.program;
    let derived = resolved(&result, 0, "Derived", 0).unwrap();
    let derived_id = *program.resolutions.get(&derived.site.unwrap()).unwrap();
    let base_id = *program
        .resolutions
        .get(&(0, span_of(&result, "Base")))
        .unwrap();
    assert!(program.derives_from(derived_id, base_id));
    assert!(!program.derives_from(base_id, derived_id));
    let size = program.find_member(derived_id, "size").unwrap();
    assert!(matches!(program.symbol(size).kind, SymbolKind::Field));
    // `Name` is found in Derived itself before its interface.
    let name = program.find_member(derived_id, "Name").unwrap();
    assert_eq!(program.symbol(name).parent, Some(derived_id));
    assert_eq!(program.find_member(derived_id, "Missing"), None);
}

fn span_of(result: &crate::CheckResult, name: &str) -> bazz_syntax::span::Span {
    let start = result.files[0].source.find(name).unwrap();
    bazz_syntax::span::Span::new(start, start + name.len())
}
