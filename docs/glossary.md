# Glossary

**AST (abstract syntax tree).** The program as nested data, built by the
parser. "Abstract" because it keeps the meaning and drops the punctuation.

**Back end.** The part of the compiler that runs the program or produces
code: the interpreter, the virtual machine or the native code generator.

**Bytecode.** A list of simple instructions for a virtual machine, such as
`push 2` or `multiply`. Simpler and faster to run than a tree.

**Checker.** The stage that checks the program makes sense: names exist,
types match, the language rules hold.

**Contextual keyword.** A word that is special only in one place, like `as`
in an import. Everywhere else it can be used as a name.

**Diagnostic.** A message about a problem in the program: a code, a message,
a position and a hint.

**Error recovery.** Carrying on after a mistake, so one error does not hide
the others.

**Front end.** The lexer, parser and checker: the part that understands the
program.

**Garbage collector (GC).** The part of the runtime that frees memory no part
of the program can reach anymore.

**Interpreter (tree-walking).** A program that runs another program by
visiting its syntax tree node by node.

**Keyword.** A word reserved by the language, such as `if` or `class`. It
cannot be used as a name.

**Lexer.** The first stage: it groups characters into tokens. Also called a
scanner or tokenizer.

**Maximal munch.** The lexer rule "always take the longest token you can",
so `>=` is one token, not `>` then `=`.

**Name resolution.** Working out which declaration each name refers to.

**Native code.** Machine instructions the processor runs directly.

**Parser.** The stage that turns tokens into a syntax tree, following the
grammar.

**Runtime.** The code a running program needs that you did not write: the
garbage collector, the built-ins, panic handling.

**Span.** A token's or node's position in the source file: where it starts
and where it ends.

**Token.** The smallest piece of a program that means something: a keyword,
a name, a number, an operator.

**Type inference.** Working out a type the programmer did not write, as in
`var x = 5` (x is an `Int`).

**Virtual machine (VM).** A loop that runs bytecode instructions one by one.
