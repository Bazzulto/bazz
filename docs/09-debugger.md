# The debugger

The pages before this one follow a program from text to a running
machine. This one is about stopping that machine in the middle: looking at
where it is, what its variables hold, and letting it go on one statement
at a time. `bazz debug` does that, for any editor. The reference for
users is [spec chapter 20](../spec/20-building-programs.md#debugging);
this page explains how it works inside.

Here is what you see in an editor. You click the gutter beside line 11 of
this program and press Debug:

```bazz
function Double(n: Int) Int {
  var twice = n * 2
  return twice
}
Console.WriteLine(Double(21))
```

The program runs, stops before `return twice`, and the editor shows
`n = 21` and `twice = 42`. Press Step Over, and it stops at the end of the
function. Everything in this page is what had to exist for that to work.

```mermaid
flowchart LR
    editor["Editor (a DAP client)"] <-->|"Debug Adapter Protocol, JSON messages"| adapter["bazz debug (bazz-cli: debug.rs)"]
    adapter <-->|"Command and Event, over channels"| machine["The machine (bazz-vm: vm/debug.rs)"]
    machine --> program["Your program"]
```

## The Debug Adapter Protocol

Every editor could have its own way to talk to a debugger, and then every
debugger would need a plugin for every editor. The **Debug Adapter
Protocol** (**DAP**) is one shared language instead: the editor sends
requests such as `setBreakpoints`, `stackTrace` or `next`, and the adapter
answers and sends events such as `stopped` or `output`. A program that
speaks DAP, an **adapter**, works in every editor that speaks it as a
**client**: VS Code, Neovim, Helix, Emacs, Zed, JetBrains. That is why
`bazz debug` has no editor-specific code at all.

A message is a JSON object with a header that says how long it is:

```text
Content-Length: 76

{"seq":3,"type":"request","command":"next","arguments":{"threadId":1}}
```

There are three kinds: a **request** from the client, a **response** to
it (`request_seq` says which), and an **event** that nobody asked for.
`debug/json.rs` reads and writes the JSON, because `bazz` has no
dependencies, and `debug/server.rs` reads the framing (`read_messages`)
and handles each request (`Session::request`).

The protocol leaves choices to the client, and `initialize` tells the
adapter which: whether lines and columns count from 0 or 1, and whether a
path is a path or a `file://` URI. The adapter converts at the edge
(`line_in`, `line_out`, `path_in`, `path_out`) and works with 1-based
lines inside. It never assumes what one editor does.

## Who runs where

A session has one process, `bazz debug`, and four threads:

```mermaid
flowchart TB
    subgraph process["bazz debug"]
        reader["reader thread: reads framed messages"] --> inbox
        forwarder["forwarder thread: the machine's events"] --> inbox
        runner["debuggee thread: runs the program, sends what it prints"] --> inbox
        inbox["one channel: Incoming"] --> main["main thread: handles one thing at a time, writes to the client"]
        main -->|"Command"| program["the program's thread, inside the machine"]
        program -->|"Event"| forwarder
    end
    client["client"] <--> reader
    main --> client
```

The main thread owns the output and takes one `Incoming` at a time: a
request, an event of the machine, or the end of the program. Why a channel
and not a loop that reads the client? Because a running program must not
block the adapter, and a client must be able to say `pause` or move a
breakpoint while the program runs. Whatever happens, one thread decides
what to write, so messages never mix.

It connects in one of two ways (`debug.rs`, `run`): the standard input and
output, how most editors start an adapter, or `--port N`, which listens on
`127.0.0.1` for one client. The code after the connection is the same,
because `serve` takes a reader and a writer and does not care which. Only
the local machine is allowed to connect, because a client can launch
programs.

Here is a whole session:

```mermaid
sequenceDiagram
    participant C as Client (editor)
    participant A as Adapter (main thread)
    participant M as Machine (program thread)
    C->>A: initialize (linesStartAt1, pathFormat, ...)
    A-->>C: capabilities
    C->>A: launch (program, args, cwd, env, stopOnEntry)
    A->>M: load, check, compile on a new thread
    M-->>A: Ready (the lines that have code)
    A-->>C: launch response
    A-->>C: event initialized
    C->>A: setBreakpoints (path, lines, conditions)
    A-->>C: breakpoints with their verified lines
    A->>M: settings (shared, no wait)
    C->>A: configurationDone
    A->>M: Command::Start
    M-->>A: Stopped (breakpoint)
    A-->>C: event stopped
    C->>A: stackTrace
    A->>M: Command::StackTrace
    M-->>A: Event::StackTrace
    A-->>C: stack frames
    C->>A: scopes, then variables
    A->>M: Scopes, Variables
    M-->>A: answers
    A-->>C: scopes, variables
    C->>A: continue
    A->>M: Command::Resume
    M-->>A: Output "total 12" and the end of the program
    A-->>C: events output, exited, terminated
    C->>A: disconnect
```

Notice the order of `launch` and `initialized`. The adapter sends
`initialized` only after the program is compiled, so that the first
`setBreakpoints` can be answered with real lines: it already knows which
lines have code (`Event::Ready`). The program does not start until
`configurationDone`, so no breakpoint is set too late to be hit.

The adapter and the machine speak two small enums, `Command` and `Event`
(`vm/debug.rs`), over two `mpsc` channels (`channel`). The VM thread does
not use sockets or JSON: the adapter is the only part that knows DAP, so
another front end could drive the same machine.

Answers come back in the order of the commands. The adapter keeps a queue
of requests waiting (`Session::pending`) and pairs each answer with the
oldest one; that is why a request that needs the machine is refused while
the program runs (`Session::ask` checks `stopped`).

## What the compiler records

To stop between statements, the machine must know where statements start.
To show `twice`, it must know that slot 1 of this unit is called `twice`
and when it exists. The compiler already knows both while it compiles, so
it writes them down beside the instructions (`DebugInfo` in
`vm/bytecode.rs`, one per unit):

| Table | What it holds | Written by |
|-------|---------------|------------|
| `statements` | the instruction where each statement starts, and its span | `Compiler::statement_start`, called from `statement` and at the start of an expression body |
| `locals` | each variable: its symbol, slot, whether a cell holds it, and the instructions between which it is alive (`from`, `to`) | `new_slot` creates it, `define` sets `from`, `open_scope` and `close_scope` set `to` |
| `captured` | the symbols a lambda captures, parallel to the unit's captures | `Compiler::close` |

`Compiled::global_symbols` names the variables of the script by their
global number.

A variable is alive from the instruction *after* the one that stores its
first value, until the end of its block. Slots are never reused (`slots`
only grows), so a slot names one variable for the whole unit and its
scope is just a range of instructions. A block that ends, or a `for` round
that ends, closes the scopes it opened.

```text
unit 1: Double
  statements: pc 0 (line 2), pc 3 (line 3)
  locals:     n    slot 0  alive 0..7
              twice slot 1  alive 3..7
```

Why does a release build drop all of it? These tables only exist to
explain the program to you: they hold positions and names, like the
spans and the names of variables (see [Release and debug](07-executables.md#release-and-debug)).
A release build is for people you give the program to, so
`compile_to_bytecode` clears each unit's `DebugInfo` and the global names
when `options.release` is set. A `.bzc` file without them has nothing to
debug with, and `Bytecode::debug` refuses it with a clear message. The
file's format version went to 3 for this, because the layout of a unit
changed.

## Zero cost when nobody is debugging

A debugger must look at the machine before every instruction. If the loop
did that with an `if debugging` for each instruction, every program would
pay for it, debugged or not. The loop is written once and compiled twice
instead (`vm/run.rs`):

```rust
pub(crate) fn execute(&mut self) -> Run<Value> {
    match self.debugger.is_some() {
        true => self.run_loop::<true>(),
        false => self.run_loop::<false>(),
    }
}

fn run_loop<const DEBUG: bool>(&mut self) -> Run<Value> {
    loop {
        if DEBUG {
            self.debug_instruction();
        }
        // ... fetch, decode, run ...
    }
}
```

`DEBUG` is a **const generic**: a value the compiler knows. In
`run_loop::<false>` the `if DEBUG` is `if false`, so Rust removes it, and
that copy of the loop is what you had before the debugger existed. The
question "is there a debugger?" is asked once, when a loop starts, not
once per instruction. A call that waits in Rust (`wait`) starts a nested
loop and asks again, so a nested loop is also the right copy. Measured
with release builds, `Fib(32)`, a loop of ten million rounds and a million
objects take the same time before and after, within noise.

The debugging copy does its work in `debug_instruction`. First the cheap
part: it reads one atomic (`flags`) and looks up whether a statement
starts at this instruction in a table made when the program started
(`Debugger::starts`). Only when a flag is set or a statement starts does
it take the debugger out of the machine and think (`debug_decide`).

## Breakpoints

A client sends a breakpoint as a path and a line. Inside the adapter this
becomes a file number and a line, and the adapter decides whether it
makes sense (`Session::set_breakpoints`):

```mermaid
flowchart TD
    asked["line 9, from the client"] --> convert["to a 1-based line"]
    convert --> table["the lines of this file that have code, from Event::Ready"]
    table --> found{"a line at or after 9?"}
    found -->|"yes: 10"| verified["verified, line 10"]
    found -->|"no"| unverified["not verified, with a message"]
    verified --> settings["Settings: all breakpoints, shared with the machine"]
```

The nearest line **at or after** the one you asked for is used because
that is where the next statement is: a breakpoint on a blank line or a
declaration header (`function Double(...) {` has no statement of its own)
would otherwise never be hit. The answer carries the line it moved to, so
the editor can draw the dot where it is.

The machine matches by line. The lines with code are the lines of
`DebugInfo::statements`, turned into line numbers once, when the program
starts (`Debugger::new`, using `Lines` so a byte offset becomes a line
without reading the text again). At a statement start, `debug_decide`
looks for a breakpoint of this file and line. Then it asks two more
questions, in this order:

1. The **condition**, an expression evaluated in the top frame
   (`debug_condition`), if the breakpoint has one. False: go on. An error
   in the condition: stop, and say why in the stop.
2. The **hit condition** (`Debugger::hit_allows`): a counter per
   breakpoint that counts the hits the condition let through.

The settings come from the adapter while the program runs. They live in
`Shared` (`Mutex<Settings>` and a flag), and the machine reads them again
when it sees the `SETTINGS` flag.

One more rule: the machine does not stop twice for one line. `Place`
records the frame depth, the unit, the line and the instruction of the
last statement; a statement that starts later on the same line of the same
frame is part of the same step (`Place::continues`). A loop going round
starts at an *earlier* instruction, so it is a new step.

## Stepping

When you step, the machine does not do anything while it runs: it just
changes what counts as a stop. When you resume, `debug_serve` stores a
**mode** and the number of frames at that moment (`frames.len()`):

| Command | Mode | Stops at the next statement start where |
|---------|------|------------------------------------------|
| `next` | `Over(depth)` | `frames.len() <= depth` |
| `stepIn` | `In` | always |
| `stepOut` | `Out(depth)` | `frames.len() < depth` |
| `continue` | `Continue` | never (only breakpoints) |

The frame count is the whole idea. A call pushes a frame, so inside a call
the count is greater than when you left: `Over` ignores those statements,
and so it steps over the call. When the function returns, the count falls
back, and the next statement start stops. `Out` waits until the count is
smaller than where you started, which is the caller. `In` has no
condition, so the first statement of the callee is the next stop.

```text
frames:  script(1)         Total(2)          Double(3)
line 22: var total = Total(numbers)
         next      -> stops at 23  (depth 1 <= 1)
         stepIn    -> stops in Total, depth 2
                      next at depth 2 skips Double's statements (3 > 2)
                      stepOut at depth 3 stops in Total again (2 < 3)
```

Frames are real: the machine keeps them in `Machine::frames`, including
the ones Rust code waits for (`wait` pushes an entry frame on the same
`Vec`), so the count is right even for a lambda called by `Map`.

## Pause and Ctrl-C

`pause` arrives while the machine runs, on another thread. The adapter
calls `Shared::pause`, which sets a bit in an atomic. The debugging loop
reads that atomic before every instruction, not only at statements, so
even `for i in 0..1000000000 {}`, which has no statement in its body,
stops. The same flag word carries `terminate`, which ends the program: the
machine unwinds its thread with the payload `Environment.Exit` uses
(`Exit`), so no `finally` runs.

Ctrl-C is the program's own business. `Environment.OnInterrupt` installs a
signal handler that writes the number into an atomic (`signal.rs`), and
the machine looks at it at its safe points (`deliver_signal`). Under
`bazz debug` nothing changes: a `SIGINT` that reaches the adapter process
sets the same atomic and the program's handler runs, then the program ends
with 130 and the client gets `exited`. An editor does not usually send
signals; it sends `terminate`.

Two things would otherwise break the protocol, because `bazz debug`'s
standard input and output carry it:

- **Standard input.** A program that reads it would eat the client's
  messages. Under a debugger `Console.ReadLine` sees an input that has
  ended (`read_until_newline` in `console.rs`).
- **Child processes.** A child that inherits the standard streams would
  write into the protocol. `child::detach_standard_streams` makes a child
  that the program does not redirect get no input and no output
  (`Stdio::null`).

What the program prints goes to the adapter, not the terminal: the
machine's `out` is a writer that turns each piece into an `Event::Output`
(`Forward` in `server.rs`), and the standard error goes through the
debugger too (`Debugger::output`). The machine flushes `out` before it
reports a stop, so what the program printed shows before the stop.

## What a stop shows

When the machine stops, the program's thread does not return anywhere. It
waits, inside `debug_serve`, for commands, and answers each with the
machine in front of it, until a `Resume` arrives. That is why the machine
can look at the stack and the heap without copying them: nothing moves.

```mermaid
flowchart TD
    stop["debug_serve: send Stopped, flush output"] --> wait["wait for a Command"]
    wait -->|"StackTrace, Scopes, Variables, Evaluate"| answer["answer with the machine as it is, send an Event"] --> wait
    wait -->|"Resume"| go["set the mode, return to the loop"]
    wait -->|"Terminate, or the client is gone"| exit["end the program"]
```

**The stack.** `debug_stack` walks `Machine::frames` from the innermost.
The frame ids are their positions in that `Vec`. A frame shows the name a
stack trace uses (`code_name`) and the line and column of where it is: for
the top frame, the place of the stop; for the others, the span of the
instruction before their `pc`, which is the call they are waiting in.

**Scopes and variables.** A DAP scope or variable has a number,
`variablesReference`, which the client sends back to expand it. The
machine hands out those numbers (`Debugger::references`, `inspect.rs`): a
`Vec` of what each number means, either a scope of a frame or a value, and
the number is the position plus one. `0` means "nothing to expand".

```text
scopes of frame 2:   Parameters -> 1   Locals -> 2   This -> 3   Globals -> 4
variables of 4:      p       -> 5  (an object, so it has children)
                     numbers -> 6  (a List)
                     total   -> 0  (an Int)
variables of 5:      x -> 0, y -> 0
```

The list is **cleared at every stop** (`debug_serve` clears it first). A
number belongs to one stop: after `continue` the values may be gone, or
changed, or collected by the garbage collector, and a number that the
client kept from before would point at something else. A client asks again
after every stop, as the protocol says it must.

What a variable shows is made without running your code (`inspect.rs`).
`summary` writes one line: scalars as they are, a String in quotes, a
List as `[1, 2, 3]`, an object as its type and first four fields. A
`ToString` you wrote is not called, because calling it would run your code
in the middle of a stopped program, could throw, and could change the
state you are looking at. `children` lists what you get by expanding:
the fields of an object (from the same `shown` list `ToString` uses), the
elements of a List or tuple, the entries of a Dictionary (the library keeps
them in a `State::Table`), the items of a Queue, Stack or Set. The
variables a frame can see (`visible`) are its parameters and locals whose
scope contains the `pc`, then the cells its lambda captured, found through
`DebugInfo::captured`. A variable in a cell is read through the cell.

## Evaluate

`evaluate` and the conditions of breakpoints read an expression in a
frame. The obvious plan is to give the text to the compiler, but the
compiler cannot do it here. It needs the checked syntax tree and the
checker's tables (`resolutions`, `expression_types`) to know what a name
means, and a program loaded from a `.bzc` file has neither: it holds only
instructions (see [what the machine needs](07-executables.md#what-the-machine-needs)).
Even with the tree, a fragment would have to be checked against the
variables of a running frame, which the checker has no notion of.

So the debugger reads the expression itself, in `debug/expression.rs`: a
tokenizer and a recursive-descent parser, like the one in
[the parser](03-parser.md), that evaluates as it parses. Names are looked
up in `visible`, then `this` and its fields, then the globals. It handles
literals, names, `a.b`, `a[i]`, `Length` and `Count`, the arithmetic and
comparison operators, `&&`, `||` and `!`, and parentheses. The results are
`Val::Value` (a value the program holds) or `Val::Text` (a String made
while evaluating, which is not on the heap).

Why `Val::Text` and not a new String object? Allocating on the heap can
start a garbage collection, and the Rust code of the evaluator holds
values the collector cannot see. By never allocating, evaluation cannot
break the heap, and a stopped program cannot change by being looked at.
For the same reason it calls no method and no computed property: a method
runs your code, and `evaluate` promises it does not.

## Exceptions

An exception travels as a Rust `Err` until the loop sees it and unwinds
(see [the VM](06-vm.md#exceptions-and-unwinding)). The debugger needs to
stop *before* unwinding, while the frames that threw are still on the
stack. The debugging loop calls `debug_exception` at the one place where
an instruction's `Err(Stop::Throw)` is first seen, before `unwind`:

```rust
Err(Stop::Throw(thrown)) => {
    if DEBUG {
        self.debug_exception(&thrown);
    }
    self.unwind(thrown)
}
```

It decides whether the exception will be caught by asking whether the
machine has any handler (`!self.handlers.is_empty()`), and stops if it is
not (an *uncaught* exception, always) or if the client asked for all
exceptions (`Settings::caught`, set by the `all` filter). The stop's text
is `IndexError: ...`, with `uncaught` in front when nothing will catch it
(`describe_thrown`).

An exception can cross several loops, because a native function that
waits for Bazz code (`wait`) runs a loop of its own and passes the
exception on with `?`. Each loop would see it. `Debugger::reported`
remembers the address of the last `Thrown` stopped at, so the client sees
one stop.

## What it does not do

Every limit has a reason:

- **The program has no standard input.** The adapter's own input carries
  the protocol. The way around is the client's terminal (`runInTerminal`),
  which would put the engine in another process; `bazz debug` runs the
  program inside itself, so that it works the same in every client.
- **A child process gets no output of its own** unless the program
  redirects it, for the same reason: it would write into the protocol.
- **`evaluate` calls no method.** It would run your code (see above).
- **Fatal errors do not stop.** A full call stack or exhausted memory ends
  the program by unwinding Rust's stack (`Machine::fatal`, `&self`), with
  no frame left to look at; the failure is printed as usual.
- **A line is a step.** A statement that starts on the line you are on
  does not stop, so a loop written on one line is one step.
- **Rethrown exceptions** stop at the `Rethrow`, not where they were first
  thrown, because the machine has dropped the handler by then.
- **Only one thread**, because Bazz has one thread of execution.
- **No `setVariable`, logpoints or `attach`.** `bazz debug` starts the
  program itself; the machine has nothing that changes a value on behalf
  of a client yet.

## Where to read next

- `crates/bazz-vm/src/vm/debug.rs`: the machine's side, from `channel` to
  `debug_serve`.
- `crates/bazz-vm/src/vm/debug/inspect.rs` and `expression.rs`: what a
  stop shows.
- `crates/bazz-cli/src/debug/server.rs`: the adapter, `Session::request`.
- `crates/bazz-vm/src/vm/debug/tests.rs` and `crates/bazz-cli/tests/debug.rs`:
  the same things as examples, run against the machine and over the
  protocol.
