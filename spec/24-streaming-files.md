# 24. Reading and writing a piece at a time

```bazz
import Bazzulto.IO

var longest = ""
for line in (try File.ReadLines("access.log")).OrThrow("no log") {
  if line.Length > longest.Length { longest = line }
}
Console.WriteLine(longest)

function Save() throws {
  var writer = (try File.OpenWrite("report.txt")).OrThrow("cannot write")
  defer writer.Close()
  writer.WriteLine("report")
}
```

`File.ReadAllLines` ([chapter 16](16-files-and-the-environment.md#text-and-lines))
reads a whole file into a List before you see the first line. For a log of
a few gigabytes that is too much memory, and a tool that filters its
standard input must start printing before the input ends. This chapter adds
the smallest tools for that:

- `File.ReadLines(path)` and `Console.ReadLines()` give the lines **one at
  a time**, as a sequence a `for` loop goes over;
- `File.OpenWrite(path)` and `File.OpenAppend(path)` give a `FileWriter`
  that writes **a piece at a time**.

Streams (`FileStream`, `StreamReader`, `StreamWriter`) come later
([chapter 12](12-roadmap.md#more-of-the-library)); nothing here changes when
they do.

## Lines, one at a time

| Member | Signature | What it does |
|--------|-----------|--------------|
| `File.ReadLines` | `static ReadLines(path: String) IEnumerable<String> throws` | opens the file and gives its lines as a lazy sequence |
| `Console.ReadLines` | `static ReadLines() IEnumerable<String>` | the lines of the standard input as a lazy sequence |

A line is what `ReadAllLines` calls one: the text up to a `"\n"`, without
it and without a `"\r"` just before it; the last line counts even when no
`"\n"` ends it, and an empty file has no lines. A UTF-8 byte order mark at
the start of a file is skipped.

The sequence is made by a `LineReader`, a class of `Bazzulto.IO` that you
never make yourself, and it works as follows:

- **The file is opened when you call `ReadLines`**, not when the loop
  starts. Why? So that a missing file fails at the call, where `try` is,
  and not in the middle of a loop. The failures are those of chapter 16: a
  `NotFoundError` for a path that does not exist, an `IOError` for the
  others, such as `<path> is a directory`.
- **A line is read when the loop asks for it**, so memory holds one line,
  not the file.
- **The sequence goes over its input once.** A second `for` over the same
  sequence goes on where the first stopped, and gives nothing once the
  input is over. To read a file twice, call `ReadLines` twice.
- **The file is closed** when the loop reaches the end, when reading fails,
  and when the sequence is no longer used, even if a `break` left the loop
  early.
- **Reading can fail in the middle.** A file may be changed under you, or
  hold text that is not UTF-8 after thousands of good lines. The loop then
  throws, at the line that cannot be read, and ends the sequence. A `for`
  loop is not marked `throws`, so catch it with `try` and `catch`, like
  any exception that is not declared.

| Where | Class | Message |
|-------|-------|---------|
| the line that is not UTF-8 | `FormatError` | `<path> is not UTF-8 text` |
| a read that fails | `IOError` or `NotFoundError` | the message of the table in [chapter 16](16-files-and-the-environment.md#what-can-fail) |

`<path>` is shown with its quotes.

### The standard input

`Console.ReadLines()` reads the same input as `Console.ReadLine()` and
shares its buffer, so the two can be mixed: `ReadLine` for a first line, a
`for` loop for the rest. It follows the rules of `ReadLine`
([chapter 13](13-the-bazzulto-namespace.md#console)): before it waits, the
program writes out what it printed; a byte that is not UTF-8 reads as
U+FFFD; and a standard input that cannot be read throws an `IOError`,
`the standard input cannot be read`. Like `ReadLine`, it is not marked
`throws`. Each call of `Console.ReadLines()` gives a sequence over the same
standard input, so a line taken by one is not seen by another.

```bazz
var total = 0
for line in Console.ReadLines() {
  total += Int.Parse(line)
}
Console.WriteLine(total)
```

## Writing, a piece at a time

| Member | Signature | What it does |
|--------|-----------|--------------|
| `File.OpenWrite` | `static OpenWrite(path: String) FileWriter throws` | makes the file hold nothing, creating it when it does not exist, and gives a writer on it |
| `File.OpenAppend` | `static OpenAppend(path: String) FileWriter throws` | the same, but keeps what the file holds and writes after it |
| `Write` | `Write(value: Object?) throws` | writes the text of the value |
| `WriteLine` | `WriteLine(value: Object?) throws` | writes the text of the value, then `"\n"` |
| `Flush` | `Flush() throws` | hands what the writer holds back to the system |
| `Close` | `Close() throws` | flushes, and closes the file |

`FileWriter` is a class of `Bazzulto.IO`, and only the two `File` functions
make one. The value's text is what `ToString()` gives, as for
`Console.Write`, and `null` writes `null`. Text is written as UTF-8, and no
byte order mark is ever written.

- **Failures at the open** are those of `WriteAllText`: `<path> is a
  directory`, a `NotFoundError` for a directory on the way that does not
  exist, `access to <path> is denied`, and the others of the table in
  chapter 16.
- **A writer keeps what you write in memory** and hands it to the system in
  pieces, so a loop that writes a million lines does not make a million
  calls. `Flush` hands it over now. When `Write` returns, other programs
  may not see the text yet; after `Flush` they do (and, as for
  `WriteAllText`, the system takes a few seconds more to put it on the
  disk).
- **`Close` flushes, then closes, and may be called again**: a second
  `Close` does nothing. It is marked `throws` because flushing can fail,
  for instance when the disk is full, and a program that ignores that loses
  its data without a word. A call of `defer writer.Close()`, which `defer`
  allows only inside a function, handles the
  failure like any deferred call that throws
  ([chapter 10](10-exceptions.md#unwinding-finally-and-defer)).
- **A writer that is no longer used is closed for you**, and flushes what
  it holds, but cannot tell you if that fails: call `Close`.
- **After `Close`, writing fails.** `Write`, `WriteLine` and `Flush` on a
  closed writer throw an `IOError`.

| Member | Class | Message |
|--------|-------|---------|
| `Write`, `WriteLine`, `Flush` after `Close` | `IOError` | `the writer of <path> is closed` |
| `Write`, `WriteLine`, `Flush`, `Close` when the system fails | `IOError` | the message of the table in chapter 16 for `<path>` |

`<path>` is the path given to `OpenWrite`, shown with its quotes. The trace
of each one points at the name of the member
([chapter 10](10-exceptions.md#uncaught-exceptions)).
