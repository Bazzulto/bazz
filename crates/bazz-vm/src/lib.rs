//! The runtime: runs a checked Bazz program.
//!
//! Entry point: `run`, which takes what `bazz_check::check` returns and
//! runs the script of `main.bazz`, writing its output to the writer it is
//! given. An exception nobody caught, or a fatal error, comes back as a
//! `Failure`, which the caller prints with `Failure::render`.
//! `compile_to_bytecode` writes a checked program as the bytes of a
//! bytecode file instead, and `Bytecode` loads and runs one: what
//! `bazz build` and the executables it writes use (docs/07-executables.md).
//! docs/05-interpreter.md and docs/06-vm.md explain how it works, with
//! diagrams.
//!
//! The plan had two steps, so each one stayed small enough to understand:
//!
//! 1. A tree-walking interpreter. It ran the syntax tree directly: to run
//!    `a + b`, it ran `a`, ran `b`, and added the results. It was the
//!    shortest path to running the golden tests in tests/golden/, and it is
//!    gone now; git history keeps it (docs/05-interpreter.md tells its
//!    story).
//! 2. A bytecode virtual machine (done). A compiler turns the checked tree
//!    into a flat list of simple instructions, and a loop runs them
//!    (docs/06-vm.md).
//!
//! Both steps share the memory of a running program: the `heap`, where
//! objects live, with its garbage collector (GC), the part that frees
//! objects nobody can reach any more. It was built in the first step, so
//! the interpreter never leaked a cycle, and the VM inherited it unchanged.
//!
//! | Module | Does |
//! |--------|------|
//! | `value` | `Value`, what a variable holds: a number, or a handle to an object |
//! | `object` | `Object`, what lives on the heap: Strings, Lists, objects, closures, cells |
//! | `heap` | the heap and its mark-and-sweep collector |
//! | `stack` | the size of the stack of the program's thread, from the system |
//! | `vm` | the compiler to bytecode, the machine that runs it, and bytecode files |

pub mod heap;
pub mod object;
pub mod value;

mod child;
mod cmdline;
mod glob;
mod regex;
mod signal;
mod stack;
mod state;
mod time;
mod vm;

pub use vm::debug;
pub use vm::{
    compile_to_bytecode, disassemble, run, run_with_arguments, Bytecode, Failure, Options,
    TraceLine, BAZZ_VERSION, FORMAT_VERSION, MAGIC,
};
