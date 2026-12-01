//! The runtime: runs a checked Bazz program.
//!
//! Entry point: `run`, which takes what `bazz_check::check` returns and
//! runs the script of `main.bazz`, writing its output to the writer it is
//! given. An exception nobody caught, or a fatal error, comes back as a
//! `Failure`, which the caller prints with `Failure::render`.
//! docs/05-interpreter.md explains how it works, with diagrams.
//!
//! The plan has two steps, so each one stays small enough to understand:
//!
//! 1. A tree-walking interpreter (done). It runs the syntax tree directly:
//!    to run `a + b`, it runs `a`, runs `b`, and adds the results. It is
//!    slow, but it is the shortest path to running the golden tests in
//!    tests/golden/.
//! 2. A bytecode virtual machine. A compiler turns the tree into a flat list
//!    of simple instructions, and a loop runs them. This is faster.
//!
//! Both steps share the memory of a running program: the `heap`, where
//! objects live, with its garbage collector (GC), the part that frees
//! objects nobody can reach any more. It is built from the first step, so
//! the interpreter never leaks a cycle, and the VM inherits it unchanged.
//!
//! | Module | Status | Does |
//! |--------|--------|------|
//! | `value` | done | `Value`, what a variable holds: a number, or a handle to an object |
//! | `object` | done | `Object`, what lives on the heap: Strings, Lists, objects, closures, environments |
//! | `heap` | done | the heap and its mark-and-sweep collector |
//! | `stack` | done | the size of the stack of the program's thread, from the system |
//! | `interpreter` | done | step 1: runs the syntax tree, with the checker's answers |
//! | `vm` | planned | step 2: bytecode and the loop that runs it |
//!
//! TODO(vm): step 2. A compiler from the checked tree to bytecode, and a
//! loop that runs it on the same `Value`, `Object` and `Heap`. Its roots
//! are its value stack and call frames, which replace the interpreter's
//! shadow stack and environments.

pub mod heap;
pub mod object;
pub mod value;

mod interpreter;
mod stack;

pub use interpreter::{run, Failure, Options, TraceLine};
