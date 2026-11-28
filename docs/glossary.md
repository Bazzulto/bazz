# Glossary

**Associativity.** Which side groups first when two operators have the same
precedence. `-` is left-associative: `a - b - c` is `(a - b) - c`.

**AST (abstract syntax tree).** The program as nested data, built by the
parser. "Abstract" because it keeps the meaning and drops the punctuation.

**Back end.** The part of the compiler that runs the program or produces
code: the interpreter, the virtual machine or the native code generator.

**Backtracking.** Trying to read the code one way, and going back to try
another if it does not fit. The parser does it for `<` after a name.

**Binding power.** A number per operator that says how tightly it holds its
operands. Higher binds tighter: `*` has more than `+`.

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

**Grammar.** The rules that say how a language is written: a `while` is the
word `while`, an expression, then a block.

**Interpreter (tree-walking).** A program that runs another program by
visiting its syntax tree node by node.

**Keyword.** A word reserved by the language, such as `if` or `class`. It
cannot be used as a name.

**Lexer.** The first stage: it groups characters into tokens. Also called a
scanner or tokenizer.

**Lookahead.** Looking at the next tokens without consuming them, to decide
which rule to follow.

**Maximal munch.** The lexer rule "always take the longest token you can",
so `>=` is one token, not `>` then `=`.

**Name resolution.** Working out which declaration each name refers to.

**Native code.** Machine instructions the processor runs directly.

**Panic mode.** The parser's state after a syntax error: it stays quiet
until it reaches a `;` or `}`, so one mistake is reported once.

**Parser.** The stage that turns tokens into a syntax tree, following the
grammar.

**Pratt parsing.** A way to parse operators with one loop and a table of
binding powers, instead of one function per precedence level. Also called
precedence climbing.

**Precedence.** Which operator is applied first: `a + b * c` is
`a + (b * c)` because `*` has higher precedence than `+`.

**Recursive descent.** A way to write a parser with one function per
grammar rule; a rule that contains another calls its function.

**Runtime.** The code a running program needs that you did not write: the
garbage collector, the built-ins, panic handling.

**S-expression.** The notation `(+ a (* b c))`: every node is written as
`(what its-parts...)`. The tests print syntax trees this way.

**Span.** A token's or node's position in the source file: where it starts
and where it ends.

**Synchronize.** After a syntax error, skip tokens to a place where parsing
can start fresh: the next `;`, or the `}` of the current block.

**Token.** The smallest piece of a program that means something: a keyword,
a name, a number, an operator.

**Type argument.** The type that fills a type parameter: the `Int` in
`Box<Int>`.

**Type inference.** Working out a type the programmer did not write, as in
`var x = 5` (x is an `Int`).

**Virtual machine (VM).** A loop that runs bytecode instructions one by one.
