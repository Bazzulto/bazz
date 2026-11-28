# The checker

The parser gave you a syntax tree. It knows that `Print(totl)` is a call
with one argument, and it is happy. It has no idea that nothing in your
program is called `totl`. The **checker** is the stage that finds out.

```bazz
var total = 0
Print(totl)
```

```text
error[E0010]: `totl` is not defined
 --> main.bazz:2:7
  |
2 | Print(totl)
  |       ^^^^ no variable, function or class has this name here
  |
  = help: check the spelling, or declare it before this line: `var totl = ...`
```

Grammar is a property of one line: the parser can tell that `Print(totl)`
is well formed by looking at those tokens alone. Meaning needs the whole
program. Which `totl`? One declared above, a field of the class you are in,
a function in another file? That is why the checker runs after the parser:
it needs every tree, of every file, before it can answer.

The checker answers three kinds of questions:

- **Names**: does this name exist, which declaration is it, and may this
  code see it? This is **name resolution**.
- **Types**: is this an Int or a String, and does it fit where it is used?
  This is **type checking**.
- **Flow**: is this variable assigned before it is read, does this function
  return on every path, is this Error checked?

The code is in `crates/bazz-check`. Its entry point is
`check(files) -> CheckResult`, in `src/lib.rs`: it parses every file and
checks them together.

## A program is a set of files

A Bazz program is a set of `.bazz` files. One of them, `main.bazz`, is the
**script**: its statements run from top to bottom. The others hold only
declarations, grouped by their `namespace` line (spec chapter 11). The
files with no `namespace` line, `main.bazz` among them, make up the
**global namespace**, which every file sees without an import.

You can hand the checker a program in three ways:

| Command | The program |
|---------|-------------|
| `bazz check hello.bazz` | that one file, read as `main.bazz` whatever its name |
| `bazz check shapes/` | every `.bazz` file under the folder; `shapes/main.bazz` is the script |
| `bazz check main.bazz Shapes/Circle.bazz` | those files, with their paths as written |

The paths matter: the folder of a file is compared with its namespace
(warning W0001).

## The phases

The checker reads the program more than once. Each reading is a
**phase**, and each one goes through every file before the next starts.
A compiler built this way is called **multi-pass**.

```mermaid
flowchart LR
    trees["syntax trees"] --> collect["A. Collect declarations"]
    collect --> resolve["B. Resolve names"]
    resolve --> types["C. Check types"]
    types --> flow["D. Check flow rules"]
    flow --> result["CheckResult: diagnostics and tables"]
```

Why not do everything in one walk? Look at this:

```bazz
// main.bazz
var c = new Circle(1.5)

// Shapes/Circle.bazz
public class Circle : Shape { ... }
```

When the checker reads `new Circle` in `main.bazz`, it has not opened
`Circle.bazz` yet. With one walk, the answer would depend on the order the
files happen to be read in. With phases, the first one writes down
everything that exists, and the second looks names up in a table that is
already complete.

| Phase | What it does | Module | Status |
|-------|--------------|--------|--------|
| A. Collect | namespaces, top-level declarations, class members, duplicates, naming | `collect.rs`, `naming.rs` | done |
| B. Resolve | imports, bases, every name to its declaration, visibility | `imports.rs`, `hierarchy.rs`, `lookup.rs`, `resolve.rs` | done |
| C. Types | the type of every expression, mismatches, nullable values | | not implemented yet |
| D. Flow | read before assigned, missing return, unchecked Errors | | not implemented yet |

Phase B itself has two steps. First the **headers**: the imports at the top
of each file, and what each class derives from and implements. Then the
**bodies**: every name inside every function. The headers come first
because a name in a method may be a member of a base class, and the base
class may be declared in a file that comes later.

## Symbols

A **symbol** is one thing a name can stand for: a class, a function, a
field, a parameter, a local variable, a namespace. Each declaration in the
program becomes exactly one symbol. The checker keeps them all in one list
(`Program::symbols`) and refers to each by its position, a `SymbolId`.

Name resolution then means: for every name in the tree, find its symbol.

```bazz
class Circle {
  readonly radius: Float
  public function Area() Float {
    return 3.14159 * radius * radius
  }
}
```

Both `radius` inside `Area` lead to the same symbol: the field declared on
line 2. A symbol remembers its name, its kind, where it is declared, who
may see it, and its parent (the class of a member, the namespace of a
top-level declaration). A class also lists its members, its base and its
interfaces (`ClassInfo`).

Why numbers, and not references from one symbol to another? A class points
to its base, the base to its members, each member back to its class. As
numbers, those links are plain integers, and Rust's borrow rules stay out
of the way.

## Scopes and the scope chain

A **scope** is the part of the program where a name is visible. In Bazz, a
variable is visible from its declaration to the end of its block (spec
chapter 4). Blocks nest, so scopes nest too. The checker keeps the scopes
of the place it is reading as a stack: the **scope chain**.

```bazz
var total = 0
function Sum(xs: List<Int>) Int {
  for x in xs {
    var doubled = x * 2
    Print(doubled + total)
  }
  return 0
}
```

At `Print(doubled + total)`, the chain looks like this. Lookup starts at
the innermost scope and walks outwards:

```mermaid
flowchart BT
    loop["for loop: x, doubled"] --> function["Sum: xs"]
    function --> script["the script's variables: total"]
    script --> namespace["the own namespace's declarations"]
    namespace --> global["the global namespace: Sum"]
    global --> imports["imports"]
    imports --> builtins["built-ins: Print, Error, ParseInt, Panic"]
```

When a block ends, its scope is popped off the chain, and its names are
gone. That is all "visible to the end of the block" takes.

Spec chapter 11 gives the exact order, which stops at the first match:

1. local variables and parameters, innermost block first;
2. members of the current class, including what it inherits;
3. top-level variables of `main.bazz`, from its functions and classes;
4. the file's own namespace;
5. the global namespace;
6. imports, including the imports inside the enclosing blocks;
7. the built-ins, visible everywhere.

The built-ins come last on purpose: a declaration of your own called
`Print` hides the built-in `Print`, as in C#. And a match stops the search
even when the code may not see it: a private member of a base class is
error E0021 in a derived class, not a reason to look further.

`Walker::find`, in `lookup.rs`, is that list written as code.

Two declarations with the same name in one scope are error E0018. A name in
an inner scope that hides a variable of an outer one is allowed, but it is
warning W0005, because reading `total` and getting a different `total` is
an easy mistake. This hiding is called **shadowing**.

### Values and types

`Circle` in `var c: Circle` must be a type; `Circle` in `Circle.Largest(...)`
is a value. The same lookup serves both, with one difference: in a **type
position** only types count. Steps 2 and 3 are skipped, and a local
variable called `Circle` never hides the class `Circle`.

## Namespaces, imports and visibility

### Reading an import

`import A.B` can mean two things: the whole namespace `A.B`, or the name
`B` of the namespace `A`. The parser cannot tell, because both are dotted
names. The checker can, because phase A already knows every namespace:

```mermaid
flowchart TD
    start["import A.B.C"] --> ns{"is A.B.C a namespace?"}
    ns -->|yes| whole["the whole namespace, or an alias with `as`"]
    ns -->|no| prefix{"is A.B a namespace?"}
    prefix -->|yes| one["the one name C of A.B, if it exists and is public"]
    prefix -->|no| e0020["E0020: no such namespace"]
```

Each resolved import remembers what it brings in (`Target` in
`imports.rs`): a whole namespace, an alias, or names. Each name of a
`{X, Y}` list is an import of its own, so that "never used" (W0002) can
point at the one name nothing uses. Lookup step
5 asks every import that is visible where the name is used:

- the imports at the top of the file;
- the imports inside the blocks around the name, each from its own line on.

If two imports bring in two different symbols with the same name, the name
is **ambiguous** (E0022), but only where you use it bare. A **qualified
name** says which one: `Net.Stream`, `Bazzulto.Net.Stream`, or `Geo.Square`
through an alias. A qualified name is resolved left to right: the first
part must name a namespace through an import, and the next part is looked
up in that namespace.

A dotted name can also start with a value: `c.Describe()`, where `c` is a
variable. Which `Describe` that is depends on the type of `c`, so phase B
resolves `c` and leaves `.Describe` to phase C.

### Import cycles

Each import is an edge in a graph: "namespace X imports namespace Y". A
**cycle** in that graph is error E0023:

```mermaid
flowchart LR
    shapes["Bazzulto.Shapes"] -->|import| geometry["Bazzulto.Geometry"]
    geometry -->|import| shapes
```

The checker finds cycles with a **depth-first search**: from each
namespace, it follows imports as deep as they go, keeping the path walked
so far. An import that leads back into that path closes a cycle, and the
path is the message: `Bazzulto.Shapes -> Bazzulto.Geometry -> Bazzulto.Shapes`.
The same search, on bases instead of imports, finds a class that inherits
from itself (E0041).

### Visibility

Finding a symbol is half the work. The other half: may this code see it?
Each symbol stores its **visibility**, already worked out from its
modifier and its place (a member without a modifier is private, a
top-level declaration without one is internal). The check is in
`Walker::visible`:

```mermaid
flowchart TD
    found["a symbol, found from some code"] --> kind{"its visibility"}
    kind -->|public| yes["visible"]
    kind -->|internal| same{"same namespace as the code?"}
    kind -->|private| own{"is the code in its class?"}
    kind -->|protected| derived{"is the code in its class, or one derived from it?"}
    same -->|yes| yes
    own -->|yes| yes
    derived -->|yes| yes
    same -->|no| e0021["E0021: it exists, but is not visible here"]
    own -->|no| e0021
    derived -->|no| e0021
```

`protected` follows the base classes, wherever they live, so a class in
another namespace still sees what its base protects. Code in `main.bazz`
is in the global namespace: it sees all of it, and only the public
declarations of the other namespaces.

When lookup finds a name that exists but is not visible, it says so,
instead of saying the name does not exist: "`count` is internal to
Bazzulto.Store" helps more than "`count` is not defined".

## Types are data

Inside the compiler a type is not text. `List<Shape>` as written is a name
with an argument; to the checker it is the built-in list of *the* class
`Shape`, the one declared in `Shapes/Shape.bazz`. So the checker turns every
written type into data, the `Type` enum in `types.rs`:

```rust
Type::List(shape)                  // List<Shape>
Type::Nullable(string)             // String?
Type::Tuple(vec![int, error])      // (Int, Error)
Type::Class { symbol, arguments }  // Box<Int>
```

The parts are not nested `Type`s but `TypeId`s: numbers into a
`TypeTable`, which stores every distinct type exactly once. Asking the
table for `List<Int>` twice gives the same number both times. This is
called **interning**.

Why bother? Phase C compares types all the time: does this value fit that
variable, is this argument the right type? With interning, two types are
equal exactly when their numbers are equal, one integer comparison however
deep the types are. And a type costs four bytes wherever it is stored.

Phase B already turns every written type into a `TypeId` (`Walker::lower`
in `lookup.rs`), because that is where the names inside it are resolved.

## What the checker writes back

Later stages need the answers: the interpreter must know which `radius` a
name means. The checker does not write them into the syntax tree. It fills
**side tables** in `Program`, keyed by the place of a name:

| Table | Key | Value |
|-------|-----|-------|
| `resolutions` | the file and span of a name | its `SymbolId` |
| `written_types` | the file and span of a written type | its `TypeId` |

A declaration is in `resolutions` too, under its own name, so the span of
any name, used or declared, leads to its symbol.

Why a table keyed by span, and not a field in the tree, or an id on each
node? The tree is plain data built by the parser, and it has no ids;
numbering every node for the sake of one later stage would change the
parser. A field filled in later would make every node carry an "unknown
yet" state until the checker ran. A span is already on every name, and no
two names share one in the same file, so (file, span) is a ready-made key.
The tree stays exactly what the parser built.

## The checker's error codes

| Code | Meaning | Phase |
|------|---------|-------|
| E0010 | a name is not defined where it is used | B |
| E0018 | a name is declared twice in the same scope | A, B |
| E0020 | an import names a namespace that does not exist | B |
| E0021 | a name exists but is not visible here | B |
| E0022 | a name is ambiguous: two imports bring it in | B |
| E0023 | namespaces import each other in a cycle | B |
| E0024 | `protected` on a top-level declaration | A |
| E0025 | a statement at the top level of a file other than `main.bazz` | A |
| E0026 | a `namespace` line in `main.bazz` | A |
| E0038 | a generic constraint that is not an interface | B |
| E0041 | a class or interface inherits from itself | B |
| E0042 | a base that cannot be one there | B |
| E0053 | `private` at the top level, or any visibility in `main.bazz` | A |
| W0001 | a file's namespace does not match its folder | A |
| W0002 | an import is never used | B |
| W0003 | `internal` on a top-level declaration | A |
| W0004 | a file other than `main.bazz` has no `namespace` line | A |
| W0005 | a name hides a variable of an outer scope | B |
| W0006 | a name that does not follow the naming rule | A, B |

They are registered in [STYLE.md](../STYLE.md#the-code-registry).

W0006 checks every declared name against the naming rule of spec chapter
2. `naming.rs` cuts a name into words (`parse_port` into `parse` and
`port`, `HTTPServer` into `HTTP` and `Server`), writes each word the way the
rule says, and compares: if the result is not the name, the result is the
fix to suggest. One function both checks and suggests, so the two never
disagree.

Not implemented yet: phases C and D, and with them the members of a value
(`c.Describe()`, `this.radius`).

## How it is tested

Each module has its tests in a file next to it: `collect/tests.rs`,
`lookup/tests.rs` and so on. Most of them describe a small program as a
list of `(path, source)` pairs, so a test reads like a folder, and compare
the diagnostic codes or the rendered text. `tests/programs.rs` checks whole
projects: the shapes project of spec chapter 11 must check without a word,
and a broken one must report each of its mistakes once.

The golden programs in [tests/golden/](../tests/golden/) are checked too.
`bazz check` may print only diagnostics their `.err` files expect, never
others, and a program whose mistakes are all found by the stages built so
far (today, `10-literal-errors`) must print exactly its `.err`.

The rules the checker implements are in spec chapters
[4](../spec/04-declarations.md), [6](../spec/06-classes.md),
[7](../spec/07-generics.md) and
[11](../spec/11-namespaces-and-visibility.md).
