# Bazz for Visual Studio Code

[Bazz](https://bazzulto.github.io/bazz/) is the programming language of
Bazzulto OS, made to be learned from. This extension gives you a friendly
editor for it: colors, snippets, errors as you type, hover, completion, and
one click to run and to debug your program.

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
- **Debugging** with F5: breakpoints, stepping, the stack, variables, watch
  and hover, including `Environment.Args`, static fields and properties.
  See [Debugging](#debugging).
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
code --install-extension bazz-<version>.vsix
```

Or open the Extensions view, choose the `...` menu, then **Install from
VSIX...**.

## How it works

The extension starts `bazz lsp`, a language server that speaks the Language
Server Protocol over standard input and output. VS Code sends it your text, and
it answers with errors, hover text and completions. To debug, it starts
`bazz debug`, which speaks the Debug Adapter Protocol.

```mermaid
flowchart LR
  editor["VS Code editor"] <--> ext["Bazz extension"]
  ext <-- "LSP over stdio" --> server["bazz lsp"]
  ext -- "tasks" --> cli["bazz run, check, build"]
  ext -- "debug adapter, DAP over stdio" --> dbg["bazz debug"]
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

## Debugging

Press F5 in a folder with a `.bazzproj` (or with a `.bazz` file open) to
debug it. With no `launch.json`, the extension debugs the workspace
folder, or the open file when there is no folder. Click the gutter to set a
breakpoint; a condition or a hit count is in its right-click menu.

| Key | Does |
|-----|------|
| F5 | start, or continue |
| F10 | step over |
| F11 | step in |
| Shift+F11 | step out |
| F9 | toggle a breakpoint |
| Shift+F5 | stop |

When the program stops you see its stack, its variables (Parameters, Locals,
This, Globals) and two more scopes: **Environment** lists `Args` and
`ExitCode`, and **Statics** lists the static fields and properties of your
classes and the library's. Add an expression to **Watch**, or hover over a
name in the editor. These work: `x`, `p.x`, `numbers[1]`, `Config.Max`,
`MyApp.Settings.Name`, `Environment.Args`, `Environment.Args[0]`,
`shape.Area` (a property that computes its value) and `Math.PI`. Methods are
not called. A property that computes its value shows an eye icon in the
Variables view: it runs when you click it, never by itself.

A `launch.json` configuration:

```json
{
  "version": "0.2.0",
  "configurations": [
    {
      "type": "bazz",
      "request": "launch",
      "name": "Debug the app",
      "program": "${workspaceFolder}/App/App.bazzproj",
      "args": ["--verbose"],
      "cwd": "${workspaceFolder}",
      "env": { "BAZZ_LEVEL": "debug" },
      "stopOnEntry": false,
      "evaluateGetters": true
    }
  ]
}
```

`evaluateGetters: false` stops the debugger from running the code of a
property, for properties that are not safe to run twice. The program has no
standard input in the debugger. A release build cannot be debugged; build
without `--release`. The `bazz` of `bazz.path` is the one that debugs.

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
npm test          # grammar, snippets, problem matcher and debugger contribution tests
npm run package   # bazz-<version>.vsix
```

To try it, open `editors/vscode` in VS Code and press F5. That starts an
Extension Development Host with the extension loaded. The snippet and matcher
tests also run `bazz check` when they find `target/debug/bazz` (build it with
`cargo build -p bazz-cli`) or a path in the `BAZZ` environment variable.

The grammar in `syntaxes/bazz.tmLanguage.json` is also used by the Bazz
website, so a change there changes both.

The icon is `images/icon.png`. The `LICENSE` file is a copy of the licence of
the repository (MIT).
