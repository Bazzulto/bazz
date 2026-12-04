//! Bytecode files: a compiled program written down as bytes, so it runs
//! later without its source being read and checked again.
//!
//! Entry points: `compile_to_bytecode`, which checks nothing and writes
//! the bytes of a checked program, and `Bytecode::load`, which reads them
//! back and checks that they are whole and made by this `bazz`;
//! `Bytecode::run` runs what was loaded. `bazz build` puts these bytes in
//! a `.bzc` file or inside an executable. docs/07-executables.md draws
//! the layout, and spec chapter 20 states what is guaranteed.
//!
//! # What goes in
//!
//! The machine runs the instructions of `Compiled`, but it also reads the
//! checker's answers while it runs: the symbols (a class's base and
//! members, a member's name for a stack trace), the types, the signatures
//! of methods for virtual dispatch, and the `Index` of declarations. So a
//! file holds those too. It does not hold the syntax tree, nor the
//! checker's notes about each expression (`resolutions`,
//! `expression_types`, ...): the compiler already turned them into
//! instruction operands. It does hold the text of every file, because a
//! stack trace shows a line and a column, and a span is a byte offset in
//! that text.
//!
//! # Release and debug
//!
//! A debug build holds all of that. A release build holds none of the
//! positions: no file text or name, every span written as 0..0, and the
//! variables and parameters without their names. A runtime error then
//! prints its class and message and says it is a release build
//! (`Failure::render_release`), with no stack trace. The `FILE` section
//! says which kind a file is.
//!
//! # The layout
//!
//! ```text
//! "BAZZCODE"            8 bytes, the magic number
//! format version        u32
//! bazz version          text: the version of the bazz that wrote it
//! body length           u64
//! body checksum         u64, FNV-1a of the body
//! body                  five sections, in this order:
//!   FILE  release or debug, then the name and the text of every file
//!         (none in a release build)
//!   SYMB  the symbols, the namespaces and the library's names
//!   TYPE  the types, and the type and signature of each symbol
//!   INDX  the index of declarations, and the types the machine names
//!   CODE  the compiled units
//! ```
//!
//! Each section is a 4-letter tag, its length as a `u64`, then its bytes
//! (`codec.rs` says how each value is written). The tags and lengths let
//! the reader say *where* a damaged file goes wrong.
//!
//! # Only the bazz that wrote it reads it
//!
//! A file names the version of `bazz` that wrote it, and `load` refuses a
//! file of any other version. The instructions, and the numbering of
//! symbols and types, change from one version to the next; a file that
//! promised to outlive them would need a stable instruction set, which
//! Bazz does not promise yet (spec chapter 20).
//!
//! # Damage
//!
//! The checksum catches a file damaged by a disk or a download: any change
//! to the body changes it. A file with a correct checksum is trusted as
//! the compiler wrote it, as an executable is trusted by the system that
//! runs it.

mod codec;

use std::collections::HashMap;
use std::io::Write;

use bazz_check::symbols::{Namespace, NamespaceId, Program, Symbol, SymbolId, SymbolKind};
use bazz_check::types::{Signature, TypeId, TypeTable};
use bazz_check::ParsedFile;

use self::codec::{Codec, Reader, Writer};
use super::bytecode::Compiled;
use super::{classes, compiler, execute, no_thread, on_program_thread, Common, Index, Options};
use crate::heap::Heap;

/// The first bytes of every bytecode file.
pub const MAGIC: &[u8; 8] = b"BAZZCODE";

/// The version of the layout above. It changes when the layout does; the
/// bazz version, checked too, already changes with every release.
pub const FORMAT_VERSION: u32 = 3;

/// The version of this `bazz`, which a file must have been written by.
pub const BAZZ_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The sections of the body, in order.
const SECTIONS: [&[u8; 4]; 5] = [b"FILE", b"SYMB", b"TYPE", b"INDX", b"CODE"];

/// Compiles a checked program and writes it as the bytes of a bytecode
/// file. `names` is how each file is shown in a stack trace, as `bazz run`
/// shows it, so a program run from the file prints exactly the same.
///
/// The program must have no errors. The same program and options always
/// give the same bytes. It fails only when the system has no memory for
/// the thread the compiler runs on (`on_program_thread`).
pub fn compile_to_bytecode(
    program: &mut Program,
    files: &[ParsedFile],
    names: &[String],
    options: Options,
) -> Result<Vec<u8>, String> {
    let (index, common) = classes::prepare(program, files);
    let program: &Program = program;
    let mut code =
        on_program_thread(|| compiler::compile(program, files, &index, &common, options))
            .ok_or_else(|| no_thread().render(&[], &[]))?;
    // What only a debugger reads stays out of a release build, like the
    // positions it points at.
    if options.release {
        for unit in &mut code.units {
            unit.debug = Default::default();
        }
        code.global_symbols.clear();
    }
    // A release build keeps no file name and no text: a runtime error has
    // no line to show, so the machine needs neither.
    let files: Vec<(String, String)> = match options.release {
        true => Vec::new(),
        false => names
            .iter()
            .cloned()
            .zip(files.iter().map(|file| file.source.clone()))
            .collect(),
    };
    // Nor does it keep the name of a variable or a parameter: a slot
    // number reads and writes them, never a name.
    let symbols: Vec<Symbol> = program
        .symbols
        .iter()
        .map(|symbol| match (options.release, &symbol.kind) {
            (true, SymbolKind::Variable | SymbolKind::Parameter) => Symbol {
                name: String::new(),
                ..symbol.clone()
            },
            _ => symbol.clone(),
        })
        .collect();
    let mut library: Vec<(String, SymbolId)> = program
        .library
        .iter()
        .map(|(&name, &symbol)| (name.to_string(), symbol))
        .collect();
    library.sort();

    let mut sections: [Writer; 5] = Default::default();
    for section in &mut sections {
        section.strip_positions = options.release;
    }
    let [file, symbol_section, types, index_section, code_section] = &mut sections;
    options.release.encode(file);
    files.encode(file);
    symbols.encode(symbol_section);
    program.namespaces.encode(symbol_section);
    library.encode(symbol_section);
    program.library_namespace.encode(symbol_section);
    program.types.encode(types);
    program.symbol_types.encode(types);
    program.signatures.encode(types);
    program.overloads.encode(types);
    program.supertypes.encode(types);
    index.encode(index_section);
    common.encode(index_section);
    code.encode(code_section);

    let mut body = Writer::default();
    for (tag, section) in SECTIONS.iter().zip(&sections) {
        body.raw(*tag);
        section.bytes.len().encode(&mut body);
        body.raw(&section.bytes);
    }
    let mut out = Writer::default();
    out.raw(MAGIC);
    FORMAT_VERSION.encode(&mut out);
    BAZZ_VERSION.to_string().encode(&mut out);
    body.bytes.len().encode(&mut out);
    checksum(&body.bytes).encode(&mut out);
    out.raw(&body.bytes);
    Ok(out.bytes)
}

/// FNV-1a, 64 bits: a few lines, and any change to the bytes changes it
/// with near certainty. It guards against damage, not against an attacker.
pub(crate) fn checksum(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// A program read from a bytecode file, ready to run.
pub struct Bytecode {
    /// A release build: no file text, no stack trace.
    pub(super) release: bool,
    /// How each file is shown in a stack trace, and its text; empty in a
    /// release build.
    pub(super) files: Vec<(String, String)>,
    pub(super) program: Program,
    pub(super) index: Index,
    pub(super) common: Common,
    pub(super) code: Compiled,
}

impl Bytecode {
    /// Reads a bytecode file. The error says, in a few words, why the bytes
    /// are not a program this `bazz` can run: "it is not a Bazz bytecode
    /// file", "it was built by bazz 0.1.0, ...", "it is damaged: ...".
    pub fn load(bytes: &[u8]) -> Result<Bytecode, String> {
        let mut reader = Reader::new(bytes);
        let not_bytecode = || "it is not a Bazz bytecode file".to_string();
        if reader.raw(MAGIC.len()).ok() != Some(MAGIC.as_slice()) {
            return Err(not_bytecode());
        }
        let format = u32::decode(&mut reader).map_err(|_| not_bytecode())?;
        if format != FORMAT_VERSION {
            return Err(format!(
                "it has format version {format}, and this bazz reads version {FORMAT_VERSION}"
            ));
        }
        let version = String::decode(&mut reader).map_err(|_| not_bytecode())?;
        if version != BAZZ_VERSION {
            return Err(format!(
                "it was built by bazz {version}, and this is bazz {BAZZ_VERSION}: build it again with this bazz"
            ));
        }
        let damaged = |detail: String| format!("it is damaged: {detail}");
        let length = usize::decode(&mut reader).map_err(damaged)?;
        let sum = u64::decode(&mut reader).map_err(damaged)?;
        if length != reader.remaining() {
            return Err(damaged(format!(
                "its body should be {length} bytes long, and it is {}",
                reader.remaining()
            )));
        }
        let body = reader.raw(length).map_err(damaged)?;
        if checksum(body) != sum {
            return Err(damaged("its checksum does not match its contents".into()));
        }
        let mut body = Reader::new(body);
        let mut sections = Vec::new();
        for tag in SECTIONS {
            let name = String::from_utf8_lossy(tag);
            if body.raw(4).ok() != Some(tag.as_slice()) {
                return Err(damaged(format!("the section {name} is missing")));
            }
            let length = usize::decode(&mut body).map_err(damaged)?;
            let bytes = body.raw(length).map_err(damaged)?;
            sections.push((name, Reader::new(bytes)));
        }
        read_sections(sections).map_err(damaged)
    }

    /// How each file was shown when the program was built; empty in a
    /// release build.
    pub fn file_names(&self) -> Vec<&str> {
        self.files.iter().map(|(name, _)| name.as_str()).collect()
    }

    /// Is this a release build, which cannot be debugged?
    pub fn is_release(&self) -> bool {
        self.release
    }

    /// Runs the script, writing what it prints to `out`. An exception
    /// nobody caught, or a fatal error, comes back as the text to print on
    /// stderr, exactly as `bazz run` prints it (`Failure::render`).
    pub fn run(self, out: &mut (dyn Write + Send)) -> Result<(), String> {
        self.run_with_arguments(out, Vec::new()).map(|_| ())
    }

    /// `run` for a program that gets arguments and ends with an exit code
    /// (spec chapter 16).
    pub fn run_with_arguments(
        self,
        out: &mut (dyn Write + Send),
        arguments: Vec<String>,
    ) -> Result<u8, String> {
        let Bytecode {
            release,
            files,
            program,
            index,
            common,
            code,
        } = self;
        let program = &program;
        let outcome = on_program_thread(move || {
            execute(
                program,
                index,
                common,
                code,
                out,
                Heap::new(),
                arguments,
                None,
            )
            .0
        })
        .unwrap_or_else(|| Err(no_thread()));
        outcome.map_err(|failure| {
            if release {
                return failure.render_release();
            }
            let sources: Vec<&str> = files.iter().map(|(_, source)| source.as_str()).collect();
            let names: Vec<String> = files.iter().map(|(name, _)| name.clone()).collect();
            failure.render(&sources, &names)
        })
    }
}

/// The sections, decoded in the order `compile_to_bytecode` wrote them.
/// Each must be read to its last byte: bytes left over mean the reader and
/// the writer disagree, which only damage explains.
fn read_sections(mut sections: Vec<(std::borrow::Cow<str>, Reader)>) -> Result<Bytecode, String> {
    fn whole<T>(
        (name, reader): &mut (std::borrow::Cow<str>, Reader),
        read: impl FnOnce(&mut Reader) -> Result<T, String>,
    ) -> Result<T, String> {
        let value = read(reader).map_err(|detail| format!("in the section {name}, {detail}"))?;
        match reader.remaining() {
            0 => Ok(value),
            left => Err(format!("the section {name} has {left} bytes too many")),
        }
    }
    let [file, symbols, types, index, code] = &mut sections[..] else {
        unreachable!("one reader per section")
    };
    let (release, files) = whole(file, |reader| {
        Ok((
            bool::decode(reader)?,
            Vec::<(String, String)>::decode(reader)?,
        ))
    })?;
    let (symbols, namespaces, library, library_namespace) = whole(symbols, |reader| {
        Ok((
            Vec::<Symbol>::decode(reader)?,
            Vec::<Namespace>::decode(reader)?,
            Vec::<(String, SymbolId)>::decode(reader)?,
            NamespaceId::decode(reader)?,
        ))
    })?;
    let (types, symbol_types, signatures, overloads, supertypes) = whole(types, |reader| {
        Ok((
            TypeTable::decode(reader)?,
            HashMap::<SymbolId, TypeId>::decode(reader)?,
            HashMap::<SymbolId, Signature>::decode(reader)?,
            HashMap::<SymbolId, Vec<SymbolId>>::decode(reader)?,
            HashMap::<SymbolId, Vec<TypeId>>::decode(reader)?,
        ))
    })?;
    let (index, common) = whole(index, |reader| {
        Ok((Index::decode(reader)?, Common::decode(reader)?))
    })?;
    let code = whole(code, Compiled::decode)?;
    // The checker names the library with `&'static str`, the names it was
    // built with. A loaded program's names come from the file, so they are
    // leaked to live as long as the process: a few dozen short names, once.
    let library = library
        .into_iter()
        .map(|(name, symbol)| (&*Box::leak(name.into_boxed_str()), symbol))
        .collect();
    let program = Program {
        symbols,
        namespaces,
        library,
        library_namespace,
        types,
        symbol_types,
        signatures,
        overloads,
        supertypes,
        // The checker's notes about each expression: the compiler turned
        // them into operands, and the machine never reads them.
        resolutions: HashMap::new(),
        written_types: HashMap::new(),
        expression_types: HashMap::new(),
        constructor_calls: HashMap::new(),
        type_arguments: HashMap::new(),
    };
    Ok(Bytecode {
        release,
        files,
        program,
        index,
        common,
        code,
    })
}

#[cfg(test)]
mod tests;
