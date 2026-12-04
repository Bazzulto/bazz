# The checker

The parser gave you a syntax tree. It knows that `Console.WriteLine(totl)` is a call
with one argument, and it is happy. It has no idea that nothing in your
program is called `totl`. The **checker** is the stage that finds out.

```bazz
var total = 0
Console.WriteLine(totl)
```

```text
error[E0010]: `totl` is not defined
 --> main.bazz:2:19
  |
2 | Console.WriteLine(totl)
  |                   ^^^^ no variable, function or class has this name here
  |
  = help: check the spelling, or declare it before this line: `var totl = ...`
```

Grammar is a property of one line: the parser can tell that `Console.WriteLine(totl)`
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
    flow --> deprecation["E. Report deprecated uses"]
    deprecation --> result["CheckResult: diagnostics and tables"]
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
| C. Types | the type of every expression, mismatches, nullable values, class rules | `typecheck.rs` and `typecheck/` | done |
| D. Flow | read before assigned, fields a `new` or `base(...)` leaves unset, missing `return`, `break` outside a loop, `defer` in the script, unreachable code | `flow.rs` and `flow/` | done |
| E. Deprecation | every use of a declaration marked `- Deprecated` in its doc comment (W0013) | `deprecation.rs` | done |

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
    Console.WriteLine(doubled + total)
  }
  return 0
}
```

At `Console.WriteLine(doubled + total)`, the chain looks like this. Lookup starts at
the innermost scope and walks outwards:

```mermaid
flowchart BT
    loop["for loop: x, doubled"] --> function["Sum: xs"]
    function --> script["the script's variables: total"]
    script --> namespace["the own namespace's declarations"]
    namespace --> global["the global namespace: Sum"]
    global --> imports["imports"]
    imports --> library["the implicit import of Bazzulto: Console, Int, Error, ..."]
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
7. the library namespace `Bazzulto`, which every file imports implicitly.

The library comes last on purpose: a class of your own called `Console`
hides the library's `Console`, as in C#. And a match stops the search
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

A pattern is the one place where the parser cannot tell: in
`x switch { Circle => 1, MAX => 2 }`, `Circle` is a type and `MAX` a
constant. `Walker::pattern` (`resolve/expressions.rs`) looks a bare name
up as a type first; when it is one, it lowers it like a written type, so
`written_types` holds it under the span of the pattern, and
`Program::pattern_type` answers "is this a type pattern?" for every later
stage.

The variable a pattern binds, the `c` of `Circle c`, is declared in a
small scope: an arm of a `switch` is one, and each statement is one for
the variables of its `is` tests (`Walker::statement`). An `if` and its
blocks see `c`; the statement after the `if` does not.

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
name** says which one: `Net.Stream`, `MyApp.Net.Stream`, or `Geo.Square`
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
    shapes["Shapes"] -->|import| geometry["MyApp.Geometry"]
    geometry -->|import| shapes
```

The checker finds cycles with a **depth-first search**: from each
namespace, it follows imports as deep as they go, keeping the path walked
so far. An import that leads back into that path closes a cycle, and the
path is the message: `Shapes -> MyApp.Geometry -> Shapes`.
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
MyApp.Store" helps more than "`count` is not defined".

## Types are data

Inside the compiler a type is not text. `List<Shape>` as written is a name
with an argument; to the checker it is the built-in list of *the* class
`Shape`, the one declared in `Shapes/Shape.bazz`. So the checker turns every
written type into data, the `Type` enum in `types.rs`:

```rust
Type::List(shape)                  // List<Shape>
Type::Nullable(string)             // String?
Type::Tuple(vec![int, error])      // (Int, Error)
Type::Result(pair)                 // what `try` gives: (Int, Error)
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
One rule is applied there, once for every written type: a generic type
gets exactly as many type arguments as it has parameters (E0044). A
written type means what it says: `(Int, Error)` is a tuple whose Error is
never null.

A **result**, what a `try` expression gives, is a type of its own,
`Type::Result`, around the tuple of its values and an `Error?`: `(Int,
Error?)`, or a lone `Error?` for code that gives nothing. It is shown
`(Int, Error)`. Why not the tuple itself? Because only a result has
`OrElse`, `OrThrow` and `MapError`, and only its Error may not be dropped
(E0012, E0037), while a tuple you write is ordinary data. A result cannot
be written in a program, so it never comes out of `lower`; like an
anonymous type, it is only inferred (spec chapter 9).

## Type checking

Phase C works out the type of every expression and checks that each value
fits where it goes. It is in `typecheck.rs`, with one file per topic in
`typecheck/`.

```bazz
var primes = [2, 3, 5]
var total: Float = primes.Sum()
```

`[2, 3, 5]` is a `List<Int>`, so `primes` is one; `Sum()` on a `List<Int>`
gives an `Int`; an `Int` fits a `Float`, so the second line is fine.
Nobody wrote `List<Int>`: that is **type inference**. Bazz infers only
inside a body, from values (spec chapter 3), which is why it is called
local inference: a signature is always written, so a body can be checked
knowing only the signatures of what it calls.

### The order of the work

```mermaid
flowchart TD
    signatures["signatures.rs: every signature, field and parameter type"] --> constants["constants.rs: every const, on demand"]
    constants --> classes["classes.rs: overrides, interfaces, static fields"]
    classes --> script["the script of main.bazz, top to bottom"]
    script --> bodies["every function, method and constructor body"]
```

Signatures come first, because a call needs only the signature of what
it calls. The script comes before the other bodies, because a function
may read any variable of the script, and the variable gets its type where
the script declares it.

### Types flow both ways

Usually a type flows up, from the parts to the whole: `1 + 2.5` is a Float
because one side is. Sometimes there is nothing below to look at:

```bazz
var names: List<String> = []
var evens = nums.Filter(n => n % 2 == 0)
```

`[]` has no element, and the lambda does not say what `n` is. Both take
the type the place they go to expects: `List<String>`, and the parameter
type of `Filter`, `(Int) => Bool`. So `Checker::expression` takes an
optional **expected type** and passes it down. Checking this way is called
**bidirectional type checking**. When nothing is expected, as in
`var xs = []`, there is nothing to infer from: E0046.

### Generic calls

`Larger(new Circle(1.0), new Circle(2.0))` must find out that `T` is
`Circle`. The checker lines up each parameter type with its argument type
and binds each type parameter it meets (`relations.rs`, `bind`). This is
a small form of **unification**. Lambdas wait for a second round, so that
in `nums.Reduce(0, (acc, n) => acc + n)` the `0` says what the lambda's
`acc` is. Then each `where` constraint is checked at the call (E0034),
and the type parameters are replaced by what they were bound to: this is
**substitution**. The same substitution turns the `value: T` of a
`Box<T>` into an `Int` when it is read through a `Box<Int>`.

### Narrowing

```bazz
if nick != null {
  Console.WriteLine(nick.Length)
}
```

`nick` is a `String?`, but inside the block it is a `String`. The checker
keeps a table of what it knows about nullable variables
(`narrowing.rs`): a condition gives facts for when it is true and for
when it is false, `if` applies them to its branches, and an assignment
replaces them.

```mermaid
flowchart TD
    condition["if nick == null"] --> then["then: nick is null"]
    condition --> otherwise["else: nick is not null"]
    then --> leaves{"does the block always leave?"}
    leaves -->|"yes: return, break, continue, throw"| after["after the if: nick is not null"]
    leaves -->|no| unknown["after the if: only what both paths agree on"]
```

The same table checks E0037: in `var q, err = try Divide(1, 0)`, `q` is
guarded by `err`, and reading `q` is fine only where `err` is known null.
An `is` test gives facts too: where `nick is Circle c` or
`nick is String` is true, `nick` is not null, and `nick is null` narrows
like `nick == null`. A type test does not change the type of `nick`
itself; the name it binds, `c`, has the tested type instead.
Only local variables and parameters narrow, and only when nothing can
change them out of sight: a field could be changed by any call, and a
variable assigned inside a lambda whenever the lambda runs
(`unstable.rs`).

### Exceptions and the throws rule

`exceptions.rs` checks spec chapter 10. Its main job is one rule: code
that can throw (a call of a function marked `throws`, the library's such
as `Int.Parse` included, a function value of a throwing type, a library
method such as `Map` given one, `throw`, or `.OrThrow(...)`) must be
somewhere that handles the exception, or it is E0071.

```bazz
function Load() String {
  return Read("a.txt")     // E0071, unless Load is marked `throws`
}
```

"Somewhere that handles it" is a property of the place, and the checker
walks the code in order, so it keeps it in the `Frame` of the function
being checked, the same frame `return` looks at:

- `throws` is set for a function, constructor or lambda marked `throws`,
  and for the script;
- `covered` counts the `try` blocks with a `catch (e: Error)`, and the
  `try` expressions, around the code. An initial value, a field's or a
  constant's, has no frame, so `Checker::covered_outside` counts the `try`
  expressions around it;
- `infers_throws` marks a lambda that may find out it throws: when its
  body has code that can throw and nothing handles it, it sets `threw`,
  and its function type gets `throws`.

```mermaid
flowchart TD
    call["code that can throw"] --> covered{"covered > 0?"}
    covered -->|yes| fine["handled"]
    covered -->|no| marked{"frame.throws?"}
    marked -->|yes| fine
    marked -->|no| infers{"a lambda that infers?"}
    infers -->|yes| threw["threw = true: the lambda's type throws"]
    infers -->|no| e0071["E0071"]
```

Each lambda has a frame of its own, so a lambda written inside a `try`
block is not covered by it: it may run after the `try` has ended. A
`catch` block and a `finally` block are checked outside the `try`'s
cover, for the same reason the spec gives: a `try` takes only what its
block throws.

`throws` is part of a `Signature` and of a function type, `Type::Function {
throws }`, and `relations.rs` lets a function that does not throw fit
where one that may is expected. The library's methods that take a
function give it a type that may throw, and set `Callee::rethrows`; after
the arguments of a call are checked, `call_throws` looks at their types to
see whether the call can throw.

The same file checks the rest of the chapter: the type of a `catch`
(E0073), a `catch` after one that already takes its class (E0074), `throw`
alone outside a `catch` (E0072, with `Frame::catching`), and a `return`,
`break` or `continue` that would leave a `finally` (E0076, with
`Frame::exits`, a stack of the loops and `finally` blocks around the code).
`classes.rs` and `implementations.rs` report an override or an interface
method that adds `throws` (E0075). The built-in exceptions, such as
`IndexError`, are library types, `Type::BuiltinError`, that fit `Error`.

A class of your own may derive from `Error` or from a built-in class.
`hierarchy.rs` takes them as base classes, and `Program::base_of` gives a
built-in class its base, `Error`, so `derives_from` walks from your class
up to `Error`. With that, the rest follows the rules of any class: a
class fits `Error` when it derives from it (`relations.rs`), its objects
have the members of `Error` (`members.rs`), `base(message)` calls the
constructor of `Error` (`constructors.rs`), and a `catch` takes it.

The `try` expression gives a result (`TypeTable::result`): `(T, Error)`,
the values of a tuple with an Error after them, `Error?` for a call that
gives nothing, or the same result for a result. A result taken apart
(`statements.rs`, `destructure`) gives its parts, and guards its values
with its Error (E0037); one on a line of its own is E0012; its methods are
in `library.rs`, `result_member`. A result with no value bound to one
name, `var err = try Save()`, is its `Error?`.

### Static methods through a type parameter

An interface method may be `static`, a promise about the class itself:
`IParsable<T>` and its `static Parse(text: String) T throws`. It is part
of the `Signature`, `is_static`. Three places know about it:

- `implementations.rs`: a static interface method is kept only by a
  static method, an instance one only by an instance method (E0057), and
  even an abstract class must keep its static ones: nothing derived can
  keep them in its place.
- `members.rs`: phase B lets a type parameter stand before a dot
  (`resolve/expressions.rs`, `dotted`), and `static_through_parameter`
  finds `T.Parse` among the static methods of `T`'s constraints, with the
  interface's type arguments filled in (E0035 when none declares it,
  E0048 for an instance method). Through the interface itself,
  `IParsable.Parse`, there is no body to run: E0081.
- `calls.rs`, `meets`: an interface cannot stand for a type parameter
  whose constraint declares a static method (E0034), since it has no
  `Parse` of its own.

The library's numbers, `Bool` and `Char` are `IParsable` of themselves,
and `Int.Parse` and the others are declared in their files (see "The
library is declared in Bazz" below).

### The type of every expression

Like names, types are written to side tables, not into the tree:

| Table | Key | Value |
|-------|-----|-------|
| `expression_types` | the file and span of an expression | its `TypeId` |
| `symbol_types` | a variable, parameter, field or constant | its `TypeId` |
| `signatures` | a function or method | its `Signature` |

The reasons are the ones above for `resolutions`: the tree stays what the
parser built, and a span is a ready-made key. Two different expressions
never have the same span: an expression and the one inside it always
differ by at least a parenthesis, a dot or an operator. The interpreter
will read these tables instead of working the types out again.

### The library is declared in Bazz

Bazz has no loose globals: the library is the namespace `Bazzulto`, which
every file imports implicitly, as the last step of lookup. Its types
(`Object`, `Int`, `String`, `List`, `Error` and its classes, `Console`,
`Debug` and the others) are symbols of kind `BuiltinType`, in
`Program::library`.

Their members are not written in Rust. Each type has a declaration file,
`library/Bazzulto/String.bazz`, with the signature and the doc comment of
every member and no bodies (spec chapter 13, "How the library is
declared"). `library.rs`, at the top of the crate, compiles the files into
`bazz` with `include_str!` and parses them once with `parse_library`;
`typecheck/library.rs` turns what they declare into what the checker
works with:

```mermaid
flowchart LR
    files["library/Bazzulto/*.bazz"] --> parse["library::files (parse_library)"]
    parse --> checker["typecheck/library.rs: a Callee or a property type"]
    parse --> doc["bazz doc: one page per type"]
    parse --> keys["library::member_keys"]
    keys --> vm["bazz-vm: one Rust function per key"]
```

The rest of the checker asks `library_static`, `library_member` or
`library_constructor` for a member and gets back a signature like any
other, so changing the library is a change to a `.bazz` file. A type
written in a declaration becomes a `TypeId` in `declared_type`, with the
type parameters bound: the `T` of `List<T>` is the element type of the
List at hand, and the `U` of `Map<U>` is the checker's `U`, which each
call infers. A method type parameter the result does not mention, the `U`
of `ForEach<U>`, has nothing to infer, so it takes any type.

Two things there are worth noticing. `Object` is the root of every type:
any value that is not null fits it (`relations.rs`), and every value has
`ToString()`, `Equals(other)` and `HashCode()`, which a class overrides
like any base method. And a parameter marked `params`, such as the `args`
of `String.Format`, takes the arguments left over: the call checks each one
against the element type of the List.

Three library types are real interfaces, because your classes implement
them: `IEnumerable<T>` and `IEnumerator<T>`, which `for` uses, and
`IParsable<T>`, with its static `Parse`. `library_interfaces` declares
them from their files when the `Program` is made, with symbols and
signatures, as if they were written in your program, so implementing them,
fitting them and inferring with them work as for any interface. A List, a
String and a Range are `IEnumerable` of their elements, and a number, a
Bool and a Char are `IParsable` of themselves, because their files say so
after the `:`: `library_supertypes` reads those bases for
`direct_supertypes` in `relations.rs`.

A library function that can fail is marked `throws` like one of yours:
`Int.Parse` and the `Parse` of every type of `IParsable<T>`, and
`Char.FromCode`. What they throw, word for word, is the interpreter's
(`faults.rs`).

Two kinds of members belong to the language rather than to a type of the
library, so they stay in Rust: the methods of a result, `OrElse`,
`OrThrow` and `MapError` (`result_member`), and the `ToInt` and `FromInt`
every enum has.

The enums of the library are declared in the files too, and `open enum`
says one is open: a later version may give it more values (spec chapter
13). `library_enums` sets `ClassInfo::is_open` from it. Only a declaration
file can write `open`, so only the library sets it. The v1 library
declares no enum yet; the unit tests add two of their own,
`TestOpenKind` and `TestClosedSide`, from a declaration source of their
own (`TEST_ENUMS` in `library.rs`), so the rule is tested already.

### Overloads

Phase A cannot compare parameter types, which are only known after phase
B, so it keeps every function or method of the same name, as overloads of
the first one (`Program::overloads`); lookup finds the first, and a call
expands it to all of them. Phase C then reports two overloads with the same
parameter types (E0018), and `overloads.rs` picks the overload of each call
the way C# does: the ones that take this many arguments, then those every
argument fits, then the one that fits best, where an exact type beats a
conversion. To compare the overloads it types the arguments once without
reporting anything, since an argument such as `[]` has a type only once its
parameter is known; the chosen overload then checks them again, the normal
way.

### Numbers, properties and the rest

`numbers.rs` gives a number literal the sized type it is used as (`200` as
a Byte), and keeps arithmetic between equal types. `properties.rs` checks
the accessors of properties and indexers, and who may assign them.
`switch.rs` checks the patterns of a `switch` and of `is`: a type
pattern must name a type the value can have while the program runs
(E0082, worked out with `fits` in both directions, plus the interfaces a
derived class could add), an arm must not come after one that already
takes all its values (E0083), and a `switch` with a type pattern must
take every value (E0084); its binding gets the tested type. It also
reports the enum values a `switch` leaves out (W0011), or, over an open
library enum, a missing `_` (E0077), and `enums.rs` the values of each enum. `initializers.rs` checks
`new T { ... }` (the fields that would get no value, E0068, are a
question of flow: phase D checks them), and
`format.rs` the placeholders of a format template known at compile time
(E0069). A constant expression such as `MAX * 2` adapts to a sized type
like a literal: `numbers.rs` works out its value from the constants it
uses.

`Bazzulto` is a namespace too (`Program::library_namespace`), so a
qualified name such as `Bazzulto.Console` reaches the library's type even
where a declaration of your own hides the bare name.

## Flow analysis

Phase C checked each piece of code where it is written. Some questions
need more than that:

```bazz
var label: String
if big { label = "big" }
Console.WriteLine(label)
```

Every line is well typed. But when `big` is false, nothing assigns
`label` before it is read. To see that, the checker must follow the
**paths** through the code: the ways it can run, branch by branch. That is
phase D, in `flow.rs`, with the fields of objects in `flow/fields.rs`.

### The state on the walk

Phase D walks every body again, in the order the code runs, and carries a
**state** (`State`) along:

- `reachable`: can any path get here? After `return`, `throw`, `break` or
  `continue`, none can.
- `unassigned`: the variables that may have no value yet, on at least one
  path. `var label: String` puts `label` in; `label = "big"` takes it out.

A read of a variable still in `unassigned` is E0013. Where paths split,
each one gets a copy of the state; where they join again, `State::join`
merges them: a variable may be unassigned after the join when it may be on
any path that gets there. A path that cannot get there does not count,
which is how a branch that ends with `return` stops mattering.

Why is a set of maybe-unassigned variables all it takes? In Bazz an
assignment is a statement, never an expression. The one exception is a
pattern's variable: `shape is Circle c` gives `c` its value, but only
where the test is true. So a condition is walked by `Flow::condition`,
which returns two states, one for when it is true and one for when it is
false: `!` swaps them, `a && b` walks `b` with the true state of `a`,
and `a || b` with its false state. A variable bound in `b` stays
unassigned on the path that skipped `b`. `if` starts its block with the
true state and its `else` with the false one; reading the variable where
it may be unassigned is E0085 instead of E0013, with words for patterns.
The arms of a `switch` and a `try` expression read, and assign nothing
that outlives them.

```mermaid
flowchart LR
    test["shape is Circle c"] -->|true| assigned["c assigned"]
    test -->|false| unassigned["c unassigned"]
    assigned --> then["if block"]
    unassigned --> other["else block: reading c is E0085"]
```

```mermaid
flowchart TD
    before["state before"] --> ifs{"if"}
    ifs -->|then| then["then block"]
    ifs -->|else| other["else block, or nothing"]
    then --> join1["join: unassigned on either path"]
    other --> join1
    join1 --> loop{"for / while"}
    loop -->|"runs zero times"| join2["join with every break"]
    loop -->|"runs"| body["body, from the state before the loop"]
    body -->|break| join2
    join2 --> start["state before the try"]
    start --> block["try block"]
    start -->|"an exception, at any line"| catch["each catch"]
    start --> finally["finally"]
    block -->|"normal end"| join3["join"]
    catch --> join3
    join3 --> after["after: plus what the finally assigns"]
    finally --> after
```

Each construct, the way `Flow::statement` handles it:

- **`if`**: the two branches start from the same state and join after
  the `if`. With no `else`, the state before is the other branch.
- **Loops**: the body may run zero times, so the state after the loop
  joins the state before it with the state of every `break`
  (`Exit::Loop` collects them). The body is walked once, from the state
  before the loop: an assignment only takes a variable *out* of
  `unassigned`, so a later round can only know more than the first. That
  makes one walk enough, with no need to repeat until nothing changes.
  `while true` has no path out but its `break`s.
- **`try`**: an exception can leave the block at any line, even the first.
  So each `catch` and the `finally` start from the state *before* the
  `try`, as C# does. After the statement come the block and the
  `catch`es that end normally, plus what the `finally` assigns. A
  `return` or `break` inside the `try` goes through the `finally` too:
  `through_finally` gives it what the `finally` assigns, or drops it when
  the `finally` never ends.
- **Lambdas**: a lambda is a body of its own, with its own `return`s and
  loops. It may run whenever it is called, so its body starts from the
  state where it is written: what it reads must have a value there. What
  it assigns is forgotten when it ends, since it may never run.

### Missing returns, jumps and `defer`

The same walk answers three more questions, at no extra cost:

- **E0078**: a function, method, `get` or lambda with a result whose state
  is still `reachable` at its closing `}` has a path that returns nothing.
- **E0079**: `break` and `continue` look for the innermost loop in the
  `Frame` of the body they are in. A lambda has a frame of its own, so a
  loop around it does not count. A jump out of a `finally` is E0076 of
  phase C, and is not reported twice.
- **E0080**: `defer` in the frame of the script, which has no function to
  return from.
- **W0012**: `Flow::statements` warns at the first statement of a block
  it walks while the state is not `reachable`. It warns once: the
  statements after it are unreachable for the same reason, and so is a
  nested block that starts unreachable. `Flow::cause` remembers what ended
  the path (`return`, `throw`, `break`, `continue`, an endless
  `while true`) for the message. A jump out of a `finally` is already
  E0076, so it is not taken to end the path, and no warning follows it.

### Variables of the script

A function, a method or a class may read a variable of the script. But
whether the script assigned it before the call is a question about the
order of the whole run, which the walk of one body cannot answer. So every
declaration body starts with the script's variables that have no value in
`unassigned` (`Flow::fresh`, filled from `Flow::script_unvalued` while
the script is walked first): reading one there is E0013, unless the body
assigned it itself.

### Fields: what a constructor leaves unset

A field with no initial value must get one before the object is used
(spec chapter 4). An auto property, `Age: Int { get; set; }`, is one too:
its value is a hidden field. `flow/fields.rs` walks each constructor with
the class's own fields and auto properties in `unassigned` from the start. The states where the object is
made (the closing `}`, a `return`, and in a constructor that can fail a
`return` whose value may be `null`) are collected in `Frame::ends`; a field
still unassigned in one of them can be left unset. That is worked out
first for every constructor, quietly, into `Flow::leaves_unset`, since a
`new` may come before its class.

Then each `new` is checked against the constructor phase C chose for it
(`Program::constructor_calls`): `new Point()` that can leave `x` unset is
E0013, and `new Point { ... }` that does not list it is E0068. The check is
at the `new`, not at the constructor, because a constructor may leave a
field to an object initializer on purpose. A derived class runs a base
constructor too: the one its `base(...)` chose, or, without one, the one
that takes nothing. That constructor is checked against the fields of
the base (E0013 at `base`, at the word `new` of the constructor, or at
the class name when the class has no constructor).

## What the checker writes back

Later stages need the answers: the interpreter must know which `radius` a
name means. The checker does not write them into the syntax tree. It fills
**side tables** in `Program`, keyed by the place of a name:

| Table | Key | Value |
|-------|-----|-------|
| `resolutions` | the file and span of a name | its `SymbolId`; for a call, the overload chosen |
| `written_types` | the file and span of a written type | its `TypeId` |
| `expression_types` | the file and span of an expression | its `TypeId` |
| `constructor_calls` | the file and span of a `new C(...)`, or of the word `base` | the position of the constructor chosen, in source order |
| `type_arguments` | the file and span of a call of a generic function or method | its type arguments, written or inferred |
| `supertypes` | a class or interface | its bases, in terms of its own type parameters, for type patterns while the program runs |

A constructor has no name, so the overload a `new` chooses cannot go in
`resolutions`; `constructor_calls` holds it instead. The interpreter
([docs/05-interpreter.md](05-interpreter.md)) reads them all.

A declaration is in `resolutions` too, under its own name, so the span of
any name, used or declared, leads to its symbol.

Why a table keyed by span, and not a field in the tree, or an id on each
node? The tree is plain data built by the parser, and it has no ids;
numbering every node for the sake of one later stage would change the
parser. A field filled in later would make every node carry an "unknown
yet" state until the checker ran. A span is already on every name, and no
two names share one in the same file, so (file, span) is a ready-made key.
The tree stays exactly what the parser built.

### Deprecated declarations

Phase E is the shortest. A declaration whose doc comment has a
`- Deprecated` section still works; every use of it gets warning W0013,
whose help line is the section's text (spec chapter 19, "Deprecation").
The phase asks no new questions: it finds the marked declarations, then
reads the answers already written in `resolutions` and
`constructor_calls`. Each entry that leads to a marked symbol, away from
its own declaration and outside other deprecated code, is a use.

The library gets the same rule. Most of it is declared in files the
checker reads like yours, so those uses are in `resolutions` too. The
built-in types, such as `String` and `List`, have no symbols for their
members: phase C writes down each use of a deprecated member in
`Context::library_uses`, and phase E turns those notes into warnings.
`bazz doc` shows the section on the member's page.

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
| E0011 | `var x` with neither a type nor a value | C |
| E0012 | the Error of a result, what a `try` expression gives, is discarded | C |
| E0013 | a variable read before it is assigned, or a `new` or `base(...)` that can leave a field unset | D |
| E0014 | a readonly field is assigned outside its constructor | C |
| E0015 | retired: `.Try()` is gone | - |
| E0016 | a field added to an anonymous object | C |
| E0017 | `new dynamic {}` | C |
| E0030 | `null` where the type is not nullable | C |
| E0031 | a member of a nullable value without a check | C |
| E0032 | a Float where an Int is expected | C |
| E0033 | a `const` not known at compile time | C |
| E0034 | a type argument that does not meet its constraint, or an interface that stands for a type parameter whose constraint has a static method | C |
| E0035 | a member a type parameter's constraints do not provide | C |
| E0036 | an override of a method the class cannot see | C |
| E0037 | the value of a result, what a `try` expression gives, used before its Error is checked | C |
| E0038 | a generic constraint that is not an interface | B |
| E0039 | a static field that is not readonly | C |
| E0040 | an override that changes the visibility | C |
| E0041 | a class or interface inherits from itself | B |
| E0042 | a base that cannot be one there | B |
| E0043 | a value whose type does not fit | C |
| E0044 | the wrong number of arguments or type arguments | B, C |
| E0045 | an operator that does not apply to its operands | C |
| E0046 | a type that cannot be inferred | C |
| E0047 | `new` of an abstract class or an interface | C |
| E0048 | `this` or an instance member where there is no object | C |
| E0049 | an assignment to something that cannot change | C |
| E0053 | `private` at the top level, or any visibility in `main.bazz`; `abstract` or `override` on a method it does not fit | A, C |
| E0055 | an override with no matching base method | C |
| E0056 | a method that replaces a base method without `override` | C |
| E0057 | a class that leaves out a method it must implement | C |
| E0058 | an interface method implemented with another visibility | C |
| E0059 | a constructor that does not call `base(...)` | C |
| E0060 | a namespace of your own inside `Bazzulto` | A |
| E0061 | a call that two overloads fit equally well | C |
| E0062 | a call that no overload fits | C |
| E0008 | an integer literal above the largest Int where no UInt64 is expected | C |
| E0063 | a number literal or constant too large for its sized type | C |
| E0065 | `base.M()` on an abstract method | C |
| E0066 | a `switch` pattern that is not a constant, an enum value, a type or `_` | C |
| E0068 | an object initializer leaves a field with no value | D |
| E0069 | a placeholder with no argument in a known format template | C |
| E0071 | code that can throw where nothing handles the exception | C |
| E0072 | `throw` alone outside a `catch` | C |
| E0073 | a `catch` of a type that is not an Error | C |
| E0074 | a `catch` that can never run | C |
| E0075 | an override or interface implementation that adds `throws` | C |
| E0076 | a jump out of a `finally` | C |
| E0077 | a `switch` on an open library enum with no `_` | C |
| E0078 | a function with a result that can reach its end | D |
| E0079 | `break` or `continue` outside a loop | D |
| E0080 | `defer` in the script | D |
| E0081 | a static interface method called through the interface | C |
| E0082 | a type pattern the value can never match | C |
| E0083 | a `switch` arm that an earlier arm always takes first | C |
| E0084 | a `switch` with a type pattern that leaves values out | C |
| E0085 | a pattern's variable read where its test may be false | D |
| E0086 | a type pattern with `?` | C |
| W0001 | a file's namespace does not match its folder | A |
| W0002 | an import is never used | B |
| W0003 | `internal` on a top-level declaration | A |
| W0004 | a file other than `main.bazz` has no `namespace` line | A |
| W0005 | a name hides a variable of an outer scope | B |
| W0006 | a name that does not follow the naming rule | A, B |
| W0011 | a `switch` on an enum that leaves out a value | C |
| W0012 | code that is never reached | D |
| W0013 | a use of a deprecated declaration | E |

They are registered in [STYLE.md](../STYLE.md#the-code-registry).

W0006 checks every declared name against the naming rule of spec chapter
2. `naming.rs` cuts a name into words (`parse_port` into `parse` and
`port`, `HTTPServer` into `HTTP` and `Server`), writes each word the way the
rule says, and compares: if the result is not the name, the result is the
fix to suggest. One function both checks and suggests, so the two never
disagree.

## How it is tested

Each module has its tests in a file next to it: `collect/tests.rs`,
`lookup/tests.rs` and so on. Most of them describe a small program as a
list of `(path, source)` pairs, so a test reads like a folder, and compare
the diagnostic codes or the rendered text. `tests/programs.rs` checks whole
projects: the shapes project of spec chapter 11 must check without a word,
and a broken one must report each of its mistakes once.

The golden programs in [tests/golden/](../tests/golden/) are checked too.
`bazz check` must print exactly the diagnostics of their `.err` files,
so the programs that run check without a word, and the ones broken on
purpose (`08-compile-checks`, `09-type-checks`, `10-literal-errors`,
`11-feature-checks`, `16-throws-checks` and `19-flow-checks`) must print
exactly their `.err`. The tests of phase C are in `typecheck/tests/`, one
file per topic; those of phase D in `flow/tests.rs`.

The rules the checker implements are in spec chapters
[3](../spec/03-types.md), [4](../spec/04-declarations.md),
[5](../spec/05-statements-and-expressions.md),
[6](../spec/06-classes.md), [7](../spec/07-generics.md),
[8](../spec/08-anonymous-types-and-typeof.md), [9](../spec/09-errors.md),
[10](../spec/10-exceptions.md) and
[11](../spec/11-namespaces-and-visibility.md).
