# 11. Namespaces, imports and visibility

```text
main.bazz
Shapes/Shape.bazz      namespace Shapes
Shapes/Circle.bazz     namespace Shapes
Geometry/Math.bazz     namespace MyApp.Geometry
```

```bazz
// Shapes/Circle.bazz
namespace Shapes

import MyApp.Geometry.{PI, Square}

public class Circle : Shape {         // Shape is in Shape.bazz: same namespace
  readonly radius: Float

  public new(radius: Float) {
    base("circle")
    this.radius = radius
  }

  public override function Area() Float {
    return PI * Square(radius)
  }
}
```

```bazz
// main.bazz
import Shapes

var c = new Circle(1.5)
Console.WriteLine(c.Describe())
```

A program bigger than one file needs two things: a way to group files, and
a way to decide what each group shows to the others. In Bazz, a
**namespace** groups files, **imports** bring names from other namespaces,
and **visibility** modifiers decide who can see what.

## Namespaces

Every file except `main.bazz` starts with a `namespace` line, and has only
one. Every file with the same namespace is part of the same group: they see
each other's declarations without any import, as if they were one big file.

The `namespace` line comes before any other code: before every import,
declaration and statement. Comments may come before it. A `namespace` line
anywhere else, including a second one, is error E0051:

```text
error[E0051]: the `namespace` line must come before any other code
 --> Shapes/Circle.bazz:2:1
  |
2 | namespace Shapes
  | ^^^^^^^^^^^^^^^^ this comes after other code
  |
  = help: a file has one `namespace` line, at the top; move it there or remove it
```

What you import is a namespace, never a file. You can move a class to
another file of the same namespace and nobody who uses it notices.

A namespace belongs to one project: two projects of one build cannot
declare the same namespace ([chapter 21](21-projects-and-solutions.md#visibility-across-projects)).

A file with no `namespace` line belongs to the **global namespace**. As in
C#, every file sees the global namespace without an import: its public
declarations from any namespace, and all of them from the other files of
the global namespace. `main.bazz` always belongs to it. Any other file
without a `namespace` line gets warning W0004: a library is easier to find
and to import when it names its namespace.

### The folder rule

The folder of a file, read as dotted segments, should be the end of its
namespace. `Shapes/Circle.bazz` fits `Shapes` or `MyApp.Shapes`;
`Net/Tcp/Socket.bazz` fits `MyApp.Net.Tcp`. A file at the root of the
project fits any namespace.

A mismatch is warning W0001, not an error:

```text
warning[W0001]: namespace MyApp.Utils does not match the folder `Misc/`
 --> Misc/Tools.bazz:1:1
  |
1 | namespace MyApp.Utils
  | ^^^^^^^^^^^^^^^^^^^^^ this file is in the folder `Misc/`
  |
  = help: move the file to `Utils/`, or change the namespace to end in `Misc`
```

Why a warning? The rule helps people find a file from its namespace, but it
is a convention for readers, not something the compiler needs.

### Bazzulto is the library's

`Bazzulto`, and every namespace whose name starts with `Bazzulto.`, belong
to the standard library ([chapter 13](13-the-bazzulto-namespace.md)). A
namespace of your own cannot be one of them, so `namespace Bazzulto` and
`namespace Bazzulto.Shapes` are error E0060:

```text
error[E0060]: the namespace `Bazzulto.Shapes` belongs to the library
 --> Shapes/Circle.bazz:1:1
  |
1 | namespace Bazzulto.Shapes
  | ^^^^^^^^^^^^^^^^^^^^^^^^^ `Bazzulto` and the namespaces inside it are the standard library
  |
  = help: name it after your program instead, such as `namespace Shapes`
```

Why? If your code could add names to `Bazzulto.IO`, an import of the
library would bring in your names too, and a name of the library could mean
something else in each program. Name your namespaces after your program
instead: `Shapes`, `MyApp.Geometry`.

### main.bazz

The program starts in `main.bazz`. Its top-level statements run from top
to bottom. In a project, only an exe has one, at the root of its sources
([chapter 21](21-projects-and-solutions.md#exe-and-library)). It belongs to the global namespace, so it has no `namespace`
line: one there is error E0026, as in C#, where top-level statements cannot
sit in a namespace:

```text
error[E0026]: main.bazz cannot have a `namespace` line
 --> main.bazz:1:1
  |
1 | namespace MyApp
  | ^^^^^^^^^^^^^^^ main.bazz is in the global namespace
  |
  = help: remove this line, and move what belongs to a namespace into a file of its own
```

Other files hold only declarations, so a statement at the top level of any
other file is error E0025:

```text
error[E0025]: `Shapes/Circle.bazz` has a statement at the top level
 --> Shapes/Circle.bazz:3:1
  |
3 | Console.WriteLine("loaded")
  | ^^^^^^^^^^^^^^^ only main.bazz runs statements
  |
  = help: move it into a function, or into main.bazz
```

Top-level declarations in `main.bazz` belong to the global namespace and
take no visibility modifier: one written there is error E0053.

The top-level variables and constants of `main.bazz` are visible in two
ways. Its statements see a variable from its line on, as in any block. Its
functions and classes see every one of them, wherever it is declared:
whether it already has a value when a function reads it is a question of
flow, not of names.

## Imports

There are three forms, plus a shortcut for one name:

```bazz
import Shapes                          // whole: every public name of the namespace
import MyApp.Geometry as Geo           // alias: Geo.Square, Geo.PI
import MyApp.Geometry.{PI, Square}     // selective: only these names
import MyApp.Net.Stream as NetStream   // one name, renamed
```

- **Whole**: `import A.B` brings in every public name of `A.B`, so you can
  write `Circle`. You may also qualify: `B.Circle` or `A.B.Circle`.
- **Alias**: `import A.B as N` brings in nothing unqualified; you write
  `N.Circle`. The `as` is required.
- **Selective**: `import A.B.{X, Y}` brings in only `X` and `Y`. A selective
  import cannot be aliased.
- **One name**: `import A.B.X` brings in only `X`; `import A.B.X as Z`
  brings it in as `Z`.

Only an imported namespace can qualify a name, and only in three
spellings: an alias (`N.Circle`), or the last segment (`B.Circle`) or the
full name (`A.B.Circle`) of a whole import. A selective or one-name import
does not make its namespace a qualifier, and neither does the file's own
namespace: its names are already visible bare.

`import A.B` names a namespace when one is called `A.B`, even if the
namespace `A` also declares a `B`; otherwise it is the one name `B` of
`A`.

An import that names a namespace that does not exist is error E0020. An
import that nothing uses is warning W0002; in a selective import, each
listed name that nothing uses gets its own W0002.

### Imports come first

At the top level, the imports come right after the `namespace` line (or at
the very start of `main.bazz`), before any declaration or statement. Then
the top of a file tells you every name it brings in, and nothing in the
middle of the file changes which names are visible below it. An import at
the top level after other code is error E0054:

```text
error[E0054]: an import comes after other code
 --> main.bazz:4:1
  |
4 | import Bazzulto.Text
  | ^^^^^^^^^^^^^^^^^^^^ the code starts on line 3
  |
  = help: move it up, next to the other imports at the top of the file; or, to use it in one place, put it inside that block
```

[Scoped imports](#scoped-imports) are different: inside a block, an import
may come anywhere, and it is visible from that line on.

### Scoped imports

An import may appear inside a function or a block. It is visible only in
that block, from that line on:

```bazz
function Backup(path: String) String {
  import MyApp.Files                 // only inside Backup
  var f = Open(path)
  return f.Read()
}
// Open("x") here is an error: the import above belongs to Backup.
```

Why? A name you need in one place should not crowd every other place. A
scoped import keeps it where it is used, and it is also an easy way to avoid
a name collision in the rest of the file.

### Ambiguous names

If two imports bring in the same name and you use it bare, the compiler
cannot know which one you mean. That is error E0022:

```bazz
import MyApp.Net
import MyApp.Files

var s = new Stream("x")   // error E0022: Net and Files both have Stream
```

A scoped import counts like any other: if an import of the block and an
import of the file bring in the same name, the name is ambiguous inside
that block.

It is an error only where the ambiguous name is used. Fix it by qualifying
the name (`new Net.Stream("x")`) or by importing one of them under another
name (`import MyApp.Files.Stream as FileStream`).

### No import cycles

Two namespaces that import each other, directly or through others, form a
cycle. That is error E0023, and the message shows the whole path:
`Shapes -> MyApp.Geometry -> Shapes`. A file that
imports its own namespace is the shortest cycle: `Shapes ->
Shapes`.

Why? Without cycles, namespaces have a clear order: each one can be
understood, checked and initialized after the ones it imports. Usually the
fix is to move the shared declarations to a third namespace that both
import.

## How a name is found

When you write a bare name, the compiler looks in this order and stops at
the first match:

1. local variables and parameters, innermost block first;
2. members of the current class, including the ones it inherits;
3. top-level variables of `main.bazz`, from its functions and classes;
4. the file's own namespace;
5. the global namespace;
6. imports, including scoped imports in the enclosing blocks;
7. the namespace `Bazzulto`, imported implicitly.

The own namespace comes before imports, so an import can never change the
meaning of a name your namespace already defines.

`Bazzulto` is the namespace of the library: `Int`, `String`, `List`,
`Error`, `Console`, `Debug` and the other types of
[chapter 13](13-the-bazzulto-namespace.md). Every file imports it without
writing it, as C# imports `System` for you, so its names are visible
everywhere. Its sub-namespaces, such as `Bazzulto.IO` or `Bazzulto.Text`,
are not: each needs an `import` like any other namespace. The implicit
import is the last step, so, as in C#, a declaration may have the same
name as a library type (`class Console`, `class Error`): it hides the
library's where it is visible, because the closer scope wins. That is not
an error.

The library's name is still there, through its namespace: a qualified
name that starts with `Bazzulto` always means the library's declaration.

```bazz
class Console {
  public static function WriteLine(value: Int) { }
}

Console.WriteLine(1)                    // your Console
Bazzulto.Console.WriteLine("hello")     // the library's
var n: Bazzulto.Int = 0                 // a type works the same way
```

A match stops the search even when the code may not see it. If a class
inherits a private member `count`, a bare `count` in that class is error
E0021, even when a `count` exists further down the list.

## Visibility

Four modifiers decide who can see a declaration, from the narrowest to the
widest:

| Modifier | Who can see it |
|----------|----------------|
| `private` | only its class |
| `protected` | its class and every class derived from it, in any namespace |
| `internal` | every file of its namespace, which is in one project |
| `public` | everyone, including other namespaces that import it and the projects that reference its project |

What you get without a modifier depends on where the declaration is:

| Where | No modifier | `internal` | `public` |
|-------|-------------|------------|----------|
| Top level: class, struct, interface, enum, function, const | the whole namespace | the same as no modifier (warning W0003: redundant) | importers too |
| Class member: field, property, indexer, method, constructor, const | private: this class only | the whole namespace | importers too |

On a class member, `protected` opens it to the class and its derived
classes. It does not exist at the top level.

```bazz
namespace MyApp.Store

public class Inventory {
  items: List<String>             // private to Inventory
  protected label: String         // Inventory and classes derived from it
  internal count: Int             // the whole MyApp.Store namespace
  public readonly owner: String   // everyone who imports MyApp.Store
}

function Report(inv: Inventory) String {   // the whole namespace, not importers
  return "{inv.owner} has {inv.count} items"
}
```

Why these defaults? At the top level, the unit you import is a namespace,
so a declaration is shared with its namespace unless you publish it. Inside a
class, a member is an implementation detail until you decide otherwise: you
open things on purpose, never by accident.

The rules that follow from this:

- `private` on a class member means the same as no modifier.
- The values of an enum are public, like the enum: an enum exists to name
  them. Its methods follow the rule of class members.
- `private` at the top level is error E0053: top-level declarations
  always belong to their namespace.
- `protected` at the top level is error E0024: there is no class to derive
  from, so it has no meaning there.
- A private member is not visible to derived classes. A protected one is,
  even when the derived class lives in another namespace: `protected`
  follows inheritance, not namespaces.
- To `override` a method, the derived class must see it. A private method
  cannot be overridden (error E0036); a protected, public, or same-namespace
  internal one can.
- An interface method is public, or `internal` when marked, and the method
  that implements it has exactly the same visibility
  ([chapter 6](06-classes.md#visibility-of-interface-methods)).
- Code in `main.bazz` is in the global namespace, so it sees everything
  the global namespace declares, and only the public declarations and
  members of other namespaces.
- Across projects, only `public` crosses: a project sees the public
  declarations and members of the libraries it references, and nothing
  internal of them
  ([chapter 21](21-projects-and-solutions.md#visibility-across-projects)).

Using a name that exists but is not visible here is error E0021. The
message says why: "`count` is internal to MyApp.Store", "`items` is
private to Inventory", "`label` is protected in Inventory".
