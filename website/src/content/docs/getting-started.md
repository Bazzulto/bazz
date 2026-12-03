---
title: Getting started
description: Build the bazz compiler, run a program, and look at the bytecode it makes.
---

In a few minutes you will build `bazz`, run a Bazz program, and see what the
compiler turns it into.

## Build the compiler

`bazz` is written in Rust, with no dependencies. You need a Rust toolchain:
[rustup](https://rustup.rs) installs the right one, because the repo pins it
in `rust-toolchain.toml`.

```bash
git clone https://github.com/Bazzulto/bazz.git
cd bazz
cargo build
```

The binary is `target/debug/bazz`. The examples below run it through
`cargo run`, which builds it first when the source changed.

## Run a program

The repo comes with programs that are known to run: the
[golden tests](https://github.com/Bazzulto/bazz/tree/main/tests/golden), each
next to the exact output it must print. Run the first one:

```bash
cargo run -p bazz-cli -- run tests/golden/01-hello.bazz
```

```text
Hello from Bazzulto!
year + 1 = 2027
pi * 2 = 6.28318
ready? true
primes: [2, 3, 5, 7, 11], first = 2
inferred: String, Int, Float, List<Int>
count = 5
i = 0
i = 1
i = 2
sum of primes up to 5 = 10
```

Now write your own. Save this as `hello.bazz`:

```bazz
var name = "Bazzulto"
Console.WriteLine("Hello from {name}!")
```

and run it with `cargo run -p bazz-cli -- run hello.bazz`.

A program can be one file, a folder of `.bazz` files, or several files.
In a folder, `main.bazz` is the script: its statements run from top to
bottom, and the other files declare classes, functions and constants
([chapter 11](/bazz/spec/11-namespaces-and-visibility/)).

## Check without running

`bazz check` runs every check of the compiler and prints what it finds,
without running anything. Every message has a stable code, points at the
code it is about, and says how to fix it:

```bash
cd tests/golden
cargo run -p bazz-cli -- check 08-compile-checks.bazz
```

```text
error[E0014]: the readonly field `path` is assigned outside the constructor
  --> 08-compile-checks.bazz:13:5
   |
13 |     path = to                     // readonly reassignment
   |     ^^^^ `path` is readonly
   |
   = help: set `path` in the constructor of Config, or remove `readonly` if it has to change later
```

`bazz run` checks first too: if there is an error, nothing runs.

## See the bytecode

`bazz run` compiles your program to bytecode, a list of simple instructions,
and runs them on a virtual machine. With `--dump-bytecode`, it prints the
instructions instead of running them:

```bash
cargo run -p bazz-cli -- run --dump-bytecode tests/golden/07-lambdas.bazz
```

```text
unit 0: Twice (main.bazz)
  parameters: f in slot 0, x in slot 1
  slots: 2
     0  22:10   GetLocal 0
     1  22:12   GetLocal 0
     2  22:14   GetLocal 1
     3  22:12   Call value with 1 arguments
     4  22:10   Call value with 1 arguments
     5  22:10   Return
```

Each line is one instruction: its index, the line and column of the source
it came from, and what it does. [The virtual machine](/bazz/compiler/06-vm/)
explains every instruction and how the compiler chooses them.

## Debug and release builds

A build is a debug build unless you pass `--release`. A release build turns
`Debug.Assert` off and does not evaluate its arguments
([chapter 13](/bazz/spec/13-the-bazzulto-namespace/)).

## Where to go next

- [The language reference](/bazz/spec/), chapter by chapter.
- [How the compiler works](/bazz/compiler/), from text to a running program.
- [Contributing](https://github.com/Bazzulto/bazz/blob/main/CONTRIBUTING.md),
  when you want to change the language or the compiler.
