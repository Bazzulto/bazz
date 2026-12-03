# 18. Text: StringBuilder and Regex

```bazz
import Bazzulto.Text

var date = try new Regex("^([0-9]{4})-([0-9]{2})-([0-9]{2})$")
var found = date.OrThrow("the pattern is wrong").Match("2026-12-03")
if found != null {
  Console.WriteLine("year {found.Groups[1]}")   // year 2026
}

var report = new StringBuilder()
for i in 1..4 {
  report.Append("line ").Append(i).AppendLine()
}
Console.Write(report)   // line 1, line 2, line 3, each on its own line
```

A String never changes ([chapter 3](03-types.md#strings-are-immutable)),
which makes it safe to share, but slow to build piece by piece, and its
methods only find fixed text. The namespace `Bazzulto.Text` has the two
tools for that, which you `import`:

- `StringBuilder` builds a String from many pieces, fast;
- `Regex` finds text that follows a pattern, such as "four digits, a
  dash, two digits".

The namespace takes its name from the Text module of the Bazzulto
Standard Library, planned for BSL 1.1, which takes over the regular
expression engine that `grep` and `sed` use today.

Not implemented yet: neither class exists in the compiler today.

## StringBuilder

```bazz
var slow = ""
for word in words { slow += word }   // copies everything built so far, every time

var builder = new StringBuilder()
for word in words { builder.Append(word) }
var fast = builder.ToString()        // copies once, at the end
```

`slow += word` makes a new String each time, with a copy of every
character so far: for a thousand words, half a million copies. A
**StringBuilder** keeps its characters in a buffer that grows, so adding
to it copies only what you add. When you are done, `ToString()` makes the
String.

| Member | Signature | What it does |
|--------|-----------|--------------|
| constructor | `new StringBuilder()` | an empty StringBuilder |
| constructor | `new StringBuilder(text: String)` | one that starts with `text` |
| `Length` | `Length Int` | the number of characters so far |
| indexer | `this[index: Int]: Char`, with `get` and `set` | reads or replaces the character at `index`; throws an `IndexError` outside `0` to `Length - 1` |
| `Append` | `Append(value: Object?) StringBuilder` | adds the value's text at the end |
| `AppendLine` | `AppendLine() StringBuilder` | adds `"\n"` |
| `AppendLine` | `AppendLine(value: Object?) StringBuilder` | adds the value's text, then `"\n"` |
| `Insert` | `Insert(index: Int, value: Object?) StringBuilder` | puts the value's text before the character at `index`, or at the end when `index` is `Length`; throws an `IndexError` outside `0` to `Length` |
| `Remove` | `Remove(start: Int, count: Int) StringBuilder` | removes `count` characters from `start`; throws an `IndexError` when they are not all there, and an `ArgumentError` when `count` is negative |
| `Clear` | `Clear() StringBuilder` | removes every character |
| `ToString` | `ToString() String` | the characters, as a new String |

The value's text is what `ToString()` gives, as for `Console.Write`, and
`null` adds `null` ([chapter 3](03-types.md#object)). The positions count
characters, not bytes, as a String's do.

`Append`, `AppendLine`, `Insert`, `Remove` and `Clear` change the
StringBuilder and return it, so the calls chain: `b.Append(x).Append(y)`.

| Member | Class | Message |
|--------|-------|---------|
| the indexer, `Insert` | `IndexError` | `index <i> is outside the StringBuilder, whose length is <n>` |
| `Remove` | `IndexError` | `the range <start> to <end> is outside the StringBuilder, whose length is <n>`, where `<end>` is `start + count` |
| `Remove` | `ArgumentError` | `the count <n> is negative` |

These are mistakes in the positions, as an index outside a List is: they
are not marked `throws`.

## Regex

A **regular expression** is a small pattern language. `[0-9]+` means "one
or more digits", `colou?r` means "color or colour". A `Regex` is a
pattern read once, ready to search texts with.

```bazz
import Bazzulto.Text

var number = try new Regex("[0-9]+")
for m in number.OrThrow("bad pattern").Matches("3 apples and 12 pears") {
  Console.WriteLine(m.Value)   // 3, then 12
}
```

### The pattern language

A pattern is made of these pieces. Each one matches characters of the
text, Unicode characters, as a String counts them, not bytes.

| Piece | Matches |
|-------|---------|
| a character | itself; except `.` `^` `$` `\|` `(` `)` `[` `]` `{` `}` `*` `+` `?` `\`, which mean something |
| `\` and one of those | that character itself: `\.` is a dot, `\\` a backslash |
| `\n`, `\t`, `\r` | a line break, a tab, a carriage return |
| `.` | any character but `"\n"` |
| `\d`, `\D` | a digit, `0` to `9`; any other character |
| `\w`, `\W` | a word character: a letter of any alphabet, a digit or `_`; any other character |
| `\s`, `\S` | a blank: a space, a tab, a line break, or another character `IsWhiteSpace` accepts; any other character |
| `[abc]` | one character of the set |
| `[a-z]` | one character from `a` to `z`, by their codes |
| `[^abc]` | one character not in the set |
| `[[:alpha:]]` | one character of a class: `alpha`, `digit`, `alnum`, `upper`, `lower`, `space` |
| `^` | the start of the text, matching no character |
| `$` | the end of the text, matching no character |
| `\b`, `\B` | a place between a word character and another one; any other place |
| `(r)` | `r`, and remembers what it matched as a **group** |
| `r\|s` | `r` or `s` |
| `r*`, `r+`, `r?` | `r` zero or more times, one or more times, zero or one time |
| `r{n}`, `r{n,}`, `r{n,m}` | `r` exactly `n` times, at least `n` times, `n` to `m` times |

Inside brackets, `\` still escapes, so `[\]]` is a `]`; a `-` first or
last, `[-a]`, is a `-`; and the classes are the `Char` methods of the same
names ([chapter 13](13-the-bazzulto-namespace.md#char)): `alpha` is
`IsLetter`, `digit` `IsDigit`, `alnum` either, `upper` `IsUpper`, `lower`
`IsLower`, `space` `IsWhiteSpace`. `\d`, `\w` and `\s` follow the same
methods, so a pattern and a `Char` agree on what a letter is.

`^` and `$` are the ends of the whole text, not of each line. `$` does
not match before a `"\n"` at the end, as it does in Perl.

A repetition repeats the piece just before it: `ab*` is `a`, then any
number of `b`. Parentheses group: `(ab)*`. Each `(` starts a group,
numbered from 1 in the order of the `(` from the left; a pattern has at
most 9 groups. The counts of a repetition go up to 255.

Not in the language, for now: groups that do not capture, `(?:...)`;
named groups; lazy repetitions, `*?`; looking ahead or behind; and
back-references, `\1`. Each of them is a mistake in a pattern today, so a
later version can add them without changing what a pattern that works
now means.

### How a match is found

A search tries each position of the text, from the left, and takes the
first position where the pattern matches: the **leftmost** match. At that
position, the pattern is tried in a fixed order: a repetition first takes
as many characters as it can and gives them back one at a time only if
the rest of the pattern fails (it is **greedy**), and `r|s` tries `r`
first, and `s` only if `r` fails. The first way that works is the match.
So `a*` on `"aaab"` matches `"aaa"`, the most it can, and `cat|category`
on `"category"` matches `"cat"`, because the first branch works.

This is how Perl, .NET, Python and the BSL engine match. POSIX tools
choose the longest match instead, so `cat|category` would give
`category` there.

A group remembers what it matched in the match found. In a repetition it
remembers its last time round; a group that took no part, such as the
second one of `(a)|(b)` on `"a"`, has `null`.

A search never takes much longer than the length of the pattern times
the length of the text. Why promise it? Some engines can take years on a
pattern like `(a*)*b` and a long text of `a`s, and a program that accepts
patterns from its users can then be frozen by one. The patterns of Bazz
have no back-references, and the engine never tries the same piece of
the pattern twice at the same position of the text, so that cannot
happen.

### Members

| Member | Signature | What it does |
|--------|-----------|--------------|
| constructor | `new Regex(pattern: String) throws` | reads the pattern; throws a `FormatError` when it is not one |
| constructor | `new Regex(pattern: String, ignoreCase: Bool) throws` | the same; with `ignoreCase` true, a letter matches its capital and its small form |
| `Pattern` | `Pattern String` | the pattern, as it was given |
| `IsMatch` | `IsMatch(text: String) Bool` | whether the pattern matches somewhere in the text |
| `Match` | `Match(text: String) Match?` | the leftmost match, or `null` when there is none |
| `Matches` | `Matches(text: String) List<Match>` | every match, from left to right, none overlapping |
| `Replace` | `Replace(text: String, replacement: String) String` | the text with every match replaced by `replacement` |
| `Replace` | `Replace(text: String, f: (Match) throws => String) String` | the text with every match replaced by what `f` gives for it |
| `Split` | `Split(text: String) List<String>` | the pieces of the text between the matches |
| `Regex.Escape` | `static Escape(text: String) String` | the text with a `\` before every character that means something in a pattern, so a Regex of it matches the text itself |

`IsMatch` and `Match` look for the pattern anywhere in the text. To
match a whole text, write `^` at the start of the pattern and `$` at the
end.

`Matches`, `Replace` and `Split` go on from the end of each match. After
a match that is empty, such as the one `a*` finds before a `b`, they go
on one character later, so they always end.

In `replacement`, `$0` is the whole match, `$1` to `$9` are its groups,
written as `""` when a group took no part, and `$$` is one `$`. A `$`
followed by anything else is itself.

`Split` gives the text before the first match, then the text between each
match and the next, then the text after the last: one piece more than
there are matches. It gives `[text]` when nothing matches.

With `ignoreCase`, a letter in the pattern matches a letter of the text
when the two are equal, or when their `ToLower()` are
([chapter 13](13-the-bazzulto-namespace.md#char)). A range in brackets
matches a character when the character, its `ToLower()` or its
`ToUpper()` is in the range.

### Match

What a search found. A class of `Bazzulto.Text`; only a Regex makes one.

| Member | Signature | What it does |
|--------|-----------|--------------|
| `Value` | `Value String` | the text that matched |
| `Index` | `Index Int` | the position of its first character in the text searched |
| `Length` | `Length Int` | its number of characters |
| `Groups` | `Groups List<String?>` | the whole match at position `0`, then group 1 to the last group, each `null` when it took no part |

Shown as text, a Match is its `Value`.

### What can fail

A pattern often comes from outside the program, typed by a person or read
from a file, and a pattern with a mistake cannot be used. So the
constructor is marked `throws`, as `Int.Parse` is. A pattern you write
yourself is checked when the program runs: take what the constructor
throws with `.OrThrow(...)`, as above, to stop with a clear message if
you got it wrong. Once a Regex is built, none of its members can fail.

| Member | Class | Message |
|--------|-------|---------|
| `new Regex(pattern)` | `FormatError` | `<pattern> is not a Regex: <reason>` |

`<pattern>` is shown with its quotes, and `<reason>` is the first mistake
found, from the left:

| Reason | The mistake |
|--------|-------------|
| `a ( is not closed` | a group with no `)` |
| `a ) closes no group` | a `)` with no `(` before it |
| `a [ is not closed` | a set with no `]` |
| ``a `<c>` has nothing to repeat`` | a `*`, `+`, `?` or `{` at the start, after `(` or `\|`, or after another repetition |
| `a { is not a repetition` | a `{` not followed by a number, an optional `,` and number, and `}` |
| `{<n>,<m>} repeats more than 255 times` | a count above 255 |
| `{<n>,<m>} has its larger number first` | `m` smaller than `n` |
| `the range <a>-<b> goes backwards` | a range in brackets whose first character has the larger code |
| `[:<name>:] is not a class` | a class other than the six above |
| ``\<c> is not an escape`` | a `\` before a character that has no meaning after it |
| `a \ ends the pattern` | a `\` as the last character |
| `it has more than 9 groups` | a tenth `(` |

The reasons name `<n>`, `<m>` and the characters as they are in the
pattern: `"a{5,2}" is not a Regex: {5,2} has its larger number first`.
