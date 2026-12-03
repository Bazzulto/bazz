//! The arithmetic of time (spec chapter 17), with no Bazz in it: the
//! Gregorian calendar, the text of Durations, dates and times, and the
//! patterns of `Format`.
//!
//! Entry points: `days_from_civil` and `civil_from_days` (a day number and
//! its year, month and day), `duration_text`, `date_text`, `time_text`,
//! `format_pattern`, `parse_date_time`; `zone.rs` has the time zones.
//!
//! # How an instant is kept
//!
//! A DateTime holds the whole seconds since `0001-01-01T00:00:00Z`, and the
//! nanoseconds of the second. Why two numbers? An Int has 63 bits, which
//! hold 292 years of nanoseconds, but a DateTime spans 9999 years: in
//! nanoseconds it would not fit. A Duration, which spans 292 years only,
//! is a single count of nanoseconds. A Date is a day number, `0` for
//! `0001-01-01`, and a Time is the nanoseconds since midnight.
//!
//! Why a day number from year 1 and not Unix time? The spec says
//! `DayNumber` starts at `0001-01-01`, and every date of the range is then
//! a number that is never negative.

pub mod zone;

#[cfg(test)]
mod tests;

pub const NANOS: i64 = 1_000_000_000;
pub const DAY_SECONDS: i64 = 86_400;
pub const DAY_NANOS: i64 = DAY_SECONDS * NANOS;
/// Days from `0001-01-01` to `1970-01-01`.
pub const UNIX_DAY: i64 = 719_162;
/// `9999-12-31`, the last day.
pub const MAX_DAY: i64 = 3_652_058;
/// The last second of a DateTime: the end of `9999-12-31`.
pub const MAX_SECONDS: i64 = (MAX_DAY + 1) * DAY_SECONDS - 1;

pub fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

pub fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The day number of a year, month and day of the proleptic Gregorian
/// calendar (Howard Hinnant's `days_from_civil`, moved to start at year 1).
pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let shifted_month = (month + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468 + UNIX_DAY
}

/// The year, month and day of a day number.
pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days - UNIX_DAY + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// `0` for Sunday to `6` for Saturday. `0001-01-01` was a Monday.
pub fn day_of_week(days: i64) -> i64 {
    (days + 1).rem_euclid(7)
}

pub fn day_of_year(days: i64) -> i64 {
    let (year, _, _) = civil_from_days(days);
    days - days_from_civil(year, 1, 1) + 1
}

pub const DAY_NAMES: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
pub const MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// A DateTime as the seconds since year 1 and the nanoseconds of the
/// second, split into the day and the time of day.
pub fn split_seconds(seconds: i64, nanosecond: i64) -> (i64, i64) {
    (
        seconds.div_euclid(DAY_SECONDS),
        seconds.rem_euclid(DAY_SECONDS) * NANOS + nanosecond,
    )
}

/// `1.02:00:00`, `00:00:01.5`, `-00:00:05` (spec chapter 17, "Duration").
pub fn duration_text(nanoseconds: i64) -> String {
    let magnitude = nanoseconds.unsigned_abs();
    let sign = if nanoseconds < 0 { "-" } else { "" };
    let (days, rest) = (magnitude / DAY_NANOS as u64, magnitude % DAY_NANOS as u64);
    let clock = clock_text(rest as i64);
    match days {
        0 => format!("{sign}{clock}"),
        _ => format!("{sign}{days}.{clock}"),
    }
}

/// `14:05:09` with the fraction after it when there is one, its zeros at
/// the end left out: `14:05:09.25`.
pub fn clock_text(nanos_of_day: i64) -> String {
    let seconds = nanos_of_day / NANOS;
    let fraction = nanos_of_day % NANOS;
    let mut text = format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    );
    if fraction != 0 {
        let digits = format!(".{fraction:09}");
        text += digits.trim_end_matches('0');
    }
    text
}

pub fn date_text(days: i64) -> String {
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// `+01:00`, or `+05:30:15` for an offset with seconds, or `Z` when
/// `zulu` and the offset is zero.
pub fn offset_text(offset_seconds: i64, zulu: bool) -> String {
    if zulu && offset_seconds == 0 {
        return "Z".into();
    }
    let sign = if offset_seconds < 0 { '-' } else { '+' };
    let magnitude = offset_seconds.abs();
    let mut text = format!("{sign}{:02}:{:02}", magnitude / 3600, magnitude / 60 % 60);
    if magnitude % 60 != 0 {
        text += &format!(":{:02}", magnitude % 60);
    }
    text
}

/// What a `Format` pattern reads from an instant.
pub struct Moment<'a> {
    pub days: i64,
    pub nanos_of_day: i64,
    pub abbreviation: &'a str,
    pub offset_seconds: i64,
}

/// Why a pattern cannot be written.
#[derive(Debug, PartialEq, Eq)]
pub enum PatternError {
    /// A `%` and a character that is not a directive.
    Unknown(char),
    /// A `%` at the very end.
    Ends,
}

/// Writes `pattern` for `moment`: the directives of C's `strftime`, in
/// English (spec chapter 17, "Patterns").
pub fn format_pattern(pattern: &str, moment: &Moment) -> Result<String, PatternError> {
    let (year, month, day) = civil_from_days(moment.days);
    let seconds = moment.nanos_of_day / NANOS;
    let weekday = day_of_week(moment.days) as usize;
    let mut text = String::new();
    let mut characters = pattern.chars();
    while let Some(character) = characters.next() {
        if character != '%' {
            text.push(character);
            continue;
        }
        let directive = characters.next().ok_or(PatternError::Ends)?;
        match directive {
            'Y' => text += &format!("{year:04}"),
            'y' => text += &format!("{:02}", year % 100),
            'm' => text += &format!("{month:02}"),
            'd' => text += &format!("{day:02}"),
            'H' => text += &format!("{:02}", seconds / 3600),
            'M' => text += &format!("{:02}", seconds / 60 % 60),
            'S' => text += &format!("{:02}", seconds % 60),
            'f' => text += &format!("{:06}", moment.nanos_of_day % NANOS / 1000),
            'j' => text += &format!("{:03}", day_of_year(moment.days)),
            'A' => text += DAY_NAMES[weekday],
            'a' => text += &DAY_NAMES[weekday][..3],
            'B' => text += MONTH_NAMES[month as usize - 1],
            'b' | 'h' => text += &MONTH_NAMES[month as usize - 1][..3],
            'Z' => text += moment.abbreviation,
            'z' => {
                let sign = if moment.offset_seconds < 0 { '-' } else { '+' };
                let magnitude = moment.offset_seconds.abs();
                text += &format!("{sign}{:02}{:02}", magnitude / 3600, magnitude / 60 % 60);
            }
            'n' => text.push('\n'),
            't' => text.push('\t'),
            '%' => text.push('%'),
            other => return Err(PatternError::Unknown(other)),
        }
    }
    Ok(text)
}

/// Why a text is not read as a date or a time.
#[derive(Debug, PartialEq, Eq)]
pub enum ParseError {
    /// Another form: `FormatError`.
    Form,
    /// The right form for something that does not exist: `ConversionError`.
    Missing,
}

/// A cursor over the bytes of a text, reading numbers of an exact width.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn digits(&mut self, width: usize) -> Result<i64, ParseError> {
        let part = self
            .bytes
            .get(self.at..self.at + width)
            .ok_or(ParseError::Form)?;
        if !part.iter().all(u8::is_ascii_digit) {
            return Err(ParseError::Form);
        }
        self.at += width;
        Ok(part
            .iter()
            .fold(0, |sum, digit| sum * 10 + i64::from(digit - b'0')))
    }

    fn eat(&mut self, byte: u8) -> bool {
        let found = self.bytes.get(self.at) == Some(&byte);
        self.at += usize::from(found);
        found
    }

    fn expect(&mut self, byte: u8) -> Result<(), ParseError> {
        self.eat(byte).then_some(()).ok_or(ParseError::Form)
    }

    fn done(&self) -> bool {
        self.at == self.bytes.len()
    }

    /// An optional `.` and one to nine digits, as nanoseconds.
    fn fraction(&mut self) -> Result<i64, ParseError> {
        if !self.eat(b'.') {
            return Ok(0);
        }
        let start = self.at;
        while self.bytes.get(self.at).is_some_and(u8::is_ascii_digit) {
            self.at += 1;
        }
        let width = self.at - start;
        if !(1..=9).contains(&width) {
            return Err(ParseError::Form);
        }
        let number = self.bytes[start..self.at]
            .iter()
            .fold(0, |sum, digit| sum * 10 + i64::from(digit - b'0'));
        Ok(number * 10_i64.pow(9 - width as u32))
    }
}

fn read_date(reader: &mut Reader) -> Result<i64, ParseError> {
    let year = reader.digits(4)?;
    reader.expect(b'-')?;
    let month = reader.digits(2)?;
    reader.expect(b'-')?;
    let day = reader.digits(2)?;
    date_number(year, month, day).ok_or(ParseError::Missing)
}

/// The day number of a date that exists, `None` for February 30.
pub fn date_number(year: i64, month: i64, day: i64) -> Option<i64> {
    let exists = (1..=9999).contains(&year)
        && (1..=12).contains(&month)
        && (1..=days_in_month(year, month)).contains(&day);
    exists.then(|| days_from_civil(year, month, day))
}

/// `2026-12-03`, exactly.
pub fn parse_date(text: &str) -> Result<i64, ParseError> {
    let mut reader = Reader {
        bytes: text.as_bytes(),
        at: 0,
    };
    let days = read_date(&mut reader)?;
    reader.done().then_some(days).ok_or(ParseError::Form)
}

/// `14:05`, `14:05:09` or `14:05:09.25`, as nanoseconds since midnight.
pub fn parse_time(text: &str) -> Result<i64, ParseError> {
    let mut reader = Reader {
        bytes: text.as_bytes(),
        at: 0,
    };
    let nanos = read_time(&mut reader, false)?;
    reader.done().then_some(nanos).ok_or(ParseError::Form)
}

fn read_time(reader: &mut Reader, seconds_needed: bool) -> Result<i64, ParseError> {
    let hour = reader.digits(2)?;
    reader.expect(b':')?;
    let minute = reader.digits(2)?;
    let (second, fraction) = if reader.eat(b':') {
        let second = reader.digits(2)?;
        (second, reader.fraction()?)
    } else if seconds_needed {
        return Err(ParseError::Form);
    } else {
        (0, 0)
    };
    if hour > 23 || minute > 59 || second > 59 {
        return Err(ParseError::Missing);
    }
    Ok(((hour * 60 + minute) * 60 + second) * NANOS + fraction)
}

/// An instant: a date alone, or a date, `T` or a space, a time and an
/// optional zone, `Z` or `+01:00`. Gives the seconds since year 1 in UTC
/// and the nanoseconds of the second.
pub fn parse_date_time(text: &str) -> Result<(i64, i64), ParseError> {
    let mut reader = Reader {
        bytes: text.as_bytes(),
        at: 0,
    };
    let days = read_date(&mut reader)?;
    let (mut nanos, mut offset) = (0, 0);
    if !reader.done() {
        if !reader.eat(b'T') {
            reader.expect(b' ')?;
        }
        nanos = read_time(&mut reader, true)?;
        if reader.eat(b'Z') {
        } else if let Some(&sign @ (b'+' | b'-')) = reader.bytes.get(reader.at) {
            reader.at += 1;
            let hour = reader.digits(2)?;
            reader.expect(b':')?;
            let minute = reader.digits(2)?;
            if hour > 23 || minute > 59 {
                return Err(ParseError::Missing);
            }
            offset = (hour * 60 + minute) * 60;
            if sign == b'-' {
                offset = -offset;
            }
        }
        if !reader.done() {
            return Err(ParseError::Form);
        }
    }
    let seconds = days * DAY_SECONDS + nanos / NANOS - offset;
    if !(0..=MAX_SECONDS).contains(&seconds) {
        return Err(ParseError::Missing);
    }
    Ok((seconds, nanos % NANOS))
}
