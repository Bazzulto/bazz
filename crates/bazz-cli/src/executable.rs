//! Executables that carry their program: what `bazz build` writes, and how
//! such an executable finds its program when it starts.
//!
//! Entry points: `write_executable` (for `bazz build`) and
//! `embedded_bytecode` (the first thing `main` does). docs/07-executables.md
//! draws the layout; spec chapter 20 states the guarantees.
//!
//! # A copy of bazz, with a program at its end
//!
//! An executable is a copy of a *runtime*, a binary that can run bytecode,
//! with the bytecode of one program appended:
//!
//! ```text
//! runtime binary | zero padding | bytecode | length (u64) | "BAZZEXE1"
//!                                           \______ the trailer ______/
//! ```
//!
//! When `bazz` starts, it looks at the end of its own file for the
//! trailer. When the trailer is there, the binary is an executable that
//! `bazz build` made: it runs the bytecode before it and treats every word
//! of its command line as an argument of the program. When it is not, the
//! binary is plain `bazz`, and reads its command line as usual.
//!
//! The runtime is `bazz` itself, the binary that runs `bazz build`
//! (`runtime_binary`). Why not a smaller binary of its own? A bytecode
//! file runs only on the bazz version that wrote it (spec chapter 20), and
//! the running `bazz` is the one binary sure to be that version, with
//! nothing else to install or find. What a dedicated runtime would save is
//! the checker and the command line, a part of the size only: the machine
//! needs the checker's tables, so it links much of that crate anyway.
//!
//! Appending works because a system loads an executable by what its
//! headers describe (the program headers of an ELF file, the segments of a
//! Mach-O file). Bytes after all of them are never loaded: the program
//! reads them itself, as a file.
//!
//! # macOS and code signatures
//!
//! On Apple Silicon every executable must carry a valid code signature,
//! and the kernel kills one whose signed pages changed. Bytes appended
//! after the signature are outside it, so such a binary still runs, but
//! `codesign --verify` rejects it, and it cannot be signed again: the
//! signing tool wants the last segment, `__LINKEDIT`, to reach the end of
//! the file. So for a Mach-O runtime, `write_executable`:
//!
//! 1. removes the runtime's signature (`codesign --remove-signature`),
//! 2. appends the padding, the bytecode and the trailer, so the file ends
//!    on a multiple of 16 bytes,
//! 3. makes `__LINKEDIT` reach the new end of the file (`cover_payload`),
//! 4. signs the result ad hoc (`codesign --sign -`), which puts the new
//!    signature right after the trailer, at the end of `__LINKEDIT`.
//!
//! The trailer then ends where the signature starts, not at the end of
//! the file. `payload_end` finds that place: the start of the signature
//! in a Mach-O file that has one, the end of the file otherwise.
//!
//! An ad hoc signature (`-`) names no developer: it is what the linker
//! gives every binary it makes on macOS, so the executable runs on the
//! machine that built it, as any program you compile does. To give it to
//! other people, sign it with your own identity, as for any macOS app.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The last 8 bytes of the trailer.
pub const TRAILER_MAGIC: &[u8; 8] = b"BAZZEXE1";

/// The trailer: the length of the bytecode, then the magic.
const TRAILER_LENGTH: u64 = 16;

/// The executable ends on a multiple of this, because `codesign` starts a
/// signature on one: then the signature starts right after the trailer.
const ALIGNMENT: usize = 16;

/// How much of the start of a file `payload_end` reads: enough for the
/// header and every load command of any Mach-O file `bazz` is.
const HEADER_LENGTH: u64 = 64 * 1024;

// Mach-O, as `<mach-o/loader.h>` defines it (Apple, "OS X ABI Mach-O File
// Format Reference"). Every field is little-endian on arm64 and x86_64.
const MH_MAGIC_64: u32 = 0xfeed_facf;
const LC_SEGMENT_64: u32 = 0x19;
const LC_CODE_SIGNATURE: u32 = 0x1d;
/// The size of `mach_header_64`: the load commands start after it.
const MACH_HEADER_64_SIZE: usize = 32;
/// The page size of arm64 macOS: a segment's `vmsize` is a multiple of it.
const MACH_PAGE_SIZE: u64 = 16 * 1024;

/// The runtime an executable is built on: the running `bazz`.
///
/// This is where a target will choose. `bazz build --target <name>`, which
/// is planned and not built yet (spec chapter 20), will take the runtime
/// built for that target, such as Bazzulto OS on AArch64, from the folder
/// of runtimes installed with `bazz`; the host target keeps this one.
pub fn runtime_binary() -> Result<PathBuf, String> {
    std::env::current_exe().map_err(|error| format!("cannot find the bazz binary: {error}"))
}

/// The bytecode this executable carries, when `bazz build` made it;
/// `None` for plain `bazz`. An executable whose own file cannot be read
/// counts as plain `bazz`: it then shows its usage, which is still better
/// than nothing.
pub fn embedded_bytecode() -> Result<Option<Vec<u8>>, String> {
    let Ok(path) = std::env::current_exe() else {
        return Ok(None);
    };
    let Ok(mut file) = File::open(&path) else {
        return Ok(None);
    };
    let Ok(length) = file.metadata().map(|metadata| metadata.len()) else {
        return Ok(None);
    };
    let mut header = Vec::new();
    if (&mut file)
        .take(HEADER_LENGTH)
        .read_to_end(&mut header)
        .is_err()
    {
        return Ok(None);
    }
    let end = payload_end(&header, length);
    let mut trailer = [0u8; TRAILER_LENGTH as usize];
    let read_trailer = end
        .checked_sub(TRAILER_LENGTH)
        .map(|start| file.seek(SeekFrom::Start(start)))
        .and_then(Result::ok)
        .and_then(|_| file.read_exact(&mut trailer).ok());
    if read_trailer.is_none() {
        return Ok(None);
    }
    let Some(range) = payload_range(end, &trailer) else {
        return Ok(None);
    };
    // The trailer is there: from now on, a failure is a damaged executable.
    let damaged = |error: std::io::Error| format!("it is damaged: {error}");
    let mut bytecode = vec![0; (range.end - range.start) as usize];
    file.seek(SeekFrom::Start(range.start)).map_err(damaged)?;
    file.read_exact(&mut bytecode).map_err(damaged)?;
    Ok(Some(bytecode))
}

/// Where the trailer ends, in a file of `length` bytes that starts with
/// `header`: where the code signature starts in a Mach-O file that has
/// one, the end of the file otherwise (ELF, and anything else).
pub fn payload_end(header: &[u8], length: u64) -> u64 {
    match load_commands(header)
        .into_iter()
        .find(|command| command.kind == LC_CODE_SIGNATURE)
    {
        Some(signature) => read_u32(header, signature.at + 8).map_or(length, u64::from),
        None => length,
    }
}

/// The bytecode's place in the file, from the trailer that ends at `end`;
/// `None` when the 16 bytes are no trailer, or name more bytes than there
/// are before them.
pub fn payload_range(end: u64, trailer: &[u8; 16]) -> Option<Range<u64>> {
    if &trailer[8..] != TRAILER_MAGIC {
        return None;
    }
    let length = u64::from_le_bytes(trailer[..8].try_into().expect("8 bytes"));
    let trailer_start = end.checked_sub(TRAILER_LENGTH)?;
    Some(trailer_start.checked_sub(length)?..trailer_start)
}

/// The bytes `bazz build` appends to `runtime`: padding, so the file ends
/// on a multiple of `ALIGNMENT`, then the bytecode and its trailer.
pub fn payload(runtime_length: usize, bytecode: &[u8]) -> Vec<u8> {
    let unpadded = runtime_length + bytecode.len() + TRAILER_LENGTH as usize;
    let padding = (ALIGNMENT - unpadded % ALIGNMENT) % ALIGNMENT;
    let mut bytes = vec![0; padding];
    bytes.extend_from_slice(bytecode);
    bytes.extend_from_slice(&(bytecode.len() as u64).to_le_bytes());
    bytes.extend_from_slice(TRAILER_MAGIC);
    bytes
}

/// Writes the executable `output`: a copy of `runtime` that runs
/// `bytecode`. On failure the half-written file is removed.
pub fn write_executable(runtime: &Path, bytecode: &[u8], output: &Path) -> Result<(), String> {
    let written = write_or_fail(runtime, bytecode, output);
    if written.is_err() {
        let _ = fs::remove_file(output);
    }
    written
}

fn write_or_fail(runtime: &Path, bytecode: &[u8], output: &Path) -> Result<(), String> {
    let cannot_read = |error| format!("cannot read {}: {error}", runtime.display());
    let cannot_write = |error| format!("cannot write {}: {error}", output.display());
    let binary = fs::read(runtime).map_err(cannot_read)?;
    let is_mach_o = read_u32(&binary, 0) == Some(MH_MAGIC_64);
    let mut binary = match is_mach_o {
        true => {
            fs::write(output, &binary).map_err(cannot_write)?;
            codesign(&["--remove-signature"], output)?;
            fs::read(output).map_err(cannot_write)?
        }
        false => binary,
    };
    let appended = payload(binary.len(), bytecode);
    binary.extend_from_slice(&appended);
    if is_mach_o {
        cover_payload(&mut binary)?;
    }
    fs::write(output, &binary).map_err(cannot_write)?;
    // The executable keeps the runtime's permissions, its "may run" bit
    // among them.
    let permissions = fs::metadata(runtime).map_err(cannot_read)?.permissions();
    fs::set_permissions(output, permissions).map_err(cannot_write)?;
    if is_mach_o {
        codesign(&["--sign", "-"], output)?;
    }
    Ok(())
}

fn codesign(arguments: &[&str], file: &Path) -> Result<(), String> {
    let status = Command::new("codesign")
        .args(arguments)
        .arg(file)
        .status()
        .map_err(|error| {
            format!("cannot run codesign, which signs executables on macOS: {error}")
        })?;
    match status.success() {
        true => Ok(()),
        false => Err(format!(
            "codesign {} failed on {}",
            arguments.join(" "),
            file.display()
        )),
    }
}

/// Grows the `__LINKEDIT` segment of an unsigned Mach-O file to the end of
/// the file, so it covers what was appended and `codesign` signs it.
/// `__LINKEDIT` must be the segment that ended the file before.
pub fn cover_payload(binary: &mut [u8]) -> Result<(), String> {
    let length = binary.len() as u64;
    let linkedit = load_commands(binary)
        .into_iter()
        .filter(|command| command.kind == LC_SEGMENT_64)
        .find(|command| binary.get(command.at + 8..command.at + 24) == Some(&LINKEDIT[..]));
    let Some(linkedit) = linkedit else {
        return Err("the runtime has no __LINKEDIT segment".into());
    };
    // `segment_command_64`: vmaddr at 24, vmsize at 32, fileoff at 40,
    // filesize at 48.
    let file_offset = read_u64(binary, linkedit.at + 40).expect("a whole segment command");
    let file_size = length - file_offset;
    let memory_size = file_size.div_ceil(MACH_PAGE_SIZE) * MACH_PAGE_SIZE;
    binary[linkedit.at + 32..linkedit.at + 40].copy_from_slice(&memory_size.to_le_bytes());
    binary[linkedit.at + 48..linkedit.at + 56].copy_from_slice(&file_size.to_le_bytes());
    Ok(())
}

/// The name of the segment, padded to 16 bytes as `segname` is.
const LINKEDIT: [u8; 16] = *b"__LINKEDIT\0\0\0\0\0\0";

/// One load command: its kind (`cmd`) and where it starts.
struct LoadCommand {
    kind: u32,
    at: usize,
}

/// The load commands of a 64-bit Mach-O file; none for any other file,
/// or for a header cut short.
fn load_commands(header: &[u8]) -> Vec<LoadCommand> {
    let mut commands = Vec::new();
    if read_u32(header, 0) != Some(MH_MAGIC_64) {
        return commands;
    }
    let count = read_u32(header, 16).unwrap_or(0);
    let mut at = MACH_HEADER_64_SIZE;
    for _ in 0..count {
        let (Some(kind), Some(size)) = (read_u32(header, at), read_u32(header, at + 4)) else {
            break;
        };
        commands.push(LoadCommand { kind, at });
        if size == 0 {
            break;
        }
        at += size as usize;
    }
    commands
}

fn read_u32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn read_u64(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
}

#[cfg(test)]
mod tests;
