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

### Added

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
  use of a deprecated declaration
  ([chapter 19](spec/19-stability.md#deprecation)).

### Fixed

- A class that inherits an interface method through a generic base no
  longer gets a false E0057.
- Assigning to a property declared in another file no longer stops the
  compiler.
