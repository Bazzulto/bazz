# 23. The terminal and signals

```bazz
if Terminal.ColorEnabled {
  Console.WriteLine(Terminal.Colorize("done", TerminalColor.Green))
} else {
  Console.WriteLine("done")
}

Environment.OnInterrupt(() => Console.WriteLine("cleaning up"))
```

A command-line tool talks to two kinds of listener. A person reads its
output on a **terminal**, a window that shows text and understands colors.
A file or another program reads it from a **pipe** or a file, and wants
plain text. And a person who loses patience presses Ctrl-C, which asks the
tool to stop. This chapter covers both:

- `Terminal`, in `Bazzulto`: is each standard stream a terminal, how big is
  it, and may the program use colors;
- `Environment.OnInterrupt`: what the program does when it is asked to
  stop.

## Terminal

A class with only static members, as `Console` is: `new Terminal()` is
error E0047.

| Member | Signature | What it does |
|--------|-----------|--------------|
| `IsInputTerminal` | `static IsInputTerminal Bool { get; }` | whether the standard input is a terminal |
| `IsOutputTerminal` | `static IsOutputTerminal Bool { get; }` | whether the standard output is a terminal |
| `IsErrorTerminal` | `static IsErrorTerminal Bool { get; }` | whether the standard error is a terminal |
| `Width` | `static Width Int? { get; }` | the number of columns of the terminal, or `null` when it is not known |
| `Height` | `static Height Int? { get; }` | the number of rows of the terminal, or `null` when it is not known |
| `ColorEnabled` | `static ColorEnabled Bool { get; }` | whether the program should write colors on its standard output |
| `Colorize` | `static Colorize(text: String, color: TerminalColor) String` | the text wrapped in the ANSI codes of the color, or the text itself when colors are not enabled |
| `Bold` | `static Bold(text: String) String` | the same, in bold |

None of them is marked `throws`: asking is never a failure, and a stream
that is closed, or a system that has no terminals, answers `false` or
`null`. Each property looks again each time you read it.

Why ask? A tool that prints a progress bar into a file fills the file with
bars, and one that waits for a person to answer a question, when its input
is a pipe, waits forever. `IsInputTerminal` and `IsOutputTerminal` let a
program change its behavior, as `ls` and `git` do.

### The size

`Width` and `Height` ask the terminal that the standard output is
connected to. When the standard output is not a terminal, the standard
error is asked, then the standard input. When none of the three is a
terminal, or the terminal reports a size of zero, both are `null`. The
environment variables `COLUMNS` and `LINES` are not read: a shell keeps
them to itself unless you export them, and a program whose output goes to
a file should not depend on a variable. A program that needs a number checks for `null` and
picks one, such as 80.

### Colors

```bazz
Console.WriteLine(Terminal.Colorize("error", TerminalColor.Red))
// on a terminal: ESC[31merrorESC[0m; in a file: error
```

`TerminalColor` is a closed enum, because the eight colors of the ANSI
standard are complete by definition:

```bazz
enum TerminalColor { Black, Red, Green, Yellow, Blue, Magenta, Cyan, White }
```

Colors in Bazz are plain text. `Colorize(text, color)` is the ESC
character, `[`, `30` plus the number of the color in the order above, `m`,
the text, then `ESC[0m`. `Bold(text)` is `ESC[1m`, the text, `ESC[0m`.
When `ColorEnabled` is false they give the text as it is, so a program
needs no `if`.

`ColorEnabled` follows the convention of <https://no-color.org>. It is
`true` when all of these hold:

- the standard output is a terminal;
- the environment variable `NO_COLOR` is not set, or is empty;
- the environment variable `TERM` is not `dumb`. A `TERM` that is not set
  does not count against colors.

A program that writes colors on its standard error asks `IsErrorTerminal`
itself; `Colorize` answers for the standard output only.

## Stopping a program: Environment.OnInterrupt

```bazz
var scratch = "work.tmp"
Environment.OnInterrupt(() => {
  Console.WriteLine("interrupted, removing {scratch}")
})
// ... a long job ...
```

When a person presses Ctrl-C, or another program asks it politely to stop
with `kill`, the system sends the program a **signal**: `SIGINT` for
Ctrl-C, `SIGTERM` for `kill`. A program that does nothing about it is
ended by the system at once, and the shell shows the status `130` for
`SIGINT` and `143` for `SIGTERM` (128 plus the number of the signal). That
is what happens in Bazz when you do not register a handler, and
registering one is the only thing that changes it.

| Member | Signature | What it does |
|--------|-----------|--------------|
| `OnInterrupt` | `static OnInterrupt<U>(handler: () => U)` | registers the function to run when the program gets `SIGINT` or `SIGTERM`; a second call replaces the first |

`U` is whatever the handler returns, so any function fits, one that
returns nothing included. The handler takes no argument: whichever of the
two signals came, the handler does the same cleaning up.

### What happens when the signal comes

A program has one thread, and a signal can come at any moment, so the
system's signal handler does almost nothing: it writes down that a signal
came. The program looks at that note at **safe points**, where nothing is
half done:

- before each instruction of the program, so a loop that never ends
  still notices;
- while it waits: `Console.ReadLine` and `Time.Sleep` wake up as soon as
  the signal comes, and look at the note. Other calls that wait for the
  world, such as the waiting calls of `Process`
  ([chapter 22](22-processes.md)), do the same.

A call that reads or writes a file is not a place that waits: the file
system answers at once, so such a call is finished before the program
looks at the note.

At the first safe point after the signal:

1. the program writes out what it printed, then runs the handler, on its
   own thread, like any other call. The handler can print, write files and
   call anything. If it throws an exception nobody catches, the program
   ends as for any uncaught exception, with status `1`;
2. when the handler returns, the program ends with status `130` after
   `SIGINT` and `143` after `SIGTERM`. If the handler set
   `Environment.ExitCode`, that value is the status instead, and if it
   called `Environment.Exit(n)`, the program ended there, with `n`
   ([chapter 16](16-files-and-the-environment.md#exit-codes)).

Ending after the handler is deliberate. A handler registered to survive
Ctrl-C would turn a tool nobody can stop into one that needs `kill -9`;
cleaning up and leaving is what people mean by "handle the interrupt".

Like `Environment.Exit`, ending after the handler runs no `finally` block
and no deferred call, and no `catch` can stop it: the handler is where the
cleaning up goes. A second signal that comes while the handler runs is
ignored: the handler is never run twice.

The same holds for a program run by `bazz run`, a `.bzc` file and an
executable of `bazz build`. On a system without signals, `OnInterrupt`
registers the handler and the handler never runs.

## What can fail

Nothing in this chapter throws: a handler is a function, and the checker
already knows what it takes and gives. A handler that throws follows the
rule of any function that throws
([chapter 10](10-exceptions.md#uncaught-exceptions)).
