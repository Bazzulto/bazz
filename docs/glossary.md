# Glossary

**Adapter (debug adapter).** The program that sits between an editor and a debugger and speaks the Debug Adapter Protocol with the editor. `bazz debug` is one.

**Associativity.** Which side groups first when two operators have the same
precedence. `-` is left-associative: `a - b - c` is `(a - b) - c`.

**AST (abstract syntax tree).** The program as nested data, built by the
parser. "Abstract" because it keeps the meaning and drops the punctuation.

**Back end.** The part of the compiler that runs the program or produces
code: the interpreter, the virtual machine or the native code generator.

**Backpatching.** Writing a jump before its target is known, and filling
the target in once the compiler gets there.

**Backtracking.** Trying to read the code one way, and going back to try
another if it does not fit. The parser does it for `<` after a name.

**Bidirectional type checking.** Checking where a type can flow both ways: up
from the parts of an expression, or down from the place it goes. It is how
`[]` and the parameters of a lambda get their types.

**Binding power.** A number per operator that says how tightly it holds its
operands. Higher binds tighter: `*` has more than `+`.

**Binding (of a pattern).** The name after a type in a pattern, the `c`
of `Circle c`: a new variable that holds the value, as that type, where
the pattern matched.
**Build order.** The order in which the projects of a solution are built:
each one after every project it references. It is a topological order of
the graph of references.

**Breakpoint.** A place where the program stops: a line, where a statement starts. It may have a condition, and a hit condition that counts how often it was reached.

**Bytecode.** A list of simple instructions for a virtual machine, such as
`push 2` or `multiply`. Simpler and faster to run than a tree.

**Capabilities.** The list of things a client and a server say they can do, exchanged when an LSP session starts: which position encoding, whether hover can be Markdown, whether completion can use snippets.

**Captured variable.** A variable a lambda uses that is declared outside
the lambda. It lives in a cell, so the lambda and the code around it
share it.

**Cell.** A small object on the heap that holds one captured variable.
The slot of the variable and the closures that capture it all point at
the same cell.

**Checker.** The stage that checks the program makes sense: names exist,
types match, the language rules hold.

**Closure.** A function value that carries the variables of the place it
was written: a lambda plus the cells of the variables it captures (the
tree-walking interpreter kept its whole environment). The variables live
as long as the closure does.

**Contextual keyword.** A word that is special only in one place, like `as`
in an import, or `is` after a value. Everywhere else it can be used as a
name.

**Cycle.** A path in a graph that leads back to where it started: two
namespaces that import each other, or a class that inherits from itself.

**DAP (Debug Adapter Protocol).** The JSON language an editor (the client) and a debug adapter share: requests such as `stackTrace`, answers, and events such as `stopped`. One adapter serves every editor that speaks it.

**Definite assignment.** The rule that a variable must be assigned on every
path that reaches a read of it. The checker follows the paths through `if`,
loops and `try` to check it (error E0013).

**Depth-first search.** Exploring a graph by following one path as deep as
it goes before trying the next. The checker uses it to find cycles.

**Diagnostic.** A message about a problem in the program: a code, a message,
a position and a hint.

**Declaration file.** A `.bazz` file of the library, such as
`library/Bazzulto/String.bazz`, that declares a type's members with their
signatures and doc comments, and no bodies. The checker reads the
library's signatures from these files, `bazz doc` its pages, and bazz-vm
binds each member to the Rust that does it.

**Doc comment.** A `///` comment right before a declaration: its
documentation, in Markdown, kept by the compiler with the declaration.
`bazz doc` turns doc comments into pages.

**Environment variable.** A named text a program gets from the program that started it, such as `HOME`.

**Exit code.** The number from 0 to 255 a program hands the system when it ends; 0 means it went well.

**Extension host.** The process of an editor that runs its extensions. The Bazz extension runs there and starts `bazz lsp` as a child process.

**JSON-RPC.** A way to call a function in another process by sending JSON messages: a request with an `id` is answered by a response with the same `id`; a notification has no answer. LSP uses it.

**Language client.** The part of an editor that speaks LSP to a language server: it sends the text you type and shows the answers.

**Language server.** A program that answers an editor's questions about code (where is the error, what does this name mean, what can I type here) over the Language Server Protocol. `bazz lsp` is Bazz's.

**LSP (Language Server Protocol).** The protocol between an editor and a language server: JSON-RPC messages over a pipe, with a fixed set of questions such as hover, completion and go to definition.

**Frame.** One running call: where its variables start on the value stack and the next instruction to run. The debugger's stack trace is the list of frames, and step over, in and out are decided by how many there are.

**Hit condition.** A rule of a breakpoint about how many times it was reached before it stops, such as `3` or `%5`.

**Member key.** The name of a library member as the type and the member,
`"String.Upper"` or `"Error.new"` for a constructor. bazz-vm binds one
Rust function to each key, and a test checks that the keys and the
declaration files agree.

**Edit distance.** The fewest one-letter changes (add, remove, replace) that
turn one word into another. `refrences` is one change from `references`,
so a message can ask "did you mean `references`?".

**Entry frame.** A frame that Rust code started and waits for, such as a
deferred call: when it returns, the loop gives its result back to that
Rust code. Most Bazz code that Rust code needs, such as the lambda `Map`
calls, runs in the main loop instead, as a frame with an `After`.

**Enum.** A type with a fixed list of named values, such as
`enum Color { Red, Green, Blue }`, each backed by an Int.

**Environment.** In the tree-walking interpreter, the variables of one
block or call while the program ran, with a link to the environment
around it. The virtual machine uses slots and cells instead.

**Error recovery.** Carrying on after a mistake, so one error does not hide
the others.

**Exception.** An Error on its way out of the code that threw it. It
leaves that code, and every call around it, until a `catch` or a `try`
expression takes it; a function that can throw one is marked `throws`.
Bazz has no other way to fail. See spec chapters 9 and 10.

**Exe.** A project that makes a program you run. It starts in its
`main.bazz`, and no other project can reference it.

**Expected type.** The type the place an expression goes to asks for: the
written type of a `var`, the type of a parameter. The checker passes it down
to the expression.

**Fatal error.** A failure no Bazz code can recover from, so it is not an
exception: the call stack is full, or memory is exhausted. It stops the
program at once, with no `catch` and no `finally`.

**Fault.** An exception the library throws: by itself in the middle of an
operation, such as an `IndexError` for an index outside a list, which
needs no `throws`; or from one of its functions marked `throws`, such as
the `FormatError` of `Int.Parse`.

**Finally block.** The block after `finally` in a `try` statement: it
always runs last, whether the block ended, returned or threw.

**Flag and option.** The two kinds of named command-line argument. A flag is
on or off: `--verbose`. An option takes a value: `--limit 5`. A word with
no dash in front is a positional argument. See spec chapter 27.

**Flow narrowing.** A variable's type becoming narrower after a check: after
`if nick != null`, a `String?` is a `String`.

**Frame.** The record of one running call: what runs, the next
instruction, where its slots start on the value stack, its `this`, its
deferred calls, and its `After`: what happens to its result, such as the
next step of building an object.

**Front end.** The lexer, parser and checker: the part that understands the
program.

**Garbage collector (GC).** The part of the runtime that frees memory no part
of the program can reach anymore. Bazz's is a mark-and-sweep collector
over a heap of handles (`crates/bazz-vm/src/heap.rs`).

**Glob.** A short pattern that names many paths: `*.bazz` is every name
that ends in `.bazz`. `Path.Match` tests one path and `Directory.Glob` lists
the matches. It is not a regular expression. See spec chapter 25.

**Graph.** Boxes joined by arrows. The namespaces and their imports form
one, and so do the projects and their references.

**Grammar.** The rules that say how a language is written: a `while` is the
word `while`, an expression, then a block.

**Handle.** The number of an object's slot on the heap. A value holds a
handle, never the object itself.

**Handler.** What a `try` leaves while its body runs: where the code that
takes an exception starts, and how high the value stack was.

**Guard.** The condition after `when` in a `switch` arm:
`Circle c when c.Radius > 1.0 => ...`. The arm is taken only when the
pattern matches and the guard is true.

**Heap.** Where the objects of a running program live: Strings, Lists,
objects of classes, closures.

**Indexer.** A member declared as `this[key: K]: V` that makes `c[i]` work
on objects of a class.

**Instruction.** One step of bytecode, such as `GetLocal 2` or
`Binary Add`: what to do, and its operands.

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

**Library.** A project of code that other projects use. It runs nothing by
itself; what it makes `public` is what the projects that reference it
see.

**Lookahead.** Looking at the next tokens without consuming them, to decide
which rule to follow.

**Mark and sweep.** A garbage collector in two passes: mark every object
the roots lead to, then free every object left unmarked. It frees cycles
too.

**Maximal munch.** The lexer rule "always take the longest token you can",
so `>=` is one token, not `>` then `=`.

**Monotonic clock.** A clock that only counts forward and never jumps; `Stopwatch` reads it.

**Multi-pass.** A compiler that reads the program more than once, each
reading (a phase) building on the one before.

**Name resolution.** Working out which declaration each name refers to.

**Native code.** Machine instructions the processor runs directly.

**Offset.** How far a time zone's clocks are ahead of UTC at one instant.

**Overload.** One of several functions or methods that share a name and
differ in their parameter types. A call picks the one that fits its
arguments best.

**Panic mode.** The parser's state after a syntax error: it stays quiet
until it reaches a `;` or `}`, so one mistake is reported once.

**Parser.** The stage that turns tokens into a syntax tree, following the
grammar.

**Pattern.** What an arm of a `switch`, or an `is` test, compares a value
with: a constant, an enum value, a type, or `_` for anything.

**Position encoding.** What a column counts in an LSP position: UTF-8 bytes, UTF-16 units or Unicode characters. The compiler counts bytes; the server converts.

**Pratt parsing.** A way to parse operators with one loop and a table of
binding powers, instead of one function per precedence level. Also called
precedence climbing.

**Precedence.** Which operator is applied first: `a + b * c` is
`a + (b * c)` because `*` has higher precedence than `+`.

**Process.** A running program. Your program starts one with `Process.Run`
or `Process.Start` and never goes through a shell. See spec chapter 22.

**Project.** A folder of `.bazz` files with a project file,
`App.bazzproj`, that names it and says whether it makes an exe or a
library, and which libraries it references.

**Property.** A member read and assigned like a field, whose `get` and
`set` accessors decide what it holds: `Name: String { get; set; }`.

**Qualified name.** A name with its namespace in front: `Net.Stream`,
`MyApp.Net.Stream`.

**Reference (project).** A line in a project file that names the project
file of a library, so the project can use what the library makes
public.

**Recursive descent.** A way to write a parser with one function per
grammar rule; a rule that contains another calls its function.

**Root.** A value the running program can name directly, such as a
variable: where the garbage collector starts marking.

**Result.** What a `try` expression gives: the values of the code, and
an `Error?` last, which is `null` when nothing failed. Its type, such as
`(Int, Error)`, cannot be written; its Error must be looked at (E0012).
See spec chapter 9.

**Rethrow.** `throw` alone inside a `catch`: it throws again the exception
that `catch` took, with its original stack trace.

**Runtime.** The code a running program needs that you did not write: the
garbage collector, the built-ins, exceptions and their stack traces.

**Safe point.** A moment when the machine is between two instructions or
waiting, so nothing is half done. A signal is handled only at a safe point.
See spec chapter 23.

**S-expression.** The notation `(+ a (* b c))`: every node is written as
`(what its-parts...)`. The tests print syntax trees this way.

**Scope.** The part of a program where a name is visible. A variable's
scope runs from its declaration to the end of its block.

**Scope chain.** The scopes around a place in the code, innermost first.
Lookup walks it outwards.

**Script.** The top level of `main.bazz`: its statements run from top to
bottom.

**Shadow stack.** The tree-walking interpreter's list of values half way
through an expression, kept so the garbage collector treated them as
roots. The virtual machine's value stack replaced it.

**Shadowing.** A name in an inner scope that hides the same name of an
outer scope.

**Signal.** A note the system sends a running program, such as `SIGINT` for
Ctrl-C. A program with an `Environment.OnInterrupt` handler runs it at the
next safe point. See spec chapter 23.

**Side table.** A table kept next to the syntax tree, keyed by the place of
a node, where a later stage writes what it found out.

**Slot.** The place of one variable in a frame, numbered by the compiler,
so a variable is read with `GetLocal 3` and never looked up by name.

**Solution.** A file, `Shapes.bazzsln`, that lists the projects built
together, and which one `bazz run` runs.

**Span.** A token's or node's position in the source file: where it starts
and where it ends.

**Stack trace.** The calls an exception went through, innermost first, each
with the place of the call: what `bazz` prints for an exception nobody
caught.

**Statement start.** The instruction where a statement begins, recorded by the compiler in a debug build. The debugger stops only at these.

**Static interface method.** A method an interface declares `static`: a
promise about the class itself, such as the `Parse` of `IParsable<T>`. A
generic calls it through its type parameter, `T.Parse(text)`. See spec
chapters 6 and 7.

**Struct.** A value type: assigning it or passing it copies it, and two
are equal when their fields are.

**Substitution.** Replacing type parameters with types: `List<T>` with
`T = Int` is `List<Int>`.

**Symbol.** One thing a name can stand for: a class, a function, a field,
a parameter, a local variable, a namespace.

**Synchronize.** After a syntax error, skip tokens to a place where parsing
can start fresh: the next `;`, or the `}` of the current block.

**TextMate grammar.** A JSON file of regular expressions that colors code. It colors by the shape of the text only, so it never knows what a name means; that is the language server's job.

**Time zone.** The rules a place's clocks follow: its offset from UTC and its daylight saving time.

**Token.** The smallest piece of a program that means something: a keyword,
a name, a number, an operator.

**TOML.** A small file format of `key = value` lines, comments and
arrays, made to be read and written by people. Project and solution files
are TOML.

**Topological order.** An order of the boxes of a graph in which every
arrow points to an earlier box. A graph with a cycle has none.

**Type argument.** The type that fills a type parameter: the `Int` in
`Box<Int>`.

**Type pattern.** A pattern that matches a value by its type while the
program runs: `Circle c` matches a Circle, or an object of a class
derived from Circle, and binds it to `c`. Used in `switch` arms and after
`is`.

**Type checking.** Making sure every value has a type that fits where it
is used.

**Type inference.** Working out a type the programmer did not write, as in
`var x = 5` (x is an `Int`).

**TZif.** The file format of the IANA time zone database (RFC 8536).

**Unification.** Lining up two types to find what their unknown parts must
be. A generic call uses it to infer its type arguments.

**Unit.** The bytecode of one function, method, constructor, accessor,
lambda or initial value, or of the script.

**Unwinding.** An exception leaving blocks and calls one by one, on its
way to a `catch`, running every `finally` and deferred call it passes.

**Value stack.** The one stack of the virtual machine: the slots of every
frame, and above them the values its instructions work on.

**Variables reference.** The number a debugger gives a scope or a value that has children, so the client can ask for them. It is valid until the program goes on.

**Virtual dispatch.** Choosing, while the program runs, the method of the
object's own class: the override, not the method of the type written.

**Virtual machine (VM).** A loop that runs bytecode instructions one by one.

**Visibility.** Who may see a declaration: `private`, `protected`,
`internal` or `public`.


**Wall clock.** The clock that says what time it is; it can be set and can jump.
