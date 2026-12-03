//! Time zones (spec chapter 17, "Time zones"): the rules of a place's
//! clocks, read from the IANA database (TZif files, RFC 8536) or from a
//! POSIX rule such as `EST5EDT,M3.2.0,M11.1.0`.
//!
//! Entry points: `Zone::utc`, `Zone::from_tzif`, `Zone::from_posix`,
//! `Zone::at` (the offset, daylight saving flag and abbreviation at an
//! instant) and `Zone::local_to_utc` (the instant a place's clocks show).
//!
//! # Where the rules come from
//!
//! A TZif file lists the **transitions**, the instants where the clocks
//! change, and the **local time types** they change between (an offset, a
//! daylight saving flag and an abbreviation). It stops listing at some
//! year; after that, a footer holds a POSIX rule that says how the clocks
//! go on for ever. A zone made from a POSIX rule alone is the same thing
//! with no transitions listed.

use super::{civil_from_days, days_from_civil, days_in_month, DAY_SECONDS};

/// What a zone's clocks do at one instant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Local {
    /// Seconds ahead of UTC.
    pub offset: i64,
    pub daylight_saving: bool,
    pub abbreviation: String,
}

#[derive(Clone, Debug)]
pub struct Zone {
    transitions: Vec<i64>,
    /// The type each transition changes to, an index into `types`.
    indices: Vec<usize>,
    types: Vec<Local>,
    footer: Option<Rule>,
}

/// A POSIX rule: standard time, and optionally daylight saving time with
/// the days it starts and ends.
#[derive(Clone, Debug)]
struct Rule {
    standard: (String, i64),
    daylight: Option<(String, i64, Change, Change)>,
}

/// When a daylight saving change happens, in the clock before it.
#[derive(Clone, Copy, Debug)]
struct Change {
    day: Day,
    seconds: i64,
}

#[derive(Clone, Copy, Debug)]
enum Day {
    /// `Mm.w.d`: day `d` (0 is Sunday) of week `w` (5 is the last) of
    /// month `m`.
    Month(i64, i64, i64),
    /// `Jn`: day 1 to 365, February 29 never counted.
    Julian(i64),
    /// `n`: day 0 to 365, February 29 counted.
    Zero(i64),
}

impl Zone {
    pub fn utc() -> Zone {
        Zone::from_posix("UTC0").expect("UTC0 is a rule")
    }

    /// A zone from a POSIX rule; `None` when the text is not one.
    pub fn from_posix(text: &str) -> Option<Zone> {
        let rule = parse_rule(text)?;
        Some(Zone {
            transitions: Vec::new(),
            indices: Vec::new(),
            types: Vec::new(),
            footer: Some(rule),
        })
    }

    /// A zone from the bytes of a TZif file; `None` when they are not one.
    /// Version 2 and later files hold a second block with 64-bit times,
    /// which is read when there is one.
    pub fn from_tzif(bytes: &[u8]) -> Option<Zone> {
        let (version, counts, body) = header(bytes)?;
        let (counts, body, wide) = if version >= b'2' {
            let skip = counts.block_size(4);
            let (_, counts, body) = header(body.get(skip..)?)?;
            (counts, body, true)
        } else {
            (counts, body, false)
        };
        let width = if wide { 8 } else { 4 };
        let mut at = 0;
        let mut take = |length: usize| {
            let part = body.get(at..at + length);
            at += length;
            part
        };
        let transitions: Vec<i64> = take(counts.times * width)?
            .chunks(width)
            .map(|chunk| match wide {
                true => i64::from_be_bytes(chunk.try_into().expect("8 bytes")),
                false => i64::from(i32::from_be_bytes(chunk.try_into().expect("4 bytes"))),
            })
            .collect();
        let indices: Vec<usize> = take(counts.times)?
            .iter()
            .map(|&i| usize::from(i))
            .collect();
        let raw_types = take(counts.types * 6)?;
        let letters = take(counts.chars)?;
        let types: Vec<Local> = raw_types
            .chunks(6)
            .map(|chunk| {
                let start = usize::from(chunk[5]);
                let end = letters[start.min(letters.len())..]
                    .iter()
                    .position(|&byte| byte == 0)
                    .map_or(letters.len(), |length| start + length);
                Local {
                    offset: i64::from(i32::from_be_bytes(chunk[..4].try_into().expect("4 bytes"))),
                    daylight_saving: chunk[4] != 0,
                    abbreviation: String::from_utf8_lossy(&letters[start.min(end)..end]).into(),
                }
            })
            .collect();
        if types.is_empty() || indices.iter().any(|&i| i >= types.len()) {
            return None;
        }
        let mut footer = None;
        if wide {
            let after = counts.leap * (width + 4) + counts.standard + counts.universal;
            let rest = body.get(at + after..)?;
            let text = std::str::from_utf8(rest).ok()?.trim_matches('\n');
            if !text.is_empty() {
                footer = parse_rule(text);
            }
        }
        Some(Zone {
            transitions,
            indices,
            types,
            footer,
        })
    }

    /// What the clocks do at the instant `unix` (seconds since 1970).
    pub fn at(&self, unix: i64) -> Local {
        let past_the_list = self.transitions.last().is_none_or(|&last| unix >= last);
        if past_the_list {
            if let Some(rule) = &self.footer {
                return rule.at(unix);
            }
        }
        let position = self.transitions.partition_point(|&at| at <= unix);
        match position {
            // Before the first change, the clocks keep the first standard
            // type, as `localtime` does.
            0 => self
                .types
                .iter()
                .find(|local| !local.daylight_saving)
                .unwrap_or(&self.types[0])
                .clone(),
            _ => self.types[self.indices[position - 1]].clone(),
        }
    }

    /// The instant (seconds since 1970) when the clocks show `local`
    /// seconds since 1970 as if they were UTC. A time the clocks skip is
    /// moved later by the length of the jump; a time they show twice is the
    /// earlier instant (spec chapter 17, "When the clocks jump").
    pub fn local_to_utc(&self, local: i64) -> i64 {
        let before = self.at(local - DAY_SECONDS).offset;
        let after = self.at(local + DAY_SECONDS).offset;
        if before == after {
            return local - before;
        }
        let (first, second) = (local - before, local - after);
        let first_holds = self.at(first).offset == before;
        let second_holds = self.at(second).offset == after;
        match (first_holds, second_holds) {
            (true, true) => first.min(second),
            (false, true) => second,
            // One holds, or the clocks skipped the time: `first` is the
            // instant that shows it after the jump.
            _ => first,
        }
    }
}

struct Counts {
    universal: usize,
    standard: usize,
    leap: usize,
    times: usize,
    types: usize,
    chars: usize,
}

impl Counts {
    /// The bytes of a data block whose times are `width` bytes wide.
    fn block_size(&self, width: usize) -> usize {
        self.times * (width + 1)
            + self.types * 6
            + self.chars
            + self.leap * (width + 4)
            + self.standard
            + self.universal
    }
}

/// The version byte, the counts and the bytes after the header.
fn header(bytes: &[u8]) -> Option<(u8, Counts, &[u8])> {
    if bytes.len() < 44 || &bytes[..4] != b"TZif" {
        return None;
    }
    let count = |n: usize| {
        let start = 20 + 4 * n;
        u32::from_be_bytes(bytes[start..start + 4].try_into().expect("4 bytes")) as usize
    };
    let counts = Counts {
        universal: count(0),
        standard: count(1),
        leap: count(2),
        times: count(3),
        types: count(4),
        chars: count(5),
    };
    Some((bytes[4], counts, &bytes[44..]))
}

impl Rule {
    fn at(&self, unix: i64) -> Local {
        let standard = Local {
            offset: self.standard.1,
            daylight_saving: false,
            abbreviation: self.standard.0.clone(),
        };
        let Some((name, offset, start, end)) = &self.daylight else {
            return standard;
        };
        let (year, _, _) =
            civil_from_days((unix + self.standard.1).div_euclid(DAY_SECONDS) + super::UNIX_DAY);
        let started = start.local_seconds(year) - self.standard.1;
        let ended = end.local_seconds(year) - offset;
        let daylight = if started < ended {
            (started..ended).contains(&unix)
        } else {
            !(ended..started).contains(&unix)
        };
        match daylight {
            true => Local {
                offset: *offset,
                daylight_saving: true,
                abbreviation: name.clone(),
            },
            false => standard,
        }
    }
}

impl Change {
    /// Seconds since 1970 of this change in `year`, read on the clock
    /// before it as if that were UTC.
    fn local_seconds(&self, year: i64) -> i64 {
        let day = match self.day {
            Day::Julian(n) => {
                let skipped = i64::from(super::is_leap(year) && n >= 60);
                days_from_civil(year, 1, 1) + n - 1 + skipped
            }
            Day::Zero(n) => days_from_civil(year, 1, 1) + n,
            Day::Month(month, week, weekday) => {
                let first = days_from_civil(year, month, 1);
                let first_weekday = super::day_of_week(first);
                let mut day = first + (weekday - first_weekday).rem_euclid(7) + 7 * (week - 1);
                while day >= first + days_in_month(year, month) {
                    day -= 7;
                }
                day
            }
        };
        (day - super::UNIX_DAY) * DAY_SECONDS + self.seconds
    }
}

// ----- Reading a POSIX rule -----

struct Text<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Text<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn eat(&mut self, byte: u8) -> bool {
        let found = self.peek() == Some(byte);
        self.at += usize::from(found);
        found
    }

    fn number(&mut self) -> Option<i64> {
        let start = self.at;
        while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
            self.at += 1;
        }
        std::str::from_utf8(&self.bytes[start..self.at])
            .ok()?
            .parse()
            .ok()
    }

    /// An abbreviation: three or more letters, or anything but `>` in
    /// angle brackets.
    fn name(&mut self) -> Option<String> {
        let start = self.at;
        if self.eat(b'<') {
            let from = self.at;
            while self.peek()? != b'>' {
                self.at += 1;
            }
            let name = &self.bytes[from..self.at];
            self.at += 1;
            return String::from_utf8(name.to_vec())
                .ok()
                .filter(|n| n.len() >= 3);
        }
        while self.peek().is_some_and(|byte| byte.is_ascii_alphabetic()) {
            self.at += 1;
        }
        let name = &self.bytes[start..self.at];
        (name.len() >= 3).then(|| String::from_utf8_lossy(name).into())
    }

    /// `[+-]hh[:mm[:ss]]` in seconds.
    fn clock(&mut self) -> Option<i64> {
        let sign = if self.eat(b'-') {
            -1
        } else {
            self.eat(b'+');
            1
        };
        let mut seconds = self.number()? * 3600;
        if self.eat(b':') {
            seconds += self.number()? * 60;
            if self.eat(b':') {
                seconds += self.number()?;
            }
        }
        Some(sign * seconds)
    }

    fn change(&mut self) -> Option<Change> {
        if !self.eat(b',') {
            return None;
        }
        let day = if self.eat(b'M') {
            let month = self.number()?;
            self.eat(b'.').then_some(())?;
            let week = self.number()?;
            self.eat(b'.').then_some(())?;
            let weekday = self.number()?;
            let valid =
                (1..=12).contains(&month) && (1..=5).contains(&week) && (0..=6).contains(&weekday);
            valid.then_some(Day::Month(month, week, weekday))?
        } else if self.eat(b'J') {
            Day::Julian(self.number().filter(|n| (1..=365).contains(n))?)
        } else {
            Day::Zero(self.number().filter(|n| (0..=365).contains(n))?)
        };
        let seconds = if self.eat(b'/') { self.clock()? } else { 7200 };
        Some(Change { day, seconds })
    }
}

fn parse_rule(text: &str) -> Option<Rule> {
    let mut reader = Text {
        bytes: text.as_bytes(),
        at: 0,
    };
    let name = reader.name()?;
    // POSIX counts the offset west of Greenwich: the sign is turned round.
    let standard = (name, -reader.clock()?);
    if reader.peek().is_none() {
        return Some(Rule {
            standard,
            daylight: None,
        });
    }
    let name = reader.name()?;
    let offset = match reader.peek() {
        Some(b',') | None => standard.1 + 3600,
        _ => -reader.clock()?,
    };
    // Without rules, the zone has no daylight saving that can be told.
    let (start, end) = match reader.peek() {
        None => (
            Change {
                day: Day::Month(3, 2, 0),
                seconds: 7200,
            },
            Change {
                day: Day::Month(11, 1, 0),
                seconds: 7200,
            },
        ),
        _ => (reader.change()?, reader.change()?),
    };
    if reader.peek().is_some() {
        return None;
    }
    Some(Rule {
        standard,
        daylight: Some((name, offset, start, end)),
    })
}
