# 16. Files and the environment

```bazz
import Bazzulto.IO

if Environment.Args.Length != 1 {
  Console.WriteLine("usage: count <file>")
  Environment.Exit(2)
}

var lines, err = try File.ReadAllLines(Environment.Args[0])
if err != null {
  Console.WriteLine("count: {err.Message}")   // count: "notes.txt" does not exist
  Environment.ExitCode = 1
} else {
  Console.WriteLine("{lines.Length} lines")
}
```

```text
$ bazz run count.bazz notes.txt
12 lines
```

A program that only computes is a closed box. To be useful, it reads
files, writes them, and takes what the person who started it says: the
arguments on the command line, the variables of the environment. When it
is done, it tells the system how it went, with an exit code. This
chapter covers all of that:

- `File`, `Directory` and `Path`, in the namespace `Bazzulto.IO`, which
  you `import`;
- `Environment`, in `Bazzulto`, imported without writing it: the
  arguments, the environment variables and the exit code;
- how `bazz run` hands the arguments to your program, and what exit
  status it ends with.

The names and the shape follow the `Bazzulto.IO` and `Bazzulto.System`
crates of the Bazzulto Standard Library (BSL), written the .NET way:
`File.ReadAllText`, `Directory.GetFiles`, `Path.Combine`. On Bazzulto, the
library calls the BSL. On any other system it calls that system, through
Rust's standard library. What this chapter describes is the same on both.

Not implemented yet: none of these classes exists in the compiler today.
`bazz run` reads its command line as this chapter says, but without
`Environment` a program cannot see its arguments yet.

## Paths

A **path** is a String that names a file or a directory: `notes.txt`,
`docs/guide.md`, `/home/user/notes.txt`. Its parts are separated by `/`
on every system Bazz runs on.

- An **absolute** path starts with `/`: it names the same file wherever
  the program runs.
- A **relative** path does not: it starts from the **current directory**,
  a directory each program has, usually the one you started it from.
  `Directory.GetCurrentDirectory()` tells you which it is.

The library hands a path to the system as you wrote it, so `..`, symbolic
links and, on Bazzulto, the canonical form `//home:user/notes.txt` mean
what the system says they mean.

A file or directory name that is not valid UTF-8 text, which some file
systems allow, comes back from `Directory.GetFiles` decoded the way the
BSL decodes it, so that giving that String back to the library reaches
the same file.

## What can fail

The world outside the program can change at any moment: a file you just
saw can be deleted, a disk can fill up. So every member that touches the
file system, except the `Exists` checks, is marked `throws`, and your code
must handle what it throws ([chapter 10](10-exceptions.md#who-must-handle-what-can-throw)).
It throws one of two classes:

- a **`NotFoundError`** when a path does not exist: the file, or a
  directory on the way to it;
- an **`IOError`** for every other failure of the file system: a file
  that already exists, a permission that is missing, a disk that is full.

`IOError` is a class of `Bazzulto.IO`, derived from `Error`, with the
members and the constructor of `Error` ([chapter 9](09-errors.md#the-error-classes)).
`NotFoundError` is the class `First()` already throws, in `Bazzulto`. Why
not a `FileNotFoundError` of its own? Because what you do about it is the
same as for a missing list element: check first, or give a fallback. The
message says which path was missing.

```bazz
var text = (try File.ReadAllText("settings.txt")).OrElse("")
```

Each message names the path, shown with its quotes as a String inside a
List is ([chapter 3](03-types.md#object)). A member with two paths, such
as `Copy` and `Move`, names the path the failure is about: a source that
does not exist, a destination that already does.

| Class | Message | When |
|-------|---------|------|
| `NotFoundError` | `<path> does not exist` | the path, or a directory on the way to it, does not exist |
| `IOError` | `<path> already exists` | a member that creates a file or a directory finds one there |
| `IOError` | `<path> is a directory` | a file member given a directory |
| `IOError` | `<path> is not a directory` | a directory member given a file, or a file used as a directory on the way |
| `IOError` | `<path> is not empty` | `Directory.Delete(path)` of a directory that holds something |
| `IOError` | `access to <path> is denied` | the program lacks the permission it needs |
| `IOError` | `there is no space left to write <path>` | the disk, or the program's share of it, is full |
| `IOError` | `<path> is on a read-only file system` | a change on a file system that cannot be written |
| `IOError` | `the name <path> is too long` | the path, or one of its names, is longer than the system allows |
| `IOError` | `<path> is in use` | the system will not change a file or directory something else is using |
| `IOError` | `too many files are open` | the program, or the system, has reached its limit of open files |
| `IOError` | `the system reports error <code> for <path>` | any other failure; `<code>` is the number the system gives it |
| `FormatError` | `<path> is not UTF-8 text` | `ReadAllText` or `ReadAllLines` of a file whose bytes are not UTF-8 |

The trace of each one points at the name of the member, such as
`ReadAllText` ([chapter 10](10-exceptions.md#uncaught-exceptions)).

## File

A class with only static members, in `Bazzulto.IO`: each call opens the
file, does its work and closes it, so you never forget to close one.

| Member | Signature | What it does |
|--------|-----------|--------------|
| `Exists` | `static Exists(path: String) Bool` | whether `path` names a file; `false` for a directory, for a path that does not exist, and for one the program may not look at |
| `ReadAllText` | `static ReadAllText(path: String) String throws` | the whole file, as text |
| `ReadAllLines` | `static ReadAllLines(path: String) List<String> throws` | the file's lines, without their line endings |
| `ReadAllBytes` | `static ReadAllBytes(path: String) List<Byte> throws` | the file's bytes |
| `WriteAllText` | `static WriteAllText(path: String, text: String) throws` | makes the file hold exactly `text`, creating it when it does not exist |
| `WriteAllLines` | `static WriteAllLines(path: String, lines: IEnumerable<String>) throws` | makes the file hold the lines, each followed by `"\n"` |
| `WriteAllBytes` | `static WriteAllBytes(path: String, bytes: List<Byte>) throws` | makes the file hold exactly these bytes |
| `AppendAllText` | `static AppendAllText(path: String, text: String) throws` | adds `text` at the end of the file, creating it when it does not exist |
| `Copy` | `static Copy(source: String, destination: String) throws` | copies a file to a new one; an `IOError` when `destination` exists |
| `Copy` | `static Copy(source: String, destination: String, overwrite: Bool) throws` | the same, and with `overwrite` true, replaces a file at `destination` |
| `Move` | `static Move(source: String, destination: String) throws` | moves or renames a file; an `IOError` when `destination` exists |
| `Delete` | `static Delete(path: String) throws` | deletes the file; a `NotFoundError` when it does not exist |
| `GetLastWriteTimeUtc` | `static GetLastWriteTimeUtc(path: String) DateTime throws` | when the file was last changed ([chapter 17](17-time.md#datetime)); a file system that keeps no times gives `1970-01-01T00:00:00Z` |

### Text and lines

A file is a row of bytes. Text in Bazz is UTF-8 everywhere, so
`ReadAllText` reads the bytes as UTF-8, and `WriteAllText` writes them as
UTF-8. A UTF-8 byte order mark at the start of a file, three bytes some
editors write, is skipped when reading; Bazz never writes one. A file
whose bytes are not UTF-8 throws a `FormatError`: read it with
`ReadAllBytes`.

`ReadAllLines` splits the text at each `"\n"`, and drops a `"\r"` just
before it, so files written on Windows read the same. A line ending at
the very end of the file does not start one more, empty, line, and an
empty file has no lines. `WriteAllLines` ends every line with `"\n"`,
the last one included.

### When a write is seen

When `WriteAllText` returns, every program that reads the file sees the
new text. It is not on the disk yet: the system writes it a few seconds
later (on Bazzulto, within the `commit` interval of its file system), so
a power cut right then can lose it. A write is not **atomic** either: a
program that reads the file while it is written may see part of the new
text.

### Links and directories

A symbolic link is followed: a link to a file counts as that file for
`Exists`, the reads and the writes. `Delete` and `Move` act on the link
itself, never on what it points to. A file member given a directory
throws an `IOError`, `<path> is a directory`.

## Directory

A class with only static members, in `Bazzulto.IO`.

| Member | Signature | What it does |
|--------|-----------|--------------|
| `Exists` | `static Exists(path: String) Bool` | whether `path` names a directory; `false` for a file and for a path that does not exist |
| `CreateDirectory` | `static CreateDirectory(path: String) throws` | creates the directory, and every missing directory on the way to it; a directory that is already there is not an error, a file there is an `IOError` |
| `Delete` | `static Delete(path: String) throws` | deletes an empty directory; an `IOError` when it holds something |
| `Delete` | `static Delete(path: String, recursive: Bool) throws` | with `recursive` true, deletes the directory and everything in it |
| `Move` | `static Move(source: String, destination: String) throws` | moves or renames a directory; an `IOError` when `destination` exists |
| `GetFiles` | `static GetFiles(path: String) List<String> throws` | the paths of the files in the directory, not in its subdirectories |
| `GetDirectories` | `static GetDirectories(path: String) List<String> throws` | the paths of the directories in the directory, not deeper |
| `GetCurrentDirectory` | `static GetCurrentDirectory() String throws` | the absolute path of the current directory |
| `SetCurrentDirectory` | `static SetCurrentDirectory(path: String) throws` | makes `path` the current directory, so relative paths start there |

`GetFiles` and `GetDirectories` give each path as `Path.Combine(path,
name)`, so you can pass it straight to `File`. They give them sorted by
name, comparing the characters' codes one by one, so `B.txt` comes before
`a.txt`. Why sort? A file system keeps its entries in an order of its
own, different from one system to the next; sorted, a program that lists
a directory prints the same everywhere. `.` and `..` are never listed.

A symbolic link counts as what it points to: a link to a file is listed
by `GetFiles`, a link to a directory by `GetDirectories`, and a link that
points to nothing by `GetFiles`. `Delete(path, true)` deletes a link it
finds inside the directory, never what the link points to, so it cannot
reach outside the directory you named.

## Path

A class with only static members, in `Bazzulto.IO`. It works on the text
of a path and never looks at the file system, except `GetFullPath`,
which reads the current directory.

| Member | Signature | What it does |
|--------|-----------|--------------|
| `Combine` | `static Combine(params parts: List<String>) String` | joins the parts with `/`, adding one only where it is missing; an absolute part starts over from itself, and an empty part is skipped: `Path.Combine("docs", "guide.md")` is `"docs/guide.md"` |
| `GetFileName` | `static GetFileName(path: String) String` | the text after the last `/`: `"guide.md"` for `"docs/guide.md"`; `""` when the path ends with `/` |
| `GetExtension` | `static GetExtension(path: String) String` | the extension of the file name, from its last `.`, dot included: `".md"`; `""` when there is none |
| `GetFileNameWithoutExtension` | `static GetFileNameWithoutExtension(path: String) String` | the file name without its extension: `"guide"` |
| `ChangeExtension` | `static ChangeExtension(path: String, extension: String?) String` | the path with another extension, written with or without its dot; `null` removes it: `Path.ChangeExtension("a.txt", "md")` is `"a.md"` |
| `GetDirectoryName` | `static GetDirectoryName(path: String) String?` | the path without its last part: `"docs"` for `"docs/guide.md"`, `"/"` for `"/notes"`, `""` for `"notes"`, and `null` for `"/"`, which has no directory above it |
| `IsPathRooted` | `static IsPathRooted(path: String) Bool` | whether the path is absolute: whether it starts with `/` |
| `GetFullPath` | `static GetFullPath(path: String) String throws` | the absolute path: a relative one is combined with the current directory; `.` parts and repeated `/` are removed, and `..` parts are kept |

A file name has no extension when it has no `.`, when its only `.` is
its first character, as in `.profile`, or when it ends with the `.`.

Why does `GetFullPath` keep `..`? Because `a/link/..` is not always `a`:
when `link` is a symbolic link to a directory elsewhere, `..` climbs out
of that directory, and only the file system knows where that is. Bazzulto
resolves `..` that way, and so does every Unix system. Folding `..` in the
text, as .NET does, would name a different directory there.

## Environment

A class of `Bazzulto` with only static members: what the program got
from the system when it started, and what it gives back when it ends.

| Member | Signature | What it does |
|--------|-----------|--------------|
| `Args` | `static Args List<String>` | the arguments given to the program, without its own name ([below](#how-a-program-gets-its-arguments)); a new List each time you read it |
| `GetVariable` | `static GetVariable(name: String) String?` | the value of the environment variable `name`, or `null` when it is not set |
| `SetVariable` | `static SetVariable(name: String, value: String?)` | sets the variable for the rest of the program's run; `null` removes it |
| `GetVariables` | `static GetVariables() Dictionary<String, String>` | every variable with its value, sorted by name, comparing the characters' codes; a `Dictionary` of `Bazzulto.Collections` ([chapter 14](14-collections.md#dictionarytkey-tvalue)), which you import to name its type |
| `ExitCode` | `static ExitCode Int { get; set; }` | the exit code the program ends with when its script runs to the end: `0` unless you set it |
| `Exit` | `static Exit(code: Int)` | ends the program now, with this exit code |

### Environment variables

The **environment** is a set of named texts that every program gets from
the one that started it: `HOME`, the person's home directory, `PATH`, `TZ`,
the time zone ([chapter 17](17-time.md#time-zones)). Names are compared
as they are written, so `Home` is not `HOME`.

`SetVariable` changes the environment of this program only: the shell
that started it never sees the change. A name is not empty and holds
neither `=` nor the character with the code `0`, and a value does not
hold that character either, because the system could not store them:
anything else throws an `ArgumentError`, as an argument a correct
program never passes. A name or a value that is not valid UTF-8 is
decoded the way the BSL decodes it.

### Exit codes

```bazz
if errors > 0 {
  Environment.ExitCode = 1
}
```

When a program ends, it hands the system a number from `0` to `255`, its
**exit code**. `0` means it went well; anything else, that it did not.
The shell shows it as `$?`, and a script such as `make` stops when a
command gives anything but `0`.

There are two ways to choose it:

- `Environment.ExitCode = n` sets it, and the program goes on. When the
  script reaches its end, the program ends with `n`. Use it when the
  program must still clean up, with its `finally` blocks and `defer`
  calls.
- `Environment.Exit(n)` ends the program at once, from any function,
  however deep. What the program wrote is written out first, but no
  `finally` block and no deferred call runs, and no `catch` can stop it,
  because `Exit` throws nothing. Use it at the start of a program, when
  the arguments are wrong.

To the compiler, `Exit` is an ordinary call: the code after it is not
unreachable, and it does not count as leaving a block, as `return` and
`throw` do ([chapter 9](09-errors.md#check-the-error-before-you-use-the-value)).
That is why the example at the top of this chapter uses an `else`.

A code outside `0` to `255` throws an `ArgumentError`, from `Exit` and
from the `set` of `ExitCode`: the system keeps only 8 bits of it, so
`256` would turn into `0`, success, without a word.

How a program ends decides its exit status:

| How it ends | Exit status |
|-------------|-------------|
| the script runs to its end | `Environment.ExitCode`, `0` unless set |
| `Environment.Exit(code)` | `code` |
| an uncaught exception ([chapter 10](10-exceptions.md#uncaught-exceptions)) | `1` |
| a fatal error ([chapter 10](10-exceptions.md#fatal-errors)) | `1` |

`bazz run` itself ends with `1` when the program has an error the
compiler reports, and does not run it; and with `2` when its own command
line is wrong, as `bazz help` explains.

## How a program gets its arguments

```text
$ bazz run greet.bazz Ana Bo
```

```bazz
for name in Environment.Args {
  Console.WriteLine("hello, {name}")   // hello, Ana, then hello, Bo
}
```

The **arguments** are the words after the program's name on the command
line. `Environment.Args` holds them, in order, as Strings, without the
name of the program: `["Ana", "Bo"]` above. Bazz has no `Main` function to
receive them, so they are there for any code to read, as the environment
is.

`bazz run` reads its own command line in this order:

1. Its own flags, `--release` and `--dump-bytecode`, come before the
   program.
2. The **program** is the first argument that is not a flag: a `.bazz`
   file, a folder ([chapter 11](11-namespaces-and-visibility.md)), or a
   `.bzc` bytecode file that `bazz build` wrote
   ([chapter 20](20-building-programs.md)), or a project or solution file
   ([chapter 21](19-projects-and-solutions.md)). With no argument, it is
   the project or solution of the current folder.
3. After a source file, the arguments that end in `.bazz` are more files
   of the same program, up to the first one that does not.
4. Everything after the program is an argument of the program, starting
   at the first argument that does not end in `.bazz`, or right after the
   folder or the bytecode file.
5. `--` ends the program early: everything after it is an argument of the
   program, even a word that ends in `.bazz` or starts with `--`. The
   `--` itself is not passed.

| Command | Program | `Environment.Args` |
|---------|---------|--------------------|
| `bazz run greet.bazz Ana Bo` | `greet.bazz` | `["Ana", "Bo"]` |
| `bazz run --release greet.bazz Ana` | `greet.bazz`, a release build | `["Ana"]` |
| `bazz run main.bazz Shapes/Circle.bazz 3` | two files | `["3"]` |
| `bazz run shapes/ 3` | the folder `shapes/` | `["3"]` |
| `bazz run lint.bazz -- other.bazz --strict` | `lint.bazz` | `["other.bazz", "--strict"]` |
| `bazz run greet.bazz Ana --release` | `greet.bazz`, a debug build | `["Ana", "--release"]` |
| `bazz run greet.bzc Ana` | the bytecode file `greet.bzc` | `["Ana"]` |

Why stop at the first word that is not a `.bazz` file, and not take every
`.bazz` word as part of the program? So that `bazz run greet.bazz Ana
notes.bazz` passes `notes.bazz` to the program, as the person who typed it
meant. `go run` reads its command line the same way.

The program also gets the environment of `bazz run`, unchanged. An
executable that `bazz build` wrote gets its arguments and its environment
from the system, the same way, on Bazzulto and everywhere else:
`Environment.Args` holds `argv` without `argv[0]`, and every word is
the program's, since an executable has no flags of its own
([chapter 20](20-building-programs.md#running-a-built-program)).

## What can fail, in Environment

These failures are mistakes in the arguments, which a correct program
never makes: they are not marked `throws`
([chapter 10](10-exceptions.md#who-must-handle-what-can-throw)).

| Member | Class | Message |
|--------|-------|---------|
| `SetVariable` with a name that is empty or holds `=` or the character `0` | `ArgumentError` | `<name> cannot name an environment variable` |
| `SetVariable` with a value that holds the character `0` | `ArgumentError` | `the value of <name> holds the character with the code 0` |
| `Exit`, or the `set` of `ExitCode`, with a code outside `0` to `255` | `ArgumentError` | `the exit code <code> is outside 0 to 255` |

`<name>` is shown with its quotes, as a String inside a List.
