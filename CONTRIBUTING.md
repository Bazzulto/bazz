# Contributing to Bazz

Thank you for helping. Bazz is a learning project, so questions, small fixes
and "this was confusing" reports are as welcome as code.

## Build and test

You need Rust through [rustup](https://rustup.rs). The toolchain is pinned in
`rust-toolchain.toml`, so rustup picks the right version for you.

```bash
cargo build
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

CI runs the last three on every pull request. Run them before you push, and
your pull request will not bounce.

To run one crate's tests: `cargo test -p bazz-syntax`.

Unit tests live in a file of their own: `lexer.rs` ends with
`#[cfg(test)] mod tests;`, and its tests are in `lexer/tests.rs`. That keeps
each code file short enough to read in one sitting.

## Add a golden test

A golden test is a Bazz program plus its exact expected output. They live in
[tests/golden/](tests/golden/), and [tests/README.md](tests/README.md)
explains the format. To add one:

1. Write `tests/golden/NN-name.bazz`, with the next free number.
2. Write `NN-name.out` with the exact stdout. It may be empty.
3. If the program must fail, write `NN-name.err` with the exact stderr:
   the diagnostics, or the uncaught exception or fatal error with its
   stack trace.
4. Run `cargo test`. The harness runs every program with `bazz run` and
   compares stdout, stderr and the exit status. A program that expects a
   diagnostic of a checker phase not built yet is left out of the run
   until that phase lands (tests/README.md).

## Spec, tests and code change together

A change to the language is three changes in one pull request:

- the **spec** chapter in [spec/](spec/README.md) that describes the rule;
- a **test** that shows it: a golden test, a unit test, or both;
- the **code** that implements it, with comments that explain why.

A new diagnostic also needs a row in the code registry in
[STYLE.md](STYLE.md#the-code-registry). Docs and messages follow STYLE.md.

The spec is normative: it states decisions, never open questions. If
something is not decided, open an issue instead of writing it in the spec.

## The changelog

A change that someone who writes Bazz could notice (the language, the
library, a diagnostic code, the `bazz` command) adds a line under
`[Unreleased]` in [CHANGELOG.md](CHANGELOG.md), in the same pull request.
The top of that file says how. After 1.0, a change must also keep the
promise of [spec chapter 19](spec/19-stability.md): if it could break a
program that compiles today, it waits for 2.0, or deprecates first.

## Commits

- **Atomic**: one logical change per commit. A commit that fixes a bug and
  renames a module is two commits.
- **One sentence**: the message is a single sentence in English that says
  what the commit does. Nothing after it.
- **No trailers**: no `Co-Authored-By`, no "Generated with", no session
  links, no sign-offs of any kind.

Good: `Add the Span type with line and column lookup.`

## Issues and RFCs

- **Bugs and small improvements**: open an issue. Say what you did, what you
  expected and what happened. A short `.bazz` file is the best bug report.
- **Language changes**: open an issue labelled `rfc` first. Describe the
  problem, show code before and after, and list the alternatives you
  considered. Once the owner accepts it, the spec, tests and code change
  together, as above.

Bazz is part of the [Bazzulto organization](https://github.com/Bazzulto) on
GitHub.
