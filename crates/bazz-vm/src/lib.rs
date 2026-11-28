//! The runtime: runs a checked Bazz program.
//!
//! Nothing is here yet. It starts once bazz-check accepts a program.
//!
//! The plan has two steps, so each one stays small enough to understand:
//!
//! 1. A tree-walking interpreter. It runs the syntax tree directly: to run
//!    `a + b`, it runs `a`, runs `b`, and adds the results. It is slow, but
//!    it is the shortest path to running the golden tests in tests/golden/.
//! 2. A bytecode virtual machine with a garbage collector. A compiler turns
//!    the tree into a flat list of simple instructions, and a loop runs them.
//!    This is faster, and it is where the GC (garbage collector, the part
//!    that frees objects nobody can reach any more) lives.
//!
//! A panic (spec/10-panics.md) stops the program here, prints its message
//! and location on stderr, and exits with a non-zero status.
//!
//! TODO(vm): start with step 1 once bazz-check exists.
