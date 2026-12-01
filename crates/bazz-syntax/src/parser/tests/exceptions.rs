//! Tests for exceptions (spec chapter 10): `throw`, `try` with `catch` and
//! `finally`, the `try` expression, and `throws` on functions,
//! constructors, lambdas and function types.

use super::*;

#[test]
fn throw_a_value_or_throw_again() {
    assert_eq!(
        tree("throw new Error(\"no\")"),
        "(throw (new Error (string \"no\")))"
    );
    // Alone, at the end of the line or before `}`, it throws again.
    assert_eq!(
        tree("try {\n} catch (e: Error) {\n  throw\n}"),
        "(try (block) (catch e:Error (block (throw))))"
    );
}

#[test]
fn try_with_catches_and_finally() {
    assert_eq!(
        tree("try {\n  F()\n} catch (e: IndexError) {\n  G()\n} catch (_: Error) {\n} finally {\n  H()\n}"),
        "(try (block (call F)) (catch e:IndexError (block (call G))) (catch _:Error (block)) (finally (block (call H))))"
    );
    assert_eq!(
        tree("try {\n} finally {\n}"),
        "(try (block) (finally (block)))"
    );
}

#[test]
fn catch_and_finally_may_start_their_own_line() {
    assert_eq!(
        tree("try {\n}\ncatch (e: Error) {\n}\nfinally {\n}"),
        "(try (block) (catch e:Error (block)) (finally (block)))"
    );
}

#[test]
fn a_try_needs_a_catch_or_a_finally() {
    assert_eq!(codes("try {\n}\nF()"), ["E0050"]);
    assert_eq!(
        message("try {\n}\nF()"),
        "expected `catch` or `finally`, found end of line"
    );
}

#[test]
fn a_catch_names_its_exception_in_parentheses() {
    assert_eq!(codes("try {\n} catch e: Error {\n}"), ["E0050"]);
    assert_eq!(codes("try {\n} catch (e) {\n}"), ["E0050"]);
}

#[test]
fn the_try_expression_reaches_as_far_right_as_it_can() {
    assert_eq!(
        tree("var q, err = try a / b"),
        "(var (q err) (try (/ a b)))"
    );
    assert_eq!(
        tree("var n = (try Read(path)).OrElse(\"\")"),
        "(var n (call (. (paren (try (call Read path))) OrElse) (string)))"
    );
    // A statement that starts with `try` and no `{` is an expression.
    assert_eq!(tree("_ = try F()"), "(= _ (try (call F)))");
    assert_eq!(tree("try F()"), "(try (call F))");
}

#[test]
fn try_inside_an_operation_needs_parentheses() {
    assert_eq!(codes("var x = 1 + try F()"), ["E0050"]);
    assert!(rendered("var x = 1 + try F()").contains("put it in parentheses: `(try f())`"));
}

#[test]
fn throws_after_the_result_of_a_function() {
    assert_eq!(
        tree("function Read(path: String) String throws {\n}"),
        "(function Read (path:String) String throws (block))"
    );
    assert_eq!(
        tree("function Save() throws {\n}"),
        "(function Save () throws (block))"
    );
    // A function that returns a throwing function, and one that throws
    // and returns a function.
    assert_eq!(
        tree("function F() (Int) throws => Int {\n}"),
        "(function F () (Int) throws => Int (block))"
    );
    assert_eq!(
        tree("function G() (Int) => Int throws {\n}"),
        "(function G () (Int) => Int throws (block))"
    );
}

#[test]
fn throws_in_an_interface_ends_the_line() {
    assert_eq!(
        tree("interface IStore {\n  function Load() String throws\n  function Save() throws\n}"),
        "(interface IStore (function Load () String throws) (function Save () throws))"
    );
}

#[test]
fn throws_on_a_constructor() {
    assert_eq!(
        tree("class File {\n  public new(path: String) throws {\n  }\n}"),
        "(class File (new public (path:String) throws (block)))"
    );
}

#[test]
fn throws_on_a_lambda_and_a_function_type() {
    assert_eq!(
        tree("var f = (p: String) String throws => Read(p)"),
        "(var f (lambda (p:String) String throws (call Read p)))"
    );
    assert_eq!(
        tree("var g = (p: String) throws => Read(p)"),
        "(var g (lambda (p:String) throws (call Read p)))"
    );
    assert_eq!(
        tree("var h: (String) throws => String = g"),
        "(var h:(String) throws => String g)"
    );
}
