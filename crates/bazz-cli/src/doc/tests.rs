//! Tests for `bazz doc`: the pages of a small sample match the snapshot in
//! tests/doc/expected/, and every example of the library compiles.
//!
//! To accept a change of the pages on purpose, run the tests with
//! `BAZZ_BLESS=1`: the snapshot is written again, and `git diff` shows
//! what changed.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::*;

fn doc_folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/doc")
}

/// The sample program in tests/doc/input/, parsed, with its paths from
/// that folder.
fn sample() -> Vec<(String, String, ast::File)> {
    let input = doc_folder().join("input");
    let mut paths = vec!["main.bazz".to_string(), "Shapes/Shape.bazz".to_string()];
    paths.sort();
    paths
        .into_iter()
        .map(|path| {
            let source = fs::read_to_string(input.join(&path)).expect("a sample file");
            let (file, diagnostics) = parse(&source);
            assert!(diagnostics.is_empty(), "{diagnostics:?}");
            (path, source, file)
        })
        .collect()
}

/// The pages of the sample, and the library's page of `Range`.
fn snapshot_pages() -> BTreeMap<String, String> {
    let owned = sample();
    let files: Vec<Documented> = owned
        .iter()
        .map(|(path, source, file)| Documented { path, source, file })
        .collect();
    let mut pages = pages(&files);
    let library: Vec<Documented> = bazz_check::library::all_files()
        .map(|file| Documented {
            path: file.path,
            source: file.source,
            file: &file.file,
        })
        .collect();
    let range = pages_of_library(&library, "bazzulto/range.md");
    pages.insert("bazzulto/range.md".to_string(), range);
    pages
}

fn pages_of_library(library: &[Documented], path: &str) -> String {
    pages(library)
        .remove(path)
        .expect("the library has the page")
}

#[test]
fn the_pages_match_the_snapshot() {
    let expected_folder = doc_folder().join("expected");
    let pages = snapshot_pages();
    if std::env::var_os("BAZZ_BLESS").is_some() {
        let _ = fs::remove_dir_all(&expected_folder);
        for (path, text) in &pages {
            let target = expected_folder.join(path);
            fs::create_dir_all(target.parent().expect("a folder")).expect("a folder");
            fs::write(target, text).expect("written");
        }
    }
    for (path, text) in &pages {
        let expected = fs::read_to_string(expected_folder.join(path))
            .unwrap_or_else(|_| panic!("no snapshot for {path}; run with BAZZ_BLESS=1"));
        assert_eq!(
            text, &expected,
            "the page {path} changed; run with BAZZ_BLESS=1 to accept it"
        );
    }
}

#[test]
fn the_pages_are_the_same_every_time() {
    assert_eq!(snapshot_pages(), snapshot_pages());
}

#[test]
fn every_library_example_compiles() {
    let library: Vec<Documented> = bazz_check::library::all_files()
        .map(|file| Documented {
            path: file.path,
            source: file.source,
            file: &file.file,
        })
        .collect();
    let failures = check_examples(&library, &[]);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_broken_example_is_reported() {
    let source = "/// Doubles.\n///\n/// Example:\n/// ```bazz\n/// var x: Int = \"no\"\n/// ```\nfunction Double(x: Int) Int { return x * 2 }\n";
    let (file, _) = parse(source);
    let files = [Documented {
        path: "main.bazz",
        source,
        file: &file,
    }];
    let failures = check_examples(&files, &[]);
    assert_eq!(failures.len(), 1);
    assert!(failures[0].contains("E0043"), "{}", failures[0]);
}

#[test]
fn a_program_example_sees_the_program_namespaces() {
    let owned = sample();
    let files: Vec<Documented> = owned
        .iter()
        .map(|(path, source, file)| Documented { path, source, file })
        .collect();
    assert_eq!(check_examples(&files, &owned), Vec::<String>::new());
}

#[test]
fn links_are_relative_between_pages() {
    assert_eq!(
        relative("bazzulto/string.md", "bazzulto/list.md"),
        "./list.md"
    );
    assert_eq!(
        relative("index.md", "shapes/circle.md"),
        "./shapes/circle.md"
    );
    assert_eq!(
        relative("bazzulto/collections/dictionary.md", "bazzulto/string.md"),
        "../string.md"
    );
    assert_eq!(relative("shapes/circle.md", "point.md"), "../point.md");
}

#[test]
fn a_deprecated_library_member_is_marked_on_its_page() {
    let source = "namespace Bazzulto\n\n/// A thing.\npublic class Thing {\n  /// Old way.\n  ///\n  /// - Deprecated 0.1: use `Fresh`\n  public function Stale() Int\n}\n";
    let (file, diagnostics) = bazz_syntax::parser::parse_library(source);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let files = [Documented {
        path: "Bazzulto/Thing.bazz",
        source,
        file: &file,
    }];
    let page = pages(&files).remove("bazzulto/thing.md").expect("a page");
    assert!(
        page.contains("**Deprecated since 0.1:** use `Fresh`"),
        "{page}"
    );
}
