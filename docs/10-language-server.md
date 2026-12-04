# The language server

An editor can run `bazz check` every time you press a key, but printing
text for a person to read is not what an editor needs. It wants to know
*where* each error is, what a name *means*, and what you can *type* next.
The **language server** answers those questions. `bazz lsp` is the
`bazz` command that does it, and the crate `bazz-lsp` is its code.

The server owns no knowledge of Bazz. It asks the crates you already met:
the parser for the tree, the checker for what each name is and what type
each expression has, and `bazz-project` for the files of a project. Its
job is to translate between their answers and a protocol.

## The protocol

The **Language Server Protocol** (LSP) is a way for an editor and a
server to talk, whatever language the server understands. Messages are
JSON, each one preceded by a `Content-Length` line, and they travel over
the server's standard input and output. Nothing is VS Code specific, so
Neovim, Helix, Emacs and the rest can use the same `bazz lsp`.

```mermaid
sequenceDiagram
  participant E as Editor
  participant S as bazz lsp
  participant C as bazz-check
  E->>S: initialize (what the editor can do)
  S-->>E: capabilities (what the server offers)
  E->>S: didOpen / didChange (the text)
  S->>C: check the program of this file
  C-->>S: diagnostics and tables
  S-->>E: publishDiagnostics
  E->>S: hover, definition, completion at a position
  S->>C: the tables for this program
  S-->>E: the answer
```

The server reads what the editor can do from `initialize` and never
assumes it:

| The editor says | The server does |
|-----------------|-----------------|
| `positionEncodings` | counts columns in the first encoding it lists (UTF-8, UTF-16 or UTF-32), UTF-16 when none is listed |
| `contentFormat` of hover, completion and signature help | sends Markdown only when the editor lists it first, plain text otherwise |
| `snippetSupport` | puts the cursor between the parentheses of a completed call only when it is `true` |
| `hierarchicalDocumentSymbolSupport` | sends the outline as a tree, or as a flat list with container names |

## From a file to a program

A document is not a program: a project has many files, and the checker
needs all of them. `workspace.rs` finds the program of a document the way
`bazz check` does:

1. Going up from the file's folder, the nearest `.bazzproj` or
   `.bazzsln`, and the project whose sources hold the file, with the
   projects it references ([chapter 21](../spec/21-projects-and-solutions.md)).
2. Else, if the folder has a `main.bazz`, the folder: every `.bazz` file
   under it.
3. Else the file by itself, read as `main.bazz`.

The texts the editor has open win over the disk, so an error shows before
you save. For that, `bazz-project` has `check_with`, which asks a function
for the text of a file before it reads it.

## From a position to a meaning

The checker leaves three tables, each keyed by the span of the code it
looked at (see [the checker](04-checker.md)):

- `resolutions`: the symbol each name stands for;
- `written_types`: the type each type annotation means;
- `expression_types`: the type of each expression.

For hover and go to definition, the smallest span of a table that holds
the cursor is the answer. `lookup.rs` does that search, and `index.rs`
walks the syntax tree once to add what the tables lack: the doc comment
of a declaration, the header of a function (`public function Area()
Float`), and the receiver of each `.`.

The members of the built-in types, such as `String.Upper`, are not
symbols. They are declared in `library/Bazzulto/*.bazz`
([chapter 13](../spec/13-the-bazzulto-namespace.md)), so a member access
that resolves to nothing is looked up there by the type of its receiver,
and its `///` doc is the hover. Those files are compiled into `bazz`, so
for go to definition the server writes them to a folder of the system's
temporary folder and points the editor at the file.

## Completion

After `value.` the text does not parse, because nothing follows the dot.
The server checks a copy of the text with a placeholder name written
after the dot, finds the member access that has it, and lists the
members of the receiver's type. Without the trick, the tree would have no
receiver to ask about.

For a plain name, the list is the keywords, the locals and parameters in
scope (declared before the cursor, in a block that still holds it), the
members of the class you are in, and the declarations the file can name.

## Many changes, one check

Typing fast sends a message per keystroke. The server marks the document
dirty and, before it publishes anything, reads the messages already
waiting, so a burst costs one check. It also publishes before it answers a
request, so the answer is about the text on screen.

## One exception to "no outside code"

The rest of the compiler uses only Rust's standard library. The language
server uses three crates, `lsp-server` (reading and writing the
messages), `lsp-types` (the shape of every message) and `serde_json`,
because a protocol implemented twice is a bug waiting to happen. They
live in `bazz-lsp` alone: `bazz-syntax`, `bazz-check`, `bazz-project` and
`bazz-vm` still have none.

## What it does not do yet

- Rename, find references, formatting and code actions.
- Completion of the members of a result (`OrElse`, `OrThrow`).
- Incremental text sync: the editor sends the whole text on every change.
- A debugger: that is a different protocol, the Debug Adapter Protocol.

## Where to read the code

- `crates/bazz-lsp/src/server.rs`: the loop and the capabilities.
- `crates/bazz-lsp/src/workspace.rs`: which files make a program.
- `crates/bazz-lsp/src/lookup.rs`: what is under the cursor.
- `crates/bazz-cli/tests/lsp.rs`: every feature, driven over stdio the way
  an editor drives it.
