//! The glob matcher of `Path.Match` and `Directory.Glob` (spec chapter
//! 25): `*`, `?`, `[set]`, `[!set]`, backslash escapes, and `**` as a
//! whole part.
//!
//! Entry points: `Pattern::new` (reads a pattern once), `Pattern::matches`
//! (a pattern against a path, as text) and `Part::matches_name` (one part
//! against one name, which `Directory.Glob` uses while it walks).
//!
//! It follows the matcher of the Bazzulto coreutils
//! (`userspace/programs/coreutils/src/find_glob.rs`) and of its shell: the
//! same pieces, an unclosed `[` is a literal, and a name that starts with a
//! `.` is matched only by a pattern part that starts with a `.`. Two
//! differences: a part never matches across `/`, and the matching below
//! never tries a split of the name twice, so its time is the length of the
//! pattern times the length of the name, where the coreutils' recursion can
//! take exponential time.

#[derive(Clone, Debug, PartialEq, Eq)]
enum Piece {
    Literal(char),
    /// `*`
    Any,
    /// `?`
    One,
    Set {
        negated: bool,
        ranges: Vec<(char, char)>,
    },
}

/// One part of a pattern, between two `/`.
#[derive(Clone, Debug)]
pub struct Part {
    pieces: Vec<Piece>,
    /// The whole part is `**`, written without escapes.
    pub double_star: bool,
}

impl Part {
    fn new(text: &str) -> Part {
        let chars: Vec<char> = text.chars().collect();
        let mut pieces = Vec::new();
        let mut at = 0;
        while at < chars.len() {
            let piece = match chars[at] {
                '\\' if at + 1 < chars.len() => {
                    at += 1;
                    Piece::Literal(chars[at])
                }
                '*' => {
                    // `**` inside a part is two stars: one is enough.
                    if pieces.last() == Some(&Piece::Any) {
                        at += 1;
                        continue;
                    }
                    Piece::Any
                }
                '?' => Piece::One,
                '[' => match set(&chars, at) {
                    Some((piece, next)) => {
                        at = next - 1;
                        piece
                    }
                    None => Piece::Literal('['),
                },
                other => Piece::Literal(other),
            };
            pieces.push(piece);
            at += 1;
        }
        Part {
            pieces,
            double_star: text == "**",
        }
    }

    /// Does the part have a wildcard? A part without one is a name.
    pub fn has_wildcard(&self) -> bool {
        self.double_star
            || self
                .pieces
                .iter()
                .any(|piece| !matches!(piece, Piece::Literal(_)))
    }

    /// The name a part without a wildcard stands for, escapes removed.
    pub fn name(&self) -> String {
        self.pieces
            .iter()
            .map(|piece| match piece {
                Piece::Literal(character) => *character,
                _ => unreachable!("a part without a wildcard is a name"),
            })
            .collect()
    }

    /// Does the part match this whole name? A hidden name needs a part that
    /// starts with a `.` of its own.
    pub fn matches_name(&self, name: &str) -> bool {
        let text: Vec<char> = name.chars().collect();
        if text.first() == Some(&'.') && self.pieces.first() != Some(&Piece::Literal('.')) {
            return false;
        }
        let (mut piece, mut at) = (0, 0);
        // Where the last `*` is, and how much of the name it has taken: on
        // a mismatch it takes one character more and the rest starts again,
        // and no earlier star is ever revisited.
        let mut star: Option<(usize, usize)> = None;
        while at < text.len() {
            let step = match self.pieces.get(piece) {
                Some(Piece::Any) => {
                    star = Some((piece, at));
                    piece += 1;
                    continue;
                }
                Some(Piece::One) => true,
                Some(Piece::Literal(character)) => *character == text[at],
                Some(Piece::Set { negated, ranges }) => {
                    ranges
                        .iter()
                        .any(|&(low, high)| (low..=high).contains(&text[at]))
                        != *negated
                }
                None => false,
            };
            if step {
                piece += 1;
                at += 1;
            } else if let Some((star_piece, taken)) = star {
                piece = star_piece + 1;
                at = taken + 1;
                star = Some((star_piece, taken + 1));
            } else {
                return false;
            }
        }
        self.pieces[piece..]
            .iter()
            .all(|piece| *piece == Piece::Any)
    }
}

/// The set that starts at `chars[start]`, a `[`, and the position after its
/// `]`; `None` when it is never closed.
fn set(chars: &[char], start: usize) -> Option<(Piece, usize)> {
    let mut at = start + 1;
    let negated = matches!(chars.get(at), Some('!' | '^'));
    if negated {
        at += 1;
    }
    let first = at;
    let mut ranges = Vec::new();
    loop {
        let mut low = *chars.get(at)?;
        if low == ']' && at > first {
            return Some((Piece::Set { negated, ranges }, at + 1));
        }
        if low == '\\' && at + 1 < chars.len() {
            at += 1;
            low = chars[at];
        }
        match (chars.get(at + 1), chars.get(at + 2)) {
            (Some('-'), Some(&high)) if high != ']' => {
                ranges.push((low, high));
                at += 3;
            }
            _ => {
                ranges.push((low, low));
                at += 1;
            }
        }
    }
}

/// A pattern, read once.
pub struct Pattern {
    pub absolute: bool,
    pub parts: Vec<Part>,
}

/// The parts of a path or a pattern: empty parts are dropped, and whether
/// it starts with `/`.
fn split(text: &str) -> (bool, Vec<&str>) {
    let parts = text.split('/').filter(|part| !part.is_empty()).collect();
    (text.starts_with('/'), parts)
}

impl Pattern {
    pub fn new(pattern: &str) -> Pattern {
        let (absolute, parts) = split(pattern);
        Pattern {
            absolute,
            parts: parts.into_iter().map(Part::new).collect(),
        }
    }

    /// `Path.Match`: the pattern against a path, as text.
    pub fn matches(&self, path: &str) -> bool {
        let (absolute, names) = split(path);
        if absolute != self.absolute {
            return false;
        }
        // `known[i][j]` is the answer for the parts from `i` on against the
        // names from `j` on, worked out once: that is the time bound.
        let mut known = vec![vec![None; names.len() + 1]; self.parts.len() + 1];
        self.from(0, 0, &names, &mut known)
    }

    fn from(
        &self,
        part: usize,
        name: usize,
        names: &[&str],
        known: &mut Vec<Vec<Option<bool>>>,
    ) -> bool {
        if let Some(answer) = known[part][name] {
            return answer;
        }
        let answer = match self.parts.get(part) {
            None => name == names.len(),
            Some(current) if current.double_star => {
                let last = part + 1 == self.parts.len();
                // Zero parts, unless it is the last `**`, which needs one.
                (!last && self.from(part + 1, name, names, known))
                    || (name < names.len()
                        && !names[name].starts_with('.')
                        && (self.from(part, name + 1, names, known)
                            || (last && name + 1 == names.len())))
            }
            Some(current) => {
                name < names.len()
                    && current.matches_name(names[name])
                    && self.from(part + 1, name + 1, names, known)
            }
        };
        known[part][name] = Some(answer);
        answer
    }
}

#[cfg(test)]
mod tests;
