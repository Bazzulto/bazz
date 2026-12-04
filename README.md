<p align="center">
  <img src="assets/logo/bazz-256.png" alt="The Bazz logo, a peach" width="128">
</p>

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

There is one way to fail: throw an `Error`. A function that can fail says
so with `throws`, and the compiler does not let its caller ignore it. The
caller catches the Error, or takes it as a value with the `try`
expression:

```bazz
function ParsePort(text: String) Int throws {
  var n = Int.Parse(text)            // throws if text is not a number
  if n < 1 || n > 65535 {
    throw new Error("port {n} out of range")
  }
  return n
}

try {
  Console.WriteLine(ParsePort("http"))
} catch (e: FormatError) {
  Console.WriteLine("not a number: {e.Message}")
} finally {
  Console.WriteLine("done")
}

var port, err = try ParsePort("8080")    // the Error as a value
var safe = (try ParsePort("http")).OrElse(80)
try ParsePort("443")                     // error E0012: the Error is discarded
```

The library throws its own classes of Error, such as an `IndexError` or
the `FormatError` above, which you catch by class. And a generic can read
any type from text through `IParsable<T>`, whose `Parse` is a static
method of the interface:

```bazz
function ReadAll<T>(lines: List<String>) List<T> throws where T : IParsable<T> {
  return lines.Map(line => T.Parse(line))
}

Console.WriteLine(ReadAll<Int>(["80", "443"]))   // [80, 443]
```

Code that walks a tree, like a compiler, asks what each node is with
type patterns:

```bazz
function Eval(e: Expr) Int {
  return e switch {
    Num n => n.value,
    Add a => Eval(a.left) + Eval(a.right),
    Mul m when m.left is Num zero && zero.value == 0 => 0,
    Mul m => Eval(m.left) * Eval(m.right),
    _ => 0
  }
}
```
## Getting started

Make a solution with a program and a library, then run it:

```bash
bazz new sln Shapes                 # Shapes.bazzsln: the projects built together
bazz new console App                # App/: a program that prints Hello, world!
bazz new library Geometry           # Geometry/: code other projects use
bazz sln add App/App.bazzproj Geometry/Geometry.bazzproj
bazz run                            # Hello, world!
```

To use the library from the program, add a reference to
`App/App.bazzproj`:

```toml
references = ["../Geometry/Geometry.bazzproj"]
```

then `import Geometry` in `App/main.bazz` and call
`Greeter.Hello("Ana")`. Only what the library marks `public` crosses to
the program. [Spec chapter 21](spec/21-projects-and-solutions.md)
explains projects and solutions.

A single file works too: `bazz run hello.bazz`.

Sending a built tool to other Macs needs it signed and notarized, which
`bazz build` leaves to Apple's own commands:
[distributing on macOS](docs/guides/distributing-on-macos.md).

Words after the program are its arguments, which the program reads with
`Environment.Args`; the library also reads files, keeps collections, does
math and dates, and matches regular expressions
([spec chapters 14 to 18](spec/README.md)):

```text
$ bazz run greet.bazz Ana Bo
```

```bazz
for name in Environment.Args {
  Console.WriteLine("hello, {name}")   // hello, Ana, then hello, Bo
}
```

## Status

The language is designed (read the [spec](spec/README.md)), and programs
run. This repo builds the real compiler step by step. Today it has the
lexer, the parser, the whole checker (names, namespaces, imports,
visibility, inference, overloads, the class rules and flow analysis:
a variable read before it is assigned, a missing `return`), and a
compiler to bytecode with a virtual machine and a mark-and-sweep garbage
collector, which replaced the first tree-walking interpreter. `bazz check
<program>` prints every mistake the compiler finds; `bazz run <program>`
also runs it, and `bazz run --dump-bytecode <program>` shows the bytecode.
`bazz doc <program> --out <dir>` turns its doc comments into Markdown
pages, and `bazz doc --library --out <dir>` does the same for the
standard library, which is declared in Bazz in `library/`.
`bazz build <program>` writes an executable that runs the program where
`bazz` is not installed.
A program is a file, a folder, or a project or solution, and `bazz new`
makes those.

The plan: lexer, parser, checker, a tree-walking interpreter, then bytecode
and a virtual machine with a garbage collector (done), then native AArch64
code.

## Versions and stability

Bazz has one version number for the language, its library and the
compiler; `bazz --version` prints it. From 1.0 on, a program that compiles
and runs with 1.x keeps compiling and behaving the same with every later
1.y: [spec chapter 19](spec/19-stability.md) says exactly what that
covers. What each version changes is in [CHANGELOG.md](CHANGELOG.md).

## Build and test

You need a Rust toolchain; [rustup](https://rustup.rs) installs the right
one from `rust-toolchain.toml`. Bazz has no other dependencies.

```bash
cargo build                    # builds the `bazz` binary
cargo test                     # unit tests and the golden test harness
cargo run -- run hello.bazz    # checks hello.bazz and runs it
```

To give a program to someone, build it once. `bazz build` checks it and
writes an executable, a copy of `bazz` that carries the compiled program
and runs it, with no `bazz` and no source needed
([spec chapter 20](spec/20-building-programs.md)):

```bash
cargo run -- build hello.bazz -o hello   # writes the executable hello
./hello                                  # runs it, as `bazz run hello.bazz` would
cargo run -- build --bytecode hello.bazz # writes hello.bzc, only the bytecode
cargo run -- run hello.bzc               # runs it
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
  bazz-check/    name resolution, type checking and flow analysis
  bazz-vm/       the heap and its GC, the bytecode compiler and virtual machine
  bazz-project/  project and solution files, references and build order
  bazz-cli/      the `bazz` command, `bazz build`'s executables, the test harnesses
library/         the standard library's declarations: signatures and docs, in Bazz
spec/            the language reference, one chapter per topic
docs/            how the compiler works, explained stage by stage
tests/golden/    example programs with their exact expected output
website/         the website, built from spec/, docs/ and the library's doc comments
tests/doc/       a sample program and the exact pages `bazz doc` makes for it
tests/projects/  sample solutions with what `bazz check` and `bazz run` print
tests/new/       what `bazz new` writes
STYLE.md         the voice of docs, comments and error messages; error codes
CONTRIBUTING.md  how to build, test and send a change
CHANGELOG.md     what each version of Bazz changed
```

## Learn more

- [The Bazz website](https://bazzulto.github.io/bazz/): the spec, the compiler docs and the API reference in one place (built from [website/](website/README.md))
- [How the compiler works](docs/README.md): the pipeline and each stage, for newcomers
- [The language reference](spec/README.md)
- [The style guide](STYLE.md), including the registry of error codes
- [Contributing](CONTRIBUTING.md)
- [The changelog](CHANGELOG.md)

Bazz is released under the [MIT License](LICENSE).
