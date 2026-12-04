//! The natives of `Bazzulto.IO` and of `Environment` (spec chapter 16).
//!
//! Every file system call goes through Rust's standard library, and every
//! failure through `fail`, which turns the system's error into the class
//! and the message of the spec table: a path that does not exist is a
//! `NotFoundError`, anything else an `IOError`. Why check some things
//! before asking the system, such as a directory given to `Delete`? The
//! systems disagree (Linux says "is a directory", macOS "not permitted"),
//! and the spec promises one message.

use std::fs;
use std::io::{self, ErrorKind, Write};

use bazz_check::types::{Number, Type};
use bazz_syntax::span::Span;

use super::{collections, Native, NativeCall};
use crate::value::Value;
use crate::vm::faults;
use crate::vm::{Exit, Machine, Reply, Run};

pub(super) fn bind(bind: &mut dyn FnMut(String, Native)) {
    bind("IOError.new".into(), collections::library_error);
    for name in [
        "Exists",
        "ReadAllText",
        "ReadAllLines",
        "ReadAllBytes",
        "WriteAllText",
        "WriteAllLines",
        "WriteAllBytes",
        "AppendAllText",
        "Copy",
        "Move",
        "Delete",
        "GetLastWriteTimeUtc",
    ] {
        bind(format!("File.{name}"), file);
    }
    for name in [
        "Exists",
        "CreateDirectory",
        "Delete",
        "Move",
        "GetFiles",
        "GetDirectories",
        "GetCurrentDirectory",
        "SetCurrentDirectory",
    ] {
        bind(format!("Directory.{name}"), directory);
    }
    for name in [
        "Combine",
        "GetFileName",
        "GetExtension",
        "GetFileNameWithoutExtension",
        "ChangeExtension",
        "GetDirectoryName",
        "IsPathRooted",
        "GetFullPath",
    ] {
        bind(format!("Path.{name}"), path);
    }
    for name in [
        "Args",
        "GetVariable",
        "GetVariables",
        "SetVariable",
        "ExitCode",
        "Exit",
    ] {
        bind(format!("Environment.{name}"), environment);
    }
}

// ----- Failures -----

/// What a failed call of the system is, in the words of the spec table.
enum Failure {
    Missing,
    Io(String),
}

/// Turns the error of the system into a `Failure` about `path` (already
/// shown with its quotes).
fn describe(error: &io::Error, path: &str) -> Failure {
    // ENFILE and EMFILE have no `ErrorKind`; their numbers are the same on
    // Linux and macOS.
    const ENFILE: i32 = 23;
    const EMFILE: i32 = 24;
    let message = match error.kind() {
        ErrorKind::NotFound => return Failure::Missing,
        ErrorKind::AlreadyExists => format!("{path} already exists"),
        ErrorKind::IsADirectory => format!("{path} is a directory"),
        ErrorKind::NotADirectory => format!("{path} is not a directory"),
        ErrorKind::DirectoryNotEmpty => format!("{path} is not empty"),
        ErrorKind::PermissionDenied => format!("access to {path} is denied"),
        ErrorKind::StorageFull => format!("there is no space left to write {path}"),
        ErrorKind::ReadOnlyFilesystem => format!("{path} is on a read-only file system"),
        ErrorKind::InvalidFilename => format!("the name {path} is too long"),
        ErrorKind::ResourceBusy | ErrorKind::ExecutableFileBusy => format!("{path} is in use"),
        _ => match error.raw_os_error() {
            Some(ENFILE | EMFILE) => "too many files are open".to_string(),
            code => format!("the system reports error {} for {path}", code.unwrap_or(0)),
        },
    };
    Failure::Io(message)
}

impl Machine<'_> {
    /// Throws what a failed call of the system means for `path`.
    pub(super) fn fail<T>(&mut self, error: &io::Error, path: &str, at: Span) -> Run<T> {
        let shown = self.quote(path);
        match describe(error, &shown) {
            Failure::Missing => self.throw_fault(faults::path_missing(&shown), at),
            Failure::Io(message) => self.throw_library_error("IOError", message, at),
        }
    }

    /// Throws an `IOError` that the system did not report itself.
    pub(super) fn fail_with<T>(&mut self, kind: ErrorKind, path: &str, at: Span) -> Run<T> {
        self.fail(&io::Error::from(kind), path, at)
    }
}

pub(super) fn text(machine: &Machine, value: Value) -> String {
    machine.string(value).to_string()
}

fn exists(path: &str) -> bool {
    fs::symlink_metadata(path).is_ok()
}

// ----- File -----

/// Reads a file's bytes; a directory is an `IOError` on every system.
fn read_bytes(machine: &mut Machine, path: &str, at: Span) -> Run<Vec<u8>> {
    if fs::metadata(path).is_ok_and(|metadata| metadata.is_dir()) {
        return machine.fail_with(ErrorKind::IsADirectory, path, at);
    }
    match fs::read(path) {
        Ok(bytes) => Ok(bytes),
        Err(error) => machine.fail(&error, path, at),
    }
}

/// The text of a file: UTF-8, with a byte order mark skipped.
fn read_text(machine: &mut Machine, path: &str, at: Span) -> Run<String> {
    let bytes = read_bytes(machine, path, at)?;
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => Ok(text.to_string()),
        Err(_) => {
            let shown = machine.quote(path);
            machine.throw_fault(faults::not_utf8(&shown), at)
        }
    }
}

/// The lines of a text, without their line endings (spec chapter 16,
/// "Text and lines").
pub(super) fn lines_of(text: &str) -> Vec<String> {
    text.split_inclusive('\n')
        .map(|line| match line.strip_suffix('\n') {
            Some(line) => line.strip_suffix('\r').unwrap_or(line).to_string(),
            None => line.to_string(),
        })
        .collect()
}

/// Writes `bytes` to a file, replacing or adding to what it holds.
fn write_bytes(
    machine: &mut Machine,
    path: &str,
    bytes: &[u8],
    append: bool,
    at: Span,
) -> Run<Reply> {
    if fs::metadata(path).is_ok_and(|metadata| metadata.is_dir()) {
        return machine.fail_with(ErrorKind::IsADirectory, path, at);
    }
    let mut options = fs::OpenOptions::new();
    options.create(true);
    match append {
        true => options.append(true),
        false => options.write(true).truncate(true),
    };
    match options
        .open(path)
        .and_then(|mut file| file.write_all(bytes))
    {
        Ok(()) => Ok(Value::Null.into()),
        Err(error) => machine.fail(&error, path, at),
    }
}

fn byte_values(machine: &mut Machine, bytes: Vec<u8>) -> Value {
    let element = machine.types.borrow_mut().intern(Type::Sized(Number::Byte));
    let items = bytes
        .into_iter()
        .map(|byte| Value::Sized(Number::Byte, byte.into()))
        .collect();
    machine.make_list(element, items)
}

fn file(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let at = call.at;
    let path = text(machine, call.arguments[0]);
    let value = match call.name {
        "Exists" => Value::Bool(fs::metadata(&path).is_ok_and(|metadata| metadata.is_file())),
        "GetLastWriteTimeUtc" => {
            let modified = match fs::metadata(&path) {
                Ok(metadata) => metadata.modified().ok(),
                Err(error) => return machine.fail(&error, &path, at),
            };
            let nanos =
                modified.map_or(0, |time| match time.duration_since(std::time::UNIX_EPOCH) {
                    Ok(after) => after.as_nanos() as i128,
                    Err(before) => -(before.duration().as_nanos() as i128),
                });
            super::time::make_datetime(machine, nanos)
        }
        "ReadAllText" => {
            let content = read_text(machine, &path, at)?;
            machine.new_string(content)
        }
        "ReadAllLines" => {
            let content = read_text(machine, &path, at)?;
            machine.make_strings(lines_of(&content))
        }
        "ReadAllBytes" => {
            let bytes = read_bytes(machine, &path, at)?;
            byte_values(machine, bytes)
        }
        "WriteAllText" | "AppendAllText" => {
            let content = text(machine, call.arguments[1]);
            let append = call.name == "AppendAllText";
            return write_bytes(machine, &path, content.as_bytes(), append, at);
        }
        "WriteAllLines" => {
            let mut content = String::new();
            for line in machine.items_of(call.arguments[1], at)? {
                content.push_str(machine.string(line));
                content.push('\n');
            }
            return write_bytes(machine, &path, content.as_bytes(), false, at);
        }
        "WriteAllBytes" => {
            let bytes: Vec<u8> = machine
                .list_items(call.arguments[1])
                .into_iter()
                .map(|value| match value {
                    Value::Sized(_, byte) => byte as u8,
                    _ => unreachable!("a List<Byte> holds Bytes"),
                })
                .collect();
            return write_bytes(machine, &path, &bytes, false, at);
        }
        "Copy" => {
            let destination = text(machine, call.arguments[1]);
            let overwrite = matches!(call.arguments.get(2), Some(Value::Bool(true)));
            // The source first: a missing source is about the source.
            if fs::metadata(&path).is_ok_and(|metadata| metadata.is_dir()) {
                return machine.fail_with(ErrorKind::IsADirectory, &path, at);
            }
            if let Err(error) = fs::metadata(&path) {
                return machine.fail(&error, &path, at);
            }
            if fs::metadata(&destination).is_ok_and(|metadata| metadata.is_dir()) {
                return machine.fail_with(ErrorKind::IsADirectory, &destination, at);
            }
            if !overwrite && exists(&destination) {
                return machine.fail_with(ErrorKind::AlreadyExists, &destination, at);
            }
            match fs::copy(&path, &destination) {
                Ok(_) => Value::Null,
                // The source exists, so a missing path is the destination's.
                Err(error) => return machine.fail(&error, &destination, at),
            }
        }
        "Move" => {
            let destination = text(machine, call.arguments[1]);
            match fs::symlink_metadata(&path) {
                Err(error) => return machine.fail(&error, &path, at),
                Ok(metadata) if metadata.is_dir() => {
                    return machine.fail_with(ErrorKind::IsADirectory, &path, at)
                }
                Ok(_) => {}
            }
            if exists(&destination) {
                return machine.fail_with(ErrorKind::AlreadyExists, &destination, at);
            }
            match fs::rename(&path, &destination) {
                Ok(()) => Value::Null,
                Err(error) => return machine.fail(&error, &destination, at),
            }
        }
        _ => {
            // Delete: the link itself, never its target.
            match fs::symlink_metadata(&path) {
                Err(error) => return machine.fail(&error, &path, at),
                Ok(metadata) if metadata.is_dir() => {
                    return machine.fail_with(ErrorKind::IsADirectory, &path, at)
                }
                Ok(_) => {}
            }
            match fs::remove_file(&path) {
                Ok(()) => Value::Null,
                Err(error) => return machine.fail(&error, &path, at),
            }
        }
    };
    Ok(value.into())
}

// ----- Directory -----

/// The paths of the entries of a directory that are (or are not)
/// directories, sorted by name. A link counts as what it points to, and a
/// link to nothing as a file.
fn list(machine: &mut Machine, path: &str, directories: bool, at: Span) -> Run<Vec<String>> {
    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(error) => return machine.fail(&error, path, at),
    };
    let mut names = Vec::new();
    for entry in entries {
        match entry {
            Ok(entry) => {
                let is_directory = fs::metadata(entry.path()).is_ok_and(|m| m.is_dir());
                if is_directory == directories {
                    names.push(entry.file_name().to_string_lossy().into_owned());
                }
            }
            Err(error) => return machine.fail(&error, path, at),
        }
    }
    // UTF-8 compares byte by byte as the characters' codes do.
    names.sort();
    Ok(names.iter().map(|name| combine(&[path, name])).collect())
}

fn directory(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let at = call.at;
    if call.name == "GetCurrentDirectory" {
        return match std::env::current_dir() {
            Ok(path) => {
                let path = machine.new_string(path.to_string_lossy().into_owned());
                Ok(path.into())
            }
            Err(error) => machine.fail(&error, ".", at),
        };
    }
    let path = text(machine, call.arguments[0]);
    let value = match call.name {
        "Exists" => Value::Bool(fs::metadata(&path).is_ok_and(|metadata| metadata.is_dir())),
        "CreateDirectory" => match fs::create_dir_all(&path) {
            Ok(()) => Value::Null,
            Err(error) => return machine.fail(&error, &path, at),
        },
        "Delete" => {
            let recursive = matches!(call.arguments.get(1), Some(Value::Bool(true)));
            // `remove_dir_all` never follows a link it finds inside.
            let done = match recursive {
                true => fs::remove_dir_all(&path),
                false => fs::remove_dir(&path),
            };
            match done {
                Ok(()) => Value::Null,
                Err(error) => return machine.fail(&error, &path, at),
            }
        }
        "Move" => {
            let destination = text(machine, call.arguments[1]);
            match fs::symlink_metadata(&path) {
                Err(error) => return machine.fail(&error, &path, at),
                Ok(metadata) if !metadata.is_dir() => {
                    return machine.fail_with(ErrorKind::NotADirectory, &path, at)
                }
                Ok(_) => {}
            }
            if exists(&destination) {
                return machine.fail_with(ErrorKind::AlreadyExists, &destination, at);
            }
            match fs::rename(&path, &destination) {
                Ok(()) => Value::Null,
                Err(error) => return machine.fail(&error, &destination, at),
            }
        }
        "GetFiles" | "GetDirectories" => {
            let names = list(machine, &path, call.name == "GetDirectories", at)?;
            machine.make_strings(names)
        }
        _ => match std::env::set_current_dir(&path) {
            Ok(()) => Value::Null,
            Err(error) => return machine.fail(&error, &path, at),
        },
    };
    Ok(value.into())
}

// ----- Path -----

/// `Path.Combine`: an absolute part starts over, an empty part is skipped.
fn combine(parts: &[&str]) -> String {
    let mut joined = String::new();
    for part in parts.iter().filter(|part| !part.is_empty()) {
        if part.starts_with('/') || joined.is_empty() {
            joined = part.to_string();
        } else {
            if !joined.ends_with('/') {
                joined.push('/');
            }
            joined.push_str(part);
        }
    }
    joined
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Where the extension of a file name starts, dot included. None for no
/// `.`, for a `.` that is the first character and for one that ends the
/// name.
fn extension_start(name: &str) -> Option<usize> {
    name.rfind('.')
        .filter(|&dot| dot != 0 && dot != name.len() - 1)
}

fn directory_name(path: &str) -> Option<String> {
    if !path.is_empty() && path.chars().all(|c| c == '/') {
        return None;
    }
    let Some(last) = path.rfind('/') else {
        return Some(String::new());
    };
    let above = path[..last].trim_end_matches('/');
    Some(if above.is_empty() { "/" } else { above }.to_string())
}

/// The absolute form: `.` parts and repeated `/` removed, `..` kept.
fn full_path(path: &str, current: &str) -> String {
    let joined = combine(&[current, path]);
    let parts: Vec<&str> = joined
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    format!("/{}", parts.join("/"))
}

fn path(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    if call.name == "Combine" {
        let parts: Vec<String> = machine
            .list_items(call.arguments[0])
            .into_iter()
            .map(|part| machine.string(part).to_string())
            .collect();
        let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
        return Ok(machine.new_string(combine(&parts)).into());
    }
    let given = text(machine, call.arguments[0]);
    let result = match call.name {
        "GetFileName" => file_name(&given).to_string(),
        "GetExtension" => {
            let name = file_name(&given);
            extension_start(name)
                .map_or("", |dot| &name[dot..])
                .to_string()
        }
        "GetFileNameWithoutExtension" => {
            let name = file_name(&given);
            name[..extension_start(name).unwrap_or(name.len())].to_string()
        }
        "ChangeExtension" => {
            let name_start = given.len() - file_name(&given).len();
            let name = &given[name_start..];
            let stem = &given[..name_start + extension_start(name).unwrap_or(name.len())];
            match call.arguments[1] {
                Value::Null => stem.to_string(),
                new => {
                    let new = text(machine, new);
                    // An empty extension removes it too: `a.` helps no one.
                    match new.trim_start_matches('.') {
                        "" => stem.to_string(),
                        bare => format!("{stem}.{bare}"),
                    }
                }
            }
        }
        "GetDirectoryName" => match directory_name(&given) {
            Some(name) => name,
            None => return Ok(Value::Null.into()),
        },
        "IsPathRooted" => return Ok(Value::Bool(given.starts_with('/')).into()),
        _ => {
            let current = match std::env::current_dir() {
                Ok(current) => current.to_string_lossy().into_owned(),
                Err(error) => return machine.fail(&error, ".", call.at),
            };
            full_path(&given, &current)
        }
    };
    Ok(machine.new_string(result).into())
}

// ----- Environment -----

fn exit_code(machine: &mut Machine, code: Value, at: Span) -> Run<u8> {
    match code {
        Value::Int(code @ 0..=255) => Ok(code as u8),
        Value::Int(code) => machine.throw_fault(faults::exit_code_outside(code), at),
        _ => unreachable!("an exit code is an Int"),
    }
}

fn environment(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let at = call.at;
    let value = match call.name {
        "Args" => {
            let arguments = machine.arguments.clone();
            machine.make_strings(arguments)
        }
        "GetVariables" => {
            let mut pairs: Vec<(String, String)> = std::env::vars_os()
                .map(|(name, value)| {
                    (
                        name.to_string_lossy().into_owned(),
                        value.to_string_lossy().into_owned(),
                    )
                })
                .collect();
            // By the codes of the characters, as the spec says.
            pairs.sort();
            collections::string_dictionary(machine, pairs, at)?
        }
        "GetVariable" => {
            let name = text(machine, call.arguments[0]);
            // A name with `=` or 0 is never set, and `var_os` would panic.
            if name.is_empty() || name.contains(['=', '\0']) {
                return Ok(Value::Null.into());
            }
            match std::env::var_os(&name) {
                Some(value) => machine.new_string(value.to_string_lossy().into_owned()),
                None => Value::Null,
            }
        }
        "SetVariable" => {
            let name = text(machine, call.arguments[0]);
            let shown = machine.quote(&name);
            if name.is_empty() || name.contains(['=', '\0']) {
                return machine.throw_fault(faults::bad_variable_name(&shown), at);
            }
            match call.arguments[1] {
                Value::Null => std::env::remove_var(&name),
                value => {
                    let value = text(machine, value);
                    if value.contains('\0') {
                        return machine.throw_fault(faults::bad_variable_value(&shown), at);
                    }
                    std::env::set_var(&name, value);
                }
            }
            Value::Null
        }
        "ExitCode" => match call.arguments.first() {
            None => Value::Int(machine.exit_code),
            Some(&code) => {
                machine.exit_code = exit_code(machine, code, at)?.into();
                Value::Null
            }
        },
        _ => {
            let code = exit_code(machine, call.arguments[0], at)?;
            let _ = machine.out.flush();
            std::panic::resume_unwind(Box::new(Exit(code.into())))
        }
    };
    Ok(value.into())
}

#[cfg(test)]
mod tests;
