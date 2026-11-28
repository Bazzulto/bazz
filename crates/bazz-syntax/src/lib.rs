//! The front of the Bazz compiler: from source text to a syntax tree.
//!
//! Start reading at `span.rs` (where things are), then `token.rs` (what the
//! lexer produces), then `diagnostic.rs` (how every stage reports problems),
//! then `lexer.rs` (how source text becomes tokens; docs/02-lexer.md explains
//! it), then `ast.rs` (the tree) and `parser.rs` (how tokens become the tree,
//! with one file per part of the grammar in `parser/`; docs/03-parser.md
//! explains it).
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
//! | 2    | `lexer`         | done   | spec/02-lexical-structure.md |
//! | 3    | `lexer` strings | done   | strings and interpolation tokens |
//! | 4    | `lexer` semis   | done   | automatic semicolons |
//! | 5    | `ast`           | done   | the syntax tree types, and `ast::dump` |
//! | 6    | `parser`        | done   | declarations, statements, expressions |
//! | 7    | `lexer`, `parser` | done | characters, doc comments, structs, enums, properties, indexers, `switch` |
//!
//! "AST" means abstract syntax tree: the program as nested data
//! (a `Function` holds a list of `Statement`s, and so on), without the
//! commas, braces and comments that only help people read it.

pub mod ast;
pub mod diagnostic;
pub mod lexer;
pub mod parser;
pub mod span;
pub mod token;
