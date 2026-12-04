# 7. Generics

```bazz
class Box<T> {
  value: T

  public new(value: T) {
    this.value = value
  }

  public function Get() T {
    return value
  }
}

var number = new Box<Int>(42)
var word = new Box<String>("hello")
Console.WriteLine(number.Get() + 1)    // 43
Console.WriteLine(word.Get().Upper())  // HELLO
```

`Box` is written once, but it works for any type. The `T` in `Box<T>` is a
**type parameter**: a placeholder for a type. `Box<Int>` fills it with `Int`,
and `Box<String>` with `String`. A class or function with type parameters is
called **generic**.

Why not one `Box` that holds anything? Because then the compiler would not
know what comes out of it. With generics, `number.Get()` is an `Int` and
`word.Get()` is a `String`, so `number.Get().Upper()` is caught before the
program runs.

You have already used one generic type: `List<T>`, the built-in list. A
`List<Int>` holds Ints, a `List<Shape>` holds Shapes.

## Generic classes

A class lists its type parameters after its name, in angle brackets. Inside
the class, a type parameter is used like any other type: for fields,
parameters, results and local variables.

When you create an instance, you write the type arguments:
`new Box<Int>(42)`. A class may have several type parameters, separated by
commas: `class Pair<TFirst, TSecond>`.

`typeof` shows the type arguments: `typeof number` is `Box<Int>`.

## Generic functions and methods

A function lists its type parameters after its name, before the
parameters:

```bazz
function Swap<T>(pair: (T, T)) (T, T) {
  var a, b = pair
  return b, a
}

Console.WriteLine(Swap((1, 2)))              // (2, 1)
Console.WriteLine(Swap<String>(("a", "b")))  // ("b", "a")
```

When you call a generic function, the compiler usually works out the type
arguments from the arguments: in `Swap((1, 2))`, `T` is `Int`. This is the
same local inference as for `var` ([chapter 3](03-types.md#how-inference-works)).
You can always write them yourself, as in `Swap<String>(...)`. When no
argument tells a type argument, as in `Make()` for
`function Make<T>() List<T>`, you must: leaving it out is error E0046
([chapter 3](03-types.md#how-inference-works)).

A function that returns nothing answers a type argument that stands for the
result of a callback. In `function Run<U>(f: () => U)`, the call
`Run(() => { Console.WriteLine("x") })` is fine: there is no value, so there
is no type to infer and no E0046. Any other type argument that no argument
tells is still E0046.

A generic class or function takes exactly as many type arguments as it
has type parameters: `List<Int, Int>`, or `Box` with no `<...>`, is error
E0044, like a call with the wrong number of arguments.

A method can have type parameters of its own, written the same way.

### Lambdas in generic code

A lambda written inside generic code can use its type parameters:

```bazz
function Make<T>() (T) => T {
  return x => x
}

var toFloat = Make<Float>()
var toInt = Make<Int>()
Console.WriteLine(toFloat(2))   // 2.0
Console.WriteLine(toInt(2))     // 2
```

Each lambda value keeps the type arguments of the call that made it. In
`toFloat`, `T` is `Float`; in `toInt`, the same lambda has `T = Int`.
Its parameter and result types are worked out from those type arguments
every time it is called, so an Int becomes a Float where the lambda's
`T` is a Float ([chapter 3](03-types.md#converting-between-numbers)),
and stays an Int where it is an Int. Which lambda value ran first, or
how often, makes no difference.

### Is `<` a type argument or less-than?

In `Swap<String>(pair)`, `<` opens type arguments. In `count < limit`, it
compares. After `var xs:` or `new`, a type is expected, so `List<Int>` is
always a type. But in an expression, right after a name, both readings are
possible, and the compiler needs one rule to choose. Bazz uses the rule of
C#:

> After a name or a member (`.Name`), `<` opens type arguments when the
> tokens after it read as types up to a matching `>`, and a `(` comes right
> after that `>`. Otherwise `<` is less-than.

| Code | Reads as | Why |
|------|----------|-----|
| `Swap<String>(pair)` | a call with the type argument `String` | types, `>`, then `(` |
| `list.Cast<Shape>()` | a call with the type argument `Shape` | the same, after a member |
| `count < limit` | less-than | no `>` after `limit` |
| `n < 1 \|\| n > 65535` | two comparisons | `1` is not a type |
| `a < b > (c)` | the call `a<b>(c)` | types, `>`, then `(` |

The last line is the one place where the rule decides between two
readings. `a < b > (c)` reads as a generic call. As two comparisons it
would be a [chained comparison](05-statements-and-expressions.md#operators),
which is an error anyway, so no correct program changes meaning.

The lexer reads the longest operator it can, so `>=` and `>` `=` are not
the same: `var xs: List<Int>=x` is an error, and
`var xs: List<Int> = x` is fine
([chapter 2](02-lexical-structure.md#operators-and-punctuation)).

## Constraints: where

Inside a generic function, the compiler only lets you do what works for
every possible `T`. You can store a `T`, pass it on, return it, and compare
two of them with `==` and `!=`. You cannot call a method on it, because not
every type has that method. Doing so is error E0035.

`==` on a `T` calls the `Equals` of the actual type
([chapter 3](03-types.md#equality)): by value for numbers, Chars, Strings,
structs, anonymous objects and tuples, by identity for class instances
that do not override `Equals`. So
`Contains(list, x)` written once with `==` does the right thing for every
`T`.

A **constraint** says what `T` must be able to do. It names an interface,
after the signature, with `where`. A constraint is always an interface:
naming anything else there, a class or a type such as `Int`, is error
E0038. An interface says exactly which methods
`T` must have, and nothing about how it is built, so any class can meet it.

```bazz
interface IHasArea {
  function Area() Float
}

function Larger<T>(a: T, b: T) T where T : IHasArea {
  if a.Area() >= b.Area() {
    return a
  }
  return b
}

// Circle is declared as `class Circle : Shape, IHasArea`.
var big = Larger(new Circle(1.0), new Circle(2.0))   // big is a Circle
```

Because of `where T : IHasArea`, every `T` has `Area()`, so `a.Area()` is
allowed. And because `Larger` is generic, the result is a `Circle`, not just
a `IHasArea`: you keep the exact type you passed in.

A type argument that does not implement the interface is error E0034:

```bazz
Larger("a", "b")      // error E0034: String does not implement IHasArea
```

A `where` constrains the type parameters of its own declaration only. A
generic method of a generic class constrains its own type parameters; the
ones of the class are constrained on the class. Naming another one is error
E0010.

Several constraints on one type parameter are separated by commas. Each type
parameter gets its own `where`:

```bazz
function Show<T>(item: T) String where T : IHasArea, IDescribable {
  return "{item.Describe()}: {item.Area()}"
}

function Pick<TKey, TValue>(key: TKey, value: TValue) String where TKey : IDescribable where TValue : IHasArea {
  return "{key.Describe()} = {value.Area()}"
}
```

The whole signature, `where` included, stays on one line: a newline after
`)` would end the statement ([automatic semicolons](02-lexical-structure.md#automatic-semicolons)).

This is the C# style. Constraints are checked where the generic is used, so
an error points at your call, not inside the generic code.

### Constraints on a generic class

A generic class takes `where` too, after its name, its type parameters and
its bases, before the `{`:

```bazz
class SortedList<T> where T : IComparable<T> {
  items: List<T>

  public new() {
    this.items = []
  }

  // Adds the item at the end, then moves it left past every larger one.
  public function Add(item: T) {
    items.Add(item)
    var at = items.Length - 1
    while at > 0 && items[at - 1].CompareTo(item) > 0 {
      items[at] = items[at - 1]
      items[at - 1] = item
      at -= 1
    }
  }
}
```

Every method of the class can then use what the constraint promises, here
`CompareTo`. With the `Version` class [below](#generic-interfaces),
`new SortedList<Version>()` is a list that keeps its versions in order. The constraint is checked where a type argument is given:
`new SortedList<Shape>()` is error E0034 when `Shape` does not implement
`IComparable<Shape>`.

A class with a base names it first: `class Index<TKey> : Base where TKey :
IComparable<TKey> { ... }`. As for functions, the header stays on one line.

A generic interface takes `where` the same way, after its bases:

```bazz
interface ISorted<T> : IDescribable where T : IComparable<T> {
  function First() T
}
```

## Generic interfaces

An interface can have type parameters too. The classic one compares a value
with another of the same type:

```bazz
interface IComparable<T> {
  function CompareTo(other: T) Int   // < 0, 0 or > 0
}

function Max<T>(a: T, b: T) T where T : IComparable<T> {
  if a.CompareTo(b) >= 0 {
    return a
  }
  return b
}

class Version : IComparable<Version> {
  major: Int

  public new(major: Int) {
    this.major = major
  }

  public function CompareTo(other: Version) Int {
    return major - other.major
  }
}

var newest = Max(new Version(2), new Version(3))   // a Version
```

`where T : IComparable<T>` reads "T can be compared with another T". A class
implements a generic interface by naming it with its type argument:
`class Version : IComparable<Version>`.

## Static methods through a type parameter

```bazz
function ReadAll<T>(lines: List<String>) List<T> throws where T : IParsable<T> {
  return lines.Map(line => T.Parse(line))
}

var ports = ReadAll<Int>(["80", "443"])          // [80, 443]
var versions = ReadAll<Version>(["1", "2"])      // two Versions
```

A constraint can promise a static method too: `IParsable<T>` promises
that every `T` has a static `Parse(text: String) T`
([chapter 6](06-classes.md#static-methods-in-interfaces)). Inside the
generic there is no object to call it on, so you call it on the type
parameter itself, `T.Parse(line)`, as you call a static method on a
class. When the program runs, the call runs the `Parse` of the type `T`
stands for: `Int.Parse` in the first call above, `Version.Parse` in the
second.

The rules:

- `T.Name(...)` finds `Name` among the static methods the interfaces of
  `T`'s constraints declare, and the ones they extend. Its signature is
  the interface's, with the interface's type arguments filled in, so
  `T.Parse` gives a `T`. A name no constraint declares is E0035; an
  instance method of a constraint needs an object, so `T.Area()` is
  E0048.
- The call can throw when the interface method is marked `throws`, and
  follows the rule of [chapter 10](10-exceptions.md#who-must-handle-what-can-throw)
  like any call.
- `T` alone is not a value: only `T.` followed by a static method is.
  `T` without a dot is E0010, as a name with no value.
- An interface has no body of its own to run, so a type argument that is
  an interface cannot stand for a type parameter whose constraints
  declare a static method: `ReadAll<IShape>(...)`, where `IShape` extends
  `IParsable<IShape>`, is error E0034. Every other type argument that
  implements the constraint is fine: a class, a number, `Bool` or
  `Char`, or another type parameter with the same constraint.

```text
error[E0034]: `IShape` is an interface, and has no `IParsable.Parse` of its own
 --> main.bazz:5:9
  |
5 | var s = Read<IShape>("x")
  |         ^^^^^^^^^^^^^^^^^ here `T` is IShape
  |
  = help: Read may call `T.Parse`: pass a type that implements IParsable<IShape> itself, such as a class
```

## Type parameters and null

A type parameter can be made nullable like any type: `T?` is "a `T`, or
`null`" ([chapter 3](03-types.md#null-and-nullable-types)). That is how
`FirstOrNull()` on a `List<T>` returns a `T?`.

## Type arguments while the program runs

Every value made from a generic type keeps its type arguments while the
program runs: a `List<Int>` knows it holds Ints, and a `Box<String>` that
it holds Strings. This is how C# does it, and the opposite of Java, which
forgets them. `typeof` reads them
([chapter 8](08-anonymous-types-and-typeof.md)), and so does a type
pattern ([chapter 5](05-statements-and-expressions.md#type-patterns)):

```bazz
function CountOf<T>(values: List<Object>) Int {
  var count = 0
  for v in values {
    if v is T {
      count += 1
    }
  }
  return count
}

var values: List<Object> = [1, "a", [2], ["b"]]
Console.WriteLine(CountOf<Int>(values))         // 1
Console.WriteLine(CountOf<List<String>>(values)) // 1
```

`v is T` tests the type `T` stands for in that call, and
`List<String>` matches only a List of Strings: a `List<Int>` is not a
`List<String>`, nor a `List<Object>` ([chapter 3](03-types.md#when-a-value-does-not-fit)).
A class derived from a generic base keeps the base's arguments too:
with `class IntBox : Box<Int>`, an `IntBox` is a `Box<Int>`.

## Naming

Type parameters are types, so they use PascalCase. A single parameter is
usually `T`. With several, give each a name that starts with `T` and says
what it is: `TKey`, `TValue`.
