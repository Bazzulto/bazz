# 13. The Bazzulto namespace

```bazz
var n, err = Int.Parse("42")
if err != null {
  throw new Error("not a number: {err}")
}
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

Only `Bazzulto` itself is imported this way. Its sub-namespaces, such as
`Bazzulto.IO` or `Bazzulto.Text`, are named after the crates of the
Bazzulto Standard Library and need an `import` like any other namespace.

A name of the library can always be written with its namespace:
`Bazzulto.Console`, `Bazzulto.Int`. That is how code with a `Console` of
its own reaches the library's
([chapter 11](11-namespaces-and-visibility.md#how-a-name-is-found)).

## What it declares

This is the surface of v1. Each member is listed with its signature, in
the form you would write it.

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

### Numbers

`Int` (also `Int64`), `Float` (also `Float64`), and the sized numbers
`Byte` (also `UInt8`), `Int8`, `Int16`, `Int32`, `UInt16`, `UInt32`,
`UInt64` and `Float32` ([chapter 3](03-types.md#sized-numbers)).

| Member | Signature | What it does |
|--------|-----------|--------------|
| `Int.Parse` | `static Parse(text: String) (Int, Error)` | reads an Int from a String; an Error when the text is not one |
| `Round` | `Round(digits: Int) Float`, on a Float | rounds to that many decimal places: `3.14159.Round(2)` is `3.14`; a value exactly half way rounds away from zero, so `2.5.Round(0)` is `3.0` and `(-2.5).Round(0)` is `-3.0` |
| `ToInt` | `ToInt() Int`, on a Float | truncates toward zero; throws a `ConversionError` on NaN or outside the Int range ([chapter 3](03-types.md#converting-between-numbers)) |
| `ToByte` ... `ToFloat64` | `ToByte() Byte`, `ToInt8() Int8`, `ToInt16() Int16`, `ToInt32() Int32`, `ToInt64() Int`, `ToUInt16() UInt16`, `ToUInt32() UInt32`, `ToUInt64() UInt64`, `ToFloat32() Float32`, `ToFloat64() Float`, on every number | the value as that type; to an integer type it truncates toward zero, and it throws a `ConversionError` when the value does not fit |

### Char

One Unicode character ([chapter 3](03-types.md#char)).

| Member | Signature | What it does |
|--------|-----------|--------------|
| `Code` | `Code Int` | the number of the character: `'a'.Code` is `97` |
| `Char.FromCode` | `static FromCode(code: Int) (Char, Error)` | the character with this number; an Error when it is not a Unicode scalar value |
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

A Bool has only the members every type has.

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
`MapError` on a result.

### IEnumerable and IEnumerator

The two interfaces of iteration ([chapter 5](05-statements-and-expressions.md#iteration)):

| Interface | Member | Signature |
|-----------|--------|-----------|
| `IEnumerable<T>` | `GetEnumerator` | `GetEnumerator() IEnumerator<T>` |
| `IEnumerator<T>` | `MoveNext` | `MoveNext() Bool` |
| `IEnumerator<T>` | `Current` | `Current T` |

`for x in e` works on any `IEnumerable<T>`. Lists, Strings and Ranges
implement it, and so can your classes.

### Error

A class: a failure with a message, returned in a result
([chapter 9](09-errors.md)) or thrown as an exception
([chapter 10](10-exceptions.md)).

| Member | Signature | What it does |
|--------|-----------|--------------|
| constructor | `new Error(message: String)` | an Error with this message |
| `Message` | `Message String` | the message |
| `Inner` | `Inner Error?` | the Error this one wraps, or `null`: `.OrThrow(...)` wraps the Error of the result |
| `Error.Format` | `static Format(template: String, params args: List<Object>) Error` | an Error whose message is `template` filled with `args` |

A result, `(T, Error)`, has its own methods: `.Try()`, `.OrElse(...)`,
`.OrThrow(...)` and `.MapError(...)` ([chapter 9](09-errors.md)).

The library derives a class from `Error` for each exception it throws by
itself. Each one has the members of `Error`, and the constructor
`new IndexError(message: String)`, with its own name:

| Class | What throws it |
|-------|----------------|
| `AssertionError` | `Debug.Assert` with a false condition |
| `ConversionError` | a conversion of a number that does not fit its target |
| `DivideByZeroError` | an integer division by zero |
| `FormatError` | a template read while the program runs, with a mistake |
| `IndexError` | an index outside a List or a String |
| `NotFoundError` | `First()` that finds no element |
| `OverflowError` | an arithmetic result outside its type |
| `SwitchError` | a `switch` where no arm matches |
| `UnsetFieldError` | a field read before its object gives it a value |

[Chapter 10](10-exceptions.md#the-built-in-exceptions) gives each
exception's exact message. A class of your own may derive from `Error` or
from any of these ([chapter 10](10-exceptions.md#error-classes-of-your-own)).

### Type

The value `typeof` gives ([chapter 8](08-anonymous-types-and-typeof.md)).

| Member | Signature |
|--------|-----------|
| `Name` | `Name String` |
| `Fields` | `Fields List<String>` |
| `Base` | `Base Type?` |

### Console

A class with only static functions: the text the program shows.

| Member | Signature | What it does |
|--------|-----------|--------------|
| `WriteLine` | `static WriteLine(value: Object?)` | prints the value's text, then a newline |
| `Write` | `static Write(value: Object?)` | prints the value's text, with no newline |

The parameter is an `Object?`, so any value can be printed, `null`
included: it prints as `null` ([chapter 3](03-types.md#checking-for-null)).

### Debug

A class with only static functions: checks for the program's author.

| Member | Signature | What it does |
|--------|-----------|--------------|
| `Assert` | `static Assert(condition: Bool, message: String)` | in a debug build, throws an `AssertionError` with `message` when `condition` is false ([chapter 10](10-exceptions.md)) |

Every build is a debug build, unless it is a release build:
`bazz run --release` and `bazz check --release`. In a release build,
`Debug.Assert` does nothing, and its arguments are not evaluated, so a
check that is slow, or that has an effect, costs nothing there.
`--release` changes nothing the checker reports. Use `Debug.Assert` for
what must be true if the program is correct, never to check input: input
is checked with [errors](09-errors.md).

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
  Adding a value to an open enum is a minor change of the library: no
  program that compiled before stops compiling, and the new value goes to
  the `_` arm.

An enum is open when its set can plausibly grow: kinds of things, error
categories, and sets that depend on the platform. It is closed only when
its values are complete by definition. Every enum you declare is closed:
Bazz has no syntax for an open enum, so only the library can declare one.

The v1 surface above declares no enum. The enums decided for the
namespaces that come later, and their kind:

| Enum | Namespace | Kind | Why |
|------|-----------|------|-----|
| `FileMode` | `Bazzulto.IO` | open | a file system can offer new ways to open a file, such as creating it only if it does not exist |
| `FileAccess` | `Bazzulto.IO` | closed | a file is read, written, or both: there is no fourth way |

Each enum the library adds goes into this table, open or closed, with its
reason, in the same change that declares it.
