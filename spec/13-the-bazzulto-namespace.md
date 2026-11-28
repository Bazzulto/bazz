# 13. The Bazzulto namespace

```bazz
var n, err = Int.Parse("42")
if err != null {
  Runtime.Panic("not a number: {err}")
}
Console.WriteLine(String.Format("\{0} doubled is \{1}", n, n * 2))
```

Every program has a library: the types you use without declaring them,
such as `Int` and `List`, and the classes that talk to the world, such as
`Console`. In Bazz they all live in one namespace, `Bazzulto`, the root of
the standard library. There are no loose global functions: printing is
`Console.WriteLine`, stopping is `Runtime.Panic`, reading a number is
`Int.Parse`, as in C#.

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

## What it declares

This is the surface of v1. Each member is listed with its signature, in
the form you would write it.

### Object

The root of every type ([chapter 3](03-types.md#object)). Every class
derives from it, and every other type converts to it.

| Member | Signature | What it does |
|--------|-----------|--------------|
| `ToString` | `ToString() String` | the value as text; a class may override it ([chapter 6](06-classes.md#printing-an-object)) |

Every type below has `ToString` too.

### Int and Float

| Member | Signature | What it does |
|--------|-----------|--------------|
| `Int.Parse` | `static Parse(text: String) (Int, Error)` | reads an Int from a String; an Error when the text is not one |
| `Round` | `Round(digits: Int) Float`, on a Float | rounds to that many decimal places: `3.14159.Round(2)` is `3.14` |
| `ToInt` | `ToInt() Int`, on a Float | truncates toward zero; panics on NaN or outside the Int range ([chapter 3](03-types.md#converting-between-numbers)) |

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

`name[i]` reads the character at position `i`, as a String of length 1
([chapter 5](05-statements-and-expressions.md#strings)).

A template has numbered placeholders: `{0}` is the first argument, `{1}`
the second, and so on. Each argument is converted with its own
`ToString()`. In a string literal, braces start an interpolation, so a
literal template writes them escaped, `\{0}`; a template read while the
program runs writes `{0}` plainly
([chapter 5](05-statements-and-expressions.md#formatting)).

### List<T>

The methods of [chapter 5](05-statements-and-expressions.md#lists):

| Member | Signature |
|--------|-----------|
| `Length` | `Length Int` |
| `Map` | `Map<U>(f: (T) => U) List<U>` |
| `Filter` | `Filter(f: (T) => Bool) List<T>` |
| `Reduce` | `Reduce<U>(initial: U, f: (U, T) => U) U` |
| `Sum` | `Sum() T`, on a list of Int or Float |
| `Count` | `Count() Int`, or `Count(f: (T) => Bool) Int` |
| `First` | `First() T`, or `First(f: (T) => Bool) T` |
| `FirstOrNull` | `FirstOrNull() T?`, or `FirstOrNull(f: (T) => Bool) T?` |
| `ForEach` | `ForEach(f: (T) => ...)`, whatever `f` returns |
| `Add` | `Add(x: T)` |
| `Join` | `Join(separator: String) String` |
| `Contains` | `Contains(x: T) Bool` |

`Count`, `First` and `FirstOrNull` come in two forms, picked by the number
of arguments. Your own functions cannot do this (Bazz has no overloading,
[chapter 4](04-declarations.md#functions)); the library can, because it is
fixed.

### Error

A class: a failure with a message ([chapter 9](09-errors.md)).

| Member | Signature | What it does |
|--------|-----------|--------------|
| constructor | `new Error(message: String)` | an Error with this message |
| `Message` | `Message String` | the message |
| `Error.Format` | `static Format(template: String, params args: List<Object>) Error` | an Error whose message is `template` filled with `args` |

A result, `(T, Error)`, has its own methods: `.Try()`, `.OrElse(...)`,
`.OrPanic(...)` and `.MapError(...)` ([chapter 9](09-errors.md)).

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

### Runtime

A class with only static functions: the program itself.

| Member | Signature | What it does |
|--------|-----------|--------------|
| `Panic` | `static Panic(message: String)` | stops the program with this message ([chapter 10](10-panics.md)) |

A block that ends with `Runtime.Panic(...)` always leaves, as one that
ends with `return` does ([chapter 3](03-types.md#checking-for-null)).

`Console` and `Runtime` have no instances: `new Console()` is error
E0047, as is `new` of a built-in type such as `Int`.
