# 13. The Bazzulto namespace

```bazz
var n = Int.Parse("42")
Console.WriteLine(String.Format("\{0} doubled is \{1}", n, n * 2))
```

Every program has a library: the types you use without declaring them,
such as `Int` and `List`, and the classes that talk to the world, such as
`Console`. In Bazz they all live in one namespace, `Bazzulto`, the root of
the standard library. There are no loose global functions: printing is
`Console.WriteLine`, checking an assumption is `Debug.Assert`, reading a
number is `Int.Parse`, as in C#.

Why a namespace, and not a few global names? A namespace follows the same
rules as your own code ([chapter 11](11-namespaces-and-visibility.md)), so
there is nothing special to learn, and a library that grows does not crowd
the names you can use.

## Imported without writing it

Every file imports `Bazzulto` without writing `import Bazzulto`, as C#
imports `System` for you. It is the last step of name lookup
([chapter 11](11-namespaces-and-visibility.md#how-a-name-is-found)), so a
declaration of your own with the same name, such as a class `Console`,
hides the library's where it is visible.

Only `Bazzulto` itself is imported this way. Its sub-namespaces need an
`import` like any other namespace. `Bazzulto.IO` and `Bazzulto.Text` are
named after the crates of the Bazzulto Standard Library, and
`Bazzulto.Collections`, `Bazzulto.Diagnostics` (processes),
`Bazzulto.Text.Json` and `Bazzulto.CommandLine`, which no crate has,
after .NET's `System.Collections`, `System.Diagnostics`,
`System.Text.Json` and its command-line libraries.

A name of the library can always be written with its namespace:
`Bazzulto.Console`, `Bazzulto.Int`. That is how code with a `Console` of
its own reaches the library's
([chapter 11](11-namespaces-and-visibility.md#how-a-name-is-found)).

## How the library is declared

```bazz
namespace Bazzulto

/// The text the program shows: its standard output.
public class Console {
  /// Prints the text of a value on the standard output, then a line break.
  ///
  /// - Parameter value: the value to print; any value fits, and `null`
  ///   prints as `null`
  public static function WriteLine(value: Object?)
}
```

The library is declared in Bazz, in files like the one above: one file per
type, in the folder of its namespace, such as `library/Bazzulto/Console.bazz`
in the repository of `bazz`. Each member is written with its signature and
its [doc comment](02-lexical-structure.md#doc-comments), and nothing else.
These files are the one place that says what the library has: the compiler
reads its signatures from them, and `bazz doc --library` turns their doc
comments into the library's pages. The code that does the work is part of
the compiler, written in Rust.

Why declare the library in Bazz, and not only describe it here? A
declaration is exact: the compiler checks your calls against the very text
you read, and the documentation cannot drift from the signatures, because
both are the same lines. .NET does the same with reference assemblies, and
TypeScript with `lib.d.ts`.

A declaration file is ordinary Bazz, with two differences that only the
library needs:

- **A method or a constructor has no body.** The signature is a promise,
  and the compiler keeps it. In your program, a method that is not
  `abstract` needs a body, as always ([chapter 6](06-classes.md)).
- **An enum can be `open`**: `public open enum FileMode { ... }` says a
  later version may add values ([below](#open-and-closed-enums)).

You cannot write either one. A file is a declaration file because the
compiler loads it as part of the library, not because of anything written
in it, so the language of your programs does not change: in your code,
`open` is an ordinary name, and a method with no body is still error E0050.

The tables below list the surface of v1. The declaration files hold every
member the compiler implements, each with its full documentation, and a
member gets its file the day it is implemented.

## What it declares

This is the surface of v1. Each member is listed with its signature, in
the form you would write it. The chapters after this one add the rest of
the library, in the same form:

- [chapter 14](14-collections.md): `Dictionary<TKey, TValue>`, `Set<T>`,
  `Queue<T>` and `Stack<T>`, in `Bazzulto.Collections`;
- [chapter 15](15-math-and-random.md): `Math` and `Random`, in `Bazzulto`;
- [chapter 16](16-files-and-the-environment.md): `File`, `Directory`,
  `Path` and `IOError`, in `Bazzulto.IO`, and `Environment`, in
  `Bazzulto`;
- [chapter 17](17-time.md): `Duration`, `DateTime`, `DayOfWeek`,
  `Date`, `Time`, `Timezone`, `DateTimeLocal` and `Stopwatch`, in `Bazzulto`;
- [chapter 18](18-text.md): `StringBuilder`, `Regex` and `Match`, in
  `Bazzulto.Text`;
- [chapter 22](22-processes.md): `Process`, `ProcessStartInfo` and
  `ProcessResult`, in `Bazzulto.Diagnostics`;
- [chapter 23](23-terminal-and-signals.md): `Terminal` and `TerminalColor`,
  in `Bazzulto`, and `Environment.OnInterrupt`;
- [chapter 24](24-streaming-files.md): `LineReader` and `FileWriter`, in
  `Bazzulto.IO`, with `File.ReadLines` and `Console.ReadLines`;
- [chapter 25](25-globs.md): `Path.Match` and `Directory.Glob`, in
  `Bazzulto.IO`;
- [chapter 26](26-json.md): `JsonNode`, `JsonObject`, `JsonArray` and
  `JsonValue`, in `Bazzulto.Text.Json`;
- [chapter 27](27-command-line.md): `Command` and `ParseResult`, in
  `Bazzulto.CommandLine`.

### Object

The root of every type ([chapter 3](03-types.md#object)). Every class
derives from it, and every other type converts to it.

| Member | Signature | What it does |
|--------|-----------|--------------|
| `ToString` | `ToString() String` | the value as text |
| `Equals` | `Equals(other: Object?) Bool` | whether `other` equals this value; `==` calls it |
| `HashCode` | `HashCode() Int` | a number that equal values share |

A class may override all three ([chapter 6](06-classes.md#the-members-of-object));
structs, anonymous objects and tuples get `Equals` and `HashCode` from
their fields ([chapter 3](03-types.md#equality)). Every type below has
these members too.

`HashCode` promises one thing: equal values give the same number. That
is all a table such as a dictionary needs to sort values into buckets.
For an object of a class that does not override `HashCode`, the number
itself is not specified: the same object gives the same number while the
program runs, but which number it is, and whether a run tomorrow or
another version of Bazz gives the same one, is not promised. So a
program should not print it, store it, or depend on its value; a class
that needs a number it can rely on overrides `HashCode`.

### Numbers

`Int` (also `Int64`), `Float` (also `Float64`), and the sized numbers
`Byte` (also `UInt8`), `Int8`, `Int16`, `Int32`, `UInt16`, `UInt32`,
`UInt64` and `Float32` ([chapter 3](03-types.md#sized-numbers)).

| Member | Signature | What it does |
|--------|-----------|--------------|
| `Parse` | `static Parse(text: String) Int throws`, and the same on every number type with its own type: `Float.Parse(text: String) Float throws`, `Byte.Parse(text: String) Byte throws`... | reads a number from a String ([below](#reading-a-value-from-text-iparsablet)); throws a `FormatError` when the text does not write one, and a `ConversionError` when it writes one outside the type |
| `Round` | `Round(digits: Int) Float`, on a Float | rounds to that many decimal places: `3.14159.Round(2)` is `3.14`; a value exactly half way rounds away from zero, so `2.5.Round(0)` is `3.0` and `(-2.5).Round(0)` is `-3.0` |
| `ToInt` | `ToInt() Int`, on a Float | truncates toward zero; throws a `ConversionError` on NaN or outside the Int range ([chapter 3](03-types.md#converting-between-numbers)) |
| `ToByte` ... `ToFloat64` | `ToByte() Byte`, `ToInt8() Int8`, `ToInt16() Int16`, `ToInt32() Int32`, `ToInt64() Int`, `ToUInt16() UInt16`, `ToUInt32() UInt32`, `ToUInt64() UInt64`, `ToFloat32() Float32`, `ToFloat64() Float`, on every number | the value as that type; to an integer type it truncates toward zero, and it throws a `ConversionError` when the value does not fit |

### Char

One Unicode character ([chapter 3](03-types.md#char)).

| Member | Signature | What it does |
|--------|-----------|--------------|
| `Code` | `Code Int` | the number of the character: `'a'.Code` is `97` |
| `Char.FromCode` | `static FromCode(code: Int) Char throws` | the character with this number; throws a `ConversionError` when it is not a Unicode scalar value: negative, above `1114111`, or a surrogate, `55296` to `57343` |
| `Char.Parse` | `static Parse(text: String) Char throws` | the one character of `text` ([below](#reading-a-value-from-text-iparsablet)); throws a `FormatError` when it holds none, or more than one |
| `IsDigit` | `IsDigit() Bool` | whether it is a decimal digit, `0` to `9` |
| `IsLetter` | `IsLetter() Bool` | whether it is a letter, in any alphabet |
| `IsWhiteSpace` | `IsWhiteSpace() Bool` | whether it is a space, a tab, a line break or another blank |
| `IsUpper` | `IsUpper() Bool` | whether it is a capital letter |
| `IsLower` | `IsLower() Bool` | whether it is a small letter |
| `ToUpper` | `ToUpper() Char` | the capital letter, or the character itself |
| `ToLower` | `ToLower() Char` | the small letter, or the character itself |

### Range

The Ints from `Start` up to, not including, `End`: what `a..b` makes
([chapter 3](03-types.md#range)). It is an `IEnumerable<Int>`.

| Member | Signature | What it does |
|--------|-----------|--------------|
| `Start` | `Start Int` | the first number |
| `End` | `End Int` | the number it stops before |
| `Count` | `Count Int` | how many numbers it holds |
| `Contains` | `Contains(n: Int) Bool` | whether `n` is one of them |

### Bool

| Member | Signature | What it does |
|--------|-----------|--------------|
| `Bool.Parse` | `static Parse(text: String) Bool throws` | `true` for `"true"`, `false` for `"false"` ([below](#reading-a-value-from-text-iparsablet)); throws a `FormatError` for any other text |

### String

| Member | Signature | What it does |
|--------|-----------|--------------|
| `Length` | `Length Int` | the number of characters |
| `Upper` | `Upper() String` | the String in capital letters |
| `Lower` | `Lower() String` | the String in small letters |
| `Split` | `Split(separator: String) List<String>` | the parts between each `separator` |
| `Contains` | `Contains(text: String) Bool` | whether `text` is in the String |
| `Format` | `Format(params args: List<Object>) String` | the String as a template, filled with `args` |
| `String.Format` | `static Format(template: String, params args: List<Object>) String` | `template` filled with `args` |

`name[i]` reads the character at position `i`, as a Char
([chapter 5](05-statements-and-expressions.md#strings)). A String is an
`IEnumerable<Char>`: `for c in name` goes over its characters.

A template has numbered placeholders: `{0}` is the first argument, `{1}`
the second, and so on. Each argument is converted with its own
`ToString()`. In a string literal, braces start an interpolation, so a
literal template writes them escaped, `\{0}`; a template read while the
program runs writes `{0}` plainly
([chapter 5](05-statements-and-expressions.md#formatting)). `{{` and `}}`
are literal braces. A placeholder with no argument is error E0069 in a
template known at compile time, and a `FormatError` in one read while the
program runs.

### List<T>

The methods of [chapter 5](05-statements-and-expressions.md#lists):

| Member | Signature |
|--------|-----------|
| `Length` | `Length Int` |
| `Map` | `Map<U>(f: (T) throws => U) List<U>` |
| `Filter` | `Filter(f: (T) throws => Bool) List<T>` |
| `Reduce` | `Reduce<U>(initial: U, f: (U, T) throws => U) U` |
| `Sum` | `Sum() T`, on a list of Int or Float |
| `Count` | `Count() Int`, or `Count(f: (T) throws => Bool) Int` |
| `First` | `First() T`, or `First(f: (T) throws => Bool) T` |
| `FirstOrNull` | `FirstOrNull() T?`, or `FirstOrNull(f: (T) throws => Bool) T?` |
| `ForEach` | `ForEach(f: (T) throws => ...)`, whatever `f` returns |
| `Add` | `Add(x: T)` |
| `Join` | `Join(separator: String) String` |
| `Contains` | `Contains(x: T) Bool` |

`Count`, `First` and `FirstOrNull` come in two forms: they are overloaded
([chapter 4](04-declarations.md#overloading)). A `List<T>` is an
`IEnumerable<T>`.

A method that takes a function takes one that may throw, and a call of it
throws when the function given can
([chapter 10](10-exceptions.md#lambdas-and-function-types)). So does
`MapError` on a result ([chapter 9](09-errors.md#orelse-orthrow-and-maperror)).

### IEnumerable and IEnumerator

The two interfaces of iteration ([chapter 5](05-statements-and-expressions.md#iteration)):

| Interface | Member | Signature |
|-----------|--------|-----------|
| `IEnumerable<T>` | `GetEnumerator` | `GetEnumerator() IEnumerator<T>` |
| `IEnumerator<T>` | `MoveNext` | `MoveNext() Bool` |
| `IEnumerator<T>` | `Current` | `Current T` |

`for x in e` works on any `IEnumerable<T>`. Lists, Strings and Ranges
implement it, and so can your classes.

### Reading a value from text: IParsable<T>

```bazz
function ReadAll<T>(lines: List<String>) List<T> throws where T : IParsable<T> {
  return lines.Map(line => T.Parse(line))
}

var ports = ReadAll<Int>(["80", "443"])
var versions = ReadAll<Version>(["1.2", "2.0"])
```

`IParsable<T>` is the interface of the types that can be read from text.
It has one member, a [static method](06-classes.md#static-methods-in-interfaces):

| Interface | Member | Signature |
|-----------|--------|-----------|
| `IParsable<T>` | `Parse` | `static Parse(text: String) T throws` |

Every number type implements it with its own type (`Int` is an
`IParsable<Int>`, `Byte` an `IParsable<Byte>`), and so do `Bool` and
`Char`. A class of yours implements it with a public static `Parse`, and
a generic constrained by it calls `T.Parse(text)`
([chapter 7](07-generics.md#static-methods-through-a-type-parameter)).

Each `Parse` of the library reads exactly one form of text, the same on
every machine, and nothing more: no spaces around it, no `_`, no prefix
such as `0x`.

| Type | The text it reads |
|------|-------------------|
| `Int` and every sized integer | an optional `+` or `-`, then one or more digits `0` to `9`: `"42"`, `"-7"`, `"+300"` |
| `Float`, `Float32` | the same, then optionally a `.` and one or more digits, then optionally `e` or `E`, an optional sign and one or more digits: `"0.5"`, `"-2.5e3"`, `"7"`; or one of the three texts a Float shows that are not numbers: `"NaN"`, `"Infinity"`, `"-Infinity"` |
| `Bool` | `"true"` or `"false"` |
| `Char` | exactly one character: `"a"`, `"ñ"` |

A text of another form throws a `FormatError`: `Int.Parse("1.5")` throws
`"1.5" is not an Int`. A number written right but outside its type throws
a `ConversionError`: `Byte.Parse("300")` throws `"300" does not fit in a
Byte`, and so does `Float.Parse("1e400")`, too large for a Float. A Float
too small to tell from zero reads as zero. [Chapter
10](10-exceptions.md#the-messages) gives every message word for word.

Every `Float.Parse` reads back the text a Float shows: `ToString` and
`Parse` agree.

### Error

A class: a failure with a message, which code throws when it cannot go
on ([chapter 9](09-errors.md)).

| Member | Signature | What it does |
|--------|-----------|--------------|
| constructor | `new Error(message: String)` | an Error with this message |
| `Message` | `Message String` | the message |
| `Inner` | `Inner Error?` | the Error this one wraps, or `null`: `.OrThrow(...)` on a result wraps its Error |
| `Error.Format` | `static Format(template: String, params args: List<Object>) Error` | an Error whose message is `template` filled with `args` |

A result, what a `try` expression gives, has its own methods:
`.OrElse(...)`, `.OrThrow(...)` and `.MapError(...)`
([chapter 9](09-errors.md#orelse-orthrow-and-maperror)).

The library derives a class from `Error` for each kind of failure it
throws. Each one has the members of `Error`, and the constructor
`new IndexError(message: String)`, with its own name:

| Class | What throws it |
|-------|----------------|
| `ArgumentError` | a member of the library given an argument outside what it accepts, which a correct program never passes: a key added twice, a minimum above its maximum, an exit code above 255 ([chapters 14 to 18](#what-it-declares)) |
| `AssertionError` | `Debug.Assert` with a false condition |
| `ConversionError` | a conversion of a value that does not fit its target: a number to another type, a number written right but outside its type to `Parse`, a code to `Char.FromCode`, a number to `FromInt`, a number of seconds to `DateTime.FromUnixSeconds` |
| `DivideByZeroError` | an integer division by zero |
| `FormatError` | a text that is not written the way it must be: a template read while the program runs, with a mistake, a text given to `Parse`, a pattern of `DateTime.Format` or `Regex`, a file that is not UTF-8 |
| `IndexError` | an index outside a List, a String or a StringBuilder |
| `NotFoundError` | something looked for that is not there: `First()` that finds no element, an empty Queue or Stack, a path that does not exist, a time zone with no rules |
| `OverflowError` | an arithmetic result outside its type, a Duration, a DateTime or a Date included |
| `SwitchError` | a `switch` where no arm matches |
| `UnsetFieldError` | a field read before its object gives it a value |

Two sub-namespaces add one class each, derived directly from `Error`:
`Bazzulto.IO` has `IOError`, for every failure of the file system other
than a path that does not exist
([chapter 16](16-files-and-the-environment.md#what-can-fail)), and
`Bazzulto.Collections` has `KeyNotFoundError`, for reading a key a
Dictionary does not have ([chapter 14](14-collections.md#what-can-fail)).

[Chapter 10](10-exceptions.md#the-built-in-exceptions) gives each
exception's exact message. A class of your own may derive from `Error` or
from any of these ([chapter 9](09-errors.md#error-classes-of-your-own)).

### Type

The value `typeof` gives ([chapter 8](08-anonymous-types-and-typeof.md)).

| Member | Signature |
|--------|-----------|
| `Name` | `Name String` |
| `Fields` | `Fields List<String>` |
| `Base` | `Base Type?` |

### Console

A class with only static functions: the text the program shows, and the
text it reads from the person in front of it.

Every program starts with three **standard streams**, set up by whoever
started it: the **standard input**, what the person types or what a pipe
sends in; the **standard output**, for the program's results; and the
**standard error**, for messages about problems. A terminal shows both
outputs, but a shell can send them to different places:
`bazz run tool.bazz > out.txt` keeps the results in the file and still
shows the errors.

| Member | Signature | What it does |
|--------|-----------|--------------|
| `WriteLine` | `static WriteLine(value: Object?)` | prints the value's text on the standard output, then a newline |
| `Write` | `static Write(value: Object?)` | prints the value's text on the standard output, with no newline |
| `WriteErrorLine` | `static WriteErrorLine(value: Object?)` | prints the value's text on the standard error, then a newline |
| `WriteError` | `static WriteError(value: Object?)` | prints the value's text on the standard error, with no newline |
| `ReadLine` | `static ReadLine() String?` | the next line of the standard input, without its line ending; `null` at the end of the input |

The parameter of the writes is an `Object?`, so any value can be
printed, `null` included: it prints as `null`
([chapter 3](03-types.md#checking-for-null)).

Why `Console.WriteErrorLine`, and not .NET's `Console.Error.WriteLine`? In
.NET, `Console.Error` is an object, a `TextWriter`, and Bazz has no such
type yet: streams come later
([chapter 12](12-roadmap.md#more-of-the-library)). Every member of
`Console` is a static function, so writing to the standard error is one
more. And `Console.Error` would read as the class `Error`, which is
something else.

Before it writes on the standard error, and before `ReadLine` waits for
input, the program writes out what it printed on the standard output and
has not shown yet. So a prompt printed with `Console.Write("name? ")`
shows before the program waits, and a terminal shows the two outputs in
the order the program wrote them, as it does for an uncaught exception
([chapter 10](10-exceptions.md#uncaught-exceptions)).

```bazz
Console.Write("name? ")
var name = Console.ReadLine()
if name == null {
  Console.WriteErrorLine("no name given")
  Environment.ExitCode = 1
} else {
  Console.WriteLine("hello, {name}")
}
```

`ReadLine` reads up to the next `"
"`, and drops it, with a `"
"` just
before it, as `File.ReadAllLines` does
([chapter 16](16-files-and-the-environment.md#text-and-lines)). The last
line of the input is returned even when no `"
"` ends it. When nothing
is left, because the person pressed Ctrl-D or a piped file is over, it
returns `null`, and returns `null` again on every later call. A byte that
is not part of valid UTF-8 text reads as the character U+FFFD, `�`: input
typed by a person must not stop the program.

None of these members is marked `throws`, as `WriteLine` never was. A
standard stream that the system cannot read or write is broken, not
missing; a program cannot do anything useful about it, and marking every
`ReadLine` would make every interactive program a `try`. When the
standard input cannot be read, `ReadLine` throws an `IOError`
([chapter 16](16-files-and-the-environment.md#what-can-fail)), which can
still be caught; the end of the input is not a failure, it is `null`.

### Debug

A class with only static functions: checks for the program's author.

| Member | Signature | What it does |
|--------|-----------|--------------|
| `Assert` | `static Assert(condition: Bool, message: String)` | in a debug build, throws an `AssertionError` with `message` when `condition` is false ([chapter 10](10-exceptions.md)) |

Every build is a debug build, unless it is a release build:
`bazz run --release`, `bazz build --release`
([chapter 20](20-building-programs.md)) and `bazz check --release`. In a
release build,
`Debug.Assert` does nothing, and its arguments are not evaluated, so a
check that is slow, or that has an effect, costs nothing there.
`--release` changes nothing the checker reports. Use `Debug.Assert` for
what must be true if the program is correct, never to check input: code
that finds bad input throws an [Error](09-errors.md).

`Console` and `Debug` have no instances: `new Console()` is
error E0047, as is `new` of a built-in type such as `Int`.

## Open and closed enums

A library is shared by many programs, and it grows: a new version adds
types, members and sometimes values to an enum. Adding a value to an enum
could break your program, because a `switch` with an arm for each value
would meet one it has no arm for. So every enum of the library says,
ahead of time, which kind it is:

- **Closed**: its values are a complete set, fixed by what they mean, such
  as the days of the week. The library never adds one, so a `switch` with
  an arm for each value is complete
  ([chapter 5](05-statements-and-expressions.md#switch)).
- **Open**: a later version may add values. A `switch` over it must have a
  `_` arm, even when it names every value there is now; without one, it is
  error E0077
  ([chapter 5](05-statements-and-expressions.md#open-enums-need-a-_)).
  Adding a value to an open enum is a minor change of the library
  ([chapter 19](19-stability.md#what-a-minor-version-may-add)): no
  program that compiled before stops compiling, and the new value goes to
  the `_` arm. Adding a value to a closed enum, or changing the kind of
  an enum, waits for Bazz 2.0.

An enum is open when its set can plausibly grow: kinds of things, error
categories, and sets that depend on the platform. It is closed only when
its values are complete by definition. Every enum you declare is closed:
only a declaration file of the library can write `open enum`
([above](#how-the-library-is-declared)), so only the library can declare one.

The enums of the library, and their kind. `FileMode` and `FileAccess`
are decided already, and arrive with the streams of `Bazzulto.IO`
([chapter 12](12-roadmap.md#more-of-the-library)):

| Enum | Namespace | Kind | Why |
|------|-----------|------|-----|
| `FileMode` | `Bazzulto.IO` | open | a file system can offer new ways to open a file, such as creating it only if it does not exist |
| `FileAccess` | `Bazzulto.IO` | closed | a file is read, written, or both: there is no fourth way |
| `DayOfWeek` | `Bazzulto` | closed | a week has seven days, by definition ([chapter 17](17-time.md#dayofweek)) |

Each enum the library adds goes into this table, open or closed, with its
reason, in the same change that declares it.
