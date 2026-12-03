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
| `Byte`, `Int8` ... `UInt64`, `Float32` | [sized numbers](#sized-numbers) | `var b: Byte = 200` |
| `Bool` | `true` or `false` | `ready` |
| `Char` | one Unicode character | `'a'` |
| `String` | text, immutable | `"Hello"` |
| `Range` | the Ints from one number up to another | `0..10` |
| `Error` | a failure with a message, returned or thrown; its built-in classes, such as `IndexError`, are the exceptions of the library ([chapter 10](10-exceptions.md)) | `new Error("division by zero")` |
| `List<T>` | an ordered list of `T` | `[1, 2, 3]` is `List<Int>` |
| `(T, U, ...)` | a tuple, a fixed group of values | `("Ana", 31)` is `(String, Int)` |
| `(T) => R` | a function from `T` to `R`; `(T) throws => R` for one that can throw | `(x: Int) => x * 2` is `(Int) => Int` |
| `Type` | the description of a type | `typeof 42` |
| `T?` | a `T`, or `null` | `String?`, `Circle?` |

On top of these come the classes, structs and enums you declare
([chapter 6](06-classes.md)), generic classes ([chapter 7](07-generics.md))
and anonymous types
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

To get the value back as what it is, test its type with a type pattern:
`if thing is String text { ... }`, or a `switch` with an arm per type
([chapter 5](05-statements-and-expressions.md#type-patterns)). There is
no cast: a test that may fail is written as one.

Every type has the three members of `Object`, as in C#:

| Member | What it gives |
|--------|---------------|
| `ToString() String` | the value as text: `42.ToString()` is `"42"` |
| `Equals(other: Object?) Bool` | whether `other` is equal to this value ([Equality](#equality)) |
| `HashCode() Int` | a number that equal values share, for tables such as a dictionary |

`ToString` is what `Console.WriteLine`, interpolation and `String.Format`
use to show a value. A class may override all three
([chapter 6](06-classes.md#the-members-of-object)).

A String's text is the String itself, and a Char's is the character. A
value inside another one, such as an element of a List or a field of an
object, keeps its quotes, so you can tell `["a, b"]` from `["a", "b"]`:
Strings show in double quotes and Chars in single quotes, with `\n`,
`\t`, `\"` and `\\` written as escapes, as in a literal:

```bazz
Console.WriteLine(["a", "b\nc"])          // ["a", "b\nc"]
Console.WriteLine((1, 'x'))               // (1, 'x')
Console.WriteLine(new { name = "Ana" })   // { name: "Ana" }
```

## Numbers

### Int

An `Int` is a 64-bit signed integer: from `-9223372036854775808` to
`9223372036854775807`. A result outside that range is an **overflow**, and
an overflow throws an `OverflowError` ([chapter 10](10-exceptions.md)):

```bazz
var big = 9223372036854775807
var bigger = big + 1      // throws: the result does not fit in an Int
```

Why throw instead of wrapping around to a negative number, as C and Java
do? Because a wrapped number is almost always a bug, and a wrong number
that keeps flowing through a program is much harder to find than an
exception at the line that overflowed. Bazz v1 has no wrapping or checked
arithmetic operations: every `+`, `-`, `*` and `/` on Ints follows this rule.

`Int / Int` stays an Int and drops the fraction: `7 / 2` is `3`. Integer
division by zero, with `/` or `%`, throws a `DivideByZeroError`.

### Float

A `Float` is a 64-bit IEEE 754 floating-point number, the `double` of C and
C#. It follows IEEE 754 exactly, so division by zero does not throw: it
gives infinity or NaN ("not a number").

```bazz
var a = 1.0 / 0    // positive infinity
var b = 0.0 / 0    // NaN
```

A Float is shown with a decimal point even when it is whole, so it never
reads like an Int: `7.0`, `6.28318`. The three values that are not numbers
show as `Infinity`, `-Infinity` and `NaN`.

### Sized numbers

```bazz
var level: Byte = 200
var offset: Int32 = -40
var ratio: Float32 = 0.5
```

`Int` and `Float` are the numbers you use every day. When a value must have
an exact size (a byte read from a file, a field of a network packet, a
pixel), Bazz has the sized numbers of C#:

| Type | Values | Same as |
|------|--------|---------|
| `Byte` | 0 to 255 | `UInt8` |
| `Int8` | -128 to 127 | |
| `Int16` | -32768 to 32767 | |
| `Int32` | -2147483648 to 2147483647 | |
| `Int64` | the values of `Int` | `Int` |
| `UInt16` | 0 to 65535 | |
| `UInt32` | 0 to 4294967295 | |
| `UInt64` | 0 to 18446744073709551615 | |
| `Float32` | 32-bit IEEE 754 | |
| `Float64` | the values of `Float` | `Float` |

`Int64` and `Int` are two names of one type, and so are `Float64` and
`Float`, and `UInt8` and `Byte`.

A number literal has a type of its own: `7` is an Int and `7.5` a Float.
Used where a sized number is expected, a literal takes that type, if its
value fits: `var b: Byte = 200` makes 200 a Byte. A literal that does not
fit is error E0063:

```text
error[E0063]: `200` does not fit in an Int8
 --> main.bazz:1:19
  |
1 | var level: Int8 = 200
  |                   ^^^ an Int8 holds -128 to 127
  |
  = help: use a value in that range, or a wider type such as `Int`
```

A literal with a minus, such as `-40`, counts as a literal too. An integer
literal fits a `Float32`; a float literal fits a `Float32` when it is not
larger than its largest value. Where a `UInt64` is expected, an integer
literal may be larger than the largest Int, up to the largest UInt64:
`var mask: UInt64 = 0xFFFF_FFFF_FFFF_FFFF`
([chapter 2](02-lexical-structure.md#numbers)).

A **constant expression** adapts the same way: a constant, or arithmetic
on literals and constants, whose value the compiler can work out. It
takes the sized type expected where it goes when its value fits, and is
E0063 when it does not:

```bazz
const MAX = 200
var limit: Byte = MAX         // fine: 200 fits a Byte
var double: Int16 = MAX * 2   // fine: 400 fits an Int16
var level: Int8 = MAX         // error E0063: 200 does not fit an Int8
```

A variable is not a constant: its value is only known while the program
runs, so `var n = 5` then `var b: Byte = n` is error E0043. Convert it:
`n.ToByte()`.

Arithmetic and comparisons work between two values of the same type, and
give that type: an `Int32` plus an `Int32` is an `Int32`. A literal or a
constant on one side takes the type of the other side, so `offset + 1` is
an Int32 too.
Two different types do not mix, apart from the Int to Float rule below;
`Int32 + Int` is error E0045:

```bazz
var count: Int32 = 10
var total: Int = 5
var sum = count + total
```

```text
error[E0045]: `+` does not apply to an Int32 and an Int
 --> main.bazz:3:11
  |
3 | var sum = count + total
  |           ^^^^^^^^^^^^^ an Int32 + an Int
  |
  = help: both sides need the same type: convert one, such as `count.ToInt64()`
```

Why so strict? Every quiet conversion between sizes is a place where a value
can stop fitting without anyone noticing. Converting yourself is one call,
and it shows where the size changes.

Every sized number overflows the way `Int` does: a result outside its range
throws an `OverflowError` ([chapter 10](10-exceptions.md)). `-x` works on
the signed types and the floats;
an unsigned number has no negative values to give, so `-x` on one is
E0045.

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
Int to become, so `ToInt()` throws a `ConversionError`.

Using a Float where an Int is expected is error E0032:

```bazz
var ratio = 2.5
var n: Int = ratio           // error E0032
var m: Int = ratio.ToInt()   // fine: you asked for it
```

Every other conversion between numbers is written too, with a method named
after the type it gives, as in C#'s `Convert.ToInt32`: `ToByte()`,
`ToInt8()`, `ToInt16()`, `ToInt32()`, `ToInt64()`, `ToUInt16()`,
`ToUInt32()`, `ToUInt64()`, `ToFloat32()` and `ToFloat64()`. Every number
has all of them:

```bazz
var count: Int32 = 40
var total: Int = count.ToInt64() + 2
var small = total.ToByte()           // a Byte
var rough = 2.75.ToInt32()           // 2, an Int32
```

A conversion to an integer type truncates toward zero, like `ToInt()`. A
value that does not fit the target (a NaN, or a number outside its range)
has nothing to become, so the conversion throws a `ConversionError`.
`ToInt()` and `Round()`
belong to Float only: they are the everyday names, and on an Int there is
nothing to round or truncate.

## Char

```bazz
var letter = 'b'
var first = "Bazz"[0]        // 'B', a Char
Console.WriteLine(letter.Code)        // 98
Console.WriteLine(letter.ToUpper())   // B
```

A `Char` is one Unicode character: a *Unicode scalar value*, a number from
0 to 0x10FFFF that is not one of the halves reserved for UTF-16. `'a'`,
`'ñ'` and `'λ'` are one Char each. Reading a String by index gives a Char,
and so does each round of `for c in text`
([chapter 5](05-statements-and-expressions.md#strings)).

A Char is not a String: `var c: Char = "a"` is error E0043. Two Chars
compare with `<`, `<=`, `>` and `>=` by their numbers, their *code
points*: `c >= 'a' && c <= 'z'` is a small Latin letter. There is no
arithmetic on Chars; `c.Code + 1` works on the number. Its text is
`c.ToString()`. Its number is `c.Code`, an Int, and `Char.FromCode(n)`
goes the other way. Not every Int is a character, so `FromCode` is marked
`throws`, and throws a `ConversionError` for a number that is not a
Unicode scalar value ([chapter 9](09-errors.md)). The other members are in
[chapter 13](13-the-bazzulto-namespace.md#char).

## Range

```bazz
var hours = 0..24
Console.WriteLine(hours.Count)          // 24
Console.WriteLine(hours.Contains(12))   // true
for h in hours { Console.WriteLine(h) }
```

`a..b` is a **range**: the Ints from `a` up to, not including, `b`. It is a
value of type `Range`, like any other: you can store it, pass it and return
it. Both ends are Ints. It has the properties `Start`, `End` and `Count` and
the method `Contains(n)`, and `for` goes over it
([chapter 5](05-statements-and-expressions.md#loops)). A range is not a
List: `var xs: List<Int> = 0..3` is error E0043.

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
`continue` or `throw`), `x` is a `T` for the rest of the block:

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

Narrowing applies to local variables and parameters only. Two kinds of
value are left out, the rule Kotlin follows too:

- a **field**: any method the code calls could set it to `null` between
  the check and the use;
- a variable from outside a **lambda**, inside the lambda: the lambda may
  run later, when the variable has changed. A lambda's own parameters and
  variables narrow as usual.

The fix for both is the same: copy the value to a local variable, and
check that.

```bazz
var nick: String? = FindNick("ana")
var shout = () => {
  var local = nick                 // a copy the lambda owns
  if local != null {
    Console.WriteLine(local.Upper())   // fine: local is a String here
  }
}
```

Comparing a value that is never null with `null` is allowed: the answer is
simply `false`, and `!=` gives `true`.

Printing a nullable value, or putting it in a string, needs no check: `null`
prints as `null`.

### Errors and null

An `Error` is a class like any other: a plain `Error` is never null, and an
`Error?` may be. The one place the language makes an Error nullable for
you is a [result](09-errors.md#the-try-expression), what a `try`
expression gives: its Error is `null` when nothing failed.

```bazz
var q, err = try Divide(10, 2)      // err is an Error?
if err != null {
  Console.WriteLine(err.Message)    // narrowed: err is an Error here
}
```

The value next to the Error, `q` here, is usable only where `err` is known
to be `null` ([chapter 9](09-errors.md#check-the-error-before-you-use-the-value)).

## How inference works

- `var x = value`: the type of `x` is the type of `value`.
- `var x: Type = value`: the value must fit `Type`. Use this when you want a
  wider type, such as `var shapes: List<Shape> = [new Circle(1.5)]`.
- `var x: Type`: no value yet. You must assign one before you read it.
- Lambda parameters take their types from where the lambda is used:
  in `nums.Filter(n => n % 2 == 0)`, `n` is an `Int` because `nums` is a
  `List<Int>`.
- A list literal takes the type of its elements. Ints and Floats mixed
  make Floats, since every Int converts to a Float: `[1, 2.5]` is a
  `List<Float>`. Any other mix is error E0043.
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

The other way, from a wider type to a narrower one, a value never fits
by itself: a `Shape` may not be a `Circle`. Ask with a type pattern,
`shape is Circle c`, which gives you `c` as a `Circle` where the answer
is yes ([chapter 5](05-statements-and-expressions.md#type-patterns)).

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

`a == b` calls `a.Equals(b)`, and `a != b` is its opposite. What `Equals`
means depends on the type:

- numbers, Bools, Chars and Strings are equal when their values are;
- **structs**, anonymous objects and tuples are equal when their fields are
  equal one by one, in order: the compiler writes their `Equals` and
  `HashCode` for you;
- **class instances** compare by identity: `Object.Equals` is true only
  when both are the same object. A class may override `Equals` to compare
  something else ([chapter 6](06-classes.md#the-members-of-object)).

```bazz
Console.WriteLine((1, "a") == (1, "a"))                          // true: same values
Console.WriteLine(new { x = 1, y = 2 } == new { x = 1, y = 2 })  // true: same values
Console.WriteLine(new Point(1, 2) == new Point(1, 2))            // false: two objects
```

Why the difference? An anonymous object, a tuple or a struct is just data,
so two with the same data are the same thing. A class instance has an
identity of its own: two bank accounts with the same balance are still two
accounts.

Equal values give the same `HashCode()`. For a class instance that does
not override it, that is the only promise: the number itself is not
specified, and may differ between runs and between versions of Bazz
([chapter 13](13-the-bazzulto-namespace.md#object)).

`==` compares two values when one fits the other's type; anything else is
error E0045, because the two could never be equal. `null` is the
exception: any value may be compared with it.
