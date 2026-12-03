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

Methods may be **overloaded**: several methods of a class may share a name
when their parameter types differ, and a call picks the one that fits best,
as for functions ([chapter 4](04-declarations.md#overloading)). Any other
member holds its name alone: a field and a method, or a property and a
method, cannot share a name, and a second one is error E0018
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
name. A class may have several constructors with different parameter
types, and `new Point(...)` picks one the way a call picks an
[overload](04-declarations.md#overloading); two with the same parameter
types are error E0018. If a class declares none and its base class
needs no arguments, `new Point()` builds it with only its initial values.

### Constructors that can fail

Some objects cannot always be built: a `File` for a path that does not
exist, for example. A constructor that can fail is marked `throws`, and
throws ([chapter 9](09-errors.md)):

```bazz
class File {
  public readonly path: String

  public new(path: String) throws {
    if !Exists(path) {
      throw new Error("no such file: {path}")
    }
    this.path = path
  }
}

var f = new File("/etc/motd")                  // in the script, or a function marked `throws`
var g, err = try new File("/nope")             // or take the Error as a value
```

`new File(path)` is a `File`, as for any constructor, and the call can
throw, so it needs a place that deals with it (E0071, [chapter
10](10-exceptions.md#who-must-handle-what-can-throw)). When the
constructor throws, the half-built object is thrown away and the garbage
collector frees it, so nobody can ever see an object that failed to
build. Reaching the end of the constructor means success.

A constructor has no result: a type after its parameters, as in
`new(path: String) Error`, is error E0050, and the help shows `throws`.
`return` in a constructor takes no value.

Why not a factory function such as `File.Open(path)`? It would work, but
then `new File(...)` and `File.Open(...)` would be two ways to build the same
thing, and you would have to know which one to use. Here there is one way,
and the signature tells you whether it can fail.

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

Each element is still a Circle or a Rect while the program runs, and you
can ask which with a type pattern: `shape is Circle c`, or a `switch`
with an arm per class
([chapter 5](05-statements-and-expressions.md#type-patterns)).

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
the derived class must have a constructor that calls `base(...)`.
Leaving it out is error E0059:

```text
error[E0059]: the constructor of `Circle` does not call `base(...)`
 --> main.bazz:5:10
  |
5 |   public new() { }
  |          ^^^ the constructor of Shape needs to run
  |
  = help: call it first thing in the constructor: `base(...)`
```

The base constructor that runs, the one `base(...)` chooses or the one that
takes nothing, sets the fields of the base: it must not be able to end with
one of them unset, or the derived object would hold a field with no value
(error E0013, [chapter 4](04-declarations.md#assign-before-you-read)).

If the base constructor can fail, it is marked `throws`, and the derived
constructor must be marked `throws` too: what the base throws goes on out
of the derived one ([chapter 10](10-exceptions.md#constructors)).

```bazz
class LoggedFile : File {
  public new(path: String) throws {
    base(path)
    Console.WriteLine("opened {path}")
  }
}
```

### The order of construction

An object of a derived class is built from the root down. For
`new Circle(1.5)`:

1. the base class is built completely first: its own base the same way,
   then the initial values of `Shape`'s fields, in source order, then the
   body of `Shape`'s constructor;
2. then the initial values of `Circle`'s fields, in source order;
3. then the rest of the body of `Circle`'s constructor.

`base(...)` is the first thing a constructor does, so step 1 happens
there; a constructor that does not call it runs the base constructor that
takes nothing, before steps 2 and 3. If the base constructor throws, the
construction stops: steps 2 and 3 do not run.

The object is a `Circle` from the start. So a method the base constructor
calls is the derived class's override, as in C#. That override may read a
field of `Circle` that has no value yet, since steps 2 and 3 have not run.
Bazz has no implicit default values, so reading such a field throws an
`UnsetFieldError` ([chapter 10](10-exceptions.md#the-built-in-exceptions)), never a `null` or a 0
in disguise:

```bazz
class Base {
  public new() { Console.WriteLine(Show()) }
  public function Show() String { return "base" }
}

class Derived : Base {
  label: String = "derived"
  public new() { }
  public override function Show() String { return label }
}

var d = new Derived()   // throws: `label` is read before it is set
```

Keep base constructors from calling methods a derived class may
override, or make those methods read only what the base sets.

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
- With [overloading](#methods), a method replaces the base method with the
  same parameter types. A method with the same name and other parameter
  types replaces nothing: it is a new overload, and needs no `override`.
- The base method must be visible to the derived class: `protected`,
  `internal` (in the same namespace) or `public`. A `private` method belongs
  to its class alone and cannot be overridden; trying is error E0036.
- The override keeps exactly the visibility of the base method. A
  `protected` method is overridden as `protected`, a `public` one as
  `public`. Changing it is error E0040: code that sees the base method must
  see the override the same way, wherever it calls it.
- A method with the same name as a base method it can see, but no
  `override`, is error E0056. You never replace a method by accident.
- An override may drop the `throws` of the base method, but may not add
  one: code that calls the base method does not expect an exception
  (E0075, [chapter 10](10-exceptions.md#overrides-and-interfaces)).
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

An abstract method has no base version to run, so `base.Area()` on an
abstract `Area` is error E0065:

```text
error[E0065]: `base.Area` calls an abstract method
 --> main.bazz:5:55
  |
5 |   public override function Area() Float { return base.Area() }
  |                                                       ^^^^ `Shape.Area` has no body to run
  |
  = help: call `Area()` without `base.`, or give `Shape.Area` a body
```

## Interfaces

```bazz
interface IDescribable {
  function Describe() String
}

abstract class Shape : IDescribable {
  public function Describe() String { ... }
}
```

An **interface** is a list of method signatures with no bodies and no
fields, and of [properties](#properties) with no bodies, such as
`Count: Int { get; }`. Its name is `I` followed by a PascalCase name
([chapter 2](02-lexical-structure.md#naming)). A class that lists it
promises to have those methods and properties; a property is implemented
by a property of the same name and type. A class has at
most one base class but may implement many interfaces. The base class comes
first: `class Circle : Shape, IDescribable, IDrawable`. A class anywhere
else in the list is error E0042, and so is a type that is neither a class
nor an interface, such as `Int`. `Error` and its built-in classes are the
library's classes you may derive from
([chapter 9](09-errors.md#error-classes-of-your-own)):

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

An interface method may be marked `throws`, as a function is:
`function Load() String throws`. A method that implements one not marked
`throws` may not add it (E0075,
[chapter 10](10-exceptions.md#overrides-and-interfaces)). An interface
method may also be `static`: a promise about the class itself, [below](#static-methods-in-interfaces).

```text
error[E0057]: `Circle` does not implement `Shape.Area`
 --> main.bazz:4:7
  |
4 | class Circle : Shape { }
  |       ^^^^^^ Circle is not abstract, so nothing may be missing
  |
  = help: add the missing method to Circle, or make it `abstract class Circle`
```

### Static methods in interfaces

```bazz
interface IParsable<T> {
  static function Parse(text: String) T throws
}

class Version : IParsable<Version> {
  public readonly major: Int

  public new(major: Int) { this.major = major }

  public static function Parse(text: String) Version throws {
    return new Version(Int.Parse(text))
  }
}

var v = Version.Parse("2")
```

Most promises are about each object: every `IDescribable` can describe
itself. Some are about the class itself: "this type can be read from
text". There is no object yet to ask, so the promise is a `static`
method. The library's `IParsable<T>` is one
([chapter 13](13-the-bazzulto-namespace.md#reading-a-value-from-text-iparsablet)),
and a generic calls it through its type parameter, `T.Parse(text)`
([chapter 7](07-generics.md#static-methods-through-a-type-parameter)).

The rules:

- A static interface method is written like any interface method, with
  `static` before `function`, and no body. Only methods can be static in
  an interface: a `static` property there is error E0053.
- A class keeps the promise with a `static` method of the same name and
  signature, the interface's type arguments filled in: `Parse(text:
  String) Version` for `IParsable<Version>`. An instance method does not
  keep a static promise, nor a static method an instance one: both are
  E0057. The visibility (E0058) and `throws` (E0075) follow the rules of
  any interface method.
- A static method belongs to the class itself, so no derived class can
  provide it in its place. An abstract class must provide the static
  methods of its interfaces too, or it is E0057. A static method a class
  inherits from its base keeps the promise for it as well.
- The interface has no body to run, so calling the method through the
  interface, `IParsable.Parse("1")`, is error E0081. Call it through a
  class that keeps the promise, `Version.Parse("2")`, or through a type
  parameter. Through an object, `v.Parse("2")`, it is E0048, as for any
  static method.

```text
error[E0081]: `IMake.Make` is a static method of an interface, called through the interface
 --> main.bazz:4:15
  |
4 | var m = IMake.Make()
  |               ^^^^ `IMake.Make` has no body to run
  |
  = help: call it through a class that implements IMake, or through a type parameter constrained by it: `T.Make(...)`
```

### Interfaces that extend interfaces

An interface can build on others. It lists them after a `:`, the way a class
lists its base:

```bazz
interface IShape : IDescribable, IComparable<IShape> {
  function Area() Float
}
```

`IShape` now asks for `Area`, plus `Describe` from `IDescribable` and
`CompareTo` from `IComparable<IShape>`. A class that implements `IShape` must
provide all three, and it can be used wherever any of the three interfaces
is expected. An interface extends only interfaces: naming a class after its
`:` is error E0042.

### Visibility of interface methods

An interface method is **public** unless you mark it `internal`:

```bazz
public interface IStore {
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
error[E0058]: `Describe` implements `IDescribable.Describe` with another visibility
 --> main.bazz:5:12
  |
5 |   function Describe() String { return "circle" }
  |            ^^^^^^^^ `IDescribable.Describe` is public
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
| a visibility | classes, structs, interfaces, enums, functions, constants, every class member, the accessors of a property, and interface methods and properties (only `public` or `internal`) |
| `static` | fields, properties and methods; in an interface, methods only |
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

## Properties

```bazz
class Person {
  public Name: String { get; private set; }     // auto property
  public Age: Int { get; set; }
  public Born: Int { get; }                     // set only by the constructor

  public new(name: String, born: Int) {
    Name = name
    Born = born
  }

  public Initial: Char => Name[0]               // expression-bodied

  public Decade: Int {                          // computed
    get { return Born / 10 * 10 }
  }
}
```

A **property** is read and assigned like a field, `ana.Age = 31`, but code
decides what it holds. It is written as in C#: a name in PascalCase, a
type, then its **accessors**: `get` to read it and `set` to assign it. Why
not a field and two methods? Because the caller should not care whether a
value is stored or computed: `list.Length` reads the same either way, and
the class can change its mind later without changing its callers.

A property comes in three shapes:

- **auto**: `{ get; set; }` or `{ get; }`. The compiler stores the value
  for you. A property with only `get` can be set by the constructor of its
  class, as a [readonly](#readonly) field can, and by nothing else. The value is kept in a hidden field with no initial
  value, so it follows the rules of such a field: the constructor, or an
  [object initializer](#object-initializers), must set it (E0013, E0068).
- **computed**: `{ get { ... } set { ... } }`, each accessor a block. `get`
  returns a value of the property's type; inside `set`, `value` is the
  value being assigned. Either may be left out: a property with no `set`
  cannot be assigned.
- **expression-bodied**: `=> expression`, a `get` of one expression, as
  `Initial` above.

Auto accessors and accessors with a body do not mix in one property:
either the compiler stores the value, or your code does.

An accessor cannot be marked `throws`, so reading or assigning a property
never needs a `try`; code that can throw inside one must be handled there
([chapter 10](10-exceptions.md#properties-indexers-and-initial-values)).
The same holds for indexers.

An accessor may have a visibility of its own: `{ get; private set; }` can
be read by everyone who sees the property and assigned only inside its
class. Assigning it from outside is error E0021, and assigning a property
with no `set` is error E0049:

```text
error[E0021]: the `set` of `Name` is private to Person
 --> main.bazz:6:5
  |
6 | ana.Name = "Bo"
  |     ^^^^ it can be read here, but not assigned
  |
  = help: assign it inside Person, or make the `set` public
```

The visibility of an accessor must be narrower than the property's, as in
C#: `private` or `protected` or `internal` on a `public` property,
`private` on a `protected` or `internal` one. One as wide as the property,
or wider, would say nothing new or open what the property keeps closed,
so it is error E0070. `protected` and `internal` open to different code,
so neither is narrower than the other. A property with no modifier is
private in a class, and public in an interface.

```text
error[E0070]: `public set` is not less visible than `Balance`
 --> main.bazz:2:32
  |
2 |   internal Balance: Int { get; public set; }
  |                                ^^^^^^ `Balance` is internal
  |
  = help: an accessor's own visibility must be narrower than its property's; remove `public`, or make the property more visible
```

The same rule holds for the accessors of an indexer.

A property may be `static`. A static auto property with a `set` would be a
static field that can change, so it is error E0039, like one
([static](#static)).

The properties of the library, such as `.Length` of a String or a List and
`.Message` of an Error, are properties like these, without `set`.

## Indexers

```bazz
class Shelf {
  books: List<String>

  public new() { this.books = [] }

  public this[position: Int]: String {
    get { return books[position] }
    set { books[position] = value }
  }
}

var shelf = new Shelf()
shelf[0] = "Dune"
Console.WriteLine(shelf[0])
```

An **indexer** makes `c[i]` work on objects of a class, as it does on a
List. It is declared like a property named `this`, with one parameter in
brackets: `this[key: K]: V`, then `get` and `set` with bodies, or
`=> expression` for a `get` alone. The index must fit the parameter
(E0043), and the value has the indexer's type. An indexer stores nothing
itself, so it has no auto accessors. Without a `set`, `c[i] = v` is error
E0049. Indexing an object whose class declares no indexer is error E0045.

## Structs

```bazz
struct Point : IDescribable {
  public x: Int
  public y: Int

  public function Describe() String { return "({x}, {y})" }
}

var a = new Point { x = 1, y = 2 }
var b = a                  // a copy
b.x = 10
Console.WriteLine(a.x)     // 1: a did not change
Console.WriteLine(a == new Point { x = 1, y = 2 })   // true: same values
```

A **struct** is a value type: a variable holds the value itself, not a
reference to an object. Assigning a struct, or passing it to a function,
copies it, so changing the copy never changes the original. Its fields are
mutable, unless they are `readonly`. Two structs are equal when their
fields are: the compiler writes `Equals` and `HashCode` for them
([chapter 3](03-types.md#equality)).

Why have both? A class is right for something with an identity, which
several parts of a program share: a window, a file, an account. A struct is
right for a small piece of data that is only its value: a point, a color,
a date. Copying it is cheap, and nobody can change it behind your back.

A struct is written like a class, with `struct`, and may have fields,
properties, methods, constructors and indexers, and implement interfaces.
It does not take part in inheritance:

- its `:` lists interfaces only; a class there is error E0042;
- nothing derives from a struct: naming one as a base is error E0042;
- it cannot be `abstract`, and has no `protected` members (E0053).

A struct is often made with an [object initializer](#object-initializers):
`new Point { x = 1, y = 2 }`.

```text
error[E0042]: `Point` is a struct, and a struct cannot be a base
 --> main.bazz:2:16
  |
2 | class Point3 : Point { }
  |                ^^^^^ nothing derives from a struct
  |
  = help: make `Point` a class to derive from it, or name an interface here
```

## Object initializers

```bazz
class Circle {
  public radius: Float
  public color: String = "red"
}

var c = new Circle { radius = 2.0 }
var p = new Point { x = 1, y = 2 }
```

`new Circle { radius = 2.0 }` is an **object initializer**: it creates a
Circle with the constructor that takes no arguments, then sets each field
or property listed, as an assignment would. It works on any class or
struct that can be created with `new T()`; one that cannot, such as an
abstract class or a class whose constructors all take arguments, is the
same error as `new T()` would be (E0047, E0044).

Each name must be a field or a property of the type (E0010) that this code
may set: a `readonly` field is E0014, a property with no `set` is E0049, a
member it cannot see is E0021, and a value must fit its type (E0043). A
name listed twice is E0018. The fields are separated by commas, with no
comma after the last one.

Bazz has no implicit default values: a field holds what you gave it. So
every field of the type without an initial value must get one, either from
the constructor that takes no arguments or from the initializer. A field
that gets neither is error E0068:

```text
error[E0068]: `new Circle { ... }` leaves `radius` without a value
 --> main.bazz:6:13
  |
6 | var c = new Circle { color = "blue" }
  |             ^^^^^^ it has no initial value, and the constructor does not set it
  |
  = help: list it, as in `new Circle { radius = ... }`, or give it a value where it is declared
```

A field of a base class is the base constructor's to set, so the rule
looks at the fields the type declares itself. An auto property counts as
a field here: the compiler keeps its value in a hidden field with no
initial value, so the constructor or the initializer must set it (one
with only `get` can be set only by the constructor). Without an initializer,
`new Circle()` falls under the [definite assignment
rule](04-declarations.md#assign-before-you-read) instead: its constructor
must set every field that has no initial value.

## Enums

```bazz
enum Color {
  Red,
  Green,
  Blue

  public function ToHex() String {
    return this switch {
      Color.Red => "#f00",
      Color.Green => "#0f0",
      Color.Blue => "#00f"
    }
  }
}

enum Door { Open = 1, Closed = 2 }

var c = Color.Green
Console.WriteLine(c)                  // Green
Console.WriteLine(c.ToInt())          // 1
Console.WriteLine(Color.Red.ToHex())  // #f00
```

An **enum** is a type with a fixed list of named values, as in C#. You name
a value through its type, `Color.Red`, and compare values with `==`. The
values are separated by commas, with no comma after the last one, and
their names are PascalCase.

Every enum is backed by an Int. A value takes the number after the one
before it, starting at 0, unless it says otherwise: `Open = 1`. A number
written there must be an Int known at compile time, like a
[constant](04-declarations.md#constants-const) (E0033, E0043). Two values
may share a number, as in C#: `Low = 1, Minimum = 1`.
`value.ToInt()` gives the number; `ToString()` gives the name, `"Green"`,
and is what `Console.WriteLine` prints.

The other way, from a number to a value, can fail: not every Int is the
number of a value. So every enum has a static `FromInt(n: Int) Color
throws`, which gives the value with that number, and throws a
`ConversionError` when no value has it: `no value of Color has the
number 7` ([chapter 10](10-exceptions.md#the-messages)). When several
values share the number, it gives the first of them.

```bazz
var c = Color.FromInt(2)                      // Color.Blue
var d = (try Color.FromInt(7)).OrElse(Color.Red)
```

Unlike C#, an enum may declare methods, after its values. Inside one,
`this` is the value the method was called on, so `Color.Red.ToHex()` runs
`ToHex` with `this` equal to `Color.Red`. A method may also be `static`, and
is then called through the type, as in `Color.Default()` for a
`public static function Default() Color`. The values of an enum are
public; its methods follow the rule of class members, private unless they
say otherwise. A value carries no data of its own: it is a name and a
number, nothing more.

An enum has no constructor: `new Color()` is error E0047, and its values
cannot be assigned (E0049). A [`switch`](05-statements-and-expressions.md#switch)
over an enum is checked for the values it leaves out. Every enum you
declare is closed: its values are the ones you wrote. Some enums of the
library are open, and a `switch` over one needs a `_`
([chapter 13](13-the-bazzulto-namespace.md#open-and-closed-enums)).

## The members of Object

Every class derives from `Object`, the root of every type
([chapter 3](03-types.md#object)), even when it names no base class. So
every object has its three members: `ToString()`, which gives its text,
`Point { x: 3, y: 4 }` by default (the type, then its fields in order;
`Point {}` for a class with no fields); `Equals(other: Object?)`, which `==`
calls, true by default only for the same object; and `HashCode()`, a
number equal objects share, which by default is not specified any further
([chapter 13](13-the-bazzulto-namespace.md#object)). `Console.WriteLine(p)`, an interpolation
`"{p}"` and `String.Format` all use `ToString`.

A class chooses its own behavior by overriding them. Each is an override
like any other, so it says `override` (E0056 without it), keeps the
signature (E0055) and stays `public` (E0040):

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

The signatures to keep are `ToString() String`,
`Equals(other: Object?) Bool` and `HashCode() Int`. A class that overrides
`Equals` should override `HashCode` too, so that two equal objects give the
same number. A method with the same name and other parameters, such as
`Equals(other: Point) Bool`, replaces nothing: it is an
[overload](#methods), and needs no `override`.
