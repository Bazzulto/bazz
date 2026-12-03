# 5. Statements and expressions

A **statement** does something: declares a variable, loops, returns. An
**expression** computes a value: `year + 1`, `Divide(10, 2)`, `n => n * 2`.
This chapter covers both, then the methods of lists and Strings and a
first look at the library.

## Blocks and control flow

Blocks are always in braces, even for one statement. Conditions need no
parentheses.

```bazz
if p > 5 {
  break
} else if p == 5 {
  Console.WriteLine("five")
} else {
  total += p
}
```

Why braces and not indentation? Because a multi-line lambda or a long
`.Filter(...).Map(...)` chain stays unambiguous with braces, and copying code
between places cannot change what it means.

A condition must be a `Bool`. `if count { ... }` with an Int is error
E0043: write `if count > 0`.

### Code that is never reached

After `return`, `throw`, `break` or `continue`, the code that follows in
the same block never runs. Neither does the code after an `if` whose
branches all leave, nor after a `while true` with no `break`. That code is
almost always a mistake, a line left behind or one in the wrong place, so
the first statement no path reaches gets warning W0012. The statements
after it are unreachable for the same reason and get no warning of their
own. It is a warning, not an error: the program still runs, without that
code.

```text
warning[W0012]: this code is never reached
 --> main.bazz:3:3
  |
3 |   Console.WriteLine("clamped")
  |   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^ no path gets past the `return` before it
  |
  = help: remove it, or move it before the `return`
```

### Loops

```bazz
while i < 10 { i += 1 }

for p in primes { Console.WriteLine(p) }  // every element of a list

for i in 0..3 { Console.WriteLine(i) }  // 0, 1, 2

for c in "Bazz" { Console.WriteLine(c) }  // every Char of a String

for i, name in names {              // the position and the element
  Console.WriteLine("{i}: {name}")  // 0: Ana, 1: Bob, ...
}
```

`a..b` is a **half-open range**: it starts at `a` and stops before `b`. So
`0..n` runs exactly `n` times, which is what you want when you count list
positions. A range is a value of type `Range`
([chapter 3](03-types.md#range)), so it can also be stored first:
`var hours = 0..24`, then `for h in hours`.

`for x in e` goes over anything that is an `IEnumerable<T>`: a List, a
String (its Chars), a Range (its Ints), or an object of a class that
implements the interface ([Iteration](#iteration)). `x` is a `T`. Anything
else is error E0043.

With two names, `for a, b in e`, the rule is exact:

- over a **List**, `a` is the position of the element, an Int starting at
  0, and `b` the element;
- over any **other** `IEnumerable<T>`, `T` must be a pair, `(A, B)`, and
  the two names take it apart: `a` is the `A`, `b` the `B`. That is how
  `for key, value in dictionary` reads a dictionary, whose elements are
  `(K, V)` pairs.

Anything else is error E0043. A String or a Range gives single values, not
pairs, so `for i, c in "abc"` is an error:

```text
error[E0043]: `for i, c` needs a List or pairs, and `"abc"` gives Chars
 --> main.bazz:1:5
  |
1 | for i, c in "abc" { }
  |     ^ each value is a Char, not a pair
  |
  = help: write `for c in "abc"`
```

`break` leaves the loop. `continue` jumps to the next round. Outside a
loop, both are error E0079. A lambda is a function of its own, so a loop
around the lambda is not its loop: `break` in the body of a lambda passed
to `ForEach` is E0079 too. Leave the lambda with `return`.

```text
error[E0079]: `break` is not inside a loop
 --> main.bazz:2:21
  |
2 |   if name == "Bo" { break }
  |                     ^^^^^ there is no `for` or `while` around it
  |
  = help: a lambda is a function of its own, and the loop around it is not its loop; use `return` to leave the lambda
```

### Iteration

`for` works through two interfaces of the library, as in C#:

```bazz
public interface IEnumerable<T> {
  function GetEnumerator() IEnumerator<T>
}

public interface IEnumerator<T> {
  function MoveNext() Bool
  Current: T { get; }
}
```

An `IEnumerable<T>` is something you can go over; each time you do, it
gives you a fresh `IEnumerator<T>`, which walks it once. `for x in e { ... }`
means:

```bazz
var walk = e.GetEnumerator()
while walk.MoveNext() {
  var x = walk.Current
  // ...
}
```

`MoveNext()` steps to the next element and says whether there was one;
`Current` is the element it stepped to. A class of your own works with
`for` once it implements `IEnumerable<T>`:

```bazz
class Countdown : IEnumerable<Int> {
  readonly start: Int

  public new(start: Int) { this.start = start }

  public function GetEnumerator() IEnumerator<Int> {
    return new CountdownWalk(start)
  }
}

class CountdownWalk : IEnumerator<Int> {
  next: Int

  public new(start: Int) { this.next = start + 1 }

  public function MoveNext() Bool {
    next -= 1
    return next > 0
  }

  public Current: Int => next
}

for n in new Countdown(3) { Console.WriteLine(n) }   // 3, 2, 1
```

Lists, Strings and Ranges are `IEnumerable` already, so a List fits where
an `IEnumerable<T>` is expected: `var all: IEnumerable<Int> = [1, 2]`.

### Assignment

```bazz
total = 0
total += p      // also -=, *=, /=
primes[0] = 1   // one element of a list
counts[i] += 1
_ = try Divide(5, 0)
```

Assignment is a statement, not an expression: `if (x = 5)` does not exist.
Assigning to `_` evaluates the right side and throws the result away on
purpose; see [chapter 9](09-errors.md#discarding-an-error-on-purpose).

The left side is a variable, a field (`this.x`, `ana.age`), a property with
a `set`, an element of a list (`xs[i]`, see [Lists](#lists)), an element of
an object whose class declares an indexer with a `set`
([chapter 6](06-classes.md#indexers)), or `_`. Anything else, such as a
call, has no place to store the value, and is error E0052:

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
function Copy(from: String, to: String) throws {
  var source = new File(from)
  defer source.Close()
  var target = new File(to)
  defer target.Close()
  // ... copy; every way out below closes both files
}
```

The rules:

- A deferred call runs on every return from the function, and when an
  [exception](10-exceptions.md) leaves the function, such as one that
  `new File(to)` throws above.
- Deferred calls run in reverse order: the last one deferred runs first.
  Here `target` is closed before `source`, the opposite of how they were
  opened.
- The arguments of a deferred call are evaluated when the `defer` statement
  runs, not when the call runs. `defer Console.WriteLine(count)` prints the value
  `count` had at the `defer` line.
- While an exception leaves the function, the `finally` blocks inside it
  run first, then its deferred calls
  ([chapter 10](10-exceptions.md#unwinding-finally-and-defer)). A deferred
  call that throws replaces the exception going on, and the deferred calls
  left still run.
- Deferred calls do not run on a [fatal error](10-exceptions.md#fatal-errors):
  a full call stack or exhausted memory stops the program at once.

`defer` may appear in any block of a function, a method, a constructor or a
lambda, however deeply nested. It always belongs to that function: a call
deferred inside a loop, an `if` or a `try` still runs when the function
returns, not when the block ends.

```bazz
function PrintAll(paths: List<String>) throws {
  for path in paths {
    var file = new File(path)
    defer file.Close()       // runs when PrintAll returns, not after each round
    Console.WriteLine(file.Read())
  }
}
```

Outside every function, in the top-level code of `main.bazz`, there is no
function to return from, so `defer` there is error E0080:

```text
error[E0080]: `defer` is used outside a function
 --> main.bazz:1:1
  |
1 | defer Console.WriteLine("bye")
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ the script has no function to return from
  |
  = help: move it into a function, or make the call at the end of the script
```

## Exceptions: throw and try

```bazz
try {
  Console.WriteLine(Load(path))
} catch (e: Error) {
  Console.WriteLine("could not load: {e}")
} finally {
  Console.WriteLine("done")
}
```

`throw` throws an Error, `try` with `catch` and `finally` takes what is
thrown and runs cleanup, and the `try` expression gives what is thrown as
a value. [Chapter 9](09-errors.md) describes the Error, `throw` and the
`try` expression; [chapter 10](10-exceptions.md) describes `try` with
`catch` and `finally`, and the `throws` a function that can throw is
marked with.

## Operators

From the loosest to the tightest binding:

| Operators | Meaning | Chaining |
|-----------|---------|----------|
| `try` | the value, or the exception thrown, as a result (prefix) | starts a whole expression |
| `\|\|` | or | left to right |
| `&&` | and | left to right |
| `==` `!=` | equal, not equal | none |
| `<` `<=` `>` `>=` `is` | comparison, [pattern test](#is-tests-a-pattern) | none |
| `..` | range | none |
| `+` `-` | add, subtract; `+` also joins Strings | left to right |
| `*` `/` `%` | multiply, divide, remainder | left to right |
| `switch` | match a value against patterns | left to right |
| `!` `-` `typeof` | not, negate, type of (prefix) | nest: `- -x` |
| `.m` `(args)` `[i]` | member, call, index (postfix) | left to right |

So `a + b * c` is `a + (b * c)`, and `x > 1 && x < 10` needs no parentheses.
`try` reaches as far right as the expression goes: `try a / b` is
`try (a / b)` ([chapter 9](09-errors.md#the-try-expression)).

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

Each operator works on some types only:

- `+`, `-`, `*`, `/` and `%` on two numbers of the same type, which they
  give back; an Int and a Float give a Float
  ([chapter 3](03-types.md#sized-numbers)). `+` also joins two Strings;
- `<`, `<=`, `>` and `>=` on two numbers of the same type, or an Int and a
  Float, and on two Chars, by their code points;
- `==` and `!=` on two values where one fits the other's type
  ([chapter 3](03-types.md#equality));
- `!`, `&&` and `||` on Bools; `-x` on a signed number; `typeof` on any
  value;
- `a..b` on two Ints: it makes a [Range](03-types.md#range).

An operator on other types is error E0045:

```text
error[E0045]: `+` does not apply to a String and an Int
 --> main.bazz:1:13
  |
1 | var label = "total: " + 3
  |             ^^^^^^^^^^^^^ a String + an Int
  |
  = help: `+` adds two numbers or joins two Strings; to put a value in a String, write `"{x}"`
```

## switch

```bazz
enum Color { Red, Green, Blue }

var hex = color switch {
  Color.Red => "#f00",
  Color.Green => "#0f0",
  Color.Blue => "#00f"
}

var size = count switch {
  0 => "empty",
  1 => "one",
  _ => "many"
}
```

A `switch` expression compares a value with a list of **patterns**, in
order, and gives the value of the first **arm** that matches. It is
written as in C#: the value, `switch`, then the arms in braces, each
`pattern => value`, separated by commas. As everywhere in Bazz, no comma
comes after the last arm ([Commas](#commas-separate-they-never-end)).

A pattern is one of:

- a **constant**: a literal such as `0`, `"yes"` or `null`, or the name
  of a `const`; it matches a value equal to it (`==`);
- an **enum value**, such as `Color.Red`;
- a **type**, with or without a name after it, such as `Circle c` or
  `Circle`: it matches a value of that type, or of a type derived from it
  ([Type patterns](#type-patterns));
- `_`, the **discard**, which matches anything.

A pattern is something the compiler can read without running the program,
so it can tell which values no arm matches. Anything else, such as a
variable, is error E0066:

```text
error[E0066]: `limit` cannot be a pattern
 --> main.bazz:2:24
  |
2 | var size = 12 switch { limit => "at the limit", _ => "other" }
  |                        ^^^^^ this is computed while the program runs
  |
  = help: a pattern is a constant, an enum value such as `Color.Red`, a type such as `Circle c`, or `_`; compare other values with `if`
```

A pattern must be able to match the value: `"two"` against an Int is
error E0043.

The value of the `switch` has one type, taken like the type of a list
([chapter 3](03-types.md#how-inference-works)): the type expected where
the `switch` goes, or else the type of the first arm, which every other
arm must fit (Ints and Floats mixed make Floats).

An arm may add a **guard**: `when` and a condition after its pattern.
The arm is taken only when the pattern matches *and* the condition is
true; otherwise the next arm is tried. The condition is a Bool (E0043),
and it sees the name the pattern binds:

```bazz
var size = shape switch {
  Circle c when c.Radius > 10.0 => "a big circle",
  Circle c => "a circle",
  _ => "something else"
}
```

The arms are tried in order, so an arm that can only take values an
earlier arm already takes can never run. That is error E0083. An arm
with `when` takes only some of its values, so it never hides the arms
after it:

```text
error[E0083]: this arm can never run
 --> main.bazz:3:3
  |
3 |   Circle c => "a circle"
  |   ^^^^^^^^ `Shape s` on line 2 matches every value this arm matches
  |
  = help: the arms are tried in order: move this arm above the broader one, or remove it
```

When no arm matches, the program has no value to go on with, so a `switch`
that matches nothing at run time throws a `SwitchError`
([chapter 10](10-exceptions.md)). Over an enum,
the compiler sees it coming: a `switch` with no `_` that leaves out a value
of the enum is warning W0011, with the values it leaves out:

```text
warning[W0011]: this switch leaves out `Color.Blue`
 --> main.bazz:4:11
  |
4 | var hex = c switch { Color.Red => "#f00", Color.Green => "#0f0" }
  |           ^ a Color that no arm matches throws a SwitchError here
  |
  = help: add an arm for it, or `_ => ...` for every other value
```

### Open enums need a `_`

An enum you declare is **closed**: its values are the ones you wrote, and
only you can add one. So a `switch` with an arm for each of them is
complete and needs no `_`. When you add a value later, W0011 shows you
every `switch` that must learn about it.

Some enums of the library are **open** instead
([chapter 13](13-the-bazzulto-namespace.md#open-and-closed-enums)): a
later version of the library may give them more values. Your program is
compiled against the values of today, and a value it has never heard of
could still reach its `switch`. So a `switch` over an open enum must have
a `_`, even when it has an arm for every value there is now. With the `_`
in place, a value the library adds goes to that arm, and your program
keeps working. Here `FileMode`, the open enum of `Bazzulto.IO`, is
switched over:

```bazz
import Bazzulto.IO

var mode = FileMode.Create
var verb = mode switch {
  FileMode.Open => "open",
  FileMode.Create => "create",
  FileMode.Append => "append",
  _ => "use"
}
```

Without the last arm, it is error E0077:

```text
error[E0077]: this switch on `FileMode` needs a `_` arm
 --> main.bazz:4:12
  |
4 | var verb = mode switch {
  |            ^^^^ `FileMode` is open: a later version of the library may add values
  |
  = help: add `_ => ...` for the values no arm names, those of today and those to come
```

Only the library declares open enums. Bazz has no way to write one, so
every enum of your program is closed.

### How tightly `switch` binds

`switch` binds looser than the prefix operators and tighter than `*`:
`-x switch { ... }` matches `-x`, and `a + b switch { ... }` matches `b`.

## Type patterns

```bazz
abstract class Expr { }
class Num : Expr {
  public value: Int
  public new(value: Int) { this.value = value }
}
class Add : Expr {
  public left: Expr
  public right: Expr
  public new(left: Expr, right: Expr) { this.left = left; this.right = right }
}

function Eval(e: Expr) Int {
  return e switch {
    Num n => n.value,
    Add a => Eval(a.left) + Eval(a.right),
    _ => 0
  }
}
```

Code that walks a structure, like a compiler walking its syntax tree, must
ask what each piece *is* while the program runs: `e` is an `Expr`, but
which kind? A **type pattern** asks. `Num n` matches when the value is a
`Num`, or of a class derived from `Num`, and gives it a name, `n`, whose
type is `Num`. In the arm, `n.value` is fine: `n` is known to be a Num.
`Num` alone, with no name, only tests.

A type pattern never matches `null`: `null` is not of any type. To take
`null`, write an arm for it, `null => ...`, before or after the others.
That is also why a type pattern has no `?`: `Circle? c` is error E0086,
and the help says to write `null` in an arm of its own.

### Which types can be tested

A value of type `Expr` may be a `Num` while the program runs, so `Num`
can be tested. The type you test must be one the value can really have:

- the value's own type, or a class derived from it: on a `Shape`,
  `Circle`;
- an interface, or, on an interface, a class you can derive from: a
  class derived from it could implement the interface;
- on an `Object` (or an `Object?`), any type at all: a number, a String,
  a List, a struct, a class, an enum, an Error;
- a type parameter, `T`: the test uses the type it stands for in that
  call ([chapter 7](07-generics.md#type-arguments-while-the-program-runs)).

Anything else can never match, and is error E0082. A struct and the
built-in types, such as `Int` and `String`, have no derived types, so an
`Int` is never a `Float`: a type pattern tests what the value *is*, and
does not convert it.

```text
error[E0082]: a Shape is never a Point
 --> main.bazz:5:13
  |
5 | if shape is Point p {
  |             ^^^^^^^ this pattern can never match
  |
  = help: a type pattern tests what the value may be while the program runs: `Shape` itself, a class derived from it, or an interface
```

A generic type is tested with its type arguments: `List<Int> xs` matches
a List of Ints and not a List of Strings, because every List knows its
element type while the program runs. A generic type without its type
arguments, `List xs`, is error E0044, as anywhere a type is written.

A bare name such as `Circle` can be a type or a constant, like `MAX`.
When the name is a type, the pattern is a type pattern; otherwise it is a
constant. Naming keeps them apart: types are PascalCase and constants
UPPER_CASE ([chapter 2](02-lexical-structure.md#naming)).

### A switch with type patterns matches every value

```bazz
var text = shape switch {
  Circle c => "a circle of {c.Radius}",
  Square s => "a square of {s.Side}",
  _ => "another shape"
}
```

A `switch` with a type pattern must match every value of its subject:
otherwise it is error E0084. Why so strict? Any class may get a new
derived class later, perhaps in another file, and a `switch` that names
only the classes of today would let it through to a `SwitchError`. Over
an enum the compiler can list what is missing (W0011); over classes it
cannot, so it asks for the last arm up front. That arm is `_`, or the
subject's own type (`Shape other => ...`), which takes every value
that is not null. When the subject is nullable, `null` needs an arm too,
or `_`:

```text
error[E0084]: this switch does not match every Shape
 --> main.bazz:1:12
  |
1 | var text = shape switch {
  |            ^^^^^ a value no arm matches would throw a SwitchError here
  |
  = help: add `_ => ...` as the last arm, or an arm for `Shape` itself
```

An arm with `when` does not count: its guard may be false.

## is tests a pattern

```bazz
if shape is Circle c {
  Console.WriteLine(c.Radius)
}
var big = shape is Circle c && c.Radius > 10.0
```

`value is pattern` is a Bool: true when the value matches the pattern.
The pattern is any pattern of a `switch` arm except `_`, which would
always be true, and without `when`; use `&&` for that. A constant works
too: `count is 0`, `nick is null`.

`is` sits with the comparisons in the [table of operators](#operators),
so `shape is Circle c && c.Radius > 10.0` tests first and joins with
`&&` after. Like a comparison, it does not chain.

`is` changes nothing about the variable it tests: after
`if shape is Circle`, `shape` is still a `Shape`. To use the value as a
Circle, give it a name: `if shape is Circle c`. What a test does tell is
about `null` ([chapter 3](03-types.md#checking-for-null)): where
`nick is String` or `nick is Circle c` is true, `nick` is not null, and
`nick is null` narrows like `nick == null`. One difference: `null` is a
pattern, and like every pattern it must be able to match, so on a value
that is never null, `x is null` is error E0043, where `x == null` is
simply false.

### Where a pattern's name lives

The name a pattern binds is a new variable. It follows the rules of
every local name ([chapter 4](04-declarations.md)): it may not repeat a
name of the same scope (E0018), and hiding a variable from around it is
warning W0005. Its scope is small on purpose:

- in a `switch`, the arm: its guard and its value. The next arm may bind
  the same name;
- for `is`, the statement that holds the test: an `if` or a `while`, with
  its condition and its blocks, or any other statement. The statements
  after it do not see the name, so two `if`s in a row may both bind `c`.

Inside its scope, the variable has a value only where the test is true.
The compiler follows the test through `&&`, `||` and `!`, the way it
follows assignments ([chapter 4](04-declarations.md)). In
`if shape is Circle c { ... } else { ... }`, `c` has its value in the
first block and not in the `else`; after `!(shape is Circle c)` it has
it in the `else`. Reading it where the test may be false is error
E0085:

```text
error[E0085]: `c` is read where `shape is Circle c` may be false
 --> main.bazz:4:21
  |
4 |   Console.WriteLine(c.Radius)
  |                     ^ `c` has a value only where the test is true
  |
  = help: use `c` where the test is true: in the block of `if shape is Circle c { ... }`, or after `&&` in the same condition
```

Rejected alternative: C#'s wider scope, where the name of
`if !(shape is Circle c) { return }` lives on after the `if`. It saves a
level of nesting, but then two tests in a row cannot both call their
value `c`, and the name outlives the test that gave it its meaning. In
Bazz, write the code that needs `c` inside the `if`.

## Lambdas

A **lambda** is a function without a name, written where it is used.

```bazz
var double = (x: Int) => x * 2
var add = (a: Int, b: Int) => a + b
Console.WriteLine(nums.Filter(n => n % 2 == 0))  // [2, 4, 6, 8, 10]
```

- One parameter needs no parentheses: `n => n * 2`.
- Several, or none, need them: `(a, b) => a + b`, `() => 42`.
- Parameter types are inferred from where the lambda is used. Write them
  when there is nothing to infer from, as in `var double = (x: Int) => ...`.
- The return type comes from the body. You can also write it after the
  parameter list, as for a function: `(x: Int) Int => x * 2`, or
  `(a: Int, b: Int) (Int, Int) => MinMax([a, b])`. It needs the
  parentheses, even for one parameter, so `n => n * 2` stays the short
  form.
- A lambda that can throw may be marked `throws`, after its return type or
  its parameters: `(p: String) String throws => Read(p)`. One that is not
  marked throws when its body does, unless it goes where a function that
  does not throw is expected
  ([chapter 10](10-exceptions.md#lambdas-and-function-types)).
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
Console.WriteLine("{next()} {next()} {next()}")   // 1 2 3
```

The lambda in `MakeCounter` keeps using `n` after `MakeCounter` returned.
This is a **closure**: a function that captures variables from where it was
written. Each call to `MakeCounter` makes a new `n`.

In the same way, each round of a loop makes new variables: the variable of
a `for`, and every variable declared in the body of a loop. A closure made
in one round keeps that round's variable:

```bazz
var fs: List<() => Int> = []
for i in 0..3 {
  fs.Add(() => i)
}
Console.WriteLine(fs.Map(f => f()))   // [0, 1, 2]
```

## Lists

```bazz
var primes = [2, 3, 5, 7, 11]
Console.WriteLine(primes[0])  // 2
primes.Add(13)
var mixed = [1, 2.5]          // a List<Float>: the Int becomes a Float
```

Indexes start at 0. An index outside the list throws an `IndexError`
([chapter 10](10-exceptions.md)).

`[]` is an empty list. It has no elements to take a type from, so its type
comes from where it goes ([chapter 3](03-types.md#how-inference-works)):

```bazz
var names: List<String> = []
```

A list can be changed in place, one element at a time. The index rules are
the same as for reading, so an index outside the list throws an
`IndexError`:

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
| `First()`, `First(f)` | the first element, or the first where `f` is true; a `NotFoundError` ([chapter 10](10-exceptions.md)) if there is none |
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
`+` to join two Strings. `name[i]` reads one character, as a
[Char](03-types.md#char): `"Bazz"[1]` is `'a'`. The index counts
characters, not bytes, so `"año"[2]` is `'o'`, and it starts at 0, as for
lists. An index outside the String throws an `IndexError`
([chapter 10](10-exceptions.md)). Reading is
all an index does on a String: `name[0] = 'b'` is error E0049, because
Strings are immutable ([chapter 3](03-types.md#strings-are-immutable)).
`for c in name` goes over the characters, each a Char. Interpolation (`"Hi {name}"`) is described in
[chapter 2](02-lexical-structure.md#string-interpolation).

## Numbers

`Round(digits)` rounds a Float to that many decimal places:
`3.14159.Round(2)` is `3.14`. `ToInt()` turns a Float into an Int. Both
belong to Float only. Every number also converts to every other one with a
method named after the type it gives, such as `ToInt32()` or `ToFloat64()`
([chapter 3](03-types.md#converting-between-numbers)).

## The library

Bazz has no loose global functions. Everything the language gives you
lives in a type of the namespace `Bazzulto`, which every file imports
without writing it, as C# imports `System` for you. So the things you need
first are static functions of a few classes:

| Call | What it does |
|------|--------------|
| `Console.WriteLine(value)` | prints the value, then a newline |
| `Console.Write(value)` | prints the value, with no newline |
| `Debug.Assert(condition, message)` | in a debug build, throws an `AssertionError` with `message` when `condition` is false |
| `Int.Parse(text)` | reads an Int from a String; throws a `FormatError` when the text is not one |
| `new Error(message)` | builds an Error; see [chapter 9](09-errors.md) |

```bazz
var n, err = try Int.Parse("42")
if err != null {
  throw new Error("not a number: {err}")
}
Console.WriteLine("n + 1 = {n + 1}")
```

A declaration of your own with the same name, such as a class `Console`,
hides the library's where it is visible, because the implicit import is
the last place a name is looked for
([chapter 11](11-namespaces-and-visibility.md#how-a-name-is-found)).
[Chapter 13](13-the-bazzulto-namespace.md) lists everything `Bazzulto`
declares.

`Console.WriteLine` shows a value through its `ToString()`: a class
instance as `Point { x: 3, y: 4 }`, unless the class overrides `ToString`
([chapter 6](06-classes.md#the-members-of-object)).

### Formatting

`String.Format(template, args...)` builds a String from a template with
numbered placeholders, `{0}`, `{1}` and so on, each replaced by the
argument at that position, converted with its own `ToString()`. A String
has the same method itself: `template.Format(args...)`.

In a string literal, `{` starts an interpolation
([chapter 2](02-lexical-structure.md#string-interpolation)), so a literal
template escapes its braces: `\{0}`. A template read while the program
runs, from a file or from the user, writes `{0}` plainly.

```bazz
var line = String.Format("\{0} has \{1} items", "cart", 3)   // cart has 3 items
var same = "\{0} has \{1} items".Format("cart", 3)
```

For a message known where it is written, interpolation is shorter:
`"{name} has {count} items"`.

A template may hold a literal brace too: `{{` is a `{` and `}}` a `}`, in
the text the template has while the program runs. In a string literal,
each brace is escaped, so the template `{{` is written `"\{\{"`. Any
other brace, a lone `{` or `}`, or one around something that is not a
number such as `{name}`, is a mistake in the template.

Each placeholder needs its argument: `{1}` needs two arguments, because
they count from 0. When the template is known at compile time (a string
literal with no interpolation, or a constant holding one), a placeholder
with no argument is error E0069, and so is a brace that is not a
placeholder, `{{` or `}}`:

```text
error[E0069]: the template has a placeholder {1}, but 1 argument is given
 --> main.bazz:1:26
  |
1 | var line = String.Format("\{0} has \{1} items", "cart")
  |                          ^^^^^^^^^^^^^^^^^^^^^ placeholder {1} needs argument number 1, counting from 0
  |
  = help: pass one argument for each placeholder, or number the placeholders from 0
```

```text
error[E0069]: the template has `{name}`, which is not a placeholder
 --> main.bazz:1:23
  |
1 | var a = String.Format("\{name}", 1)
  |                       ^^^^^^^^^ a placeholder is a number in braces, such as {0}
  |
  = help: write a literal brace twice, {{ or }}, or number the placeholder: {0}
```

A template read while the program runs cannot be checked before it runs,
so there the same mistakes throw a `FormatError`
([chapter 10](10-exceptions.md)). When a List is
passed as the `params` List itself
([chapter 4](04-declarations.md#any-number-of-arguments-params)), the
number of arguments is only known while the program runs, so it is
checked then too.

Format specifiers, such as `{0:N2}` for a number with two decimals, are on
the [roadmap](12-roadmap.md).

## Commas separate, they never end

Wherever items are separated by commas, a comma always promises one more
item. A comma after the last one is error E0050. That holds for list
literals, the arguments of a call, the parameters of a function or a
lambda, type arguments and type parameters, tuples and tuple types, the
fields of `new { }` and of an object initializer, the values of an enum,
the arms of a `switch`, selective imports, the bases of a class or an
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
