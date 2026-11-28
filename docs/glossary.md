# Glossary

**Associativity.** Which side groups first when two operators have the same
precedence. `-` is left-associative: `a - b - c` is `(a - b) - c`.

**AST (abstract syntax tree).** The program as nested data, built by the
parser. "Abstract" because it keeps the meaning and drops the punctuation.

**Back end.** The part of the compiler that runs the program or produces
code: the interpreter, the virtual machine or the native code generator.

**Backtracking.** Trying to read the code one way, and going back to try
another if it does not fit. The parser does it for `<` after a name.

**Bidirectional type checking.** Checking where a type can flow both ways: up
from the parts of an expression, or down from the place it goes. It is how
`[]` and the parameters of a lambda get their types.

**Binding power.** A number per operator that says how tightly it holds its
operands. Higher binds tighter: `*` has more than `+`.

**Bytecode.** A list of simple instructions for a virtual machine, such as
`push 2` or `multiply`. Simpler and faster to run than a tree.

**Checker.** The stage that checks the program makes sense: names exist,
types match, the language rules hold.

**Contextual keyword.** A word that is special only in one place, like `as`
in an import. Everywhere else it can be used as a name.

**Cycle.** A path in a graph that leads back to where it started: two
namespaces that import each other, or a class that inherits from itself.

**Depth-first search.** Exploring a graph by following one path as deep as
it goes before trying the next. The checker uses it to find cycles.

**Diagnostic.** A message about a problem in the program: a code, a message,
a position and a hint.

**Doc comment.** A `///` comment right before a declaration: its
documentation, in Markdown, kept by the compiler with the declaration.

**Enum.** A type with a fixed list of named values, such as
`enum Color { Red, Green, Blue }`, each backed by an Int.

**Error recovery.** Carrying on after a mistake, so one error does not hide
the others.

**Expected type.** The type the place an expression goes to asks for: the
written type of a `var`, the type of a parameter. The checker passes it down
to the expression.

**Flow narrowing.** A variable's type becoming narrower after a check: after
`if nick != null`, a `String?` is a `String`.

**Front end.** The lexer, parser and checker: the part that understands the
program.

**Garbage collector (GC).** The part of the runtime that frees memory no part
of the program can reach anymore.

**Grammar.** The rules that say how a language is written: a `while` is the
word `while`, an expression, then a block.

**Indexer.** A member declared as `this[key: K]: V` that makes `c[i]` work
on objects of a class.

**Interning.** Storing each distinct value once and handing out a number
for it, so two values are equal exactly when their numbers are. The
checker interns types.

**Interpreter (tree-walking).** A program that runs another program by
visiting its syntax tree node by node.

**Invariance.** A generic type fits only with the same type arguments: a
`List<Circle>` is not a `List<Shape>`.

**Keyword.** A word reserved by the language, such as `if` or `class`. It
cannot be used as a name.

**Lexer.** The first stage: it groups characters into tokens. Also called a
scanner or tokenizer.

**Lookahead.** Looking at the next tokens without consuming them, to decide
which rule to follow.

**Maximal munch.** The lexer rule "always take the longest token you can",
so `>=` is one token, not `>` then `=`.

**Multi-pass.** A compiler that reads the program more than once, each
reading (a phase) building on the one before.

**Name resolution.** Working out which declaration each name refers to.

**Native code.** Machine instructions the processor runs directly.

**Overload.** One of several functions or methods that share a name and
differ in their parameter types. A call picks the one that fits its
arguments best.

**Panic mode.** The parser's state after a syntax error: it stays quiet
until it reaches a `;` or `}`, so one mistake is reported once.

**Parser.** The stage that turns tokens into a syntax tree, following the
grammar.

**Pratt parsing.** A way to parse operators with one loop and a table of
binding powers, instead of one function per precedence level. Also called
precedence climbing.

**Precedence.** Which operator is applied first: `a + b * c` is
`a + (b * c)` because `*` has higher precedence than `+`.

**Property.** A member read and assigned like a field, whose `get` and
`set` accessors decide what it holds: `Name: String { get; set; }`.

**Qualified name.** A name with its namespace in front: `Net.Stream`,
`MyApp.Net.Stream`.

**Recursive descent.** A way to write a parser with one function per
grammar rule; a rule that contains another calls its function.

**Runtime.** The code a running program needs that you did not write: the
garbage collector, the built-ins, panic handling.

**S-expression.** The notation `(+ a (* b c))`: every node is written as
`(what its-parts...)`. The tests print syntax trees this way.

**Scope.** The part of a program where a name is visible. A variable's
scope runs from its declaration to the end of its block.

**Scope chain.** The scopes around a place in the code, innermost first.
Lookup walks it outwards.

**Script.** The top level of `main.bazz`: its statements run from top to
bottom.

**Shadowing.** A name in an inner scope that hides the same name of an
outer scope.

**Side table.** A table kept next to the syntax tree, keyed by the place of
a node, where a later stage writes what it found out.

**Span.** A token's or node's position in the source file: where it starts
and where it ends.

**Struct.** A value type: assigning it or passing it copies it, and two
are equal when their fields are.

**Substitution.** Replacing type parameters with types: `List<T>` with
`T = Int` is `List<Int>`.

**Symbol.** One thing a name can stand for: a class, a function, a field,
a parameter, a local variable, a namespace.

**Synchronize.** After a syntax error, skip tokens to a place where parsing
can start fresh: the next `;`, or the `}` of the current block.

**Token.** The smallest piece of a program that means something: a keyword,
a name, a number, an operator.

**Type argument.** The type that fills a type parameter: the `Int` in
`Box<Int>`.

**Type checking.** Making sure every value has a type that fits where it
is used.

**Type inference.** Working out a type the programmer did not write, as in
`var x = 5` (x is an `Int`).

**Unification.** Lining up two types to find what their unknown parts must
be. A generic call uses it to infer its type arguments.

**Virtual machine (VM).** A loop that runs bytecode instructions one by one.

**Visibility.** Who may see a declaration: `private`, `protected`,
`internal` or `public`.
