//! Tests for types as written in declarations.

use super::*;

// ----- Types -----

#[test]
fn types() {
    assert_eq!(tree("var xs: List<Int>"), "(var xs:List<Int>)");
    assert_eq!(tree("var m: List<List<Int>>"), "(var m:List<List<Int>>)");
    assert_eq!(tree("var p: (String, Int)"), "(var p:(String, Int))");
    assert_eq!(
        tree("var f: (Int, Int) => Int"),
        "(var f:(Int, Int) => Int)"
    );
    assert_eq!(tree("var g: () => Int"), "(var g:() => Int)");
    assert_eq!(
        tree("var c: Bazzulto.Shapes.Circle"),
        "(var c:Bazzulto.Shapes.Circle)"
    );
}

#[test]
fn nullable_types() {
    assert_eq!(tree("var nick: String? = null"), "(var nick:String? null)");
    assert_eq!(tree("var xs: List<Int?>?"), "(var xs:List<Int?>?)");
    // `?` belongs to the result of a function type.
    let (file, _) = parse("var f: (Int) => Int?");
    let Item::Statement(Statement {
        kind: StatementKind::Var { ty: Some(ty), .. },
        ..
    }) = &file.items[0]
    else {
        panic!("expected a var");
    };
    let TypeKind::Function { result, .. } = &ty.kind else {
        panic!("expected a function type");
    };
    assert!(matches!(result.kind, TypeKind::Nullable(_)));
}

#[test]
fn parentheses_group_one_type() {
    assert_eq!(tree("var n: (Int) = 1"), "(var n:Int 1)");
    assert_eq!(
        tree("var f: ((Int) => Int)? = null"),
        "(var f:((Int) => Int)? null)"
    );
    assert_eq!(
        tree("var fs: List<((Int) => Int)>"),
        "(var fs:List<(Int) => Int>)"
    );
}

#[test]
fn a_trailing_comma_in_a_type_is_an_error() {
    for source in [
        "var m: Pair<String, Int,>",
        "var p: (String, Int,)",
        "var f: (Int, Int,) => Int",
        "var t: (Int,) = x",
    ] {
        assert_eq!(codes(source), vec!["E0050"], "{source}");
    }
}

#[test]
fn greater_equal_is_one_token_after_type_arguments() {
    // The lexer takes the longest operator, as in C#: `>=`, not `>` `=`.
    assert_eq!(
        rendered("var xs: List<Int>=x"),
        "\
error[E0050]: expected `,` or `>`, found `>=`
 --> main.bazz:1:17
  |
1 | var xs: List<Int>=x
  |                 ^^ expected `,` or `>`
  |
  = help: `>=` is read as one operator here; put a space between `>` and `=`
"
    );
}
