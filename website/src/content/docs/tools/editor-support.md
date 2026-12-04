---
title: Editor support
description: Use Bazz in VS Code, Neovim, Helix, Zed, Emacs and any editor that speaks the Language Server Protocol.
---

Bazz has one language server, `bazz lsp`, and it works with any editor
that speaks the [Language Server Protocol](https://microsoft.github.io/language-server-protocol/).
It is part of the `bazz` command, so there is nothing else to install: if
`bazz --version` works, the server is there.

```mermaid
flowchart LR
  editor["Your editor"] <-- "LSP over stdin and stdout" --> server["bazz lsp"]
  server --> compiler["the compiler: parser, checker, projects"]
```

## What you get

| Feature | What it does |
|---------|--------------|
| Diagnostics | The compiler's errors and warnings, with their codes (`E0010`), the explanation and the help line, as you type. |
| Hover | The type of a name or an expression and its `///` doc comment, also for the standard library. |
| Go to definition | Your declarations. For the library, the file `library/Bazzulto/....bazz` that declares it. |
| Completion | Keywords, locals and parameters in scope, members after a dot (by the inferred type, library types included) and namespaces after `import`. |
| Outline | The classes, functions and members of the file. |
| Signature help | The parameters of the call you are typing, with the current one marked. |

The server finds your program as `bazz check` does: the nearest
`.bazzproj` or `.bazzsln` above the file, else the folder if it has a
`main.bazz`, else the file alone. It reads the text you have not saved
yet.

The server reads what your editor supports when it starts, and adapts:
it counts columns in the encoding your editor prefers (UTF-8, UTF-16 or
UTF-32), sends Markdown only if your editor shows it, and offers snippets
only if your editor can expand them.

## Highlighting is a separate piece

A language server does not color code. Highlighting comes from a grammar,
and editors use different kinds. Bazz ships a **TextMate** grammar
(`editors/vscode/syntaxes/bazz.tmLanguage.json`), which VS Code and this
website use. Neovim, Helix and Zed color code with **tree-sitter**
grammars instead, and Bazz has none yet, so those editors give you the
language server without colors. A tree-sitter grammar is not part of this
work.

## VS Code

The extension gives you highlighting, snippets, the language server, and
Run, Check and Build commands with a problem matcher.

1. Download `bazz-<version>.vsix` from the
   [releases page](https://github.com/Bazzulto/bazz/releases), or build it
   (see below).
2. Install it: `code --install-extension bazz-<version>.vsix`, or the
   Extensions view, the `...` menu, **Install from VSIX...**.
3. Open a folder with `.bazz` files. If `bazz` is not on your `PATH`, set
   `bazz.path`.

| Setting | Default | What it does |
|---------|---------|--------------|
| `bazz.path` | `bazz` | The `bazz` executable. `~` and `${workspaceFolder}` are expanded. |
| `bazz.saveBeforeRun` | `true` | Save the active file before Run, Check and Build. |
| `bazz.lsp.enable` | `true` | Start the language server. |
| `bazz.trace.server` | `off` | `messages` or `verbose` log the protocol in the **Bazz Language Server** output channel. |

The commands are **Bazz: Run**, **Bazz: Check**, **Bazz: Build
(release)** and **Bazz: Restart Language Server**; the play button in the
editor title runs the file. The `bazz` task type and the `$bazz` problem
matcher show errors in the Problems view:

```json
{
  "version": "2.0.0",
  "tasks": [{ "type": "bazz", "command": "check", "problemMatcher": ["$bazz"], "label": "Check" }]
}
```

To build the `.vsix` yourself:

```bash
cd editors/vscode
npm ci
npm run package
```

## Neovim

Neovim 0.11 and later, with its own LSP client:

```lua
vim.filetype.add({ extension = { bazz = "bazz" } })

vim.lsp.config("bazz", {
  cmd = { "bazz", "lsp" },
  filetypes = { "bazz" },
  root_dir = function(bufnr, on_dir)
    on_dir(vim.fs.root(bufnr, function(name)
      return name:match("%.bazzsln$") or name:match("%.bazzproj$") or name == "main.bazz"
    end))
  end,
})
vim.lsp.enable("bazz")
```

With [nvim-lspconfig](https://github.com/neovim/nvim-lspconfig) on an
older Neovim:

```lua
local configs = require("lspconfig.configs")
if not configs.bazz then
  configs.bazz = {
    default_config = {
      cmd = { "bazz", "lsp" },
      filetypes = { "bazz" },
      root_dir = require("lspconfig.util").root_pattern("*.bazzsln", "*.bazzproj", "main.bazz"),
    },
  }
end
require("lspconfig").bazz.setup({})
```

## Helix

In `~/.config/helix/languages.toml`:

```toml
[language-server.bazz]
command = "bazz"
args = ["lsp"]

[[language]]
name = "bazz"
scope = "source.bazz"
file-types = ["bazz"]
roots = ["main.bazz"]
comment-token = "//"
indent = { tab-width = 2, unit = "  " }
language-servers = ["bazz"]
```

Helix colors code with tree-sitter, so `.bazz` files get no highlighting
until a Bazz tree-sitter grammar exists. Diagnostics, hover, completion
and go to definition work.

## Zed

Zed learns about a language from an extension, and an extension needs a
tree-sitter grammar, so `.bazz` files cannot be registered with settings
alone. Once a Bazz language exists in Zed, point it at the server in
`settings.json`:

```json
{
  "lsp": {
    "bazz": { "binary": { "path": "bazz", "arguments": ["lsp"] } }
  }
}
```

## Emacs (eglot)

[Eglot](https://www.gnu.org/software/emacs/manual/html_mono/eglot.html)
is built into Emacs 29 and later:

```elisp
(define-derived-mode bazz-mode prog-mode "Bazz"
  "Major mode for Bazz."
  (setq-local comment-start "// "))
(add-to-list 'auto-mode-alist '("\\.bazz\\'" . bazz-mode))
(with-eval-after-load 'eglot
  (add-to-list 'eglot-server-programs '(bazz-mode . ("bazz" "lsp"))))
(add-hook 'bazz-mode-hook #'eglot-ensure)
```

## Any other editor

Sublime Text (LSP package), JetBrains IDEs (the LSP support or the LSP4IJ
plugin) and every other client need the same three facts:

- the command: `bazz lsp`, with no other arguments;
- the transport: standard input and output;
- the files: `*.bazz`, with the project files `*.bazzproj` and `*.bazzsln`
  marking the root of a workspace.

If something does not work, run `bazz lsp` by hand in a terminal: it waits
for messages and prints nothing, which is how you know the command starts.
Then look at your editor's LSP log. How the server works inside is in
[the language server](/bazz/compiler/10-language-server/).
