# 22. Processes

```bazz
import Bazzulto.Diagnostics

var result = (try Process.Run("git", ["rev-parse", "HEAD"])).OrThrow("git failed")
if result.ExitCode == 0 {
  Console.Write("commit {result.Output}")
}
```

A command-line tool often does its work by running other tools: `git`,
`tar`, `ssh`. A running program is a **process**, and the classes of the
namespace `Bazzulto.Diagnostics`, which you `import`, start one, give it
text, read what it writes and learn how it ended:

| Type | What it is |
|------|------------|
| `Process` | a program that runs, started by yours |
| `ProcessStartInfo` | what to run, and how: the program, its arguments, its folder, its variables |
| `ProcessResult` | how a program ended: its exit code and what it wrote |

The names and the shape follow .NET's `Process` and `ProcessStartInfo`,
simplified: no events, no windows, no user names.

## No shell

Bazz runs the program itself. It never starts a shell to read a command
line, so a space, a quote or a `;` in an argument is just a character of
that argument:

```bazz
import Bazzulto.Diagnostics

var found = try Process.Run("grep", ["-n", "two words", "notes.txt"])
```

Why? A shell reads its input as code. An argument that comes from a person
or a file, such as `a; rm -rf ~`, then runs as code too: the classic
command injection. Without a shell, an argument cannot be anything but an
argument. When you do want a shell, run it as a program:
`Process.Run("sh", ["-c", "ls | wc -l"])`.

## Finding the program

A `FileName` that holds a `/` is the path of the program, used as given:
`./build.sh`, `/usr/bin/git`. Any other name is looked up in the folders of
the `PATH` environment variable, from left to right, as every Unix shell
does. The `PATH` of the program is used, with the changes you make to
`Environment` in `ProcessStartInfo` ([below](#the-environment)) taking
effect first.

## ProcessStartInfo

A class with public fields, which you set before you start a program.

| Member | Type | What it is |
|--------|------|------------|
| constructor | `new ProcessStartInfo(fileName: String)` | to run `fileName` with no arguments |
| constructor | `new ProcessStartInfo(fileName: String, arguments: List<String>)` | the same, with arguments |
| `FileName` | `String` | the program, as [above](#finding-the-program); not empty |
| `Arguments` | `List<String>` | its arguments, without the program's own name; a new empty List by default |
| `WorkingDirectory` | `String?` | the current directory of the program; `null`, the default, is the current directory of yours |
| `Environment` | `Dictionary<String, String>` | variables added to those of your program, or replacing them; empty by default |
| `RedirectStandardInput` | `Bool` | `true` to give the program its input from yours; `false` by default |
| `RedirectStandardOutput` | `Bool` | `true` to capture what it writes; `false` by default |
| `RedirectStandardError` | `Bool` | `true` to capture what it writes on the standard error; `false` by default |
| `Timeout` | `Duration?` | for `Process.Run`: how long it may run; `null`, the default, is as long as it takes |

### Redirecting and inheriting

A program has three standard streams
([chapter 13](13-the-bazzulto-namespace.md#console)). By default it
**inherits** them: it reads the terminal your program reads and writes
where yours writes, so the person sees its output as it comes. Set a
`Redirect...` field to `true` and the stream is a pipe between the two
programs instead:

- with `RedirectStandardOutput` or `RedirectStandardError`, what the
  program writes is kept, and your program reads it as text;
- with `RedirectStandardInput`, your program writes what the program
  reads, and ends it with `CloseInput`.

Before it starts a program, Bazz writes out what yours printed and has not
shown yet, so the output of the two appears in the order it was written.

### The environment

The program gets the environment of yours, with the variables of
`Environment` set on top: a name already there is replaced, any other is
added. There is no way to remove a variable. A name that is empty or holds
`=`, and a name or a value that holds the character with the code 0, is an
`ArgumentError`, as for `Environment.SetVariable`
([chapter 16](16-files-and-the-environment.md#environment-variables)).

## Process

| Member | Signature | What it does |
|--------|-----------|--------------|
| `Process.Run` | `static Run(fileName: String, arguments: List<String>) ProcessResult throws` | runs the program, waits for it and captures its output and its errors; its input is empty |
| `Process.Run` | `static Run(info: ProcessStartInfo) ProcessResult throws` | the same, with the streams and the timeout `info` asks for |
| `Process.Start` | `static Start(info: ProcessStartInfo) Process throws` | starts the program and goes on, without waiting |
| `Id` | `Id Int` | the number the system gave the process |
| `HasExited` | `HasExited Bool` | whether the program has ended |
| `ExitCode` | `ExitCode Int?` | how it ended ([below](#exit-codes)); `null` while it runs |
| `Output` | `Output String` | what it has written on its standard output so far, as text; `""` when `RedirectStandardOutput` is `false` |
| `Error` | `Error String` | the same for its standard error |
| `Write` | `Write(text: String) throws` | sends `text`, as UTF-8, to its standard input |
| `CloseInput` | `CloseInput()` | ends its standard input: a program that reads until the end of its input then sees the end |
| `WaitForExit` | `WaitForExit() Int` | waits until the program has ended and gives its exit code; all of its output is then in `Output` and `Error` |
| `WaitForExit` | `WaitForExit(timeout: Duration) Bool` | waits at most that long; `true` when the program has ended, `false` when it still runs |
| `Kill` | `Kill()` | ends the program at once, without letting it clean up; nothing when it has ended |

`Run(fileName, arguments)` is the one-liner for the usual job. It is the
same as `Run` of a `ProcessStartInfo` with `RedirectStandardInput`,
`RedirectStandardOutput` and `RedirectStandardError` all `true`. A
`ProcessResult` holds what you want to know:

| Member | Type | What it is |
|--------|------|------------|
| `ExitCode` | `Int` | how the program ended |
| `Output` | `String` | everything it wrote on its standard output; `""` when it was not captured |
| `Error` | `String` | everything it wrote on its standard error; `""` when it was not captured |

`Run` with `RedirectStandardInput` set gives the program an input that is
already at its end: `Run` has no way to write to it. To write, use `Start`.

A `Process` has no public constructor: only `Start` makes one.

### Text

What a program writes is bytes. Bazz reads them as UTF-8, and a byte that
is not part of valid UTF-8 text reads as the character U+FFFD, `�`, as
`Console.ReadLine` does
([chapter 13](13-the-bazzulto-namespace.md#console)): the output of another
program must not stop yours. `Write` sends UTF-8 and nothing else.

### Large output

`Run` and `Start` read the output and the errors while the program runs,
both at the same time. A program that writes a megabyte on each stream
therefore never blocks on a pipe nobody reads. Everything is kept in
memory: a program that writes more than your computer holds is out of your
program's reach, so do not capture the output of one: leave the stream
inherited.

A program that ends but leaves behind another program that holds its pipes
open, such as `sh -c "sleep 60 &"`, keeps `WaitForExit()` waiting until the
other one ends too, because the output is not complete before.

### Exit codes

A program that ends by itself has the exit code it chose, from `0` to `255`
([chapter 16](16-files-and-the-environment.md#exit-codes)). A program that
a signal ended has `128` plus the number of the signal, as a shell shows it
in `$?`: `137` for `Kill` (signal 9), `130` for Ctrl-C (signal 2). On a
system without signals, a program that did not end by itself has `-1`.

### Timeouts

`Run` of an `info` whose `Timeout` is not `null` waits at most that long.
When the time is over, it kills the program, as `Kill` does, and throws an
`IOError`. What the program wrote before is lost. `Duration.Zero` is a
timeout of no time at all, and a negative `Timeout` is an `ArgumentError`.
`Start` ignores `Timeout`: use `WaitForExit(timeout)` and `Kill` there.

### When your program ends

A program started with `Start` that is still running when yours ends keeps
running: Bazz does not kill it. A program that must not outlive yours is
killed with `Kill`, in a `defer` or a `finally`.

## What can fail

The world outside can fail: the program is not there, you may not run it,
the folder does not exist. So `Run` and `Start`, and `Write`, are marked
`throws`, and your code must handle what they throw
([chapter 10](10-exceptions.md#who-must-handle-what-can-throw)). The
messages show names with their quotes, as a String shows inside a List.

| Where | Class | Message |
|-------|-------|---------|
| `Run`, `Start`: no program of that name | `NotFoundError` | `<name> is not found` |
| `Run`, `Start`: the `WorkingDirectory` does not exist | `NotFoundError` | `<directory> does not exist` |
| `Run`, `Start`: the `WorkingDirectory` is a file | `IOError` | `<directory> is not a directory` |
| `Run`, `Start`: the system refuses to run it | `IOError` | `access to <name> is denied` |
| `Run`, `Start`: any other failure | `IOError` | `the system reports error <code> for <name>` |
| `Run`: the `Timeout` is over | `IOError` | `<name> did not end within <timeout>` |
| `Write`: the program no longer reads its input | `IOError` | `the standard input of <name> is closed` |

`<name>` is the `FileName`, and `<timeout>` is shown as a Duration is, such
as `00:00:05`. The trace points at the name of the member, such as `Run`.

The mistakes in the arguments are not marked `throws`, as for the rest of
the library ([chapter 10](10-exceptions.md#who-must-handle-what-can-throw)):

| Where | Class | Message |
|-------|-------|---------|
| `Run`, `Start`: an empty `FileName` | `ArgumentError` | `the file name of a program is empty` |
| `Run`, `Start`: a name, an argument or a value that holds the character with the code 0 | `ArgumentError` | `<name> or one of its arguments holds the character with the code 0` |
| `Run`, `Start`: a variable of `Environment` that cannot be stored | `ArgumentError` | `<name> cannot name an environment variable` |
| `Run`: a negative `Timeout` | `ArgumentError` | `the duration <d> is negative` |
| `Write` on a program whose `RedirectStandardInput` is `false` | `ArgumentError` | `the standard input of <name> is not redirected` |

`Write` after `CloseInput` is the `IOError` of the table above.
