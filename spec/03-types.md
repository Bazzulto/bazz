# 3. Types and inference

```bazz
var name = "Bazzulto"       // String
var year = 2026             // Int
var pi = 3.14159            // Float
var primes = [2, 3, 5, 7]   // List<Int>
Console.WriteLine("{typeof name}, {typeof year}, {typeof pi}, {typeof primes}")
// String, Int, Float, List<Int>
```

You did not write a single type, yet every variable has one, and the
compiler knows it before the program runs. That is **static typing with
local inference**: the compiler works out the type of a variable from its
value.

Why static? Because many mistakes, like adding a String to a List, are found
before the program runs, with a message that points at the line. Why only
*local* inference? Because function signatures and fields always spell out
their types, so you can read an API without reading its code, and an error
inside one function never changes the types of another.

## The built-in types

| Type | Values | Example |
|------|--------|---------|
| `Int` | whole numbers, 64-bit signed | `42`, `-7`, `0xFF` |
| `Float` | numbers with a fraction, 64-bit IEEE 754 | `3.14`, `0.5` |
| `Bool` | `true` or `false` | `ready` |
| `String` | text, immutable | `"Hello"` |
| `Error` | a failure with a message | `new Error("division by zero")` |
| `List<T>` | an ordered list of `T` | `[1, 2, 3]` is `List<Int>` |
| `(T, U, ...)` | a tuple, a fixed group of values | `("Ana", 31)` is `(String, Int)` |
| `(T) => R` | a function from `T` to `R` | `(x: Int) => x * 2` is `(Int) => Int` |
| `Type` | the description of a type | `typeof 42` |
| `T?` | a `T`, or `null` | `String?`, `Circle?` |

On top of these come the classes you declare ([chapter 6](06-classes.md)),
generic classes ([chapter 7](07-generics.md)) and anonymous types
([chapter 8](08-anonymous-types-and-typeof.md)). All of them, and the
library's types, belong to the namespace `Bazzulto`
([chapter 13](13-the-bazzulto-namespace.md)), which every file sees.

## Object

`Object` is the root of every type, as in C#. Every class derives from it,
directly when it names no base class, and every other type converts to
it: `Int`, `Float`, `Bool`, `String`, `List<T>`, tuples, anonymous objects
and functions. So any value that is not null fits where an `Object` is
expected, and an `Object?` takes `null` too:

```bazz
var things: List<Object> = [1, "two", (3, 4)]
var maybe: Object? = null
```

Every type has `ToString()`, which gives the value as text:
`42.ToString()` is `"42"`. It is what `Console.WriteLine`, interpolation
and `String.Format` use to show a value. A class may override it
([chapter 6](06-classes.md#printing-an-object)).

## Numbers

### Int

An `Int` is a 64-bit signed integer: from `-9223372036854775808` to
`9223372036854775807`. A result outside that range is an **overflow**, and
an overflow is a [panic](10-panics.md):

```bazz
var big = 9223372036854775807
var bigger = big + 1      // panic: the result does not fit in an Int
```

Why panic instead of wrapping around to a negative number, as C and Java do?
Because a wrapped number is almost always a bug, and a wrong number that
keeps flowing through a program is much harder to find than a program that
stops at the line that overflowed. Bazz v1 has no wrapping or checked
arithmetic operations: every `+`, `-`, `*` and `/` on Ints follows this rule.

`Int / Int` stays an Int and drops the fraction: `7 / 2` is `3`. Integer
division by zero, with `/` or `%`, is a panic.

### Float

A `Float` is a 64-bit IEEE 754 floating-point number, the `double` of C and
C#. It follows IEEE 754 exactly, so division by zero does not panic: it
gives infinity or NaN ("not a number").

```bazz
var a = 1.0 / 0    // positive infinity
var b = 0.0 / 0    // NaN
```

### Converting between numbers

There is exactly one implicit conversion in Bazz: an `Int` is accepted where
a `Float` is expected, and it becomes a Float. It never loses information.

```bazz
var f: Float = 3
Console.WriteLine(f)                    // 3.0
Console.WriteLine("{7 / 2} {7.0 / 2}")  // 3 3.5
```

If either side of an operator is a Float, the result is a Float.

The other way loses the fraction, so you write it yourself with `ToInt()`.
`ToInt()` truncates toward zero: `2.9.ToInt()` is `2` and `(-2.9).ToInt()`
is `-2`. A NaN, or a value outside the Int range (infinity included), has no
Int to become, so `ToInt()` panics.

Using a Float where an Int is expected is error E0032:

```bazz
var ratio = 2.5
var n: Int = ratio           // error E0032
var m: Int = ratio.ToInt()   // fine: you asked for it
```

## Strings are immutable

You cannot change a String in place. Methods like `Upper()` return a new
one. This means a String can be shared freely without anyone changing it
behind your back.

## null and nullable types

`null` is the value that means "nothing here". Only a **nullable type** can
hold it. You make one by adding `?` to a type: `String?` is "a String, or
null", `Circle?` is "a Circle, or null". A plain type never holds null:

```bazz
var name: String = null      // error E0030: String cannot hold null
var nick: String? = null     // fine
```

Why? In many languages any object can be null, and forgetting to check is
one of the most common crashes there is. In Bazz the type tells you: if it
has no `?`, it is never null, and you never need to check.

Since `null` has no type of its own, you cannot infer from it. Write the
type: `var nick: String? = null`.

### Checking for null

You cannot use a member of a `T?` directly, because it might be null. Using
one without a check is error E0031:

```bazz
var nick: String? = FindNick("ana")
Console.WriteLine(nick.Length)  // error E0031: nick may be null
```

Check it first. After `if x != null`, inside the block, the compiler knows
`x` is not null, and its type is the plain `T`:

```bazz
if nick != null {
  Console.WriteLine(nick.Length)  // fine: here nick is a String
}
```

The same works the other way round, with an early exit. After an
`if x == null` block that always leaves (with `return`, `break`,
`continue` or a panic), `x` is a `T` for the rest of the block:

```bazz
function Greet(nick: String?) String {
  if nick == null {
    return "hello, stranger"
  }
  return "hello, {nick.Upper()}"   // nick is a String here
}
```

This is called **flow narrowing**: the type of a variable becomes narrower
as the compiler follows the checks in your code. A `T` is accepted wherever
a `T?` is expected, never the other way round.

Printing a nullable value, or putting it in a string, needs no check: `null`
prints as `null`.

### Errors and null

[Errors as values](09-errors.md) use `null` for "no error". In a result type
such as `(Int, Error)`, the Error position is nullable: you write
`(Int, Error)`, and it means `(Int, Error?)`. A function returns `null`
there when it succeeds:

```bazz
function Divide(a: Int, b: Int) (Int, Error) {
  if b == 0 { return 0, new Error("division by zero") }
  return a / b, null
}

var q, err = Divide(10, 2)      // err is an Error?
if err != null {
  Console.WriteLine(err.Message)  // narrowed: err is an Error here
}
```

`new Error("...")` itself gives a plain `Error`, which is never null. The value
next to the Error, `q` here, is usable only where `err` is known to be `null`
([chapter 9](09-errors.md#check-the-error-before-you-use-the-value)).

## How inference works

- `var x = value`: the type of `x` is the type of `value`.
- `var x: Type = value`: the value must fit `Type`. Use this when you want a
  wider type, such as `var shapes: List<Shape> = [new Circle(1.5)]`.
- `var x: Type`: no value yet. You must assign one before you read it.
- Lambda parameters take their types from where the lambda is used:
  in `nums.Filter(n => n % 2 == 0)`, `n` is an `Int` because `nums` is a
  `List<Int>`.
- A list literal takes the type of its elements.
- An empty list, `[]`, has no elements to look at, so it takes its type from
  where it goes: `var xs: List<Int> = []`, or an argument passed to a
  parameter of type `List<String>`. With nothing to say the type, as in
  `var xs = []`, it is error E0046: write the type.

When nothing says the type, the compiler does not guess: `var xs = []`,
`var nick = null`, a lambda parameter with nothing to take its type from,
or a type argument no argument tells, is error E0046:

```text
error[E0046]: the type of `[]` cannot be inferred
 --> main.bazz:1:13
  |
1 | var names = []
  |             ^^ nothing here says what type this is
  |
  = help: write the type: `var xs: List<Int> = []`
```

Function parameters, function results and class fields are never inferred.
You always write them. See [chapter 4](04-declarations.md).

## When a value does not fit

Every place that takes a value has a type: a variable with a written
type, a parameter, the result of a function, a condition (always `Bool`).
The value must fit it, by the rules of this chapter: a type fits itself,
an `Int` fits a `Float`, `null` and a `T` fit a `T?`, and an object fits
its base classes and its interfaces. A tuple fits a tuple whose elements
it fits one by one.

A generic type fits only with the same type arguments: a `List<Circle>` is
not a `List<Shape>`, because code holding it as a `List<Shape>` could add
a `Rect` to it. Write the wider type where the list is made, as in
`var shapes: List<Shape> = [new Circle(1.5)]`.

A value that does not fit is error E0043, unless one of the more precise
errors applies: `null` in a type that is not nullable (E0030) and a Float
where an Int is expected (E0032).

```text
error[E0043]: a String is used where an Int is expected
 --> main.bazz:1:18
  |
1 | var count: Int = "ten"
  |                  ^^^^^ `"ten"` is a String
  |
  = help: give `count` an Int, or declare it as a String
```

## Equality

`==` and `!=` compare by value: numbers, Bools, Strings, anonymous objects
and tuples are equal when their contents are equal. Anonymous objects and
tuples are compared field by field, in order.

Class instances are the exception: they compare by identity. Two objects of
a class are equal only if they are the same object.

```bazz
Console.WriteLine((1, "a") == (1, "a"))                          // true: same values
Console.WriteLine(new { x = 1, y = 2 } == new { x = 1, y = 2 })  // true: same values
Console.WriteLine(new Point(1, 2) == new Point(1, 2))            // false: two objects
```

Why the difference? An anonymous object or a tuple is just data, so two
with the same data are the same thing. A class instance has an identity of
its own: two bank accounts with the same balance are still two accounts.
