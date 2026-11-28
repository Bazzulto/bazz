# How the Bazz compiler works

These pages explain the compiler for someone who has never built one.
Read them in order. Each page answers one question and points to the code
that answers it in practice.

1. [The compiler pipeline](01-pipeline.md): what a compiler is made of, and
   what each part does.
2. [The lexer](02-lexer.md): how source text becomes tokens.
3. [The parser](03-parser.md): how tokens become a syntax tree, and how it
   recovers from mistakes.
4. [The checker](04-checker.md): how names find their declarations across
   files, namespaces and imports, and how types are worked out and checked.

Pages for the next stages (interpreter, virtual machine) are added when
each stage is built.

Words in **bold** the first time they appear are defined in the
[glossary](glossary.md).

The [spec](../spec/README.md) says *what* Bazz means. These pages say *how*
the compiler gets there.
