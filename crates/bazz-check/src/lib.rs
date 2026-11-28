//! The checker: finds mistakes in a parsed program before it runs.
//!
//! Nothing is here yet. It starts once bazz-syntax can parse a file.
//!
//! The checker reads the syntax tree from bazz-syntax and answers questions
//! the parser cannot: does this name exist, is this an Int or a String, is
//! this Error used, is this variable assigned before it is read? Each "no"
//! becomes a `Diagnostic` with a code from the table in STYLE.md.
//!
//! The checks it will own, in the order they are planned:
//!
//! 1. Names: undefined names (E0010), scopes, imports and visibility
//!    (spec/11-namespaces-and-visibility.md).
//! 2. Types: local inference and mismatches (spec/03-types.md).
//! 3. Flow: read before assigned (E0013), missing return.
//! 4. Errors as values: discarded Errors (E0012), `.Try()` placement (E0015)
//!    (spec/09-errors.md).
//! 5. Classes: readonly (E0014), abstract and override, interfaces,
//!    constructors (spec/06-classes.md).
//!
//! TODO(check): start with step 1 once `bazz_syntax::parser` exists.
