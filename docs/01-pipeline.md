# The compiler pipeline

A compiler is a program that reads a program. You give it text, and it gives
you back either a program that can run, or a list of the mistakes it found.

It does not do this in one go. It works like an assembly line: each station
does one job, then hands its result to the next. This page walks through the
stations of the Bazz compiler.

## Follow one line through the pipeline

Take this line of Bazz:

```bazz
var total = price * 2
```

### 1. The lexer: from characters to words

To the computer, the line is 21 characters: `v`, `a`, `r`, a space, `t`...
The **lexer** groups those characters into **tokens**, the "words" of the
language, and throws away what does not matter, like spaces and comments:

```text
Keyword(var)  Identifier(total)  Equal  Identifier(price)  Star  Integer(2)
```

The lexer does not know what the line means. It only knows that `var` is a
keyword, `total` is a name, `=` is an equals sign and `2` is a number.

Code: `crates/bazz-syntax/src/lexer.rs`. Explained in [The lexer](02-lexer.md).

### 2. The parser: from words to structure

A list of tokens is still flat. The **parser** finds the structure: which
tokens belong together, and in which order things happen. It builds a
**syntax tree**:

```mermaid
flowchart TD
    decl["VarDeclaration"] -->|name| total["total"]
    decl -->|value| mul["Multiply"]
    mul --> price["Name(price)"]
    mul --> two["Integer(2)"]
```

This is where `price * 2 + 1` becomes "add 1 to the product", not "multiply
price by 3": operator precedence is a parser job. The parser also reports
grammar mistakes, such as a missing `)`.

The tree is called an **AST**, an *abstract* syntax tree, because it keeps
only the meaning: the parentheses, commas and semicolons that helped you
write the code are gone.

Code: `crates/bazz-syntax/src/parser.rs` and `parser/`. Explained in [The parser](03-parser.md).

### 3. The checker: does it make sense?

A tree can be grammatically perfect and still be wrong. `var total = price *
"two"` parses fine, but you cannot multiply a number by text. The **checker**
walks the tree and answers questions like:

- **Names:** does `price` exist here? Which `price`, if two namespaces
  define one? This part is called **name resolution**.
- **Types:** what type is `price`? Is `*` allowed between those types? What
  type does `total` get? This part is **type checking**, and since Bazz
  infers types, also **type inference**.
- **Rules:** is a `readonly` field assigned twice? Is an `Error` ignored? Is
  a variable read before it has a value?

The checker writes its answers down next to the tree (for example, "this
`total` is the variable declared on line 1"), so later stages do not have
to work them out again.

Code: `crates/bazz-check` (names, types and flow).
Explained in [The checker](04-checker.md).

### 4. Running the program

Now the compiler knows the program is valid. There are several ways to run
it, and Bazz will use them in this order, from simplest to fastest:

1. **Tree-walking interpreter.** A function visits the tree node by node and
   does what each node says: for `Multiply`, evaluate both sides, then
   multiply. It is easy to write and easy to debug, so it comes first.
2. **Bytecode and a virtual machine.** The tree is translated into a flat list
   of simple instructions, such as `load price`, `push 2`, `multiply`,
   `store total`. A loop called a **virtual machine** (VM) runs them. This is
   much faster than walking a tree.
3. **Native code.** The instructions are translated into real AArch64 machine
   code, the instructions the processor itself understands. This is the
   fastest, and the hardest.

Code: `crates/bazz-vm`: the tree-walking interpreter was built first,
and the virtual machine has replaced it; native code is not built yet.
Explained in [The interpreter](05-interpreter.md) and
[The virtual machine](06-vm.md).

### 5. The runtime: what the program needs while it runs

A running Bazz program needs some help that is not in your code:

- The **garbage collector** (GC) finds objects nobody can reach anymore and
  frees their memory, so you never free memory by hand.
- The library, such as `Console.WriteLine` and `Int.Parse`. It is
  declared in Bazz, in `library/Bazzulto/*.bazz`, with a doc comment on
  every member, and done in Rust: the checker reads its signatures from
  those files, and the runtime binds each member to its Rust function.
- The code that throws and catches exceptions, and prints the stack trace
  of one nobody caught.

All of this is called the **runtime**.

## Diagnostics run alongside everything

Every station can find mistakes: the lexer finds a stray `#`, the parser
finds a missing `}`, the checker finds a type mismatch. They all report them
the same way, as a **diagnostic**: a code, a message, the place in the file,
and a hint on how to fix it.

```text
error[E0012]: the Error from `try Divide(10, 0)` is discarded
  --> main.bazz:21:1
   |
21 | try Divide(10, 0)
   | ^^^^^^^^^^^^^^^^^ this gives (Int, Error)
   |
   = help: check it: `var value, err = try Divide(10, 0)`, or discard it on purpose: `_ = try Divide(10, 0)`
```

To point at the right place, every token and every tree node remembers where
it came from in the file. That position is called a **span**.

Code: `crates/bazz-syntax/src/diagnostic.rs` and `span.rs` (built). The
format is described in [STYLE.md](../STYLE.md).

## The whole picture

```mermaid
flowchart LR
    source["source text"] --> lexer["Lexer"]
    lexer -->|tokens| parser["Parser"]
    parser -->|AST| checker["Checker"]
    checker -->|checked AST| backend["Interpreter, VM or native code"]
    backend -->|uses| runtime["Runtime: GC, built-ins, exceptions"]
    lexer -.->|diagnostics| diags["Diagnostics"]
    parser -.->|diagnostics| diags
    checker -.->|diagnostics| diags

    subgraph front["Front end: understands the program"]
        lexer
        parser
        checker
    end
    subgraph back["Back end: runs it"]
        backend
        runtime
    end
```

The first three stations are called the **front end**: they understand the
program. The last one is the **back end**: it runs the program or produces
code. A nice consequence of this split: the front end stays the same when
the back end changes from interpreter to VM to native code.

## Pages from the doc comments

The same front end serves one more tool: `bazz doc`. It parses a program,
or the library's declaration files, and turns every `///` doc comment into
a Markdown page, one per type, for the Bazz website. With `--check`, it
compiles the code examples of the doc comments instead, so an example
that no longer compiles is caught before anyone copies it.

```mermaid
flowchart LR
    files["program or library/*.bazz"] --> parser["Parser"]
    parser -->|AST with doc comments| doc["bazz doc (doc.rs)"]
    doc --> pages["one .md page per type"]
    doc -->|--check| checker["Checker: each example"]
```

Code: `crates/bazz-cli/src/doc.rs`.

## Why build it in stations?

Because each station is small enough to understand, test and fix on its own.
When a test fails, you can see which station produced the wrong output. A
compiler written as one big function would be impossible to debug.
