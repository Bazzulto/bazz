# 10. Panics

```bazz
var port = ParsePort("oops").OrPanic("config broken")
Console.WriteLine("never printed")
```

```text
panic: config broken: invalid integer "oops"
  --> main.bazz:1:30
```

A **panic** stops the whole program at once. It prints a message and the
place where it happened, on the standard error stream, and the program exits
with a non-zero status.

## Errors are for expected failures, panics are for bugs

Bazz has two ways to fail, and they mean different things:

- An [Error](09-errors.md) is a failure you expect and handle: a missing
  file, bad user input, a network that is down. Your program goes on.
- A panic is a bug: something that should never happen if the program is
  correct. There is nothing sensible to go on with.

These cause a panic:

- calling `Runtime.Panic(message)`;
- `.OrPanic(message)` on a result that holds an Error;
- an Int overflow: a result that does not fit in 64 bits
  ([chapter 3](03-types.md#int)), and the same for every
  [sized number](03-types.md#sized-numbers): a result outside its range;
- a conversion between numbers, such as `ToInt()`, `ToByte()` or `ToInt32()`, of a
  value that does not fit the target, or of a NaN;
- `Debug.Assert(condition, message)` with a false condition, in a debug
  build ([chapter 13](13-the-bazzulto-namespace.md#debug));
- a [`switch`](05-statements-and-expressions.md#switch) where no arm
  matches the value;
- `String.Format`, `Error.Format` or `text.Format` with a template read
  while the program runs that has a placeholder with no argument, or a
  brace that is not a placeholder, `{{` or `}}`
  ([chapter 5](05-statements-and-expressions.md#formatting));
- an integer division by zero, with `/` or `%` (a Float division by zero
  gives infinity or NaN instead);
- a list index outside the list;
- `First()` on an empty list, or with no element that matches
  (`FirstOrNull()` returns `null` instead).

A `null` can never cause a panic: the compiler only lets you use a member of
a nullable value after you check it ([chapter 3](03-types.md#checking-for-null)).

## A panic cannot be caught

There is no `try`/`catch` and no `recover`. Once a panic starts, the program
ends. It does not unwind: functions do not return one by one, and deferred
calls ([chapter 5](05-statements-and-expressions.md#defer)) do not run.

Why so strict? If panics could be caught, people would use them as
exceptions, and the main promise of [errors as values](09-errors.md), that
every failure is visible in a signature, would be lost. Keeping panics
uncatchable keeps the two kinds of failure apart.

## The panic message

The format is:

```text
panic: <message>
  --> <file>:<line>:<column>
```

For `OrPanic`, the message is your text, a colon, and the text of the Error,
so you see both what you were doing and why it failed. The location is the
call that panicked.

A panic is not a compiler diagnostic: it has no error code, because it is
found while the program runs, not before.
