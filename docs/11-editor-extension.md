# The editor extension

The language server ([chapter 10](10-language-server.md)) knows what your
code means. It does not color it, run it, or add a button to an editor.
Those jobs belong to the **extension**, the small program that an editor
loads. This chapter is about the extension for Visual Studio Code, in
`editors/vscode`.

The rule that shapes it: **the extension is a thin client**. Everything that
needs to understand Bazz is in `bazz lsp`, so Neovim, Helix and Emacs get it
too. The extension only does what an editor must do itself.

```mermaid
flowchart LR
  subgraph vscode["VS Code"]
    host["extension host"]
    ext["Bazz extension (dist/extension.js)"]
    host --- ext
  end
  ext -- "starts, LSP over stdio" --> lsp["bazz lsp"]
  ext -- "tasks: run, check, build" --> cli["bazz"]
  grammar["TextMate grammar"] -.-> vscode
```

## What it contributes

Everything is declared in `editors/vscode/package.json` under
`contributes`, and VS Code reads it without running any code:

| Contribution | File | What it gives you |
|--------------|------|-------------------|
| `languages`, `grammars` | `syntaxes/bazz.tmLanguage.json`, `syntaxes/bazz-project.tmLanguage.json` | colors for `.bazz`, `.bazzproj` and `.bazzsln` |
| `languages` configuration | `language-configuration.json` | comments, brackets, auto-closing pairs, indentation, and `///` continuing on Enter |
| `snippets` | `snippets/bazz.code-snippets` | `class`, `function`, `switch`, `for`, `try`, `main`, `command` |
| `commands`, `menus` | `src/commands.ts` | Bazz: Run, Check, Build (release), and the play button in the editor title |
| `taskDefinitions`, `problemMatchers` | `src/tasks.ts` | the `bazz` task type and `$bazz`, which turns `error[E0043]: ...` and the ` --> file:line:col` line below it into entries of the Problems view |
| `configuration` | `package.json` | `bazz.path`, `bazz.saveBeforeRun`, `bazz.lsp.enable`, `bazz.trace.server` |
| `debuggers`, `breakpoints` | `package.json`, `src/debug.ts` | the `bazz` debug type, F5, `launch.json` completion, and breakpoints in `.bazz` files |

## How the server starts

`activate` in `src/extension.ts` only wires the modules together. The part
that matters is `startServer` in `src/client.ts`:

1. It reads `bazz.path` (`src/config.ts` expands `~` and
   `${workspaceFolder}`) and looks for the executable. If it is missing, it
   shows one message with a button that opens the setting, and does not
   loop.
2. It starts `<bazz> lsp` through `vscode-languageclient`, with the
   documents of language `bazz` (files and unsaved ones) as the selector.
   The client sends `initialize`, the server answers, and from then on
   VS Code asks the server for diagnostics, hover, completion, definition,
   the outline and signature help, with no more code in the extension.
3. A change to `bazz.path`, or **Bazz: Restart Language Server**, stops the
   client and starts it again.

The trace setting `bazz.trace.server` logs every message in the
**Bazz Language Server** output channel, which is the first place to look
when something does not work.

## Highlighting, and one grammar for two readers

A language server does not color code. Editors do it with a grammar, and
VS Code uses **TextMate** grammars: a JSON file of regular expressions
that give each piece of text a scope such as `keyword.control.bazz`, which
the theme turns into a color.

Bazz has one such grammar, `editors/vscode/syntaxes/bazz.tmLanguage.json`,
and two readers. The extension loads it for the editor, and
`website/astro.config.mjs` imports the same file so the code blocks of the
website are colored the same way. A change to the grammar therefore changes
both, and there is no copy to forget. Editors that color with tree-sitter
(Neovim, Helix, Zed) cannot read it, and a tree-sitter grammar is a separate
piece of work.

The tests of the grammar are in `editors/vscode/test/grammar`: each file
says, in comments, which scope the token under the arrow must have.

## Run, check and build

The commands run `bazz run`, `bazz check` and `bazz build --release` as
tasks of type `bazz`, so the output goes through the `$bazz` matcher. The
folder they run in is the nearest one, up to the workspace folder, that has
a `.bazzproj` or a `.bazzsln`, because `bazz` with no program uses the
project of the current folder. Without one, the active file is the program.

## Building and testing it

```bash
cd editors/vscode
npm ci
npm run compile   # esbuild bundles src/ into dist/extension.js
npm run lint      # eslint and tsc --noEmit
npm test          # grammar, snippets (checked with bazz check), the matcher and the debugger contribution
npm run package   # vsce makes bazz-<version>.vsix
```

Press F5 in the folder to start an Extension Development Host. The
version is the compiler's: `package.json` and the workspace `Cargo.toml`
must agree, and a release tag must match both. CI
(`.github/workflows/vscode-extension.yml`) builds the `.vsix` on every pull
request and attaches it to the release of a `v*` tag.

## How the debugger plugs in

`bazz debug` speaks the Debug Adapter Protocol, the debugging cousin of
LSP: an editor starts the adapter and sends it breakpoints and `next`
and `continue` requests. The adapter is part of `bazz`, so the extension
adds a declaration and two small objects. The extension does not
implement debugging, exactly as it does not implement the language.

```mermaid
flowchart LR
  user["F5 or a launch.json"] --> provider["ConfigurationProvider: fills in program"]
  provider --> factory["AdapterFactory: bazz.path debug"]
  factory --> adapter["bazz debug (DAP over stdio)"]
  adapter --> machine["the machine of docs/09-debugger.md"]
```

**The declaration** is the `debuggers` entry of `package.json`: type
`bazz`, language `bazz`, and the attributes of a `launch` request
(`program`, `args`, `cwd`, `env`, `stopOnEntry`, `evaluateGetters`). VS
Code reads it with no code running, and uses it to complete `launch.json`
and to check it. `initialConfigurations` and `configurationSnippets` are
what the **Add Configuration** button inserts. `breakpoints: [{"language":
"bazz"}]` is what allows a red dot in the gutter of a `.bazz` file at all.
The activation events `onDebugResolve:bazz` and
`onDebugDynamicConfigurations:bazz` wake the extension when a debug
session of this type starts, even if no `.bazz` file was open.

**`src/debug.ts`** has two classes, registered by `registerDebugger` in
`activate`:

- `AdapterFactory` is a `DebugAdapterDescriptorFactory`. VS Code asks it
  how to start the adapter, and it answers
  `new vscode.DebugAdapterExecutable(command, ["debug"])`, where `command`
  is `bazzPath()`, the **same setting `bazz.path` the language server
  uses**, with `~` and `${workspaceFolder}` expanded. If `findExecutable`
  does not find it, one error message says to set `bazz.path`, and no
  session starts.
- `ConfigurationProvider` is a `DebugConfigurationProvider`. VS Code calls
  `resolveDebugConfiguration` before every session, so it is the place to
  make a configuration complete.

**What F5 does with no `launch.json`.** VS Code passes an empty
configuration (no `type`, no `request`, no `name`). The provider fills in
`type: "bazz"`, `request: "launch"`, and `program`: the workspace folder,
whose `.bazzproj` or `.bazzsln` `bazz debug` finds as `bazz run` does; or,
when no folder is open, the file in the active editor. A configuration that
has a type but no `program` is refused with a message instead of starting
a session that would fail.

The rest of the session is not the extension's: the output goes to the
Debug Console as `output` events, the Variables view shows the scopes
`bazz debug` sends (including **Environment** and **Statics**), and the
watch, hover and debug console all send `evaluate`. How that works inside
is in the debugger chapter, `docs/09-debugger.md`; the test of the
contribution is `test/debugger.test.mjs`.

## Where to read the code

- `editors/vscode/package.json`: every contribution.
- `editors/vscode/src/client.ts`: starting `bazz lsp`.
- `editors/vscode/src/tasks.ts`: the task provider and the matcher.
- `editors/vscode/src/debug.ts`: the adapter factory and the configuration
  provider.
- `editors/vscode/syntaxes/bazz.tmLanguage.json`: the grammar.
