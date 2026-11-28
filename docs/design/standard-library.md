# The Bazz standard library: scope

Status: **draft for review**. This is a design document, not the spec. Once
the owner approves it, the decided parts move into the spec and into
`library/`.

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
  threads, networking, enums or properties.
- **not applicable**: a .NET concept Bazz does not have (attributes,
  exceptions, AppDomains, the full reflection API, unsafe memory).

Interfaces have no `I` prefix (`Comparable<T>`, not `IComparable<T>`),
following the examples already in the spec. This is listed as a question
below.

## Bazzulto (implicitly imported)

### Language-level types

The compiler knows these types: literals and operators produce them.

| Bazz | .NET | v1 | How | Notes |
|---|---|---|---|---|
| `Object` | `Object` | v1 | Bazz | Root of every type. `ToString()`. Equality and hashing are a question below. |
| `Bool` | `Boolean` | v1 | native | |
| `Byte` | `Byte` | v1 | native | 8-bit unsigned. Same type as `UInt8`. |
| `Int8`, `Int16`, `Int32` | `SByte`, `Int16`, `Int32` | v1 | native | |
| `Int64` / `Int` | `Int64` | v1 | native | `Int` is the everyday name. |
| `UInt8`, `UInt16`, `UInt32`, `UInt64` | same | v1 | native | |
| `Float32` | `Single` | v1 | native | |
| `Float64` / `Float` | `Double` | v1 | native | `Float` is the everyday name. |
| `String` | `String` | v1 | native | UTF-8, immutable. `s[i]` is a one-character String. |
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
| `Runtime` | (none) | v1 | native | `Runtime.Panic(message)` |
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
| `Range` | `Range` | question | | Today `0..10` builds a `List<Int>`. See the questions. |
| `Exception` and its subclasses | | not applicable | | Bazz uses `Error` values and panics. |
| `Attribute` and its subclasses | | not applicable | | Bazz has no attributes. |
| `AppDomain`, `MarshalByRefObject`, `Span<T>`, `Memory<T>`, `IntPtr` | | not applicable | | |

### Interfaces

| Bazz | .NET | v1 | Notes |
|---|---|---|---|
| `Comparable<T>` | `IComparable<T>` | v1 | `CompareTo(other) Int`. Used by sorting and `SortedDictionary`. |
| `Equatable<T>` | `IEquatable<T>` | v1 | `Equals(other) Bool`. See the equality question. |
| `Hashable` | (`Object.GetHashCode`) | question | Needed for `Dictionary` and `HashSet` keys. |
| `Iterable<T>` | `IEnumerable<T>` | v1 | Name and members are a question. Used by `for x in`. |
| `Iterator<T>` | `IEnumerator<T>` | v1 | Name and members are a question. |
| `Formattable` | `IFormattable` | later | Format specifiers such as `{0:N2}`. |
| `Parsable<T>` | `IParsable<T>` | later | Needs static members in interfaces. |
| `Disposable` | `IDisposable` | later | `defer` covers most uses today. |
| The numeric operator interfaces (`IAdditionOperators` and the rest) | | not applicable | Bazz has no operator overloading. |

## Bazzulto.Collections

| Bazz | .NET | v1 | How | Notes |
|---|---|---|---|---|
| `Dictionary<K, V>` | `Dictionary<K, V>` | v1 | Bazz | `d[k]`, `Add`, `Remove`, `ContainsKey`, `TryGet` returning `V?`, `Keys`, `Values`, `Count` |
| `HashSet<T>` | `HashSet<T>` | v1 | Bazz | `Add`, `Remove`, `Contains`, `Count`, union and intersection |
| `Queue<T>` | `Queue<T>` | v1 | Bazz | `Enqueue`, `Dequeue`, `Peek`, `Count` |
| `Stack<T>` | `Stack<T>` | v1 | Bazz | `Push`, `Pop`, `Peek`, `Count` |
| `LinkedList<T>` | `LinkedList<T>` | v1 | Bazz | Plus `LinkedListNode<T>`. |
| `SortedDictionary<K, V>` | `SortedDictionary<K, V>` | v1 | Bazz | A balanced tree; `K : Comparable<K>`. |
| `KeyValuePair<K, V>` | `KeyValuePair<K, V>` | v1 | Bazz | What iterating a dictionary yields. A tuple `(K, V)` could replace it; see the questions. |
| `Collection<T>` | `ICollection<T>` | v1 | interface | `Count`, `Add`, `Remove`, `Contains` |
| `SortedSet<T>`, `PriorityQueue<T, P>`, `SortedList<K, V>` | same | later | Bazz | |
| `Comparer<T>`, `EqualityComparer<T>` | same | later | Bazz | |
| Concurrent collections | `System.Collections.Concurrent` | later | | Need threads. |
| Immutable collections | `System.Collections.Immutable` | later | | |

## Bazzulto.IO

All native or thin Bazz over native, because they talk to the file system.

| Bazz | .NET | v1 | Members in v1 |
|---|---|---|---|
| `File` | `File` | v1 | `ReadAllText`, `WriteAllText`, `AppendAllText`, `ReadAllBytes`, `WriteAllBytes`, `ReadAllLines`, `Exists`, `Delete`, `Copy`, `Move`. Every call that can fail returns `(T, Error)`. |
| `Directory` | `Directory` | v1 | `Create`, `Delete`, `Exists`, `GetFiles`, `GetDirectories`, `Move` |
| `Path` | `Path` | v1 (Bazz) | `Combine`, `GetFileName`, `GetExtension`, `GetDirectoryName`, `GetFullPath`, `ChangeExtension` |
| `FileInfo`, `DirectoryInfo` | same | v1 | `Length`, `Name`, `Exists`, modification time |
| `Stream` | `Stream` | v1 | Abstract: `Read`, `Write`, `Close`. |
| `FileStream` | `FileStream` | v1 | |
| `MemoryStream` | `MemoryStream` | v1 (Bazz) | |
| `StreamReader`, `StreamWriter` | same | v1 (Bazz) | `ReadLine`, `ReadToEnd`, `Write`, `WriteLine` |
| `BinaryReader`, `BinaryWriter` | same | later | |
| `FileMode`, `FileAccess` | enums | later | Need enums. v1 uses separate methods (`File.Open`, `File.Create`, `File.Append`). |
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
| `Debug` | `Debug` | question | `Debug.Assert(condition, message)` could panic in debug builds. |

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

These must be decided before the library is written. Several are language
decisions, not just library ones.

1. **Interface names**: no prefix (`Comparable<T>`, as the spec examples
   use), or the C# `I` prefix (`IComparable<T>`)?
2. **Iteration**: the names and members of the interfaces `for x in` uses.
   For example `Iterable<T>` with `GetIterator() Iterator<T>`, and
   `Iterator<T>` with `MoveNext() Bool` and `Current T`, as C# does.
3. **Indexers**: how a class declares `c[i]`. C# writes `this[int i] { get; set; }`.
4. **Properties**: `.Length`, `.Count` and `.Message` read like fields but
   are computed. Can user classes declare properties with `get` and `set`
   (as C# does), or only methods and fields?
5. **Equality and hashing**: does `Object` have `Equals` and `HashCode`
   (as C# does), or do keys of `Dictionary` and `HashSet` need an interface
   such as `Hashable`? And how does `==` relate to `Equals`?
6. **Enums**: does v1 have `enum` (needed for `FileMode`, days of the week,
   options), or does the library avoid them?
7. **Value types (`struct`)**: does Bazz have user-defined value types, as
   C# does, or are all classes reference types and only the numeric
   types, `Bool`, tuples and anonymous objects values?
8. **Characters**: a `Char` type, or always one-character Strings?
9. **Ranges**: is `0..10` a `Range` value that `for` walks lazily, or a
   `List<Int>` as today?
10. **Dictionary iteration**: does it yield `KeyValuePair<K, V>` or a tuple
    `(K, V)` that can be destructured (`for k, v in d`)?
11. **Static members in interfaces**, needed for `Parsable<T>`: in v1 or later?
12. **`Debug.Assert`**: in v1? Does it panic always, or only in debug builds?
