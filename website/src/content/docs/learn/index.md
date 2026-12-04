---
title: Learn Bazz
description: A path from your first program to how the compiler works.
---

Bazz is made to be learned from, and this page puts the material in an
order. Each step builds on the one before.

1. **[Get started](/bazz/getting-started/).** Build `bazz`, run a program,
   check it and look at the bytecode it makes.
2. **[Know why it is shaped this way](/bazz/why-bazz/).** The ideas Bazz
   takes from Go, Swift, C# and Kotlin, and the decisions behind it.
3. **[Read the overview](/bazz/spec/01-overview/).** A whole program, then
   how a program runs.
4. **Learn the language, chapter by chapter.** [Types](/bazz/spec/03-types/),
   [declarations](/bazz/spec/04-declarations/),
   [statements and expressions](/bazz/spec/05-statements-and-expressions/),
   [classes](/bazz/spec/06-classes/), [generics](/bazz/spec/07-generics/),
   then [errors](/bazz/spec/09-errors/) and
   [exceptions](/bazz/spec/10-exceptions/).
5. **Use the library.** The [API reference](/bazz/api/) lists every type,
   and the [collections chapter](/bazz/spec/14-collections/) shows them at
   work.
6. **Learn how a compiler works.** [The pipeline](/bazz/compiler/01-pipeline/)
   tells what a compiler is made of, and each stage after it gets its own
   page, from the [lexer](/bazz/compiler/02-lexer/) to the
   [virtual machine](/bazz/compiler/06-vm/).

The compiler's
[golden tests](https://github.com/Bazzulto/bazz/tree/main/tests/golden) are
real programs, each next to the exact output it must print. They are the
best samples to read and change.
