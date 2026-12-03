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
| `NN-name.in` | no | the standard input of the program; without it, the program reads nothing |

`NN` is a two-digit number, so the tests run in a stable order.

The harness runs `bazz run NN-name.bazz` from inside `golden/`, so file
names in diagnostics are the bare names, such as `08-compile-checks.bazz`.
It then checks three things:

1. stdout is exactly `.out`;
2. stderr is exactly `.err`, or empty when there is no `.err`;
3. the exit status is a failure when there is an `.err`, success otherwise.

## The tests today

Programs `01` to `08` were written while the language was designed, and their
expected output follows the spec. `04` to `06` were rewritten when Bazz
moved to one failure model (spec chapter 9).

- `01` to `03` and `07` run and print.
- `04-errors` runs and prints: a function marked `throws` that throws,
  handled with `try` and `catch` by class, received as a value with the
  `try` expression, passed on with `throw err`, a result kept whole, and
  Errors kept in a List as ordinary values.
- `05-try-orelse-orthrow` prints five lines with `OrElse`, `MapError` and
  `OrThrow`, then throws on purpose at line 30 with `.OrThrow`, and
  nothing catches it. Its `.err` holds the uncaught exception and its
  stack trace.
- `06-throwing-constructor` runs and prints: a constructor marked
  `throws`, a derived constructor whose base can throw, and both taken by
  the `try` expression.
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
- `12-members-and-values` runs and prints: enums with methods and
  `FromInt`, struct copies and equality, properties of the three shapes,
  an indexer, `switch`, a generic class and `typeof(T)`, a class of your
  own in `for`, a `static readonly` field, `params`, `defer`, the Int to
  Float conversion, sized numbers, Ranges and `String.Format`. Its output
  was checked line by line against the spec.
- `13-construction-order` prints the order in which an object is built,
  `typeof(T)` in a generic base and a generic function, and closures made
  in a loop, then throws on purpose: a base constructor calls an override
  that reads a field not set yet. Its `.err` holds the `UnsetFieldError`
  of spec chapter 10, with its stack trace.
- `14-exceptions` runs and prints: a built-in exception caught by its
  class, `catch (e: Error)` taking every class, `finally` on a normal and
  on an exceptional way out, deferred calls while an exception unwinds,
  `throw` alone, the `try` expression and `throw err` after it, and
  `.OrThrow` with its `Inner`.
- `15-uncaught-exception` prints, then throws an `IndexError` nobody
  catches, through a lambda that `Map` calls: the deferred call and the
  `finally` on its way run first. Its `.err` holds the stack trace.
- `16-throws-checks` is broken on purpose: one mistake for each
  diagnostic of exceptions, E0071 to E0076.
- `17-call-stack-full` recurses without end, inside a `try`: the fatal
  error of a full call stack, which no `catch` takes and no `finally`
  sees. Its `.err` holds the trace, cut to its two ends.
- `18-error-classes` runs and prints: error classes of your own, derived
  from `Error`, from one of yours and from `IndexError`, with fields,
  methods and a `ToString`, caught by their class and by a base, and
  carried by `try` and `.OrThrow`.
- `19-flow-checks` is broken on purpose: one mistake for each diagnostic
  of flow analysis (phase D): a missing `return` (E0078), a variable read
  before it is assigned in a `catch`, after a loop and in a lambda, a
  `new` that leaves a field unset (E0013), `defer` in the script (E0080),
  `break` in a lambda (E0079), a script variable with no value read from
  a function, a `base(...)` that leaves an auto property of the base
  unset (E0013), and code after a `return` (W0012).
- `20-static-interface-members` runs and prints: a class that implements
  `IParsable<T>` with a static `Parse`, a generic function and a generic
  class that call `T.Parse`, run with that class, `Int`, `Byte`,
  `Float`, `Bool`, `Char` and `Int32`, and the `FormatError` and
  `ConversionError` of the library's `Parse`, word for word.
- `21-type-patterns` runs and prints: a small calculator that walks an
  expression tree with type patterns, in `switch` arms with and without
  a name, with `when` guards, and with `is` joined by `&&`; then a List
  of `Object?` told apart by type, `List<Int>` from `List<String>`, and
  `null` in an arm of its own.
- `22-pattern-checks` is broken on purpose: one mistake for each
  diagnostic of type patterns, E0082 to E0086.
- `30-dictionary`, `31-set` and `32-queue-stack` run and print: the
  collections of `Bazzulto.Collections` (spec chapter 14), their insertion
  order, loops over a collection that changes, and their errors.
- `33-random` and `34-math` run and print: `Random` with the seed 42 of
  spec chapter 15, and every group of `Math` functions.
- `35-files`, `36-paths` and `37-environment` run and print: a round trip
  of text, lines and bytes in a folder the program makes itself, `Path`,
  and the environment variables (spec chapter 16). A program that writes
  files works in the folder `BAZZ_SCRATCH` names, which the harness sets
  for each run.
- `38-dates-and-times`, `39-time-zones` and `40-time-errors` run and print:
  month-end and leap-year arithmetic, zones given by name or by POSIX
  rule, the rules for skipped and repeated times, and every error of
  chapter 17.
- `41-regex` and `42-string-builder` run and print: captures, `Replace`,
  `Split`, and `StringBuilder` (spec chapter 18).
- `43-readline` reads its standard input from `43-readline.in`
  (spec chapter 13, `Console.ReadLine`).
- `50-processes` and `51-process-streams` run and print: programs started
  without a shell, their captured output and exit codes, the streams a
  program writes to, and the failures of starting one (spec chapter 22).
- `52-terminal` and `53-interrupt` run and print: `Terminal` with
  `NO_COLOR` set, so its colors are left out everywhere, and a handler for
  `Environment.OnInterrupt` that never fires and is replaced by a second one
  (spec chapter 23). Sending a real signal needs another process, so
  `crates/bazz-cli/tests/signals.rs` does it.
- `54-lazy-lines`, `55-incremental-writer` and `56-globs` run and print:
  a big file read and written a line at a time, a loop that stops and
  resumes, and `Path.Match` and `Directory.Glob` over a folder the program
  makes (spec chapters 24 and 25). `54-lazy-lines.in` is its input.
- `57-json-read` and `58-json-write` run and print: the strict reader, the
  errors it gives with their line and column, and the compact and indented
  writer (spec chapter 26).
- `59-command-line` and `60-command-help` run and print: a tool defined
  with `Bazzulto.CommandLine`, read against many argument lines, its help
  text at two widths, and the mistakes of defining a command
  (spec chapter 27).
- `61-cli-tool` is a small real tool: it reads its arguments with
  `Bazzulto.CommandLine`, prints its help, finds files with a glob, counts
  their lines and the lines of `61-cli-tool.in` one at a time, writes
  JSON, and ends with exit code 2 and a line in `61-cli-tool.err`.

Diagnostics are printed in source order, errors and warnings mixed, with a
blank line between two diagnostics. The `.err` files of `08` to `11`,
`16`, `19` and `22` were rendered with `Diagnostic::render`, not typed by hand.

The harness runs four tests:

1. every `.bazz` has its `.out`;
2. `bazz check` prints, for each program, exactly the diagnostics of its
   `.err` whose codes the compiler already reports (the list `IMPLEMENTED`
   in the harness): the compiler is built in phases, so a code of a later
   phase is left out of the comparison; a program without `.err` must get
   none;
3. a program that prints nothing and whose `.err` holds only implemented
   codes (today `08-compile-checks`, `09-type-checks`,
   `10-literal-errors`, `11-feature-checks`, `16-throws-checks`,
   `19-flow-checks` and `22-pattern-checks`) runs, and its stderr must be exactly the `.err`;
4. every program runs with `bazz run`, and the three checks above hold:
   stdout, stderr and the exit status. A program whose `.err` expects a
   code of a later checker phase is left out until that phase lands.
   Today every phase has landed, so every program runs.

These Rust tests run `bazz` as a program where a golden program cannot:
`crates/bazz-cli/tests/process.rs` (inherited output, Ctrl-C while waiting
for a program), `signals.rs` (SIGINT and SIGTERM while a program sleeps,
reads or loops), `terminal.rs` (pipes, and a real terminal where `script`
gives one), and `spec_examples.rs` (every ```bazz block of chapters 18 and
22 to 27 passes `bazz check`). The machine's own tests of the library are in
`crates/bazz-vm/src/vm/tests/` (`commandline.rs`, `streaming.rs`) and next to
the code (`cmdline/tests.rs`, `glob/tests.rs`, `natives/json/tests.rs`).

`crates/bazz-cli/tests/build.rs` builds every program that runs and
whose `.err` holds no diagnostic with `bazz build`, both to a `.bzc`
bytecode file and to an executable, and checks that each prints exactly
its `.out` and `.err` and ends as expected (spec chapter 20).

`crates/bazz-vm` also runs every program that does not fail to compile
with a heap that collects before every allocation, to catch a value the
virtual machine forgot to keep alive (docs/06-vm.md, "The roots of the
garbage collector").
That includes the programs that end with an uncaught exception or a fatal
error.

## Projects

`tests/projects/` holds sample solutions; `crates/bazz-cli/tests/projects.rs`
is their harness. Each folder is one case, with a `.bazzsln` at its root
and these expected files, all optional:

| File | Content |
|------|---------|
| `check.err` | the exact stderr of `bazz check`, typed in the folder |
| `run.out` | the exact stdout of `bazz run` |
| `run.err` | the exact stderr of `bazz run` |

A missing file means "prints nothing". A command with an expected stderr
must fail; one without must succeed.

- `shapes` is the sample of spec chapter 21: an exe that uses a library's
  public class and function, while the library keeps a constant and a
  function internal. It checks clean and runs.
- `internal-access` calls the library's internal `Square` from the exe:
  E0021.
- `cycle` has two libraries that reference each other: E0105.
- `malformed` has a project file with a bad version, a bad kind and a
  misspelled key: two E0103 and an E0102.

`tests/new/` is what `bazz new sln Shapes`, `bazz new console App`,
`bazz new library Geometry` and `bazz sln add` write, file by file. The
harness writes them in a fresh folder, compares every file, then checks
and runs the result.

Every other mistake of a project or solution file, E0100 to E0113, has a
unit test in `crates/bazz-project`.

## Writing the expected output

Never write `.out` and `.err` by guessing. Get them from a run you trust,
then read every line. For a new diagnostic, render it with
`Diagnostic::render` so the layout is exact. Mind the last line: a program
that ends with `Console.WriteLine` ends its output with a newline.

## The pages of `bazz doc`

`doc/` holds a snapshot test of `bazz doc` (spec chapter 2, "Doc
comments"). `doc/input/` is a small program with doc comments on every
kind of declaration, and `doc/expected/` holds the exact pages `bazz doc`
makes for it, plus the library's page of `Range`. The test is in
`crates/bazz-cli/src/doc/tests.rs`: it makes the pages again and compares
them, byte for byte.

When you change the pages on purpose, run the tests with `BAZZ_BLESS=1`.
The snapshot is written again, and `git diff tests/doc/expected` shows
what changed, for you and for the review.

The same tests compile every ` ```bazz ` example in the library's doc
comments (`bazz doc --check --library`), so an example that stops
compiling fails `cargo test`.
