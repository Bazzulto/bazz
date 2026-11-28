//! Tests for `check` as a whole: programs of several files, through every
//! phase, one file per topic in `tests/`. This file also holds the helpers
//! the tests of every module share.
//!
//! A program is written as a list of `(path, source)` pairs, so a test
//! reads like the folder it stands for.

use crate::symbols::Symbol;
use crate::{check, CheckResult, SourceFile};

pub(crate) fn run(files: &[(&str, &str)]) -> CheckResult {
    let files: Vec<SourceFile> = files
        .iter()
        .map(|&(path, source)| SourceFile {
            path: path.to_string(),
            source: source.to_string(),
        })
        .collect();
    check(&files)
}

/// The code of every diagnostic, in the order they are printed.
pub(crate) fn codes(files: &[(&str, &str)]) -> Vec<&'static str> {
    run(files)
        .diagnostics
        .iter()
        .map(|found| found.diagnostic.code)
        .collect()
}

/// The codes for a program that is only `main.bazz`.
pub(crate) fn script_codes(source: &str) -> Vec<&'static str> {
    codes(&[("main.bazz", source)])
}

/// Every diagnostic, rendered as the command line prints it.
pub(crate) fn rendered(files: &[(&str, &str)]) -> String {
    let result = run(files);
    result
        .diagnostics
        .iter()
        .map(|found| {
            let file = &result.files[found.file];
            found.diagnostic.render(&file.path, &file.source)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The headline of every diagnostic, for tests about what a message says.
pub(crate) fn messages(files: &[(&str, &str)]) -> Vec<String> {
    run(files)
        .diagnostics
        .iter()
        .map(|found| found.diagnostic.message.clone())
        .collect()
}

/// The symbol the `occurrence`-th `name` (from 0) of file `file` resolves
/// to. A name is found as text, so pick names that do not occur inside
/// other words of the source.
pub(crate) fn resolved<'r>(
    result: &'r CheckResult,
    file: usize,
    name: &str,
    occurrence: usize,
) -> Option<&'r Symbol> {
    let source = &result.files[file].source;
    let (start, _) = source.match_indices(name).nth(occurrence)?;
    let span = bazz_syntax::span::Span::new(start, start + name.len());
    let symbol = *result.program.resolutions.get(&(file, span))?;
    Some(result.program.symbol(symbol))
}

/// Where a symbol is declared, as (file path, line). It tells apart two
/// declarations with the same name.
pub(crate) fn declared_on(result: &CheckResult, symbol: &Symbol) -> (String, usize) {
    let (file, span) = symbol.site.expect("a declared symbol");
    let source = &result.files[file].source;
    (
        result.files[file].path.clone(),
        span.start_position(source).line,
    )
}

mod programs;
