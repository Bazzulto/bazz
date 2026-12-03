//! Tests for the type table: interning gives one id per distinct type,
//! and `display` writes a type the way Bazz code does.

use super::*;
use crate::tests::run;

#[test]
fn the_same_type_gets_the_same_id() {
    let mut table = TypeTable::default();
    let int = table.intern(Type::Int);
    let first = table.intern(Type::List(int));
    let second = table.intern(Type::List(int));
    assert_eq!(first, second);
    assert_ne!(first, int);
    assert_eq!(table.get(first), &Type::List(int));
}

#[test]
fn types_display_as_they_are_written() {
    let program = run(&[("main.bazz", "")]).program;
    let mut table = TypeTable::default();
    let int = table.intern(Type::Int);
    let string = table.intern(Type::String);
    let error = table.intern(Type::Error);
    let cases = [
        (Type::List(int), "List<Int>"),
        (Type::Nullable(string), "String?"),
        (Type::Tuple(vec![int, error]), "(Int, Error)"),
        (
            Type::Function {
                parameters: vec![int, int],
                result: int,
                throws: false,
            },
            "(Int, Int) => Int",
        ),
        (
            Type::Function {
                parameters: vec![string],
                result: int,
                throws: true,
            },
            "(String) throws => Int",
        ),
        (Type::BuiltinError(BuiltinError::Index), "IndexError"),
        (
            Type::Anonymous(vec![("name".into(), string), ("age".into(), int)]),
            "{ name: String, age: Int }",
        ),
        (Type::Type, "Type"),
        (Type::Unknown, "unknown"),
    ];
    for (ty, expected) in cases {
        let id = table.intern(ty);
        assert_eq!(table.display(id, &program), expected);
    }
}

#[test]
fn a_result_shows_its_error_without_the_question_mark() {
    let program = run(&[("main.bazz", "")]).program;
    let mut table = TypeTable::default();
    let int = table.intern(Type::Int);
    let string = table.intern(Type::String);
    let pair = table.result(vec![int]);
    let triple = table.result(vec![int, string]);
    let alone = table.result(Vec::new());
    assert_eq!(table.display(pair, &program), "(Int, Error)");
    assert_eq!(table.display(triple, &program), "(Int, String, Error)");
    assert_eq!(table.display(alone, &program), "Error?");
    // A tuple you write is ordinary data, not a result.
    let error = table.intern(Type::Error);
    let maybe_error = table.nullable(error);
    let written = table.intern(Type::Tuple(vec![int, maybe_error]));
    assert!(table.is_result(pair) && !table.is_result(written));
    assert_eq!(table.display(written, &program), "(Int, Error?)");
}

#[test]
fn a_nullable_function_keeps_its_parentheses() {
    let program = run(&[("main.bazz", "")]).program;
    let mut table = TypeTable::default();
    let int = table.intern(Type::Int);
    let function = table.intern(Type::Function {
        parameters: vec![int],
        result: int,
        throws: false,
    });
    let nullable = table.intern(Type::Nullable(function));
    assert_eq!(table.display(nullable, &program), "((Int) => Int)?");
}

#[test]
fn written_types_are_lowered_with_their_classes() {
    let result = run(&[(
        "main.bazz",
        "class Box<T> {\n  value: T\n  items: List<Box<Int>>?\n}\n",
    )]);
    let program = &result.program;
    let mut written: Vec<String> = program
        .written_types
        .iter()
        .filter(|((file, _), _)| *file == 0)
        .map(|(_, &id)| program.types.display(id, program))
        .collect();
    written.sort();
    assert_eq!(
        written,
        ["Box<Int>", "Int", "List<Box<Int>>", "List<Box<Int>>?", "T"]
    );
}
