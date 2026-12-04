# The language server

An editor could run `bazz check` every time you press a key, but a block of
text for a person to read is not what an editor needs. It wants to know
*where* each error is, what a name *means*, and what you can *type* next.
The **language server** answers those questions. `bazz lsp` is the `bazz`
command that does it, and the crate `bazz-lsp` is its code.

Here is what it does for this program:

```bazz
var name = "Ana"
Console.WriteLine(name.Upper())
Console.WriteLine(nmae)
```

- It tells the editor that `nmae` on line 3 is `E0010`, and which columns to
  underline.
- When the mouse rests on `Upper`, it sends the doc comment of
  `String.Upper`, written in `library/Bazzulto/String.bazz`.
- When you type `name.`, it lists `Upper`, `Lower`, `Length` and the other
  members of a `String`.

The server owns no knowledge of Bazz. It asks the crates you already met:
the parser for the tree, the checker for what each name is and what type
each expression has, and `bazz-project` for the files of a project. Its job
is to translate between their answers and a protocol.

## The protocol, and why any editor can use it

The **Language Server Protocol** (LSP) is an agreement between an editor
and a program that understands a language. The editor, the **language
client**, asks questions ("what is at line 3, column 18?") and the server
answers. Because the questions are the same for every language, an editor
needs one client for all of them, and a language needs one server for all
editors. That is why `bazz lsp` is *editor-neutral*: it knows nothing
about VS Code, and the VS Code extension
([chapter 11](11-editor-extension.md)) knows nothing about Bazz. Neovim,
Helix, Emacs and the rest start the same command.

Messages are **JSON-RPC**: JSON objects, each with a `method`. A request has
an `id` and the server answers with the same `id`; a notification has no
`id` and no answer. On the wire each one has a header:

```text
Content-Length: 94\r\n
\r\n
{"jsonrpc":"2.0","id":3,"method":"textDocument/hover","params":{ ... }}
```

The bytes travel over the server's standard input and standard output, so
the server must never print anything else on standard output. The crate
`lsp-server` reads and writes this framing (`Connection::stdio` in
`server.rs`), and `lsp-types` has the shape of every message.

## A session

```mermaid
sequenceDiagram
  participant E as Editor (client)
  participant S as bazz lsp
  E->>S: initialize (capabilities of the editor)
  S-->>E: capabilities of the server, position encoding chosen
  E->>S: initialized
  E->>S: textDocument/didOpen (the whole text)
  S-->>E: publishDiagnostics (errors and warnings)
  E->>S: textDocument/hover (line, column)
  S-->>E: type and doc
  E->>S: textDocument/completion (after a dot)
  S-->>E: the members
  E->>S: textDocument/definition
  S-->>E: where it is declared
  E->>S: textDocument/didChange (the new text)
  S-->>E: publishDiagnostics
  E->>S: shutdown
  S-->>E: ok
  E->>S: exit
```

`serve` in `server.rs` is this diagram as code: `initialize_start` reads
the first message, `Settings::read` takes what the editor can do, the
server answers with what it offers, and then `main_loop` handles one message
at a time until `shutdown` and `exit`.

The server reads what the editor can do from `initialize` and never
assumes it:

| The editor says | The server does |
|-----------------|-----------------|
| `general.positionEncodings` | counts columns in the first encoding the editor lists (UTF-8, UTF-16 or UTF-32), UTF-16 when it lists none |
| `contentFormat` of hover, completion and signature help | sends Markdown only when the editor lists it first, plain text otherwise (`Format::from_client` in `describe.rs`) |
| `snippetSupport` | puts the cursor between the parentheses of a completed call only when it is `true` |
| `hierarchicalDocumentSymbolSupport` | sends the outline as a tree, or as a flat list with container names (`outline::flatten`) |

## Documents in memory

The editor owns the text you are typing, and the file on disk is behind it.
So the server keeps its own copy of every open document, a map from URI to
text (`Documents` in `workspace.rs`). `didOpen` puts the text in,
`didChange` replaces it (the server asks for the *whole* text on every
change, `TextDocumentSyncKind::FULL`, which is simple and fast enough for
programs this size), `didClose` takes it out.

## A change re-checks the whole program

A program is not a file. If you rename `Double` to `Twice` in
`Geometry/Math.bazz`, the error appears in `main.bazz`, a file you did not
touch. The checker works on all the files together, so there is no
per-file check to run: the server checks the *program* of the document.

`analyze` in `workspace.rs` finds that program the way `bazz check` does:

1. Going up from the file's folder, the nearest `.bazzproj` or `.bazzsln`,
   and the project whose sources hold the file, with the projects it
   references ([chapter 21](../spec/21-projects-and-solutions.md)). This is
   `project_of`, built on `find_in_folder`, `load` and `check_with` of
   `bazz-project`.
2. Else, when the folder has a `main.bazz`, the folder: every `.bazz` file
   under it (`folder_of`).
3. Else the file by itself, read as `main.bazz`.

The texts of the open documents win over the disk: `check_with` asks a
function for the text of a file before it reads it, so an error shows
before you save.

Two things keep this cheap:

- **Coalescing.** Typing sends a message per key. `main_loop` handles a
  message, then every message already waiting, and only then publishes
  diagnostics, so a burst costs one check (`publish_dirty`).
- **A generation number.** Every change bumps `generation`. The analysis
  of a document is kept with the generation it was made at, and a request
  reuses it while the number has not moved (`Server::analysis`).

The server also publishes before it answers a request, so a hover is about
the text on screen.

## From a position to a meaning

The checker leaves three tables, each keyed by the span (a start and an end
byte) of the code it looked at ([chapter 4](04-checker.md)):

- `Program::resolutions`: the symbol each name stands for;
- `Program::written_types`: the type each type annotation means;
- `Program::expression_types`: the type of each expression.

For hover and go to definition, the smallest span of a table that holds the
cursor is the answer. `target_at` in `lookup.rs` does that search, and
returns a `Target`: a symbol, a member of the library, a written type or a
typed expression.

The tables lack what the tree has: the doc comment of a declaration, the
header of a function (`public function Area() Float`), and which receiver a
`.` belongs to. `FileIndex` in `index.rs` walks the tree once and keeps
them.

## Where the `///` docs of the library come from

`String.Upper` is not a symbol of your program. It is declared in
`library/Bazzulto/String.bazz`, with its doc comment, and that file is
compiled into `bazz` ([chapter 13](../spec/13-the-bazzulto-namespace.md)).
So when a member access resolves to nothing, `library_members` looks at
the type of the receiver (`bazz_check::library_type_name` turns a `Type`
into `"String"`), finds the member in `bazz_check::library::members`, and
`describe.rs` turns its `Doc` into Markdown or plain text.

For go to definition the server needs a real file. `library_files.rs`
writes the declaration files once to the temporary folder, in a folder
named after the version, and the editor opens the file there.

## Completion

After `name.`, the text does not parse, because nothing follows the dot,
and a tree with a hole has no receiver to ask about. The server checks a
*copy* of the text with a placeholder name after the dot
(`Server::completion`), finds the member access that has it, reads the type
of its receiver from `expression_types`, and lists the members of that
type (`completion::members`):

- for a class of the program, `Program::class_info` and its bases, minus
  what the code at the cursor may not see (`Program::is_visible`);
- for a built-in type, the members of its library file;
- after a type name (`Int.`), the static ones; after a value, the others.

After `import`, `completion::namespaces` offers the next segment of every
namespace that starts with what you typed. In a plain name,
`completion::scope` offers the keywords, the locals and parameters in scope,
the members of the class you are in and the declarations the file can name.
A local is in scope when it is declared before the cursor, inside a block
that still holds the cursor (`FileIndex::scope_of`).

## Diagnostics

A `Diagnostic` of the compiler has a code, a message, a span, a short label
and an optional help line. LSP has a code, a message, a range and *related
information*. `diagnostics::convert` maps them like this:

| Compiler | LSP |
|----------|-----|
| `code` (`E0010`) | `code`, with `source` `bazz` |
| `message` | `message` |
| `help` | appended to `message` as `help: ...`, so every editor shows it |
| `label` | `relatedInformation`, at the same place |
| `Severity` | error or warning |
| `W0013` (deprecated) | the `Deprecated` tag, so editors strike the name |

A file with no diagnostics is published with an empty list, so the editor
clears what it showed before.

## Positions: bytes, UTF-16 and UTF-8

The compiler counts a position in bytes. LSP counts a *column*, by default
in UTF-16 code units, unless client and server agree on another encoding
at start. The same text gives three columns. In `"héllo"` the `l` after the
`é` is at byte 3, but at unit 2 in UTF-16 and in UTF-32, because the `é` has
two bytes and one unit.

`text.rs` is the conversion. `Encoding::negotiate` picks the first encoding
the editor lists, `LineIndex::position` turns a byte offset into a line and
column, and `LineIndex::offset` does the opposite, clamping a position past
the end so a stale position cannot panic. UTF-8 is the cheap case, since it
needs no conversion; UTF-16 is what VS Code uses.

## Known limits

- The whole text is sent on every change, and the whole program is checked
  again. It is fast for the programs of this repository; a very large
  project would want incremental checking.
- The members of a result (`OrElse`, `OrThrow`) are not offered after a dot.
- No rename, find references, formatting or code actions.
- Signature help needs a call that parses: while `Foo(1, ` is still
  unclosed, editors that close the parenthesis for you work best.
- Highlighting is not the server's job; it comes from a grammar.
- A debugger is another protocol, the Debug Adapter Protocol.

## One exception to "no outside code"

The rest of the compiler uses only Rust's standard library. The language
server uses `lsp-server` (the message framing), `lsp-types` (the shape of
every message) and `serde_json`, because a protocol implemented twice is a
bug waiting to happen. They live in `bazz-lsp` alone, pinned to exact
versions.

## Where to read the code

- `crates/bazz-lsp/src/server.rs`: the loop and the capabilities.
- `crates/bazz-lsp/src/workspace.rs`: which files make a program.
- `crates/bazz-lsp/src/lookup.rs`: what is under the cursor.
- `crates/bazz-cli/tests/lsp.rs`: every feature, driven over stdio the way
  an editor drives it, including a client with no snippets and plain-text
  hover.
