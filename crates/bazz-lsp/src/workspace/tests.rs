//! Which files `analyze` puts in the program of a document.

use std::collections::HashMap;
use std::fs;

use lsp_types::Url;

use super::analyze;

fn folder(name: &str) -> std::path::PathBuf {
    let folder = std::env::temp_dir()
        .join("bazz-lsp-unit")
        .join(format!("{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    fs::canonicalize(&folder).unwrap()
}

#[test]
fn a_file_with_no_main_beside_it_is_a_program_of_its_own() {
    let folder = folder("single");
    let file = folder.join("hello.bazz");
    fs::write(folder.join("other.bazz"), "var unrelated = 1\n").unwrap();
    let uri = Url::from_file_path(&file).unwrap();
    let documents = HashMap::from([(uri.clone(), "Console.WriteLine(1)\n".to_string())]);
    let analysis = analyze(&uri, &documents).unwrap();
    assert_eq!(analysis.user_files, 1);
    assert_eq!(analysis.doc_file, 0);
    assert!(!analysis.result.has_errors());
}

#[test]
fn a_folder_with_a_main_is_checked_together() {
    let folder = folder("folder");
    fs::write(folder.join("main.bazz"), "Console.WriteLine(Twice(2))\n").unwrap();
    fs::write(
        folder.join("Twice.bazz"),
        "function Twice(n: Int) Int {\n  return n * 2\n}\n",
    )
    .unwrap();
    let uri = Url::from_file_path(folder.join("main.bazz")).unwrap();
    let documents = HashMap::from([(uri.clone(), "Console.WriteLine(Twice(2))\n".to_string())]);
    let analysis = analyze(&uri, &documents).unwrap();
    assert_eq!(analysis.user_files, 2);
    assert_eq!(analysis.uris[analysis.doc_file].as_ref(), Some(&uri));
}

#[test]
fn an_unsaved_text_wins_over_the_disk() {
    let folder = folder("unsaved");
    fs::write(folder.join("main.bazz"), "var saved = 1\n").unwrap();
    let uri = Url::from_file_path(folder.join("main.bazz")).unwrap();
    let documents = HashMap::from([(uri.clone(), "var typed = 2\n".to_string())]);
    let analysis = analyze(&uri, &documents).unwrap();
    assert_eq!(analysis.source(analysis.doc_file), "var typed = 2\n");
}
