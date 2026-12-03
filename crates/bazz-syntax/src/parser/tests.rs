//! Tests for the parser, one file per part of the grammar in `tests/`,
//! with the syntax errors, recovery and golden programs last. This file
//! holds the helpers they share.
//!
//! Most tests compare the tree as an S-expression (see `ast::dump`), so a
//! test reads like the structure it checks: `a + b * c` is `(+ a (* b c))`.

use super::*;
use crate::ast::dump;

/// The tree of `source` as text. Fails if anything was reported.
fn tree(source: &str) -> String {
    let (file, diagnostics) = parse(source);
    assert!(
        diagnostics.is_empty(),
        "unexpected diagnostics for {source:?}:\n{}",
        rendered(source)
    );
    dump::file(&file, source)
}

/// The tree even when there are diagnostics, to check what recovery kept.
fn tree_anyway(source: &str) -> String {
    dump::file(&parse(source).0, source)
}

fn codes(source: &str) -> Vec<&'static str> {
    parse(source)
        .1
        .iter()
        .map(|diagnostic| diagnostic.code)
        .collect()
}

/// Every diagnostic, rendered as the CLI prints it.
fn rendered(source: &str) -> String {
    parse(source)
        .1
        .iter()
        .map(|diagnostic| diagnostic.render("main.bazz", source))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The first diagnostic's headline, for tests about one message.
fn message(source: &str) -> String {
    parse(source)
        .1
        .first()
        .map(|diagnostic| diagnostic.message.clone())
        .unwrap_or_default()
}

mod declarations;
mod docs;
mod exceptions;
mod expressions;
mod library;
mod literals;
mod members;
mod recovery;
mod statements;
mod switch;
mod types;
