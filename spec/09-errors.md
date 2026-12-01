# 9. Errors

```bazz
function ParsePort(text: String) Int throws {
  var n = Int.Parse(text)        // throws if text is not a number
  if n > 65535 {
    throw new Error("port {n} out of range")
  }
  return n
}

try {
  var p = ParsePort(input)
  Console.WriteLine("port {p}")
} catch (e: Error) {
  Console.WriteLine(e.Message)
}

var p, err = try ParsePort(input)
if err != null {
  throw err
}
```

When something goes wrong, Bazz has one answer: the code that cannot go
on **throws** an `Error`. A function that can throw says so in its
signature, with `throws`. Whoever calls it chooses what to do:

1. **handle** it, with `try`, `catch` and `finally`
   ([chapter 10](10-exceptions.md#try-catch-and-finally));
2. **receive it as a value**, with the [`try` expression](#the-try-expression):
   `var p, err = try ParsePort(input)`, and then look at `err`;
3. **pass it on** to its own caller, by being marked `throws` too
   ([chapter 10](10-exceptions.md#who-must-handle-what-can-throw)).

Why one way, and not two? A failure is one idea, so Bazz gives it one
concept: the `Error` class. You learn one thing to throw, one thing to
catch, and one mark, `throws`, that shows in every signature a failure can
come through. The compiler checks that each one is dealt with somewhere,
so a failure can never be lost by accident, and the `try` expression
gives you the failure as a value whenever that reads better than a
`catch`.

## Error

`Error` is a class of the library ([chapter 13](13-the-bazzulto-namespace.md#error)),
so `new Error("message")` builds one. Its text is in `.Message`, and
printing it, or putting it in a string, shows that text:

```bazz
var e = new Error("division by zero")
Console.WriteLine(e.Message)      // division by zero
Console.WriteLine("failed: {e}")  // failed: division by zero
```

When the message is known where you write it, interpolation builds it:
`new Error("port {n} out of range")`. When the message comes from a
template, `Error.Format(template, args...)` fills its numbered placeholders
the way `String.Format` does
([chapter 5](05-statements-and-expressions.md#formatting)) and builds the
Error:

```bazz
var e = Error.Format("port \{0} out of range", 99999)
Console.WriteLine(e.Message)        // port 99999 out of range
```

`.Inner` is the Error this one wraps, or `null`: `.OrThrow(...)`
[below](#orelse-orthrow-and-maperror) sets it.

## The Error classes

The library derives a class from `Error` for each kind of failure it
throws by itself, such as `IndexError` for an index outside a list, or
`FormatError` for a text `Int.Parse` cannot read. [Chapter
10](10-exceptions.md#the-built-in-exceptions) lists them, with what throws
each one and its exact message. Each one derives directly from `Error`,
has its members, `Message` and `Inner`, and its constructor:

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

Such a class is an Error: it can be thrown, caught, taken by a `try`
expression and passed where an `Error` is expected. The rules:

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

`throw` stops the code where it is: the Error travels out of the
statements and calls around it until a `catch` or a `try` expression
takes it ([chapter 10](10-exceptions.md#unwinding-finally-and-defer)).
A `throw` is code that can throw, so it must be somewhere that deals
with it (E0071, [chapter 10](10-exceptions.md#who-must-handle-what-can-throw)).

`throw` is a statement, and the code after it on the same path never
runs. So, like `return`, a block that ends with it always leaves, and what
the condition of an `if` said about `null` holds after it
([chapter 3](03-types.md#checking-for-null)).

`throw` alone, with no value, throws again the Error a `catch` caught
([chapter 10](10-exceptions.md#throwing-again)).

## The try expression

```bazz
var text, err = try Load(path)
var q, divideErr = try a / b
```

`try` in front of an expression gives you what the expression throws as a
value, instead of letting it travel on. When the expression throws, you
get the Error, and `null` in place of every value; when it does not, you
get its values and a `null` Error. A built-in exception becomes an Error
object of its class. What `try` gives is called a **result**.

`try` is looser than every operator, and reaches as far right as the
expression goes: `try a / b` is `try (a / b)`. It only starts a whole
expression, so in the middle of an operation it needs parentheses: `1 +
try f()` is error E0050, and the help says to write `(try f())`. A
method called on a result needs them too: `(try f()).OrElse(0)`.

The type of the result depends on the type of the expression:

| The expression | `try` gives |
|----------------|-------------|
| a `T` | `(T, Error)` |
| a tuple `(A, B)` | `(A, B, Error)`: the Error comes after the values |
| code that gives nothing, such as `Save()` | `Error?` |
| a result | the same result: reading it cannot throw |

The Error of a result is always nullable, since `null` there means that
nothing failed. So a result is shown `(T, Error)`, without the `?`: no
result has any other kind of Error, and you never write a result type
yourself.

`try` takes every exception, the library's included. It does not take a
[fatal error](10-exceptions.md#fatal-errors), after which no code runs.

### What you do with a result

You take it apart into one name per value and one for the Error, as you
take apart a tuple ([chapter 4](04-declarations.md#several-variables-from-one-value)):

```bazz
var q, err = try Divide(10, 2)      // q is an Int, err is an Error?
var saveErr = try Save()            // nothing else to take: an Error?
var r = try Divide(7, 2)            // or keep it whole, and
var v, e = r                        // take it apart later
Console.WriteLine("raw result: {r}")  // raw result: (3, null)
```

You can also call [its methods](#orelse-orthrow-and-maperror) on it,
or discard it [on purpose](#discarding-an-error-on-purpose). A result is
not a tuple you can write: like an anonymous type
([chapter 8](08-anonymous-types-and-typeof.md)), its type is only ever
inferred. So it cannot be the type of a parameter, a field or a declared
result, and it fits no type you write but `Object`. Take it apart, and pass
on what you took.

### Check the Error before you use the value

When the code fails, the values next to the Error mean nothing: they are
`null`. So the value you take has its plain type (`q` is an `Int`), but
the compiler lets you use it only where the Error is known to be `null`.
Using it anywhere else is error E0037:

```bazz
var q, err = try Divide(1, 0)
Console.WriteLine(q)               // error E0037: err has not been checked
if err != null {
  Console.WriteLine("failed: {err.Message}")  // err is an Error here, never null
} else {
  Console.WriteLine(q)             // fine: here err is null
}
```

```text
error[E0037]: `p` is used before `err` is checked
 --> main.bazz:5:19
  |
5 | Console.WriteLine(p + 1)
  |                   ^ `p` means nothing if ParsePort failed
  |
  = help: check first: `if err == null { Console.WriteLine(p + 1) }`, or take the value with `(try ParsePort("80")).OrElse(0)`
```

This is the same flow narrowing as for nullable types
([chapter 3](03-types.md#checking-for-null)). The value becomes usable:

- inside `if err == null { ... }`;
- in the `else` of `if err != null { ... }`;
- after an `if err != null { ... }` block that always leaves, with `return`,
  `break`, `continue` or `throw`.

The rule holds for every value of a result, such as `a` and `b` in
`var a, b, err = try Split(text)`, and for a result you keep whole and
take apart later.

### Pass it on: throw err

A function that cannot deal with an Error can look at it, then throw it
on to its caller. It is then marked `throws`, like any function that can
throw:

```bazz
function Connect(host: String, portText: String) String throws {
  var port, err = try ParsePort(portText)
  if err != null {
    Console.WriteLine("cannot connect to {host}: {err}")
    throw err
  }
  return "connected to {host}:{port}"
}
```

When there is nothing to look at, there is nothing to write: a call that
is not handled goes on to the caller by itself, in a function marked
`throws`. A function that is not marked `throws` cannot pass an Error on:
it handles it, with a `catch` or a `try` expression. Returning the Error
in place of the value does not pass it on; it is a value of the wrong type
(E0043), and the help says to throw it:

```text
error[E0043]: an Error is used where an Int is expected
 --> main.bazz:6:27
  |
6 |   if err != null { return err }
  |                           ^^^ `err` is an Error
  |
  = help: to pass the Error on, throw it: `throw err`, in a function marked `throws`
```

### Discarding an Error is an error

```bazz
try Divide(10, 0)       // error E0012: the Error from `try Divide(10, 0)` is discarded
```

A result on a line of its own, whose Error nobody looks at, is error
E0012. The `try` asked for the failure as a value; dropping the value
would drop the failure without a trace.

```text
error[E0012]: the Error from `try ParsePort("80")` is discarded
 --> main.bazz:4:1
  |
4 | try ParsePort("80")
  | ^^^^^^^^^^^^^^^^^^^ this gives (Int, Error)
  |
  = help: check it: `var value, err = try ParsePort("80")`, or discard it on purpose: `_ = try ParsePort("80")`
```

### Discarding an Error on purpose

Sometimes you really do not care. Say so by assigning to `_`:

```bazz
_ = try Divide(5, 0)        // discarded on purpose
```

`_` also skips one part when you take a result apart. Skipping the Error,
`var q, _ = try Divide(1, 0)`, is discarding it on purpose: nothing can
ever say that `q` means something, so using `q` is E0037. Anyone reading
the code sees that the choice was deliberate.

## OrElse, OrThrow and MapError

These are methods of a result. Each one turns it into something simpler,
so a method after a `try` needs the `try` in parentheses:

```bazz
var m = (try Divide(1, 0)).OrElse(-1)              // the value, or -1
var k = (try Divide(4, 2)).OrThrow("bad input")    // the value, or a new Error
var r = (try Divide(1, 0)).MapError(e => new Error("calc: " + e.Message))
```

| Method | When nothing failed | When it failed |
|--------|---------------------|----------------|
| `OrElse(default)` | the value | `default`, of the type of the value |
| `OrThrow(message)` | the value | throws an `Error` whose message is `message: error text` and whose `Inner` is the Error of the result |
| `MapError(f)` | the same result | the result with its Error replaced by `f(error)` |

On a result of several values, the value is a tuple of them:
`(try Split(text)).OrElse(("", ""))` gives a `(String, String)`.

`OrThrow` throws, so it is code that can throw, like `throw`: it needs a
place that deals with it (E0071, [chapter
10](10-exceptions.md#who-must-handle-what-can-throw)). Use it to add
context to an Error you pass on:

```bazz
function ReadPort(lines: List<String>) Int throws {
  return (try ParsePort(lines[0])).OrThrow("reading the port of the settings")
}
```

When `lines[0]` is `"http"`, `ReadPort` throws an `Error` whose message
is `reading the port of the settings: "http" is not an Int`, and whose
`Inner` is the `FormatError` that `Int.Parse` threw.

The result of code that gives nothing, an `Error?`, has `OrThrow` alone:
it gives nothing, and throws when there is an Error. `OrElse` and
`MapError` on it are E0010, as for any member a type does not have:

```bazz
(try Save()).OrThrow("cannot save the settings")
```

`MapError` takes a function that may throw, and a call of it throws when
the function given can ([chapter 10](10-exceptions.md#lambdas-and-function-types)).

## An Error is a value

An Error is an object like any other. You may store one in a variable, a
field or a List, pass it, and return it:

```bazz
var failures: List<Error> = []
function Last(errors: List<Error>) Error? { ... }
function Check(text: String) (Bool, Error?) { ... }
```

None of that fails, and none of it is special. Only a **result**, what a
`try` expression gives, carries the rules of this chapter: its Error must
be looked at (E0012), its values wait for that look (E0037), and it has
`OrElse`, `OrThrow` and `MapError`. A type you write is never a result:

- `(Int, Error)` is a tuple whose Error is never `null`, like any class
  ([chapter 3](03-types.md#null-and-nullable-types)); write `(Int, Error?)`
  for one that may be;
- a function that returns an `Error`, or a tuple holding one, gives a
  value. It does not fail, and its caller need not look at what it gives.

To fail, a function throws.
