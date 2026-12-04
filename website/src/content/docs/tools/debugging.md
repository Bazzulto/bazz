---
title: Debugging
description: Debug a Bazz program from any editor that speaks the Debug Adapter Protocol, with bazz debug.
---

`bazz debug` runs a program under a debugger. You do not type it
yourself: your editor starts it and talks to it in the **Debug Adapter
Protocol** (DAP), a language that editors and debuggers share. One adapter
serves every editor that speaks it, so the set-up below is the same idea
in each: tell the editor to run `bazz debug`, and tell it which program to
launch.

What you get: breakpoints on lines (with conditions and hit counts), step
over, step in and step out, pause, a stop at an exception before it
unwinds, the stack, the variables with their fields and elements, and
expressions in the watch window, on hover and in the debug console,
including `Environment.Args`, static fields and properties that compute
their value. [Chapter
20](/bazz/spec/20-building-programs/#debugging) is the full reference.

## What you need

- A debug build. A program given as source is always one; a `.bzc` file
  must not be built with `--release`, which leaves out the positions and
  names a debugger needs, and `bazz debug` says so when you try.
- An editor with DAP support.

## Launch attributes

Every editor passes the same attributes in its `launch` request:

| Attribute | Meaning |
|-----------|---------|
| `program` | a `.bazz` file, a folder, a `.bazzproj` or `.bazzsln`, or a `.bzc` file (required) |
| `args` | the program's arguments, a list of strings |
| `cwd` | the folder to run in |
| `env` | environment variables, an object of strings |
| `stopOnEntry` | `true` to stop at the first statement |
| `evaluateGetters` | `false` to never run the code of a property when you watch, hover or expand (default `true`) |

## Two ways to connect

- `bazz debug` talks on its standard input and output. Most editors start
  an adapter this way.
- `bazz debug --port 4711` listens on `127.0.0.1:4711` for one client. Use
  `--port 0` to let it choose, and read the port from the line it prints.
  Start a new one for each session.

## Configure your editor

These snippets are starting points. Each editor names things its own way;
check its debugger documentation for the current spelling. The adapter is
tested as a DAP client would use it, over standard input and output and
over a port; the snippets were not run in each editor.

### Neovim (nvim-dap)

```lua
vim.filetype.add({ extension = { bazz = "bazz" } })

local dap = require("dap")
dap.adapters.bazz = { type = "executable", command = "bazz", args = { "debug" } }
dap.configurations.bazz = {
  {
    type = "bazz",
    request = "launch",
    name = "Debug this file",
    program = "${file}",
    cwd = "${workspaceFolder}",
  },
}
```

To connect over a port instead, use a server adapter:

```lua
dap.adapters.bazz = {
  type = "server",
  host = "127.0.0.1",
  port = "${port}",
  executable = { command = "bazz", args = { "debug", "--port", "${port}" } },
}
```

### Helix (`languages.toml`)

```toml
[[language]]
name = "bazz"
scope = "source.bazz"
file-types = ["bazz"]
roots = ["main.bazz"]

[language.debugger]
name = "bazz"
transport = "stdio"
command = "bazz"
args = ["debug"]

[[language.debugger.templates]]
name = "launch"
request = "launch"
completion = [{ name = "program", completion = "filename", default = "main.bazz" }]
args = { program = "{0}" }
```

### Zed

Zed reads launch configurations from `.zed/debug.json`. Register
`bazz debug` as the adapter's command, over stdio, in the way your version
of Zed documents for custom adapters, and launch with the attributes
above:

```json
[
  {
    "label": "Debug Bazz program",
    "request": "launch",
    "program": "$ZED_FILE"
  }
]
```

### Emacs (dap-mode)

```elisp
(require 'dap-mode)

(dap-register-debug-provider
 "bazz"
 (lambda (conf)
   (plist-put conf :dap-server-path '("bazz" "debug"))
   conf))

(dap-register-debug-template
 "Bazz: run this file"
 (list :type "bazz"
       :request "launch"
       :name "Bazz: run this file"
       :program (buffer-file-name)))
```

### JetBrains and other clients

Any client that can start an executable adapter, or connect to a port,
works: give it the command `bazz debug` (or `bazz debug --port <n>`) and
the launch attributes above.

### VS Code

The Bazz extension sets this up for you; nothing to configure. Install it
(see [editor support](/bazz/tools/editor-support/)), open a folder with a
`.bazzproj`, or a `.bazz` file, and press **F5**. With no `launch.json`
the extension debugs the folder's project, or the open file when no folder
is open. The `bazz` it runs is the one of the `bazz.path` setting.

For control, add a `.vscode/launch.json`:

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
      "stopOnEntry": false
    }
  ]
}
```

Click the gutter beside a line to set a **breakpoint**; right-click it for a
condition (`n == 3`, which may also read a property) or a hit count. The
keys are the ones VS Code uses for every language:

| Key | Does |
|-----|------|
| F5 | start, or continue |
| F10 | step over |
| F11 | step in |
| Shift+F11 | step out |
| F9 | toggle a breakpoint |
| Shift+F5 | stop |

**Watch and hover.** Add an expression to the Watch view, or point at a
name in the editor. All of these work:

```text
x            p.x            numbers[1]        scores["ana"]
Config.Max   MyApp.Settings.Name
Environment.Args    Environment.Args[0]    Environment.Args.Length
Environment.ExitCode    Math.PI    shape.Area
```

Methods (`shape.Area()`) are not called. A property that computes its
value (`Area: Float { get { ... } }`) runs its code to answer, with a budget
of instructions, no breakpoints inside it, and the program left as it
was; if it throws or never ends, you see the error and the program is
untouched. **What is not undone** is what the property wrote or printed, so
set `"evaluateGetters": false` in the configuration if your properties
have effects.

**The Variables view** has, besides Parameters, Locals, This and Globals,
an **Environment** scope (`Args`, expandable, and `ExitCode`) and a
**Statics** scope (the classes of your program with static state, and the
library's). A property that computes its value shows an eye icon: it runs
when you click it, not when you expand the object.

If you write an extension, the section below shows the contribution.
## For editor extensions: the `debuggers` contribution

An extension for VS Code adds a debugger of type `bazz` that runs
`bazz debug` as an executable adapter. In `package.json`:

```json
{
  "contributes": {
    "breakpoints": [{ "language": "bazz" }],
    "debuggers": [
      {
        "type": "bazz",
        "label": "Bazz",
        "languages": ["bazz"],
        "configurationAttributes": {
          "launch": {
            "required": ["program"],
            "properties": {
              "program": {
                "type": "string",
                "description": "A .bazz file, a folder, a .bazzproj or .bazzsln, or a .bzc file.",
                "default": "${file}"
              },
              "args": { "type": "array", "items": { "type": "string" }, "default": [] },
              "cwd": { "type": "string", "default": "${workspaceFolder}" },
              "env": { "type": "object", "additionalProperties": { "type": "string" }, "default": {} },
              "stopOnEntry": { "type": "boolean", "default": false },
              "evaluateGetters": { "type": "boolean", "default": true }
            }
          }
        },
        "initialConfigurations": [
          {
            "type": "bazz",
            "request": "launch",
            "name": "Debug this file",
            "program": "${file}"
          }
        ],
        "configurationSnippets": [
          {
            "label": "Bazz: Launch",
            "body": {
              "type": "bazz",
              "request": "launch",
              "name": "Debug ${1:program}",
              "program": "\\${file}"
            }
          }
        ]
      }
    ]
  }
}
```

The adapter is a command, so the extension supplies a descriptor factory
that starts it. `bazzPath` is the `bazz` the extension found, the same
one it uses for the language server:

```ts
vscode.debug.registerDebugAdapterDescriptorFactory("bazz", {
  createDebugAdapterDescriptor() {
    return new vscode.DebugAdapterExecutable(bazzPath, ["debug"]);
  },
});
```

Two things the extension should know:

- `bazz debug` honours `linesStartAt1`, `columnsStartAt1` and `pathFormat`
  from `initialize`, so VS Code needs no special setting.
- It never sends `runInTerminal`. The program's output arrives as `output`
  events in the Debug Console, and the program's standard input is empty
  (`Console.ReadLine` finds the input ended).
