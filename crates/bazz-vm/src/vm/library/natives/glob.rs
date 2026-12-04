//! The natives of `Path.Match` and `Directory.Glob` (spec chapter 25).
//!
//! The matcher is `crate::glob`; this file walks the file system with it.
//! Only a part with a wildcard makes the walk list a directory: a name is
//! looked up directly, so `src/main.bazz` costs two calls, not a listing.

use std::fs;
use std::io::ErrorKind;

use bazz_syntax::span::Span;

use super::io::text;
use super::{Native, NativeCall};
use crate::glob::{Part, Pattern};
use crate::value::Value;
use crate::vm::{Machine, Reply, Run};

pub(super) fn bind(bind: &mut dyn FnMut(String, Native)) {
    bind("Path.Match".into(), path_match);
    bind("Directory.Glob".into(), glob);
}

fn path_match(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let pattern = text(machine, call.arguments[0]);
    let path = text(machine, call.arguments[1]);
    Ok(Value::Bool(Pattern::new(&pattern).matches(&path)).into())
}

/// One entry of a directory.
struct Entry {
    name: String,
    /// A directory, or a link to one.
    directory: bool,
    /// A directory that is not a link: the only kind `**` goes into.
    real_directory: bool,
}

/// `base` and a name joined with `/`; an empty base is the current
/// directory, which the results do not name.
fn join(base: &str, name: &str) -> String {
    match base {
        "" => name.to_string(),
        _ if base.ends_with('/') => format!("{base}{name}"),
        _ => format!("{base}/{name}"),
    }
}

fn on_disk(path: &str) -> &str {
    if path.is_empty() {
        "."
    } else {
        path
    }
}

/// The entries of `base`; `None` when it is not a directory, or not there:
/// not a failure. Any other failure throws.
fn entries(machine: &mut Machine, base: &str, at: Span) -> Run<Option<Vec<Entry>>> {
    let listing = match fs::read_dir(on_disk(base)) {
        Ok(listing) => listing,
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(None)
        }
        Err(error) => return machine.fail(&error, on_disk(base), at),
    };
    let mut found = Vec::new();
    for entry in listing {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => return machine.fail(&error, on_disk(base), at),
        };
        let link = entry.file_type().is_ok_and(|kind| kind.is_symlink());
        let real_directory = entry.file_type().is_ok_and(|kind| kind.is_dir());
        found.push(Entry {
            name: entry.file_name().to_string_lossy().into_owned(),
            directory: real_directory
                || (link && fs::metadata(entry.path()).is_ok_and(|m| m.is_dir())),
            real_directory,
        });
    }
    Ok(Some(found))
}

fn walk(
    machine: &mut Machine,
    found: &mut Vec<String>,
    base: &str,
    parts: &[Part],
    at: Span,
) -> Run<()> {
    let Some(part) = parts.first() else {
        return Ok(());
    };
    let rest = &parts[1..];
    if part.double_star {
        if !rest.is_empty() {
            walk(machine, found, base, rest, at)?;
        }
        let Some(listing) = entries(machine, base, at)? else {
            return Ok(());
        };
        for entry in listing.iter().filter(|entry| !entry.name.starts_with('.')) {
            let path = join(base, &entry.name);
            if rest.is_empty() {
                found.push(path.clone());
            }
            if entry.real_directory {
                walk(machine, found, &path, parts, at)?;
            }
        }
        return Ok(());
    }
    if !part.has_wildcard() {
        let path = join(base, &part.name());
        if rest.is_empty() {
            if fs::symlink_metadata(on_disk(&path)).is_ok() {
                found.push(path);
            }
        } else if fs::metadata(on_disk(&path)).is_ok_and(|m| m.is_dir()) {
            walk(machine, found, &path, rest, at)?;
        }
        return Ok(());
    }
    let Some(listing) = entries(machine, base, at)? else {
        return Ok(());
    };
    for entry in listing
        .iter()
        .filter(|entry| part.matches_name(&entry.name))
    {
        let path = join(base, &entry.name);
        if rest.is_empty() {
            found.push(path);
        } else if entry.directory {
            walk(machine, found, &path, rest, at)?;
        }
    }
    Ok(())
}

fn glob(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let pattern = Pattern::new(&text(machine, call.arguments[0]));
    let mut found = Vec::new();
    if !pattern.parts.is_empty() {
        let base = if pattern.absolute { "/" } else { "" };
        walk(machine, &mut found, base, &pattern.parts, call.at)?;
    }
    // Byte order of UTF-8 is the order of the characters' codes; a path
    // that two `**` reached twice is listed once.
    found.sort();
    found.dedup();
    Ok(machine.make_strings(found).into())
}
