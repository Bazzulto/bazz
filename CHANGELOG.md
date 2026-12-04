# Changelog

Every change to Bazz that you could notice goes here: to the language, its
library or the `bazz` command. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions
follow [Semantic Versioning](https://semver.org), as
[spec chapter 19](spec/19-stability.md) explains.

How to use this file:

- A change that you could notice adds a line under `[Unreleased]`, in the
  same pull request, in one of these groups: **Added**, **Changed**,
  **Deprecated**, **Removed**, **Fixed**, **Security**. A refactor, a
  test or a comment does not.
- A line says what changed for someone who writes Bazz, and names the
  spec chapter or the error code: "Added `Set<T>.UnionWith`
  ([chapter 14](spec/14-collections.md))."
- A fix that makes the compiler reject code it accepted before goes under
  **Fixed**, with the rule it enforces and its error code.
- A deprecation names the replacement; a removal, which only a major
  makes, names the version that deprecated it.
- A release renames `[Unreleased]` to its version and date,
  `## [1.1.0] - 2027-03-01`, and opens a new, empty `[Unreleased]`.

## [Unreleased]

## [0.2.0] - 2026-12-04

### Added

- `bazz lsp` serves the Language Server Protocol on standard input and
  output: diagnostics with their codes and help, hover with `///` docs
  (library members too), go to definition, completion (keywords, locals,
  members by inferred type, namespaces after `import`), the outline of a
  file and signature help. It works with any editor that has an LSP
  client, finds the program as `bazz check` does and reads unsaved text
  ([editor support](website/src/content/docs/tools/editor-support.md)).
- The Bazz extension for VS Code (`editors/vscode`): highlighting,
  snippets, `.bazzproj` and `.bazzsln` highlighting, the language server,
  Run, Check and Build commands, a `bazz` task type and the `$bazz`
  problem matcher. Its `.vsix` is built by CI and attached to each
  release.
- The Bazz logo, a peach, drawn for the project (`assets/logo`).
- `bazz debug`, a Debug Adapter Protocol server over standard input and
  output or, with `--port`, a local TCP port, so any editor that speaks DAP
  can debug a Bazz program: line, conditional and hit-count breakpoints,
  step over, in and out, pause, breakpoints on exceptions, the stack,
  variables with their fields and elements, and `evaluate`. A release build
  cannot be debugged ([chapter 20](spec/20-building-programs.md#debugging)).
- In the debugger, `evaluate` (watch, hover, the debug console and
  conditions) reads `Environment.Args` (with `Length` and `[i]`),
  `Environment.ExitCode`, the static fields and constants of any class,
  names qualified by their namespace (`MyApp.Settings.Name`), and the
  computed properties of objects and classes, which it runs under a
  guard: an instruction budget, no breakpoints, an error as the answer
  and the machine put back. The Variables view has an Environment scope
  and a Statics scope, and lists computed properties as lazy variables.
  The launch attribute `evaluateGetters: false` turns the running of
  properties off ([chapter 20](spec/20-building-programs.md#debugging)).
- The VS Code extension debugs Bazz with F5, through `bazz debug`
  (`editors/vscode`).

### Changed

- The bytecode file has format version 3, which holds what a debugger
  needs in a debug build; bytecode files built by 0.1.0 are built again
  ([chapter 20](spec/20-building-programs.md#bytecode-files-and-versions)).

### Fixed

- `bazz run -- list`, with no program before the `--`, runs the project of
  the current folder with `list` as its argument, as `bazz help` says,
  instead of printing the usage
  ([chapter 16](spec/16-files-and-the-environment.md#how-a-program-gets-its-arguments)).

## [0.1.0] - 2026-12-03

The first release: the language, its library and the `bazz` command as
the [spec](spec/README.md) describes them. Before 1.0 the
[stability promise](spec/19-stability.md#versions) does not hold yet.

### Added

- `bazz build --release` holds no source text, no file names, no
  positions and no variable names, and a runtime error of such a program
  prints its class and message and says it is a release build, with no
  stack trace; a debug build, the default, keeps them
  ([chapter 20](spec/20-building-programs.md#release-and-debug-builds)).
- `bazz doc` lists the Errors of a namespace apart from its classes on the
  namespace page.
- Release archives of `bazz` for macOS and Linux, with their SHA-256
  checksums, built from each `v*` tag.
- `Bazzulto.Collections`: `Dictionary<TKey, TValue>`, `Set<T>`, `Queue<T>`,
  `Stack<T>` and `KeyNotFoundError`, with insertion order and loops that
  see changes ([chapter 14](spec/14-collections.md)).
- `Math` and `Random` (SplitMix64 seeding, xoshiro256\*\*: the seed 42 gives
  the same numbers everywhere) ([chapter 15](spec/15-math-and-random.md)).
- `File`, `Directory`, `Path` and `IOError` in `Bazzulto.IO`, and
  `Environment`: arguments, variables, `ExitCode` and `Exit`
  ([chapter 16](spec/16-files-and-the-environment.md)).
- `bazz run` hands the program arguments to `Environment.Args` by the rules
  of chapter 16, also for a project or a solution; `bazz build` executables
  and `.bzc` files get their arguments from the system and end with the
  program's exit code ([chapter 20](spec/20-building-programs.md)).
- `Duration`, `DateTime`, `Date`, `Time`, `Timezone`, `DateTimeLocal`,
  `DayOfWeek`, `Stopwatch` and `Time.Sleep`: UTC instants with nanosecond
  precision, IANA and POSIX time zones, `Format` and strict `Parse`
  ([chapter 17](spec/17-time.md)).
- `Bazzulto.Text`: `StringBuilder`, and `Regex` with `Match`, whose search
  takes at most pattern length times text length
  ([chapter 18](spec/18-text.md)).
- `Process`, `ProcessStartInfo` and `ProcessResult` in
  `Bazzulto.Diagnostics`: run another program with no shell, capture or
  inherit its streams, write to its input, and give it a timeout
  ([chapter 22](spec/22-processes.md)).
- `Terminal` and `TerminalColor`: is a stream a terminal, how big is it,
  and color only where it is wanted; `Environment.OnInterrupt` runs a
  function for Ctrl-C and termination at the safe points of the program,
  also while it reads, sleeps or waits for a process, and a program
  without a handler ends as it always did
  ([chapter 23](spec/23-terminal-and-signals.md)).
- `File.ReadLines`, `Console.ReadLines`, `LineReader` and `FileWriter`:
  files and the standard input a line at a time, and files written a piece
  at a time ([chapter 24](spec/24-streaming-files.md)).
- `Path.Match` and `Directory.Glob`: globs with `*`, `?`, `[...]` and `**`
  ([chapter 25](spec/25-globs.md)).
- `Bazzulto.Text.Json`: `JsonNode`, `JsonObject`, `JsonArray` and
  `JsonValue`, a strict reader and a compact or indented writer
  ([chapter 26](spec/26-json.md)).
- `Bazzulto.CommandLine`: `Command` and `ParseResult` read flags, options
  and positional arguments, and write the help
  ([chapter 27](spec/27-command-line.md)).
- A guide to signing and notarizing a tool for other Macs
  ([distributing on macOS](docs/guides/distributing-on-macos.md)).
- `Console.ReadLine`, `Console.WriteError`, `Console.WriteErrorLine` and
  `ArgumentError` ([chapter 13](spec/13-the-bazzulto-namespace.md)).
- The language and its library as the [spec](spec/README.md) describes
  them, with `bazz check` and `bazz run`.
- `bazz --version`, which prints the version of the language, its library
  and the compiler, one number
  ([chapter 19](spec/19-stability.md#versions)).
- The stability promise of Bazz 1.0
  ([chapter 19](spec/19-stability.md)).
- The `- Deprecated` section of a doc comment, and warning W0013 for every
  use of a deprecated declaration, also one of the library's, such as a
  member of `String` or a constructor of `IndexError`
  ([chapter 19](spec/19-stability.md#deprecation)).

### Fixed

- A function that returns nothing, passed to a callback whose result is a
  type parameter, such as `U` of `Run<U>(f: () => U)`, no longer gets
  E0046 for that `U` ([chapter 7](spec/07-generics.md#generic-functions-and-methods)).
- A class that inherits an interface method through a generic base no
  longer gets a false E0057.
- Assigning to a property declared in another file no longer stops the
  compiler.
