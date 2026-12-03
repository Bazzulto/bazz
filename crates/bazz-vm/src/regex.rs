//! The regular expressions of `Bazzulto.Text` (spec chapter 18): a parser
//! for the pattern language and a matcher that never takes much longer than
//! the length of the pattern times the length of the text.
//!
//! Entry points: `Regex::new` (pattern to program, or the reason it is not
//! one), `Regex::find` (the leftmost match from a position) and `escape`.
//!
//! # How a match is found
//!
//! The pattern becomes a short program of instructions (`Inst`): "take this
//! character", "go to one place, or else to another", "remember this
//! position". A matcher that tries one way and goes back when it fails can
//! take years on `(a*)*b` and a long text of `a`s, because it tries the same
//! piece at the same place again and again. This matcher is a Pike machine
//! (Russ Cox, "Regular Expression Matching: the Virtual Machine Approach"):
//! it keeps *all* the places the program could be in, as a list of threads
//! ordered by priority, and moves them together one character at a time. A
//! place (an instruction) is visited at most once per character, so a text
//! of `n` characters costs `n` times the length of the program.
//!
//! The order of the list is what keeps the answer the one Perl gives: a
//! greedy repetition puts "take one more" before "stop", and `r|s` puts `r`
//! before `s`. When a thread reaches the end, the threads after it, which
//! had lower priority, are dropped; the ones before it go on, and may still
//! give a better match. The last match found is the answer.

use std::sync::Arc;

/// Characters that mean something in a pattern.
const SPECIAL: &str = ".^$|()[]{}*+?\\";

const MAX_GROUPS: usize = 9;
const MAX_COUNT: usize = 255;
/// Two numbers for each group, and the whole match as group 0.
const SLOTS: usize = 2 * (MAX_GROUPS + 1);
const UNSET: usize = usize::MAX;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Class {
    Digit,
    Word,
    Space,
    Alpha,
    Alnum,
    Upper,
    Lower,
}

impl Class {
    fn has(self, c: char) -> bool {
        match self {
            Class::Digit => c.is_ascii_digit(),
            Class::Word => c.is_alphabetic() || c.is_ascii_digit() || c == '_',
            Class::Space => c.is_whitespace(),
            Class::Alpha => c.is_alphabetic(),
            Class::Alnum => c.is_alphabetic() || c.is_ascii_digit(),
            Class::Upper => c.is_uppercase(),
            Class::Lower => c.is_lowercase(),
        }
    }
}

#[derive(Clone, Debug)]
enum Item {
    Char(char),
    Range(char, char),
    /// A class, and whether it is the negated form (`\D`).
    Class(Class, bool),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Assertion {
    Start,
    End,
    Boundary,
    NotBoundary,
}

#[derive(Clone, Debug)]
enum Node {
    Empty,
    Char(char),
    Any,
    Set(Vec<Item>, bool),
    Assert(Assertion),
    Group(Box<Node>, usize),
    Cat(Vec<Node>),
    Alt(Vec<Node>),
    Repeat(Box<Node>, usize, Option<usize>),
}

#[derive(Debug)]
enum Inst {
    Char(char),
    Any,
    Set(Vec<Item>, bool),
    Assert(Assertion),
    /// Try the first place; the second only if that fails.
    Split(usize, usize),
    Jump(usize),
    Save(usize),
    Match,
}

/// A pattern, read once.
#[derive(Debug)]
pub struct Regex {
    program: Vec<Inst>,
    ignore_case: bool,
    pub groups: usize,
}

/// The instructions already followed at the position being built, so that
/// each one is followed once per character: `generation` changes with the
/// position.
struct Seen {
    marks: Vec<usize>,
    generation: usize,
}

/// What a search found: the start and end of the whole match and of each
/// group (in characters), `None` for a group that took no part.
pub type Captures = Vec<Option<(usize, usize)>>;

struct Parser {
    chars: Vec<char>,
    at: usize,
    groups: usize,
}

type Parsed<T> = Result<T, String>;

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    /// alternation = sequence { "|" sequence }
    fn alternation(&mut self, depth: usize) -> Parsed<Node> {
        let mut branches = vec![self.sequence(depth)?];
        while self.peek() == Some('|') {
            self.at += 1;
            branches.push(self.sequence(depth)?);
        }
        Ok(match branches.len() {
            1 => branches.remove(0),
            _ => Node::Alt(branches),
        })
    }

    fn sequence(&mut self, depth: usize) -> Parsed<Node> {
        let mut items = Vec::new();
        loop {
            match self.peek() {
                None | Some('|') => break,
                Some(')') if depth > 0 => break,
                Some(')') => return Err("a ) closes no group".into()),
                _ => {}
            }
            let atom = self.atom(depth)?;
            let node = self.repetitions(atom)?;
            items.push(node);
        }
        Ok(match items.len() {
            0 => Node::Empty,
            1 => items.remove(0),
            _ => Node::Cat(items),
        })
    }

    fn atom(&mut self, depth: usize) -> Parsed<Node> {
        let c = self.peek().expect("a character");
        self.at += 1;
        Ok(match c {
            '*' | '+' | '?' | '{' => {
                return Err(format!("a `{c}` has nothing to repeat"));
            }
            '.' => Node::Any,
            '^' => Node::Assert(Assertion::Start),
            '$' => Node::Assert(Assertion::End),
            '(' => {
                if self.groups == MAX_GROUPS {
                    return Err("it has more than 9 groups".into());
                }
                self.groups += 1;
                let number = self.groups;
                let inside = self.alternation(depth + 1)?;
                if self.peek() != Some(')') {
                    return Err("a ( is not closed".into());
                }
                self.at += 1;
                Node::Group(Box::new(inside), number)
            }
            '[' => self.set()?,
            '\\' => self.escape()?,
            c => Node::Char(c),
        })
    }

    fn escape(&mut self) -> Parsed<Node> {
        let Some(c) = self.peek() else {
            return Err("a \\ ends the pattern".into());
        };
        self.at += 1;
        Ok(match c {
            'n' => Node::Char('\n'),
            't' => Node::Char('\t'),
            'r' => Node::Char('\r'),
            'b' => Node::Assert(Assertion::Boundary),
            'B' => Node::Assert(Assertion::NotBoundary),
            'd' | 'D' | 'w' | 'W' | 's' | 'S' => Node::Set(vec![class_escape(c)], false),
            c if SPECIAL.contains(c) => Node::Char(c),
            c => return Err(format!("\\{c} is not an escape")),
        })
    }

    /// A set in brackets; the `[` is read.
    fn set(&mut self) -> Parsed<Node> {
        let negated = self.peek() == Some('^');
        if negated {
            self.at += 1;
        }
        let mut items = Vec::new();
        let mut first = true;
        loop {
            let Some(c) = self.peek() else {
                return Err("a [ is not closed".into());
            };
            self.at += 1;
            if c == ']' && !first {
                break;
            }
            first = false;
            if c == '[' && self.peek() == Some(':') {
                if let Some(close) = self.class_end() {
                    let name: String = self.chars[self.at + 1..close].iter().collect();
                    let class = match name.as_str() {
                        "alpha" => Class::Alpha,
                        "digit" => Class::Digit,
                        "alnum" => Class::Alnum,
                        "upper" => Class::Upper,
                        "lower" => Class::Lower,
                        "space" => Class::Space,
                        _ => return Err(format!("[:{name}:] is not a class")),
                    };
                    self.at = close + 2;
                    items.push(Item::Class(class, false));
                    continue;
                }
            }
            let low = if c == '\\' {
                match self.set_escape()? {
                    Item::Char(c) => c,
                    other => {
                        items.push(other);
                        continue;
                    }
                }
            } else {
                c
            };
            // A `-` between two characters makes a range.
            if self.peek() == Some('-') && self.chars.get(self.at + 1).is_some_and(|&n| n != ']') {
                self.at += 1;
                let next = self.peek().expect("a character");
                self.at += 1;
                let high = if next == '\\' {
                    match self.set_escape()? {
                        Item::Char(c) => c,
                        _ => return Err(format!("the range {low}-\\ goes backwards")),
                    }
                } else {
                    next
                };
                if high < low {
                    return Err(format!("the range {low}-{high} goes backwards"));
                }
                items.push(Item::Range(low, high));
            } else {
                items.push(Item::Char(low));
            }
        }
        Ok(Node::Set(items, negated))
    }

    /// Where the `:]` that closes a `[:name:` is, if there is one.
    fn class_end(&self) -> Option<usize> {
        let from = self.at + 1;
        (from..self.chars.len().saturating_sub(1))
            .find(|&i| self.chars[i] == ':' && self.chars[i + 1] == ']')
            .filter(|&i| self.chars[from..i].iter().all(|c| c.is_alphabetic()))
    }

    fn set_escape(&mut self) -> Parsed<Item> {
        let Some(c) = self.peek() else {
            return Err("a \\ ends the pattern".into());
        };
        self.at += 1;
        Ok(match c {
            'n' => Item::Char('\n'),
            't' => Item::Char('\t'),
            'r' => Item::Char('\r'),
            'd' | 'D' | 'w' | 'W' | 's' | 'S' => class_escape(c),
            '-' => Item::Char('-'),
            c if SPECIAL.contains(c) => Item::Char(c),
            c => return Err(format!("\\{c} is not an escape")),
        })
    }

    /// The `*`, `+`, `?` and `{n,m}` after a piece.
    fn repetitions(&mut self, atom: Node) -> Parsed<Node> {
        let (min, max) = match self.peek() {
            Some('*') => (0, None),
            Some('+') => (1, None),
            Some('?') => (0, Some(1)),
            Some('{') => self.counts()?,
            _ => return Ok(atom),
        };
        self.at += 1;
        // A second repetition, or a lazy `*?`, is not in the language.
        if let Some(c @ ('*' | '+' | '?' | '{')) = self.peek() {
            return Err(format!("a `{c}` has nothing to repeat"));
        }
        Ok(Node::Repeat(Box::new(atom), min, max))
    }

    /// `{n}`, `{n,}` or `{n,m}`, with the cursor on the `{`; leaves it on
    /// the `}`.
    fn counts(&mut self) -> Parsed<(usize, Option<usize>)> {
        let start = self.at;
        let mut at = start + 1;
        let digits = |at: &mut usize, chars: &[char]| -> Option<String> {
            let from = *at;
            while chars.get(*at).is_some_and(|c| c.is_ascii_digit()) {
                *at += 1;
            }
            (*at > from).then(|| chars[from..*at].iter().collect())
        };
        let not_a_repetition = || Err("a { is not a repetition".to_string());
        let Some(low) = digits(&mut at, &self.chars) else {
            return not_a_repetition();
        };
        let mut high = Some(low.clone());
        let mut open = false;
        if self.chars.get(at) == Some(&',') {
            at += 1;
            high = digits(&mut at, &self.chars);
            open = high.is_none();
        }
        if self.chars.get(at) != Some(&'}') {
            return not_a_repetition();
        }
        let written: String = self.chars[start..=at].iter().collect();
        let number = |text: &str| text.parse::<usize>().unwrap_or(usize::MAX);
        let (min, max) = (number(&low), high.as_deref().map(number));
        if min > MAX_COUNT || max.is_some_and(|max| max > MAX_COUNT) {
            return Err(format!("{written} repeats more than 255 times"));
        }
        if max.is_some_and(|max| max < min) {
            return Err(format!("{written} has its larger number first"));
        }
        self.at = at;
        Ok((min, if open { None } else { max }))
    }
}

fn class_escape(c: char) -> Item {
    let class = match c.to_ascii_lowercase() {
        'd' => Class::Digit,
        'w' => Class::Word,
        _ => Class::Space,
    };
    Item::Class(class, c.is_ascii_uppercase())
}

fn emit(node: &Node, program: &mut Vec<Inst>) {
    match node {
        Node::Empty => {}
        Node::Char(c) => program.push(Inst::Char(*c)),
        Node::Any => program.push(Inst::Any),
        Node::Set(items, negated) => program.push(Inst::Set(items.clone(), *negated)),
        Node::Assert(kind) => program.push(Inst::Assert(*kind)),
        Node::Group(inside, number) => {
            program.push(Inst::Save(2 * number));
            emit(inside, program);
            program.push(Inst::Save(2 * number + 1));
        }
        Node::Cat(items) => items.iter().for_each(|item| emit(item, program)),
        Node::Alt(branches) => {
            // split L1, next; L1: branch; jump end; next: split ...
            let mut jumps = Vec::new();
            for (position, branch) in branches.iter().enumerate() {
                if position + 1 < branches.len() {
                    let split = program.len();
                    program.push(Inst::Split(split + 1, 0));
                    emit(branch, program);
                    jumps.push(program.len());
                    program.push(Inst::Jump(0));
                    let next = program.len();
                    program[split] = Inst::Split(split + 1, next);
                } else {
                    emit(branch, program);
                }
            }
            let end = program.len();
            for jump in jumps {
                program[jump] = Inst::Jump(end);
            }
        }
        Node::Repeat(inside, min, max) => {
            for _ in 0..*min {
                emit(inside, program);
            }
            match max {
                // A greedy loop: take one more, or leave.
                None => {
                    let split = program.len();
                    program.push(Inst::Split(split + 1, 0));
                    emit(inside, program);
                    program.push(Inst::Jump(split));
                    let end = program.len();
                    program[split] = Inst::Split(split + 1, end);
                }
                Some(max) => {
                    let mut splits = Vec::new();
                    for _ in *min..*max {
                        splits.push(program.len());
                        program.push(Inst::Split(0, 0));
                        emit(inside, program);
                    }
                    let end = program.len();
                    for split in splits {
                        program[split] = Inst::Split(split + 1, end);
                    }
                }
            }
        }
    }
}

/// The lower case of a character, when it is one character: what
/// `Char.ToLower` gives.
fn lower(c: char) -> char {
    let mut each = c.to_lowercase();
    match (each.next(), each.next()) {
        (Some(one), None) => one,
        _ => c,
    }
}

fn upper(c: char) -> char {
    let mut each = c.to_uppercase();
    match (each.next(), each.next()) {
        (Some(one), None) => one,
        _ => c,
    }
}

fn is_word(c: Option<char>) -> bool {
    c.is_some_and(|c| Class::Word.has(c))
}

impl Regex {
    /// Reads a pattern. The error is the reason, as spec chapter 18 words
    /// it, without the pattern in front.
    pub fn new(pattern: &str, ignore_case: bool) -> Result<Arc<Regex>, String> {
        let mut parser = Parser {
            chars: pattern.chars().collect(),
            at: 0,
            groups: 0,
        };
        let tree = parser.alternation(0)?;
        let mut program = vec![Inst::Save(0)];
        emit(&tree, &mut program);
        program.push(Inst::Save(1));
        program.push(Inst::Match);
        Ok(Arc::new(Regex {
            program,
            ignore_case,
            groups: parser.groups,
        }))
    }

    fn same(&self, pattern: char, c: char) -> bool {
        pattern == c || (self.ignore_case && lower(pattern) == lower(c))
    }

    fn in_set(&self, items: &[Item], negated: bool, c: char) -> bool {
        let found = items.iter().any(|item| match *item {
            Item::Char(p) => self.same(p, c),
            Item::Range(low, high) => {
                let inside = |c: char| (low..=high).contains(&c);
                inside(c) || (self.ignore_case && (inside(lower(c)) || inside(upper(c))))
            }
            Item::Class(class, not) => class.has(c) != not,
        });
        found != negated
    }

    /// Follows the instructions that take no character, from `start`, and
    /// adds the places that wait for one to `list`, in priority order.
    fn add(
        &self,
        list: &mut Vec<(usize, [usize; SLOTS])>,
        seen: &mut Seen,
        text: &[char],
        position: usize,
        start: usize,
        start_caps: [usize; SLOTS],
    ) {
        let mut stack = vec![(start, start_caps)];
        while let Some((pc, mut caps)) = stack.pop() {
            if seen.marks[pc] == seen.generation {
                continue;
            }
            seen.marks[pc] = seen.generation;
            match &self.program[pc] {
                Inst::Jump(to) => stack.push((*to, caps)),
                // The first place goes on the stack last, so it is next.
                Inst::Split(first, second) => {
                    stack.push((*second, caps));
                    stack.push((*first, caps));
                }
                Inst::Save(slot) => {
                    caps[*slot] = position;
                    stack.push((pc + 1, caps));
                }
                Inst::Assert(kind) => {
                    let before = position.checked_sub(1).map(|at| text[at]);
                    let after = text.get(position).copied();
                    let holds = match kind {
                        Assertion::Start => position == 0,
                        Assertion::End => position == text.len(),
                        Assertion::Boundary => is_word(before) != is_word(after),
                        Assertion::NotBoundary => is_word(before) == is_word(after),
                    };
                    if holds {
                        stack.push((pc + 1, caps));
                    }
                }
                _ => list.push((pc, caps)),
            }
        }
    }

    /// The leftmost match that starts at `from` or later.
    pub fn find(&self, text: &[char], from: usize) -> Option<Captures> {
        let mut seen = Seen {
            marks: vec![0; self.program.len()],
            generation: 1,
        };
        let mut current = Vec::new();
        let mut found: Option<[usize; SLOTS]> = None;
        for position in from..=text.len() {
            if found.is_none() {
                // A new start has the lowest priority: after every thread
                // that began earlier.
                self.add(&mut current, &mut seen, text, position, 0, [UNSET; SLOTS]);
            }
            if current.is_empty() && found.is_some() {
                break;
            }
            seen.generation += 1;
            let mut next = Vec::new();
            for &(pc, caps) in &current {
                let taken = text.get(position).copied();
                let ok = match (&self.program[pc], taken) {
                    (Inst::Match, _) => {
                        found = Some(caps);
                        // The threads after this one have lower priority.
                        break;
                    }
                    (Inst::Char(p), Some(c)) => self.same(*p, c),
                    (Inst::Any, Some(c)) => c != '\n',
                    (Inst::Set(items, negated), Some(c)) => self.in_set(items, *negated, c),
                    _ => false,
                };
                if ok {
                    self.add(&mut next, &mut seen, text, position + 1, pc + 1, caps);
                }
            }
            current = next;
        }
        found.map(|caps| {
            (0..=self.groups)
                .map(|group| {
                    let (start, end) = (caps[2 * group], caps[2 * group + 1]);
                    (start != UNSET && end != UNSET).then_some((start, end))
                })
                .collect()
        })
    }

    /// Every match, left to right, none overlapping. After an empty match
    /// the search goes on one character later, so it always ends.
    pub fn find_all(&self, text: &[char]) -> Vec<Captures> {
        let mut all = Vec::new();
        let mut from = 0;
        while from <= text.len() {
            let Some(found) = self.find(text, from) else {
                break;
            };
            let (start, end) = found[0].expect("the whole match");
            from = if end == start { end + 1 } else { end };
            all.push(found);
        }
        all
    }
}

/// The text with a `\` before every character that means something.
pub fn escape(text: &str) -> String {
    let mut escaped = String::new();
    for c in text.chars() {
        if SPECIAL.contains(c) {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

#[cfg(test)]
mod tests;
