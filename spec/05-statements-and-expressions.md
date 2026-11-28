# 5. Statements and expressions

A **statement** does something: declares a variable, loops, returns. An
**expression** computes a value: `year + 1`, `Divide(10, 2)`, `n => n * 2`.
This chapter covers both, then the built-in functions and methods.

## Blocks and control flow

Blocks are always in braces, even for one statement. Conditions need no
parentheses.

```bazz
if p > 5 {
  break
} else if p == 5 {
  Print("five")
} else {
  total += p
}
```

Why braces and not indentation? Because a multi-line lambda or a long
`.Filter(...).Map(...)` chain stays unambiguous with braces, and copying code
between places cannot change what it means.

A condition must be a `Bool`. `if count { ... }` with an Int is a compile
error: write `if count > 0`.

### Loops

```bazz
while i < 10 { i += 1 }

for p in primes { Print(p) }        // every element of a list

for i in 0..3 { Print(i) }          // 0, 1, 2

for i, name in names {              // the position and the element
  Print("{i}: {name}")              // 0: Ana, 1: Bob, ...
}
```

`a..b` is a **half-open range**: it starts at `a` and stops before `b`. So
`0..n` runs exactly `n` times, which is what you want when you count list
positions.

With two names, `for i, x in xs`, the first name gets the position of the
element, starting at 0, and the second the element itself. This form works
on lists. A range has no positions apart from its own numbers, so
`for i, x in 0..10` is a compile error: write `for x in 0..10`.

`break` leaves the loop. `continue` jumps to the next round. Both are compile
errors outside a loop.

### Assignment

```bazz
total = 0
total += p      // also -=, *=, /=
primes[0] = 1   // one element of a list
counts[i] += 1
_ = Divide(5, 0)
```

Assignment is a statement, not an expression: `if (x = 5)` does not exist.
Assigning to `_` evaluates the right side and throws the result away on
purpose; see [chapter 9](09-errors.md#discarding-an-error-on-purpose).

The left side is a variable, a field (`this.x`, `ana.age`), an element of a
list (`xs[i]`, see [Lists](#lists)) or `_`. Anything else, such as a call,
has no place to store the value, and is error E0052:

```text
error[E0052]: `Area()` cannot be assigned to
 --> main.bazz:1:1
  |
1 | Area() = 4.5
  | ^^^^^^ this is on the left of `=`
  |
  = help: assign to a variable, a field, a list element or `_`, such as `total = 0` or `xs[i] = 0`
```

## defer

`defer` schedules a call to run when the current function returns. It works
as in Go, so cleanup sits right next to the code that needs it:

```bazz
function Copy(from: String, to: String) Error {
  var source = new File(from).Try()
  defer source.Close()
  var target = new File(to).Try()
  defer target.Close()
  // ... copy; every return below closes both files
  return null
}
```

The rules:

- A deferred call runs on every return from the function, including a
  return made by `.Try()`.
- Deferred calls run in reverse order: the last one deferred runs first.
  Here `target` is closed before `source`, the opposite of how they were
  opened.
- The arguments of a deferred call are evaluated when the `defer` statement
  runs, not when the call runs. `defer Print(count)` prints the value
  `count` had at the `defer` line.
- Deferred calls do not run on a [panic](10-panics.md). A panic aborts the
  program without unwinding, and there is no `recover`.

`defer` may appear in any block of a function, a method, a constructor or a
lambda, however deeply nested. It always belongs to that function: a call
deferred inside a loop or an `if` still runs when the function returns, not
when the block ends.

```bazz
function PrintAll(paths: List<String>) Error {
  for path in paths {
    var file = new File(path).Try()
    defer file.Close()       // runs when PrintAll returns, not after each round
    Print(file.Read())
  }
  return null
}
```

Outside every function, in the top-level code of `main.bazz`, there is no
function to return from, so `defer` there is a compile error.

## Operators

From the loosest to the tightest binding:

| Operators | Meaning | Chaining |
|-----------|---------|----------|
| `\|\|` | or | left to right |
| `&&` | and | left to right |
| `==` `!=` | equal, not equal | none |
| `<` `<=` `>` `>=` | comparison | none |
| `..` | range | none |
| `+` `-` | add, subtract; `+` also joins Strings | left to right |
| `*` `/` `%` | multiply, divide, remainder | left to right |
| `!` `-` `typeof` | not, negate, type of (prefix) | nest: `- -x` |
| `.m` `(args)` `[i]` | member, call, index (postfix) | left to right |

So `a + b * c` is `a + (b * c)`, and `x > 1 && x < 10` needs no parentheses.

The last column says what happens when two operators of the same row meet.
"Left to right" means the pair on the left groups first: `a - b - c` is
`(a - b) - c`, and `a.b(c)[d]` reads one step at a time from the left.

"None" means two operators of that row cannot follow each other.
`a < b < c` and `a == b == c` are error E0050. Why? In mathematics,
`a < b < c` means "b is between a and c". Read left to right, it would
compare the Bool `a < b` with `c`, which is almost never what you meant.
The compiler says how to write the mathematical meaning:

```text
error[E0050]: unexpected `<` after `low < x`
 --> main.bazz:1:23
  |
1 | var inRange = low < x < high
  |                       ^ comparisons do not chain
  |
  = help: compare twice and join with `&&`: `low < x && x < high`
```

Operators of different rows still mix: `a < b == c < d` is
`(a < b) == (c < d)`. Parentheses always say which comes first, so
`(a == b) == c` is fine.

`&&` and `||` stop early: in `a && b`, `b` is not evaluated when `a` is
false.

## Lambdas

A **lambda** is a function without a name, written where it is used.

```bazz
var double = (x: Int) => x * 2
var add = (a: Int, b: Int) => a + b
Print(nums.Filter(n => n % 2 == 0))     // [2, 4, 6, 8, 10]
```

- One parameter needs no parentheses: `n => n * 2`.
- Several, or none, need them: `(a, b) => a + b`, `() => 42`.
- Parameter types are inferred from where the lambda is used. Write them
  when there is nothing to infer from, as in `var double = (x: Int) => ...`.
- The return type comes from the body. You can also write it after the
  parameter list, as for a function: `(x: Int) Int => x * 2`, or
  `(a: Int, b: Int) (Int, Error) => Divide(a, b)`. It needs the
  parentheses, even for one parameter, so `n => n * 2` stays the short
  form.
- The first `=>` after the return type starts the body. A lambda that
  returns a function therefore groups its return type in parentheses
  ([chapter 4](04-declarations.md#functions-are-values)):
  `() ((Int) => Int) => x => x + 1`.
- The body is one expression, or a block with `return`:

```bazz
function MakeCounter() () => Int {
  var n = 0
  return () => {
    n += 1
    return n
  }
}
var next = MakeCounter()
Print(next(), next(), next())   // 1 2 3
```

The lambda in `MakeCounter` keeps using `n` after `MakeCounter` returned.
This is a **closure**: a function that captures variables from where it was
written. Each call to `MakeCounter` makes a new `n`.

## Lists

```bazz
var primes = [2, 3, 5, 7, 11]
Print(primes[0])          // 2
primes.Add(13)
```

Indexes start at 0. An index outside the list is a [panic](10-panics.md).

`[]` is an empty list. It has no elements to take a type from, so its type
comes from where it goes ([chapter 3](03-types.md#how-inference-works)):

```bazz
var names: List<String> = []
```

A list can be changed in place, one element at a time. The index rules are
the same as for reading, so an index outside the list is a panic:

```bazz
primes[0] = 1
counts[i] += 1
```

A [String](#strings) can be read by index too, but never changed this way,
or any other way: Strings are immutable
([chapter 3](03-types.md#strings-are-immutable)).

Lists have these methods, most of which take a lambda:

| Method | Result |
|--------|--------|
| `Map(f)` | a new list with `f` applied to each element |
| `Filter(f)` | a new list with the elements where `f` is true |
| `Reduce(initial, f)` | one value, folded from left to right |
| `Sum()` | the sum of a list of numbers |
| `Count()`, `Count(f)` | the number of elements, or of those where `f` is true |
| `First()`, `First(f)` | the first element, or the first where `f` is true; a [panic](10-panics.md) if there is none |
| `FirstOrNull()`, `FirstOrNull(f)` | the same, but `null` if there is none; the result is a `T?` |
| `ForEach(f)` | calls `f` on each element |
| `Add(x)` | appends `x` |
| `Join(separator)` | a String of the elements |
| `Contains(x)` | whether `x` is in the list |
| `Length` | the number of elements (a property, no parentheses) |

Chains read top to bottom, one step per line:

```bazz
var loud = words
  .Filter(w => w.Length > 4)
  .Map(w => w.Upper())
  .Join(", ")
```

## Strings

`Length`, `Upper()`, `Lower()`, `Split(separator)`, `Contains(text)`, and
`+` to join two Strings. `name[i]` reads one character, as a String of length 1:
`"Bazz"[1]` is `"a"`. The index counts characters, not bytes, so
`"año"[2]` is `"o"`, and it starts at 0, as for lists. An index outside the
String is a [panic](10-panics.md). Reading is all an index does on a
String: `name[0] = "b"` is a compile error, because Strings are immutable
([chapter 3](03-types.md#strings-are-immutable)). Interpolation (`"Hi {name}"`) is described in
[chapter 2](02-lexical-structure.md#string-interpolation).

## Numbers

`Round(digits)` rounds a number to that many decimal places:
`3.14159.Round(2)` is `3.14`. `ToInt()` turns a Float into an Int; it is
the only way to go from Float to Int ([chapter 3](03-types.md#converting-between-numbers)).

## Built-in functions

These are visible everywhere, without an import. A declaration of your own
with the same name hides one where it is visible, as in C#
([chapter 11](11-namespaces-and-visibility.md#how-a-name-is-found)):

| Function | What it does |
|----------|--------------|
| `Print(a, b, ...)` | prints its arguments separated by spaces, then a newline |
| `Panic(message)` | stops the program; see [chapter 10](10-panics.md) |
| `Error(message)` | builds an Error; see [chapter 9](09-errors.md) |
| `ParseInt(text)` | reads an Int from a String; returns `(Int, Error)` |

`Print` shows a class instance as `Point { x: 3, y: 4 }`. A class can choose
its own text by declaring `function ToString() String`.

## Commas separate, they never end

Wherever items are separated by commas, a comma always promises one more
item. A comma after the last one is error E0050. That holds for list
literals, the arguments of a call, the parameters of a function or a
lambda, type arguments and type parameters, tuples and tuple types, the
fields of `new { }`, selective imports, the bases of a class or an
interface, `where` constraints, `return a, b` and `var a, b = ...`:

```text
error[E0050]: unexpected `,` at the end of the list
 --> main.bazz:1:7
  |
1 | F(a, b,)
  |       ^ nothing comes after this comma
  |
  = help: remove the `,`; a list does not end with a comma
```

Why so strict? One rule everywhere is easier to remember than a list of
places where a trailing comma is allowed. It also keeps `(a,)` from
looking like a tuple of one: it is the same error, and `(a)` is just `a`
in parentheses.

## When the code does not follow the grammar

The chapters of this reference describe how each statement, expression and
declaration is written. Code that does not follow them, such as a missing
`)` or two statements on one line without a `;` between them, is error
E0050. The message says what the compiler expected and what it found:

```text
error[E0050]: expected end of line, found `var`
 --> main.bazz:1:15
  |
1 | var total = 0 var count = 1
  |               ^^^ expected end of line
  |
  = help: put each statement on its own line, or separate them with `;`
```

The compiler reports every such mistake in a file, not only the first one:
after a mistake it skips to the end of that statement and goes on.
