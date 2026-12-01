# 9. Errors as values

```bazz
function Divide(a: Int, b: Int) (Int, Error) {
  if b == 0 {
    return 0, new Error("division by zero")
  }
  return a / b, null
}

var q, err = Divide(10, 2)
if err != null {
  Console.WriteLine("failed: {err}")
} else {
  Console.WriteLine("10 / 2 = {q}")
}
```

A function that can fail in a way you expect says so in its return type,
and returns the failure as an ordinary value of type `Error`. `null` in
the Error position means "no error".

Why? If any call could jump out of your function, you could not see which
ones by reading the code. With errors as values, every place that can fail
is visible in a signature, and the compiler makes sure each failure is
handled somewhere. This is the Go approach. Bazz adds a few tools on top so
handling errors stays short.

The same `Error` can also be thrown, as an exception, for what should not
happen and for code that cannot go on ([chapter 10](10-exceptions.md)).
Use a result for the failures you expect: a missing file, bad input, a
network that is down.

## Error

`Error` is a class of the library ([chapter 13](13-the-bazzulto-namespace.md)),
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

## The (T, Error) result

A function whose **last** result is `Error` is **fallible**: it can fail.
`(T, Error)` is a first-class type, called a **result**.

The Error position of a result is always nullable. You write `(T, Error)`,
and it means `(T, Error?)`: `null` there means success. This is the only
place where a plain `Error` in a type can hold `null`, and it is why every
result is checked with `err != null` ([chapter 3](03-types.md#errors-and-null)).

You can take a result apart, or keep it whole:

```bazz
var q, err = Divide(10, 2)            // take it apart: q is Int, err is Error?
var r = Divide(7, 2)                  // keep it whole: r is (Int, Error)
Console.WriteLine("raw result: {r}")  // raw result: (3, null)
var v, e = r                          // and take it apart later
```

### Check the Error before you use the value

When a function fails, the values next to its Error mean nothing. So when
you take a result apart, the value has its plain type (`q` is an `Int`, `f`
is a `File`), but the compiler lets you use it only where the Error is known
to be `null`. Using it anywhere else is error E0037:

```bazz
var q, err = Divide(1, 0)
Console.WriteLine(q)               // error E0037: err has not been checked
if err != null {
  Console.WriteLine("failed: {err.Message}")  // err is an Error here, never null
} else {
  Console.WriteLine(q)             // fine: here err is null
}
```

This is the same flow narrowing as for nullable types
([chapter 3](03-types.md#checking-for-null)). The value becomes usable:

- inside `if err == null { ... }`;
- in the `else` of `if err != null { ... }`;
- after an `if err != null { ... }` block that always leaves, with `return`,
  `break`, `continue` or `throw`.

```bazz
function ReadAll(path: String) (String, Error) {
  var f, err = new File(path)
  if err != null {
    return "", err
  }
  return f.data, null              // fine: err was checked above
}
```

The rule holds for every value position of a result, such as `a` and `b` in
`var a, b, err = Split(text)`, and for a result you keep whole and take apart
later. With `.Try()`, `.OrElse(...)` or `.OrThrow(...)` there is nothing to
check: they give the plain value directly.

A [fallible constructor](06-classes.md#constructors-that-can-fail) gives a
result too: `new File(path)` has type `(File, Error)`. So does the
[`try` expression](10-exceptions.md#the-try-expression), which turns an
exception into a result: `var text, err = try Load(path)`.

## .Try(): pass the error on

Very often, a function cannot handle an error itself; it can only give up
and tell its caller. `.Try()` does exactly that:

```bazz
function ParsePort(text: String) (Int, Error) {
  var n = Int.Parse(text).Try()
  if n < 1 || n > 65535 {
    return 0, new Error("port {n} out of range")
  }
  return n, null
}
```

`Int.Parse(text).Try()` gives the Int when there is no error. When there is
one, it makes `ParsePort` return right away, with that Error as its Error
result, and `null` in each value position: `ParsePort("http")` returns
`(null, invalid integer "http")`. The values next to an Error mean nothing
([above](#check-the-error-before-you-use-the-value)), and `null` says so
for every type. Deferred calls run before it returns, as on any return.

`.Try()` is the only method the compiler treats specially (a compiler
**intrinsic**): no ordinary method can make its caller return. That is why
it has a rule ordinary methods do not:

- `.Try()` is valid only inside a function, or fallible constructor, whose
  last result is `Error`. Anywhere else, there is no Error result to pass
  the failure to, and it is error E0015.
- Inside a lambda, `.Try()` is valid only when the lambda **writes** its
  result, and that result ends with `Error`:
  `(n: Int) (Int, Error) => { ... }`. A lambda that infers its result is
  E0015 even where the place it goes expects an Error: whether a lambda
  can make its caller return should be visible in the lambda itself.
- Inside a `finally` block, `.Try()` is error E0076: a `finally` always
  runs to its end ([chapter 10](10-exceptions.md#finally)).

`.Try()` returns; it does not throw. A `finally` around it runs, as for
any return, and a `try` expression around it does not take it.

```bazz
function Half(n: Int) Int {
  return Divide(n, 2).Try()     // error E0015: Half returns Int
}
```

```text
error[E0015]: `.Try()` is used in a lambda that does not declare an Error result
 --> main.bazz:2:37
  |
2 | var half = (n: Int) => Divide(n, 2).Try()
  |                                     ^^^^^ this lambda does not write its result
  |
  = help: write the result after the parameters, such as `(x: Int) (Int, Error) => ...`, or handle the Error here with .OrElse(...) or .OrThrow(...)
```

On a result with several values, `.Try()` gives them all, as a tuple:
`Split(text).Try()` on a `(String, String, Error)` gives a
`(String, String)`.

## OrElse, OrThrow and MapError

These are ordinary methods on a result. Each one turns it into something
simpler:

```bazz
var m = Divide(1, 0).OrElse(-1)            // the value, or -1 on error
var k = Divide(4, 2).OrThrow("bad input")  // the value, or an exception
var r = Divide(1, 0).MapError(e => new Error("calc: " + e.Message))
```

| Method | On success | On error |
|--------|-----------|----------|
| `OrElse(default)` | the value | `default` (same type as the value) |
| `OrThrow(message)` | the value | throws an [exception](10-exceptions.md): an `Error` whose message is `message: error text` and whose `Inner` is the Error of the result |
| `MapError(f)` | the same result | the result with its Error replaced by `f(error)` |

`OrThrow` needs no `throws` on the function it is in, like the exceptions
the library throws by itself ([chapter 10](10-exceptions.md#who-must-handle-what-can-throw)),
and can be caught like any exception.

A function whose only result is `Error`, such as `function Save() Error`,
returns an `Error?`: there is no value next to it. `.Try()` and
`.OrThrow(message)` work on it too; `.OrThrow` then gives nothing, and
only throws when there is an Error:

```bazz
Save().OrThrow("cannot save the settings")
```

`MapError` is how you add context to an error before passing it on:

```bazz
var _, wrapped = Connect("bazzulto.local", "0")
  .MapError(e => new Error("connect failed: " + e.Message))
Console.WriteLine(wrapped)  // connect failed: port 0 out of range
```

Use `OrThrow` only when an error would mean a bug in your program, such as
a configuration that ships with it, or when the code that can deal with
the failure is far away. For anything the outside world controls (files,
user input, the network), prefer handling the error where it happens.

## Discarding an Error is an error

```bazz
Divide(10, 0)           // error E0012: the Error from Divide(...) is discarded
```

Calling a fallible function and ignoring its result is error E0012. This is
the rule that makes errors as values safe: an error can never be dropped by
accident.

The fixes, from most to least common:

1. Handle it: `var q, err = Divide(10, 0)`, then check `err`.
2. Pass it on: `Divide(10, 0).Try()`.
3. Replace it: `.OrElse(...)` or `.OrThrow(...)`.
4. Discard it on purpose (see below).

### Discarding an Error on purpose

Sometimes you really do not care. Say so by assigning to `_`:

```bazz
_ = Divide(5, 0)        // discarded on purpose
```

`_` also skips one value when you take a result apart:
`var _, err = Divide(1, 0)`. Anyone reading the code sees that the choice was
deliberate.
