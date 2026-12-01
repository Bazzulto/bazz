# Bazz

Bazz is the programming language of Bazzulto OS, and `bazz` is its
compiler. Both are part of the [Bazzulto](https://github.com/Bazzulto)
project on GitHub.

It is an academic language. It exists so you can learn how a compiler works
from end to end, by reading one that explains itself: the source, the spec
and even the error messages are written to teach. It mixes the simplicity of
Go with the classes and expressiveness of C# and Kotlin.

## A taste of Bazz

Classes, inheritance and interfaces:

```bazz
interface IDescribable {
  function Describe() String
}

abstract class Shape : IDescribable {
  public readonly label: String

  protected new(label: String) {
    this.label = label
  }

  public abstract function Area() Float

  public function Describe() String {
    return "{label} with area {Area().Round(2)}"
  }
}

class Circle : Shape {
  readonly radius: Float

  public new(radius: Float) {
    base("circle")
    this.radius = radius
  }

  public override function Area() Float {
    return 3.14159 * radius * radius
  }
}

Console.WriteLine(new Circle(1.5).Describe())  // circle with area 7.07
```

Errors you expect are values. A function that can fail says so in its
return type, and the compiler does not let you ignore the Error:

```bazz
function ParsePort(text: String) (Int, Error) {
  var n = Int.Parse(text).Try()      // on error, return it to the caller
  if n < 1 || n > 65535 {
    return 0, new Error("port {n} out of range")
  }
  return n, null
}

var port, err = ParsePort("8080")    // handle it yourself
var safe = ParsePort("http").OrElse(80)
ParsePort("443")                     // error E0012: the Error is discarded
```

The same Error can be thrown, as an exception, for what should not happen.
A function that can throw says so with `throws`, and the library throws
its own exceptions, such as an `IndexError`, which you can catch by class:

```bazz
function Load(path: String) String throws {
  if path == "" { throw new FormatError("the path is empty") }
  return "contents of {path}"
}

try {
  Console.WriteLine(Load(""))
} catch (e: FormatError) {
  Console.WriteLine("bad path: {e.Message}")
} finally {
  Console.WriteLine("done")
}

var text, err = try Load("notes.txt")   // or turn the exception into a result
```

## Status

The language is designed (read the [spec](spec/README.md)), and programs
run. This repo builds the real compiler step by step. Today it has the
lexer, the parser, the checker up to types (names, namespaces, imports,
visibility, inference, overloads and the class rules) and a tree-walking
interpreter with a mark-and-sweep garbage collector. `bazz check
<program>` prints every mistake the compiler finds; `bazz run <program>`
also runs it. Not implemented yet: the flow checks of the checker (a
variable read before it is assigned, a missing `return`).

The plan: lexer, parser, checker, a tree-walking interpreter, then bytecode
and a virtual machine with a garbage collector, then native AArch64 code.

## Build and test

You need a Rust toolchain; [rustup](https://rustup.rs) installs the right
one from `rust-toolchain.toml`. Bazz has no other dependencies.

```bash
cargo build                    # builds the `bazz` binary
cargo test                     # unit tests and the golden test harness
cargo run -- run hello.bazz    # checks hello.bazz and runs it
```

Before you send a change, run what CI runs:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Repo layout

```text
crates/
  bazz-syntax/   source positions, tokens, diagnostics, lexer, parser, AST
  bazz-check/    name resolution and type checking; flow checks are next
  bazz-vm/       the heap and its GC, the interpreter; the virtual machine is next
  bazz-cli/      the `bazz` command and the golden test harness
spec/            the language reference, one chapter per topic
docs/            how the compiler works, explained stage by stage
tests/golden/    example programs with their exact expected output
STYLE.md         the voice of docs, comments and error messages; error codes
CONTRIBUTING.md  how to build, test and send a change
```

## Learn more

- [How the compiler works](docs/README.md): the pipeline and each stage, for newcomers
- [The language reference](spec/README.md)
- [The style guide](STYLE.md), including the registry of error codes
- [Contributing](CONTRIBUTING.md)

Bazz is released under the [MIT License](LICENSE).
