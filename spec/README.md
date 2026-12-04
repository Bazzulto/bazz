# The Bazz language reference

This is the reference for Bazz as it stands today: what the language is, not
what the compiler can do yet. It is normative: it states decisions, never
open questions. A topic that is not decided yet is simply not here.

Start with the overview. Each chapter builds on the ones before it, so
reading them in order works well. If you only want to see code, the programs
in [tests/golden/](../tests/golden/) show every feature in action.

1. [Overview](01-overview.md): what Bazz is, its goals, and a first program.
2. [Lexical structure](02-lexical-structure.md): tokens, names and the
   naming rule, comments and doc comments, characters, automatic
   semicolons, string interpolation.
3. [Types and inference](03-types.md): the built-in types, sized numbers,
   `Char`, `Range`, `Object` and equality, and how Bazz finds the type of a
   variable.
4. [Declarations](04-declarations.md): `var`, `const`, functions, their
   return types, and overloading.
5. [Statements and expressions](05-statements-and-expressions.md): control
   flow, iteration, `defer`, operators, `switch`, type patterns and
   `is`, lambdas, lists, and a first look at the library.
6. [Classes](06-classes.md): inheritance, abstract and override, interfaces
   and their static methods, constructors, `readonly`, `static`,
   properties, indexers, structs and enums.
7. [Generics](07-generics.md): classes and functions with type parameters,
   constraints with `where`, and static methods called through a type
   parameter.
8. [Anonymous types and typeof](08-anonymous-types-and-typeof.md): objects
   without a class, and looking at types while the program runs.
9. [Errors](09-errors.md): `Error` and its classes, `throw`, the `try`
   expression and its result, `OrElse`, `OrThrow`, `MapError`.
10. [Exceptions](10-exceptions.md): how a thrown Error travels: `try`,
    `catch` and `finally`, unwinding, `throws`, uncaught exceptions, the
    fatal errors that stop a program, and the built-in exceptions with
    their messages.
11. [Namespaces, imports and visibility](11-namespaces-and-visibility.md):
    how files fit together and who can see what.
12. [Roadmap](12-roadmap.md): `new dynamic {}`, the parts of the library
    that come later, and what comes after v1.
13. [The Bazzulto namespace](13-the-bazzulto-namespace.md): the library
    every program has: `Object`, the built-in types, `IEnumerable<T>`,
    `IParsable<T>`, `Console`, `Debug`, `Error` and its classes, with their
    members, and open and closed enums.
14. [Collections](14-collections.md): `Dictionary<TKey, TValue>`,
    `Set<T>`, `Queue<T>` and `Stack<T>`, keys, and the order of iteration.
15. [Math and Random](15-math-and-random.md): the functions of `Math`,
    how exact they are, and seeded, repeatable random numbers.
16. [Files and the environment](16-files-and-the-environment.md): `File`,
    `Directory`, `Path` and `IOError`; `Environment`, the arguments a
    program gets from `bazz run`, and exit codes.
17. [Time](17-time.md): `Duration`, `DateTime` in UTC, `Date` and
    `Time`, time zones and `DateTimeLocal`, and `Stopwatch`.
18. [Text](18-text.md): `StringBuilder`, and `Regex` with its pattern
    language.
19. [Stability](19-stability.md): what Bazz 1.0 promises to every later
    1.x, what needs 2.0, versions, deprecation with `- Deprecated`, and
    why there are no editions.
20. [Building programs](20-building-programs.md): `bazz build`,
    executables that run without `bazz`, bytecode files and the versions
    that read them, and targets.
21. [Projects and solutions](21-projects-and-solutions.md): project and
    solution files, exe and library, references and the build order,
    what crosses from one project to another, and `bazz new`.
22. [Processes](22-processes.md): `Process`, `ProcessStartInfo` and
    `ProcessResult` in `Bazzulto.Diagnostics`: running another program
    without a shell, capturing or inheriting its streams, and timeouts.
23. [The terminal and signals](23-terminal-and-signals.md): `Terminal`
    and `TerminalColor`, color only where it is wanted, and
    `Environment.OnInterrupt` for Ctrl-C and termination.
24. [Reading and writing a piece at a time](24-streaming-files.md):
    `File.ReadLines`, `Console.ReadLines`, `LineReader` and `FileWriter`.
25. [Globs](25-globs.md): `Path.Match` and `Directory.Glob`.
26. [JSON](26-json.md): `JsonNode` and its kinds in `Bazzulto.Text.Json`,
    a strict reader, and a writer.
27. [The command line](27-command-line.md): `Command` and `ParseResult`
    in `Bazzulto.CommandLine`: flags, options, positional arguments, and
    generated help.

## How this reference changes

The spec, the tests and the compiler change together. A change to the
language updates its chapter, adds or updates a golden test, and changes the
code, all in one pull request. See [CONTRIBUTING.md](../CONTRIBUTING.md).

The words "must", "cannot" and "is a compile error" are rules: a program that
breaks them does not run. Error codes such as `E0012` are listed in
[STYLE.md](../STYLE.md#the-code-registry).
