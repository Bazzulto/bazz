//! What the classes of the library keep in Rust: the tables of a
//! Dictionary or a Set, the items of a Queue or a Stack, the text of a
//! StringBuilder, a compiled Regex.
//!
//! Entry points: `State`, and `Table`, the hash table with insertion order
//! (spec chapter 14, "The order of the elements").
//!
//! A class of the library is an ordinary object of the heap (`Object::Instance`)
//! whose first field holds one `Object::State`, so the collector finds
//! what the state points at (`Object::trace`) and frees it with its owner.
//! The state knows nothing of Bazz: hashing and `Equals` can run code of
//! your program, so they are done by the machine (`vm/library/natives/collections.rs`),
//! which only asks the table where things are.
//!
//! # The order, and a loop that sees changes
//!
//! A table keeps its entries in a row, in the order their keys were first
//! added. Each entry also has a `sequence`, a number that grows with every
//! entry made and never changes. A loop over a Dictionary remembers the
//! sequence of the entry it showed last and asks for the first entry above
//! it (`after`), so it sees what is added during the loop, skips what was
//! removed, and does not mind that the row is packed again from time to
//! time (`compact`).
//!
//! Why not remember a position in the row? Packing the row after many
//! removals moves every entry, and a loop would lose its place.

use std::collections::{HashMap, VecDeque};

use std::sync::Arc;

use crate::heap::Handle;
use crate::regex::Regex;
use crate::value::Value;

pub enum State {
    /// The keys and values of a Dictionary, or the values of a Set (whose
    /// `value` is `Null`).
    Table(Table),
    /// The values of a Queue, oldest first, or of a Stack, with the top
    /// last.
    Items(VecDeque<Value>),
    /// The characters of a StringBuilder.
    Text(String),
    /// A pattern read by `new Regex(...)`, ready to search with.
    Regex(Arc<Regex>),
    /// The rules of a time zone (`time/zone.rs`).
    Zone(crate::time::zone::Zone),
    /// Where the lines of a `LineReader` come from (spec chapter 24).
    Reader(Source),
    /// The file a `FileWriter` writes (spec chapter 24).
    Writer(Writer),
    /// A program started by `Process.Start` (`child.rs`).
    Child(Box<crate::child::ChildState>),
    /// What a `Command` defines (`cmdline.rs`).
    Command(crate::cmdline::Spec),
    /// A `ParseResult`: the command it was read against and what it found.
    Parsed(Box<(crate::cmdline::Spec, crate::cmdline::Outcome)>),
}

/// The input of a `LineReader`: an open file, the standard input, or
/// nothing left. Dropping a `File` source closes the file, which is how a
/// reader that nobody uses any more gives it back.
pub enum Source {
    File {
        reader: std::io::BufReader<std::fs::File>,
        path: String,
        /// No line read yet: a byte order mark may start it.
        first: bool,
    },
    Stdin,
    Done,
}

/// A file being written a piece at a time. `file` is `None` once closed.
/// A `BufWriter` flushes what it holds when it is dropped, so a writer
/// nobody closed still hands its text over when the collector frees it.
pub struct Writer {
    pub file: Option<std::io::BufWriter<std::fs::File>>,
    pub path: String,
}

impl State {
    pub fn trace(&self, found: &mut Vec<Handle>) {
        match self {
            State::Table(table) => {
                for entry in table.entries.iter().filter(|entry| entry.alive) {
                    found.extend(entry.key.handle());
                    found.extend(entry.value.handle());
                }
            }
            State::Items(items) => found.extend(items.iter().filter_map(|item| item.handle())),
            State::Text(_)
            | State::Regex(_)
            | State::Zone(_)
            | State::Reader(_)
            | State::Writer(_)
            | State::Child(_)
            | State::Command(_)
            | State::Parsed(_) => {}
        }
    }
}

pub struct Entry {
    pub sequence: u64,
    pub hash: i64,
    pub key: Value,
    pub value: Value,
    alive: bool,
}

#[derive(Default)]
pub struct Table {
    entries: Vec<Entry>,
    /// The positions in `entries` of each hash.
    index: HashMap<i64, Vec<usize>>,
    live: usize,
    next_sequence: u64,
}

impl Table {
    pub fn len(&self) -> usize {
        self.live
    }

    /// The positions of the live entries whose hash is `hash`: the
    /// candidates a lookup compares with `Equals`.
    pub fn candidates(&self, hash: i64) -> Vec<(usize, Value)> {
        self.index
            .get(&hash)
            .map(|positions| {
                positions
                    .iter()
                    .map(|&position| (position, self.entries[position].key))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn get(&self, position: usize) -> Option<&Entry> {
        self.entries.get(position).filter(|entry| entry.alive)
    }

    pub fn set_value(&mut self, position: usize, value: Value) {
        if let Some(entry) = self.entries.get_mut(position) {
            entry.value = value;
        }
    }

    /// Adds a key at the end.
    pub fn push(&mut self, hash: i64, key: Value, value: Value) {
        let position = self.entries.len();
        self.entries.push(Entry {
            sequence: self.next_sequence,
            hash,
            key,
            value,
            alive: true,
        });
        self.next_sequence += 1;
        self.index.entry(hash).or_default().push(position);
        self.live += 1;
    }

    /// Removes the entry at `position`; the row is packed when more than
    /// half of it is gone.
    pub fn remove(&mut self, position: usize) {
        let Some(entry) = self.entries.get_mut(position).filter(|entry| entry.alive) else {
            return;
        };
        entry.alive = false;
        let hash = entry.hash;
        if let Some(positions) = self.index.get_mut(&hash) {
            positions.retain(|&at| at != position);
            if positions.is_empty() {
                self.index.remove(&hash);
            }
        }
        self.live -= 1;
        if self.entries.len() > 32 && self.live * 2 < self.entries.len() {
            self.compact();
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.index.clear();
        self.live = 0;
    }

    /// Packs the row, keeping the order and the sequences.
    fn compact(&mut self) {
        self.entries.retain(|entry| entry.alive);
        self.index.clear();
        for (position, entry) in self.entries.iter().enumerate() {
            self.index.entry(entry.hash).or_default().push(position);
        }
    }

    /// The first live entry whose sequence is above `sequence`: where a
    /// loop that showed `sequence` last goes next. `None` first means
    /// "from the start".
    pub fn after(&self, sequence: Option<u64>) -> Option<&Entry> {
        let start = match sequence {
            None => 0,
            Some(last) => self.entries.partition_point(|entry| entry.sequence <= last),
        };
        self.entries[start..].iter().find(|entry| entry.alive)
    }

    /// Every live entry, in order.
    pub fn live(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|entry| entry.alive)
    }
}
