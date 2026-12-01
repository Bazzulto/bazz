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

An **exception** is an [Error](09-errors.md) that is *thrown* instead of
returned. `throw` stops the code where it is, and the exception travels
out of the statements and calls around it until a `catch` takes it. On its
way out, every `finally` block and every deferred call it leaves runs. If
nothing takes it, the program stops and prints it, with the calls it went
through.

`Load` says in its signature that it can throw: `throws`. Whoever calls it
must do something about that, as the [rules below](#throws) say.

## One Error, two ways to travel

Bazz has two ways to fail, and both carry the same `Error`:

- **Returned**, in a result `(T, Error)` ([chapter 9](09-errors.md)): for
  failures you expect and handle where they happen, such as a missing
  file, bad user input or a network that is down. The caller sees the
  Error in the signature and checks it.
- **Thrown**, as an exception: for what should not happen, and for code
  that cannot go on and has nobody nearby to tell. An index outside a
  list, a division by zero and a broken assumption are thrown by the
  library itself, and your own code can throw too.

Why both? A result makes every failure visible, but checking one after
every list read or every division would bury the code that matters. An
exception reaches the one place that can deal with it, however far away,
and still leaves a mark in every signature it can come through: `throws`.

The two convert into each other. `.OrThrow(message)` turns a result's
Error into an exception ([chapter 9](09-errors.md#orelse-orthrow-and-maperror)),
and the [`try` expression](#the-try-expression) turns an exception into a
result.

## The Error classes

`Error` is the class of every exception. The library derives a class
from it for each kind of exception it throws by itself, such as
`IndexError` for an index outside a list. The [table at the
end](#the-built-in-exceptions) lists them. Each one derives directly from
`Error`, has its members (`Message` and `Inner`, [chapter
13](13-the-bazzulto-namespace.md#error)), and its constructor:

```bazz
var e = new IndexError("slot 7 is empty")
Console.WriteLine(typeof(e).Base)    // Error
```

### Error classes of your own

A class of your own may derive from `Error`, or from one of its built-in
classes, to say what went wrong with a class and fields of its own:

```bazz
class ConfigError : Error {
  public readonly path: String

  public new(path: String, reason: String) {
    base("{path}: {reason}")
    this.path = path
  }
}

class SlotError : IndexError {
  public new(slot: Int) { base("slot {slot} is empty") }
}
```

Such a class is an Error: it can be thrown, caught, returned in a result
and passed where an `Error` is expected. The rules:

- `Error`, and each of its built-in classes, has one constructor, which
  takes the message. It never runs by itself, so every constructor of the
  derived class calls `base(message)` (E0059), and a class with no
  constructor is E0059 too. The message is set before the rest of the
  constructor runs, as any base is built first
  ([chapter 6](06-classes.md#the-order-of-construction)).
- The members of `Error`, `Message` and `Inner`, are members of every
  derived object: `e.Message` outside the class, `this.Message` or
  `base.Message` inside it. As for the members every class inherits from
  `Object` ([chapter 6](06-classes.md#the-members-of-object)), a bare
  `Message` is not one of its names.
- Shown as text, with no `ToString` of its own, the object shows its
  message, as an `Error` does; a class may override `ToString`.
- `typeof(e).Base` is the class it derives from, up to `Error`.
- Only a class may derive from `Error`: a struct or an interface that
  names it is E0042, like any class there.

## throw

```bazz
throw new Error("the cache is corrupt")
```

`throw` takes an Error, or a value of one of its classes. Anything else is
error E0043:

```text
error[E0043]: an Int is thrown, but only an Error can be
 --> main.bazz:1:7
  |
1 | throw 3
  |       ^ `3` is an Int
  |
  = help: throw an Error, such as `throw new Error("...")`, or one of its classes, such as `IndexError`
```

`throw` is a statement, and the code after it on the same path never
runs. So, like `return`, a block that ends with it always leaves, and what
the condition of an `if` said about `null` holds after it
([chapter 3](03-types.md#checking-for-null)).

`throw` alone, with no value, throws again the exception the `catch` it
is in caught, with the stack trace it had: the trace still says where it
was first thrown. It is valid only in the block of a `catch`, not in a
lambda written there (error E0072). `throw e`, with the caught `e`,
throws the same Error with a new trace that starts at that line.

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

### finally

The `finally` block runs last, whatever happened: the block ended, it
left with `return`, `break`, `continue` or a [`.Try()`](09-errors.md)
that returns, a `catch` took an exception, or an exception goes on. Then
what was happening goes on: the return returns, the loop goes on, the
exception keeps travelling.

So nothing may jump out of a `finally`: `return`, `break`, `continue` or
`.Try()` there would silently drop what was going on. That is error
E0076. A `break` or `continue` of a loop that is itself inside the
`finally` is fine.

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

## The try expression

```bazz
var text, err = try Load(path)
var q, divideErr = try a / b
```

`try` in front of an expression turns an exception the expression throws
into a value: a result, as [chapter 9](09-errors.md) describes. When the
expression throws, the result holds the Error, and `null` in every value
position; when it does not, the result holds its value and a `null`
Error. A built-in exception becomes an Error object of its class.

`try` is looser than every operator, and reaches as far right as the
expression goes: `try a / b` is `try (a / b)`. It only starts a whole
expression, so in the middle of an operation it needs parentheses: `1 +
try f()` is error E0050, and the help says to write `(try f())`.

The type it gives depends on the type of the expression:

| The expression | `try` gives |
|----------------|-------------|
| a `T` | `(T, Error)` |
| a tuple `(A, B)` | `(A, B, Error)`: the Error comes after the values |
| a call that gives nothing | `Error`, which means `Error?`, as for a function whose only result is `Error` |
| a result `(T, Error)` or `(A, B, Error)` | the same result: its Error is the one returned or the one thrown, whichever came |

So `try` never nests results: `try ParsePort(text)`, where `ParsePort`
returns `(Int, Error)` and may also throw, is one `(Int, Error)` that
holds either failure.

A `try` expression is a result like any other. Its value is usable only
after its Error is checked (E0037), discarding its Error is error E0012,
and its methods work on it. Since `try` reaches as far right as it can,
a method after it needs parentheses:

```bazz
var n = (try Load(path)).OrElse("")
var m = (try Load(path)).Try()        // in a function that returns an Error
```

A `.Try()` inside the expression is not an exception: it makes the
function return, as always, and `try` does not take it. Neither does `try`
take a [fatal error](#fatal-errors).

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

- a call of a function, method or constructor marked `throws`;
- a call of a function value whose type throws
  ([below](#lambdas-and-function-types));
- a call of a library method given a function that can throw, such as
  `paths.Map(Read)`;
- `throw`, with a value or alone.

Each one must be in a place that handles the exception, or it is error
E0071. A place handles it when it is:

1. inside the block of a `try` with a `catch (e: Error)`, which takes
   every exception;
2. inside a `try` expression;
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

The exceptions the library throws by itself, such as a division by zero
or an index outside a list, need no `throws` and no `try`: every function
that divides or reads a list would need one, and the mark would mean
nothing. `.OrThrow(...)` and `Debug.Assert(...)` need none either. All of
them can still be caught.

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
`Count`, `First`, `FirstOrNull`, `ForEach` and `MapError`, take one that
may throw. A call of one of them throws when the function it is given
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
throws`. A method a class inherits, marked `throws`, does not implement an
interface method that is not (E0057).

### Constructors

A constructor is marked after its parameters, or after its `Error`
result: `public new(path: String) throws { ... }`, or `public new(path:
String) Error throws { ... }`. Then `new File(path)` can throw.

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
field, `static` or not: set it in a constructor marked `throws` instead.

Exceptions of the library can still come out of all of them. A
`static readonly` field whose initial value throws throws when it is
read, and its initial value runs again on the next read.

## Uncaught exceptions

An exception that leaves the script is **uncaught**. Every `finally` and
deferred call on its way has run by then. The program stops, prints the
exception on the standard error stream, after everything it printed
before, and exits with a non-zero status:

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
first. The first line is where it was thrown: the word `throw`, the name
`OrThrow`, or the place the [table below](#the-messages) gives for a
built-in exception. Each next line is where that code called the one
before. `<code>` names what was running:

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

How deep calls may nest is not a fixed number of calls. The program runs
on a stack as big as the system lets a stack be: the stack limit of the
process, which `ulimit -s` shows and raises. The call stack is full when
a call would leave less than an eighth of that stack free. A call that
needs more stack, with more variables or in a debug build of `bazz`,
leaves room for fewer.

## The built-in exceptions

Each built-in class, and what throws it:

| Class | Thrown by |
|-------|-----------|
| `AssertionError` | `Debug.Assert(condition, message)` with a false condition, in a debug build ([chapter 13](13-the-bazzulto-namespace.md#debug)) |
| `ConversionError` | a conversion between numbers, such as `ToInt()`, `ToByte()` or `ToInt32()`, of a value that does not fit the target, or of a NaN ([chapter 3](03-types.md#converting-between-numbers)) |
| `DivideByZeroError` | an integer division by zero, with `/` or `%` (a Float division by zero gives infinity or NaN instead) |
| `FormatError` | `String.Format`, `Error.Format` or `text.Format` with a template read while the program runs that has a placeholder with no argument, or a brace that is not a placeholder, `{{` or `}}` ([chapter 5](05-statements-and-expressions.md#formatting)) |
| `IndexError` | a list index outside the list, reading or assigning, or a String index outside the String |
| `NotFoundError` | `First()` on an empty list, or with no element that matches (`FirstOrNull()` returns `null` instead) |
| `OverflowError` | an Int result that does not fit in 64 bits ([chapter 3](03-types.md#int)), and the same for every [sized number](03-types.md#sized-numbers): a result outside its range |
| `SwitchError` | a [`switch`](05-statements-and-expressions.md#switch) where no arm matches the value |
| `UnsetFieldError` | reading a field while its object is being built, before the field has a value ([chapter 6](06-classes.md#the-order-of-construction)) |

`.OrThrow(message)` throws an `Error`. A `null` never throws: the compiler
only lets you use a member of a nullable value after you check it
([chapter 3](03-types.md#checking-for-null)).

### The messages

Every exception the library throws has one of these messages, word for
word. Like an [error code](../STYLE.md#stable-error-codes), a message is a
promise: it never changes meaning, so a test may compare it. The parts in
angle brackets are filled in: `<value>` is the value as it shows inside a
List ([chapter 3](03-types.md#object)), so a String keeps its quotes, and
`<type>` is the type with its article, such as `an Int` or `a Byte`. The
last column says where the first line of the trace points.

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
| `UnsetFieldError` | `` `<field>` is read before it is set `` | a field or an auto property read while its object is being built, before it has a value; showing the object with its default `ToString` reads every field | the name read; for `ToString`, what shows the object |

The two fatal errors have the messages `the call stack is full` and
`memory is exhausted`.

An exception is not a compiler diagnostic: it has no error code, because
it happens while the program runs, not before.
