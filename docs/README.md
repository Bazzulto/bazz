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
5. [The interpreter](05-interpreter.md): how a checked program runs, and
   how the garbage collector frees what it no longer needs. This was the
   first way Bazz ran programs; its runtime is still in use.
6. [The virtual machine](06-vm.md): how the checked program is compiled
   to bytecode, and how a loop runs it, faster, with the same results.
7. [Bytecode files and executables](07-executables.md): how `bazz build`
   writes the bytecode to a file, and puts it inside an executable that
   runs without `bazz`.
8. [Projects and solutions](08-projects.md): how `bazz` finds the files
   of a program made of several projects, and in which order it checks
   them.
9. [The debugger](09-debugger.md): how `bazz debug` stops the machine,
   speaks the Debug Adapter Protocol to any editor, and shows what the
   program holds.
10. [The language server](10-language-server.md): how `bazz lsp` turns the
    checker's answers into errors, hover, completion and more, for any
    editor.
11. [The editor extension](11-editor-extension.md): how the VS Code
    extension, a thin client, colors code, runs programs and starts the
    language server.

The page for the next stage (native AArch64 code) is added when it is
built.

Words in **bold** the first time they appear are defined in the
[glossary](glossary.md).

The [spec](../spec/README.md) says *what* Bazz means. These pages say *how*
the compiler gets there.
