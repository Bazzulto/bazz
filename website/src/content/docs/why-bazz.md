---
title: Why Bazz
description: Why the Bazzulto project has its own language, and the decisions behind it.
---

Bazz is the programming language of
[Bazzulto OS](https://github.com/Bazzulto/bazzulto-os), a hobby operating
system for 64-bit ARM. `bazz` is its compiler.

## A language to learn from

Bazz is an academic project. Its goal is to learn how a compiler works from
end to end, and to write that knowledge down so you can learn it too. That
is why the source, the spec and even the error messages explain themselves
more than usual: every stage of the compiler has a
[page that explains it](/bazz/compiler/) for someone who has never built
one, and every error message has a stable code, points at your code and
says how to fix it.

## Where its ideas come from

Bazz takes from three languages:

- From **Go**: simplicity, fast compiles, `defer`, return types after the
  parameters, optional semicolons, and a failure you can hold as a value
  and check with `if err != null`.
- From **Swift**: one way to fail, `throw`, with `throws` in the signature
  and `try` to take the failure as a value.
- From **C#** and **Kotlin**: classes with inheritance, interfaces,
  structs, enums, properties, overloading, `readonly` and `const`,
  generics, lambdas and list pipelines such as `.Filter(...).Map(...)`.

## The big decisions

Each decision has a reason, and the [language reference](/bazz/spec/) gives
the details.

- **Object-oriented, with functional features.** Classes and single
  inheritance model things; lambdas and list methods transform data.
- **Static types with local inference.** Inside a function you rarely write
  a type, but signatures and fields always say it, so you can read an API
  without reading its body ([chapter 3](/bazz/spec/03-types/)).
- **Null only where you ask for it.** A `String` is never null; a `String?`
  may be, and the compiler makes you check before you use it.
- **One way to fail.** Code that cannot go on throws an `Error`, a function
  that can throw says so with `throws`, and the compiler checks that every
  Error is handled somewhere, so you can see every place a program can fail
  ([chapter 9](/bazz/spec/09-errors/)).
- **A garbage collector.** You do not free memory by hand. This keeps the
  language small and lets the focus stay on types and compilers.
- **Namespaces, not files.** You import `Shapes`, not a path.
- **Stable from 1.0.** A program that compiles with Bazz 1.0 compiles and
  behaves the same with every later 1.x; only a 2.0 may break it
  ([the stability promise](/bazz/spec/19-stability/)).

## Where to go next

- [Get started](/bazz/getting-started/): build the compiler and run a
  program.
- [The overview](/bazz/spec/01-overview/): the first chapter of the
  language reference.
- [The roadmap](/bazz/spec/12-roadmap/): what Bazz does not do yet.
