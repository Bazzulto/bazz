# 2. Lexical structure

Before the compiler can understand `var year = 2026`, it cuts the text into
**tokens**: the smallest pieces that mean something. That line has four:
the keyword `var`, the name `year`, the operator `=` and the number `2026`.
The part of the compiler that does this is the **lexer**. This chapter is
the lexer's contract.

Source files are UTF-8 text with the extension `.bazz`.

## Whitespace and comments

Spaces, tabs and carriage returns only separate tokens. Newlines matter: they
can end a statement (see [automatic semicolons](#automatic-semicolons)).

There are two kinds of comment:

```bazz
// A line comment runs to the end of the line.

/* A block comment can span
   several lines. */
```

Block comments do not nest. A `/*` without its `*/` is error E0004. A block
comment that contains a newline counts as a newline for automatic semicolons.

### Doc comments

```bazz
/// Divides one number by another.
///
/// - Parameter a: the number to divide
/// - Parameter b: what to divide it by; never zero
/// - Returns: the quotient, rounded toward zero
/// - Throws DivideByZeroError: when `b` is zero
///
/// Remarks: use `DivideFloat` to keep the fraction.
///
/// Example:
/// ```bazz
/// var q = Divide(7, 2)   // 3
/// ```
function Divide(a: Int, b: Int) Int {
  return a / b
}
```

A line comment with exactly three slashes, `///`, is a **doc comment**: the
documentation of the declaration right below it. Why in the code, and not
in a separate file? Because then the explanation changes with the code, in
the same edit, and a tool can show it wherever the declaration is used.
The compiler reads them and keeps them with their declarations, and
`bazz doc` turns them into pages, [below](#pages-from-doc-comments).

The text is Markdown. A few lines start sections:

| Line | Section |
|------|---------|
| `- Parameter name: text` | what one parameter means |
| `- Returns: text` | what the result means |
| `- Throws ErrorClass: text` | an exception it can throw, and when; one line per class |
| `- Deprecated version: text` | the declaration is deprecated: every use is warning W0013, with `text` as its help ([chapter 19](19-stability.md#deprecation)) |
| `Remarks: text` | a paragraph of details |
| `Example: text` | a paragraph with an example, usually a code block |

Everything before the first section is the summary. A line that starts no
section continues the one above it, so a long parameter description can
go on over several lines.

The lines of a doc comment follow each other, and the last one sits on the
line right before the declaration, or before its modifiers. A doc comment
documents a class, a struct, an interface, an enum, a value of an enum, a
function, a method, a field, a property, an indexer, a constructor or a
constant. Anywhere else (before a statement, at the end of a file, or with
a blank line between it and the declaration) it documents nothing, and
that is warning W0010:

```text
warning[W0010]: this doc comment documents nothing
 --> main.bazz:1:1
  |
1 | /// Adds two numbers.
  | ^^^^^^^^^^^^^^^^^^^^^ no declaration follows it
  |
  = help: put it right before a declaration, or write `//` for an ordinary comment
```

Four slashes or more, `////`, make an ordinary comment, as in C#.

### Pages from doc comments

```text
bazz doc shapes/ --out site/reference
bazz doc --library --out site/reference
bazz doc --check shapes/
```

`bazz doc` writes one Markdown page per type of a program: its doc
comment, its declaration, and a section for each kind of member
(constructors, constants, fields, properties, indexers, methods, and the
values of an enum), each with its signature, its parameters, what it
returns, what it throws, its remarks and its example. Each namespace gets
an index page that lists its types and holds its functions and
constants. `--library` documents the standard library, which is declared
the same way ([chapter 13](13-the-bazzulto-namespace.md#how-the-library-is-declared)).

A page documents what code outside its file can use: every declaration
but the private ones. A class member is private unless it says otherwise
([chapter 11](11-namespaces-and-visibility.md)), so a member gets a section
when it is marked `public`, `protected` or `internal`.

The pages go under the folder given with `--out`, one folder per
namespace, in lowercase: the page of `Shapes.Circle` is
`shapes/circle.md`, and the index of `Shapes` is `shapes/index.md`. A type
of `main.bazz`, in the global namespace, has its page at the top. Each page
starts with a block of YAML, the front matter that site generators such as
Astro Starlight read:

```text
---
title: "Circle"
description: "A circle, given by its radius."
sidebar:
  label: "Circle"
---
```

The description is the first sentence of the summary. A type named on a
page links to that type's page, with a relative link such as
`./ishape.md`. The pages are the same every time for the same code, so
you can keep them in a repository and compare them.

An example that does not compile teaches something false. `bazz doc
--check` compiles every ` ```bazz ` block of the doc comments instead of
writing pages, and fails if one does not compile. A block is compiled as a
`main.bazz` of its own, next to the other files of the program, so it can
`import` the program's namespaces; it cannot reach the program's own
`main.bazz`. The library's examples are checked this way by the tests of
`bazz` itself.

## Names

A name (an identifier) starts with a letter or `_`, followed by letters,
digits or `_`: `year`, `Circle`, `_`, `MAX_SIZE`, `port2`.

Names are ASCII only. A letter is `A` to `Z` or `a` to `z`, and a digit is
`0` to `9`. Why? Two names that look the same on screen should always be the
same name. With Unicode, `é` can be one character or two (`e` plus an
accent), and Latin `a` and Cyrillic `а` look identical. ASCII rules that out,
and every keyboard can type every name.

A non-ASCII letter in a name, such as `año`, is error E0006:

```text
error[E0006]: the name `año` contains `ñ`, which is not an ASCII letter
 --> main.bazz:1:6
  |
1 | var año = 2026
  |      ^ names use only A-Z, a-z, 0-9 and _
  |
  = help: spell it with ASCII letters, for example `ano`, or choose another name
```

Strings and comments may hold any UTF-8 text: `Console.WriteLine("año")` is fine.

The name `_` is special: assigning to it throws the value away on purpose.
See [chapter 9](09-errors.md#discarding-an-error-on-purpose).

## Naming

Bazz names things the way C# does. Why? One look at a name tells you what
kind of thing it is: `Area()` is a method you call, `radius` is a value you
hold. And because the built-in library follows the same rule, your code and
the library read as one.

**PascalCase**, every word capitalized (`Circle`, `ParsePort`), for:

- classes, structs and enums: `Shape`, `Point`, `Color`;
- the values of an enum: `Color.Red`;
- functions and methods: `Divide`, `Area`, `Describe`;
- properties, yours and the library's: `Name`, `.Length`, `.Message`,
  `typeof(x).Name`;
- the types and functions of the library: `Console.WriteLine`,
  `Int.Parse`, `Debug.Assert`, `Error`, `IndexError`;
- every segment of a namespace: `MyApp.Shapes`.

**I and PascalCase** for interfaces, as in C#: an `I`, then a PascalCase
name: `IDescribable`, `IComparable<T>`, `IEnumerable<T>`. Why the extra
letter? A type name alone then tells you whether it is a promise
(`IShape`) or a class you can create (`Shape`), and a class and the
interface it implements can share a word without sharing a name.

**camelCase**, the first word lowercase (`radius`, `oddSquares`), for:

- local variables: `total`, `oddSquares`;
- parameters: `text`, `port`;
- fields: `radius`, `label`, except `static readonly` ones (below);
- the fields of anonymous objects: `new { name = "Ana", age = 30 }`.

**UPPER_CASE**, capital letters with `_` between words, for constants:
`const MAX_SIZE = 10`, `public const PI = 3.14159`, and for `static
readonly` fields, which are fixed values too:
`public static readonly DEFAULT_PATH: String`. A `readonly` field that is
not `static` belongs to one object and stays camelCase. A constant stands out
from the variables around it, so you know at a glance that it never changes.

Type parameters are types, so they use PascalCase too: `T`, `TKey`.

**Acronyms** follow C#. An acronym of three letters or more is written as
a word: `HttpServer`, `XmlParser`, `parseHttp`. A two-letter acronym stays
in capitals: `IOStream`, `UIView`, except at the start of a camelCase
name, which is all lowercase: `ioStream`. So `HTTPServer` and `MAX` as a
function name break the rule; `ID` and `Id` both follow it.

```bazz
class Circle : Shape {
  readonly radius: Float                   // field: camelCase

  public override function Area() Float {   // method: PascalCase
    return 3.14159 * radius * radius
  }
}

var shapes = [new Circle(1.5)]                      // local variable: camelCase
Console.WriteLine(shapes.Map(s => s.Area()).Sum())  // built-ins and methods: PascalCase
```

A name that breaks this rule is warning W0006. The program still runs, but
the warning tells you the name to use instead:

```text
warning[W0006]: the function `parse_port` does not follow the naming rule
 --> main.bazz:1:10
  |
1 | function parse_port(text: String) Int throws {
  |          ^^^^^^^^^^ functions use PascalCase
  |
  = help: rename it to `ParsePort`
```

An interface without its `I` gets the same warning:

```text
warning[W0006]: the interface `IDescribable` does not follow the naming rule
 --> main.bazz:1:11
  |
1 | interface IDescribable {
  |           ^^^^^^^^^^^ interfaces are `I` followed by a PascalCase name
  |
  = help: rename it to `IDescribable`
```

## Keywords

These words are reserved. You cannot use them as names:

```text
abstract  base      break     catch     class     const     continue
defer     else      enum      false     finally   for       function
if        import    in        interface internal  namespace new
null      override  private   protected public    readonly  return
static    struct    switch    this      throw     throws    true
try       typeof    var       while
```

Eight more words are **contextual keywords**: `as` (in `import A.B as C`),
`where` (in a generic constraint, `where T : IComparable<T>`, see
[chapter 7](07-generics.md)), `dynamic` (in `new dynamic {}`), `params`
(before the last parameter, [chapter 4](04-declarations.md)), `get`
and `set` (the accessors of a property, [chapter 6](06-classes.md)), `is`
(after a value, `shape is Circle c`) and `when` (the guard of a `switch`
arm), both in [chapter 5](05-statements-and-expressions.md#type-patterns). They
only mean something in that one place, so you can still use them as names
elsewhere. Inside a `set`, `value` is the value being assigned: it is a
parameter the compiler declares for you, not a keyword.

## Numbers

```bazz
var year = 2026          // Int
var pi = 3.14159         // Float
var mask = 0xFF          // Int, written in hexadecimal: 255
var flags = 0b1010       // Int, written in binary: 10
var big = 1_000_000      // Int: the _ only helps you read it
```

An integer is written in one of three bases:

| Form | Base | Digits | Example |
|------|------|--------|---------|
| plain | 10 | `0`-`9` | `2026` |
| `0x` | 16 | `0`-`9`, `a`-`f`, `A`-`F` | `0xFF` |
| `0b` | 2 | `0`, `1` | `0b1010` |

An underscore `_` groups digits so a long number is easier to read:
`1_000_000`, `0xFF_FF`. It does not change the value. As in C#, it may
appear anywhere after the prefix and between digits, even several in a row:
`1__000`, `0x_FF` and `0b_1010` are all valid. It may not end a number
(`1000_`) or split the prefix (`0_x10`).

A prefix with no digits (`0x`), a digit that does not belong to the base
(`0b2`), or a misplaced `_` is error E0007.

An integer literal must fit in `Int`, a 64-bit signed integer
([chapter 3](03-types.md#int)). The largest is `9223372036854775807`, in
any base: `0x7FFF_FFFF_FFFF_FFFF`. The one exception is a literal used
where a `UInt64` is expected ([chapter 3](03-types.md#sized-numbers)):
there it may go up to the largest UInt64, `18446744073709551615`. A
literal above the largest Int anywhere else, in any base, is error E0008:

```text
error[E0008]: `9223372036854775808` is too large for an Int
 --> main.bazz:1:11
  |
1 | var big = 9223372036854775808
  |           ^^^^^^^^^^^^^^^^^^^ the largest Int is 9223372036854775807
  |
  = help: use a smaller number, or declare a UInt64 for a larger one: `var n: UInt64 = ...`
```

A literal above the largest UInt64 fits no integer type at all, so it is
error E0008 wherever it is:

```text
error[E0008]: `99999999999999999999999` is too large for any integer type
 --> main.bazz:1:17
  |
1 | var n: UInt64 = 99999999999999999999999
  |                 ^^^^^^^^^^^^^^^^^^^^^^^ the largest integer, a UInt64, is 18446744073709551615
  |
  = help: use a smaller number; for a value this large, use a Float
```

There is one special case. The smallest Int, `-9223372036854775808`, is one
further from zero than the largest, so `9223372036854775808` on its own does
not fit. Written right after a unary minus, as `-9223372036854775808`, it is
accepted and means the smallest Int.

The special case is narrow on purpose:

- **Decimal only.** `-0x8000_0000_0000_0000` is error E0008, because
  `0x8000_0000_0000_0000` on its own is too large. Write the smallest Int
  in decimal.
- **The minus must apply to the literal alone.** Postfix operators bind
  tighter than a unary minus ([chapter 5](05-statements-and-expressions.md#operators)),
  so `-9223372036854775808.ToString()` means
  `-(9223372036854775808.ToString())`. There the literal stands alone, and
  it is error E0008. Put the parentheses where you mean them:
  `(-9223372036854775808).ToString()`.

A decimal integer is a run of decimal digits. A float has digits on both sides of
the dot: `3.5` is a float, but `3.` and `.5` are not. This is what keeps
`0..3` a range: the dot after `0` is not followed by a digit, so `0` stays an
integer and `..` is the range operator.

A float is always written in base 10. A minus sign is not part of the
number: `-1` is the operator `-` applied to `1`.

## Characters

```bazz
var initial = 'A'
var newline = '\n'
var quote = '\''
```

A **character literal** is one character between single quotes. Its type
is `Char` ([chapter 3](03-types.md#char)). It takes the escape sequences
of a string, plus `\'` for a single quote, which would otherwise end it.
There is no interpolation in a character: `'{'` is just a brace.

A character literal holds exactly one character, so `''` and `'Ana'` are
error E0064, and so is a `'` with no closing one on its line:

```text
error[E0064]: `'Ana'` holds 3 characters, but a Char holds one
 --> main.bazz:1:15
  |
1 | var initial = 'Ana'
  |               ^^^^^ single quotes make one Char
  |
  = help: for text, use double quotes: "Ana"
```

"One character" is one Unicode scalar value: `'ñ'` and `'λ'` are one
character each, and so is `'\n'`.

## Strings

```bazz
var name = "Bazzulto"
Console.WriteLine("Hello from {name}!")     // Hello from Bazzulto!
Console.WriteLine("year + 1 = {year + 1}")  // year + 1 = 2027
```

A string is text between double quotes. It must end on the same line it
starts: Bazz has no multi-line strings. A string that reaches the end of the
line is error E0002. Use `\n` for a line break inside a string.

### Escape sequences

| Write | To get |
|-------|--------|
| `\n`  | a newline |
| `\t`  | a tab |
| `\"`  | a double quote |
| `\\`  | a backslash |
| `\{`  | a literal `{` |
| `\}`  | a literal `}` |

Any other backslash sequence is error E0003. `\'` belongs to
[characters](#characters): a string needs no escape for a single quote.

### String interpolation

Inside a string, `{` starts an **interpolation**: an expression whose value
is turned into text and put in its place. The interpolation ends at the
matching `}`. Braces inside it are counted, and it may contain strings of its
own:

```bazz
Console.WriteLine("evens: {nums.Filter(n => n % 2 == 0)}")
Console.WriteLine("{ana.name} is now {ana.age}")
```

An interpolation must close on the same line, and it cannot be empty.
Both are error E0005. To write a literal brace, escape it: `"\{"`.

## Operators and punctuation

```text
+  -  *  /  %          arithmetic
== != < <= > >=        comparison
&& || !                logic
=  += -= *= /=         assignment
=>                     lambda arrow, switch arm, expression body
..                     half-open range
.  ,  :  ;             member access, separator, type annotation, statement end
( ) [ ] { }            brackets
```

The lexer always takes the longest operator it can: `==` is one token, not
two `=`. This is called **maximal munch**, and it holds everywhere, even
right after type arguments. As in C#, `var xs: List<Int>=x` is read as
`List<Int` followed by the operator `>=`, so the `<` has nothing to close it
and the line is error E0050. Write a space: `var xs: List<Int> = x`.

Any other character outside a string or comment is error E0001.

## Automatic semicolons

You almost never type `;`. Like Go, the lexer inserts it for you. Here is
why: Bazz uses newlines to end statements, but the parser should not have to
think about newlines. So the lexer turns the right newlines into `;`, and the
parser only ever sees semicolons.

**The rule.** At a newline, the lexer inserts `;` if the last token on the
line can end a statement. These tokens can:

- a name, a number, a character or a string;
- the keywords `return`, `break`, `continue`, `true`, `false`, `null`, `this`,
  `throw` and `throws` (`throw` alone throws again what a `catch` caught,
  and `throws` can end a signature);
- a closing `)`, `]` or `}`;
- `>` or `?`, because a type can end a line: `var xs: List<Int>`,
  `var name: String?`.

The end of the file counts as a newline, so the last line gets its `;` even
when the file does not end with a line break.

**The exceptions.** No `;` is inserted when the next line starts with `.`,
`)`, `]`, `else`, `catch`, `finally`, or a binary operator
(`+ - * / % == != < <= > >= && || ..`).
And no `;` is ever inserted inside `( )` or `[ ]`, where a line break is only
layout; a `{ }` block inside them, such as the body of a lambda, gets its
semicolons again. That is what lets a chain, an `else`, a `catch`, a long condition or a
long argument list continue on the next line:

```bazz
var oddSquares = nums
  .Filter(n => n % 2 == 1)    // the line starts with '.', so it continues
  .Map(n => n * n)
  .Sum()

if err != null {
  Console.WriteLine("failed")
}
else {                        // 'else' on its own line is fine
  Console.WriteLine("ok")
}
```

```bazz
var ok = width > 10
  && height > 10              // the line starts with '&&', so it continues

var total = Sum(first,
                second)      // inside ( ), a line break is only layout
```

Because `>` can end a line, a comparison cannot be split right after `>`:
`var ok = a >` followed by `b` on the next line gets a `;` after `>`. Break the
line before the operator, or put the comparison in parentheses.

A line that ends with an operator or a comma also continues, because those
tokens cannot end a statement:

```bazz
var total = first +
  second
```

You may still write `;` to put two statements on one line:
`var a = 1; var b = 2`.

A `;` with no statement before it is ignored, wherever a statement or a
declaration could start. So `;;`, or a `;` typed out of habit at the end of
a line, does no harm.

When an automatic semicolon is where the parser did not expect one, the
error calls it "end of line", not `';'`, because that is what you see.
