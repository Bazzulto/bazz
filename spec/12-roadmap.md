# 12. Roadmap

These features are decided but not part of the language yet.
Using one today is a compile error, so nobody writes code that silently
changes meaning later. When a feature lands, its section moves into the
chapter it belongs to.

## Dynamic objects: `new dynamic {}`

```bazz
var bag = new dynamic {}
bag.color = "red"        // fields are added while the program runs
bag.size = 3
```

[Anonymous types](08-anonymous-types-and-typeof.md) are fixed when they are
created. Sometimes you really need an object whose fields are only known at
run time, for example when you read a JSON document. `new dynamic {}` will
make such an object.

- It is **opt-in**: you write `dynamic`, so you always know when the
  compiler stops checking fields for you.
- It is **late-bound**: a field is looked up by name when the program runs,
  not when it compiles.
- It is backed by a dictionary (a table from names to values).

Today, `new dynamic {}` is error E0017.

Rejected alternative: structural typing, where any object with the right
fields fits a type. It does not mix well with nominal inheritance (types
that match by name, like `class Circle : Shape`) and it would make the type
checker much bigger.

## Concurrency

Bazz v1 programs are single-threaded. A concurrency model comes after v1.

## The compiler and the OS

The implementation grows in this order:

1. A tree-walking interpreter in Rust.
2. Bytecode and a virtual machine with a garbage collector.
3. A native AArch64 backend.
4. Self-hosting: Bazz compiled by a compiler written in Bazz, once the
   language is stable.

Bazz is meant to fit Bazzulto OS closely. Programs will declare the
permissions they need (App Permission Model entitlements) in code, so the
compiler can write them into the signed manifest of the app.
