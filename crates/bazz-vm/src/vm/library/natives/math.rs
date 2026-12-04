//! The natives of `Math` and `Random` (spec chapter 15).
//!
//! `Math` is plain arithmetic on Rust's `f64` and `i64`. A function that
//! has an Int form and a Float form shares one key, as `Count()` and
//! `Count(f)` do, and tells them apart by its arguments: when every
//! argument is an Int, the Int form runs. One Float, or a Float function
//! that was given Ints, makes the whole call a Float call.
//!
//! `Random` keeps its four 64-bit state words in the first four slots of
//! its object (`s0` to `s3`, as `Int`s that hold the bits of a `u64`).

use std::sync::atomic::{AtomicU64, Ordering};

use super::{Native, NativeCall};
use crate::value::Value;
use crate::vm::display::float_text;
use crate::vm::faults;
use crate::vm::{Machine, Reply, Run};

const MATH: [&str; 22] = [
    "Abs", "Sign", "Min", "Max", "Clamp", "Floor", "Ceiling", "Truncate", "Round", "Pow", "Sqrt",
    "Exp", "Log", "Log10", "Log2", "Sin", "Cos", "Tan", "Asin", "Acos", "Atan", "Atan2",
];

pub(super) fn bind(bind: &mut dyn FnMut(String, Native)) {
    for name in MATH {
        bind(format!("Math.{name}"), math);
    }
    for name in ["new", "Next", "NextFloat"] {
        bind(format!("Random.{name}"), random);
    }
}

fn float(value: Value) -> f64 {
    match value {
        Value::Int(number) => number as f64,
        Value::Float(number) => number,
        Value::Float32(number) => number.into(),
        _ => unreachable!("the checker passes a number"),
    }
}

/// `Math.Min` and `Math.Max` of Floats: `NaN` when either is `NaN`, and
/// `-0.0` below `0.0`.
fn extreme(a: f64, b: f64, larger: bool) -> f64 {
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
    }
    if a == b {
        // Equal numbers differ only in the sign of a zero.
        return if a.is_sign_negative() == larger { b } else { a };
    }
    if (a > b) == larger {
        a
    } else {
        b
    }
}

/// `x` to the power `y` for Ints, by squaring; `None` when it overflows.
fn int_power(mut base: i64, mut exponent: i64) -> Option<i64> {
    let mut result: i64 = 1;
    while exponent > 0 {
        if exponent & 1 == 1 {
            result = result.checked_mul(base)?;
        }
        exponent >>= 1;
        if exponent > 0 {
            base = base.checked_mul(base)?;
        }
    }
    Some(result)
}

fn math(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let at = call.at;
    let args = &call.arguments;
    let all_ints = args
        .iter()
        .all(|argument| matches!(argument, Value::Int(_)));
    let x = float(args[0]);
    let value = match (call.name, all_ints) {
        ("Abs", true) => {
            let Value::Int(number) = args[0] else {
                unreachable!()
            };
            match number.checked_abs() {
                Some(number) => Value::Int(number),
                None => return machine.throw_fault(faults::overflow("Int"), at),
            }
        }
        ("Abs", _) => Value::Float(x.abs()),
        ("Sign", true) => {
            let Value::Int(number) = args[0] else {
                unreachable!()
            };
            Value::Int(number.signum())
        }
        ("Sign", _) if x.is_nan() => return machine.throw_fault(faults::nan_has_no_sign(), at),
        ("Sign", _) => Value::Int(if x == 0.0 { 0 } else { x.signum() as i64 }),
        ("Min" | "Max", true) => {
            let (Value::Int(a), Value::Int(b)) = (args[0], args[1]) else {
                unreachable!()
            };
            Value::Int(if call.name == "Min" {
                a.min(b)
            } else {
                a.max(b)
            })
        }
        ("Min" | "Max", _) => Value::Float(extreme(x, float(args[1]), call.name == "Max")),
        ("Clamp", true) => {
            let (Value::Int(number), Value::Int(low), Value::Int(high)) =
                (args[0], args[1], args[2])
            else {
                unreachable!()
            };
            if low > high {
                let fault = faults::minimum_above_maximum(&low.to_string(), &high.to_string());
                return machine.throw_fault(fault, at);
            }
            Value::Int(number.clamp(low, high))
        }
        ("Clamp", _) => {
            let (low, high) = (float(args[1]), float(args[2]));
            if low > high {
                let fault = faults::minimum_above_maximum(&float_text(low), &float_text(high));
                return machine.throw_fault(fault, at);
            }
            // A `NaN` is neither below nor above: it stays.
            Value::Float(if x < low {
                low
            } else if x > high {
                high
            } else {
                x
            })
        }
        ("Pow", true) => {
            let (Value::Int(base), Value::Int(exponent)) = (args[0], args[1]) else {
                unreachable!()
            };
            if exponent < 0 {
                return machine.throw_fault(faults::negative_exponent(exponent), at);
            }
            match int_power(base, exponent) {
                Some(power) => Value::Int(power),
                None => return machine.throw_fault(faults::overflow("Int"), at),
            }
        }
        ("Pow", _) => Value::Float(x.powf(float(args[1]))),
        ("Floor", _) => Value::Float(x.floor()),
        ("Ceiling", _) => Value::Float(x.ceil()),
        ("Truncate", _) => Value::Float(x.trunc()),
        // Half away from zero, as `Float.Round(0)`.
        ("Round", _) => Value::Float(x.round()),
        ("Sqrt", _) => Value::Float(x.sqrt()),
        ("Exp", _) => Value::Float(x.exp()),
        ("Log", _) => Value::Float(x.ln()),
        ("Log10", _) => Value::Float(x.log10()),
        ("Log2", _) => Value::Float(x.log2()),
        ("Sin", _) => Value::Float(x.sin()),
        ("Cos", _) => Value::Float(x.cos()),
        ("Tan", _) => Value::Float(x.tan()),
        ("Asin", _) => Value::Float(x.asin()),
        ("Acos", _) => Value::Float(x.acos()),
        ("Atan", _) => Value::Float(x.atan()),
        ("Atan2", _) => Value::Float(x.atan2(float(args[1]))),
        _ => unreachable!("the checker knows every member of Math"),
    };
    Ok(value.into())
}

/// One step of SplitMix64: the seeding of spec chapter 15.
fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut x = *state;
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// A seed for `new Random()`: the clock, the address of a local and a
/// counter, so two generators made in the same instant still differ.
fn system_seed() -> u64 {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let clock = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos() as u64);
    let local = 0u8;
    let address = std::ptr::addr_of!(local) as u64;
    let mut mixed = clock ^ address.rotate_left(32) ^ COUNTER.fetch_add(1, Ordering::Relaxed);
    splitmix(&mut mixed)
}

/// One draw of xoshiro256**, moving the state on.
fn draw(state: &mut [u64; 4]) -> u64 {
    let word = state[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
    let t = state[1] << 17;
    state[2] ^= state[0];
    state[3] ^= state[1];
    state[1] ^= state[2];
    state[0] ^= state[3];
    state[2] ^= t;
    state[3] = state[3].rotate_left(45);
    word
}

/// A number from `0` to `n - 1`, every one as likely: words from the top
/// of the range that would favor the small results are thrown away.
fn below(state: &mut [u64; 4], n: u64) -> u64 {
    let excess = 0u64.wrapping_sub(n) % n;
    loop {
        let word = draw(state);
        if excess == 0 || word < 0u64.wrapping_sub(excess) {
            return word % n;
        }
    }
}

fn random(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let this = call.receiver;
    if call.name == "new" {
        let seed = match call.arguments.first() {
            Some(&Value::Int(seed)) => seed as u64,
            _ => system_seed(),
        };
        let mut z = seed;
        for slot in 0..4 {
            let word = splitmix(&mut z);
            machine.set_slot(this, slot, Value::Int(word as i64));
        }
        return Ok(Value::Null.into());
    }
    let mut state = [0u64; 4];
    for (slot, word) in state.iter_mut().enumerate() {
        let Value::Int(bits) = machine.slot(this, slot) else {
            unreachable!("the state words are Ints")
        };
        *word = bits as u64;
    }
    let ints: Vec<i64> = call
        .arguments
        .iter()
        .map(|argument| match argument {
            Value::Int(number) => *number,
            _ => unreachable!("Next takes Ints"),
        })
        .collect();
    let value = match (call.name, ints.as_slice()) {
        ("NextFloat", _) => Value::Float((draw(&mut state) >> 11) as f64 * (0.5f64).powi(53)),
        (_, []) => Value::Int((draw(&mut state) >> 1) as i64),
        (_, &[max]) if max < 0 => {
            return machine.throw_fault(faults::negative_maximum(max), call.at);
        }
        (_, &[max]) => Value::Int(range(&mut state, 0, max)),
        (_, &[min, max]) if min > max => {
            let fault = faults::minimum_above_maximum(&min.to_string(), &max.to_string());
            return machine.throw_fault(fault, call.at);
        }
        (_, &[min, max]) => Value::Int(range(&mut state, min, max)),
        _ => unreachable!("Next takes up to two Ints"),
    };
    for (slot, word) in state.iter().enumerate() {
        machine.set_slot(this, slot, Value::Int(*word as i64));
    }
    Ok(value.into())
}

/// `Next(min, max)` for `min <= max`: `min` with no draw when they are
/// equal.
fn range(state: &mut [u64; 4], min: i64, max: i64) -> i64 {
    let n = (max as u64).wrapping_sub(min as u64);
    if n == 0 {
        return min;
    }
    min.wrapping_add(below(state, n) as i64)
}

#[cfg(test)]
mod tests;
