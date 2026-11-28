//! The front of the Bazz compiler: from source text to a syntax tree.
//!
//! Start reading at `span.rs` (where things are), then `token.rs` (what the
//! lexer produces), then `diagnostic.rs` (how every stage reports problems).
//!
//! # How a program flows through this crate
//!
//! ```text
//! source text ──lexer──▶ tokens ──parser──▶ syntax tree (AST) ──▶ bazz-check
//!                  │                │
//!                  └──── diagnostics ┘  (rendered by bazz-cli)
//! ```
//!
//! # Module plan
//!
//! The modules are built in this order. Each step ends with tests, and the
//! spec chapter it implements is updated in the same change.
//!
//! | Step | Module          | Status | Implements |
//! |------|-----------------|--------|------------|
//! | 0    | `span`          | done   | positions in the source |
//! | 0    | `diagnostic`    | done   | the error format in STYLE.md |
//! | 1    | `token`         | done   | the token model |
//! | 2    | `lexer`         | next   | spec/02-lexical-structure.md |
//! | 3    | `lexer` strings | todo   | strings and interpolation tokens |
//! | 4    | `lexer` semis   | todo   | automatic semicolons |
//! | 5    | `ast`           | todo   | the syntax tree types |
//! | 6    | `parser`        | todo   | declarations, statements, expressions |
//!
//! "AST" means abstract syntax tree: the program as nested data
//! (a `Function` holds a list of `Statement`s, and so on), without the
//! commas, braces and comments that only help people read it.

pub mod diagnostic;
pub mod span;
pub mod token;

// TODO(lexer, step 2): add `pub mod lexer;` with
// `pub fn lex(source: &str) -> (Vec<Token>, Vec<Diagnostic>)`.
// Start with whitespace, `//` and `/* */` comments, names and keywords
// (`Keyword::from_identifier`), numbers, and the punctuation in `TokenKind`.
// Keep going after a bad character: report E0001 and skip it, so one typo
// does not hide every other error. A non-ASCII letter inside a name (`año`)
// is E0006 instead, with the help line shown in spec/02-lexical-structure.md;
// read the whole word first so the message can name it. Numbers include
// `0x`, `0b` and `_` separators (C# rules: anywhere after the prefix, not
// at the end): a malformed number is E0007. The Int range (E0008) is not
// the lexer's job: the parser checks it, because only it knows whether a
// unary minus stands in front of `9223372036854775808`.
//
// TODO(lexer, step 3): strings. Emit StringStart, StringText,
// InterpolationStart, InterpolationEnd and StringEnd (see `TokenKind`). The
// lexer needs a small stack of modes: inside a string, inside an
// interpolation, and how many `{` deep, so `{f({x})}` closes at the right
// brace. Test each token kind on its own, then
// lex tests/golden/01-hello.bazz and check the token count.
//
// TODO(lexer, step 4): automatic semicolons. After the whole file is lexed,
// insert `Semicolon { automatic: true }` at a newline that follows a token
// able to end a statement (for a string, that is StringEnd), unless the
// next line starts with `.`, `)`, `]` or `else`. The exact rule is in
// spec/02-lexical-structure.md.
