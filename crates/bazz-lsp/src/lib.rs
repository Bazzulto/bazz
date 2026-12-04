//! `bazz lsp`: the Bazz language server.
//!
//! Entry point: `run`, which serves the Language Server Protocol on
//! standard input and output until the editor says `exit`. It is plain LSP
//! 3.17 over stdio and nothing else, so any editor with an LSP client can
//! use it: VS Code, Neovim, Helix, Zed, Emacs, Sublime, JetBrains. What a
//! client can do is read from its capabilities at start (position
//! encoding, Markdown or plain text, snippets, nested symbols), never
//! assumed.
//!
//! The server owns no language knowledge. It asks the compiler's crates:
//! `bazz_check::check` for diagnostics and for the tables that say what a
//! name is and what type an expression has, `bazz_project` for the files
//! of a project, and `bazz_syntax` for the tree. docs/09-language-server.md
//! tells the story.
//!
//! The modules:
//!
//! - `server`: the message loop, the documents, the answers;
//! - `workspace`: which files make up the program of a document;
//! - `text`: byte offsets to LSP positions and back;
//! - `index`: one walk of a syntax tree for docs, headers and scopes;
//! - `lookup`: what is under the cursor, and what it is;
//! - `hover`, `definition`, `completion`, `signature`, `outline`,
//!   `diagnostics`: one module per feature;
//! - `describe`, `library_files`: doc text, and the library's declaration
//!   files written to disk for go to definition.

mod completion;
mod definition;
mod describe;
mod diagnostics;
mod hover;
mod index;
mod library_files;
mod lookup;
mod outline;
mod server;
mod signature;
mod text;
mod workspace;

pub use server::run;
