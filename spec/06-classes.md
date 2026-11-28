# 6. Classes

```bazz
class Point {
  x: Int
  y: Int

  public new(x: Int, y: Int) {
    this.x = x
    this.y = y
  }
}

var p = new Point(3, 4)
Console.WriteLine(p)     // Point { x: 3, y: 4 }
```

A **class** describes a kind of object: the data it holds (its **fields**)
and what it can do (its **methods**). `new Point(3, 4)` makes one object of
that class, an **instance**, and runs its **constructor** `new(...)`.

This chapter uses one example throughout, the shapes from
[tests/golden/02-classes.bazz](../tests/golden/02-classes.bazz).

A member is private to its class unless you say otherwise, so the examples
mark members `public` where code outside the class uses them, like the
constructor above. [Visibility](#visibility-of-members) is explained at the
end of the chapter.

## Fields

```bazz
class Rect {
  readonly w: Float
  readonly h: Float
  label: String = "rect"
}
```

A field always has a type. It may have an initial value. Fields are not
inferred, for the same reason function signatures are not: you should be
able to read a class without reading its code.

Inside the class, you can use a field by its name alone (`w * h`) or with
`this.` (`this.w`). `this` is the object the method was called on. It exists
only inside methods and constructors.

### readonly

A `readonly` field can be assigned only in the constructor of its class.
After the object is built, it never changes. Assigning it anywhere else is
error E0014:

```bazz
class Config {
  readonly path: String
  new(path: String) { this.path = path }   // fine: in the constructor

  function Move(to: String) {
    path = to                              // error E0014
  }
}
```

Why have it? An object whose fields cannot change is easier to reason
about: once you have checked it, it stays checked.

## Methods

```bazz
function Area() Float {
  return w * h
}
```

A method is a function declared inside a class. You call it on an instance:
`rect.Area()`. Inside the class, other methods are called by name alone:
`Area()`.

A class holds one member per name: there is no overloading in v1, and a
field and a method cannot share a name either. A second member with a
name already used in the class is error E0018
([chapter 4](04-declarations.md#scopes)).

### static

A `static` function belongs to the class, not to an instance. It has no
`this`. You call it on the class name:

```bazz
abstract class Shape {
  public static function Largest(list: List<Shape>) Shape { ... }
}
var big = Shape.Largest(shapes)
```

Inside a static function there is no object, so `this`, and the fields
and methods that belong to each object, do not exist there. Using one is
error E0048, and so is reaching a static member through an object
(`big.Largest(...)`) or an instance member through the class
(`Shape.Area()`):

```text
error[E0048]: `radius` needs an object, and Unit is static
 --> main.bazz:3:48
  |
3 |   public static function Unit() Float { return radius }
  |                                                ^^^^^^ `radius` belongs to each object, and a static member has none
  |
  = help: pass the object as a parameter, or remove `static`
```

A `static readonly` field also belongs to the class. Its initializer runs
the first time the field is used, and after that the field never changes.
Use it for a value that is fixed but cannot be a `const`, because it is
computed:

```bazz
class Config {
  public static readonly DEFAULT_PATH: String = Home() + "/.config"
}
Console.WriteLine(Config.DEFAULT_PATH)  // the initializer runs here, once
```

Why on first use? A program only pays for the fields it touches, and the
order of initialization follows the order of use, which you can see in the
code.

A static field must be `readonly`. A `static` field that can change is error
E0039: a value shared by the whole program that anyone can change is hard to
follow, and v1 has no need for one. Keep changing state in an object and
pass the object where it is needed.

### Constants

A class may hold `const` declarations: `const SIDES = 4`. They work like
[top-level constants](04-declarations.md#constants-const): the value must be
known at compile time.

## Constructors

The constructor is written `new(...)`, with no `function` keyword and no
name. A class has at most one; a second one is error E0018. If a class declares none and its base class
needs no arguments, `new Point()` builds it with only its initial values.

### Constructors that can fail

Some objects cannot always be built: a `File` for a path that does not
exist, for example. A constructor declared `new(...) Error` may fail:

```bazz
class File {
  public readonly path: String

  public new(path: String) Error {
    if !Exists(path) {
      return new Error("no such file: {path}")
    }
    this.path = path
  }
}

var f, err = new File("/etc/motd")             // (File, Error)
var g = new File("/etc/motd").Try()            // or propagate it
var h = new File("/nope").OrPanic("no file")   // or panic
```

With a fallible constructor, `new File(path)` gives a `(File, Error)`
result, used like any other ([chapter 9](09-errors.md)). An infallible
constructor gives the object directly.

Inside a fallible constructor, `return new Error(...)` stops the construction.
The half-built object is thrown away and the garbage collector frees it, so
nobody can ever see an object that failed to build. Reaching the end of the
constructor means success.

Why not a factory function such as `File.Open(path)`? It would work, but
then `new File(...)` and `File.Open(...)` would be two ways to build the same
thing, and you would have to know which one to use. Here there is one way,
and the type tells you whether it can fail.

## Inheritance

```bazz
class Circle : Shape {
  readonly radius: Float

  public new(radius: Float) {
    base("circle")
    this.radius = radius
  }
}
```

`class Circle : Shape` makes Circle a **derived class** of the **base
class** Shape. A Circle has every field and method of a Shape, and can be
used wherever a Shape is expected:

```bazz
var shapes: List<Shape> = [new Circle(1.5), new Rect(2, 3.5)]
```

Bazz has **single inheritance**: a class has at most one base class. This
keeps it always clear where a method comes from. Inheritance cycles, of
classes or of [interfaces](#interfaces), are error E0041:

```text
error[E0041]: `Shape` inherits from itself: Shape -> Circle -> Shape
 --> main.bazz:1:7
  |
1 | class Shape : Circle { }
  |       ^^^^^ this class is part of an inheritance cycle
  |
  = help: change one of the bases, so that none of them leads back here
```

### Calling the base constructor

`base(args)` runs the base class constructor. It can appear only inside a
constructor; `base.Method()` only inside a method or a constructor of a
derived class (E0048 elsewhere). If the base constructor takes arguments,
or can fail, the derived class must have a constructor that calls
`base(...)`. Leaving it out is error E0059:

```text
error[E0059]: the constructor of `Circle` does not call `base(...)`
 --> main.bazz:5:10
  |
5 |   public new() { }
  |          ^^^ the constructor of Shape needs to run
  |
  = help: call it first thing in the constructor: `base(...)`
```

If the base constructor can fail, the derived constructor must be able to
fail too, and must pass the failure on:

```bazz
class LoggedFile : File {
  public new(path: String) Error {
    base(path).Try()
    Console.WriteLine("opened {path}")
  }
}
```

### abstract and override

```bazz
abstract class Shape {
  public abstract function Area() Float

  public function Describe() String {
    return "{label} with area {Area().Round(2)}"
  }
}

class Circle : Shape {
  public override function Area() Float {
    return 3.14159 * radius * radius
  }
}
```

An `abstract` method has no body: it says "every derived class provides
this". Only an `abstract class` may hold abstract methods (E0053
elsewhere), and you cannot create an instance of an abstract class:
`new Shape(...)` is error E0047.

```text
error[E0047]: `Shape` cannot be created with `new`
 --> main.bazz:2:13
  |
2 | var s = new Shape()
  |             ^^^^^ `Shape` is an abstract class
  |
  = help: create an instance of a class that derives from it or implements it
```

A derived class replaces a base method with `override`. The rules:

- A non-abstract derived class must override every abstract method
  (E0057, below).
- `override` must match a method of a base class, with the same signature:
  the same parameter types and the same result, once the type arguments
  of the base are filled in. Anything else is error E0055.
- The base method must be visible to the derived class: `protected`,
  `internal` (in the same namespace) or `public`. A `private` method belongs
  to its class alone and cannot be overridden; trying is error E0036.
- The override keeps exactly the visibility of the base method. A
  `protected` method is overridden as `protected`, a `public` one as
  `public`. Changing it is error E0040: code that sees the base method must
  see the override the same way, wherever it calls it.
- A method with the same name as a base method it can see, but no
  `override`, is error E0056. You never replace a method by accident.
- `static` functions cannot be `abstract` or `override` (E0053).
- An abstract method must be visible to derived classes, so it cannot be
  `private` (E0053). `protected` is the usual choice.

```text
error[E0055]: `Area` does not match the signature of `Shape.Area`
 --> main.bazz:5:28
  |
5 |   public override function Area() Int { return 1 }
  |                            ^^^^ the parameters or the result differ
  |
  = help: write the same parameters and result as `Shape.Area`
```

```text
error[E0056]: `Area` replaces `Shape.Area` without `override`
 --> main.bazz:5:19
  |
5 |   public function Area() Float { return 1.0 }
  |                   ^^^^ Shape already has a method `Area`
  |
  = help: write `override` to replace it, or give this method its own name
```

When `Describe` calls `Area()`, the version that runs is the one of the
actual object: a Circle's `Area` for a Circle. This is called **dynamic
dispatch**.

`base.Method()` calls the base class version from an override:

```bazz
public override function Describe() String {
  return base.Describe() + " ({w} x {h})"
}
```

## Interfaces

```bazz
interface Describable {
  function Describe() String
}

abstract class Shape : Describable {
  public function Describe() String { ... }
}
```

An **interface** is a list of method signatures with no bodies and no
fields. A class that lists it promises to have those methods. A class has at
most one base class but may implement many interfaces. The base class comes
first: `class Circle : Shape, Describable, Drawable`. A class anywhere
else in the list is error E0042, and so is a type that is neither a class
nor an interface, such as `Int`:

```text
error[E0042]: `Shape2` is a class, but only the first base can be a class
 --> main.bazz:2:23
  |
2 | class Circle : Shape, Shape2 { }
  |                       ^^^^^^ a class has one base class at most, and it comes first
  |
  = help: put `Shape2` first, or name an interface here
```

A class that does not implement every method of its interfaces, with the
same signature, is error E0057, unless it is abstract; so is one that
leaves out an abstract method it inherits. You cannot create an instance
of an interface (E0047).

```text
error[E0057]: `Circle` does not implement `Shape.Area`
 --> main.bazz:4:7
  |
4 | class Circle : Shape { }
  |       ^^^^^^ Circle is not abstract, so nothing may be missing
  |
  = help: add the missing method to Circle, or make it `abstract class Circle`
```

### Interfaces that extend interfaces

An interface can build on others. It lists them after a `:`, the way a class
lists its base:

```bazz
interface Shape : Describable, Comparable<Shape> {
  function Area() Float
}
```

`Shape` now asks for `Area`, plus `Describe` from `Describable` and
`CompareTo` from `Comparable<Shape>`. A class that implements `Shape` must
provide all three, and it can be used wherever any of the three interfaces
is expected. An interface extends only interfaces: naming a class after its
`:` is error E0042.

### Visibility of interface methods

An interface method is **public** unless you mark it `internal`:

```bazz
public interface Store {
  function Get(key: String) String?      // public: everyone may call it
  internal function Compact()            // only code in this namespace
}
```

An `internal` method is visible only in the namespace of the interface
([chapter 11](11-namespaces-and-visibility.md)). It lets a namespace keep a
helper in the interface without showing it to the code that imports it.

Writing `public` is allowed, but it is already the default, so it is
warning W0008:

```text
warning[W0008]: `public` on an interface method is redundant
 --> main.bazz:2:3
  |
2 |   public function Describe() String
  |   ^^^^^^ interface methods are already public
  |
  = help: remove `public`
```

On a method of an interface that is itself internal, `internal` says
nothing new either: nobody outside the namespace sees the interface, so
nobody sees the method. A top-level interface without a modifier is
internal ([chapter 11](11-namespaces-and-visibility.md#visibility)), so
this is warning W0009:

```text
warning[W0009]: `internal` on a method of an internal interface is redundant
 --> main.bazz:2:3
  |
2 |   internal function Compact()
  |   ^^^^^^^^ the interface is already visible only in its namespace
  |
  = help: remove `internal`, or make the interface `public`
```

`private` and `protected` have no meaning on an interface method: nobody
could call a private signature, and no class derives from a method. Both
are error E0053.

The method that implements an interface method has exactly its visibility:
`public` for a public one, `internal` for an internal one. Anything else is
error E0058, for the same reason an override keeps the visibility of the
base method: code that sees the interface method must see the
implementation the same way.

```text
error[E0058]: `Describe` implements `Describable.Describe` with another visibility
 --> main.bazz:5:12
  |
5 |   function Describe() String { return "circle" }
  |            ^^^^^^^^ `Describable.Describe` is public
  |
  = help: make `Describe` public, like the interface method
```

## Visibility of members

A class member without a modifier is **private** to its class: not even a
derived class can see it. Mark it `protected` to open it to derived classes,
`internal` to open it to its namespace, or `public` to open it to everyone.
The details are in [chapter 11](11-namespaces-and-visibility.md#visibility).

```bazz
public abstract class Shape {
  protected readonly label: String           // Shape and its derived classes
  protected abstract function Area() Float   // derived classes provide it

  public function Describe() String {
    return "{label} with area {Area().Round(2)}"
  }
}
```

`protected` follows inheritance, not namespaces: a class in another
namespace that derives from `Shape` sees `label` and can override `Area`.

## Modifiers

The words before a member say what kind of member it is: a visibility
(`public`, `protected`, `internal`, `private`), `static`, `readonly`,
`abstract` and `override`. Each word fits only some declarations:

| Modifier | Fits |
|----------|------|
| a visibility | classes, interfaces, functions, constants, every class member, and interface methods (only `public` or `internal`) |
| `static` | fields and methods |
| `readonly` | fields |
| `abstract` | classes and methods |
| `override` | methods |

The words may come in any order, but every declaration reads the same way
when they follow one order: the visibility, then `static`, `abstract`,
`override` and `readonly`. Another order is warning W0007, and the help
line gives the words in the usual order:

```text
warning[W0007]: the modifiers are not in the usual order
 --> main.bazz:2:3
  |
2 |   static public readonly LIMIT: Int = 10
  |   ^^^^^^^^^^^^^^^^^^^^^^ the order is visibility, static, abstract, override, readonly
  |
  = help: write `public static readonly`
```

A modifier on a declaration it does not fit, the same modifier written
twice, or two visibilities on one declaration is error E0053:

```text
error[E0053]: `readonly` does not apply to a method
 --> main.bazz:2:10
  |
2 |   public readonly function Area() Float { return 1.0 }
  |          ^^^^^^^^ only fields can be readonly
  |
  = help: remove `readonly`
```

## Printing an object

Every class derives from `Object`, the root of every type
([chapter 3](03-types.md#object)), even when it names no base class. So
every object has `ToString()`, which gives its text: `Point { x: 3, y: 4 }`
by default. `Console.WriteLine(p)`, an interpolation `"{p}"` and
`String.Format` all use it.

A class chooses its own text by overriding it. It is an override like any
other, so it says `override` (E0056 without it), keeps the signature
`() String` (E0055) and stays `public` (E0040):

```bazz
class Point {
  x: Int
  y: Int

  public new(x: Int, y: Int) {
    this.x = x
    this.y = y
  }

  public override function ToString() String {
    return "({x}, {y})"
  }
}

Console.WriteLine(new Point(3, 4))   // (3, 4)
```
