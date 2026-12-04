# Changelog

All notable changes to the Bazz extension are in this file. The format
follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). The
extension version follows the version of the Bazz compiler.

## [Unreleased]

### Added

- Debugging with `bazz debug`: a `bazz` debug type (F5, `launch.json`
  completion, breakpoints in `.bazz` files), a default configuration when
  there is no `launch.json`, and the launch attributes `program`, `args`,
  `cwd`, `env`, `stopOnEntry` and `evaluateGetters`. The adapter is the
  `bazz` of `bazz.path`.
- The Variables view shows Environment (`Args`, `ExitCode`) and Statics
  scopes, and watch and hover read `Environment.Args`, static fields and
  properties, and computed properties.

## [0.1.0] - 2026-12-03

First release.

### Added

- Syntax highlighting for `.bazz` files, and for `.bazzproj` and `.bazzsln` files.
- Language configuration: comments, brackets, auto-closing pairs, indentation,
  and `///` continuation when you press Enter in a doc comment.
- Snippets: `main`, `class`, `struct`, `function`, `switch`, `for`, `forrange`,
  `while`, `if`, `ifelse`, `try`, `tryfinally` and `command`.
- Language client for `bazz lsp`: diagnostics, hover, go to definition,
  completion, document symbols and signature help.
- Commands: Bazz: Run, Check, Build (release), Restart Language Server and
  Show Language Server Output, and a Run button in the editor title.
- A `bazz` task type, a task provider for run, check and build, and the
  `$bazz` problem matcher.
- Settings: `bazz.path`, `bazz.saveBeforeRun`, `bazz.lsp.enable` and
  `bazz.trace.server`.
