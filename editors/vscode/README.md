# Bazz for Visual Studio Code

[Bazz](https://bazzulto.github.io/bazz/) is the programming language of
Bazzulto OS, made to be learned from. This extension gives you a friendly
editor for it: colors, snippets, errors as you type, hover, completion, and
one click to run your program.

![Bazz code with syntax highlighting](images/screenshots/highlighting.png)

## What you get

- **Highlighting** for `.bazz` files: keywords, types, constants, strings with
  `{interpolation}`, `///` doc comments and numbers. `.bazzproj` and `.bazzsln`
  files get their own highlighting too.
- **Diagnostics** from the compiler, with the same messages and error codes
  you see in the terminal.

  ![A compiler error underlined in the editor](images/screenshots/diagnostics.png)

- **Hover** shows the type of a name and its doc comment.

  ![A hover with a type and its documentation](images/screenshots/hover.png)

- **Completion**, go to definition, document symbols and signature help.

  ![The completion list after typing a dot](images/screenshots/completion.png)

- **Run, Check and Build** from the editor title, the Command Palette or
  Terminal > Run Task, with errors in the Problems view.
- **Snippets** for the shapes you type most.
- **Editing help**: auto-closing brackets and quotes, indentation, and `///`
  continues on the next line when you press Enter.

## Requirements

You need the `bazz` compiler. Put it on your `PATH`, or set `bazz.path`.
Without it you still get highlighting and snippets, but not the language
server or the run commands. The
[Bazz site](https://bazzulto.github.io/bazz/) explains how to install it.

## Install

From a `.vsix` file:

```bash
code --install-extension bazz-0.1.0.vsix
```

Or open the Extensions view, choose the `...` menu, then **Install from
VSIX...**.

## How it works

The extension starts `bazz lsp`, a language server that speaks the Language
Server Protocol over standard input and output. VS Code sends it your text, and
it answers with errors, hover text and completions.

```mermaid
flowchart LR
  editor["VS Code editor"] <--> ext["Bazz extension"]
  ext <-- "LSP over stdio" --> server["bazz lsp"]
  ext -- "tasks" --> cli["bazz run, check, build"]
```

## Settings

| Setting | Default | What it does |
|---------|---------|--------------|
| `bazz.path` | `bazz` | The `bazz` executable. `~` and `${workspaceFolder}` are expanded. |
| `bazz.saveBeforeRun` | `true` | Save the active file before run, check and build. |
| `bazz.lsp.enable` | `true` | Start the language server. |
| `bazz.trace.server` | `off` | `off`, `messages` or `verbose`: log the protocol in the output channel. |

## Commands

| Command | What it does |
|---------|--------------|
| Bazz: Run | Runs the project of the active file, or the file alone. |
| Bazz: Check | Checks it without running. |
| Bazz: Build (release) | Writes a release executable (`bazz build --release`). |
| Bazz: Restart Language Server | Stops and starts `bazz lsp`. |
| Bazz: Show Language Server Output | Opens the output channel. |

The project of a file is the nearest folder, up to the workspace folder, that
holds a `.bazzproj` or `.bazzsln`. Without one, the file is the program.

## Snippets

| Prefix | Inserts |
|--------|---------|
| `main` | A greeting program |
| `class` | A class with a field, a constructor and a method |
| `struct` | A struct |
| `function` | A function |
| `switch` | A `switch` expression |
| `for`, `forrange` | A loop over a list, a loop over a range |
| `while` | A `while` loop |
| `if`, `ifelse` | An `if`, an `if` with `else` |
| `try`, `tryfinally` | `try` with `catch`, and with `finally` |
| `command` | A command line tool with `Bazzulto.CommandLine` |

## Tasks and the problem matcher

The extension offers `run`, `check` and `build --release` in Terminal > Run
Task. You can also write your own in `.vscode/tasks.json`:

```json
{
  "version": "2.0.0",
  "tasks": [
    {
      "type": "bazz",
      "command": "check",
      "program": "App/App.bazzproj",
      "problemMatcher": ["$bazz"],
      "label": "Check the app"
    },
    {
      "type": "bazz",
      "command": "run",
      "args": ["--verbose"],
      "label": "Run with a flag"
    }
  ]
}
```

`command` is `run`, `check` or `build`. `program` is relative to the workspace
folder. `release` adds `--release`. `args` are the words your program receives
(for `run`) or extra flags (for `build`). The `$bazz` matcher reads the
compiler's two-line errors:

```text
error[E0043]: a String is used where an Int is expected
 --> main.bazz:1:14
```

## Troubleshooting

**The language server does not start.** Open **Output** and choose **Bazz
Language Server**. If it says it cannot find `bazz`, install it or set
`bazz.path` to its full path. Then run **Bazz: Restart Language Server**. Set
`bazz.trace.server` to `verbose` to see every message.

**The error points at the wrong file.** The matcher resolves paths against the
workspace folder. Open the folder that holds your `.bazzproj`.

## Contributing

The extension lives in `editors/vscode` of the
[Bazz repository](https://github.com/Bazzulto/bazz). Its version follows the
compiler: `editors/vscode/package.json` and `version` in the root `Cargo.toml`
must agree, and a release tag `vX.Y.Z` must match both.

```bash
cd editors/vscode
npm ci
npm run compile   # bundle to dist/extension.js
npm run lint      # eslint and tsc
npm test          # grammar, snippets and problem matcher tests
npm run package   # bazz-0.1.0.vsix
```

To try it, open `editors/vscode` in VS Code and press F5. That starts an
Extension Development Host with the extension loaded. The snippet and matcher
tests also run `bazz check` when they find `target/debug/bazz` (build it with
`cargo build -p bazz-cli`) or a path in the `BAZZ` environment variable.

The grammar in `syntaxes/bazz.tmLanguage.json` is also used by the Bazz
website, so a change there changes both.

The icon is `images/icon.png`. The `LICENSE` file is a copy of the licence of
the repository (MIT).
