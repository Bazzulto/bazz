//! The heap: where every object of a running program lives, and the
//! garbage collector that frees the ones nobody can reach any more.
//!
//! Entry points: `Heap::allocate` (store an object, get a `Handle`),
//! `Heap::get` and `Heap::get_mut` (reach it again), `Heap::wants_collection`
//! and `Heap::collect` (the garbage collector). docs/05-interpreter.md,
//! "The heap and the garbage collector", explains the ideas with diagrams.
//!
//! # Handles, not references
//!
//! A value that is an object, such as a List, does not hold the List. It
//! holds a `Handle`: the number of the slot where the List lives. Two
//! variables that hold the same handle hold the same List, which is what
//! "a reference" means in Bazz.
//!
//! Why numbers and not Rust references, or `Rc<RefCell<...>>`? Objects
//! point at each other in any shape, cycles included: an object whose
//! field holds a lambda that captured the object. `Rc` counts references
//! and never frees a cycle. With handles, the heap owns every object, and
//! only the collector decides when one goes. A handle is also exactly what
//! the bytecode VM (step 2, see lib.rs) will keep on its stack, so this
//! module does not know whether a tree or bytecode is running.
//!
//! # Mark and sweep
//!
//! The collector works in two passes, the oldest and simplest design:
//!
//! 1. **Mark.** Start from the *roots*, the values the running program can
//!    name directly (its variables, the values half way through an
//!    expression), and mark every object they lead to, following handles
//!    inside objects too.
//! 2. **Sweep.** Every slot not marked holds an object nobody can reach.
//!    Free it, and put its slot on the free list for the next allocation.
//!
//! An unreachable cycle is never marked, so it is freed like any other
//! garbage. That is the case `Rc` cannot handle.
//!
//! # When it runs
//!
//! Collecting costs time proportional to the live objects, so it should
//! not run on every allocation. The heap counts the objects allocated
//! since the last collection and asks for one when the count reaches a
//! *threshold*. After a collection, the threshold becomes twice the
//! number of objects that survived, and never less than
//! `INITIAL_THRESHOLD`. So a program with a large live set collects
//! rarely, one with little live data collects often but cheaply, and the
//! total work stays proportional to the allocations: the classic policy
//! of Lua and many others. The heap only asks; the interpreter decides
//! when it is safe, because only it knows the roots.

use crate::object::Object;

/// The number of a slot of the heap. It is `Copy`: copying a handle copies
/// the reference, never the object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Handle(u32);

impl Handle {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// The first threshold: how many objects a program allocates before the
/// first collection. It only sets the start; after that the threshold
/// follows the live set.
pub const INITIAL_THRESHOLD: usize = 1024;

/// How much the live set may grow before the next collection: the new
/// threshold is this many times the objects that survived.
pub const GROWTH_FACTOR: usize = 2;

struct Slot {
    object: Object,
    marked: bool,
}

pub struct Heap {
    /// `None` is a free slot, whose number is on `free`.
    slots: Vec<Option<Slot>>,
    free: Vec<u32>,
    live: usize,
    allocated_since_collection: usize,
    threshold: usize,
    /// Collect on every allocation: for the tests that hunt for a value
    /// the interpreter forgot to root (`Heap::stressed`).
    stress: bool,
    collections: usize,
    /// The most objects the heap holds at once. A handle is a `u32`, so
    /// that is the most there can be; a test lowers it (`Heap::limited`) to
    /// see what happens when memory is exhausted.
    limit: usize,
    /// The longest a buffer inside an object may grow: the bytes of a
    /// String, the elements of a List. Only the memory of the machine
    /// limits it, unless a test lowers it (`Heap::limited`).
    buffer_limit: usize,
}

impl Default for Heap {
    fn default() -> Self {
        Heap::new()
    }
}

impl Heap {
    pub fn new() -> Heap {
        Heap {
            slots: Vec::new(),
            free: Vec::new(),
            live: 0,
            allocated_since_collection: 0,
            threshold: INITIAL_THRESHOLD,
            stress: false,
            collections: 0,
            limit: u32::MAX as usize,
            buffer_limit: usize::MAX,
        }
    }

    /// A heap that holds at most `limit` objects, and no String or List
    /// longer than `limit`: past either, memory is exhausted, which is a
    /// fatal error (spec chapter 10).
    pub fn limited(limit: usize) -> Heap {
        Heap {
            limit,
            buffer_limit: limit,
            ..Heap::new()
        }
    }

    /// How long a String or a List may grow (see `buffer_limit`).
    pub fn buffer_limit(&self) -> usize {
        self.buffer_limit
    }

    /// Can one more object be stored? A free slot will do; otherwise the
    /// slot table must grow, and both its limit and the memory of the
    /// machine may say no. `try_reserve` asks the allocator first, so a
    /// refusal is an answer here and not a crash inside `push`.
    pub fn has_room(&mut self) -> bool {
        !self.free.is_empty()
            || (self.slots.len() < self.limit && self.slots.try_reserve(1).is_ok())
    }

    /// A heap that collects before every allocation. It is slow, but a
    /// value the interpreter forgot to root is freed at once, and its next
    /// use stops with a Rust panic instead of quietly reading another
    /// object later.
    pub fn stressed() -> Heap {
        Heap {
            threshold: 1,
            stress: true,
            ..Heap::new()
        }
    }

    /// Stores `object` and returns its handle. A free slot is reused first,
    /// so the heap does not grow while garbage is being recycled.
    pub fn allocate(&mut self, object: Object) -> Handle {
        self.live += 1;
        self.allocated_since_collection += 1;
        let slot = Some(Slot {
            object,
            marked: false,
        });
        match self.free.pop() {
            Some(index) => {
                self.slots[index as usize] = slot;
                Handle(index)
            }
            None => {
                self.slots.push(slot);
                Handle(self.slots.len() as u32 - 1)
            }
        }
    }

    /// The object behind a handle. A handle of a freed slot is a bug in
    /// the interpreter (a root it forgot), never in the Bazz program, so
    /// it stops with a Rust panic.
    pub fn get(&self, handle: Handle) -> &Object {
        &self.slots[handle.index()]
            .as_ref()
            .expect("a live object: the collector freed an object that was still in use")
            .object
    }

    pub fn get_mut(&mut self, handle: Handle) -> &mut Object {
        &mut self.slots[handle.index()]
            .as_mut()
            .expect("a live object: the collector freed an object that was still in use")
            .object
    }

    /// Has the program allocated enough since the last collection that one
    /// is due?
    pub fn wants_collection(&self) -> bool {
        self.allocated_since_collection >= self.threshold
    }

    /// Mark everything `roots` leads to, then sweep the rest. Returns how
    /// many objects were freed.
    pub fn collect(&mut self, roots: impl IntoIterator<Item = Handle>) -> usize {
        // Mark, with a worklist instead of recursion: a List of a million
        // Lists would overflow the Rust stack if marking called itself.
        let mut pending: Vec<Handle> = roots.into_iter().collect();
        while let Some(handle) = pending.pop() {
            let slot = self.slots[handle.index()]
                .as_mut()
                .expect("a root or a field leads to a live object");
            if slot.marked {
                continue;
            }
            slot.marked = true;
            slot.object.trace(&mut pending);
        }
        // Sweep, and unmark the survivors for the next collection.
        let mut freed = 0;
        for (index, slot) in self.slots.iter_mut().enumerate() {
            match slot {
                Some(live) if live.marked => live.marked = false,
                Some(_) => {
                    *slot = None;
                    self.free.push(index as u32);
                    freed += 1;
                }
                None => {}
            }
        }
        self.live -= freed;
        self.allocated_since_collection = 0;
        self.threshold = match self.stress {
            true => 1,
            false => (self.live * GROWTH_FACTOR).max(INITIAL_THRESHOLD),
        };
        self.collections += 1;
        freed
    }

    /// How many objects are alive (or not yet found to be garbage).
    pub fn live(&self) -> usize {
        self.live
    }

    pub fn threshold(&self) -> usize {
        self.threshold
    }

    pub fn collections(&self) -> usize {
        self.collections
    }
}

#[cfg(test)]
mod tests;
