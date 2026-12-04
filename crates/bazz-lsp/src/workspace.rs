//! From an open document to a checked program: which files belong to it,
//! and the checker's answer for them.
//!
//! Entry point: `analyze`. It finds the program a document belongs to the
//! way `bazz check` does, and reads the texts the editor holds open before
//! the disk, so a change you have not saved is already checked.
//!
//! A document belongs to:
//!
//! 1. the project or solution found by going up from its folder (the
//!    nearest `.bazzproj` or `.bazzsln`, then the project whose sources
//!    hold the file): the same files `bazz check` reads, with the
//!    projects it references (spec chapter 21);
//! 2. else, when its folder has a `main.bazz`, the folder: every `.bazz`
//!    file under it, as `bazz check folder/` does;
//! 3. else the file alone, as `bazz check file.bazz` does, which reads it
//!    as `main.bazz`.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use bazz_check::{check, CheckResult, SourceFile, MAIN};
use bazz_project::{check_with, find_in_folder, load};
use lsp_types::Url;

/// The texts of the open documents, by URI.
pub type Documents = HashMap<Url, String>;

/// A checked program and where its files are.
pub struct Analysis {
    pub result: CheckResult,
    /// The URI of each file of `result.files`; `None` for the library's
    /// own declaration files, which are not on disk.
    pub uris: Vec<Option<Url>>,
    /// How many files are the program's: the library's come after them.
    pub user_files: usize,
    /// The file of the document that was asked about.
    pub doc_file: usize,
}

impl Analysis {
    pub fn source(&self, file: usize) -> &str {
        &self.result.files[file].source
    }
}

/// Checks the program of `doc`. `Err` says why its project could not be
/// read; the caller logs it and has no analysis for the document.
pub fn analyze(doc: &Url, documents: &Documents) -> Result<Analysis, String> {
    let Some(text) = documents.get(doc) else {
        return Err(format!("{doc} is not open"));
    };
    let overlay: HashMap<PathBuf, String> = documents
        .iter()
        .filter_map(|(uri, text)| Some((canonical(&uri.to_file_path().ok()?), text.clone())))
        .collect();
    if let Some(path) = doc.to_file_path().ok().map(|path| canonical(&path)) {
        if let Some(analysis) = project_of(doc, &path, &overlay)? {
            return Ok(analysis);
        }
        if let Some(analysis) = folder_of(doc, &path, &overlay) {
            return Ok(analysis);
        }
    }
    let result = check(&[SourceFile {
        path: MAIN.to_string(),
        source: text.clone(),
    }]);
    Ok(Analysis {
        result,
        uris: vec![Some(doc.clone())],
        user_files: 1,
        doc_file: 0,
    })
}

fn canonical(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn project_of(
    doc: &Url,
    path: &Path,
    overlay: &HashMap<PathBuf, String>,
) -> Result<Option<Analysis>, String> {
    for folder in path.parent().into_iter().flat_map(Path::ancestors) {
        let Ok(file) = find_in_folder(folder) else {
            continue;
        };
        let file = canonical(&folder.join(file.file_name().unwrap_or_default()));
        let build = load(&file).map_err(|messages| messages.join("\n"))?;
        let owner = build
            .projects
            .iter()
            .enumerate()
            .filter(|(_, project)| {
                let sources = canonical(&project.sources);
                path.starts_with(&sources)
                    && !project
                        .exclude
                        .iter()
                        .any(|excluded| path.starts_with(canonical(excluded)))
            })
            .max_by_key(|(_, project)| canonical(&project.sources).components().count());
        let Some((id, _)) = owner else {
            continue;
        };
        let checked = check_with(&build, id, &|file| overlay.get(&canonical(file)).cloned())?;
        let user_files = checked.program.paths.len();
        let mut uris: Vec<Option<Url>> = checked
            .program
            .paths
            .iter()
            .map(|file| Url::from_file_path(canonical(file)).ok())
            .collect();
        let doc_file = checked
            .program
            .paths
            .iter()
            .position(|file| canonical(file) == path)
            .unwrap_or(0);
        if let Some(slot) = uris.get_mut(doc_file) {
            *slot = Some(doc.clone());
        }
        uris.resize(checked.result.files.len(), None);
        return Ok(Some(Analysis {
            result: checked.result,
            uris,
            user_files,
            doc_file,
        }));
    }
    Ok(None)
}

fn folder_of(doc: &Url, path: &Path, overlay: &HashMap<PathBuf, String>) -> Option<Analysis> {
    let folder = path.parent()?;
    if !folder.join(MAIN).is_file() {
        return None;
    }
    let mut found = Vec::new();
    find_bazz_files(folder, &mut found);
    found.sort();
    let mut files = Vec::new();
    let mut uris = Vec::new();
    for file in &found {
        let source = match overlay.get(&canonical(file)) {
            Some(text) => text.clone(),
            None => fs::read_to_string(file).ok()?,
        };
        let relative = file.strip_prefix(folder).ok()?;
        let parts: Vec<String> = relative
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect();
        files.push(SourceFile {
            path: parts.join("/"),
            source,
        });
        uris.push(Url::from_file_path(file).ok());
    }
    let doc_file = found.iter().position(|file| canonical(file) == path)?;
    uris[doc_file] = Some(doc.clone());
    let user_files = files.len();
    let result = check(&files);
    uris.resize(result.files.len(), None);
    Some(Analysis {
        result,
        uris,
        user_files,
        doc_file,
    })
}

fn find_bazz_files(folder: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = canonical(&entry.path());
        if path.is_dir() {
            find_bazz_files(&path, found);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "bazz")
        {
            found.push(path);
        }
    }
}

#[cfg(test)]
mod tests;
