# 4. Declarations

A declaration introduces a name: a variable, a constant, a function, a class.
This chapter covers the first three. Classes have
[their own chapter](06-classes.md).

## Variables: `var`

Bazz has one way to declare a variable: `var`. It comes in three forms.

```bazz
var year = 2026        // 1. with a value: the type is inferred (Int)
var count: Int         // 2. with a type, no value yet
var ratio: Float = 1   // 3. with both: the value must fit the type
```

The fourth combination, neither a type nor a value, is error E0011:

```bazz
var mystery            // error: Bazz cannot tell what type this is
```

Why only one keyword? Languages with `let`, `var`, `val` and `auto` make you
choose before you have written anything. In Bazz, `var` always means "a new
variable", and the type comes from the value or from what you wrote.

### Assign before you read

A variable declared without a value must be assigned before it is read.
Reading it first is error E0013:

```bazz
var limit: Int
Console.WriteLine(limit)  // error: `limit` is read before it is assigned
```

The compiler follows the flow of the program to check this. A variable
assigned in both branches of an `if`/`else` is assigned after it:

```bazz
var label: String
if big { label = "big" } else { label = "small" }
Console.WriteLine(label)  // fine: both branches assign it
```

This is called **definite assignment analysis**. It is why Bazz does not
need default values such as `0` or `null` for every variable: a variable you
read always holds a value you gave it.

"Every path" means every way the code can run to the read:

- **`if`**: after an `if` with an `else`, a variable is assigned when both
  branches assign it; after an `if` without one, only when it was before.
- **Paths that leave**: a branch that ends with `return`, `throw`,
  `break` or `continue` never gets to the code after the `if`, so it does
  not count there.
- **Loops**: the body of a `for` or a `while` may run zero times, so what
  it assigns is not assigned after the loop. `while true` stops only by
  `break`, so after it count only the paths of its `break`s. A `var`
  inside a loop body is a new variable each round, with no value until
  that round assigns it.
- **`try`**: an exception can leave the `try` block at any point, even
  before its first assignment. So a `catch` and the `finally` know only
  what was assigned before the `try`. After the whole statement, a
  variable is assigned when the block and every `catch` that ends there
  assign it, or when the `finally` does, since it runs on every path
  ([chapter 10](10-exceptions.md#finally)).
- **Lambdas**: a lambda may run whenever it is called, so what it reads
  from around it must be assigned where the lambda is written. What it
  assigns does not count after it: it may never run.

```bazz
var total: Int
for x in xs { total = x }
Console.WriteLine(total)  // error: the loop may run zero times
```

An expression never assigns a variable (an assignment is a statement), so
the arms of a `switch` and a `try` expression change nothing here.

A variable of the script declared with no value is a special case. A
function, a method, or any code in a class can read it, but the order in
which the script assigns it and the call happens is not something the
compiler can follow: the function may be called before the assignment.
So such code may read it only after assigning it itself; otherwise it is
error E0013. Declare the variable with a value to read it there:

```bazz
var limit: Int
limit = 10
function UnderLimit(n: Int) Bool {
  return n < limit   // error: write `var limit = 10` instead
}
```

The same rule holds for the fields of an object, and for its auto
properties (`Age: Int { get; set; }`), which keep their value in a hidden
field with no initial value. A field with no initial value must be
assigned by the constructor, on every path through it, before the object
is used. So `new Point()`, with no
[object initializer](06-classes.md#object-initializers), is error E0013
when its constructor can reach its end with a field still unset. (An object
initializer finishes the job itself: what it must list is E0068.) The
paths that count are the ones that make the object: the end of the
constructor and its `return`s. A path that throws makes no object
([constructors that can fail](06-classes.md#constructors-that-can-fail)),
so a field may still be unset there. A class with no constructor sets
none of its fields. A field of a
base class is the base constructor's to set, so the same rule applies to
`base(...)`, and to the base constructor that takes nothing when a
constructor does not call `base(...)` or a class has no constructor: the
base constructor that runs must not be able to end with a field of the
base unset (E0013). Inside the
constructor, reading a field that has no value yet is not a compile
error: it throws an `UnsetFieldError` while the program runs ([chapter
6](06-classes.md#the-order-of-construction)).

```text
error[E0013]: `new Point()` can leave `x` without a value
 --> main.bazz:6:18
  |
6 | var origin = new Point()
  |                  ^^^^^ Point has no constructor, so nothing sets it
  |
  = help: write a constructor that sets it, give it a value where it is declared, or list it: `new Point { x = ... }`
```

### Several variables from one value

A function can return several values (see below), a tuple holds several,
and so does the result of a [`try` expression](09-errors.md#the-try-expression).
You take them apart with one `var` and several names:

```bazz
var low, high = MinMax(scores)
var q, err = try Divide(10, 2)
var _, wrapped = (try Connect("host", "0")).MapError(...)   // `_` skips a value
```

This is called **destructuring**. The number of names must match the number
of values. The types come from the value, so you cannot write them here.

### Scopes

A variable is visible from its declaration to the end of the block `{ ... }`
that holds it. Declaring the same name twice in one block is error E0018:

```text
error[E0018]: `sum` is declared twice
 --> main.bazz:3:7
  |
3 |   var sum = xs.Sum()
  |       ^^^ the first `sum` is on line 2
  |
  = help: give one of them another name, or remove one
```

The parameters of a function, a constructor or a lambda belong to the
block of its body, and so do the variables of a `for`. So a `var` in the
body cannot reuse their names: that is E0018 too, as in C#.

Every place that holds names holds each name once, and E0018 reports a
second one:

- a block, and the parameters and `for` variables that belong to it;
- the parameters of one function, and its type parameters;
- a class, a struct, an interface or an enum: its fields, properties,
  methods, constants and values share one set of names, so a field and a
  method cannot be called the same;
- a namespace: its top-level declarations, in all of its files. The
  global namespace shares its names with the top-level variables of
  `main.bazz`;
- the fields of one `new { ... }`
  ([chapter 8](08-anonymous-types-and-typeof.md)), and of one object
  initializer ([chapter 6](06-classes.md#object-initializers)).

Functions and methods are the one exception: several may share a name, as
[overloads](#overloading), when their parameter types differ.

A nested block may declare a name that already exists outside it; inside the
block, the new one hides the outer one. This is called **shadowing**. It is
allowed, but it is warning W0005, because reading `x` and getting a
different `x` than the one you meant is an easy mistake to make:

```bazz
var x = 1
if true {
  var x = 2             // warning W0005: this `x` hides the `x` declared on line 1
  Console.WriteLine(x)  // 2
}
Console.WriteLine(x)  // 1
```

The help line suggests a new name. The program still runs.

The same warning fires for every name that hides a variable from an outer
scope:

- a local variable in a nested block, as above;
- a local variable or a parameter of a function that has the same name as a
  top-level variable of `main.bazz`, which functions can see;
- a lambda parameter with the same name as a variable around the lambda.

It never fires for a parameter with the same name as a field. That is the
usual way to write a constructor, and `this.` tells the two apart:

```bazz
public new(label: String) {
  this.label = label   // no warning: `label` the parameter, `this.label` the field
}
```

### Names that do not exist

Using a name that is not declared anywhere visible is error E0010. Where the
compiler looks for a name is described in
[chapter 11](11-namespaces-and-visibility.md#how-a-name-is-found).

## Constants: `const`

```bazz
const MAX = 3
for i in 0..MAX { Console.WriteLine("i = {i}") }
```

A constant gets its value once, where it is declared, and never changes.
Assigning to it later is error E0049:

```text
error[E0049]: `MAX` cannot be assigned
 --> main.bazz:2:1
  |
2 | MAX = 4
  | ^^^ `MAX` is a constant, which never changes
  |
  = help: declare `MAX` with `var` if it has to change
``` Their names are UPPER_CASE
([chapter 2](02-lexical-structure.md#naming)).

A constant can live at the top level of a file, inside a class, or inside
any block. In a block it follows the same [scope](#scopes) rule as a
variable: it is visible from its declaration to the end of that block.

```bazz
function Retry(action: () throws => String) String throws {
  const ATTEMPTS = 3              // visible only inside Retry
  for i in 1..ATTEMPTS {
    var text, err = try action()
    if err == null { return text }
    Console.WriteLine("attempt {i} failed: {err}")
  }
  return action()                 // the last attempt: its Error goes on
}
```

Like a variable, a constant may spell out its type. The value must fit it:

```bazz
const MAX = 3                  // the type comes from the value: Int
const RATIO: Float = 1         // written: a Float, from the Int 1
```

The value of a constant must be known at compile time. That means it is
built only from literals, other constants and operators:

```bazz
const KB = 1024
const MAX_SIZE = 64 * KB          // fine: constants and operators
const GREETING = "hello" + "!"    // fine
const LABEL = "max {MAX_SIZE}"    // fine: every part is a constant
const START = Now()               // error E0033: Now() runs only at run time
```

A string with interpolations is known at compile time when every
interpolation is: `"v{MAJOR}.{MINOR}"` with two constants is a constant
too.

Why so strict? Because the compiler can then put the value straight into the
code, and a reader knows the value without running anything. For a value
that is fixed but must be computed while the program runs, use a
`static readonly` field in a class ([chapter 6](06-classes.md#static)).

Why `const` when you have `var`? Because a reader who sees `const` knows the
value never changes, without reading the rest of the program.

## Functions

```bazz
function Square(x: Float) Float {
  return x * x
}
```

A function starts with `function`, then its name, then its parameters in
parentheses, each with a type. The **return type comes after the parameter
list, with no colon**, as in Go. You read it left to right: "function Square
takes x, a Float, and gives a Float".

The return type has three shapes:

```bazz
function Log(msg: String) { ... }                     // returns nothing
function Area() Float { ... }                         // one value
function MinMax(xs: List<Int>) (Int, Int) { ... }    // several values
```

A function with several results returns them separated by commas:

```bazz
function MinMax(xs: List<Int>) (Int, Int) {
  var low = xs[0]
  var high = xs[0]
  for x in xs {
    if x < low { low = x }
    if x > high { high = x }
  }
  return low, high
}
```

The rules the compiler checks:

- A function that returns something must return, or throw, on every
  path. Reaching the closing `}` is error E0078. The same holds for a
  lambda whose body is a block and gives a value, and for the `get` of a
  property or an indexer. A `while true` that only `return`s never
  reaches what follows it.
- A function that returns nothing cannot `return` a value, and one that
  returns something cannot `return` without one (E0043).
- The returned value must fit the declared type (E0043,
  [chapter 3](03-types.md#when-a-value-does-not-fit)).

```text
error[E0078]: `Sign` does not return a value on every path
 --> main.bazz:4:1
  |
4 | }
  | ^ a path reaches this `}` without a `return`
  |
  = help: return an Int at the end of every path, or `throw` where there is no value to give
```

A call passes one value for each parameter, and each value must fit its
parameter. Another number of arguments is error E0044:

```text
error[E0044]: `Square` takes 1 argument, but 2 are given
 --> main.bazz:2:12
  |
2 | var area = Square(2.0, 3.0)
  |            ^^^^^^^^^^^^^^^^ this call has 2 arguments
  |
  = help: pass one value for each parameter: Square(Float)
```

A function that can fail throws an Error, and says so after its result,
or after its parameters when it has none: `function Read(path: String)
String throws`, `function Save() throws`. Errors have [their own
chapter](09-errors.md), and the rules about `throws` are in
[chapter 10](10-exceptions.md).

### Overloading

```bazz
function Show(n: Int) String { return "the number {n}" }
function Show(text: String) String { return "the text {text}" }
function Show(x: Float, digits: Int) String { return "about {x.Round(digits)}" }

Console.WriteLine(Show(7))          // the number 7
Console.WriteLine(Show("seven"))    // the text seven
Console.WriteLine(Show(7.26, 1))    // about 7.3
```

Several functions may share a name when their parameter lists differ, in
the number of parameters or in their types. They are **overloads** of one
name, as in C#. Methods and constructors may be overloaded the same way
([chapter 6](06-classes.md#methods)). Why? One idea, such as "show this",
keeps one name, whatever it is shown from, and you do not have to invent
`ShowInt` and `ShowString`.

Two overloads must differ in their parameter types; the names of the
parameters and the result do not count, because a call does not say them.
Two with the same parameter types are E0018:

```text
error[E0018]: `Area` is declared twice
 --> main.bazz:2:10
  |
2 | function Area(width: Float) Float { return width }
  |          ^^^^ the first `Area` is on line 1
  |
  = help: overloads need different parameter types; give one of them another name, or other parameters
```

Only functions and methods share names this way: a field and a method, or
a function and a class, still cannot.

#### Which overload a call means

A call picks its overload as C# does, in three steps:

1. Keep the overloads that take as many arguments as the call passes.
2. Keep those where every argument fits its parameter.
3. Among those, pick the one that fits **best**. An argument fits
   *exactly* when its type is the parameter's type; any other fit needs a
   conversion: an Int where a Float is expected, a literal that takes a
   sized type, a `T` where a `T?` is, an object where its base class or an
   interface is. The best overload fits every argument at least as well
   as each other one, and one argument better.

```bazz
function Half(n: Int) Int { return n / 2 }
function Half(x: Float) Float { return x / 2 }

var a = Half(7)      // Half(n: Int): 7 fits it exactly; a is the Int 3
var b = Half(7.0)    // Half(x: Float): the only one that fits; b is 3.5
```

`Half(7)` fits both overloads, but `Half(x: Float)` needs the Int to Float
conversion, so `Half(n: Int)` fits best.

When no overload fits, the call is error E0062:

```text
error[E0062]: no overload of `Show` takes these arguments
 --> main.bazz:3:1
  |
3 | Show(true)
  | ^^^^^^^^^^ this passes (Bool)
  |
  = help: call one of `Show(Int)` or `Show(String)`
```

When two or more fit and none fits best, the call is **ambiguous**, error
E0061. Here each overload needs one Int to Float conversion:

```bazz
function Scale(x: Int, factor: Float) { }
function Scale(x: Float, factor: Int) { }
Scale(2, 3)
```

```text
error[E0061]: the call to `Scale` is ambiguous
 --> main.bazz:3:1
  |
3 | Scale(2, 3)
  | ^^^^^^^^^^^ more than one overload fits equally well
  |
  = help: convert an argument so that one fits best: `Scale(Int, Float)` or `Scale(Float, Int)`
```

A name with overloads has no one function type, so it cannot be used as a
value without a call: `var f = Show` is error E0046. Wrap the one you mean
in a lambda: `(n: Int) => Show(n)`.

### Any number of arguments: `params`

Sometimes a function takes as many values as you care to pass. Mark its
last parameter `params`, with a List type, and the call collects the
arguments left over into that List:

```bazz
function Sum(params xs: List<Int>) Int {
  return xs.Sum()
}

Console.WriteLine(Sum(1, 2, 3))   // 6
Console.WriteLine(Sum())          // 0: xs is an empty List
```

The parameters before it take their arguments as usual, so
`function Log(label: String, params values: List<Object>)` needs at least
one argument, the label. Each argument left over must fit the element
type of the List, here `Int` (E0043).

A List you already have can go in its place, as in C#. When the last
argument is a List of exactly the `params` type, it is passed as that
List, not as one element of a new one:

```bazz
var all = [1, 2, 3]
Console.WriteLine(Sum(all))     // 6: all is the List<Int> of xs
```

Only exactly that type counts. A `List<Int>` passed to
`params values: List<Object>` is a single value, an Object, so
`Log("numbers", all)` collects one element.

The rules:

- `params` goes on the last parameter only, so a function has one at most.
  On any other parameter it is error E0053.
- Its type is a `List`. Anything else is error E0043: there would be
  nowhere to collect the arguments.
- It works on functions, methods and constructors. A lambda has no
  `params`.

`params` is a word with a meaning only here, before a parameter name: a
parameter or a variable may still be called `params`.

### Functions are values

A function can be stored in a variable, passed as an argument and returned.
Its type is written `(ParameterTypes) => ResultType`:

```bazz
function Twice(f: (Int) => Int, x: Int) Int {
  return f(f(x))
}
Console.WriteLine(Twice(x => x + 10, 1))  // 21
```

Parentheses around a single type only group it: `(Int)` is just `Int`, never
a tuple, since a tuple has at least two types. Grouping matters when a
function type is part of a bigger type:

```bazz
var onDone: ((Int) => Int)? = null     // a function, or null
var maybe: (Int) => Int?               // a function that returns an Int?
var steps: List<((Int) => Int)>        // the same as List<(Int) => Int>
```

A function that can throw has a type that says so, with `throws` before
the `=>`: `(String) throws => String`. A function that does not throw fits
where one that may is expected, not the other way round
([chapter 10](10-exceptions.md#lambdas-and-function-types)).

Lambdas, the short way to write a function inline, are in
[chapter 5](05-statements-and-expressions.md#lambdas).

## Where declarations go

`main.bazz` may mix declarations and statements at the top level: its
statements run from top to bottom. Every other file holds only declarations:
classes, interfaces, functions and constants. See
[chapter 11](11-namespaces-and-visibility.md).
