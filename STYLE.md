# How Bazz talks

Bazz is a language for learning. Most people who read its docs, its source
code or its error messages are learning something at that moment. This guide
keeps every text, in every place, written for them.

It has three parts: the [voice of the docs](#the-docs-voice), [code
comments](#code-comments) and [compiler diagnostics](#diagnostics). The last
part also holds the [registry of error codes](#the-code-registry).

## The docs voice

Write as a patient friend who knows the subject and remembers not knowing it.

The rules, each with an example:

**Talk to the reader as "you".**

- Do: "You declare a variable with `var`."
- Don't: "Variables are declared by the programmer using `var`."

**Give the why before the what.** A rule without a reason is hard to remember.

- Do: "Code that calls a function should know that it can fail, so a
  function that can throw says so: it is marked `throws`."
- Don't: "Functions that can throw must be annotated with `throws`."

**Show an example before the abstraction.**

- Do: start with `var year = 2026`, then say "the type comes from the value".
- Don't: start with "a declaration binds an identifier to an inferred type".

**Keep sentences short. Use the active voice.**

- Do: "The lexer inserts a semicolon at the end of the line."
- Don't: "A semicolon, which is inserted by the lexer when certain conditions
  that are described below are met, terminates the statement."

**Define a term the first time you use it.** If a word is jargon, explain it
in the same sentence or the next one.

- Do: "The lexer produces tokens: the smallest pieces that mean something,
  like a name or a `{`."
- Don't: "The lexer produces tokens." (and nothing more)

**Say what is not done yet.** Write "Not implemented yet:" when the compiler
lags behind the spec. A reader who trusts the docs should never be surprised
by the compiler.

**The spec is normative: it states decisions, never open questions.
Undecided points go to the owner, not into the spec.** If a topic is not
decided, leave it out of the spec and raise it in an issue.

Everything is in English.

## Diagrams

Draw diagrams in Mermaid (` ```mermaid ` blocks), never as text art: GitHub
renders them, and they stay editable. Use `flowchart` for a pipeline or a
decision, `sequenceDiagram` for calls between stages, and `stateDiagram-v2`
for modes and lifecycles. Keep one idea per diagram, about a dozen boxes at
most, and label every box with a real name from the code or the spec.
A source-code comment is the one exception: rustdoc does not render Mermaid,
so a small text sketch there is fine.

## Code comments

The source of `bazz` is meant to be read and learned from. Comments here are
didactic: they teach, like the notes in the margin of a good textbook. This
is a deliberate choice, and it is why this repo has more comments than most.

- **Every file starts with its role.** One `//!` sentence, then the entry
  points, then where to read more. See `crates/bazz-syntax/src/span.rs`.
- **A non-trivial function gets a short paragraph.** Say what problem it
  solves and what the reader should notice.
- **Explain why, never restate what.**
  - Do: `// Copy tabs from the line so the carets line up under the code.`
  - Don't: `// loop over the characters`
- **Teach a concept the first time it appears in a file**: what a span is,
  what an automatic semicolon is. Later, refer back instead of repeating.
- **Name the rejected alternative** when a choice is not obvious: "Why bytes
  and not characters? ..."
- **Mark unfinished work with `TODO(area):`** and say what the next step is,
  so the next person can start without asking.

## Diagnostics

A diagnostic is any message the compiler prints about your program: an error
or a warning. It is the part of Bazz people read most, usually when they are
stuck. Write each one as if you were sitting next to the person.

### The format

```text
error[E0012]: the Error from `try Divide(10, 0)` is discarded
  --> main.bazz:21:1
   |
21 | try Divide(10, 0)
   | ^^^^^^^^^^^^^^^^^ this gives (Int, Error)
   |
   = help: check it: `var value, err = try Divide(10, 0)`, or discard it on purpose: `_ = try Divide(10, 0)`
```

Every diagnostic has four parts:

1. **The headline**: `error` or `warning`, a stable code in brackets, and
   what happened.
2. **Where**: `file:line:column`. Editors and terminals can jump there.
3. **The snippet**: the line itself, with carets (`^`) under the exact code
   and a short label after them.
4. **The help line**: how to fix it.

`Diagnostic::render` in `crates/bazz-syntax/src/diagnostic.rs` produces this
layout. Do not build diagnostic text by hand anywhere else.

### Writing the message

- **Use plain words.** "is read before it is assigned", not "definite
  assignment violation".
- **Name the construct the person wrote**, in their spelling: `limit`,
  `try Divide(10, 0)`, `var mystery`. Put code in backticks.
- **Never blame.** Describe the code, not the person. "`limit` is read
  before it is assigned", not "you forgot to assign `limit`" and never
  "illegal" or "invalid program".
- **Start lowercase, end without a period.** The headline is one sentence.
- **Keep the label short** and about the underlined code: "this gives
  (Int, Error)".

### Writing the help line

- **Give a concrete fix**, ideally code the person can copy:
  "write `var mystery: Int` or `var mystery = ...`".
- **Offer the real options** when there are several, most common first.
- **Skip the help line** only when there is truly nothing useful to say.
  That should be rare.

### Errors and warnings

An **error** means the program is wrong and does not run. A **warning**
means the program runs, but something looks like a mistake (an unused
import, a namespace that does not match its folder). Warnings never stop a
program.

### Stable error codes

Every diagnostic has a code: `E` and four digits for errors, `W` and four
digits for warnings. A code is a promise:

- **It never changes meaning.** If a check changes so much that the old text
  no longer fits, it gets a new code.
- **It is never reused.** A retired code stays in the table, marked retired.
- **It is searchable.** Someone can paste `E0012` into a search box and find
  this page, a forum thread or an issue.

Codes are handed out in order. The gaps between the first groups below only
keep them tidy; they mean nothing. The codes of project and solution files
start at E0100, a group of their own.

### Registering a new code

1. Add a row to the table below with the next free number, a one-line
   meaning and the spec chapter it enforces.
2. Write the diagnostic with `Diagnostic::error` or `Diagnostic::warning`,
   using that code, a message, a label and a help line that follow this guide.
3. Add a test that triggers it: a golden test in `tests/golden/` with a
   `.err` file, or a unit test next to the check.
4. If the code enforces a rule of the language, name it in the spec chapter.

All four go in the same change.

### The code registry

These are the codes defined so far. They are defined before the compiler
checks them, so the compiler and the spec agree from the first day.

| Code  | Meaning | Spec |
|-------|---------|------|
| E0001 | a character that cannot start any token | [2](spec/02-lexical-structure.md) |
| E0002 | a string is not closed on the same line | [2](spec/02-lexical-structure.md) |
| E0003 | an unknown escape sequence in a string, such as `\q` | [2](spec/02-lexical-structure.md) |
| E0004 | a `/* */` comment is not closed | [2](spec/02-lexical-structure.md) |
| E0005 | a string interpolation `{...}` is empty or not closed | [2](spec/02-lexical-structure.md) |
| E0006 | a non-ASCII letter in a name, such as `año` | [2](spec/02-lexical-structure.md) |
| E0007 | a malformed number: a prefix with no digits, a digit outside the base, or a `_` at the end or inside the prefix | [2](spec/02-lexical-structure.md) |
| E0008 | an integer literal above the Int maximum, in any base, where no UInt64 is expected; or above the UInt64 maximum anywhere | [2](spec/02-lexical-structure.md) |
| E0010 | a name is not defined where it is used | [4](spec/04-declarations.md) |
| E0011 | `var x` has neither a type nor a value | [4](spec/04-declarations.md) |
| E0012 | the Error of a result is discarded: a `try` expression on a line of its own (until results were only made by `try`, also the Error of a call of a function that returned `(T, Error)`; that part is retired) | [9](spec/09-errors.md) |
| E0013 | a variable is read before it is assigned (including a script variable with no value, read from a function or a class), or a constructor that `new` or `base(...)` runs can end with a field or an auto property still unset | [4](spec/04-declarations.md) |
| E0014 | a readonly field is assigned outside its constructor | [6](spec/06-classes.md) |
| E0015 | retired: `.Try()` in a function whose last result is not Error, or in a lambda that does not write an Error result (`.Try()` is gone: a function passes an Error on by throwing it) | [9](spec/09-errors.md) |
| E0016 | a field is added to an anonymous type after creation | [8](spec/08-anonymous-types-and-typeof.md) |
| E0017 | `new dynamic {}` is used, but it is not available yet | [12](spec/12-roadmap.md) |
| E0018 | a name is declared twice in the same scope, or two overloads (or two constructors) take the same parameter types | [4](spec/04-declarations.md) |
| E0020 | an import names a namespace that does not exist | [11](spec/11-namespaces-and-visibility.md) |
| E0021 | a name exists but is not visible here (private, protected or internal) | [11](spec/11-namespaces-and-visibility.md) |
| E0022 | a name is ambiguous: two imports bring it in | [11](spec/11-namespaces-and-visibility.md) |
| E0023 | namespaces import each other in a cycle | [11](spec/11-namespaces-and-visibility.md) |
| E0024 | `protected` on a top-level declaration | [11](spec/11-namespaces-and-visibility.md) |
| E0025 | a statement at the top level of a file other than `main.bazz` | [11](spec/11-namespaces-and-visibility.md) |
| E0026 | a `namespace` line in `main.bazz`, which is in the global namespace | [11](spec/11-namespaces-and-visibility.md) |
| E0030 | `null` where the type is not nullable | [3](spec/03-types.md) |
| E0031 | a member of a nullable value used without a null check | [3](spec/03-types.md) |
| E0032 | a Float used where an Int is expected | [3](spec/03-types.md) |
| E0033 | a `const` whose value is not known at compile time | [4](spec/04-declarations.md) |
| E0034 | a type argument that does not meet its `where` constraint, an interface for a type parameter whose constraint declares a static method included | [7](spec/07-generics.md) |
| E0035 | a member used on a type parameter whose constraints do not provide it | [7](spec/07-generics.md) |
| E0036 | `override` of a base method the derived class cannot see | [6](spec/06-classes.md) |
| E0037 | a value of a result, what a `try` expression gives, used before its Error is checked (until results were only made by `try`, also the result of a call; that part is retired) | [9](spec/09-errors.md) |
| E0038 | a generic constraint that is not an interface, such as a class or `Int` | [7](spec/07-generics.md) |
| E0039 | a `static` field that is not `readonly` | [6](spec/06-classes.md) |
| E0040 | an override that changes the visibility of the base method | [6](spec/06-classes.md) |
| E0041 | a class or interface inherits from itself through its bases | [6](spec/06-classes.md) |
| E0042 | a base that cannot be one there: a class after the first base, a class after an interface's `:` or a struct's, a struct as a base, or a type that is not a class or interface (until classes could derive from them, `Error` and its built-in classes were such types; that part is retired: they are classes now) | [6](spec/06-classes.md) |
| E0043 | a value whose type does not fit where it is used: a `var` with a type, an argument, a `return`, a condition | [3](spec/03-types.md) |
| E0044 | a call with the wrong number of arguments, or a generic with the wrong number of type arguments | [4](spec/04-declarations.md) |
| E0045 | an operator that does not apply to the types of its operands (until Range became a type, it also covered a range outside a `for`; that part is retired) | [5](spec/05-statements-and-expressions.md) |
| E0046 | a type that cannot be inferred: `[]`, `null`, a lambda parameter or a type argument with nothing to infer it from | [3](spec/03-types.md) |
| E0047 | `new` of an abstract class, an interface, an enum or a built-in type | [6](spec/06-classes.md) |
| E0048 | `this`, `base` or an instance member where there is no object, or a static member used through an object | [6](spec/06-classes.md) |
| E0049 | an assignment to something that cannot change: a constant, a method, an enum value, a property or indexer without `set`, a character of a String | [5](spec/05-statements-and-expressions.md) |
| E0050 | the code does not follow the grammar: something else was expected here | [5](spec/05-statements-and-expressions.md) |
| E0051 | the `namespace` line comes after other code, or appears twice | [11](spec/11-namespaces-and-visibility.md) |
| E0052 | the left side of an assignment is not a variable, a field, a list element or `_` | [5](spec/05-statements-and-expressions.md) |
| E0053 | a modifier is repeated, or does not apply to the declaration | [6](spec/06-classes.md) |
| E0054 | a top-level import comes after a declaration or a statement | [11](spec/11-namespaces-and-visibility.md) |
| E0055 | `override` with no base method of that name and signature to replace | [6](spec/06-classes.md) |
| E0056 | a method with the name of a base method, without `override` | [6](spec/06-classes.md) |
| E0057 | a class that is not abstract leaves out an abstract method or a method of its interfaces | [6](spec/06-classes.md) |
| E0058 | a method that implements an interface method with another visibility | [6](spec/06-classes.md) |
| E0059 | a constructor that does not call `base(...)` when the base constructor needs arguments (until constructors stopped returning an Error, also when it could fail; that part is retired) | [6](spec/06-classes.md) |
| E0060 | a namespace of your own that is `Bazzulto` or starts with `Bazzulto.` | [11](spec/11-namespaces-and-visibility.md) |
| E0061 | a call that two overloads or more fit equally well | [4](spec/04-declarations.md) |
| E0062 | a call that no overload fits | [4](spec/04-declarations.md) |
| E0063 | a number literal that does not fit the sized type it is used as | [3](spec/03-types.md) |
| E0064 | a character literal that does not hold exactly one character, or is not closed on its line | [2](spec/02-lexical-structure.md) |
| E0065 | `base.M()` where the base method `M` is abstract | [6](spec/06-classes.md) |
| E0066 | a `switch` pattern that is not a constant, an enum value, a type or `_` (until type patterns, the types were left out of this list) | [5](spec/05-statements-and-expressions.md) |
| E0067 | retired: an object initializer on a type that is not a struct (initializers work on classes too; a type `new T()` cannot make gets the error `new T()` gets) | [6](spec/06-classes.md) |
| E0068 | an object initializer leaves a field or an auto property with no value: no initial value, not set by the constructor on every path, not listed | [6](spec/06-classes.md) |
| E0069 | in a format template known at compile time: a placeholder with no argument, or a brace that is not a placeholder, `{{` or `}}` | [5](spec/05-statements-and-expressions.md) |
| E0070 | an accessor whose own visibility is not narrower than its property's | [6](spec/06-classes.md) |
| E0071 | code that can throw where nothing handles the exception: a call of a `throws` function, a `throw` or an `.OrThrow(...)`, outside a `try` with `catch (e: Error)`, a `try` expression and a `throws` function | [10](spec/10-exceptions.md) |
| E0072 | `throw` alone outside a `catch` block | [10](spec/10-exceptions.md) |
| E0073 | a `catch` whose type is not `Error` or one of its classes, the library's or a class of the program | [10](spec/10-exceptions.md) |
| E0074 | a `catch` that can never run: an earlier `catch` of the same class, or of a base of it | [10](spec/10-exceptions.md) |
| E0075 | an override, or an interface implementation, marked `throws` where the method it replaces is not | [10](spec/10-exceptions.md) |
| E0076 | `return`, `break` or `continue` that would leave a `finally` block (until `.Try()` was removed, also a `.Try()` there; that part is retired) | [10](spec/10-exceptions.md) |
| E0077 | a `switch` on an open enum of the library with no `_` arm, even one that names every value the enum has now | [5](spec/05-statements-and-expressions.md), [13](spec/13-the-bazzulto-namespace.md) |
| E0078 | a function, a lambda or a `get` with a result that can reach its closing `}` without returning | [4](spec/04-declarations.md) |
| E0079 | `break` or `continue` outside a loop, or in a lambda inside one | [5](spec/05-statements-and-expressions.md) |
| E0080 | `defer` in the script, outside every function | [5](spec/05-statements-and-expressions.md) |
| E0081 | a static method of an interface called through the interface, which has no body to run | [6](spec/06-classes.md) |
| E0082 | a type pattern whose type a value of the tested type can never have, such as `Point` on a `Shape`, or `Float` on an `Int` | [5](spec/05-statements-and-expressions.md) |
| E0083 | a `switch` arm that can never run: an earlier arm without `when` matches every value it matches | [5](spec/05-statements-and-expressions.md) |
| E0084 | a `switch` with a type pattern that does not match every value: no `_` or arm for the subject's own type, or no `null` arm for a nullable subject | [5](spec/05-statements-and-expressions.md) |
| E0085 | the variable a pattern binds, read where its `is` test may be false | [5](spec/05-statements-and-expressions.md) |
| E0086 | a type pattern with `?`, such as `Circle? c` | [5](spec/05-statements-and-expressions.md) |
| E0100 | a project or solution file is not TOML: a string not closed, a line with no `=`, a key written twice | [21](spec/21-projects-and-solutions.md) |
| E0101 | a project or solution file leaves out a required key | [21](spec/21-projects-and-solutions.md) |
| E0102 | a key or a table that a project or solution file does not have | [21](spec/21-projects-and-solutions.md) |
| E0103 | a value of the wrong type or shape in a project or solution file: a number for a string, a `kind` other than `exe` and `library`, a version that is not `MAJOR.MINOR.PATCH`, a name that is not one | [21](spec/21-projects-and-solutions.md) |
| E0104 | a path in a project or solution file that leads to nothing: a project, a reference, `sources`, an entry of `exclude` | [21](spec/21-projects-and-solutions.md) |
| E0105 | projects reference each other in a cycle | [21](spec/21-projects-and-solutions.md) |
| E0106 | two projects of one build have the same name | [21](spec/21-projects-and-solutions.md) |
| E0107 | a reference to an exe project | [21](spec/21-projects-and-solutions.md) |
| E0108 | `startup` names no exe of the solution, or `bazz run` on a solution with several exes and no `startup` | [21](spec/21-projects-and-solutions.md) |
| E0109 | an exe project with no `main.bazz` | [21](spec/21-projects-and-solutions.md) |
| E0110 | a library project with a `main.bazz` | [21](spec/21-projects-and-solutions.md) |
| E0111 | a reference to a project the solution does not list | [21](spec/21-projects-and-solutions.md) |
| E0112 | a namespace declared by two projects of one build | [21](spec/21-projects-and-solutions.md) |
| E0113 | a file of a library project with no `namespace` line | [21](spec/21-projects-and-solutions.md) |
| W0001 | a file's namespace does not match its folder | [11](spec/11-namespaces-and-visibility.md) |
| W0002 | an import is never used | [11](spec/11-namespaces-and-visibility.md) |
| W0003 | `internal` on a top-level declaration, where it is already the default | [11](spec/11-namespaces-and-visibility.md) |
| W0004 | a file other than `main.bazz` has no `namespace` line | [11](spec/11-namespaces-and-visibility.md) |
| W0005 | a local variable or parameter hides a variable of an outer scope | [4](spec/04-declarations.md) |
| W0006 | a name that does not follow the naming rule, including namespace segments, anonymous-object fields and the `I` of an interface | [2](spec/02-lexical-structure.md) |
| W0007 | modifiers in an order other than visibility, static, abstract, override, readonly | [6](spec/06-classes.md) |
| W0008 | `public` on an interface method, where it is already the default | [6](spec/06-classes.md) |
| W0009 | `internal` on a method of an internal interface, where it is already the effect | [6](spec/06-classes.md) |
| W0010 | a `///` doc comment that documents nothing: no declaration follows it | [2](spec/02-lexical-structure.md) |
| W0011 | a `switch` on a closed enum that leaves out a value, with no `_` arm | [5](spec/05-statements-and-expressions.md) |
| W0012 | code that is never reached: the first statement after `return`, `throw`, `break`, `continue`, or a `while true` with no `break` | [5](spec/05-statements-and-expressions.md) |
| W0013 | a use of a declaration whose doc comment has a `- Deprecated` section | [19](spec/19-stability.md) |

An exception is not a diagnostic and has no code: it happens while the
program runs, not before. See [chapter 10](spec/10-exceptions.md).
