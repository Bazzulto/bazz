# 20. Building programs

```text
$ bazz build greet.bazz
$ ./greet Ana
hello, Ana
```

`bazz run` checks your program and runs it, every time. That is what you
want while you write it. To give the program to someone, or to run it
where Bazz is not installed, you **build** it once: `bazz build` checks
it, compiles it, and writes an **executable**, a file the system runs by
itself, like any other program. The person who runs it needs no `bazz`,
no source and no compiler.

This chapter covers:

- `bazz build`, and the two things it writes: an executable, or a
  **bytecode file** (`.bzc`) that `bazz run` runs;
- what a built program guarantees: it behaves exactly as `bazz run` of
  its source;
- which versions of `bazz` read a bytecode file;
- how a build chooses the system it is for.

## bazz build

```text
bazz build [--release] [--bytecode] <program> [-o <output>]
```

The **program** is given as for `bazz check`: one `.bazz` file, a folder,
or several files ([chapter 11](11-namespaces-and-visibility.md)), or a
project or solution file ([chapter 21](21-projects-and-solutions.md)): the
executable is the one `bazz run` would run, with the libraries it uses
inside, and its name is the project file's. The flags may come anywhere
after `build`:

- `--release` makes a release build, as for `bazz run`: `Debug.Assert`
  does nothing ([chapter 13](13-the-bazzulto-namespace.md#debug)), and the
  built program holds no source text, no file names, no positions and no
  variable names, as [Release and debug builds](#release-and-debug-builds)
  says. Without it, `bazz build` makes a **debug** build, the default.
  The choice is made when you build; the built program keeps it.
- `--bytecode` writes a bytecode file instead of an executable.
- `-o <output>` names the file to write. Without it, the file takes the
  program's name: `greet.bazz` and the folder `greet/` give `greet`
  (`greet.exe` on a system whose executables end in `.exe`), or
  `greet.bzc` with `--bytecode`. A program with no name to take, such as
  the folder `.`, needs `-o`.

| Command | Writes |
|---------|--------|
| `bazz build greet.bazz` | the executable `greet` |
| `bazz build --release shapes/ -o bin/shapes` | the executable `bin/shapes`, a release build |
| `bazz build --bytecode greet.bazz` | the bytecode file `greet.bzc` |

`bazz build` first checks the program and prints what `bazz check`
prints. A program with an error is not built: nothing is written, and
`bazz build` ends with `1`. Warnings are printed and do not stop the
build. `bazz build` never writes over a file of the program it builds.
It ends with `2` when its own command line is wrong, as `bazz help`
explains.

## Running a built program

```text
$ ./greet Ana Bo
$ bazz run greet.bzc Ana Bo
```

An executable runs as any program of its system. A bytecode file runs
with `bazz run`, which takes a `.bzc` file as the program
([chapter 16](16-files-and-the-environment.md#how-a-program-gets-its-arguments)).
The flags `--release` and `--dump-bytecode` do not apply to it: it was
compiled when it was built, so `bazz run` ends with `2` when they are
given with one.

A built program behaves exactly as `bazz run` of its source, built the
same way:

- it prints the same text, on stdout and stderr, byte for byte;
- an uncaught exception or a fatal error prints the same message and the
  same stack trace ([chapter 10](10-exceptions.md#uncaught-exceptions)).
  Files are named in the trace as `bazz build` was given them: build
  from the folder you would run from. A release build prints the message
  but no stack trace, as [below](#release-and-debug-builds) says;
- it ends with the same exit status
  ([chapter 16](16-files-and-the-environment.md#exit-codes));
- it gets its arguments and its environment the same way. Every word
  after an executable's name is an argument of the program, even one that
  looks like a flag of `bazz`, such as `--release`, or like a command,
  such as `run`: an executable has no command line of its own.

Diagnostics are the one difference: `bazz build` prints them, when it
checks the program, and the built program never does.

A built program does not check its source again. It holds what the
compiler made of it, the **bytecode**: the instructions of the
[virtual machine](../docs/06-vm.md), and what it needs to run them. A
debug build also holds what it needs to write stack traces, among which
the text of each file of the program.

A built program that cannot be loaded does not run: it prints why on
stderr, such as `bazz: cannot run greet: it is damaged: its checksum does
not match its contents`, and ends with `1`. The reasons are:

| Reason | Message ends with |
|--------|-------------------|
| the file is not a bytecode file | `it is not a Bazz bytecode file` |
| it has another format version | `it has format version <n>, and this bazz reads version <m>` |
| another version of `bazz` built it | `it was built by bazz <version>, and this is bazz <version>: build it again with this bazz` |
| it was changed or cut after it was built | `it is damaged: ...` |

## Release and debug builds

A build is a debug build unless you give `--release`.

| | Debug (the default) | Release (`--release`) |
|---|---|---|
| `Debug.Assert` | runs | does nothing |
| Source text and file names | inside the file | not in the file |
| Positions of the code | kept | not in the file |
| Names of variables and parameters | kept | not in the file |
| Names of classes, functions and members | kept | kept |
| A runtime error prints | its class and message, then a stack trace with `file:line:column` and a code excerpt | its class and message, then a note that this is a release build |

Why? A debug build is for you: when it fails, it shows where. A release
build is for the people you give the program to: it does not carry your
source with it, and a smaller file is all it needs. Strings in your code
are part of what the program does, so they stay; only what exists to
explain errors to you is left out.

A runtime error in a release build looks like this, and the program ends
with `1`, as it does in a debug build:

```text
uncaught IndexError: index 3 is outside the list, whose length is 1
note: this is a release build, so it has no stack trace; build it without --release to see where
```

`bazz run --release` runs the source, so it has all of it and prints the
same stack trace as `bazz run`; only `bazz build --release` leaves it out.
Names of classes, functions and members stay because the program reads
them while it runs, for the text of an object, `typeof` and a trace.

## Bytecode files and versions

A bytecode file runs only on the version of `bazz` that built it. It
names that version, and any other refuses it with the message above. It
also has a **format version**, the layout of the file, which changes when
the layout does: version 2 added the release and debug kinds.
Build the program again with the new `bazz` to run it there. An
executable carries the `bazz` that built it, so it always runs.

Why not promise more? The instructions of the virtual machine, and the
way it numbers what the program declares, change as Bazz grows. A file
that ran on every later version would freeze them. Bazz keeps them free
to change, and asks you to build again instead.

The same program, built twice with the same flags by the same `bazz`,
gives the same bytes: a build is **deterministic**. You can compare two
builds to know that nothing changed.

## Targets

An executable is built for one **target**: a processor and a system,
such as AArch64 Linux or Bazzulto OS on AArch64. `bazz build` builds for
the target `bazz` itself runs on.

A target is chosen by its **runtime**: the binary that runs the bytecode
on that target, which every executable is a copy of. For the target of
`bazz` itself, the runtime is `bazz`. Other targets come with their own
runtime, installed with `bazz`, and `bazz build --target <name>` will use
it; the bytecode does not change, since it is the same on every target.
The first such target is Bazzulto OS on AArch64, whose runtime calls the
Bazzulto Standard Library instead of the host's system.

Not implemented yet: `--target`. Today `bazz build` builds for the
target it runs on, the only runtime there is.

Bytecode is how a program is built today. Native AArch64 code comes later
([chapter 12](12-roadmap.md#the-compiler-and-the-os)) and changes neither
the language nor `bazz build`'s command line.
