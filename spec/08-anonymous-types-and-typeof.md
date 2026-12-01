# 8. Anonymous types and typeof

```bazz
var ana = new { name = "Ana", age = 30 }
Console.WriteLine(ana)         // { name: "Ana", age: 30 }
Console.WriteLine(typeof ana)  // { name: String, age: Int }
```

Sometimes you need an object to group a few values, but a whole class would
be too much ceremony. `new { ... }` makes an object of an **anonymous
type**: a type with no name, whose fields are the ones you list.

The fields are separated by commas, even when each one is on its own line.
A newline alone does not separate two fields, and no comma comes after the
last one ([chapter 5](05-statements-and-expressions.md#commas-separate-they-never-end)):

```bazz
var carla = new {
  name = "Carla",
  age = 27
}
```

## The shape is fixed when you create it

An anonymous type is still a static type. The compiler knows its fields and
their types, exactly as for a class. You can change the value of a field
that exists, but you cannot add a field. That is error E0016:

```bazz
ana.age = ana.age + 1          // fine: `age` exists and stays an Int
ana.email = "a@b.c"            // error E0016: the type has no `email`
```

Why fixed? Because then a typo like `ana.agee = 31` is caught before the
program runs, instead of silently creating a new field. If you need to add
fields while the program runs, that is what `new dynamic {}` is for; it is
on the [roadmap](12-roadmap.md).

Two anonymous objects with the same field names and types, in the same
order, have the same type:

```bazz
var bob = new { name = "Bob", age = 41 }
Console.WriteLine(typeof(ana) == typeof(bob))  // true
```

Listing the same field twice in one `new { ... }` is error E0018.

Anonymous objects compare by value: their `Equals`, which `==` calls, is
true when every field is equal, and their `HashCode` is built from their
fields ([chapter 3](03-types.md#equality)).

## typeof

`typeof` gives the type of a value while the program runs, as a value of
type `Type`. It works on every value:

```bazz
Console.WriteLine(String.Format("\{0} \{1} \{2} \{3} \{4}", typeof 42, typeof 1.5, typeof "hi", typeof [1, 2], typeof null))
// Int Float String List<Int> null

var p = new Point(3, 4)
Console.WriteLine(typeof p)    // Point
var pair = (ana.name, 31)
Console.WriteLine(typeof pair)  // (String, Int)
```

You can write `typeof x` or `typeof(x)`. Use the parentheses when you go on
to read a member: `typeof(p).Name`.

`typeof` also takes a type itself, written by its name, and gives the
`Type` that describes it, with no value needed:

```bazz
Console.WriteLine(typeof(Object).Base)      // null: Object is the root
Console.WriteLine(typeof(List<Int>).Name)   // List<Int>
Console.WriteLine(typeof(Point).Fields)     // ["x", "y"]
Console.WriteLine(typeof Int)               // Int
```

Inside a generic class or function, `typeof(T)` gives the type argument
`T` stands for in this use: in a `Box<Int>`, `typeof(T)` is `Int`. A
variable or parameter with the same name as a type parameter wins, as
names always do.

```bazz
function Describe<T>(value: T) String {
  return "a {typeof(T).Name}"
}
Console.WriteLine(Describe("hi"))   // a String
```

A type with type arguments, a `?` or a `=>` must be in parentheses:
`typeof(List<Int>)`, `typeof(String?)`. A name such as `Point` is read as
the type when it names one, and as the variable when it names a variable.
Anywhere else, a type name is not a value: `var t = Point` is still error
E0043.

A `Type` has these members:

| Member | Value |
|--------|-------|
| `Name` | the type as text: `"Point"`, `"{ name: String, age: Int }"` |
| `Fields` | the field names, in order: `["x", "y"]` |
| `Base` | the base class, as a `Type?`: `Error` for a built-in exception class such as `IndexError` ([chapter 10](10-exceptions.md#the-error-classes)); `Object` for a class that names none and for every other type that is not a class; `null` only for `Object` itself, the root of every type ([chapter 3](03-types.md#object)) |

```bazz
Console.WriteLine("Point fields: {typeof(p).Fields}")  // Point fields: ["x", "y"]
var big = Shape.Largest(shapes)
Console.WriteLine("a {typeof(big).Name}")   // a Circle
```

This is **light reflection**: a program can look at the types of its own
values, but not change them. It is cheap because every object already
carries a pointer to its type in its header (the hidden data before its
fields), which the garbage collector and dynamic dispatch need anyway.
