//! The natives of the time types (spec chapter 17): Duration, DateTime,
//! Date, Time, Timezone, DateTimeLocal and Stopwatch.
//!
//! The arithmetic is in `crate::time`; this file reads the slots of the
//! objects, calls it, and makes the results. The structs keep their state
//! in plain Int slots, in the order their declaration files list them
//! (`library/Bazzulto/Duration.bazz` and the others), so two of them are
//! equal when their slots are, with no code of ours:
//!
//! | Type | Slots |
//! |------|-------|
//! | `Duration` | 0: nanoseconds |
//! | `DateTime` | 0: seconds since `0001-01-01T00:00:00Z`, 1: nanosecond of the second |
//! | `Date` | 0: days since `0001-01-01` |
//! | `Time` | 0: nanoseconds since midnight |
//! | `DateTimeLocal` | 0: its DateTime, 1: its Timezone |
//! | `Timezone` | 0: a `State::Zone`, 1: where the rules came from, for `Local` |
//! | `Stopwatch` | 0: running, 1: when the run began, 2: what earlier runs added |

use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use bazz_syntax::span::Span;

use super::{Native, NativeCall};
use crate::state::State;
use crate::time::zone::{Local, Zone};
use crate::time::{
    self, ParseError, DAY_NANOS, DAY_SECONDS, MAX_DAY, MAX_SECONDS, NANOS, UNIX_DAY,
};
use crate::value::Value;
use crate::vm::faults::{self, Fault};
use crate::vm::{Machine, Reply, Run};

/// Seconds from `0001-01-01` to the Unix epoch.
const UNIX_SECONDS: i64 = UNIX_DAY * DAY_SECONDS;

pub(super) fn bind(bind: &mut dyn FnMut(String, Native)) {
    for name in [
        "Zero",
        "FromDays",
        "FromHours",
        "FromMinutes",
        "FromSeconds",
        "FromMilliseconds",
        "FromNanoseconds",
        "TotalNanoseconds",
        "TotalMilliseconds",
        "TotalSeconds",
        "TotalMinutes",
        "TotalHours",
        "TotalDays",
        "Add",
        "Subtract",
        "Negate",
        "CompareTo",
        "ToString",
    ] {
        bind(format!("Duration.{name}"), duration);
    }
    for name in [
        "new",
        "UtcNow",
        "UnixEpoch",
        "FromUnixSeconds",
        "FromUnixMilliseconds",
        "Parse",
        "IsLeapYear",
        "DaysInMonth",
        "Add",
        "AddSeconds",
        "AddMinutes",
        "AddHours",
        "AddDays",
        "AddMonths",
        "AddYears",
        "Subtract",
        "CompareTo",
        "ToUnixSeconds",
        "ToUnixMilliseconds",
        "ToLocal",
        "ToDate",
        "ToTime",
        "Format",
        "ToString",
    ] {
        bind(format!("DateTime.{name}"), date_time);
    }
    for name in [
        "new",
        "FromDayNumber",
        "Parse",
        "DayNumber",
        "AddDays",
        "AddMonths",
        "AddYears",
        "CompareTo",
        "ToString",
    ] {
        bind(format!("Date.{name}"), date);
    }
    for name in [
        "new",
        "Midnight",
        "Parse",
        "Sleep",
        "SinceMidnight",
        "Add",
        "Subtract",
        "CompareTo",
        "ToString",
    ] {
        bind(format!("Time.{name}"), time_of_day);
    }
    for name in [
        "Year",
        "Month",
        "Day",
        "DayOfWeek",
        "DayOfYear",
        "Hour",
        "Minute",
        "Second",
        "Millisecond",
        "Nanosecond",
    ] {
        for owner in ["DateTime", "Date", "Time", "DateTimeLocal"] {
            let has = match name {
                "Year" | "Month" | "Day" | "DayOfWeek" | "DayOfYear" => owner != "Time",
                _ => owner != "Date",
            };
            if has {
                bind(format!("{owner}.{name}"), civil_property);
            }
        }
    }
    for name in [
        "Utc",
        "Local",
        "FindById",
        "OffsetAt",
        "AbbreviationAt",
        "IsDaylightSavingAt",
    ] {
        bind(format!("Timezone.{name}"), timezone);
    }
    for name in [
        "new",
        "Now",
        "Utc",
        "Zone",
        "Offset",
        "Abbreviation",
        "IsDaylightSaving",
        "ToDate",
        "ToTime",
        "Format",
        "ToString",
    ] {
        bind(format!("DateTimeLocal.{name}"), local);
    }
    for name in [
        "new",
        "StartNew",
        "Start",
        "Stop",
        "Reset",
        "Restart",
        "IsRunning",
        "Elapsed",
        "ElapsedMilliseconds",
    ] {
        bind(format!("Stopwatch.{name}"), stopwatch);
    }
}

// ----- Reading and making values -----

fn int(value: Value) -> i64 {
    match value {
        Value::Int(number) => number,
        _ => unreachable!("the checker promised an Int"),
    }
}

fn reply(value: Value) -> Run<Reply> {
    Ok(value.into())
}

fn nothing() -> Run<Reply> {
    reply(Value::Null)
}

fn ordering(order: std::cmp::Ordering) -> Run<Reply> {
    reply(Value::Int(order as i64))
}

fn owner_name(machine: &Machine, call: &NativeCall) -> String {
    let owner = call.owner.expect("a member of a library class");
    machine.program.symbol(owner).name.clone()
}

pub(crate) fn make_duration(machine: &mut Machine, nanoseconds: i64) -> Value {
    machine.make_object("Duration", Vec::new(), vec![Value::Int(nanoseconds)])
}

fn make_instant(machine: &mut Machine, seconds: i64, nanosecond: i64) -> Value {
    let fields = vec![Value::Int(seconds), Value::Int(nanosecond)];
    machine.make_object("DateTime", Vec::new(), fields)
}

/// A DateTime from nanoseconds since the Unix epoch, for what the system
/// reports, such as the time a file changed. A time outside the range of a
/// DateTime is the epoch, as for a file system that keeps no times.
pub(crate) fn make_datetime(machine: &mut Machine, unix_nanos: i128) -> Value {
    let seconds = unix_nanos.div_euclid(i128::from(NANOS)) + i128::from(UNIX_SECONDS);
    let nanosecond = unix_nanos.rem_euclid(i128::from(NANOS)) as i64;
    match i64::try_from(seconds)
        .ok()
        .filter(|s| (0..=MAX_SECONDS).contains(s))
    {
        Some(seconds) => make_instant(machine, seconds, nanosecond),
        None => make_instant(machine, UNIX_SECONDS, 0),
    }
}

fn make_date(machine: &mut Machine, days: i64) -> Value {
    machine.make_object("Date", Vec::new(), vec![Value::Int(days)])
}

fn make_time(machine: &mut Machine, nanoseconds: i64) -> Value {
    machine.make_object("Time", Vec::new(), vec![Value::Int(nanoseconds)])
}

fn make_local(machine: &mut Machine, instant: Value, zone: Value) -> Value {
    machine.make_object("DateTimeLocal", Vec::new(), vec![instant, zone])
}

/// The seconds and nanosecond of a DateTime value.
fn instant(machine: &Machine, value: Value) -> (i64, i64) {
    (int(machine.slot(value, 0)), int(machine.slot(value, 1)))
}

fn unix_of(seconds: i64) -> i64 {
    seconds - UNIX_SECONDS
}

/// A value of `DayOfWeek`, by its number.
fn day_of_week(machine: &Machine, number: i64) -> Value {
    let program = machine.program;
    let namespace = program.namespace(program.library_namespace);
    let enumeration = namespace.declarations["DayOfWeek"];
    Value::Enum(machine.index.enums[&enumeration][number as usize])
}

fn throw<T>(machine: &Machine, fault: Fault, at: Span) -> Run<T> {
    machine.throw_fault(fault, at)
}

/// An instant of the range of a DateTime, or `OverflowError`.
fn checked_instant(machine: &mut Machine, total_nanos: i128, at: Span) -> Run<Value> {
    let seconds = total_nanos.div_euclid(i128::from(NANOS));
    match i64::try_from(seconds)
        .ok()
        .filter(|s| (0..=MAX_SECONDS).contains(s))
    {
        Some(seconds) => {
            let nanosecond = total_nanos.rem_euclid(i128::from(NANOS)) as i64;
            Ok(make_instant(machine, seconds, nanosecond))
        }
        None => throw(machine, faults::overflow("DateTime"), at),
    }
}

fn instant_nanos(seconds: i64, nanosecond: i64) -> i128 {
    i128::from(seconds) * i128::from(NANOS) + i128::from(nanosecond)
}

fn duration_value(machine: &Machine, value: Value) -> i64 {
    int(machine.slot(value, 0))
}

/// `ArgumentError` unless `low <= number <= high`.
fn in_range(machine: &Machine, field: &str, number: i64, low: i64, high: i64, at: Span) -> Run<()> {
    match (low..=high).contains(&number) {
        true => Ok(()),
        false => throw(machine, faults::field_range(field, number, low, high), at),
    }
}

/// The day number of a year, month and day, or `ArgumentError`.
fn checked_day(machine: &Machine, year: i64, month: i64, day: i64, at: Span) -> Run<i64> {
    in_range(machine, "year", year, 1, 9999, at)?;
    in_range(machine, "month", month, 1, 12, at)?;
    in_range(machine, "day", day, 1, time::days_in_month(year, month), at)?;
    Ok(time::days_from_civil(year, month, day))
}

/// The nanoseconds since midnight of a time of day, or `ArgumentError`.
fn checked_clock(machine: &Machine, parts: [i64; 4], at: Span) -> Run<i64> {
    let [hour, minute, second, nanosecond] = parts;
    in_range(machine, "hour", hour, 0, 23, at)?;
    in_range(machine, "minute", minute, 0, 59, at)?;
    in_range(machine, "second", second, 0, 59, at)?;
    in_range(machine, "nanosecond", nanosecond, 0, 999_999_999, at)?;
    Ok(((hour * 60 + minute) * 60 + second) * NANOS + nanosecond)
}

fn parse_fault(error: ParseError, shown: &str, ty: &str) -> Fault {
    match error {
        ParseError::Form => faults::not_parsable(shown, ty),
        ParseError::Missing => faults::conversion(shown, ty),
    }
}

/// The month arithmetic of `AddMonths` on a day number: the same day of the
/// month, kept inside the month it lands in. `None` outside years 1 to 9999.
fn add_months(days: i64, months: i128) -> Option<i64> {
    let (year, month, day) = time::civil_from_days(days);
    let total = i128::from(year) * 12 + i128::from(month - 1) + months;
    let (year, month) = (total.div_euclid(12), total.rem_euclid(12) as i64 + 1);
    let year = i64::try_from(year)
        .ok()
        .filter(|y| (1..=9999).contains(y))?;
    Some(time::days_from_civil(
        year,
        month,
        day.min(time::days_in_month(year, month)),
    ))
}

// ----- Duration -----

fn duration(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let at = call.at;
    let overflow = |machine: &Machine| throw(machine, faults::overflow("Duration"), at);
    let from = |machine: &mut Machine, number: i64, unit: i64| -> Run<Reply> {
        match number.checked_mul(unit) {
            Some(nanoseconds) => reply(make_duration(machine, nanoseconds)),
            None => overflow(machine),
        }
    };
    let this = || call.receiver;
    let own = |machine: &Machine| duration_value(machine, this());
    let other = |machine: &Machine| duration_value(machine, call.arguments[0]);
    let total = |machine: &Machine, unit: f64| reply(Value::Float(own(machine) as f64 / unit));
    match call.name {
        "Zero" => reply(make_duration(machine, 0)),
        "FromDays" => from(machine, int(call.arguments[0]), DAY_NANOS),
        "FromHours" => from(machine, int(call.arguments[0]), 3600 * NANOS),
        "FromMinutes" => from(machine, int(call.arguments[0]), 60 * NANOS),
        "FromSeconds" => from(machine, int(call.arguments[0]), NANOS),
        "FromMilliseconds" => from(machine, int(call.arguments[0]), 1_000_000),
        "FromNanoseconds" => from(machine, int(call.arguments[0]), 1),
        "TotalNanoseconds" => reply(Value::Int(own(machine))),
        "TotalMilliseconds" => total(machine, 1e6),
        "TotalSeconds" => total(machine, 1e9),
        "TotalMinutes" => total(machine, 6e10),
        "TotalHours" => total(machine, 3.6e12),
        "TotalDays" => total(machine, 8.64e13),
        "Add" | "Subtract" => {
            let (a, b) = (own(machine), other(machine));
            let result = match call.name {
                "Add" => a.checked_add(b),
                _ => a.checked_sub(b),
            };
            match result {
                Some(nanoseconds) => reply(make_duration(machine, nanoseconds)),
                None => overflow(machine),
            }
        }
        "Negate" => match own(machine).checked_neg() {
            Some(nanoseconds) => reply(make_duration(machine, nanoseconds)),
            None => overflow(machine),
        },
        "CompareTo" => ordering(own(machine).cmp(&other(machine))),
        _ => {
            let text = time::duration_text(own(machine));
            reply(machine.new_string(text))
        }
    }
}

// ----- DateTime -----

fn date_time(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let at = call.at;
    let args = &call.arguments;
    let this = call.receiver;
    match call.name {
        "new" => {
            let (days, nanos) = match args.len() {
                2 => (int(machine.slot(args[0], 0)), int(machine.slot(args[1], 0))),
                3 => (
                    checked_day(machine, int(args[0]), int(args[1]), int(args[2]), at)?,
                    0,
                ),
                _ => {
                    let day = checked_day(machine, int(args[0]), int(args[1]), int(args[2]), at)?;
                    let clock = [int(args[3]), int(args[4]), int(args[5]), 0];
                    (day, checked_clock(machine, clock, at)?)
                }
            };
            let seconds = days * DAY_SECONDS + nanos / NANOS;
            machine.set_slot(this, 0, Value::Int(seconds));
            machine.set_slot(this, 1, Value::Int(nanos % NANOS));
            nothing()
        }
        "UtcNow" => {
            let since = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default();
            reply(make_datetime(machine, since.as_nanos() as i128))
        }
        "UnixEpoch" => reply(make_instant(machine, UNIX_SECONDS, 0)),
        "FromUnixSeconds" | "FromUnixMilliseconds" => {
            let number = int(args[0]);
            let (seconds, nanosecond) = match call.name {
                "FromUnixSeconds" => (i128::from(number), 0),
                _ => (
                    i128::from(number).div_euclid(1000),
                    i128::from(number).rem_euclid(1000) as i64 * 1_000_000,
                ),
            };
            let seconds = seconds + i128::from(UNIX_SECONDS);
            match i64::try_from(seconds)
                .ok()
                .filter(|s| (0..=MAX_SECONDS).contains(s))
            {
                Some(seconds) => reply(make_instant(machine, seconds, nanosecond)),
                None => throw(
                    machine,
                    faults::conversion(&number.to_string(), "DateTime"),
                    at,
                ),
            }
        }
        "Parse" => {
            let text = machine.string(args[0]).to_string();
            match time::parse_date_time(&text) {
                Ok((seconds, nanosecond)) => reply(make_instant(machine, seconds, nanosecond)),
                Err(error) => {
                    let shown = machine.show(args[0], at)?;
                    throw(machine, parse_fault(error, &shown, "DateTime"), at)
                }
            }
        }
        "IsLeapYear" => {
            in_range(machine, "year", int(args[0]), 1, 9999, at)?;
            reply(Value::Bool(time::is_leap(int(args[0]))))
        }
        "DaysInMonth" => {
            in_range(machine, "year", int(args[0]), 1, 9999, at)?;
            in_range(machine, "month", int(args[1]), 1, 12, at)?;
            reply(Value::Int(time::days_in_month(int(args[0]), int(args[1]))))
        }
        "Add" | "AddSeconds" | "AddMinutes" | "AddHours" | "AddDays" => {
            let (seconds, nanosecond) = instant(machine, this);
            let delta = match call.name {
                "Add" => i128::from(duration_value(machine, args[0])),
                "AddSeconds" => i128::from(int(args[0])) * i128::from(NANOS),
                "AddMinutes" => i128::from(int(args[0])) * 60 * i128::from(NANOS),
                "AddHours" => i128::from(int(args[0])) * 3600 * i128::from(NANOS),
                _ => i128::from(int(args[0])) * i128::from(DAY_NANOS),
            };
            let total = instant_nanos(seconds, nanosecond) + delta;
            checked_instant(machine, total, at).map(Reply::from)
        }
        "AddMonths" | "AddYears" => {
            let (seconds, nanosecond) = instant(machine, this);
            let count = i128::from(int(args[0]));
            let months = if call.name == "AddYears" {
                count * 12
            } else {
                count
            };
            let (days, of_day) = (
                seconds.div_euclid(DAY_SECONDS),
                seconds.rem_euclid(DAY_SECONDS),
            );
            match add_months(days, months) {
                Some(days) => reply(make_instant(
                    machine,
                    days * DAY_SECONDS + of_day,
                    nanosecond,
                )),
                None => throw(machine, faults::overflow("DateTime"), at),
            }
        }
        "Subtract" => {
            let (seconds, nanosecond) = instant(machine, this);
            let own = instant_nanos(seconds, nanosecond);
            let argument_class = machine.class_of(args[0]).expect("a struct");
            if machine.program.symbol(argument_class).name == "Duration" {
                let total = own - i128::from(duration_value(machine, args[0]));
                return checked_instant(machine, total, at).map(Reply::from);
            }
            let (s, n) = instant(machine, args[0]);
            match i64::try_from(own - instant_nanos(s, n)) {
                Ok(nanoseconds) => reply(make_duration(machine, nanoseconds)),
                Err(_) => throw(machine, faults::overflow("Duration"), at),
            }
        }
        "CompareTo" => ordering(instant(machine, this).cmp(&instant(machine, args[0]))),
        "ToUnixSeconds" => reply(Value::Int(unix_of(instant(machine, this).0))),
        "ToUnixMilliseconds" => {
            let (seconds, nanosecond) = instant(machine, this);
            reply(Value::Int(unix_of(seconds) * 1000 + nanosecond / 1_000_000))
        }
        "ToLocal" => {
            let zone = match args.first() {
                Some(&zone) => zone,
                None => local_zone(machine),
            };
            reply(make_local(machine, this, zone))
        }
        "ToDate" => {
            let days = instant(machine, this).0.div_euclid(DAY_SECONDS);
            reply(make_date(machine, days))
        }
        "ToTime" => {
            let (seconds, nanosecond) = instant(machine, this);
            let of_day = seconds.rem_euclid(DAY_SECONDS) * NANOS + nanosecond;
            reply(make_time(machine, of_day))
        }
        "Format" => {
            let (seconds, nanosecond) = instant(machine, this);
            let (days, nanos_of_day) = time::split_seconds(seconds, nanosecond);
            let moment = time::Moment {
                days,
                nanos_of_day,
                abbreviation: "UTC",
                offset_seconds: 0,
            };
            format_with(machine, args[0], &moment, at)
        }
        _ => {
            let (seconds, nanosecond) = instant(machine, this);
            let (days, nanos_of_day) = time::split_seconds(seconds, nanosecond);
            let text = format!(
                "{}T{}Z",
                time::date_text(days),
                time::clock_text(nanos_of_day)
            );
            reply(machine.new_string(text))
        }
    }
}

fn format_with(
    machine: &mut Machine,
    pattern: Value,
    moment: &time::Moment,
    at: Span,
) -> Run<Reply> {
    let pattern = machine.string(pattern).to_string();
    match time::format_pattern(&pattern, moment) {
        Ok(text) => reply(machine.new_string(text)),
        Err(time::PatternError::Unknown(c)) => throw(machine, faults::not_a_directive(c), at),
        Err(time::PatternError::Ends) => throw(machine, faults::pattern_ends_with_percent(), at),
    }
}

// ----- Date -----

fn date(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let at = call.at;
    let args = &call.arguments;
    let this = call.receiver;
    match call.name {
        "new" => {
            let days = checked_day(machine, int(args[0]), int(args[1]), int(args[2]), at)?;
            machine.set_slot(this, 0, Value::Int(days));
            nothing()
        }
        "FromDayNumber" => {
            let number = int(args[0]);
            match (0..=MAX_DAY).contains(&number) {
                true => reply(make_date(machine, number)),
                false => throw(machine, faults::conversion(&number.to_string(), "Date"), at),
            }
        }
        "Parse" => {
            let text = machine.string(args[0]).to_string();
            match time::parse_date(&text) {
                Ok(days) => reply(make_date(machine, days)),
                Err(error) => {
                    let shown = machine.show(args[0], at)?;
                    throw(machine, parse_fault(error, &shown, "Date"), at)
                }
            }
        }
        "DayNumber" => reply(machine.slot(this, 0)),
        "AddDays" | "AddMonths" | "AddYears" => {
            let days = int(machine.slot(this, 0));
            let count = i128::from(int(args[0]));
            let moved = match call.name {
                "AddDays" => Some(i128::from(days) + count)
                    .filter(|d| (0..=i128::from(MAX_DAY)).contains(d))
                    .map(|d| d as i64),
                "AddMonths" => add_months(days, count),
                _ => add_months(days, count * 12),
            };
            match moved {
                Some(days) => reply(make_date(machine, days)),
                None => throw(machine, faults::overflow("Date"), at),
            }
        }
        "CompareTo" => ordering(int(machine.slot(this, 0)).cmp(&int(machine.slot(args[0], 0)))),
        _ => {
            let text = time::date_text(int(machine.slot(this, 0)));
            reply(machine.new_string(text))
        }
    }
}

// ----- Time -----

fn time_of_day(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let at = call.at;
    let args = &call.arguments;
    let this = call.receiver;
    let own = |machine: &Machine| int(machine.slot(this, 0));
    match call.name {
        "new" => {
            let nanosecond = args.get(3).map_or(0, |&n| int(n));
            let clock = [int(args[0]), int(args[1]), int(args[2]), nanosecond];
            let nanos = checked_clock(machine, clock, at)?;
            machine.set_slot(this, 0, Value::Int(nanos));
            nothing()
        }
        "Midnight" => reply(make_time(machine, 0)),
        "Parse" => {
            let text = machine.string(args[0]).to_string();
            match time::parse_time(&text) {
                Ok(nanos) => reply(make_time(machine, nanos)),
                Err(error) => {
                    let shown = machine.show(args[0], at)?;
                    throw(machine, parse_fault(error, &shown, "Time"), at)
                }
            }
        }
        "Sleep" => {
            let nanoseconds = duration_value(machine, args[0]);
            if nanoseconds < 0 {
                let shown = time::duration_text(nanoseconds);
                return throw(machine, faults::negative_duration(&shown), at);
            }
            // What the program printed shows before it waits.
            let _ = machine.out.flush();
            // A Ctrl-C ends the process by the default action of the signal,
            // so the sleep needs no way out of its own.
            std::thread::sleep(std::time::Duration::from_nanos(nanoseconds as u64));
            nothing()
        }
        "SinceMidnight" => {
            let nanos = own(machine);
            reply(make_duration(machine, nanos))
        }
        "Add" => {
            let sum = i128::from(own(machine)) + i128::from(duration_value(machine, args[0]));
            let wrapped = sum.rem_euclid(i128::from(DAY_NANOS)) as i64;
            reply(make_time(machine, wrapped))
        }
        "Subtract" => {
            let difference = own(machine) - int(machine.slot(args[0], 0));
            reply(make_duration(machine, difference))
        }
        "CompareTo" => ordering(own(machine).cmp(&int(machine.slot(args[0], 0)))),
        _ => {
            let text = time::clock_text(own(machine));
            reply(machine.new_string(text))
        }
    }
}

// ----- The calendar and the clock of an instant -----

/// The day number and the nanoseconds of the day a value shows: in UTC for a
/// DateTime, in its place for a DateTimeLocal.
fn civil(machine: &Machine, owner: &str, value: Value) -> (i64, i64) {
    match owner {
        "Date" => (int(machine.slot(value, 0)), 0),
        "Time" => (0, int(machine.slot(value, 0))),
        "DateTime" => {
            let (seconds, nanosecond) = instant(machine, value);
            time::split_seconds(seconds, nanosecond)
        }
        _ => {
            let (seconds, nanosecond) = instant(machine, machine.slot(value, 0));
            let offset = zone_at(machine, machine.slot(value, 1), seconds).offset;
            time::split_seconds(seconds + offset, nanosecond)
        }
    }
}

fn civil_property(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let owner = owner_name(machine, &call);
    let (days, nanos) = civil(machine, &owner, call.receiver);
    let (year, month, day) = time::civil_from_days(days);
    let value = match call.name {
        "Year" => year,
        "Month" => month,
        "Day" => day,
        "DayOfWeek" => return reply(day_of_week(machine, time::day_of_week(days))),
        "DayOfYear" => time::day_of_year(days),
        "Hour" => nanos / (3600 * NANOS),
        "Minute" => nanos / (60 * NANOS) % 60,
        "Second" => nanos / NANOS % 60,
        "Millisecond" => nanos % NANOS / 1_000_000,
        _ => nanos % NANOS,
    };
    reply(Value::Int(value))
}

// ----- Timezone -----

const ZONE_FOLDERS: [&str; 2] = ["/system/share/zoneinfo", "/usr/share/zoneinfo"];

/// The zone named by `id`: `UTC`, a file of the IANA database, or a POSIX
/// rule. `None` when it is none of them.
fn find_zone(id: &str) -> Option<Zone> {
    if id == "UTC" {
        return Some(Zone::utc());
    }
    let safe = !id.is_empty() && !id.starts_with('/') && !id.contains("..") && !id.contains('\0');
    if safe {
        for folder in ZONE_FOLDERS {
            if let Some(zone) = std::fs::read(format!("{folder}/{id}"))
                .ok()
                .and_then(|bytes| Zone::from_tzif(&bytes))
            {
                return Some(zone);
            }
        }
    }
    Zone::from_posix(id)
}

/// The zone of the machine, and what it was found from: the flow of spec
/// chapter 17, "The local time zone".
fn find_local() -> (String, Zone) {
    let value = std::env::var("TZ").ok();
    let key = match &value {
        Some(value) => format!("TZ={value}"),
        None => "no TZ".to_string(),
    };
    if let Some(value) = value {
        let value = value.strip_prefix(':').unwrap_or(&value);
        if matches!(value, "" | "UTC" | "UTC0") {
            return (key, Zone::utc());
        }
        if let Some(zone) = find_zone(value) {
            return (key, zone);
        }
    }
    let zone = std::fs::read("/etc/localtime")
        .ok()
        .and_then(|bytes| Zone::from_tzif(&bytes))
        .unwrap_or_else(Zone::utc);
    (key, zone)
}

fn make_zone(machine: &mut Machine, zone: Zone, source: &str) -> Value {
    let name = machine.new_string(source.to_string());
    let object = machine.make_object("Timezone", Vec::new(), vec![Value::Unset, name]);
    machine.new_state(object, 0, State::Zone(zone));
    object
}

/// The object `property` of Timezone gives, made once and kept, so reading
/// it twice gives the same object (two Timezones are equal only when they
/// are the same object).
fn cached(machine: &mut Machine, property: &str) -> Option<Value> {
    let class = machine.library_class("Timezone");
    let member = machine.find_member(class, property)?;
    machine.statics.get(&member).copied()
}

fn keep(machine: &mut Machine, property: &str, value: Value) {
    let class = machine.library_class("Timezone");
    let member = machine.find_member(class, property).expect("a property");
    machine.statics.insert(member, value);
}

fn utc_zone(machine: &mut Machine) -> Value {
    if let Some(zone) = cached(machine, "Utc") {
        return zone;
    }
    let zone = make_zone(machine, Zone::utc(), "UTC");
    keep(machine, "Utc", zone);
    zone
}

fn local_zone(machine: &mut Machine) -> Value {
    let (key, zone) = find_local();
    if let Some(known) = cached(machine, "Local") {
        let source = machine.slot(known, 1);
        if machine.string(source) == key {
            return known;
        }
    }
    let object = make_zone(machine, zone, &key);
    keep(machine, "Local", object);
    object
}

fn zone_of<'m>(machine: &'m Machine, zone: Value) -> &'m Zone {
    match machine.state(zone, 0) {
        State::Zone(zone) => zone,
        _ => unreachable!("a Timezone keeps a Zone"),
    }
}

/// What a Timezone's clocks do at `seconds` since year 1 in UTC.
fn zone_at(machine: &Machine, zone: Value, seconds: i64) -> Local {
    zone_of(machine, zone).at(unix_of(seconds))
}

fn timezone(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let at = call.at;
    match call.name {
        "Utc" => reply(utc_zone(machine)),
        "Local" => reply(local_zone(machine)),
        "FindById" => {
            let id = machine.string(call.arguments[0]).to_string();
            if id == "UTC" {
                return reply(utc_zone(machine));
            }
            match find_zone(&id) {
                Some(zone) => reply(make_zone(machine, zone, &id)),
                None => {
                    let shown = machine.show(call.arguments[0], at)?;
                    throw(machine, faults::no_time_zone(&shown), at)
                }
            }
        }
        name => {
            let (seconds, _) = instant(machine, call.arguments[0]);
            let local = zone_at(machine, call.receiver, seconds);
            match name {
                "OffsetAt" => reply(make_duration(machine, local.offset * NANOS)),
                "AbbreviationAt" => reply(machine.new_string(local.abbreviation)),
                _ => reply(Value::Bool(local.daylight_saving)),
            }
        }
    }
}

// ----- DateTimeLocal -----

fn local(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let at = call.at;
    let args = &call.arguments;
    let this = call.receiver;
    match call.name {
        "new" => {
            let days = int(machine.slot(args[0], 0));
            let nanos = int(machine.slot(args[1], 0));
            let wall = days * DAY_SECONDS + nanos / NANOS;
            let utc = zone_of(machine, args[2]).local_to_utc(unix_of(wall)) + UNIX_SECONDS;
            if !(0..=MAX_SECONDS).contains(&utc) {
                return throw(machine, faults::overflow("DateTime"), at);
            }
            let instant = make_instant(machine, utc, nanos % NANOS);
            machine.set_slot(this, 0, instant);
            machine.set_slot(this, 1, args[2]);
            nothing()
        }
        "Now" => {
            let since = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default();
            let now = make_datetime(machine, since.as_nanos() as i128);
            let zone = local_zone(machine);
            reply(make_local(machine, now, zone))
        }
        "Utc" => reply(machine.slot(this, 0)),
        "Zone" => reply(machine.slot(this, 1)),
        "ToDate" | "ToTime" | "Format" | "ToString" => {
            let (days, nanos_of_day) = civil(machine, "DateTimeLocal", this);
            let (seconds, _) = instant(machine, machine.slot(this, 0));
            let here = zone_at(machine, machine.slot(this, 1), seconds);
            match call.name {
                "ToDate" => reply(make_date(machine, days)),
                "ToTime" => reply(make_time(machine, nanos_of_day)),
                "Format" => {
                    let moment = time::Moment {
                        days,
                        nanos_of_day,
                        abbreviation: &here.abbreviation,
                        offset_seconds: here.offset,
                    };
                    format_with(machine, args[0], &moment, at)
                }
                _ => {
                    let text = format!(
                        "{}T{}{}",
                        time::date_text(days),
                        time::clock_text(nanos_of_day),
                        time::offset_text(here.offset, false)
                    );
                    reply(machine.new_string(text))
                }
            }
        }
        name => {
            let (seconds, _) = instant(machine, machine.slot(this, 0));
            let here = zone_at(machine, machine.slot(this, 1), seconds);
            match name {
                "Offset" => reply(make_duration(machine, here.offset * NANOS)),
                "Abbreviation" => reply(machine.new_string(here.abbreviation)),
                _ => reply(Value::Bool(here.daylight_saving)),
            }
        }
    }
}

// ----- Stopwatch -----

/// Nanoseconds on the monotonic clock since the first time anything asked.
fn monotonic_now() -> i64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_nanos() as i64
}

fn stopwatch(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let this = call.receiver;
    let running = |machine: &Machine| matches!(machine.slot(this, 0), Value::Bool(true));
    let elapsed = |machine: &Machine| {
        let total = int(machine.slot(this, 2));
        match running(machine) {
            true => total + monotonic_now() - int(machine.slot(this, 1)),
            false => total,
        }
    };
    let start = |machine: &mut Machine| {
        if !running(machine) {
            machine.set_slot(this, 0, Value::Bool(true));
            machine.set_slot(this, 1, Value::Int(monotonic_now()));
        }
    };
    let stop = |machine: &mut Machine| {
        let total = elapsed(machine);
        machine.set_slot(this, 0, Value::Bool(false));
        machine.set_slot(this, 2, Value::Int(total));
    };
    match call.name {
        "new" => {
            for (slot, value) in [Value::Bool(false), Value::Int(0), Value::Int(0)]
                .into_iter()
                .enumerate()
            {
                machine.set_slot(this, slot, value);
            }
            nothing()
        }
        "StartNew" => {
            let fields = vec![
                Value::Bool(true),
                Value::Int(monotonic_now()),
                Value::Int(0),
            ];
            reply(machine.make_object("Stopwatch", Vec::new(), fields))
        }
        "Start" => {
            start(machine);
            nothing()
        }
        "Stop" => {
            stop(machine);
            nothing()
        }
        "Reset" => {
            machine.set_slot(this, 0, Value::Bool(false));
            machine.set_slot(this, 2, Value::Int(0));
            nothing()
        }
        "Restart" => {
            machine.set_slot(this, 0, Value::Bool(false));
            machine.set_slot(this, 2, Value::Int(0));
            start(machine);
            nothing()
        }
        "IsRunning" => reply(Value::Bool(running(machine))),
        "Elapsed" => {
            let nanoseconds = elapsed(machine);
            reply(make_duration(machine, nanoseconds))
        }
        _ => reply(Value::Int(elapsed(machine) / 1_000_000)),
    }
}

#[cfg(test)]
mod tests;
