# CLAUDE.md

Bazz is the programming language of Bazzulto OS; this repo is its compiler,
`bazz`, written in Rust (stable, edition 2021, std only, zero dependencies,
one thread of execution, no OS-specific code; it will also be built for
aarch64-unknown-linux-musl and run inside Bazzulto). The one thread that
runs a program is not the main thread: `bazz-vm` makes it with a stack
sized from the system's stack limit (`crates/bazz-vm/src/stack.rs`).

## Map

- `crates/bazz-syntax/`: `span.rs`, `token.rs`, `diagnostic.rs` (the
  renderer for every error), `lexer.rs`, `ast.rs` (with `ast/dump.rs`) and
  `parser.rs` (with one file per part of the grammar in `parser/`). The
  module plan is in `src/lib.rs`.
- `crates/bazz-check/`: the checker, built in phases (plan in
  `src/lib.rs`): `collect.rs` and `naming.rs` (phase A), then `imports.rs`,
  `hierarchy.rs`, `lookup.rs` and `resolve.rs` (phase B, names), then
  `typecheck.rs` with `typecheck/` (phase C, types), then `flow.rs` with
  `flow/` (phase D, flow: definite assignment, missing `return`), then
  `deprecation.rs` (phase E, W0013 for uses of a `- Deprecated` declaration).
  docs/04-checker.md explains it.
- `crates/bazz-vm/`: the runtime (plan in `src/lib.rs`): `value.rs`,
  `object.rs`, `heap.rs` (mark-and-sweep GC), `stack.rs` (the size of the
  program's stack), and `vm.rs` with `vm/` (step 2, the bytecode compiler
  in `vm/compiler.rs` and the machine that runs it in `vm/run.rs`; step 1,
  the tree-walker, is gone). docs/05-interpreter.md explains the runtime,
  docs/06-vm.md the compiler and the machine. `vm/bytecode_file.rs` (with
  `bytecode_file/codec.rs`) writes a compiled program to bytes and reads
  it back, in a debug or a release kind: release leaves out the source
  text, positions and variable names (docs/07-executables.md).
  `vm/debug.rs` (with `debug/inspect.rs` and `debug/expression.rs`) is the
  debugger: the loop is compiled twice (`run_loop::<DEBUG>`), so a program
  that is not debugged runs code with no debugger in it; the compiler
  writes `DebugInfo` (statement starts, variable scopes) beside the spans,
  and a debug build keeps it. The
  library at run time is `vm/library.rs` with `vm/library/natives/`,
  one Rust function per member declared in `library/`. Beside the VM,
  one module per library area, plain Rust with no Bazz values:
  `time.rs` (chapter 17), `regex.rs` (18), `child.rs` (22, the program
  `Process.Start` runs), `signal.rs` (23, terminals and signals),
  `glob.rs` (25), `cmdline.rs` (27) and `state.rs`, what the classes of
  the library keep in Rust (tables, queues, builders, compiled regexes).
- `crates/bazz-project/`: projects and solutions (plan in `src/lib.rs`):
  `toml.rs`, `manifest.rs` (the keys), `build.rs` (references, build
  order), `unit.rs` (the files of a project, checked with its references),
  `templates.rs` (`bazz new`). docs/08-projects.md explains it.
- `crates/bazz-cli/`: the `bazz` binary; `command_line.rs` reads the
  command lines of `run` and `build`, `executable.rs` writes and finds the
  bytecode an executable carries, `projects.rs` holds the project
  commands, `doc.rs` is `bazz doc` (Markdown pages from `///` comments,
  and `--check`, which compiles every example), `debug.rs` (with
  `debug/server.rs`, `launch.rs` and `json.rs`) is `bazz debug`, a Debug
  Adapter Protocol server over stdio or `--port` that any editor can
  drive (spec chapter 20, "Debugging"); `tests/debug.rs` drives it as a
  DAP client; `tests/golden.rs` is the
  golden harness, `tests/build.rs` tests `bazz build` (also release and
  debug), `tests/projects.rs` the projects, `tests/doc_command.rs`
  `bazz doc`, and `console.rs`, `process.rs`, `signals.rs`,
  `terminal.rs` and `spec_examples.rs` the library areas and the spec's
  examples.
- `library/Bazzulto/`: the standard library, declared in Bazz with `///`
  docs and no bodies, one file per type (folders for `Collections`,
  `CommandLine`, `Diagnostics`, `IO`, `Text`). The checker reads its
  signatures, `bazz doc` its pages, and the VM binds each member by
  key. A `- Deprecated` section in a doc comment deprecates a member
  (W0013). `docs/design/standard-library.md` is its scope.
- `website/`: the Astro site; `npm run build` runs `scripts/sync.mjs`
  (copies spec and docs, runs `bazz doc --library`), then `astro build`.
- `.github/workflows/`: `ci.yml` (fmt, clippy, test), `website.yml`
  (Pages) and `release.yml` (on a `v*` tag: builds `bazz` for macOS and
  Linux, tarballs with SHA-256, a GitHub release). The tag must equal the
  workspace `version`, and CHANGELOG.md needs its section.
- `spec/`: the language reference, 27 numbered chapters, index in
  `README.md`. Chapter 19 is the stability promise: check a change
  against it, and add a line to `CHANGELOG.md` for anything users see.
- `tests/golden/`: `NN-name.bazz` + `.out` (+ `.err`); `tests/projects/`:
  sample solutions; `tests/new/`: `bazz new` snapshots. See
  `tests/README.md`.
- `STYLE.md`: voice and tone, comments, diagnostics, the error code registry.

## Commands

```bash
cargo build
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo run -p bazz-cli -- check tests/golden/08-compile-checks.bazz
cargo run -p bazz-cli -- run tests/golden/02-classes.bazz
```

All four of the first commands must pass before a change is done.

## Rules

- Tone: follow STYLE.md. Didactic and friendly, second person, the why
  before the what, examples first, short sentences, active voice, English.
- Bazz naming follows C# (spec/02-lexical-structure.md, "Naming"):
  PascalCase for classes, interfaces, functions, methods, library properties
  and the library (`Console.WriteLine`, `Int.Parse`, `.Map`, `.Length`); camelCase for local
  variables, parameters and fields; UPPER_CASE for constants (`MAX_SIZE`).
  Every Bazz example must follow it. Class members default to private, so
  examples mark members `public` when code outside the class uses them.
- Comments teach: every file starts with a `//!` role line; explain why.
- Diagnostics: build them with `Diagnostic` and render with
  `Diagnostic::render`. Every new code gets a row in the STYLE.md registry
  and a test. Codes never change meaning and are never reused.
- Spec, tests and code change together, in the same change.
- Unit tests live in their own file: `foo.rs` ends with `#[cfg(test)] mod tests;`
  and the tests go in `foo/tests.rs`, so the code file stays short.
- Diagrams in docs and spec are Mermaid, never text art (STYLE.md, Diagrams).
- The spec is normative: it states decisions, never open questions.
  Undecided points go to the owner, not into the spec.
- The lexer is built step by step by the owner: do not write ahead of the
  current TODO step unless asked.
- Commits: atomic, one-sentence messages, nothing after the sentence.
- Never add attribution trailers anywhere: no `Co-Authored-By`, no
  "Generated with", no session links, in commits, PRs or files.
