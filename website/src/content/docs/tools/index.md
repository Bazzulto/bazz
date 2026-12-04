---
title: The bazz command
description: Every command of the bazz compiler, what it does and where its chapter is.
---

`bazz` is the compiler and the only tool you need. Run `bazz help` to see
its commands, and `bazz --version` for the version of Bazz.

A **program** is one `.bazz` file, a folder of `.bazz` files, several
files, a `.bazzproj` or a `.bazzsln`. With none, `bazz` uses the one in the
current folder.

| Command | What it does | Chapter |
|---------|--------------|---------|
| `bazz check [program]` | checks a program and prints what is wrong with it | [11](/bazz/spec/11-namespaces-and-visibility/) |
| `bazz run [program] [arguments]` | checks a program and runs it | [16](/bazz/spec/16-files-and-the-environment/#how-a-program-gets-its-arguments) |
| `bazz build <program> [-o <output>]` | checks a program and writes an executable that runs it | [20](/bazz/spec/20-building-programs/) |
| `bazz debug [--port <number>]` | serves the Debug Adapter Protocol, so an editor can debug a program ([Debugging](/bazz/tools/debugging/)) | [20](/bazz/spec/20-building-programs/#debugging) |
| `bazz new console\|library <Name>` | makes a project in the new folder `<Name>` | [21](/bazz/spec/21-projects-and-solutions/#commands) |
| `bazz new sln <Name>` | makes the solution file `<Name>.bazzsln` | [21](/bazz/spec/21-projects-and-solutions/#commands) |
| `bazz sln add <project>...` | adds project files to the solution of this folder | [21](/bazz/spec/21-projects-and-solutions/#commands) |
| `bazz doc <program> --out <dir>` | writes a Markdown page for each type of a program | [2](/bazz/spec/02-lexical-structure/) |
| `bazz doc --library --out <dir>` | writes the pages of the standard library | [2](/bazz/spec/02-lexical-structure/) |
| `bazz doc --check (--library \| <program>)` | compiles every example of the doc comments | [2](/bazz/spec/02-lexical-structure/) |
| `bazz lsp` | serves the Language Server Protocol on standard input and output, for editors | [editor support](/bazz/tools/editor-support/) |

Two flags work on several commands: `--release` makes a release build,
where `Debug.Assert` does nothing, and `--dump-bytecode` makes `bazz run`
print the bytecode instead of running it. `bazz build --bytecode` writes
only the bytecode, to a `.bzc` file.

## Check and run

`bazz check` runs every check of the compiler without running anything.
`bazz run` checks first too: with an error, nothing runs. The
[getting started](/bazz/getting-started/) page walks through both.

## Build an executable

`bazz build greet.bazz` writes `greet`, a file the system runs by itself,
with no `bazz` and no source needed. It behaves exactly as `bazz run` of
the same source. [Chapter 20](/bazz/spec/20-building-programs/) covers the
flags and the bytecode file, and
[how executables work](/bazz/compiler/07-executables/) explains what is
inside one.

## Make a project

A project grows a program past one file, and a solution groups projects. A
first solution, from nothing:

```text
$ bazz new sln Shapes
$ bazz new console App
$ bazz new library Geometry
$ bazz sln add App/App.bazzproj Geometry/Geometry.bazzproj
$ bazz run
Hello, world!
```

[Chapter 21](/bazz/spec/21-projects-and-solutions/) describes the project
and solution files, and
[how the compiler finds the files](/bazz/compiler/08-projects/) of a
program made of several projects.

## Write the documentation

`bazz doc` turns the `///` comments of your code into one Markdown page per
type, and `bazz doc --check` compiles the examples in them so they never go
stale. This site's [API reference](/bazz/api/) is made that way, from the
library's own comments.
