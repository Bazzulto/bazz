# 19. Stability

You write a program for Bazz 1.0. A year later, Bazz 1.4 is out, with new
library types and better error messages. Your program must still compile,
and still print what it printed. This chapter is that promise: what it
covers, what it leaves out, what a new version may add, and how the
library retires a declaration without breaking you.

Why promise anything? Because code is read and run long after it is
written. If every version could break it, you would stop updating, or stop
writing Bazz. Go made such a promise for Go 1, Rust for its stable
releases, and C# keeps a list of the changes it counts as breaking. Bazz
takes the same road.

## Versions

Bazz has one version number, written `MAJOR.MINOR.PATCH`, as in `1.4.2`.
It is the version of the language, of its library and of the compiler,
`bazz`, together: they ship as one, so they share one number.

```text
$ bazz --version
bazz 1.4.2
```

The number follows [Semantic Versioning](https://semver.org):

- a **patch** (`1.4.1` to `1.4.2`) fixes bugs;
- a **minor** (`1.4` to `1.5`) adds, without breaking;
- a **major** (`1` to `2`) may break: it may remove or change what the
  promise below covers.

The number lives in one place, the `version` of `[workspace.package]` in
the `Cargo.toml` at the root of the repository; every crate takes it from
there, and `bazz --version` prints it. Before 1.0 the major is `0`, and
nothing in this chapter is promised yet: the language still changes as
it is designed. The first release is `0.1.0`.

This reference describes the latest version. What each version changed is
in [CHANGELOG.md](../CHANGELOG.md).

## The promise

**A program that compiles and runs with Bazz 1.x compiles and behaves the
same with every later 1.y.**

"Compiles" means the compiler reports no error for it. "Behaves the same"
means that, given the same input, files, environment, arguments and
seeds, it writes the same output, throws the same exceptions with the
same messages, and ends with the same exit status.

## What the promise covers

- **Syntax.** Every program the grammar accepts stays accepted, with the
  same meaning. No 1.x reserves a new keyword
  ([chapter 2](02-lexical-structure.md#keywords)).
- **The rules of the checker.** A program without errors stays without
  errors: typing, inference, overloads, visibility, the rules of
  `throws`, of `null` and of flow.
- **Semantics.** What each construct does when it runs, as this reference
  describes it.
- **The library.** Every type, member and value of `Bazzulto` and its
  namespaces that this reference describes: its name, its signature
  (parameters, result, nullable or not, `throws` or not) and its
  behavior. A description in this reference is part of the contract: what
  it promises, every 1.y keeps.
- **Exceptions.** Which class the language and the library throw, when,
  and the message, word for word
  ([chapter 10](10-exceptions.md#the-messages)).
- **Error codes.** A code keeps its meaning and is never reused
  ([STYLE.md](../STYLE.md#stable-error-codes)). An error stays an error,
  and a warning never becomes one.
- **Exit codes**, and how a program's end decides its exit status
  ([chapter 16](16-files-and-the-environment.md#exit-codes)).
- **What the library promises to repeat:** the numbers of a seeded
  `Random` ([chapter 15](15-math-and-random.md#seeds-and-determinism)),
  the insertion order of a `Dictionary` and a `Set`
  ([chapter 14](14-collections.md#the-order-of-the-elements)), and how a
  value shows as text ([chapter 3](03-types.md#object)).
- **The commands** `bazz check` and `bazz run`, with `--release` and the
  program's arguments, and `bazz --version`.

## What the promise does not cover

- **Compiler bugs.** If the compiler accepts code this reference rejects,
  a later version reports the error. If a program behaves otherwise than
  this reference says, a later version makes it behave as described. A
  program that relied on the bug changes; one that followed the reference
  does not. Each such fix is listed under "Fixed" in the changelog.
- **The text of diagnostics.** The headline, the label, the help line and
  their layout may get clearer in any version. What stays is the code,
  whether it is an error or a warning, and the rule it enforces. For a
  program with errors, which diagnostics it gets may change too: a later
  version may recover better from a mistake, or name it with a more
  precise code.
- **New warnings.** A minor may warn about code it accepted silently
  before. A warning never stops a program, so this breaks nothing.
- **Performance**: how fast a program runs, how much memory it takes,
  when the garbage collector runs, and how deep a recursion may go before
  the call stack is full
  ([chapter 10](10-exceptions.md#fatal-errors)).
- **What this reference leaves open**: the `HashCode` of an object whose
  class does not override it
  ([chapter 13](13-the-bazzulto-namespace.md)), the last digit of the
  `Math` functions that are exact to one unit in the last place
  ([chapter 15](15-math-and-random.md#how-exact-the-results-are)), the
  seed of `new Random()`, and what the clock reads.
- **Reports meant for people**: the layout of an uncaught exception and
  its stack trace on the standard error. The exit status is covered; the
  text around the message is not.
- **The bytecode**, as `bazz run --dump-bytecode` shows it, and the format
  of compiled programs. They are how the compiler works inside, and they
  change when it gets better. The promise is about your source: a program
  you compile again with a later 1.y behaves the same.
- **The compiler's crates.** `bazz-syntax`, `bazz-check`, `bazz-vm` and
  `bazz-cli` are not published, and their Rust API changes freely.
- **The roadmap.** What [chapter 12](12-roadmap.md) lists is a compile
  error today, so adding it later breaks no program.

## What a minor version may add

A minor adds what no program that compiled before can notice:

- **New types and namespaces** in the library, under `Bazzulto`. Your own
  declarations win over the library's
  ([chapter 11](11-namespaces-and-visibility.md#how-a-name-is-found)), so a
  new library type never changes what one of your names means. One case
  can bother you: if a file imports a namespace of the library and
  another namespace of yours, and both now declare the same name, using it
  is error E0022. The fix is one line, a qualified name or `import ... as`,
  and the alternative would freeze the library, so a minor accepts it, as
  Rust and C# do.
- **New members** of a library type that you cannot derive from or
  implement: the built-in types such as `Int`, `String` and `List`, the
  structs, and the classes such as `Console`, `Math` or `Dictionary`.
  Nothing of yours can collide with them. A new field or property gets a
  value without an object initializer, so an initializer that lists every
  member stays complete (E0068).
- **New overloads**, when no call that compiled before can pick one: a
  new overload takes another number of arguments, or argument types that
  no earlier overload accepts. Otherwise a call could change meaning, or
  become ambiguous (E0061).
- **New values of an open enum.** A `switch` over it already has a `_`
  arm, which takes them
  ([chapter 13](13-the-bazzulto-namespace.md#open-and-closed-enums)).
- **Removing `throws`** from a library function or method that no class of
  yours can override. A function that does not throw fits wherever one
  that throws did ([chapter 10](10-exceptions.md)).
- **New syntax** for what was a compile error before, written with
  existing keywords or with a contextual keyword, a word that means
  something only in one place, so it can still be a name everywhere else.
- **New warnings**, and **new error codes** for code that was already an
  error.
- **Deprecations**, [below](#deprecation).

## What needs Bazz 2.0

Everything else that a program could notice:

- **Removing or renaming** anything the promise covers, deprecated
  declarations included.
- **Changing a signature**: a parameter's type, a new parameter, a result
  type, making a result nullable or a parameter not nullable, or adding
  `throws`, which makes every caller handle it (E0071).
- **A new member of `Object`, of `Error` or of a class of it, or of a
  library interface.** Your classes derive from these, and your classes
  implement them. A new `Code` method on `Error` would collide with the
  `Code` your `ParseError` already has (E0056), and a bare `Code` inside
  your class would start to mean the inherited member instead of what it
  meant before. A new method on an interface is one your classes do not
  have yet (E0057).
- **A new value of a closed enum**, and changing an enum from open to
  closed or back. A closed enum is complete by definition; its `switch`es
  have no `_` arm.
- **A new reserved keyword**, which would turn your names into syntax
  errors.
- **A new error for code that compiled**, other than a compiler bug as
  described above, and turning a warning into an error.
- **Changing what a program does**: a documented behavior, the class or
  the message of an exception, an exit code, the numbers of a seed.

## Deprecation

Sometimes a declaration should go: a better one replaced it, or it was a
mistake. Removing it would break every program that uses it, so first it
is **deprecated**: it keeps working, and every use gets a warning that
says what to use instead. You mark it in its doc comment
([chapter 2](02-lexical-structure.md#doc-comments)), with a
`- Deprecated` section:

```bazz
/// Writes a line, loudly.
/// - Deprecated 1.2: use `Yell` instead
function Shout(text: String) {
  Console.WriteLine(text + "!")
}

Shout("hello")
```

The program runs, and the compiler warns you:

```text
warning[W0013]: `Shout` is deprecated since 1.2
 --> main.bazz:7:1
  |
7 | Shout("hello")
  | ^^^^^ deprecated
  |
  = help: use `Yell` instead
```

The section is one line, and may go on over the lines below it, like any
section:

- `- Deprecated 1.2: text` names the version that deprecated it, and
  `- Deprecated: text` names none. Every deprecation in the library names
  the Bazz version; in your own code, the version is yours to give or
  leave out.
- The text becomes the help line. Name the replacement, in backticks, so
  the person who reads it knows what to write.

The rules:

- **It is a warning, never an error.** A deprecated declaration works
  exactly as before; only the compiler's words change.
- **Every use warns**: a call, a type, a member, a value of an enum, a
  constant, an import of it, and a `new` or `base(...)` that picks a
  deprecated constructor. The declaration itself is not a use.
- **Deprecated code may use deprecated code quietly.** A use inside a
  declaration that is deprecated too gets no warning: both leave together.
- **Any declaration that takes a doc comment can be deprecated**: a class,
  a struct, an interface, an enum, a value of an enum, a function, a
  method, a field, a property, an indexer, a constructor or a constant.
- **The library removes a deprecated declaration only in a major.** It
  stays for the rest of 1.x, deprecated, and the changelog lists it under
  "Deprecated" in the version that marked it, and under "Removed" in 2.0.

Why the doc comment, and not a new piece of syntax? A deprecation changes
nothing a program does, only what the compiler tells you about it, and the
doc comment is where a declaration already explains itself. The library's
own declarations carry the same comments, so one mechanism serves both.

## Editions

Bazz has no **editions**. An edition, in Rust, is a set of breaking
changes that a project opts into, while older code in the same build
keeps the old rules. It exists because a Rust program mixes code of many
ages, from many packages. A Bazz program is compiled as a whole, by one
compiler, from one set of files, so there is nothing to mix; and two
dialects of one language would make it harder to learn. Go has kept its
promise since Go 1 without editions. A change that would break a program
waits for Bazz 2.0.

## How changes are recorded

Every version gets a section in [CHANGELOG.md](../CHANGELOG.md), in the
format of [Keep a Changelog](https://keepachangelog.com): what was
**Added**, **Changed**, **Deprecated**, **Removed**, **Fixed** and fixed
for **Security**. A change that makes the compiler reject code it accepted
before, because the code broke a rule of this reference, is listed under
"Fixed", with the rule and its error code, so you know what to look for.
