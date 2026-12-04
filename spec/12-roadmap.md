# 12. Roadmap

These features are decided but not part of the language yet.
Using one today is a compile error, so nobody writes code that silently
changes meaning later. When a feature lands, its section moves into the
chapter it belongs to.

## Dynamic objects: `new dynamic {}`

```bazz
var bag = new dynamic {}
bag.color = "red"        // fields are added while the program runs
bag.size = 3
```

[Anonymous types](08-anonymous-types-and-typeof.md) are fixed when they are
created. Sometimes you really need an object whose fields are only known at
run time, for example when you read a JSON document. `new dynamic {}` will
make such an object.

- It is **opt-in**: you write `dynamic`, so you always know when the
  compiler stops checking fields for you.
- It is **late-bound**: a field is looked up by name when the program runs,
  not when it compiles.
- It is backed by a dictionary (a table from names to values).

Today, `new dynamic {}` is error E0017.

Rejected alternative: structural typing, where any object with the right
fields fits a type. It does not mix well with nominal inheritance (types
that match by name, like `class Circle : Shape`) and it would make the type
checker much bigger.

## Format specifiers

`String.Format("\{0:N2}", x)` in C# formats a number with two decimals.
Bazz v1 templates hold only numbered placeholders, `{0}`, and the literal
braces `{{` and `}}` ([chapter 5](05-statements-and-expressions.md#formatting)).
Specifiers after a `:` come later, with `IFormattable`; until then,
`{0:N2}` is a brace that is not a placeholder (E0069, or a `FormatError`
for a template read while the program runs).

## More of the library

Chapters 13 to 18 describe the library of v1, and the compiler implements
all of it. These parts are decided to
come later, each when what it needs exists:

- **Streams** in `Bazzulto.IO`: `FileStream`, `StreamReader`,
  `StreamWriter` and `MemoryStream`, for more than the lines and the
  `FileWriter` of [chapter 24](24-streaming-files.md), with
  the enums `FileMode` and `FileAccess`
  ([chapter 13](13-the-bazzulto-namespace.md#open-and-closed-enums)); and
  `FileInfo`, `DirectoryInfo` and `DriveInfo`, as the BSL has them.
- **Patterns of file names** for `Directory.GetFiles`, such as `*.bazz`:
  `Directory.Glob` does it today ([chapter 25](25-globs.md)); the matcher
  moves into the BSL's Text module when that exists.
- **More of `Regex`**: groups that do not capture, named groups, lazy
  repetitions, looking ahead and behind. Each one is a mistake in a
  pattern today ([chapter 18](18-text.md#the-pattern-language)), so adding
  it changes no pattern that works.
- **`IComparable<T>` in the library**, implemented by `Duration` and
  `DateTime`, whose `CompareTo` exists already
  ([chapter 17](17-time.md)).
- **Cultures**: names of months and days in other languages, and numbers
  written the way a country writes them. Until then, the library has one
  culture, the invariant one: English names, and `.` before decimals.
- **Cryptographic randomness**, for passwords and keys, aligned with the
  BSL's crypto. `Random` is not for secrets
  ([chapter 15](15-math-and-random.md#seeds-and-determinism)).
- **More collections**: `LinkedList<T>`, `SortedDictionary<TKey, TValue>`,
  `SortedSet<T>` and `PriorityQueue<T, TPriority>`.

Each of these comes in a minor version of 1.x: it adds without breaking
([chapter 19](19-stability.md#what-a-minor-version-may-add)).
## Packages

A project references libraries by the path of their project file, in the
same solution ([chapter 21](21-projects-and-solutions.md)). References to
libraries published elsewhere, by name and version, with the rules of
Semantic Versioning deciding which versions fit, come after v1, with a
place to publish them.

## Concurrency

Bazz v1 programs are single-threaded. A concurrency model comes after v1.

## The compiler and the OS

The implementation grows in this order:

1. A tree-walking interpreter in Rust. Done, and replaced by step 2.
2. Bytecode and a virtual machine with a garbage collector. Done: `bazz
   run` compiles to bytecode and runs it, and `bazz build` writes the
   bytecode into an executable that runs without `bazz`
   ([chapter 20](20-building-programs.md)).
3. A native AArch64 backend.
4. Self-hosting: Bazz compiled by a compiler written in Bazz, once the
   language is stable. A compiler walks trees of nodes of many kinds;
   [type patterns](05-statements-and-expressions.md#type-patterns) are
   how Bazz code tells them apart.

Next to the compiler, `bazz doc` is built: it turns doc comments into
pages, for your programs and for the library, and checks that their
examples compile ([chapter 2](02-lexical-structure.md#pages-from-doc-comments)).

`bazz build --target` comes with the runtime for Bazzulto OS on AArch64:
the same bytecode, in a copy of a runtime built for Bazzulto, which calls
the Bazzulto Standard Library ([chapter 20](20-building-programs.md#targets)).
Native code (step 3) changes what an executable holds, not how you build
it.

Bazz is meant to fit Bazzulto OS closely. Programs will declare the
permissions they need (App Permission Model entitlements) in code, so the
compiler can write them into the signed manifest of the app.
