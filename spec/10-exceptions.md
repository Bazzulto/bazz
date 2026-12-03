# 10. Exceptions

```bazz
function Load(path: String) String throws {
  if path == "" {
    throw new FormatError("the path is empty")
  }
  return "contents of {path}"
}

try {
  Console.WriteLine(Load(""))
} catch (e: FormatError) {
  Console.WriteLine("bad path: {e.Message}")
} finally {
  Console.WriteLine("done")
}
```

An **exception** is an [Error](09-errors.md) on its way out of the code
that threw it. `throw` stops the code where it is, and the exception
travels out of the statements and calls around it until a `catch` or a
[`try` expression](09-errors.md#the-try-expression) takes it. On its way
out, every `finally` block and every deferred call it leaves runs. If
nothing takes it, the program stops and prints it, with the calls it went
through.

[Chapter 9](09-errors.md) says what an Error is, how you throw one and how
the `try` expression gives you one as a value. This chapter is about the
journey: how a `catch` takes an exception, what runs on the way out, which
code must say `throws`, and what the program prints when nothing takes
it.

`Load` says in its signature that it can throw: `throws`. Whoever calls it
must do something about that, as the [rules below](#throws) say.

## try, catch and finally

```bazz
try {
  Save(document)
} catch (e: IndexError) {
  Console.WriteLine("a bug: {e}")
} catch (e: Error) {
  Console.WriteLine("could not save: {e}")
} finally {
  document.Close()
}
```

The grammar is:

```text
try-statement = "try" block { catch } [ "finally" block ]
catch         = "catch" "(" name ":" type ")" block
```

A `try` with neither a `catch` nor a `finally` would do nothing, so it is
error E0050. `catch` and `finally` may start a line of their own, as
`else` may ([chapter 2](02-lexical-structure.md#automatic-semicolons)).

The block runs. If an exception leaves it, the `catch` clauses are tried
in order, and the **first** one whose type is the exception's class, or a
base of it, takes it: its name holds the exception, with the type
written, and its block runs. Write `_` as the name when you do not need
it. If no `catch` fits, the exception goes on out of the `try`.

The rules about the type:

- It is `Error` or one of its classes, the library's or your own
  (error E0073), never nullable.
- A `catch` whose type is the type of an earlier `catch`, or derives from
  it, could never run: the earlier one takes all of them first. That is
  error E0074. Put the more specific `catch` first.

```text
error[E0074]: this `catch` of IndexError can never run
 --> main.bazz:3:13
  |
3 | } catch (e: IndexError) {
  |             ^^^^^^^^^^ an earlier `catch (Error)` already takes every IndexError
  |
  = help: put the more specific `catch` first, or remove this one
```

A `catch` takes only what its `try` block throws. An exception thrown
inside a `catch` block, or inside the `finally`, goes on out of the `try`.

### Throwing again

`throw` alone, with no value, throws again the exception the `catch` it
is in caught, with the stack trace it had: the trace still says where it
was first thrown. It is valid only in the block of a `catch`, not in a
lambda written there (error E0072). `throw e`, with the caught `e`,
throws the same Error with a new trace that starts at that line.

### finally

The `finally` block runs last, whatever happened: the block ended, it
left with `return`, `break` or `continue`, a `catch` took an exception,
or an exception goes on. Then what was happening goes on: the return
returns, the loop goes on, the exception keeps travelling.

So nothing may jump out of a `finally`: `return`, `break` or `continue`
there would silently drop what was going on. That is error E0076. A
`break` or `continue` of a loop that is itself inside the `finally` is
fine.

```text
error[E0076]: `return` cannot leave a `finally` block
 --> main.bazz:4:5
  |
4 |     return 2
  |     ^^^^^^^^ this would jump out of the `finally`
  |
  = help: a `finally` always runs to its end; move this out of the `finally`
```

A `finally` may throw. Its exception then replaces whatever was going on,
an exception included, as in C#.

Since an exception can leave the `try` block before any of its lines has
run, a `catch` and the `finally` cannot count on what the block assigns.
A variable assigned only in the `try` block has no value in its `catch`
(error E0013); one the `finally` assigns has a value after the statement
([chapter 4](04-declarations.md#assign-before-you-read)):

```bazz
var text: String
try {
  text = Load(path)
} catch (e: Error) {
  Console.WriteLine(text)   // error: `text` is read before it is assigned
  text = ""
}
Console.WriteLine(text)     // fine: the block and the `catch` both assign it
```

## Unwinding: finally and defer

When an exception is thrown, it leaves the code it was thrown in, then the
statements around it, then the call, then the call around that, and so on.
This is called **unwinding**. On the way:

1. each `finally` of a `try` it leaves runs, innermost first;
2. when it leaves a function, method, constructor or lambda, the calls
   that code deferred run, last deferred first
   ([chapter 5](05-statements-and-expressions.md#defer)).

So the `finally` blocks inside a function run before the function's
deferred calls, which run before anything in its caller:

```bazz
function Work() throws {
  defer Console.WriteLine("defer")
  try {
    throw new Error("stop")
  } finally {
    Console.WriteLine("finally")
  }
}
```

```mermaid
sequenceDiagram
    participant Script
    participant Work
    Script->>Work: Work()
    Note over Work: throw new Error("stop")
    Note over Work: the finally prints "finally"
    Note over Work: the deferred call prints "defer"
    Work-->>Script: the exception goes on
    Note over Script: a catch here takes it, or the program stops
```

A deferred call that throws replaces the exception going on, and the
deferred calls left still run.

## throws

A function that can throw says so after its result, or after its
parameters when it has none:

```text
function Read(path: String) String throws { ... }
function Save() throws { ... }
function Largest<T>(xs: List<T>) T throws where T : IComparable<T> { ... }
```

`throws` comes before any `where`. It names no classes: it says that an
exception may come out, not which one, as in Swift.

### Who must handle what can throw

These can throw an exception to the code around them:

- a call of a function, method or constructor marked `throws`, the
  library's included, such as `Int.Parse` ([chapter
  13](13-the-bazzulto-namespace.md));
- a call of a function value whose type throws
  ([below](#lambdas-and-function-types));
- a call of a library method given a function that can throw, such as
  `paths.Map(Read)`;
- `throw`, with a value or alone, and `.OrThrow(...)` on a result
  ([chapter 9](09-errors.md#orelse-orthrow-and-maperror)).

Each one must be in a place that handles the exception, or it is error
E0071. A place handles it when it is:

1. inside the block of a `try` with a `catch (e: Error)`, which takes
   every exception;
2. inside a [`try` expression](09-errors.md#the-try-expression);
3. in a function, method, constructor or lambda marked `throws`, which
   passes it on to its caller;
4. in the script of `main.bazz`, where an exception that is not caught
   stops the program ([below](#uncaught-exceptions)).

A `catch` of a narrower class, such as `catch (e: IndexError)`, does not
handle what a `throws` function throws: it may throw anything. Neither
does a `try` handle what its own `catch` and `finally` blocks throw, nor
what a lambda written inside its block throws: the lambda may run later,
after the `try` has ended.

```text
error[E0071]: `Read(...)` can throw, and nothing here handles it
 --> main.bazz:6:10
  |
6 |   return Read("a.txt")
  |          ^^^^^^^^^^^^^ `Read` is marked `throws`
  |
  = help: mark `Load` with `throws`, catch it with `try { ... } catch (e: Error) { ... }`, or write `try Read("a.txt")` to get a result
```

The exceptions the library throws by itself, in the middle of an
operation, such as a division by zero or an index outside a list, need no
`throws` and no `try`: every function that divides or reads a list would
need one, and the mark would mean nothing. `Debug.Assert(...)` needs none
either: it checks what must be true if the program is correct. All of
them can still be caught. A library function that fails on what it is
given, such as `Int.Parse` on a text that is not a number, is marked
`throws` and follows the rule like any other.

### Lambdas and function types

A function type says whether a function of that type can throw:

```bazz
var read: (String) throws => String = Read
```

A function that does not throw fits where one that may is expected; the
other way round is error E0043. A function used as a value has the type of
its signature, so `Read` is a `(String) throws => String`.

A lambda is marked like a function, after its result or its parameters,
and then needs the parentheses: `(p: String) String throws => Read(p)`, or
`(p: String) throws => Read(p)`. A lambda that is not marked:

- may not throw where a function type that does not throw is expected:
  code that can throw inside it is then E0071, as in a function;
- anywhere else (where nothing is expected, or a type that may throw is),
  throws exactly when its body has code that can throw and nothing in the
  lambda handles it. Its type says so: `(p: String) => Read(p)` is a
  `(String) throws => String`.

The library methods that take a function, `Map`, `Filter`, `Reduce`,
`Count`, `First`, `FirstOrNull`, `ForEach`, and `MapError` on a result,
take one that may throw. A call of one of them throws when the function it is given
can, and is then subject to the rule above. Your own functions say it in
the type of their parameter.

### Overrides and interfaces

A method that overrides another, or implements an interface method, may
drop `throws`, but not add it: code that calls the base method was told
that it does not throw. Adding it is error E0075. The same holds for an
override of `ToString`, `Equals` or `HashCode`, which do not throw.

```text
error[E0075]: `Name` is marked `throws`, but `Store.Name` is not
 --> main.bazz:6:42
  |
6 |   public override function Name() String throws { return "d" }
  |                                          ^^^^^^ code that calls `Store.Name` does not expect an exception
  |
  = help: remove `throws` and handle the exception inside `Name`, or mark `Store.Name` `throws` too
```

An interface method may be marked `throws`: `function Load() String
throws`, or `static function Parse(text: String) T throws`. A method a
class inherits, marked `throws`, does not implement an interface method
that is not (E0057).

### Constructors

A constructor that cannot build its object throws, and is marked after
its parameters: `public new(path: String) throws { ... }`. Then
`new File(path)` can throw, and nobody ever sees the object that failed
to build ([chapter 6](06-classes.md#constructors-that-can-fail)).

`base(...)` of a constructor marked `throws` builds part of the object
being made; if it throws, the object is only half built. So only `throws`
on the constructor that calls it handles it, never a `try` there
(E0071). The same holds for a base constructor marked `throws` that runs
by itself, with no `base(...)`: the constructor must be marked `throws`,
and a class with no constructor cannot have such a base (E0071).

### Properties, indexers and initial values

The accessors of a property or an indexer cannot be marked `throws`, so
reading `shape.Area` never needs a `try`. Code that can throw inside an
accessor must be handled there. The same holds for the initial value of a
field, `static` or not: set it in a constructor marked `throws` instead,
or take what it throws with a `try` expression, such as
`(try Int.Parse(text)).OrElse(0)`.

Exceptions of the library can still come out of all of them. A
`static readonly` field whose initial value throws throws when it is
read, and its initial value runs again on the next read.

## Uncaught exceptions

An exception that leaves the script is **uncaught**. Every `finally` and
deferred call on its way has run by then. The program stops, prints the
exception on the standard error stream, after everything it printed
before, and exits with status 1
([chapter 16](16-files-and-the-environment.md#exit-codes)):

```text
uncaught IndexError: index 7 is outside the list, whose length is 2
  at Inventory.Take (main.bazz:9:16)
  at a lambda (main.bazz:17:40)
  at Restock (main.bazz:17:18)
  at the script (main.bazz:25:19)
```

The format is:

```text
uncaught <class>: <message>
  at <code> (<file>:<line>:<column>)
```

`<class>` is `Error` or one of its classes. Then comes the **stack
trace**: one `at` line per call the exception went through, innermost
first. The first line is where it was thrown: the word `throw`, or the
place the [table below](#the-messages) gives for an exception of the
library, such as the name `OrThrow` or `Parse`. Each next line is where
that code called the one before. `<code>` names what was running:

| Code | Shown as |
|------|----------|
| a function | its name: `Restock` |
| a method, of a class, struct or enum | the type and the name: `Inventory.Take` |
| a constructor | the class and `new`: `Inventory.new` |
| the `get` or `set` of a property | `Shape.Area.get`, `Shape.Area.set` |
| the `get` or `set` of an indexer | `Grid.this.get`, `Grid.this.set` |
| the initial value of a field or a constant | `Point.x`, `MAX` |
| a lambda | `a lambda` |
| the statements of `main.bazz` | `the script` |

A trace of more than 20 lines shows its 10 innermost lines, a line
`  ...`, and its 10 outermost lines.

## Fatal errors

Two failures are not exceptions, because no more Bazz code can run after
them, not even a `finally`:

- **The call stack is full**: calls nest deeper than the stack of the
  machine holds, as a recursion that never stops does.
- **Memory is exhausted**: the heap cannot grow for a new object, or a
  String or a List cannot grow for what is added to it.

A **fatal error** stops the program at once. No `catch` takes it, no
`try` expression, and no `finally` or deferred call runs. It is printed
like an uncaught exception, with the calls running when it happened:

```text
fatal error: the call stack is full
  at Countdown (main.bazz:6:10)
  ...
  at the script (main.bazz:11:21)
```

How deep calls may nest is not a fixed number of calls. It follows the
stack limit of the process, which `ulimit -s` shows and raises. The
calls of the program, with their variables, may take seven eighths of
that size; a call that would take more fills the call stack. A call with
more variables leaves room for fewer. Every call counts the same way:
of a function, a method or a lambda, of a constructor, of the initial
value of a field, of a `get` or a `set`, of a function that a library
method such as `Map` calls back, and of an override of `ToString` or
`Equals` that an interpolation or `==` runs. With the usual limit of
8 MiB, a function with a few variables can recurse about 25 000 calls
deep.

The program also runs on a native stack of that size, which the machine
uses for a few calls it makes in the middle of other work: a deferred
call, the methods of an enumerator that a `for` calls, the first read of
a static field or a constant, and an override of `ToString`, `Equals` or
`HashCode` that runs while a value that holds the object is shown,
compared or hashed (inside a List, say, or in `Console.WriteLine`).
Showing or comparing a value that nests deep uses it too. That stack is
full when less than an eighth of it is free, so a recursion through those
calls fills the call stack sooner.

## The built-in exceptions

The library throws these classes of `Error`, and only these. Each
built-in class, and what throws it:

| Class | Thrown by |
|-------|-----------|
| `ArgumentError` | a member of the library given an argument outside what it accepts, which a correct program never passes: `Add` of a key a Dictionary has, `Random.Next(min, max)` or `Math.Clamp` with `min` above `max`, a field of `new DateTime(...)` outside its range, an exit code outside `0` to `255`, and the others that chapters 14 to 18 list |
| `AssertionError` | `Debug.Assert(condition, message)` with a false condition, in a debug build ([chapter 13](13-the-bazzulto-namespace.md#debug)) |
| `ConversionError` | a conversion of a value that does not fit its target: between numbers, such as `ToInt()`, `ToByte()` or `ToInt32()`, of a value outside the target or of a NaN ([chapter 3](03-types.md#converting-between-numbers)); a `Parse` of a number written right but outside its type; `Char.FromCode` of a number that is not the code of a character; `FromInt` of a number no value of the enum has ([chapter 6](06-classes.md#enums)); `DateTime.FromUnixSeconds` and `FromUnixMilliseconds` of a number outside a DateTime, `Date.FromDayNumber` of a number outside a Date, and a `Parse` of a DateTime, a Date or a Time that does not exist ([chapter 17](17-time.md#what-can-fail)) |
| `DivideByZeroError` | an integer division by zero, with `/` or `%` (a Float division by zero gives infinity or NaN instead) |
| `FormatError` | a text that is not written the way it must be: `String.Format`, `Error.Format` or `text.Format` with a template read while the program runs that has a placeholder with no argument, or a brace that is not a placeholder, `{{` or `}}` ([chapter 5](05-statements-and-expressions.md#formatting)); a `Parse` of a text that does not write a value of its type ([chapter 13](13-the-bazzulto-namespace.md#reading-a-value-from-text-iparsablet)); a pattern of `DateTime.Format` with a mistake ([chapter 17](17-time.md#patterns)); a pattern of `new Regex(...)` with a mistake ([chapter 18](18-text.md#what-can-fail)); `File.ReadAllText` or `ReadAllLines` of a file that is not UTF-8 ([chapter 16](16-files-and-the-environment.md#text-and-lines)) |
| `IndexError` | a list index outside the list, reading or assigning, a String index outside the String, or a position outside a StringBuilder ([chapter 18](18-text.md#stringbuilder)) |
| `IOError` | a class of `Bazzulto.IO`: every failure of the file system other than a path that does not exist ([chapter 16](16-files-and-the-environment.md#what-can-fail)), and `Console.ReadLine` when the standard input cannot be read ([chapter 13](13-the-bazzulto-namespace.md#console)) |
| `KeyNotFoundError` | a class of `Bazzulto.Collections`: reading a key a Dictionary does not have, `d[key]` ([chapter 14](14-collections.md#what-can-fail)) |
| `NotFoundError` | `First()` on an empty list, or with no element that matches (`FirstOrNull()` returns `null` instead); `Dequeue`, `Pop` or `Peek` on an empty Queue or Stack ([chapter 14](14-collections.md#what-can-fail)); a path that does not exist ([chapter 16](16-files-and-the-environment.md#what-can-fail)); `Timezone.FindById` of a zone that does not exist ([chapter 17](17-time.md#what-can-fail)) |
| `OverflowError` | an Int result that does not fit in 64 bits ([chapter 3](03-types.md#int)), and the same for every [sized number](03-types.md#sized-numbers): a result outside its range; `Math.Abs` and `Math.Pow` of Ints ([chapter 15](15-math-and-random.md#what-can-fail)); a Duration, a DateTime or a Date outside its range ([chapter 17](17-time.md#what-can-fail)) |
| `SwitchError` | a [`switch`](05-statements-and-expressions.md#switch) where no arm matches the value |
| `UnsetFieldError` | reading a field while its object is being built, before the field has a value ([chapter 6](06-classes.md#the-order-of-construction)) |

`.OrThrow(message)` throws an `Error`, and your own code throws the
classes it chooses. A `null` never throws: the compiler
only lets you use a member of a nullable value after you check it
([chapter 3](03-types.md#checking-for-null)).

### The messages

Every exception the library throws has one of these messages, word for
word. Like an [error code](../STYLE.md#stable-error-codes), a message is a
promise: it never changes meaning, so a test may compare it. The parts in
angle brackets are filled in: `<value>` is the value as it shows inside a
List ([chapter 3](03-types.md#object)), so a String keeps its quotes, and
`<type>` is the type with its article, as Bazz shows it, such as `an Int`
or `a Byte` (so `Int64.Parse` says `an Int`, and `UInt8.Parse` says
`a Byte`). `<text>` is the text given to a `Parse`, shown as a `<value>`:
with its quotes. The last column says where the first line of the trace
points.

The library takes every one of these texts from one place, so the table
and the program cannot drift apart.

| Class | Message | When | Points at |
|-------|---------|------|-----------|
| `Error` | `<message>: <error>` | `.OrThrow(message)` on a result that holds an Error; `<error>` is the Error's text, and the Error is the thrown one's `Inner` | the name `OrThrow` |
| `AssertionError` | `<message>` | `Debug.Assert(condition, message)` with a false condition, in a debug build | the name `Assert` |
| `OverflowError` | `the result does not fit in <type>` | `+`, `-`, `*`, `/` or `%` (also in `+=` and the others), or `-x`, whose result is outside its type; also `Sum()` | the start of the expression; the name `Sum` |
| `DivideByZeroError` | `division by zero` | an integer `/` or `%` by zero | the start of the expression |
| `ConversionError` | `<value> does not fit in <type>` | a conversion, such as `ToByte()` or `ToInt()`, of a number outside the target type, or of `NaN`, `Infinity` or `-Infinity` to an integer type | the name of the conversion |
| `SwitchError` | `no arm of the switch matches <value>` | a `switch` where no arm matches | the start of the `switch` expression |
| `IndexError` | `index <i> is outside the list, whose length is <n>` | reading or assigning `xs[i]` outside a List | the start of `xs[i]` |
| `IndexError` | `index <i> is outside the String, whose length is <n>` | reading `text[i]` outside a String | the start of `text[i]` |
| `NotFoundError` | `First() on an empty list` | `First()` on an empty List | the name `First` |
| `NotFoundError` | `First(...) found no element that matches` | `First(f)` when `f` is false for every element | the name `First` |
| `FormatError` | `the template has a placeholder {<i>}, but <n> argument is given` | a template read while the program runs, with a placeholder whose argument is missing; with `<n>` other than 1, `arguments are given` | the name `Format` |
| `FormatError` | ``the template has `{<text>}`, which is not a placeholder`` | the same, with braces around something that is not a number | the name `Format` |
| `FormatError` | ``the template has a `{` that opens no placeholder`` | the same, with a `{` that is never closed | the name `Format` |
| `FormatError` | ``the template has a `}` that closes no placeholder`` | the same, with a lone `}` | the name `Format` |
| `FormatError` | `<text> is not <type>` | a `Parse` of a text that does not write a value of its type, such as `Int.Parse("http")`, whose message is `"http" is not an Int` | the name `Parse` |
| `ConversionError` | `<text> does not fit in <type>` | a `Parse` of a number written right but outside its type, such as `Byte.Parse("300")`, whose message is `"300" does not fit in a Byte` | the name `Parse` |
| `ConversionError` | `<code> is not the code of a character` | `Char.FromCode(code)` with a negative number, one above `1114111`, or a surrogate, `55296` to `57343` | the name `FromCode` |
| `ConversionError` | `no value of <enum> has the number <n>` | `FromInt(n)` on an enum, such as `Color.FromInt(7)`, whose message is `no value of Color has the number 7` | the name `FromInt` |
| `IOError` | `the standard input cannot be read` | `Console.ReadLine()` when the system reports a failure reading the standard input; the end of the input returns `null` instead | the name `ReadLine` |
| `UnsetFieldError` | `` `<field>` is read before it is set `` | a field or an auto property read while its object is being built, before it has a value; showing the object with its default `ToString` reads every field | the name read; for `ToString`, what shows the object |

The members of chapters 14 to 18 throw the messages that each chapter
lists in its section "What can fail", word for word, with the same
placeholders: [collections](14-collections.md#what-can-fail),
[Math and Random](15-math-and-random.md#what-can-fail),
[files](16-files-and-the-environment.md#what-can-fail) and
[Environment](16-files-and-the-environment.md#what-can-fail-in-environment),
[time](17-time.md#what-can-fail), and
[StringBuilder and Regex](18-text.md). The first line of the trace points
at the name of the member, such as `Pop` or `ReadAllText`; for the
indexer of a Dictionary or a StringBuilder, at the start of `d[key]`; for
the `set` of `Environment.ExitCode`, at the name `ExitCode`.

The two fatal errors have the messages `the call stack is full` and
`memory is exhausted`. A fatal error, too, ends the program with status
1.

An exception is not a compiler diagnostic: it has no error code, because
it happens while the program runs, not before.
