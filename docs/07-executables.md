# Bytecode files and executables

[The virtual machine](06-vm.md) runs bytecode that the compiler made a
moment before, in memory. `bazz build` keeps that bytecode: it writes it
to a file, so the program runs later without its source being read,
parsed and checked again. This page explains what goes in that file, and
how an executable carries it.

```text
$ bazz build hello.bazz              # writes the executable hello
$ ./hello
Hello from Bazzulto!
$ bazz build --bytecode hello.bazz   # writes hello.bzc
$ bazz run hello.bzc
Hello from Bazzulto!
```

Spec [chapter 20](../spec/20-building-programs.md) says what is
guaranteed. The code is in `crates/bazz-vm/src/vm/bytecode_file.rs` (the
file format) and `crates/bazz-cli/src/executable.rs` (the executable).

```mermaid
flowchart LR
    source["hello.bazz"] --> check["check (bazz-check)"]
    check --> compile["compile (compiler.rs)"]
    compile --> write["compile_to_bytecode"]
    write --> bzc["hello.bzc"]
    write --> exe["hello: a copy of bazz + the bytecode"]
    bzc --> load["Bytecode::load"]
    exe --> load
    load --> machine["the machine (run.rs)"]
```

## What the machine needs

You might expect a compiled program to be just its instructions. It is
not quite: while it runs, the machine still asks questions the checker
answered. Which class is the base of `Circle`? What is the name of this
method, for a stack trace? Which `Area` does a `Circle` override? The
answers are the checker's tables, so the file holds the parts of them the
machine reads:

- the **symbols**: every declaration, with its name, its kind, its class
  and its members;
- the **types**, in the order of their numbers, and each symbol's type
  and signature;
- the **index** of declarations (`classes.rs`): the layout of each class,
  its constructors, which members are `static`;
- the **units**: the instructions of every function, method and lambda;
- the **text of each file**, because a stack trace shows a line and a
  column, and the machine knows only the byte where the code starts.
  A release build leaves this out, as the next section says.

The file does not hold the syntax tree. The machine used to read a few
facts from it while it ran, such as whether a constructor calls
`base(...)`. Those facts now go into the index before the program starts,
so a program loaded from a file, which has no tree, runs the same way.

## Release and debug

Only the text of the files, the positions and the names of locals exist
to explain an error to a person, so `bazz build --release` writes the file
without them:

- the `FILE` section starts with one byte, release or debug, and a release
  file lists no file;
- every span (`Span`, a start and an end byte) is written as 0..0,
  in the code and in the symbols' sites, so the `spans` table of each unit
  and the spans inside instructions hold no position;
- a variable or a parameter symbol has an empty name: the machine reads a
  slot number, never a name.

The reader gives the program the same instructions, and a failure prints
the class and the message and a note, since there is no line to point at
(`Failure::render_release`). The writer does this in one place: the
`Writer` has a `strip_positions` flag that the `Span` codec reads, so no
instruction needs to know. The format version is 2 because of the new
byte.

Version 3 added what a debugger reads, for a debug build only
(`bazz debug`, spec [chapter 20](../spec/20-building-programs.md#debugging)):
per unit, where each statement starts and which variables are alive
between which instructions, and the variable of each global. A release
build clears it, like the positions. A file that holds it can be debugged;
one that does not is refused.

## The layout

```mermaid
flowchart TB
    subgraph header["Header"]
        magic["magic: BAZZCODE"] --> format["format version: u32"]
        format --> version["bazz version: text"]
        version --> length["body length: u64"]
        length --> sum["checksum of the body: u64"]
    end
    subgraph body["Body: five sections"]
        file["FILE: release or debug, names and texts"] --> symb["SYMB: symbols, namespaces"]
        symb --> type["TYPE: types, signatures"]
        type --> indx["INDX: index of declarations"]
        indx --> code["CODE: the units"]
    end
    header --> body
```

Every number is little-endian and has a fixed width. A section is its
4-letter tag, its length, and its bytes. Inside, `codec.rs` writes each
value the same simple way: text is its length then its bytes, a list is
its length then its elements, an enum is a tag byte then its fields.

Two choices make the file trustworthy:

- **Deterministic.** A `HashMap` gives its entries in a different order
  in every process, so a table is written sorted by key. The same program
  gives the same bytes, every time.
- **Checked when it is read.** The magic number says it is a bytecode
  file, the versions say this `bazz` can read it, and the checksum says
  nothing changed since it was written. Every read checks that the bytes
  are there, so a file cut short is an error, never a crash.

The two directions cannot disagree, because one macro writes both:
`codec_enum!(Op { 0 => Push(value), 1 => Integer(number, ty), ... })`
lists each variant's fields once, and from that list come the code that
writes them and the code that reads them back in the same order.

## Executables

An executable is a copy of `bazz` with the bytecode appended at its end,
followed by a 16-byte **trailer**: the length of the bytecode, and the
magic `BAZZEXE1`.

```mermaid
flowchart LR
    runtime["bazz (the runtime)"] --> padding["zero padding"]
    padding --> bytecode["bytecode"]
    bytecode --> trailer["trailer: length + BAZZEXE1"]
    trailer --> signature["code signature (macOS only)"]
```

Every time `bazz` starts, it looks at its own file for the trailer:

```mermaid
flowchart TD
    start["bazz starts"] --> look["read the end of its own file"]
    look --> found{"a trailer?"}
    found -->|no| cli["plain bazz: read the command line"]
    found -->|yes| load["load the bytecode before it"]
    load --> ok{"whole?"}
    ok -->|yes| run["run the program; every word is its argument"]
    ok -->|no| damaged["print why, exit 1"]
```

Why can a binary carry extra bytes at its end? A system loads an
executable by what its headers describe: the program headers of an ELF
file on Linux, the segments of a Mach-O file on macOS. Bytes after them
are never loaded; the program reads them itself, as a file.

Why `bazz` itself, and not a smaller runtime? A bytecode file runs only
on the `bazz` that wrote it, and the running `bazz` is the one binary sure
to be that version. There is nothing else to install or find.

### macOS signs every executable

On Apple Silicon, the kernel runs only signed code: the linker signs
every binary it makes, ad hoc, and the signature covers the file up to
where it starts. A binary with bytes appended after its signature still
runs, but the tools reject it, and it cannot be signed again: `codesign`
wants the last segment, `__LINKEDIT`, to reach the end of the file. So,
for a Mach-O runtime, `bazz build`:

1. removes the signature of its copy, with `codesign --remove-signature`;
2. appends the padding, the bytecode and the trailer, so the file ends on
   a multiple of 16 bytes, where `codesign` starts a signature;
3. grows `__LINKEDIT` to the new end of the file;
4. signs the file again, ad hoc, with `codesign --sign -`.

The new signature starts right after the trailer, so on macOS the trailer
ends where the signature starts: `payload_end` reads that place from the
`LC_CODE_SIGNATURE` load command. On Linux there is no signature, and the
trailer ends the file. An ad hoc signature names no developer, so the
executable runs on the machine that built it, as any program you compile
does; to give it to others, sign it with your own identity.

## Targets

An executable is a copy of a **runtime** for one target. Today the
runtime is the running `bazz`, so `bazz build` builds for the system it
runs on (`runtime_binary`). The plan for Bazzulto OS keeps the bytecode
and changes only the runtime: `bazz build --target` will take a runtime
built for Bazzulto on AArch64, installed with `bazz`, and append the same
bytecode to it. Native code, later, changes what an executable holds, not
how you build it.
