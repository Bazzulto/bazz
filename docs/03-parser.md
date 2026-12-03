# The parser

The lexer gave you a flat list of tokens. The **parser** finds the structure
in that list: which tokens belong together, what is inside what, and in
which order things happen. It builds a **syntax tree**.

Take this line from `tests/golden/04-errors-as-values.bazz`:

```bazz
var q, err = Divide(10, 2)
```

The lexer gives twelve tokens: `var`, `q`, `,`, `err`, `=`, `Divide`,
`(`, `10`, `,`, `2`, `)`, and the automatic `;`. The parser sees one statement:
a `var` that declares two names and takes their values from a call.

```mermaid
flowchart TD
    var["Var"] -->|names| q["q"]
    var -->|names| err["err"]
    var -->|value| call["Call"]
    call -->|callee| divide["Name: Divide"]
    call -->|argument| ten["Integer: 10"]
    call -->|argument| two["Integer: 2"]
```

This tree is the **AST**, the *abstract* syntax tree. Abstract, because it
keeps only the meaning: the commas, the `=`, the parentheses of the call and
the `;` helped you write the line, and they are gone. What is left is plain
data that the next stage, the checker, can walk.

The types of the tree are in `crates/bazz-syntax/src/ast.rs`. The parser's
entry point is `parse(source) -> (File, Vec<Diagnostic>)`, in
`crates/bazz-syntax/src/parser.rs`. The parser is one `Parser` struct whose
methods are spread over several files, one per part of the grammar, so each
file reads in one sitting:

| File | What it reads |
|------|---------------|
| `parser.rs` | `parse`, the `Parser` struct, looking at tokens, reporting, recovering |
| `parser/declarations.rs` | the file, classes, interfaces, functions, constants, generics |
| `parser/modifiers.rs` | `public`, `static`, `readonly`..., and which declaration takes which |
| `parser/statements.rs` | `var`, `if`, loops, `defer`, `throw`, `try`, `import`, assignments, blocks |
| `parser/expressions.rs` | operators (Pratt parsing), calls, lambdas, `new` |
| `parser/literals.rs` | numbers and strings |
| `parser/types.rs` | `Int`, `List<T>`, `T?`, tuples, function types |

## What a node holds

Every node of the tree is a small struct: what it is, its parts, and its
**span** (where it is in the file). An expression, for example, is an
`Expression { kind, span }`, and its `kind` says which expression it is:
`Integer(10)`, `Name`, `Call { callee, arguments, .. }` and so on.

Like a token, a node does not copy names. The name `Divide` is stored as its
span; `span.text(source)` gives the text back when someone needs it. The one
exception is the text of a string literal: `"a\tb"` has an escape, so its
text differs from the source, and the parser decodes it once.

## A tree you can read

A tree printed field by field is dozens of lines. For tests and debugging,
`ast::dump` prints it as an **S-expression**, the notation of Lisp: every
node is `(what its-parts...)`.

```text
(var (q err) (call Divide 10 2))
```

You will see this notation in the rest of this page and in every parser
test. `(+ a (* b c))` means "add `a` to the product of `b` and `c`".

## The grammar, and one function per rule

A **grammar** is the set of rules that says how a language is built. The
spec states them in words and examples; written compactly, the rule for a
`while` loop is:

```text
while = "while" expression block
block = "{" { statement } "}"
```

Read it as: a `while` is the keyword `while`, then an expression, then a
block. A block is `{`, any number of statements (that is what `{ }` means
in the rule), then `}`.

The Bazz parser is a **recursive descent** parser. That sounds hard, but it
is the simplest kind there is: **one function per rule**, and a rule that
mentions another rule calls that rule's function. Here is the `while` rule
as code, slightly simplified from `Parser::statement`:

```rust
TokenKind::Keyword(Keyword::While) => {
    self.advance();                   // "while"
    let condition = self.expression(); // expression
    let body = self.block();           // block
    StatementKind::While { condition, body }
}
```

And `block` calls `statement` for each statement, which may be another
`while`, which calls `block` again. The functions call each other as deep
as the code is nested; that is the "recursive" in the name. The "descent" is
because it starts at the top rule (a whole file) and goes down to the
smallest ones (a number, a name).

Each function looks at the current token to decide what to do. Looking at a
token without consuming it is called **lookahead**. Most decisions need one
token: `if` starts an if-statement, `(` after an expression starts a call.
A few need more, and this page shows them below.

The parser reads a file like this:

```mermaid
flowchart TD
    file["file"] --> item["item"]
    item --> class["class"]
    item --> function["function"]
    item --> statement["statement"]
    class --> member["member: field, method, constructor, const"]
    member --> function
    function --> block["block"]
    statement --> block
    block --> statement
    statement --> expression["expression"]
    expression --> type["type"]
    function --> type
```

## Expressions: precedence and associativity

Statements are easy, because each one starts with a keyword that says what
it is. Expressions are harder. Look at:

```bazz
a + b * c - d
```

Which operation happens first? You know the answer from school: `*` before
`+` and `-`. That is **precedence**: some operators bind tighter than
others. Then `+` and `-` have the same precedence, and they go from left to
right: `(a + b * c) - d`. That is **associativity**: which side groups first
when two operators have the same precedence. `+`, `-`, `*`, `/`, `%`, `&&`
and `||` are **left-associative**: `a - b - c` is `(a - b) - c`.

Bazz's precedence levels, from spec chapter 5, loosest first:

| Level | Operators | Associativity |
|-------|-----------|---------------|
| 0 | `try` (prefix) | starts a whole expression |
| 1 | `\|\|` | left |
| 2 | `&&` | left |
| 3 | `==` `!=` | none: they do not chain |
| 4 | `<` `<=` `>` `>=` | none: they do not chain |
| 5 | `..` | none: it does not chain |
| 6 | `+` `-` | left |
| 7 | `*` `/` `%` | left |
| prefix | `-` `!` `typeof` | |
| postfix | `.m` `(args)` `[i]` | |

"Does not chain" means `a < b < c` is reported as a mistake, instead of
quietly meaning `(a < b) < c`, which compares a Bool with `c`. The help
line suggests `a < b && b < c`, built from the code as written. Spec
chapter 5 states the rule, with a chaining column in its operator table.

`try` sits below every level (spec chapter 9). `expression`, the entry
point, checks for it before it calls `binary`: after `try` comes a whole
expression again, so `try a / b` is `(try (/ a b))`. An operand inside
`binary` is read with `unary`, which does not know `try`, so `1 + try f()`
is "expected an expression, found `try`", with a help line that says to
write `(try f())`. Hiding which part of an operation is caught would be
easy to misread, so the grammar does not allow it.

A statement that starts with `try` is one of two things, and the token
after it decides: `try {` starts a `try` statement, with its `catch` and
`finally` blocks; anything else is an expression statement, such as
`try Save()`, which the checker then reports as a discarded Error (E0012).

### Why not one function per level?

You could write precedence with recursive descent alone: a function for
`||` that calls a function for `&&`, which calls one for `==`, and so on,
seven functions deep. It works, but the seven functions are the same loop
with a different operator list, and every new level means a new function.

**Pratt parsing**, also called **precedence climbing**, writes that loop
once. Each operator gets a number, its *binding power*: the level from the
table. One function, `binary(minimum)`, reads an operand, then keeps joining
operators whose level is at least `minimum`. For the operand on the right of
an operator at level L, it calls itself with `minimum = L + 1`, so that
operand only takes operators that bind tighter.

```rust
fn binary(&mut self, minimum: u8) -> Expression {
    let mut left = self.unary();
    while let Some((operator, level)) = binary_operator(self.peek_kind()) {
        if level < minimum {
            break;
        }
        self.advance();
        let right = self.binary(level + 1);
        left = Binary { operator, left, right };
    }
    left
}
```

That is the whole idea. The real one in `parser/expressions.rs` adds spans
and the "does not chain" check.

### A worked example: `a + b * c - d`

The parser calls `binary(1)`, which accepts every operator. Follow it:

| Step | Call | Sees | Does |
|------|------|------|------|
| 1 | `binary(1)` | `a` | reads `a` as the left operand |
| 2 | `binary(1)` | `+`, level 6 | 6 ≥ 1, so take it; read the right side with `binary(7)` |
| 3 | `binary(7)` | `b` | reads `b` |
| 4 | `binary(7)` | `*`, level 7 | 7 ≥ 7, so take it; read the right side with `binary(8)` |
| 5 | `binary(8)` | `c`, then `-` | reads `c`; `-` is level 6 < 8, stop, return `c` |
| 6 | `binary(7)` | `-`, level 6 | builds `b * c`; 6 < 7, stop, return `b * c` |
| 7 | `binary(1)` | `-`, level 6 | builds `a + (b * c)`; 6 ≥ 1, take `-`; right side `binary(7)` |
| 8 | `binary(7)` | `d`, end of line | reads `d`, nothing more, return `d` |
| 9 | `binary(1)` | end of line | builds `(a + (b * c)) - d`, done |

Steps 2 to 6 are precedence: the `*` was taken by the inner call, so it
ended up deeper in the tree. Step 7 is associativity: the `-` was taken by
the outer loop, after `+` had already been joined, so `+` groups first.

```mermaid
flowchart TD
    minus["Binary: -"] --> plus["Binary: +"]
    minus --> d["Name: d"]
    plus --> a["Name: a"]
    plus --> times["Binary: *"]
    times --> b["Name: b"]
    times --> c["Name: c"]
```

In dump form: `(- (+ a (* b c)) d)`. The deeper a node, the earlier it is
computed.

### Prefix and postfix operators

`binary` reads its operands with `unary`. If the token is `-`, `!` or
`typeof`, `unary` reads the operator and calls itself for the operand, so
`- -x` works. Otherwise it reads a **primary** (a name, a number, a string,
`(...)`, `[...]`, `new ...`, a lambda) and hands it to `postfix`.

`postfix` is a loop: as long as the next token is `.`, `(` or `[`, it wraps
what it has in a member access, a call or an index. That is why
`shapes.Map(f).Sum()` reads left to right, and why postfix binds tightest:
`-a.b` is `-(a.b)`.

One prefix operator has a twist. Spec chapter 8 says `typeof(p).Name` reads
the `Name` of the type of `p`. So when `(` comes right after `typeof`, the
parentheses belong to `typeof`, and the postfix loop runs on the result:
`typeof(p).Name` is `(. (typeof p) Name)`, while `typeof p.Name` is
`(typeof (. p Name))`.

### Lambdas need more lookahead

`(a, b) => a + b` is a lambda, but `(a, b)` alone is a tuple. Both start
with `(`, and only the token after the matching `)` tells them apart. So
when the parser meets `(`, it looks ahead, counting parentheses, to the
matching `)`, and checks whether `=>` follows (`starts_lambda`). A single
name before `=>`, as in `n => n * 2`, needs only one token of lookahead.

A lambda may also write its return type between the `)` and the `=>`:
`(a: Int) Int => a * 2`. So when a type could start after the `)`,
`starts_lambda` reads one and checks for `=>` after it, then puts the
parser back where it was. Nothing else in an expression has `=>` after a
`)`, so `(f)(x)` still reads as a call: `(x)` reads as a type, but no `=>`
follows.

One detail keeps this from going wrong. In a type, `(Int, Error) => R` is
a function type, so a return type read the usual way would swallow the
lambda's own `=>`. The return type of a lambda is therefore read with
`lambda_result`, which never takes a `=>` at the top level: the first `=>`
always starts the body. A lambda that returns a function puts its return
type in parentheses, `() ((Int) => Int) => ...`, which works because
parentheses around one type only group it.

`throws` may stand between the result and the `=>`, as on a function:
`(p: String) String throws => Read(p)`, or right after the `)`, `(p:
String) throws => Read(p)`. `starts_lambda` steps over it too. In a type,
`throws` before the `=>` makes a throwing function type, `(String) throws
=> Int`; `lambda_result` never reads it, so the `throws` of a lambda stays
the lambda's. Putting `throws` before the `=>` of a type, and after the
result of a function, is what keeps the two apart: in `function F() (Int)
=> Int throws`, `F` throws; in `function F() (Int) throws => Int`, `F`
returns a function that throws.

## Spans flow from tokens into nodes

Every node has a span, built from the spans of its tokens. The parser
remembers where a node starts, reads its parts, then stretches the span to
the end of the last token it read (`span_from`). For a binary expression it
joins the spans of both operands with `Span::merge`, which gives the
smallest span that covers both:

```text
var total = price * 2 + Tax(price)
            ^^^^^^^^^                 left operand of +
                        ^^^^^^^^^^    right operand of +
            ^^^^^^^^^^^^^^^^^^^^^^    their merge: the whole expression
```

This is what lets the checker underline exactly `try Divide(10, 0)` in E0012,
or exactly the `null` in E0030, long after the tokens are gone.

## Strings with interpolation

The lexer already cut `"year + 1 = {year + 1}"` into tokens:

```text
StringStart  StringText("year + 1 = ")  InterpolationStart
Identifier(year)  Plus  Integer(1)
InterpolationEnd  StringEnd
```

So the parser's job is small: it collects the parts in order. Text becomes a
`StringPart::Text` with its escapes decoded (`\n` becomes a real newline),
and each `InterpolationStart ... InterpolationEnd` becomes a
`StringPart::Interpolation` holding an ordinary expression, parsed by the
ordinary `expression` function:

```text
(string "year + 1 = " (+ year 1))
```

A mistake inside the braces stays there: the parser skips to the
`InterpolationEnd` and goes on with the string.

## Is `<` a generic argument or less-than?

`<` has two jobs in Bazz. In `count < limit` it compares. In
`Swap<String>(pair)` it starts **type arguments**, the types that fill a
generic's type parameters (spec chapter 7). In a *type*, there is no
question: after `var xs:` or `new`, `List<Int>` is always a type. The
question only comes up in an expression, right after a name.

The rule the parser uses:

> After a name or a member (`.name`), `<` starts type arguments when the
> tokens after it read as a list of types up to a matching `>`, **and** a
> `(` comes right after that `>`. Otherwise `<` is less-than.

So the parser *tries*: it reads types after the `<`, and checks for the
`>` and the `(`. If anything fails, it rewinds to the `<` as if nothing
happened and reads a comparison. Trying one way and going back is called
**backtracking**; here it is cheap, because the tokens are already in a
list.

| Code | Reads as | Why |
|------|----------|-----|
| `Swap<String>(pair)` | a call with type argument `String` | types, `>`, then `(` |
| `count < limit` | less-than | no `>` after `limit` |
| `n < 1 \|\| n > 65535` | two comparisons | `1` is not a type |
| `a < b > (c)` | the call `a<b>(c)` | types, `>`, then `(` |

The last line is the one case where the rule decides between two readings.
As two comparisons, `a < b > (c)` would chain comparisons, which is a
mistake anyway. C# uses the same rule, and spec chapter 7 states it.

## Lists separated by commas

Arguments, parameters, list elements, tuple elements, type arguments, the
fields of `new { }` and selective imports are all the same shape: items
separated by commas, between two brackets. One helper, `comma_list`, reads
them all. It reads an item, and as long as a `,` follows, another one,
until the closing bracket.

Bazz has no trailing commas (spec chapter 5): a comma always promises one
more item. So when the closing bracket follows a comma, `trailing_comma`
reports it (E0050) and the list ends as if the comma were not there. The
lists without a closing bracket (bases, `where` constraints, `return a, b`,
`var a, b`) look at the token after the comma instead: if it cannot start
another item, the comma was the last thing in the list.

## When the code is wrong: error recovery

A parser that stops at the first mistake is easy to write and annoying to
use: you fix one error, compile again, and meet the next. The Bazz parser
reports every mistake it can, in one run. Reporting and carrying on is
called **error recovery**. The hard part is carrying on *well*: one missing
`)` must not produce twenty errors about the tokens after it.

The parser uses **panic mode**. When it finds a mistake:

1. It reports it, usually as E0050, "expected X, found Y".
2. It puts a placeholder in the tree (`ExpressionKind::Error` or
   `TypeKind::Error`), so the tree stays whole.
3. It enters panic mode: until the end of the statement, it reports nothing
   more. Whatever goes wrong next is most likely the same mistake.
4. At the end of the statement it **synchronizes**: it skips tokens up to
   the next `;`, or up to a `}` that closes the current block, then starts
   fresh.

```mermaid
stateDiagram-v2
    Normal: reading normally
    Panic: panic mode, quiet
    [*] --> Normal
    Normal --> Panic: a mistake, reported once
    Panic --> Panic: more tokens that do not fit
    Panic --> Normal: synchronize at the next ; or before }
```

`;` and `}` are good places to start again because they end statements, and
the lexer puts a `;` at the end of almost every line. While skipping, the
parser counts brackets, so a `}` inside a skipped `{ ... }` does not stop it
early. Here is a file with three mistakes:

```bazz
var a = 1 2             // two values with nothing between them
Console.WriteLine(a b)  // a missing comma
var c = * 3             // no value before *
var d = 4               // fine
```

The parser reports exactly three errors, one per line, and `var d = 4` is
in the tree. A mistake inside a class body skips to the next member; a
mistake inside a block skips to the next statement of that block.

Some mistakes do not leave the parser lost: a modifier that does not apply,
an integer that is too large, an assignment to something that cannot be
assigned. For those, the parser reports and carries on normally, without
panic mode.

## E0008: an integer too large

An `Int` holds values from `-9223372036854775808` to `9223372036854775807`,
and a `UInt64` up to `18446744073709551615`. The lexer reads any run of
digits as an ordinary integer token. The parser reads its value, as an
`i128`, and reports only a literal above the largest UInt64, which no
integer type can hold. A literal between the two largest values is fine
where a UInt64 is expected, and only the checker knows what is expected
there, so the checker reports it anywhere else, with the same code:

```text
error[E0008]: `0x8000_0000_0000_0000` is too large for an Int
 --> 10-literal-errors.bazz:6:12
  |
6 | var huge = 0x8000_0000_0000_0000
  |            ^^^^^^^^^^^^^^^^^^^^^ the largest Int is 0x7FFF_FFFF_FFFF_FFFF (9223372036854775807)
  |
  = help: use a smaller number, or declare a UInt64 for a larger one: `var n: UInt64 = ...`
```

The special case: a minus sign is not part of a number (spec chapter 2), so
`-9223372036854775808` is `-` applied to `9223372036854775808`, which does
not fit on its own. The smallest Int could not be written at all. So right
after a unary `-`, the parser accepts exactly those digits and folds the two
tokens into one literal, the smallest Int, which the checker then accepts. It does this only when nothing
postfix follows: `-9223372036854775808.ToString()` means
`-(9223372036854775808.ToString())`, where the literal stands alone, so it
is still E0008. The special case accepts only the decimal spelling:
`-0x8000_0000_0000_0000` is E0008 too. Spec chapter 2 states both.

A literal the lexer already reported as malformed, such as `0x`, is not
reported again.

## Members, enums and switch

A class body is read member by member (`parser/members.rs`). The word
after the modifiers says what comes: `function`, `new`, `const`, `this`
for an indexer, or a name. A name starts a field or a property, and only
what follows the type tells them apart: `{` or `=>` makes a property. One
case needs a second look: in `Pair: (String, Int) => ("a", 1)` the `=>`
belongs to the property, but `onDone: (Int) => Int` is a field of a
function type. So a type in parentheses is read with function types first,
and read again without them when what follows the `=>` is not a type; this
is the same trick `starts_lambda` uses, with the same rewind.

An enum lists its values, separated by commas, then its methods
(`parser/enums.rs`). A struct is read by the same function as a class, with
a flag.

`switch` (`parser/switch.rs`) is not in the table of binary operators: it
takes a block of arms, not one operand. `binary` checks for it right after
each operand, so it binds looser than `-x` and tighter than `*`, as in C#.
A pattern is read by hand, not as an expression, because `x => ...` would
otherwise read as a lambda:

```text
arm     = pattern [ "when" expression ] "=>" expression
pattern = "_" | [ "-" ] literal | type [ name ]
```

A pattern that starts with a name is read as a type, the longest thing it
can be: `Circle c`, `List<Int>` and `Circle?` can only be types. A bare
path, `Circle` or `Color.Red`, stays a value in the tree
(`Pattern::Value`), because the parser cannot tell the type `Circle` from
the constant `MAX`; the checker looks it up and decides.

The guard after `when` ends at the arm's `=>`. That `=>` would make the
name before it a lambda (`ready => 1`), so while a guard is read
`Parser::in_guard` is set and a name followed by `=>` stays a name. Inside
brackets a lambda is a lambda again: `comma_list` clears the flag, so
`when xs.Any(x => x > 0) => ...` reads as it looks.

`is` and `when` are contextual keywords: names everywhere else. `binary`
reads `value is pattern` on the level of the comparisons, so
`shape is Circle c && c.Radius > 1.0` tests first and joins with `&&`
after.

## Exceptions: throw, try and throws

The statements of exceptions (spec chapter 10) follow the same pattern
as the others, one function per rule:

```text
throw-statement = "throw" [ expression ]
try-statement   = "try" block { catch } [ "finally" block ]
catch           = "catch" "(" name ":" type ")" block
```

`throw` alone is the end of a statement, like `return` alone, so the
lexer inserts a `;` after it at the end of a line, and after `throws`,
which can end a signature in an interface. `catch` and `finally` are on
the lexer's list of words that continue the line before, like `else`, so
`}` and `catch` may sit on two lines. A `try` with no `catch` and no
`finally` is E0050: it would do nothing. Which types a `catch` may take,
and in which order, is the checker's question.

`throws` comes after the result of a function, or after the parameters of
a constructor, and before its `where`. The result is optional, so the
parser stops reading a result when it meets `throws`, as it does at `{`
or `where`. A constructor has no result at all (spec chapter 6): a type
after its parameters is E0050, read and dropped so its body still parses
(`constructor_result`).

An interface member may be `static`, but only a method: the static
promise of `IParsable<T>` (spec chapter 6). `check_modifiers` allows the
word on an interface method and reports it on an interface property
(E0053).

Each declaration asks `take_doc` (`parser/docs.rs`) for the doc comment
that ends on the line above it, and the comments no one takes become
W0010 at the end of the file.

## Library declaration files

The standard library declares its surface in `.bazz` files, such as
`library/Bazzulto/String.bazz` (spec chapter 13, "How the library is
declared"). They are read with `parse_library`, which is `parse` with one
flag set, `Parser::library`. The flag changes two things, and nothing a
program of yours can write:

- A method or a constructor has no body. `method_body` gives
  `Body::Forbidden` instead of `Body::Required`, and a constructor gets an
  empty `Block`. A `{` there is E0050: the signature is the promise, and
  bazz-vm keeps it in Rust.
- An enum can be `open`, the word read just before `enum`
  (`Enum::is_open`). In a program, `open` is an ordinary name, so `open
  enum` is E0050.

Why a flag set by whoever loads the file, and not a keyword such as
`extern`? A keyword would be a word you could write, and then the
language would have to say what it means in your program. The flag keeps
the language you write unchanged: only the compiler decides which files
are the library.

## The parser's error codes

| Code | Meaning | Example |
|------|---------|---------|
| E0050 | the code does not follow the grammar: something else was expected here | `var a = 1 var b = 2` |
| E0051 | the `namespace` line comes after other code, or appears twice | `import A` then `namespace B` |
| E0052 | the left side of an assignment is not a variable, a field, a list element or `_` | `F() = 1` |
| E0053 | a modifier is repeated, or does not apply to the declaration | `readonly function F()` |
| E0054 | a top-level import comes after a declaration or a statement | `var x = 1` then `import A` |
| W0010 | a doc comment that documents nothing | `/// Note.` before a statement |
| E0070 | an accessor no narrower than its property | `P: Int { get; public set; }` |
| W0007 | modifiers in an order other than visibility, static, abstract, override, readonly | `static public x: Int` |
| W0008 | `public` on an interface method, where it is already the default | `public function F()` in an interface |
| W0009 | `internal` on a method of an internal interface | `internal function F()` in an interface with no modifier |
| E0008 | an integer literal above the UInt64 maximum (the checker reports one above the Int maximum where no UInt64 is expected) | `99999999999999999999999` |

They are registered in [STYLE.md](../STYLE.md#the-code-registry), and each
one has a rendered example in the spec chapter it enforces.

## How it is tested

The tests are in `crates/bazz-syntax/src/parser/tests/`, one file per part
of the grammar, with the helpers they share in `parser/tests.rs`. Most of them
parse a line and compare its dump: `tree("a + b * c")` must be
`(+ a (* b c))`. Error tests compare the rendered diagnostics, exactly as
the command line prints them. And every golden program in
[tests/golden/](../tests/golden/) is parsed: 01 to 09 must give no syntax
errors (their errors belong to the checker), and 10 must print exactly its
`.err` file.

The grammar the parser implements is spread over spec chapters
[4](../spec/04-declarations.md) to [11](../spec/11-namespaces-and-visibility.md).
