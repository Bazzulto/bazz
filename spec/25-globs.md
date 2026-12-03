# 25. Globs

```bazz
import Bazzulto.IO

for path in (try Directory.Glob("src/**/*.bazz")).OrThrow("cannot list") {
  Console.WriteLine(path)   // src/main.bazz, then src/shapes/circle.bazz
}
Console.WriteLine(Path.Match("*.md", "README.md"))   // true
```

A **glob** is a short pattern that names many paths: `*.bazz` is "every
file whose name ends with `.bazz`". Shells expand them before a program
starts; a tool that gets a pattern from its own arguments or from a
configuration file needs to do it itself. Two functions of `Bazzulto.IO`
do:

| Member | Signature | What it does |
|--------|-----------|--------------|
| `Path.Match` | `static Match(pattern: String, path: String) Bool` | whether the pattern matches the path; works on text and never looks at the file system |
| `Directory.Glob` | `static Glob(pattern: String) List<String> throws` | the existing paths the pattern matches, sorted |

The matcher is the one of the Bazzulto shell and `find -name` (the BSL's
coreutils), with `**` added. Why the same one? A pattern that selects some
files in `sh` must select the same files in your program.

## The pattern language

| Piece | Matches |
|-------|---------|
| a character | itself |
| `?` | any one character but `/` |
| `*` | any run of characters, even none, but `/` |
| `[abc]` | one character of the set |
| `[a-z]` | one character from `a` to `z`, by their codes |
| `[!abc]`, `[^abc]` | one character not in the set |
| `\` and any character | that character itself: `\*` is a star, `\\` a backslash |
| `/` | itself: it separates the **parts** of a path |
| `**` as a whole part | any number of parts ([below](#across-directories)) |

- Characters are Unicode characters, as a String counts them; matching is
  case sensitive.
- In brackets, `]` first is itself (`[]a]`), a `-` first or last is itself,
  and `\` escapes. A range whose first character has the larger code, such
  as `[z-a]`, matches nothing.
- A `[` that is never closed is an ordinary `[`, and a `\` at the very end
  is an ordinary `\`. A pattern is never a mistake, so no function here
  throws a `FormatError`.
- `*` and `?` never match `/`: a part of the pattern matches one part of
  the path. `src/*.bazz` matches `src/a.bazz`, not `src/shapes/a.bazz`.
- Repeated `/` and a `/` at the end of a pattern or of a path are ignored,
  except a `/` at the start, which makes the pattern absolute.

### Names that start with a dot

As in `sh`, a name that starts with a `.` is hidden: `*`, `?` and `[...]`
do not match a `.` at the start of a name, so `*` does not match
`.profile`. A pattern part that starts with a `.` of its own, such as
`.*` or `.pro*`, does match it. `.` and `..` are never listed by
`Directory.Glob`. `**` does not go into a directory whose name starts with
a `.`.

### Across directories

A part that is exactly `**` matches **zero or more parts** of the path:
`src/**/*.bazz` matches `src/a.bazz`, `src/shapes/a.bazz` and
`src/shapes/round/a.bazz`. A `**` that is the last part matches **one or
more** parts: `src/**` is everything below `src`, directories included, and
not `src` itself. A `**` inside a part, as in `a**b`, is two `*`: it does
not cross `/`.

### Time

A match never takes much longer than the length of the pattern times the
length of the text, however many `*` the pattern has. Why promise it?
Matchers that try every split of the text for each `*` can take years on a
pattern like `*a*a*a*a*b` and a long name of `a`s, and a tool that takes
patterns from its users can then be frozen by one.

## Path.Match

`Path.Match(pattern, path)` compares the parts of the two, one by one, with
the rules above. It does not look at the file system, so the path need not
exist, and `.` and `..` have no special meaning: they are names. It does not
resolve a relative path against the current directory; give both in the same
form.

```bazz
import Bazzulto.IO

Path.Match("*.bazz", "main.bazz")           // true
Path.Match("*.bazz", "src/main.bazz")       // false: * stops at /
Path.Match("**/*.bazz", "a/b/c.bazz")       // true
Path.Match("**/*.bazz", "c.bazz")           // true: ** may match no part
Path.Match("*", ".profile")                 // false: a hidden name
Path.Match("[!a-c]?", "dx")                 // true
```

## Directory.Glob

`Directory.Glob(pattern)` walks the file system and gives the paths that
exist and that the pattern matches.

- **Where it starts.** An absolute pattern (it starts with `/`) starts at
  `/`; any other starts at the current directory
  ([chapter 16](16-files-and-the-environment.md#directory)). Only the parts
  with a `*`, a `?`, a `[` or a `**` make it list a directory; a part with
  none of them is looked up by name, so a pattern with no wildcard gives the
  path itself when it exists, and an empty List when it does not.
- **How the paths are written.** Each result starts with the text of the
  pattern before its first wildcard part, and adds the names found, joined
  with `/` as `Path.Combine` does. `src/*.bazz` gives `src/main.bazz`, not
  an absolute path, and `/etc/*.conf` gives `/etc/hosts.conf`. Pass them
  straight to `File`.
- **Order.** The List is sorted by comparing the characters' codes one by
  one, as `GetFiles` is, and holds each path once.
- **What it finds.** Files and directories alike, unless the pattern says
  otherwise: a pattern with more parts after a name only goes into
  directories. A symbolic link counts as what it points to, as for
  `GetFiles`, **except** that `**` never goes into a link to a directory:
  it cannot loop, and it cannot reach outside the directory you named.
- **A part that is not there is not a failure.** A directory that does not
  exist, or a file where a directory is needed, gives no match. A directory
  the program may not read, and every other failure of the system, throws
  an `IOError` with the messages of the table in
  [chapter 16](16-files-and-the-environment.md#what-can-fail), naming the
  directory.
- **The empty pattern** gives an empty List.

`Glob` is marked `throws` because it touches the file system; `Match` is
not, because it cannot fail.
