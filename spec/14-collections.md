# 14. Collections

```bazz
import Bazzulto.Collections

var ages = new Dictionary<String, Int>()
ages["Ana"] = 31
ages["Bo"] = 27

for name, age in ages {
  Console.WriteLine("{name} is {age}")   // Ana is 31, then Bo is 27
}
```

A List keeps values in a row and finds them by position. Often you want
something else: find a value by a name, keep each value once, or take
values out in the order they came in. These four classes do that. They
live in the namespace `Bazzulto.Collections`, which a program imports
like any other namespace
([chapter 11](11-namespaces-and-visibility.md#imports)):

| Class | What it holds | You reach a value by |
|-------|---------------|----------------------|
| `Dictionary<TKey, TValue>` | pairs of a key and a value, each key once | its key: `ages["Ana"]` |
| `Set<T>` | values, each one once | asking whether it is there: `seen.Contains(x)` |
| `Queue<T>` | values in the order they were added | taking the oldest: first in, first out |
| `Stack<T>` | values in the order they were added | taking the newest: last in, first out |

```bazz
import Bazzulto.Collections                 // the four of them
import Bazzulto.Collections.{Dictionary}    // or only the ones you use
```

The examples in this chapter assume the first line. `List<T>` stays in
`Bazzulto`, imported without writing it
([chapter 13](13-the-bazzulto-namespace.md#imported-without-writing-it)):
it has its own literal, `[1, 2, 3]`, so the language itself needs it,
while these four are plain classes of the library. Why a namespace of
their own, as .NET's `System.Collections.Generic`? Names such as `Set`,
`Queue` and `Stack` are names a program often wants for its own classes;
in a namespace you import, they stay out of the way of a program that
does not use them.

Not implemented yet: none of these classes exists in the compiler today.

## Keys: Equals and HashCode

A Dictionary finds a key, and a Set finds a value, without looking at
every element. It asks the value for its `HashCode()`, a number that
equal values share ([chapter 3](03-types.md#object)), goes straight to
the elements with that number, and compares them with `Equals`. So a key
is any value, of any type, and two keys are the same key when `Equals`
says so:

- numbers, Bools, Chars, Strings, enum values, tuples, structs and
  anonymous objects are the same key when their values are equal
  ([chapter 3](03-types.md#equality));
- objects of a class are the same key only when they are the same object,
  unless the class overrides `Equals`.

A class that overrides `Equals` must override `HashCode` so that equal
objects give the same number ([chapter 6](06-classes.md#the-members-of-object)).
If it does not, a Dictionary may not find a key that is there. `null` is
a key like any other when the key type is nullable, such as
`Dictionary<String?, Int>`: it equals only `null`.

A key that is not equal to itself can be added but never found again. A
Float `NaN` is such a value: `NaN == NaN` is false.

Change a key while it is in a Dictionary, so that its `HashCode` changes,
and the Dictionary no longer finds it: `ContainsKey`, the indexer and
`Remove` miss it, even given the same object. It is still counted by
`Count`, and a `for` loop still visits it. Keys that never change, such
as Strings, numbers and structs, avoid the problem.

## The order of the elements

A `for` loop goes over a Dictionary or a Set in **insertion order**: the
order in which the keys were first added. Replacing the value of a key
that is there keeps its place; removing a key and adding it again moves
it to the end.

```bazz
var stock = new Dictionary<String, Int>()
stock["pears"] = 3
stock["apples"] = 5
stock["pears"] = 4          // replaced: pears stays first
for fruit, count in stock {
  Console.WriteLine(fruit)  // pears, then apples
}
```

Why promise an order? Because a program that prints a Dictionary then
prints the same thing on every run and every machine, so its output can
be tested, and nothing about a run depends on how the numbers of
`HashCode` happen to fall. .NET leaves the order of its `Dictionary`
unspecified; Python and JavaScript promise insertion order, and Bazz does
the same.

A Queue goes from the oldest element to the newest, the order in which
`Dequeue` would take them. A Stack goes from the newest to the oldest, the
order in which `Pop` would take them.

### Changing a collection during a loop

A `for` loop over a Dictionary or a Set sees the collection as it is at
each step, as JavaScript's `Map` and `Set` do:

- an element removed before the loop reaches it is not visited;
- an element added during the loop is visited, after the ones that were
  there, since it goes at the end;
- an element that is replaced keeps its place, and the loop shows its new
  value if it has not reached it yet.

A loop that adds an element at every step therefore never ends, as a
`while true` would not.

A `for` loop over a Queue or a Stack goes over a copy, made when the loop
starts. So you can `Enqueue` inside a loop over the same Queue, as a
breadth-first search does, and the loop still ends: it visits only what
was there when it began.

## Dictionary<TKey, TValue>

```bazz
var counts = new Dictionary<String, Int>()
for word in "the cat and the hat".Split(" ") {
  counts[word] = counts.GetOrDefault(word, 0) + 1
}
Console.WriteLine(counts)   // {"the": 2, "cat": 1, "and": 1, "hat": 1}
```

A table from keys to values: each key is there at most once, with one
value. It is an `IEnumerable<(TKey, TValue)>`, so `for key, value in d`
takes each pair apart
([chapter 5](05-statements-and-expressions.md#loops)).

| Member | Signature | What it does |
|--------|-----------|--------------|
| constructor | `new Dictionary<TKey, TValue>()` | an empty Dictionary |
| `Count` | `Count Int` | how many keys it holds |
| indexer | `this[key: TKey]: TValue`, with `get` and `set` | `d[key]` reads the value of `key`, and throws a `KeyNotFoundError` when the key is not there; `d[key] = value` sets it, adding the key at the end when it is not there |
| `Add` | `Add(key: TKey, value: TValue)` | adds a key that is not there yet; throws an `ArgumentError` when it is |
| `Remove` | `Remove(key: TKey) Bool` | removes the key and its value; whether the key was there |
| `ContainsKey` | `ContainsKey(key: TKey) Bool` | whether the key is there |
| `GetOrNull` | `GetOrNull(key: TKey) TValue?` | the value of the key, or `null` when it is not there |
| `GetOrDefault` | `GetOrDefault(key: TKey, fallback: TValue) TValue` | the value of the key, or `fallback` when it is not there |
| `Keys` | `Keys List<TKey>` | a new List of the keys, in insertion order |
| `Values` | `Values List<TValue>` | a new List of the values, in the order of their keys |
| `Clear` | `Clear()` | removes every key |

Use the indexer when a missing key is a mistake in the program, `Add`
when adding a key twice is one, and `GetOrNull` or `GetOrDefault` when a
missing key is normal. `GetOrNull` cannot tell a missing key from a key
whose value is `null`, in a Dictionary whose values are nullable:
`ContainsKey` can.

`Keys` and `Values` make a new List each time you read them, so changing
that List changes nothing in the Dictionary.

Shown as text, a Dictionary lists its pairs in insertion order between
braces, each key and value shown as inside a List
([chapter 3](03-types.md#object)): `{"the": 2, "cat": 1}`. An empty one
shows as `{}`.

## Set<T>

```bazz
var seen = new Set<String>()
for name in ["Ana", "Bo", "Ana"] {
  if !seen.Add(name) {
    Console.WriteLine("{name} again")   // Ana again
  }
}
```

A collection of values, each one at most once. It is an
`IEnumerable<T>`, in insertion order.

| Member | Signature | What it does |
|--------|-----------|--------------|
| constructor | `new Set<T>()` | an empty Set |
| constructor | `new Set<T>(items: IEnumerable<T>)` | a Set of the items, in their order, each one once |
| `Count` | `Count Int` | how many values it holds |
| `Add` | `Add(item: T) Bool` | adds the value at the end; `false`, and nothing changes, when it is already there |
| `Remove` | `Remove(item: T) Bool` | removes the value; whether it was there |
| `Contains` | `Contains(item: T) Bool` | whether the value is there |
| `UnionWith` | `UnionWith(other: IEnumerable<T>)` | adds every value of `other` that is not there, in the order of `other` |
| `IntersectWith` | `IntersectWith(other: IEnumerable<T>)` | keeps only the values that are also in `other` |
| `ExceptWith` | `ExceptWith(other: IEnumerable<T>)` | removes every value that is in `other` |
| `ToList` | `ToList() List<T>` | a new List of the values, in insertion order |
| `Clear` | `Clear()` | removes every value |

`UnionWith`, `IntersectWith` and `ExceptWith` change the Set they are
called on, as in .NET, and keep the order of the values that stay.

Shown as text, a Set lists its values in insertion order between braces:
`{"Ana", "Bo"}`. An empty one shows as `{}`.

## Queue<T>

```bazz
var line = new Queue<String>()
line.Enqueue("Ana")
line.Enqueue("Bo")
Console.WriteLine(line.Dequeue())   // Ana: the first in is the first out
```

Values taken out in the order they were put in: first in, first out. It
is an `IEnumerable<T>`, from the oldest value to the newest.

| Member | Signature | What it does |
|--------|-----------|--------------|
| constructor | `new Queue<T>()` | an empty Queue |
| constructor | `new Queue<T>(items: IEnumerable<T>)` | a Queue of the items, the first one oldest |
| `Count` | `Count Int` | how many values it holds |
| `Enqueue` | `Enqueue(item: T)` | adds the value as the newest |
| `Dequeue` | `Dequeue() T` | removes the oldest value and returns it; throws a `NotFoundError` when the Queue is empty |
| `Peek` | `Peek() T` | the oldest value, left in place; throws a `NotFoundError` when the Queue is empty |
| `DequeueOrNull` | `DequeueOrNull() T?` | as `Dequeue`, but `null` when the Queue is empty |
| `PeekOrNull` | `PeekOrNull() T?` | as `Peek`, but `null` when the Queue is empty |
| `Contains` | `Contains(item: T) Bool` | whether the value is there, compared with `Equals` |
| `ToList` | `ToList() List<T>` | a new List of the values, oldest first |
| `Clear` | `Clear()` | removes every value |

## Stack<T>

```bazz
var undo = new Stack<String>()
undo.Push("type a")
undo.Push("type b")
Console.WriteLine(undo.Pop())   // type b: the last in is the first out
```

Values taken out in the opposite order: last in, first out. It is an
`IEnumerable<T>`, from the newest value to the oldest.

| Member | Signature | What it does |
|--------|-----------|--------------|
| constructor | `new Stack<T>()` | an empty Stack |
| constructor | `new Stack<T>(items: IEnumerable<T>)` | a Stack of the items pushed in their order, so the last one is on top |
| `Count` | `Count Int` | how many values it holds |
| `Push` | `Push(item: T)` | puts the value on top |
| `Pop` | `Pop() T` | removes the value on top and returns it; throws a `NotFoundError` when the Stack is empty |
| `Peek` | `Peek() T` | the value on top, left in place; throws a `NotFoundError` when the Stack is empty |
| `PopOrNull` | `PopOrNull() T?` | as `Pop`, but `null` when the Stack is empty |
| `PeekOrNull` | `PeekOrNull() T?` | as `Peek`, but `null` when the Stack is empty |
| `Contains` | `Contains(item: T) Bool` | whether the value is there, compared with `Equals` |
| `ToList` | `ToList() List<T>` | a new List of the values, newest first |
| `Clear` | `Clear()` | removes every value |

Shown as text, a Queue and a Stack show as a List of their values in the
order a `for` loop visits them: `["Ana", "Bo"]`.

## What can fail

A missing key, an empty Queue and a key added twice are mistakes in the
program, like an index outside a List: a correct program checks first,
with `ContainsKey`, `Count` or `GetOrNull`. So these members are not
marked `throws`, and need no `try`
([chapter 10](10-exceptions.md#who-must-handle-what-can-throw)); the
exception can still be caught.

| Member | Class | Message |
|--------|-------|---------|
| `d[key]`, reading a key that is not there | `KeyNotFoundError` | `the key <value> is not in the Dictionary` |
| `Add` of a key that is there | `ArgumentError` | `the key <value> is already in the Dictionary` |
| `Dequeue()`, `Peek()` on an empty Queue | `NotFoundError` | `Dequeue() on an empty Queue`, `Peek() on an empty Queue` |
| `Pop()`, `Peek()` on an empty Stack | `NotFoundError` | `Pop() on an empty Stack`, `Peek() on an empty Stack` |

`KeyNotFoundError` is a class of `Bazzulto.Collections`, derived directly
from `Error`, with the members and the constructor of `Error`
([chapter 9](09-errors.md#the-error-classes)), as `IOError` is a class of
`Bazzulto.IO`. Why a class of its own, when an empty Queue throws a
`NotFoundError`? A missing key is the failure a program most often wants
to catch on its own, apart from every other thing that can be missing,
and .NET's `KeyNotFoundException` has taught many people to look for it
by that name. `<value>` is the key shown as inside a List, so a String
key keeps its quotes: `the key "Cy" is not in the Dictionary`.

[Chapter 10](10-exceptions.md#the-messages) gives every message with
where its trace points.

Every collection is a class, so two collections are equal only when they
are the same object, and the `HashCode` of a collection does not depend on
what it holds.
