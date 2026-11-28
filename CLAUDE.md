# CLAUDE.md

Bazz is the programming language of Bazzulto OS; this repo is its compiler,
`bazz`, written in Rust (stable, edition 2021, std only, zero dependencies,
single-threaded, no OS-specific code; it will also be built for
aarch64-unknown-linux-musl and run inside Bazzulto).

## Map

- `crates/bazz-syntax/`: `span.rs`, `token.rs`, `diagnostic.rs` (the
  renderer for every error), `lexer.rs`, `ast.rs` (with `ast/dump.rs`) and
  `parser.rs` (with one file per part of the grammar in `parser/`). The
  module plan is in `src/lib.rs`.
- `crates/bazz-check/`: the checker, built in phases (plan in
  `src/lib.rs`): `collect.rs` and `naming.rs` (phase A), then `imports.rs`,
  `hierarchy.rs`, `lookup.rs` and `resolve.rs` (phase B, names), then
  `typecheck.rs` with `typecheck/` (phase C, types); flow is next.
  docs/04-checker.md explains it.
- `crates/bazz-vm/`: interpreter, later bytecode VM and GC (empty, planned).
- `crates/bazz-cli/`: the `bazz` binary; `tests/golden.rs` is the harness.
- `spec/`: the language reference, 13 numbered chapters, index in
  `README.md`.
- `tests/golden/`: `NN-name.bazz` + `.out` (+ `.err`); see `tests/README.md`.
- `STYLE.md`: voice and tone, comments, diagnostics, the error code registry.

## Commands

```bash
cargo build
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test -- --ignored        # golden programs, once `bazz run` works
cargo run -p bazz-cli -- check tests/golden/08-compile-checks.bazz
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
