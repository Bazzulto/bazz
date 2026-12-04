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
- how a build chooses the system it is for;
- `bazz debug`, which runs a program under a debugger that any editor can
  drive.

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

## Debugging

```text
bazz debug [--port <number>]
```

`bazz debug` runs a program under a debugger. It does not read a command
line of its own: an editor starts it and talks to it in the **Debug
Adapter Protocol** (DAP), the language editors and debuggers share, so one
`bazz debug` serves every editor that speaks DAP. The editor says which
program to run, in its `launch` request.

By default `bazz debug` talks on its standard input and output. With
`--port <number>` it listens on that port of `127.0.0.1` for one client,
for editors that connect to a socket; port `0` picks a free port, and
`bazz debug` prints `bazz debug: listening on 127.0.0.1:<port>` first. It
never listens beyond the local machine, because a client can launch
programs. Either way one `bazz debug` serves one session and ends with it.

### What a debug build must carry

A debugger stops at a **statement**, shows a **line** and names the
**variables**. A debug build ([Release and debug builds](#release-and-debug-builds))
holds all three: the text of each file and the position of each
statement, and the names and scopes of the variables of each function. A
release build holds none of them, so it cannot be debugged: a `.bzc` file
built with `--release` is refused with `this is a release build, which
keeps no source text, positions or variable names: build it without
--release to debug it`, and a program given as source is always a debug
build. Running without a debugger costs nothing: the machine runs a loop
that has no debugger code in it.

### The launch request

A `launch` request has these attributes; only `program` is required.

| Attribute | Type | Meaning |
|-----------|------|---------|
| `program` | String | a `.bazz` file, a folder, a `.bazzproj` or `.bazzsln`, or a `.bzc` file, as for `bazz run`; a relative path is taken from `cwd` |
| `args` | List of String | the program's arguments (`Environment.Args`) |
| `cwd` | String | the folder to run in |
| `env` | Object | environment variables to set; `null` removes one |
| `stopOnEntry` | Bool | stop at the first statement |
| `evaluateGetters` | Bool | may `evaluate` and the Variables view run the code of a property? Default `true` |

A program with an error is not launched: its diagnostics arrive as
`output` events on `stderr` and the request fails.

### The requests it answers

`initialize`, `launch`, `setBreakpoints`, `setExceptionBreakpoints`,
`configurationDone`, `threads`, `stackTrace`, `scopes`, `variables`,
`continue`, `next`, `stepIn`, `stepOut`, `pause`, `evaluate`, `terminate`
and `disconnect`. Any other request fails with a message that names it.
`bazz debug` honours what the client says in `initialize`:
`linesStartAt1` and `columnsStartAt1` (lines and columns start at 0 or 1)
and `pathFormat` (`path` or `uri`). It sends the `initialized` event once
the program is compiled, so a client can set its breakpoints on lines
that are known.

There is one thread, `1`.

### Breakpoints and stepping

- A **line breakpoint** stops before the first statement of its line. A
  line with no statement moves to the nearest later line that has one, and
  the answer says which; a line after the last statement is not verified.
- A **condition** is an expression evaluated in the frame; the breakpoint
  stops only when it is `true`. A condition that fails to evaluate stops,
  and the stop says why. A **hit condition** is `N`, `==N`, `>N`, `>=N`,
  `<N`, `<=N` or `%N`, counted over the hits whose condition held.
- **Step over** goes to the next statement of the same function, or of its
  caller when the function returns; **step in** to the next statement
  anywhere, into a call included; **step out** to the next statement
  after the function returns. A statement that starts on the line the
  program is on does not count as a new step, so `a(); b()` on one line
  is one step; each round of a loop is a new step.
- `pause` stops the program before its next instruction.
- **Exception breakpoints** have two filters: `uncaught`, always on, stops
  at the `throw` of an exception no `catch` will take, before anything
  unwinds, so the whole stack is there to see; `all` also stops at the
  exceptions that a `catch` takes.

### What it shows

`stackTrace` gives each call with the name a stack trace uses (`Divide`,
`Stack.Pop`, `a lambda`, `the script`) and the position it is at. Each
frame has the scopes `Parameters`, `Locals` (the variables alive at that
position, and the ones a lambda captured), `This` (the fields of the
object, in a method) and `Globals` (the variables of the script), and two
scopes of the program as a whole: `Environment` (`Args` and `ExitCode`)
and `Statics` (the classes of the program with static fields or
properties, expandable, and `Bazzulto` for the library's).

`variables` expands a value: an object shows its fields, a List or tuple
its elements, a Dictionary its entries, a Set, Queue or Stack its items,
and a String its `Length`. `null` shows as `null`; a nullable holds
either. The debugger never runs your code to show a value, so an
overridden `ToString` is not called: an object is shown by its type and
its first fields. The one thing it runs is a computed property you ask
for, as described below: the Variables view lists such a property as a
lazy variable, with `presentationHint.lazy`, and runs it only when the
client expands it.

`evaluate` reads an expression in a frame, for the watch window, hover
and the debug console, and for conditions:

| It supports | Examples |
|-------------|----------|
| literals | `1`, `2.5`, `"text"`, `'c'`, `true`, `null` |
| names | variables, parameters, captured variables, globals, `this`, and the fields of `this` |
| members | `p.x`; `Length` of a String or List; `Count` of a Dictionary, Set, Queue or Stack |
| elements | `numbers[1]`, `scores["ana"]` |
| static members | `Config.Max`, a `static readonly` field or a constant; `MyApp.Settings.Name`, written with its namespace; `Bazzulto.Environment.Args` |
| library properties | `Environment.Args` (with `Length` and `[i]`), `Environment.ExitCode`, `Math.PI`, `DateTime.UtcNow` and the other properties of a fixed list that read the world without changing it |
| computed properties | `shape.Area`, `Config.Doubled`: the code of the `get` runs |
| operators | `! - * / % + < <= > >= == != && \|\|` and parentheses |

A bare class name is looked up as in [chapter 11](11-namespaces-and-visibility.md):
your namespaces first, then the library's; a name declared in two
namespaces must be written with its namespace. A variable with the name of
a class hides the class.

It calls no method: `shape.Area()` is not supported. A computed property
is: the debugger runs its `get` under a guard. The code gets at most two
million instructions; no breakpoint or step stops inside it; an exception,
a fatal error or `Environment.Exit` in it becomes the error response and
does not end the program; and when it is done the stack, the open `try`
blocks, the exceptions in flight and the static values are as they were.
What the getter wrote to the program's data or printed is not undone, so a
property that does either should not be evaluated; `evaluateGetters:
false` makes `evaluate` and the Variables view read stored values only,
and say so when a property would have to run. The initial value of a
`static readonly` field that nothing has read yet is run the same way,
and its result is not kept. An expression that fails gives an error
response with the reason, such as `nope is not a variable here`.

### The program's input and output

What the program prints arrives as `output` events, `stdout` for the
standard output and `stderr` for the standard error, and an exception that
ends the program is printed on `stderr` as `bazz run` prints it. `bazz
debug` does not use `runInTerminal`, so it works the same in every
client, whether or not it supports it.

The standard input of `bazz debug` carries the protocol, so the program
cannot read it: `Console.ReadLine` finds the input ended. A program that
starts another one with `Process` gives it no standard input and no
standard output of its own unless the program redirects them
([chapter 22](22-processes.md)): the child's output would otherwise be
mixed into the protocol.

When the program ends, the client gets `exited` with the exit code, the
one `bazz run` would end with, and `terminated`. `terminate` and
`disconnect` end the program at once, as `Environment.Exit` does: no
`finally` runs. A Ctrl-C that reaches `bazz debug` as `SIGINT` runs the
handler of `Environment.OnInterrupt`, as it does under `bazz run`
([chapter 23](23-terminal-and-signals.md)).

## Bytecode files and versions

A bytecode file runs only on the version of `bazz` that built it. It
names that version, and any other refuses it with the message above. It
also has a **format version**, the layout of the file, which changes when
the layout does: version 2 added the release and debug kinds, and version 3
the statement positions and variable scopes a debugger reads
([Debugging](#debugging)).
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
