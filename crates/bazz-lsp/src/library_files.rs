//! The library's declaration files as real files, so "go to definition"
//! on `String.Upper` has somewhere to go.
//!
//! Entry point: `uri_of`. The text of `library/Bazzulto/*.bazz` is compiled
//! into `bazz` (`bazz_check::library`), so it is not on disk. The first
//! time an editor needs one, the whole set is written to a folder of the
//! system's temporary folder named after the version, and the editor opens
//! the file there. The files are only for reading: nothing checks them.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use bazz_check::library::{PROGRAM_SOURCES, SOURCES};
use lsp_types::Url;

fn root() -> Option<&'static Path> {
    static ROOT: OnceLock<Option<PathBuf>> = OnceLock::new();
    ROOT.get_or_init(|| {
        let root = std::env::temp_dir()
            .join(concat!("bazz-lsp-", env!("CARGO_PKG_VERSION")))
            .join("library");
        for (path, source) in SOURCES.iter().chain(PROGRAM_SOURCES) {
            let file = root.join(path);
            fs::create_dir_all(file.parent()?).ok()?;
            fs::write(&file, source).ok()?;
        }
        fs::canonicalize(&root).ok()
    })
    .as_deref()
}

/// The URI of a library file, by its path in `library/`: `Bazzulto/String.bazz`.
pub fn uri_of(path: &str) -> Option<Url> {
    Url::from_file_path(root()?.join(path)).ok()
}

/// Is `uri` one of the files written by `uri_of`?
pub fn is_library(uri: &Url) -> bool {
    let Ok(path) = uri.to_file_path() else {
        return false;
    };
    let canonical = fs::canonicalize(&path).unwrap_or(path);
    root().is_some_and(|root| canonical.starts_with(root))
}
