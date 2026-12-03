//! Helpers for the unit tests: folders of files made on the fly.

use std::fs;
use std::path::PathBuf;

/// A fresh folder for the test `name`, holding `files`, each a path from
/// the folder and its text. A folder of a previous run is removed first.
pub fn tree(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = std::env::temp_dir()
        .join("bazz-project-tests")
        .join(format!("{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for (path, text) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    fs::create_dir_all(&root).unwrap();
    root
}

pub fn exe(name: &str, references: &[&str]) -> String {
    project(name, "exe", references)
}

pub fn library(name: &str, references: &[&str]) -> String {
    project(name, "library", references)
}

fn project(name: &str, kind: &str, references: &[&str]) -> String {
    let references: Vec<String> = references.iter().map(|r| format!("\"{r}\"")).collect();
    format!(
        "name = \"{name}\"\nversion = \"1.0.0\"\nkind = \"{kind}\"\nreferences = [{}]\n",
        references.join(", ")
    )
}
