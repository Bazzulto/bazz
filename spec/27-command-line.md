# 27. The command line

```bazz
import Bazzulto.CommandLine

var command = new Command("count", "Counts the lines of a file.")
command.AddFlag("verbose", "v", "Say what is happening")
command.AddOption("limit", "l", "Stop after this many lines", "100")
command.AddPositional("file", "The file to read", true)

var result = command.ParseOrExit(Environment.Args)
if result.GetFlag("verbose") {
  Console.WriteLine("reading {result.GetPositional("file")}")
}
```

```text
$ bazz run count.bazz -v --limit 5 notes.txt
reading notes.txt
$ bazz run count.bazz --help
Counts the lines of a file.

Usage: count [options] <file>
...
```

A tool that people type needs the same few things every time: read
`--verbose` and `--limit 5` from the words after its name, tell the person
what is wrong when they mistype, and print a help text. The namespace
`Bazzulto.CommandLine`, which you `import`, does that, so each tool of
yours reads its arguments the same way and says the same things.

It is small on purpose. It has the shapes that almost every tool needs:
flags, options with a value, positional arguments, `--help` and
`--version`. It has no subcommands, no value types beyond text read as an
`Int`, a `Float` or a `Bool`, and no environment variables as defaults.
.NET's `System.CommandLine` is the model for the names; this is its small
core.

## The words of a command line

Everything the person types after the program's name is a list of words,
which `Environment.Args` holds
([chapter 16](16-files-and-the-environment.md#how-a-program-gets-its-arguments)).
A `Command` tells the reader what each word can be:

| Kind | Typed as | Defined with |
|------|----------|--------------|
| **flag** | `--verbose`, `-v`: on when given | `AddFlag` |
| **option** | `--limit 5`, `--limit=5`, `-l 5`, `-l5`: a name and one value | `AddOption`, `AddRepeatableOption` |
| **positional argument** | `notes.txt`: a plain word, found by its place | `AddPositional`, `AddVariadic` |

Why this much? These are the three things POSIX and GNU tools have always
had, so a person already knows how to type them.

## Defining a command

`new Command(name, description)` makes a command with nothing defined.
`name` is the program's name, which the usage line and the error messages
use; `description` is a sentence or two for the help, or `""`. `Version`
is a property you may set. Each definition method returns the command, so
the calls chain.

| Member | Signature | What it does |
|--------|-----------|--------------|
| constructor | `new Command(name: String, description: String)` | a command with nothing defined |
| `Version` | `Version String? { get; set; }` | the text `--version` shows; `null` (the start) for none |
| `AddFlag` | `AddFlag(name: String, shortName: String?, description: String) Command` | defines a flag |
| `AddOption` | `AddOption(name: String, shortName: String?, description: String, defaultValue: String?) Command` | defines an option with one value; `defaultValue` is what `GetValue` gives when it is not typed |
| `AddRepeatableOption` | `AddRepeatableOption(name: String, shortName: String?, description: String) Command` | defines an option that may be typed several times |
| `AddPositional` | `AddPositional(name: String, description: String, required: Bool) Command` | defines the next positional argument |
| `AddVariadic` | `AddVariadic(name: String, description: String) Command` | defines the last positional argument, which takes every word left, none included |
| `Help` | `Help() String`, `Help(width: Int) String` | the help text, wrapped to 80 columns or to `width` |
| `Parse` | `Parse(args: List<String>) ParseResult` | reads the words against the command |
| `ParseOrExit` | `ParseOrExit(args: List<String>) ParseResult` | reads them, and answers `--help`, `--version` and mistakes by ending the program |

The rules of the names:

- A **name** is lowercase ASCII letters, digits and `-`, and starts with
  a letter: `limit`, `dry-run`, `file2`. An option is typed with two
  dashes, `--dry-run`.
- A **short name** is one ASCII letter, upper or lower case, typed with
  one dash: `-n`.
- Flags, options and positional arguments share one set of names: no two
  are alike.
- `help` and `version` are reserved, and so is the short name `h`:
  `--help` and `-h` are always there, and `--version` is there when
  `Version` is not `null`. A command with no version has no `--version`:
  typing it is an unknown option.
- A positional argument has no short name. The positional arguments are
  filled in the order they were defined. A required one cannot come after
  an optional one, and nothing can come after the variadic one, because
  then a word could belong to two of them.

A name that breaks a rule is a mistake in the program, not in what a person
typed, so it throws an `ArgumentError` at the definition, and the method is
not marked `throws`
([chapter 10](10-exceptions.md#who-must-handle-what-can-throw)).

## Reading the arguments

`Parse` goes over the words from the first to the last. It stops at the
first mistake. These are the rules, in the order they apply to one word:

1. **`--`** ends the options: every word after it is a plain word, even one
   that starts with a dash. The `--` itself is not one.
2. **`--name`**, with `name` a flag or an option, and **`--name=value`**. A
   flag does not take a value, so `--verbose=yes` is a mistake. An option
   takes the text after the `=`, or else the **next word, whatever it looks
   like**: `--offset -3` works, and so does `--name --odd`. An option at the
   end, with no next word, is a mistake.
3. **`-x`**, with `x` the short name of a flag or an option. Short flags can
   be joined: `-va` is `-v -a`. A short option takes the rest of the word as
   its value when there is a rest, `-l5`, and the next word otherwise,
   `-l 5`. So a short option ends a joined word: in `-vl5`, `l` is an option
   and `5` its value. The `=` is not special after a short name: `-l=5` has
   the value `=5`.
4. **`-h` and `--help`** stop the reading at once, with no error, even when
   words before or after them are wrong: `HelpRequested` is `true`. `h`
   also works inside a joined word, `-vh`. `--version` does the same for
   `VersionRequested`.
5. **A lone `-`**, and a word that starts with `-` and then a digit, or a
   `.` and a digit, such as `-5` or `-.5`, are plain words: negative
   numbers and the conventional name of the standard input are not
   options. No short name can be a digit, so there is no confusion.
6. **Any other word** is plain.

The plain words are then given to the positional arguments in the order
they were defined, one each, and the variadic one takes all that remain. A
word left over is a mistake, and so is a required positional argument that
got none.

An option given twice is a mistake, unless it was defined with
`AddRepeatableOption`, which keeps every value in the order typed. A flag
given twice is not a mistake: it is on. Why is the second `--limit` an
error, when many tools let the last one win? A tool that quietly ignores
half of what was typed hides a mistake, and a command line is cheap to
fix.

## The result

`Parse` gives a `ParseResult`. It never throws for what a person typed:
a mistake is in the result.

| Member | Signature | What it does |
|--------|-----------|--------------|
| `HasError` | `HasError Bool` | whether the words had a mistake |
| `ErrorMessage` | `ErrorMessage String?` | the first mistake, as the table below says, or `null` |
| `HelpRequested` | `HelpRequested Bool` | whether `--help` or `-h` was typed |
| `VersionRequested` | `VersionRequested Bool` | whether `--version` was typed, for a command with a version |
| `GetFlag` | `GetFlag(name: String) Bool` | whether the flag was typed |
| `GetValue` | `GetValue(name: String) String?` | the value of an option that is not repeatable: the one typed, else its default, else `null` |
| `GetValues` | `GetValues(name: String) List<String>` | every value of a repeatable option, or the words of the variadic positional, in order; a new List |
| `GetPositional` | `GetPositional(name: String) String?` | the word a positional argument got, or `null` for an optional one that got none |
| `Positionals` | `Positionals List<String>` | every plain word, in the order typed, whether or not an argument took it; a new List |
| `GetInt` | `GetInt(name: String) Int?` | `GetValue` or `GetPositional` of that name, read as an `Int` |
| `GetFloat` | `GetFloat(name: String) Float?` | the same, read as a `Float` |
| `GetBool` | `GetBool(name: String) Bool?` | the same, read as a `Bool`: `true` or `false` |

The typed getters give `null` when there is no value and no default. A text
that is not a number is not a mistake of the definition, but of the
person, and it comes late, when the program asks, so it throws a
`FormatError` with the message of `Int.Parse`, `Float.Parse` or
`Bool.Parse`: `"x" is not an Int`
([chapter 13](13-the-bazzulto-namespace.md#reading-a-value-from-text-iparsablet)).

When `HasError`, `HelpRequested` or `VersionRequested` is `true`, the
getters still work, and give what was read before the reading stopped,
and the defaults.

## What `ParseOrExit` does

Most tools do the same three things with the result, so `ParseOrExit` does
them, and gives the result only when there is nothing to answer:

| The result | What it does | Exit status |
|------------|--------------|-------------|
| `HelpRequested` | writes `Help()` on the standard output | `0` |
| `VersionRequested` | writes `<name> <version>` and a line break on the standard output | `0` |
| `HasError` | writes `<name>: <message>`, a line break, then `Try '<name> --help' for more information.` and a line break, on the standard error | `2` |
| none of them | gives the result | the program goes on |

It ends the program as `Environment.Exit` does
([chapter 16](16-files-and-the-environment.md#exit-codes)): what was
written is written out first, and no `finally` block or deferred call
runs. `2` is the status of a command line that is wrong, the one `bazz run`
uses for its own
([chapter 16](16-files-and-the-environment.md#exit-codes)).

## The messages of a mistake

`<name>` is the name as it was defined, always the long one, even when the
person typed a short name. A word shown with quotes is shown as a String
inside a List is
([chapter 3](03-types.md#object)).

| When | `ErrorMessage` |
|------|----------------|
| an option or flag that is not defined, typed with two dashes | `unknown option --<typed>` |
| the same, typed with one dash | `unknown option -<letter>` |
| an option with no value | `--<name> needs a value` |
| a flag with a `=` | `--<name> takes no value` |
| an option that is not repeatable, typed twice | `--<name> was given twice` |
| a required positional argument that got no word | `missing the required argument <<name>>` |
| a plain word no positional argument takes | `unexpected argument "<word>"` |

## The help text

`Help()` is exact: the same command gives the same text on every machine,
so a program's help can be tested. It is, in order:

1. The description wrapped to the width, then an empty line, when the
   description is not empty.
2. `Usage: <name> [options]`, then each positional argument, one space
   before each: `<name>` for a required one, `[name]` for an optional one,
   `[name...]` for the variadic one.
3. When there are positional arguments, an empty line, `Arguments:`, and a
   row for each, in the order defined.
4. An empty line, `Options:`, and a row for each flag and option in the
   order defined, then `-h, --help` described as `Show this help`, then
   `--version` described as `Show the version` when `Version` is not
   `null`.

A **row** is two spaces, a left column, two spaces and the description. The
left column of a positional argument is `<name>`, or `<name...>` for the
variadic one. For an option it is `-s, --name`, or four spaces and `--name`
when it has no short name, then ` <value>` when it takes a value. Every
left column of the `Arguments:` and `Options:` rows is padded with spaces
to the length of the longest one, so the descriptions line up. An option
with a default shows ` (default: <value>)` after its description, or just
`(default: <value>)` when it has none. A row with no description has no
spaces after its left column.

The description of the command and of every row is wrapped at spaces, to
the width, which is 80 for `Help()`: a line is as long as it can be without
passing the width, a word is never split, and a word longer than the room
has a line of its own. A row's description is wrapped in the room that
is left after its left column, never less than 20 columns, and the
lines after the first start under the first. The text ends with a line
break. `Help(width)` with a width below 40 throws an `ArgumentError`.

```text
Counts the lines of a file.

Usage: count [options] <file>

Arguments:
  <file>               The file to read

Options:
  -v, --verbose        Say what is happening
  -l, --limit <value>  Stop after this many lines (default: 100)
  -h, --help           Show this help
```

## What can fail

These are mistakes in the program, not in what a person typed, so none is
marked `throws`.

| Member | Class | Message |
|--------|-------|---------|
| a definition with a name that breaks the rule | `ArgumentError` | `<name> is not a valid name: use lowercase letters, digits and -, starting with a letter` |
| a definition with a short name that breaks the rule | `ArgumentError` | `<short> is not a valid short name: use one letter` |
| a definition with `help` or `version` | `ArgumentError` | `the name <name> is reserved` |
| a definition with the short name `h` | `ArgumentError` | `the short name "h" is reserved` |
| a definition with a name used before | `ArgumentError` | `the name <name> is already used` |
| a definition with a short name used before | `ArgumentError` | `the short name <short> is already used` |
| `AddPositional` of a required argument after an optional one | `ArgumentError` | `the required positional <name> cannot follow an optional one` |
| `AddPositional` or `AddVariadic` after the variadic one | `ArgumentError` | `the positional <name> cannot follow the variadic positional <variadic>` |
| a getter with a name nothing defines | `ArgumentError` | `<name> is not defined in this command` |
| `GetFlag`, `GetValue` or `GetPositional` of a name of another kind | `ArgumentError` | `<name> is not a flag`, `<name> is not an option`, `<name> is not a positional` |
| `GetValues` of a name that takes one value at most | `ArgumentError` | `<name> does not take several values` |
| `GetInt`, `GetFloat` or `GetBool` of a name that holds several values | `ArgumentError` | `<name> does not hold a single value` |
| `Help(width)` with a width below 40 | `ArgumentError` | `the width <width> is below 40` |
| `GetInt`, `GetFloat`, `GetBool` of a text that is not one | `FormatError` | `<text> is not an Int`, `a Float` or `a Bool` |

Every `<name>`, `<short>`, `<variadic>` and `<text>` here is shown with its
quotes.
