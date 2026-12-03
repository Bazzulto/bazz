# The interpreter

The checker said your program makes sense. Now it has to run. This page
explains the first way Bazz ran a program: a **tree-walking
interpreter**, a function that visits the syntax tree node by node and
does what each node says.

Step 2 replaced it with a bytecode virtual machine, explained in [The
virtual machine](06-vm.md). Read this page first anyway, for two reasons.
The tree-walker is the simplest way to see what running a program means,
and the VM does exactly what it did, faster. And most of what this page
explains is still there, shared by the VM: values and objects, how an
object is built, generics, the heap and its garbage collector, faults,
fatal errors and the library. Where the VM works differently (variables,
calls, unwinding, the roots), this page says so and points to the next.

```bazz
var total = 0
for p in [2, 3, 5] {
  total += p
}
Console.WriteLine("sum = {total}")
```

To run `total += p`, the interpreter reads `total`, reads `p`, adds them,
and stores the result back in `total`. That is all a tree-walker is. The
interesting parts are around it: where values live, how a call works, how
an exception finds its `catch`, how `T.Parse` finds the class `T` stands
for, and who frees the memory.

The code that stayed is in `crates/bazz-vm/src/vm/`. The tree-walker's
own code (`interpreter.rs`, with `statements.rs`, `expressions.rs` and
`calls.rs`, which the names below point to) is in the git history, up to
the commit that replaced it.

## The checker already did the thinking

The interpreter never looks a name up by its text. The checker wrote the
answer to every question into side tables in `Program`
([The checker](04-checker.md#what-the-checker-writes-back)):

- `resolutions`: which symbol each name is, and which overload a call
  chose;
- `constructor_calls`: which constructor a `new` chose;
- `type_arguments`: the type arguments of each call of a generic function;
- `expression_types`: the type of every expression;
- `symbol_types` and `signatures`: the types of variables, parameters,
  fields and functions.

So when the interpreter meets the name `total`, it asks
`resolutions[(file, span)]` and gets a symbol: "variable 12". It never
asks "is there a `total` in this scope, or the one around it?".

```mermaid
flowchart LR
    tree["Syntax tree"] --> interpreter["Interpreter"]
    tables["Program: resolutions, constructor_calls, expression_types"] --> interpreter
    interpreter --> heap["Heap and GC"]
    interpreter --> out["stdout"]
    interpreter -.->|uncaught exception, fatal error| err["stderr: message and stack trace"]
```

There is one question only the running program can answer: which class an
object really has. `s.Area()` was resolved to the `Area` of `Shape`, but
the object in `s` may be a `Circle`, which overrides it. Finding the
override is called **virtual dispatch**, and `dispatch` in `calls.rs`
does it: it starts at the object's own class and walks up its bases to the
first method with that name and the same parameter types. The VM still
calls it.

## Values and objects

A variable holds a `Value` (`value.rs`). A value is small and can be
copied freely: a number, a Bool, a Char, `null`, an enum value, a `Type`,
or a **handle** to an object on the heap.

Everything bigger lives on the **heap** as an `Object` (`object.rs`):
Strings, Lists, tuples, objects of your classes, anonymous objects,
Errors, closures. The value holds only the handle, the number of the
object's slot. Two variables with the same handle hold the same object;
that is what "a reference" means in Bazz.

Every object that holds other values also knows its type, as a `TypeId`
of the checker: a `List<Int>`, a `Point`. This is the header spec chapter 8
speaks of. `typeof` reads it, and so does `ToString`, to print
`Point { x: 3, y: 4 }`.

A **struct** is a value type: assigning it copies it (spec chapter 6). The
interpreter keeps a struct on the heap like any object, and copies it
every time it is stored: in a variable, a field, a parameter or a List
(`store`, now in `vm/values.rs`). That is also where the one implicit
conversion happens: an Int stored where a Float is expected becomes a
Float.

## Building an object

`new Circle(1.5)` makes an object whose slots are all *unset*, then fills
them in the order spec chapter 6 fixes: the base class completely first
(its own initial values, then its constructor body), then `Circle`'s
initial values, then the rest of `Circle`'s constructor. When the
constructor calls `base(...)`, the initial values run right after that
call returns (`invoke` in `calls.rs`).

The object is a `Circle` from the first step, so a method the base
constructor calls is `Circle`'s override, and that override may read a
slot that is still unset. `Value::Unset` marks such a slot; reading it
throws the `UnsetFieldError` "`radius` is read before it is set". No Bazz
value is ever
`Unset`, so nothing else has to know it exists.

## Generic code while it runs

The checker types `Box<T>` once, in terms of `T`. Running, `T` is `Int`
for one object and `String` for another. Two things need to know which:
`typeof(T)`, and the type an object records in its header, so that
`typeof([value])` inside a `Box<Int>` is `List<Int>`.

So each call of generic code keeps its type arguments with it: the
tree-walker put them in its environment, next to its variables; the VM
keeps them in the frame (`generics.rs`): a method of a generic class takes
them from the type of `this` (through the bases, for `class IntBox :
Box<Int>`), and a generic function from `Program::type_arguments`. Every
type the interpreter reads from the checker goes through `concrete`,
which fills them in, interning new types such as `List<Int>` in the
interpreter's own copy of the type table.

## Environments and closures

The VM keeps variables in numbered slots, and a captured variable in a
cell ([Variables: slots, globals, cells](06-vm.md#variables-slots-globals-cells)).
The tree-walker did it with environments, which are easier to see.

The variables of a block lived in an **environment**: a table from symbol
to value, with a link to the environment around it. A call makes a new
environment for its parameters; a block, or one round of a loop, makes one
inside the current one.

Environments are objects on the heap too. That is what makes closures
work:

```bazz
function MakeCounter() () => Int {
  var n = 0
  return () => {
    n += 1
    return n
  }
}
```

The lambda becomes a **closure**: the lambda's code, plus the environment
it was written in. When `MakeCounter` returns, its environment is still
reachable through the closure, so `n` lives on. Each call of
`MakeCounter` makes a new environment, so each counter has its own `n`.

```mermaid
flowchart TD
    closure["Closure"] -->|env| call["Environment of MakeCounter: n"]
    call -->|parent| globals["Environment of the script"]
    next["variable next"] --> closure
```

Each round of a `for` got a new environment, so a closure made in the
loop kept the value of that round: `fs.Add(() => i)` three times gives
functions that return 0, 1 and 2. The VM keeps that promise by giving a
captured variable a new cell each time its declaration runs.

## Statements, expressions and flow

This section is how the tree-walker ran code; the VM compiles the same
steps to instructions ([The compiler](06-vm.md#the-compiler)) and unwinds
in its loop ([Exceptions and unwinding](06-vm.md#exceptions-and-unwinding)).

`eval` computes an expression and returns a value. `statement` runs a
statement and returns a `Flow`: `Normal` to go on, or a jump, `Break`,
`Continue` or `Return(value)`. A loop stops `Break` and `Continue`; a call
stops `Return`.

One thing stops evaluation in the middle of an expression, so it travels
as the error of a Rust `Result`, `Stop`: **an exception** (spec chapters 9
and 10), `Stop::Throw`. Bazz has one way to fail, so this is the only
kind of stop. It travels out of expressions, statements and calls until a
`catch` or a `try` expression takes it ([Exceptions](#exceptions),
below). If nothing does, it leaves `run`, and `bazz` prints it with its
stack trace.

```mermaid
sequenceDiagram
    participant Script
    participant ParsePort
    participant Parse as Int.Parse
    Script->>ParsePort: try ParsePort("http")
    ParsePort->>Parse: Int.Parse("http")
    Note over Parse: Stop::Throw(FormatError)
    Parse-->>ParsePort: the exception goes on
    ParsePort-->>Script: the exception goes on
    Note over Script: the try expression stops it: (null, FormatError)
```

Every call ran through one function, `call_body`: it made the
environment, pushed a **frame** (the record of one running call: what
runs, for a stack trace, its environment, its file, its result type, its
deferred calls), ran the body, ran the deferred calls last first, and
popped the frame. The deferred calls run on the way
out of an exception too; one that throws replaces the exception going on,
and the others still run. In the VM, `enter` and `finish` (`vm/calls.rs`)
are the two ends of a frame, and `finish` runs the deferred calls.

`defer` is why a call has two halves: the callee and the arguments are
evaluated when the `defer` line runs, and the prepared call (`Prepared`)
waits in the frame until the function returns.

## The heap and the garbage collector

A program makes objects all the time and never frees them. The
**garbage collector** (GC) does: it finds the objects no part of the
program can reach any more, and frees them. The heap (`heap.rs`) uses
the oldest design there is, **mark and sweep**:

1. **Mark.** Start from the **roots**, the values the program can name
   directly, and mark every object they lead to, following the handles
   inside objects too.
2. **Sweep.** Every object left unmarked is garbage. Free its slot, and
   reuse it for the next object.

```mermaid
flowchart LR
    roots["Roots: value stack, frames, globals, statics"] --> a["Instance"]
    a --> b["List"]
    b --> c["String"]
    x["Closure"] --> y["Cell"]
    y --> x
    style x stroke-dasharray: 5 5
    style y stroke-dasharray: 5 5
```

The dashed pair points at each other, but no root leads to it, so it is
never marked, and both are freed. Counting references, the way `Rc` does
in Rust, would keep them forever: each one is still referenced. That is
why the heap works with handles and a collector from the first day, and
not with `Rc<RefCell<...>>`.

### The roots

The VM's roots are listed in [The roots of the garbage
collector](06-vm.md#the-roots-of-the-garbage-collector): its value stack
replaced the shadow stack and the environments below. The tree-walker's
roots were:

- the environment of every frame (each one leads to the ones around it);
- the deferred calls waiting in the frames;
- the variables of the script;
- the `static readonly` fields and constants already computed;
- the exceptions **in flight** while a `finally` or a deferred call runs
  (`in_flight`), and the ones the running `catch` blocks caught
  (`caught`): between its `throw` and its `catch`, an exception lives only
  in a Rust `Result`, where the collector cannot see it;
- the **shadow stack**.

The shadow stack solves the hard case: a value half way through an
expression. In `[MakeList(), MakeList()]`, the first List exists only in a
Rust variable while the second call runs, and that call may collect.
So every value an expression produces is pushed on the shadow stack, and
the stack is cut back when the statement, or the call, that made it ends.
A value that must outlive that point has been stored somewhere the roots
reach, or is the result of the call, which is pushed again.

A test runs every golden program with a heap that collects before every
allocation (`Heap::stressed`): a value the runtime forgot to root is
freed at once, and its next use stops the test. That test runs the VM
now.

### When it runs

Collecting costs time proportional to the live objects, so it should not
run on every allocation. The heap counts the objects allocated since the
last collection, and asks for one when the count reaches a **threshold**:

- the first threshold is `INITIAL_THRESHOLD`, 1024 objects;
- after a collection, the threshold is twice the objects that survived
  (`GROWTH_FACTOR`), and never less than the first one.

A program with a lot of live data collects rarely; one with little
collects often, but each collection is cheap. The total work stays
proportional to the allocations. The count is of objects, not bytes: a
List of a million elements counts as one, which is simple and good enough
for now.

The heap only asks (`wants_collection`); the interpreter collects in
`allocate`, the one place every object is made, because only it knows the
roots.

## Exceptions

The VM finds a `catch` with handlers instead
([Exceptions and unwinding](06-vm.md#exceptions-and-unwinding)); what an
exception is, what a fault is and how a trace is built did not change.

In the tree-walker, an exception was `Stop::Throw`, and Rust's `?` did the
hard part:
every expression and statement that meets an error passes it to its
caller, so the exception leaves the code it was thrown in without any
machinery of its own. This going out, call after call, is **unwinding**.
`exceptions.rs` holds the few places that look at it on its way:

```mermaid
flowchart TD
    thrown["throw, or a fault of the library"] --> stmt["statements: ? passes it on"]
    stmt --> tryblock{"a try statement around?"}
    tryblock -->|"a catch fits"| catch["run the catch: stopped"]
    tryblock -->|"no catch fits"| finally["run its finally, then go on"]
    tryblock -->|no| call["call_body: run the deferred calls, then go on"]
    finally --> call
    call --> tryexpr{"a try expression around?"}
    tryexpr -->|yes| result["a result, (T, Error): stopped"]
    tryexpr -->|no| script{"left the script?"}
    script -->|yes| uncaught["Failure::Uncaught, printed with its trace"]
    script -->|no| stmt
```

What is thrown is a `Thrown`: the exception, and its **stack trace**,
taken when it was thrown (`Machine::trace`): one line per frame, the
innermost at the place of the throw, every other one at the place where
it called the next. Each frame keeps that place in `Frame::site`, which
a new frame sets from `Machine::at` when its caller makes the call, and
names what it runs with a `Code`, so the trace can say `Stack.Pop` or `a
lambda`. `throw` alone throws again the exception of the innermost `catch`
running, kept in `Machine::caught`, with the trace it had.

The library throws its own exceptions, the **faults**, from places that
only read the heap, such as an index outside a list, and from its
functions marked `throws`, such as `Int.Parse` on a text that is not a
number. So a fault travels as a `Fault`, a class and a message, and
becomes an Error object on the heap only when a `catch` or a `try`
expression needs one (`materialize`). Every fault lives in `faults.rs`,
one function per message, and spec chapter 10 lists them word for word,
with their classes and where each one points. What each `Parse` reads is
`numbers.rs`, `parse`: one function for every type of `IParsable<T>`.

A result, what a `try` expression gives, is an ordinary `Object::Tuple`
of the values with the Error last, or the bare Error (or `null`) of code
that gives nothing. Only the checker tells it from a tuple you write.
`OrElse`, `OrThrow` and `MapError` (`library.rs`, `result_method`) look
at its last item.

## Static methods through a type parameter

`T.Parse(text)` names no class: the class is whatever `T` stands for in
the running call, which the environment knows (`generics.rs`,
`bound_type`). `static_owner` turns the type into the owner of the call:
a class of the program, or a library type such as `Int`. The checker
resolved `Parse` to the interface method, which has no body, so
`static_of` finds what runs: the class's own static `Parse` (searched in
the class and its bases, like an override, by `find_in_class`), or, for a
library type, the native `Int.Parse`. A
message is a promise, like an error code: it never changes meaning. A
fault raised where no span is at hand, such as reading an unset field,
points at `Machine::at`, the expression being evaluated.

An Error object, `Object::Error`, knows its class: `None` for `Error`
itself, or one of the built-in classes. A `catch` takes the exception when
its type is `Error`, or that class.

## Fatal errors

Two failures stop the program with no `catch` and no `finally` (spec
chapter 10): a full call stack and exhausted memory. No Bazz code may run
after them, so they do not travel as a `Result`, which every `finally` on
the way would look at. `Machine::fatal` builds the `Failure` and ends
the Rust stack with `std::panic::resume_unwind`, which prints nothing;
`run` catches it with `catch_unwind` and hands back the failure, and the
heap as it was.

**The call stack is full.** The VM holds its frames to a budget of its
own ([When the call stack is full](06-vm.md#when-the-call-stack-is-full)).
In the tree-walker, every Bazz call was a few Rust calls,
so deep recursion in Bazz was deep recursion in Rust, and a
Rust stack that overflows kills the process with no message. To stop
first, the interpreter must know how big its stack is, and Rust cannot
ask the main thread. So `run` runs the program on a thread of its own,
made with a stack of a size it knows, and only waits for it: the program
has one thread of execution, which is not the main thread.

The size is not picked by `bazz`: it is what the system allows a stack
(`stack.rs`). First the soft stack limit of the process, `RLIMIT_STACK`,
the size the system gives a program's first thread and what `ulimit -s`
shows: Rust's standard library cannot ask for it, so it is read from
`/proc/self/limits` where that file exists, and otherwise from the POSIX
shell, `sh -c "ulimit -s"`. When the limit is `unlimited`, a quarter of
the machine's physical memory (`/proc/meminfo`, `sysctl -n hw.memsize`
or `getconf`). When nothing answers, the stack Rust gives any new thread:
`RUST_MIN_STACK`, or the standard library's documented 2 MiB. It is
asked once per process.

The thread notes the address of a local of its first function, and
`check_stack` compares it with the address of a local of its own: a stack
is one block of memory, and the distance is how much of it is used. Past
seven eighths of the stack, the call stack is full: the eighth kept free
is room for the Rust code that runs between two checks, and grows with
the stack. The tree-walker checked before every call, and showing or
comparing a value checks before every nested element, since a List can
hold itself. The depth this allowed depended on the stack and on how much
a call took: with the usual limit of 8 MiB, about 250 calls of a simple
recursive function in a debug build of `bazz` and about 1350 in a release
build. The VM holds its own frames to the same seven eighths, which
allows about 25 000 calls, through constructors, accessors and the
callbacks of the library as much as through plain calls. It checks the
Rust stack where Rust code still waits for Bazz code ([Calls that still
wait in Rust](06-vm.md#calls-that-still-wait-in-rust)).

**Memory is exhausted.** `allocate` asks the heap whether it has room
(`Heap::has_room`): a free slot, or a slot table that can grow, which
`Vec::try_reserve` asks the allocator for without crashing. A handle is a
`u32`, so the heap never holds more than `u32::MAX` objects; a test lowers
that limit with `Heap::limited`.

A String or a List grows too, and Rust's `push` ends the process with a
message of its own when the allocator has no memory to give. So every
place a buffer grows with the program's data goes through
`Machine::push_text`, `copy_text`, `join_texts` or `grow_items`
(`vm.rs`), which ask first with `try_reserve`: joining Strings,
interpolation, `Join`, `Format`, `Upper`, `Lower`, `Split`, showing a
value, and `Add` and the Lists `Map` and `Filter` build. A refusal is the
same fatal error. `Heap::limited` also caps how long a buffer may grow, so
the tests can reach it.

## The library

`Console.WriteLine`, `Int.Parse`, `xs.Map(f)` and the rest of spec
chapter 13 are declared in Bazz, in `library/Bazzulto/*.bazz`, and done in
Rust, in `library.rs`. A library member has no symbol of its own, so the
call arrives with its name and the value before the dot, and the value
says which type's member it is: `Contains` on a String and `Contains` on a
List are two functions. The methods that take a function, such as `Map`,
call it back like any other call.

Which Rust function runs is decided by a key, the type and the member as
the declaration file writes them: `"String.Contains"`, `"List.Contains"`,
`"Error.new"` for a constructor. `library/natives.rs` binds each key to a
function, and `find` looks it up; a member a type does not declare itself
is one of `Object`'s. A test compares the table with
`bazz_check::library::member_keys`, so a member declared without code, or
code bound to a member nobody declared, fails the build's tests before it
can fail a program. The members of the language that no declaration file
holds, the `FromInt` and `ToInt` of every enum and the methods of a
result, are handled before the table is asked.

## What came next

The heap did not know whether a tree or bytecode was running. Step 2 is
the **bytecode** virtual machine: a compiler turns the tree into a flat
list of instructions, and a loop runs them on the same values, objects and
heap. Its roots are its value stack and its frames, which replaced the
shadow stack and the environments. [The virtual machine](06-vm.md)
explains it.
