# 19. Projects and solutions

```text
Shapes.bazzsln
App/App.bazzproj           an exe: a program you run
App/main.bazz
Geometry/Geometry.bazzproj a library: code other projects use
Geometry/Circle.bazz       namespace Geometry
Geometry/Math.bazz         namespace Geometry
```

```toml
# Shapes.bazzsln
projects = ["App/App.bazzproj", "Geometry/Geometry.bazzproj"]
startup = "App"
```

```toml
# App/App.bazzproj
name = "App"
version = "1.0.0"
kind = "exe"
references = ["../Geometry/Geometry.bazzproj"]
```

```bazz
// App/main.bazz
import Geometry

var circle = new Circle(2.0)
Console.WriteLine(Describe(circle))   // a circle of area 12.57
```

```text
$ bazz run
a circle of area 12.57
```

A folder of files is enough for one program ([chapter 11](11-namespaces-and-visibility.md)).
Once a second program wants the same code, you need a way to share it
without copying it, and a way to say what each part shows to the others.
Bazz takes two ideas from .NET for that, in its own way:

- a **project** is a folder of `.bazz` files with a project file,
  `App.bazzproj`, that says what the folder makes: an **exe**, a program
  you run, or a **library**, code that other projects use;
- a **solution** is a file, `Shapes.bazzsln`, that lists projects that
  are built together.

Both files are TOML (<https://toml.io>), a small format of `key = value`
lines that people read and write by hand. A Visual Studio `.sln` is not
meant to be edited by hand; a Bazz solution is three lines you can type.

## The project file

A project file is called after its project, `<Name>.bazzproj`, and sits
in the project's folder. These are its keys:

| Key | Type | Default | What it says |
|-----|------|---------|--------------|
| `name` | String | required | the project's name: `App`, `MyApp.Geometry` |
| `version` | String | required | its version, `MAJOR.MINOR.PATCH`, such as `1.0.0` or `1.0.0-beta` |
| `kind` | String | required | `"exe"` or `"library"` |
| `sources` | String | `"."` | the folder of its `.bazz` files, from the project's folder |
| `exclude` | Array of Strings | `[]` | files and folders of `sources` that are not part of the project |
| `references` | Array of Strings | `[]` | the project files of the libraries it uses, from the project's folder |

```toml
# Geometry/Geometry.bazzproj
name = "Geometry"
version = "0.3.1"
kind = "library"
sources = "src"
exclude = ["Experiments"]
```

A **name** is made of parts joined by `.`; each part starts with a
letter and holds letters, digits and `_`. It is the name a library gets
as its namespace from `bazz new`, so it is one a namespace can have.

The **version** follows Semantic Versioning (<https://semver.org>): you
raise MAJOR when a change can break the projects that use yours, MINOR
when you add something, PATCH when you fix something. A label after a
`-`, such as `1.0.0-beta`, marks a version that is not final.

### The sources of a project

A project is every `.bazz` file under its `sources` folder, at any
depth, as with the folder form of `bazz run`. You do not list files: a
new file is part of the project as soon as it is in the folder. Paths
are taken from the `sources` folder, so `src/Shapes/Circle.bazz` is in
the folder `Shapes/` for the folder rule of [chapter 11](11-namespaces-and-visibility.md#the-folder-rule).

Two things are not part of it:

- what `exclude` lists: a file, or a folder with everything in it;
- a folder that holds a `.bazzproj` of its own: that folder is another
  project, even when it sits inside this one.

### Exe and library

An **exe** starts in `main.bazz`, at the root of its `sources` folder:
its statements run from top to bottom, as in [chapter 11](11-namespaces-and-visibility.md#mainbazz).
An exe with no `main.bazz` is error E0109.

A **library** runs nothing by itself. It has no `main.bazz` (error
E0110), and every one of its files starts with a `namespace` line (error
E0113): a library file in the global namespace would share it with every
project that uses the library.

Why a fixed `main.bazz`, and no key to name another file? A program
already starts in `main.bazz` when it is a folder of files, so a folder
becomes a project by adding one file, and the start of every Bazz program
is in the same place.

## The solution file

A solution file is called `<Name>.bazzsln`. These are its keys:

| Key | Type | Default | What it says |
|-----|------|---------|--------------|
| `projects` | Array of Strings | required | the project files of the solution, from the solution's folder |
| `startup` | String | the only exe | the name of the project `bazz run` runs |

`startup` is needed only when the solution has more than one exe. When
it names no project of the solution, or a library, that is error E0108;
so is `bazz run` on a solution with several exes and no `startup`.

A project of a solution may only reference projects the solution lists
(error E0111), so the solution file names everything that is built.

## References

```mermaid
flowchart LR
  App["App (exe)"] --> Geometry["Geometry (library)"]
  Tool["Tool (exe)"] --> Geometry
  Tool --> Charts["Charts (library)"]
  Charts --> Geometry
```

An arrow is a reference: `App` lists `../Geometry/Geometry.bazzproj` in
its `references`. A project can use the public declarations of the
libraries it references, and of the libraries those reference, at any
depth: `Tool` sees `Geometry` through `Charts`, as a .NET project sees
the references of its references. It sees nothing of a project it does
not reach that way: for `Geometry`, `App` does not exist.

A reference must lead to a library. An exe is the end of the line: no
project can reference one (error E0107). When two exes need the same
code, the code goes into a library that both reference.

Projects cannot reference each other in a cycle, directly or through
others (error E0105). The message shows the whole cycle:

```text
error[E0105]: projects reference each other in a cycle: Drawing -> Shapes -> Drawing
 --> Shapes/Shapes.bazzproj:5:15
  |
5 | references = ["../Drawing/Drawing.bazzproj"]
  |               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ this reference closes the cycle
  |
  = help: move what both need into a library that neither references, and reference it from both
```

Why? Without cycles, the projects have an order (below), and each one
can be understood and checked after the ones it uses. It is the rule of
imports between namespaces ([chapter 11](11-namespaces-and-visibility.md#no-import-cycles)),
one level up.

Two projects of one build cannot have the same name (error E0106): the
name is how `startup` and every message say which project they mean.

## Build order

The projects are built in **build order**: every project comes after
each project it references, directly or not. In the diagram above,
`Geometry` comes first, then `Charts`, then `App` and `Tool`. Projects
that do not depend on each other keep the order in which they are found.

A project is checked together with the projects it references, as one
program. `bazz check` checks every project in build order and prints each
message once. A project whose references have errors is not checked: its
own messages would mostly repeat theirs.

## Visibility across projects

[Chapter 11](11-namespaces-and-visibility.md#visibility) says who can see
a declaration inside a program. Projects add one rule: what crosses from
a library to the projects that use it is what is `public`.

| Modifier | Inside its project | In a project that references it |
|----------|--------------------|---------------------------------|
| `private`, `protected` | as in chapter 11 | as in chapter 11 |
| `internal`, or no modifier at the top level | its namespace | never |
| `public` | everyone | everyone |

```bazz
// Geometry/Math.bazz, in the library Geometry
namespace Geometry

const PI = 3.14159                     // internal: Geometry only

function Square(x: Float) Float {      // internal: Geometry only
  return x * x
}

public function Describe(circle: Circle) String {   // App can call it
  return "a circle of area {circle.Area().Round(2)}"
}
```

```bazz
// App/main.bazz, in the exe App, which references Geometry
import Geometry

Console.WriteLine(Square(3.0))   // error E0021: `Square` is internal to Geometry
```

`internal` already means "its namespace". Two rules make it mean "its
project" too:

- **A namespace belongs to one project.** Two projects of one build that
  declare the same namespace are error E0112. So what is internal to a
  namespace is internal to the project that declares it.
- **A library file has a `namespace` line** (E0113), so no library code
  is in the global namespace, which `main.bazz` of every exe shares.

Why not let a namespace span projects, as .NET does? In Bazz you import a
namespace, never a file or a project. If a namespace could live in two
projects, `import Geometry` would bring names from both, and an
`internal` declaration would be shared with code its author never saw.
One namespace, one project: the name you import tells you where its code
is.

`protected` follows inheritance, not projects: a class of an exe derived
from a public class of a library sees its protected members.

## Commands

| Command | What it does |
|---------|--------------|
| `bazz check` | checks the solution or project of the current folder |
| `bazz run` | checks and runs the project it runs (below) |
| `bazz check App.bazzproj`, `bazz run Shapes.bazzsln` | the same, on that file |
| `bazz new console <Name>` | makes the folder `<Name>/` with an exe project that prints `Hello, world!` |
| `bazz new library <Name>` | makes the folder `<Name>/` with a library project and one documented class |
| `bazz new sln <Name>` | makes `<Name>.bazzsln`, with no project yet |
| `bazz sln add <path>...` | adds project files to the solution of the current folder |

With no file, `bazz check` and `bazz run` use the current folder's
solution file when it has exactly one; otherwise its project file, when
it has exactly one. `bazz run` on a solution runs its `startup`, or its
only exe; on a project file, that project, which must be an exe.

A `.bazz` file, several files or a folder of files still work as in
[chapter 16](16-files-and-the-environment.md#how-a-program-gets-its-arguments):
a project is a way to grow a program, not the only way to write one.

`bazz new` never overwrites: if `<Name>` exists, it stops. `bazz sln
add` writes the path as you typed it, from the solution's folder, and
does nothing when the solution lists the project already.

A first solution, from nothing:

```text
$ bazz new sln Shapes
$ bazz new console App
$ bazz new library Geometry
$ bazz sln add App/App.bazzproj Geometry/Geometry.bazzproj
$ bazz run
Hello, world!
```

## Mistakes in project and solution files

Every mistake in a project or solution file is a diagnostic, in the format
of every other ([STYLE.md](../STYLE.md#the-format)), and points into the
file:

| Code | Mistake |
|------|---------|
| E0100 | the file is not TOML: a string not closed, a line with no `=`, a key written twice |
| E0101 | a required key is missing |
| E0102 | a key or a table the file does not have |
| E0103 | a value of the wrong type or shape: a number for a string, a `kind` other than `exe` and `library`, a version that is not `MAJOR.MINOR.PATCH`, a name that is not one |
| E0104 | a path that leads to nothing: a project of the solution, a reference, `sources`, an entry of `exclude` |
| E0105 | projects that reference each other in a cycle |
| E0106 | two projects with the same name |
| E0107 | a reference to an exe |
| E0108 | `startup` names no exe of the solution, or `bazz run` cannot tell which exe to run |
| E0109 | an exe with no `main.bazz` |
| E0110 | a library with a `main.bazz` |
| E0111 | a reference to a project the solution does not list |
| E0112 | a namespace declared by two projects |
| E0113 | a library file with no `namespace` line |

```text
error[E0102]: `refrences` is not a key of a project file
 --> App/App.bazzproj:4:1
  |
4 | refrences = ["../Geometry/Geometry.bazzproj"]
  | ^^^^^^^^^ this key is unknown
  |
  = help: did you mean `references`? The keys are `name`, `version`, `kind`, `sources`, `exclude`, `references`
```

The files are TOML, and Bazz reads the part of TOML they need: strings,
arrays, comments, and keys bare, quoted or dotted. Anything else that is
TOML, such as a number, `true` or a `[table]`, is read, and is the mistake
of a key that does not take it (E0103) or that does not exist (E0102).
