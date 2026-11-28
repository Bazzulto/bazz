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

### Several variables from one value

A function can return several values (see below), and so can a tuple. You
take them apart with one `var` and several names:

```bazz
var q, err = Divide(10, 2)
var _, wrapped = Connect("host", "0").MapError(...)   // `_` skips a value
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
- a class or an interface: its fields, methods and constants share one
  set of names, so a field and a method cannot be called the same;
- a namespace: its top-level declarations, in all of its files. The
  global namespace shares its names with the top-level variables of
  `main.bazz`;
- the fields of one `new { ... }`
  ([chapter 8](08-anonymous-types-and-typeof.md)).

A class also has one constructor at most; a second one is E0018 as well
([chapter 6](06-classes.md#constructors)).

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
function Retry(action: () => Error) Error {
  const ATTEMPTS = 3              // visible only inside Retry
  var err: Error? = null
  for i in 0..ATTEMPTS {
    err = action()
    if err == null { return null }
    Console.WriteLine("attempt {i + 1} failed")
  }
  return err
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
const START = Now()               // error E0033: Now() runs only at run time
```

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
function Divide(a: Int, b: Int) (Int, Error) { ... }  // several values
```

A function with several results returns them separated by commas:

```bazz
function Divide(a: Int, b: Int) (Int, Error) {
  if b == 0 {
    return 0, new Error("division by zero")
  }
  return a / b, null
}
```

The rules the compiler checks:

- A function that returns something must return on every path. Reaching
  the closing `}` without a `return` is a compile error.
- A function that returns nothing cannot `return` a value, and one that
  returns something cannot `return` without one (E0043).
- The returned value must fit the declared type (E0043,
  [chapter 3](03-types.md#when-a-value-does-not-fit)).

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

The most common use of several results is `(T, Error)`, a value or a
failure. It has [its own chapter](09-errors.md).

Bazz v1 has no **overloading**: two functions with the same name and
different parameters. A namespace holds one declaration per name, so a
second `function Divide`, whatever its parameters, is error E0018
([Scopes](#scopes)). Give each its own name: `Divide`, `DivideFloat`.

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

Lambdas, the short way to write a function inline, are in
[chapter 5](05-statements-and-expressions.md#lambdas).

## Where declarations go

`main.bazz` may mix declarations and statements at the top level: its
statements run from top to bottom. Every other file holds only declarations:
classes, interfaces, functions and constants. See
[chapter 11](11-namespaces-and-visibility.md).
