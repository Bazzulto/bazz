# 1. Overview

Here is a complete Bazz program:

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

It prints `10 / 2 = 5`. In a few lines you can already see most of what makes
Bazz itself: braces for blocks, no semicolons, types written after names, the
return types after the parameters, and errors returned as ordinary values.

## Why Bazz exists

Bazz is the programming language of Bazzulto OS, a hobby operating system for
64-bit ARM. It is an academic project: the goal is to learn how a compiler
works from end to end, and to write that knowledge down so others can learn
it too. That is why the docs and the source explain themselves more than
usual.

Bazz takes ideas from two languages:

- From **Go**: simplicity, fast compiles, errors as values, `defer`, return
  types after the parameters, optional semicolons.
- From **C#** and **Kotlin**: classes with inheritance, interfaces, structs,
  enums, properties, overloading, `readonly` and `const`, generics, lambdas
  and list pipelines such as `.Filter(...).Map(...)`.

## The big decisions

Each decision has a reason. The chapters give the details.

- **Object-oriented, with functional features.** Classes and single
  inheritance model things; lambdas and list methods transform data.
- **Static types with local inference.** Every value has a type the compiler
  knows. Inside a function you rarely write it (`var year = 2026`), but
  function signatures and fields always say it, so you can read an API
  without reading its body.
- **Null only where you ask for it.** A `String` is never null; a `String?`
  may be, and the compiler makes you check before you use it.
- **Generics.** A `Box<T>` or a `Max<T>` is written once and type-checked
  for every type it is used with.
- **Errors are values.** A function that can fail in a way you expect says
  so in its return type, and the compiler does not let you ignore the
  Error. You can see every place a program can fail.
- **Exceptions for the rest.** A bug, such as an index out of range, or
  code that cannot go on throws the same `Error` as an exception, which
  `try` and `catch` can take. A function that can throw says so with
  `throws`, so exceptions stay visible in signatures too.
- **A garbage collector.** You do not free memory by hand. This keeps the
  language small and lets the focus stay on types and compilers.
- **Namespaces, not files.** You import `Shapes`, not a path. Files
  in the same namespace see each other without imports.

## How a program runs

A program is a set of `.bazz` files. One of them is `main.bazz`: its
top-level statements run from top to bottom. Other files only declare
classes, interfaces, functions and constants.

Before anything runs, the compiler checks the whole program. If it finds an
error, nothing runs, and you get every error it found, each with a fix.

## Where the implementation is

The compiler checks programs and runs them with a tree-walking
interpreter. Not implemented yet: the flow checks (such as E0013), the
bytecode virtual machine and native code. This spec is the reference for
the compiler.

The plan, in order: a tree-walking interpreter, then bytecode and a virtual
machine with a garbage collector, then a native AArch64 backend. Later, Bazz
may compile itself (self-hosting), but only once the language is stable.

The project also plans an official formatter, in the spirit of `gofmt`, so
every Bazz file looks the same. Not implemented yet.
