//! Tests for phase C, one file per topic in `tests/`. The helpers of
//! `crate::tests` describe programs; `type_of` here reads the side table
//! of expression types.

use crate::tests::run;

/// The type phase C wrote for the first expression of `main.bazz` whose
/// text is exactly `expression`, as Bazz code writes it.
pub(crate) fn type_of(source: &str, expression: &str) -> String {
    let result = run(&[("main.bazz", source)]);
    let start = source
        .find(expression)
        .expect("the expression is in the source");
    let span = bazz_syntax::span::Span::new(start, start + expression.len());
    let program = &result.program;
    let ty = program
        .expression_types
        .get(&(0, span))
        .unwrap_or_else(|| panic!("no type for `{expression}`"));
    program.types.display(*ty, program)
}

mod calls;
mod classes;
mod enums;
mod exceptions;
mod expressions;
mod inference;
mod iteration;
mod library;
mod members;
mod nullable;
mod numbers;
mod overloads;
mod patterns;
mod properties;
mod results;
mod statements;
mod statics;
mod structs;
