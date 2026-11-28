# Tests

The tests that matter most for a language are programs. A **golden test** is
a Bazz program next to the exact output it must produce. If a change to the
compiler changes that output by one character, the test fails, and you see
the difference.

The harness is `crates/bazz-cli/tests/golden.rs`.

## The format

Each test in `golden/` is a group of files with the same name:

| File | Required | Content |
|------|----------|---------|
| `NN-name.bazz` | yes | the program |
| `NN-name.out` | yes | the exact stdout; empty if the program prints nothing |
| `NN-name.err` | no | the exact stderr; its presence means the program must fail |

`NN` is a two-digit number, so the tests run in a stable order.

The harness runs `bazz run NN-name.bazz` from inside `golden/`, so file
names in diagnostics are the bare names, such as `08-compile-checks.bazz`.
It then checks three things:

1. stdout is exactly `.out`;
2. stderr is exactly `.err`, or empty when there is no `.err`;
3. the exit status is a failure when there is an `.err`, success otherwise.

## The tests today

Programs `01` to `08` were written while the language was designed, and their
expected output follows the spec.

- `01` to `04`, `06` and `07` run and print.
- `05-try-orelse-orpanic` prints five lines, then panics on purpose at line
  28. Its `.err` holds the expected panic message.
- `08-compile-checks` is broken on purpose. It prints nothing; its `.err`
  holds eight diagnostics in the [STYLE.md](../STYLE.md#the-format) format.
- `09-type-checks` is broken on purpose: nullable types, numbers, `const`,
  generics, `override` and `protected` visibility, static fields, unchecked
  results, shadowing and naming. Twelve errors and three warnings.
- `10-literal-errors` is broken on purpose: names and numbers that are
  rejected (E0006, E0007, and E0008 from the checker). Its last two lines are valid on purpose:
  C#-style `_` separators and `-9223372036854775808`.
- `11-feature-checks` is broken on purpose: doc comments, overloads,
  sized numbers, characters, enums and `switch`, `base` on an abstract
  method, accessor visibility, object initializers and a format template.
  Ten errors and two warnings.

Diagnostics are printed in source order, errors and warnings mixed, with a
blank line between two diagnostics. The `.err` files of `08` to `11` were
rendered with `Diagnostic::render`, not typed by hand.

Not implemented yet: running a program. `bazz run` checks it, prints the
diagnostics, and stops there. Until it can run programs, the test that
runs them all is marked `#[ignore]`; `cargo test -- --ignored` runs it
anyway. Three tests do run today:

1. every `.bazz` has its `.out`;
2. `bazz check` prints, for each program, exactly the diagnostics of its
   `.err` whose codes the compiler already reports (the list `IMPLEMENTED`
   in the harness): the compiler is built in phases, so a code of a later
   phase is left out of the comparison; a program without `.err` must get
   none;
3. a program that prints nothing and whose `.err` holds only implemented
   codes (today `09-type-checks`, `10-literal-errors` and
   `11-feature-checks`) runs, and its stderr must be exactly the `.err`.

## Writing the expected output

Never write `.out` and `.err` by guessing. Get them from a run you trust,
then read every line. For a new diagnostic, render it with
`Diagnostic::render` so the layout is exact. Mind the last line: a program
that ends with `Console.WriteLine` ends its output with a newline.
