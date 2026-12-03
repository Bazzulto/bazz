# Projects and solutions

The pages before this one follow one program through the compiler. This
one is about the step before: finding the program. With one folder,
that is easy: every `.bazz` file in it. With a **solution** of several
**projects**, `bazz` first has to read their files, follow their
references, and decide what to check together and in which order. The
crate `bazz-project` does that; the rules are [spec chapter 21](../spec/21-projects-and-solutions.md).

```mermaid
flowchart LR
  file["Shapes.bazzsln"] --> toml["toml.rs: TOML to keys and values"]
  toml --> manifest["manifest.rs: the keys of each file"]
  manifest --> build["build.rs: projects in build order"]
  build --> unit["unit.rs: the files of a project and its references"]
  unit --> check["bazz_check::check"]
  check --> vm["bazz_vm::run"]
```

## Reading TOML without a library

A project file is TOML (**TOML**: a format of `key = value` lines). Bazz
uses no outside code, so `toml.rs` reads TOML itself, and only the part
the files need: strings, arrays and comments. It keeps the span of every
key and value, as the lexer does for tokens, so a mistake can be shown in
its line, with carets under it:

```text
error[E0103]: `kind` must be `exe` or `library`
 --> App/App.bazzproj:3:8
  |
3 | kind = "program"
  |        ^^^^^^^^^ this is "program"
```

That is the same `Diagnostic::render` that prints the mistakes of `.bazz`
files: a project file is just another source the renderer can point into.

`manifest.rs` then takes each key it knows and marks it. Whatever is left
is a key no file has (E0102), and a key that looks like a known one gets a
"did you mean" from the edit distance: the fewest one-letter changes
from one word to the other (`refrences` is one letter from `references`).

## The graph of references

Each project file lists the projects it references. Draw a box per
project and an arrow per reference, and you get a **graph**. `build.rs`
walks it depth first (docs/04-checker.md uses the same walk for import
cycles):

1. To visit a project, first visit every project it references.
2. Then add the project to the **build order**.

A project lands in the order only after all of its references, so the
order is a **topological order**: every arrow points to something earlier.
The walk keeps the path of projects it is inside of; meeting one of them
again is a cycle, E0105, and the path is the message:
`Drawing -> Shapes -> Drawing`.

Paths are compared by their real location on the disk
(`fs::canonicalize`), so `App/../Lib/Lib.bazzproj` and `Lib/Lib.bazzproj`
are one project, read once.

## A project is checked with its references

The checker knows nothing about projects. It takes a list of files and
checks them as one program. So `unit.rs` hands it, for a project, its own
files and those of every project it references, directly or not
(`Build::with_references`). The libraries come first, in build order.

How does `internal` then stay inside a library? Through two rules that
`unit.rs` checks on the parsed files, after the checker:

- a namespace is declared by one project only (E0112);
- every file of a library has a `namespace` line (E0113).

Chapter 11 already makes `internal` mean "this namespace". With one
namespace per project, that is also "this project", and the checker's
E0021 says `` `Square` is internal to Geometry `` with no change.

`bazz check` on a solution checks each project this way, in build order.
A library is read again with each project that uses it, and the same
message would come out each time, so each message is printed once.
Compiling each library once, to a file a later step reads, would be
faster; this is where `bazz build` takes over.

## Where to read the code

| File | What to look at |
|------|-----------------|
| `crates/bazz-project/src/toml.rs` | `Reader`: one method per piece of TOML |
| `crates/bazz-project/src/manifest.rs` | `Keys`: how unknown keys are found |
| `crates/bazz-project/src/build.rs` | `Loader::visit`: the depth-first walk, cycles, E0104 to E0111 |
| `crates/bazz-project/src/unit.rs` | `check`: the files of a project, E0112 and E0113 |
| `crates/bazz-project/src/templates.rs` | what `bazz new` writes |
| `crates/bazz-cli/src/projects.rs` | the commands |
