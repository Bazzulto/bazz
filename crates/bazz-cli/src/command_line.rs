//! How `bazz run` and `bazz build` read their command lines.
//!
//! Entry points: `RunLine::read` and `BuildLine::read`. They only sort the
//! words; `main.rs` acts on them.
//!
//! `bazz run` follows spec chapter 16, "How a program gets its arguments":
//! its own flags first, then the program, then the program's arguments.
//! Where the program ends depends on what it is:
//!
//! - a file: more `.bazz` files may follow, up to the first word that
//!   is not one, which starts the arguments;
//! - a folder, a `.bzc` bytecode file (spec chapter 20), a project or a
//!   solution: the program is that one word;
//! - `--` ends the program early, and is not passed on.
//!
//! `bazz build` has no arguments to pass on, so its flags may go anywhere
//! and every other word is part of the program, as with `bazz check`.

use std::path::Path;

/// What `bazz run ...` asks for.
#[derive(Debug, PartialEq, Eq)]
pub struct RunLine<'a> {
    pub release: bool,
    pub dump_bytecode: bool,
    /// The files or the folder of the program, or one `.bzc` file.
    pub program: Vec<&'a str>,
    /// The words after the program: `Environment.Args`.
    pub arguments: Vec<&'a str>,
}

impl<'a> RunLine<'a> {
    /// Sorts the words after `run`. `None` for a flag before the program
    /// that `bazz run` does not know: a usage error. With no program at
    /// all, `program` is empty.
    pub fn read(words: &'a [String]) -> Option<RunLine<'a>> {
        let mut line = RunLine {
            release: false,
            dump_bytecode: false,
            program: Vec::new(),
            arguments: Vec::new(),
        };
        let mut words = words.iter().map(String::as_str);
        let first = loop {
            match words.next() {
                Some("--release") => line.release = true,
                Some("--dump-bytecode") => line.dump_bytecode = true,
                // `--` before any program: the project of the current
                // folder runs, and every word after it is the program's.
                Some("--") => {
                    line.arguments.extend(words);
                    return Some(line);
                }
                Some(flag) if flag.starts_with('-') => return None,
                Some(program) => break program,
                // No program: the project or solution of the current
                // folder, which gets no arguments.
                None => return Some(line),
            }
        };
        line.program.push(first);
        let is_source = |word: &str| word.ends_with(".bazz");
        let mut rest = words.peekable();
        // More files follow a source file only; a folder, a bytecode file,
        // a project or a solution is the whole program.
        if is_source(first) {
            while let Some(&word) = rest.peek() {
                if !is_source(word) {
                    break;
                }
                line.program.push(word);
                rest.next();
            }
        }
        if rest.peek() == Some(&"--") {
            rest.next();
        }
        line.arguments.extend(rest);
        Some(line)
    }

    /// Is the program a bytecode file, made by `bazz build --bytecode`?
    pub fn is_bytecode(&self) -> bool {
        matches!(self.program.as_slice(), [one] if one.ends_with(BYTECODE_EXTENSION))
    }
}

/// The extension of a bytecode file.
pub const BYTECODE_EXTENSION: &str = ".bzc";

/// What `bazz build ...` asks for.
#[derive(Debug, PartialEq, Eq)]
pub struct BuildLine<'a> {
    pub release: bool,
    /// Write only the bytecode, to a `.bzc` file, not an executable.
    pub bytecode: bool,
    /// The file to write; `None` takes the name of the program.
    pub output: Option<&'a str>,
    pub program: Vec<&'a str>,
}

impl<'a> BuildLine<'a> {
    /// Sorts the words after `build`. `None` when there is no program, a
    /// `-o` without a name, or a flag `bazz build` does not know.
    pub fn read(words: &'a [String]) -> Option<BuildLine<'a>> {
        let mut line = BuildLine {
            release: false,
            bytecode: false,
            output: None,
            program: Vec::new(),
        };
        let mut words = words.iter().map(String::as_str);
        while let Some(word) = words.next() {
            match word {
                "--release" => line.release = true,
                "--bytecode" => line.bytecode = true,
                "-o" => line.output = Some(words.next()?),
                flag if flag.starts_with('-') => return None,
                file => line.program.push(file),
            }
        }
        (!line.program.is_empty()).then_some(line)
    }

    /// The file to write: the one `-o` names, or the program's name, as
    /// `go build` does: `hello.bazz` gives `hello` (`hello.exe` where
    /// executables end in `.exe`) or `hello.bzc`, the folder `shapes/`
    /// gives `shapes`. `None` when the program has no name to take, such
    /// as `.`.
    pub fn output_path(&self) -> Option<String> {
        if let Some(output) = self.output {
            return Some(output.to_string());
        }
        let first = Path::new(self.program[0]);
        let stem = match first.is_dir() {
            true => first.file_name()?,
            false => first.file_stem()?,
        };
        let extension = match self.bytecode {
            true => BYTECODE_EXTENSION,
            false => std::env::consts::EXE_SUFFIX,
        };
        Some(format!("{}{extension}", stem.to_string_lossy()))
    }
}

#[cfg(test)]
mod tests;
