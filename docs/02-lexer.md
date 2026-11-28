# The lexer

The lexer is the first station of the compiler. It reads the source text one
character at a time and groups the characters into **tokens**. A token is the
smallest piece that means something: a keyword, a name, a number, an operator.

The lexer is also called a *scanner* or *tokenizer*. They are the same thing.

## An example

```bazz
if count >= 10 { Console.WriteLine("big") }  // say it
```

becomes:

| Token          | Text      | Kind                      |
|----------------|-----------|---------------------------|
| 1              | `if`      | `Keyword(If)`             |
| 2              | `count`   | `Identifier`              |
| 3              | `>=`      | `GreaterEqual`            |
| 4              | `10`      | `Integer`                 |
| 5              | `{`       | `LeftBrace`               |
| 6              | `Console` | `Identifier`              |
| 7              | `.`       | `Dot`                     |
| 8              | `WriteLine` | `Identifier`            |
| 9              | `(`       | `LeftParen`               |
| 10             | `"`       | `StringStart`             |
| 11             | `big`     | `StringText`              |
| 12             | `"`       | `StringEnd`               |
| 13             | `)`       | `RightParen`              |
| 14             | `}`       | `RightBrace`              |
| 15             |           | `Semicolon` (automatic)   |
| 16             |           | `EndOfFile`               |

Notice what is gone: the spaces and the `// say it` comment. The parser never
sees them.

## What a token holds

In Bazz a token is just two things (see `crates/bazz-syntax/src/token.rs`):

- its **kind**: `Identifier`, `Integer`, `Keyword(If)`...
- its **span**: where it is in the file, as a start and end byte offset.

It does not copy its text. When a later stage needs the name `count`, it
reads the source between the span's start and end. This keeps tokens tiny,
and the span is also exactly what a diagnostic needs to point at the code.

## How the lexer reads: one character at a time

The lexer is a loop. It looks at the current character and decides what kind
of token starts there:

| The character is...         | So the token is...                          |
|-----------------------------|---------------------------------------------|
| a space, tab or newline     | nothing: skip it (but remember the newline) |
| `/` followed by `/` or `*`  | a comment: skip to its end                  |
| a letter or `_`             | a name or a keyword                         |
| a digit                     | a number                                    |
| `"`                         | a string                                    |
| `(`, `+`, `=` and so on     | punctuation or an operator                  |
| anything else               | an error (E0001)                            |

```mermaid
flowchart TD
    start(["look at the current character"]) --> end_q{"end of file?"}
    end_q -->|yes| eof["emit EndOfFile, then insert automatic semicolons"]
    end_q -->|no| kind{"what is it?"}
    kind -->|space or newline| skip["skip it"]
    kind -->|"// or /*"| comment["skip the comment"]
    kind -->|"letter or _"| name["read a name, then check the keyword table"]
    kind -->|digit| number["read a number"]
    kind -->|'"'| string["read a string, switching modes for interpolation"]
    kind -->|"( + = ..."| punct["read the longest operator"]
    kind -->|anything else| error["report E0001, skip the character"]
    skip --> start
    comment --> start
    name --> emit["emit the token with its span"]
    number --> emit
    string --> emit
    punct --> emit
    error --> start
    emit --> start
```

Then it keeps reading while the characters still belong to that token: a
name continues while there are letters, digits or `_`. When it stops, the
token is finished, and the loop starts again on the next character.

### The longest match wins

Some tokens start the same way: `=`, `==` and `=>`; `.` and `..`; `>` and
`>=`. The lexer always takes the **longest** token it can. When it sees `=`,
it peeks at the next character: if that is another `=`, the token is `==`.
This rule is called **maximal munch**. It is why `a>=b` means "a greater than
or equal to b", and not "a greater than", then "= b".

### Keywords are names first

`if`, `class` and `return` look exactly like names. The lexer reads the whole
word as if it were a name, then checks a table of keywords
(`Keyword::from_identifier`). If the word is there, the token becomes a
keyword. That is why `iffy` is a name: the lexer reads all five letters
before it checks, so it never stops at `if`.

Some words, like `as` and `where`, are **contextual keywords**: they are only
special in one place. The lexer emits them as plain names, and the parser
decides.

## When the lexer finds a mistake

The lexer must not stop at the first error. If it did, a single typo at the
top of a file would hide every other mistake below it. So it reports the
problem and **recovers**: it skips the bad character and carries on. This is
called **error recovery**, and every stage of the compiler does it.

The lexer reports these errors (all listed in [STYLE.md](../STYLE.md)):

- **E0001** a character that cannot start any token, like `#` or `@`.
- **E0002** a string that is not closed on its line.
- **E0003** an unknown escape inside a string, like `"\q"`.
- **E0004** a `/* */` comment that never closes.
- **E0005** an empty or unclosed interpolation, like `"{}"`.
- **E0006** a non-ASCII letter in a name, like `año`.
- **E0007** a malformed number, like `0x` or `1000_`.

## Strings are the hard part

A Bazz string can contain code: `"total: {price * 2}"`. Inside the braces,
the lexer has to go back to lexing normal tokens (`price`, `*`, `2`), and
then return to string text after the closing `}`.

So the lexer has **modes**. It keeps a small stack: "I am reading normal
code", "I am inside a string", "I am inside an interpolation, two braces
deep".

```mermaid
stateDiagram-v2
    Code: normal code
    Text: inside a string
    Interp: inside an interpolation
    [*] --> Code
    Code --> Text: "
    Text --> Code: closing "
    Text --> Interp: {
    Interp --> Text: matching }
    Interp --> Text: " starts a nested string
```

The string above becomes:

```text
StringStart  StringText("total: ")  InterpolationStart
Identifier(price)  Star  Integer(2)
InterpolationEnd  StringEnd
```

Because the code inside the braces is lexed as real tokens, a mistake inside
an interpolation points at the exact character. That is why Bazz uses
separate tokens instead of keeping the whole string as one token.

## Automatic semicolons

In Bazz you do not write `;` at the end of a line. The lexer adds them for
you. After it has read the whole file, it looks at every line break. If the
token just before the line break can end a statement (a name, a number, a
closing `)`, `]` or `}`, the end of a string, `>` or `?` at the end of a type,
or `return`, `break`, `continue`, `true`, `false`, `null`, `this`), it
inserts a `Semicolon` token marked `automatic`. The end of the file counts as
a line break too.

Two exceptions let an expression continue on the next line:

- No semicolon if the next line starts with `.`, `)`, `]`, `else` or a binary
  operator such as `&&` or `+`.
- No semicolon inside `( )` or `[ ]`. To know where it is, the lexer keeps a
  stack of the brackets that are open. A `{ }` inside parentheses (the body of
  a lambda) gets semicolons again, because the top of the stack is `{`.

```bazz
var loud = words
  .Filter(w => w.Length > 4)    // the line starts with '.': no semicolon above
  .Map(w => w.Upper())
```

Go does exactly this. The parser then only ever sees `;`, whether you typed
it or not.

## How it is built

The lexer is built in steps. Each step ends with tests:

1. Spaces, comments, names, keywords, numbers and punctuation.
2. Strings and interpolation.
3. Automatic semicolons.

The rules it implements are in [spec chapter 2](../spec/02-lexical-structure.md).
