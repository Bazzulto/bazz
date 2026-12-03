# The Bazz standard library: scope

Status: **draft for review**. This is a design document, not the spec. Once
the owner approves it, the decided parts move into the spec and into
`library/`.

Chapters 14 to 18 of the spec now decide the collections, `Math`,
`Random`, `Bazzulto.IO`, `Environment`, time and `Bazzulto.Text`. Where
this page and the spec differ, the spec wins. The differences from the
tables below: `Dictionary<TKey, TValue>`, `Set<T>` (not `HashSet<T>`),
`Queue<T>` and `Stack<T>` live in `Bazzulto`, next to `List<T>`, not in
`Bazzulto.Collections`; `Dictionary.TryGet` is `GetOrNull`; `TimeSpan` is
`Duration`, the BSL's name; `Stopwatch` lives in `Bazzulto`, next to
`Debug`; `Regex` is in v1; and streams, `FileInfo` and `DirectoryInfo` come
later (spec chapter 12).

## Where it lives and how it is built

The standard library lives in this repo, in `library/`, one folder per
namespace (`library/Bazzulto/`, `library/Bazzulto/Collections/`, ...). The
compiler adds it to every program, and the namespace `Bazzulto` is imported
implicitly.

Each type is written in one of two ways:

- **Bazz**: written in Bazz itself. This is the default.
- **Native**: implemented in Rust, in the Bazz runtime (`crates/bazz-runtime`).
  A type is native only when it has to talk to the operating system (through
  BSL), or needs something the language cannot express.

The scope follows .NET's `System` namespace
(<https://learn.microsoft.com/en-us/dotnet/api/system>). For each type there
are three outcomes:

- **v1**: in the first version.
- **later**: wanted, but it needs something that does not exist yet, such as
  threads or networking.
- **not applicable**: a .NET concept Bazz does not have (attributes,
  AppDomains, the full reflection API, unsafe memory).

Interfaces take the C# `I` prefix (`IComparable<T>`), as the spec decides
(chapter 2, "Naming").

## Bazzulto (implicitly imported)

### Language-level types

The compiler knows these types: literals and operators produce them.

| Bazz | .NET | v1 | How | Notes |
|---|---|---|---|---|
| `Object` | `Object` | v1 | Bazz | Root of every type. `ToString()`, `Equals(other)`, `HashCode()`; `==` calls `Equals`. |
| `Bool` | `Boolean` | v1 | native | |
| `Byte` | `Byte` | v1 | native | 8-bit unsigned. Same type as `UInt8`. |
| `Int8`, `Int16`, `Int32` | `SByte`, `Int16`, `Int32` | v1 | native | |
| `Int64` / `Int` | `Int64` | v1 | native | `Int` is the everyday name. |
| `UInt8`, `UInt16`, `UInt32`, `UInt64` | same | v1 | native | |
| `Float32` | `Single` | v1 | native | |
| `Float64` / `Float` | `Double` | v1 | native | `Float` is the everyday name. |
| `Char` | `Char` | v1 | native | One Unicode scalar value. `'a'`. |
| `String` | `String` | v1 | native | UTF-8, immutable. `s[i]` is a Char. |
| `Range` | `Range` | v1 | native | `a..b`: `Start`, `End`, `Count`, `Contains`; an `IEnumerable<Int>`. |
| `List<T>` | `List<T>` | v1 | Bazz over native storage | Has its own literal `[1, 2, 3]`. |
| `Error` | `Exception` (roughly) | v1 | Bazz | `new Error(message)`, `Error.Format`, `.Message`. |
| `Type` | `Type` | v1 | native | The light reflection of `typeof`: `Name`, `Fields`, `Base`. |
| Tuples `(A, B)` | `ValueTuple` | v1 | language | No library type. |
| `T?` | `Nullable<T>` | v1 | language | No library type. |
| Function types `(A) => B` | `Func`, `Action`, `Delegate` | v1 | language | No library type. |

### Library classes

| Bazz | .NET | v1 | How | Members in v1 |
|---|---|---|---|---|
| `Console` | `Console` | v1 | native | `Write`, `WriteLine`, `ReadLine`, `Error.WriteLine` (stderr) |
| `Debug` | `Debug` | v1 | native | `Debug.Assert(condition, message)`, active in debug builds only |
| `Math` | `Math` | v1 | Bazz, plus a few native | `Abs`, `Min`, `Max`, `Clamp`, `Pow`, `Sqrt`, `Floor`, `Ceiling`, `Round`, `Sign`, `PI`, `E` |
| `Random` | `Random` | v1 | Bazz (seeded natively) | `Next()`, `Next(max)`, `Next(min, max)`, `NextFloat()` |
| `Environment` | `Environment` | v1 | native | `Args`, `GetVariable(name)`, `SetVariable`, `CurrentDirectory`, `Exit(code)`, `NewLine`, `MachineName` |
| `DateTime` | `DateTime` | v1 | Bazz, plus native `Now` | `Now`, `UtcNow`, `Year`...`Second`, `Add`, `Subtract`, `ToString` |
| `TimeSpan` | `TimeSpan` | v1 | Bazz | `FromSeconds`..., `TotalSeconds`..., arithmetic |
| `BitConverter` | `BitConverter` | v1 | Bazz | `GetBytes(Int32)` and the others, `ToInt32(bytes, start)` and the others |
| `Convert` | `Convert` | later | Bazz | Overlaps with `Parse` and `ToString`. |
| `Guid` | `Guid` | later | Bazz | Needs good randomness. |
| `Version` | `Version` | later | Bazz | |
| `Uri` | `Uri` | later | Bazz | Comes with networking. |
| `Lazy<T>` | `Lazy<T>` | later | Bazz | |
| `GC` | `GC` | later | native | |
| `Exception` and its subclasses | `Error` and its classes | v1 | native | The one way to fail: code throws an Error, and a function that can is marked `throws` (spec chapter 9). The library's own classes are `IndexError`, `FormatError`, `ConversionError` and the others of spec chapter 10; a class of the program may derive from any of them. |
| `Attribute` and its subclasses | | not applicable | | Bazz has no attributes. |
| `AppDomain`, `MarshalByRefObject`, `Span<T>`, `Memory<T>`, `IntPtr` | | not applicable | | |

### Interfaces

| Bazz | .NET | v1 | Notes |
|---|---|---|---|
| `IComparable<T>` | `IComparable<T>` | v1 | `CompareTo(other) Int`. Used by sorting and `SortedDictionary`. |
| `IEquatable<T>` | `IEquatable<T>` | v1 | `Equals(other: T) Bool`, a typed overload next to `Object.Equals`. |
| (`Object.HashCode`) | (`Object.GetHashCode`) | v1 | Every value has `HashCode()`, so `Dictionary` and `HashSet` keys need no interface. |
| `IEnumerable<T>` | `IEnumerable<T>` | v1 | `GetEnumerator()`. Used by `for x in`. In the checker today. |
| `IEnumerator<T>` | `IEnumerator<T>` | v1 | `MoveNext() Bool`, `Current T`. In the checker today. |
| `IFormattable` | `IFormattable` | later | Format specifiers such as `{0:N2}`. |
| `IParsable<T>` | `IParsable<T>` | v1 | `static Parse(text: String) T throws`, a static interface method. In the spec (chapter 13): the numbers, `Bool` and `Char` implement it. |
| `IDisposable` | `IDisposable` | later | `defer` covers most uses today. |
| The numeric operator interfaces (`IAdditionOperators` and the rest) | | not applicable | Bazz has no operator overloading. |

## Bazzulto.Collections

| Bazz | .NET | v1 | How | Notes |
|---|---|---|---|---|
| `Dictionary<K, V>` | `Dictionary<K, V>` | v1 | Bazz | `d[k]` (an indexer), `Add`, `Remove`, `ContainsKey`, `TryGet` returning `V?`, `Keys`, `Values`, `Count`. An `IEnumerable<(K, V)>`, so `for key, value in d` works. |
| `HashSet<T>` | `HashSet<T>` | v1 | Bazz | `Add`, `Remove`, `Contains`, `Count`, union and intersection |
| `Queue<T>` | `Queue<T>` | v1 | Bazz | `Enqueue`, `Dequeue`, `Peek`, `Count` |
| `Stack<T>` | `Stack<T>` | v1 | Bazz | `Push`, `Pop`, `Peek`, `Count` |
| `LinkedList<T>` | `LinkedList<T>` | v1 | Bazz | Plus `LinkedListNode<T>`. |
| `SortedDictionary<K, V>` | `SortedDictionary<K, V>` | v1 | Bazz | A balanced tree; `K : IComparable<K>`. |
| `KeyValuePair<K, V>` | `KeyValuePair<K, V>` | not applicable | | Iterating a dictionary yields `(K, V)` tuples. |
| `ICollection<T>` | `ICollection<T>` | v1 | interface | `Count`, `Add`, `Remove`, `Contains` |
| `SortedSet<T>`, `PriorityQueue<T, P>`, `SortedList<K, V>` | same | later | Bazz | |
| `Comparer<T>`, `EqualityComparer<T>` | same | later | Bazz | |
| Concurrent collections | `System.Collections.Concurrent` | later | | Need threads. |
| Immutable collections | `System.Collections.Immutable` | later | | |

## Bazzulto.IO

All native or thin Bazz over native, because they talk to the file system.

| Bazz | .NET | v1 | Members in v1 |
|---|---|---|---|
| `File` | `File` | v1 | `ReadAllText`, `WriteAllText`, `AppendAllText`, `ReadAllBytes`, `WriteAllBytes`, `ReadAllLines`, `Exists`, `Delete`, `Copy`, `Move`. Every call that can fail is marked `throws` and throws a documented class of `Error`, with a message fixed in the spec, as `Int.Parse` does (spec chapter 10, "The messages"). Decided: `NotFoundError` for a path that does not exist, and `IOError` for any other failure of the file system. |
| `Directory` | `Directory` | v1 | `Create`, `Delete`, `Exists`, `GetFiles`, `GetDirectories`, `Move` |
| `Path` | `Path` | v1 (Bazz) | `Combine`, `GetFileName`, `GetExtension`, `GetDirectoryName`, `GetFullPath`, `ChangeExtension` |
| `FileInfo`, `DirectoryInfo` | same | v1 | `Length`, `Name`, `Exists`, modification time |
| `Stream` | `Stream` | v1 | Abstract: `Read`, `Write`, `Close`. |
| `FileStream` | `FileStream` | v1 | |
| `MemoryStream` | `MemoryStream` | v1 (Bazz) | |
| `StreamReader`, `StreamWriter` | same | v1 (Bazz) | `ReadLine`, `ReadToEnd`, `Write`, `WriteLine` |
| `BinaryReader`, `BinaryWriter` | same | later | |
| `FileMode`, `FileAccess` | enums | later | Enums are in the language now; until these are designed, v1 uses separate methods (`File.Open`, `File.Create`, `File.Append`). `FileMode` is open and `FileAccess` closed (spec chapter 13, "Open and closed enums"). |
| `IOError` | `IOException` | v1 | Decided: a class of `Bazzulto.IO` derived from `Error`, with the members and constructor of `Error`, thrown for every failure of the file system other than a missing path (which throws `NotFoundError`). It joins the class table of spec chapter 10, with its messages, when `Bazzulto.IO` enters the spec. |
| `FileSystemWatcher` | same | later | Needs kernel support. |

## Bazzulto.Text

| Bazz | .NET | v1 | Notes |
|---|---|---|---|
| `StringBuilder` | `StringBuilder` | v1 (Bazz) | `Append`, `AppendLine`, `Insert`, `ToString`, `Length` |
| `Regex` | `System.Text.RegularExpressions.Regex` | later | Will share the design of the coreutils regex engine. |
| `Encoding`, `UTF8Encoding` | same | later | Bazz is UTF-8 everywhere; conversions come with byte I/O. |

## Bazzulto.Diagnostics

| Bazz | .NET | v1 | Notes |
|---|---|---|---|
| `Stopwatch` | `Stopwatch` | v1 (native clock) | `StartNew`, `Stop`, `Elapsed` |
| `Process` | `Process` | later | Starting and waiting for programs. Bazzulto supports it; it needs an API design. |

## Not in v1 at all

| Namespace | Why |
|---|---|
| `Bazzulto.Threading`, `Bazzulto.Threading.Tasks` | v1 is single-threaded (decided). |
| `Bazzulto.Net` | Bazzulto has no network stack yet. |
| `Bazzulto.Reflection` | Only `Type`'s light reflection in v1. |
| `Bazzulto.Globalization` | One culture: invariant. |
| `Bazzulto.Security`, `Bazzulto.Cryptography` | Later, aligned with BSL's crypto. |
| `Bazzulto.Linq` | The list methods (`Map`, `Filter`, `Reduce`...) cover v1. |

## Questions for the owner

Decided since the first draft, and now in the spec: interface names (the
`I` prefix), iteration (`IEnumerable<T>` and `IEnumerator<T>`), indexers,
properties, equality and hashing (`Object.Equals`, `Object.HashCode`),
enums, structs, `Char`, `Range`, dictionary iteration (`(K, V)` tuples),
`Debug.Assert`, open and closed enums (an enum of the library that may
gain values is open, and a `switch` over it needs `_`), one failure model
(a function that can fail throws an `Error` and is marked `throws`; no
`(T, Error)` results), static methods in interfaces in v1 (with
`IParsable<T>`; methods only, no static properties in an interface,
E0053), normative messages for every Error the library throws, `.OrThrow`
as code that can throw (it needs `throws` or a `catch`), `Float.Parse`
reading exponents, `ConversionError` for a `Parse` of a number outside
its type. Decided too, and in the spec once `Bazzulto.IO` enters it:
`NotFoundError` for a missing path and `IOError` for any other failure
of the file system.

No question is open now. A new member of the library that can fail
follows the model: it is marked `throws`, names the class of `Error` it
throws, and adds its exact message to the table of spec chapter 10.
