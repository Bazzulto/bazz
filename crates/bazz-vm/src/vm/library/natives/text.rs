//! The natives of `Bazzulto.Text` (spec chapter 18): `StringBuilder`,
//! and `Regex` with `Match`.
//!
//! A StringBuilder keeps its characters in slot 0 of its object, as a
//! `State::Text`. A Regex keeps its program in slot 0, as a `State::Regex`,
//! and its pattern in slot 1; a Match holds its value, its index and its
//! groups in slots 0 to 2. The engine itself is in `crate::regex`.

use std::sync::Arc;

use bazz_check::types::Type;

use super::{Native, NativeCall};
use crate::object::Object;
use crate::regex::{self, Captures, Regex};
use crate::state::State;
use crate::value::Value;
use crate::vm::faults;
use crate::vm::{Machine, Reply, Run};

pub(super) fn bind(bind: &mut dyn FnMut(String, Native)) {
    for name in [
        "new",
        "Length",
        "this",
        "Append",
        "AppendLine",
        "Insert",
        "Remove",
        "Clear",
        "ToString",
    ] {
        bind(format!("StringBuilder.{name}"), string_builder);
    }
    for name in [
        "new", "Pattern", "IsMatch", "Match", "Matches", "Replace", "Split", "Escape",
    ] {
        bind(format!("Regex.{name}"), regex_member);
    }
    for name in ["Value", "Index", "Length", "Groups", "ToString"] {
        bind(format!("Match.{name}"), match_member);
    }
}

fn text_mut<'m>(machine: &'m mut Machine<'_>, builder: Value) -> &'m mut String {
    match machine.state_mut(builder, 0) {
        State::Text(text) => text,
        _ => unreachable!("a StringBuilder keeps Text"),
    }
}

/// The byte position of the character at `index`, or of the end when
/// `index` is the number of characters.
fn byte_of(text: &str, index: usize) -> usize {
    text.char_indices()
        .nth(index)
        .map_or(text.len(), |(byte, _)| byte)
}

/// Adds `piece` to the text of the builder, as a String does: memory that
/// cannot be had is a fatal error, not a crash.
fn push(machine: &mut Machine, builder: Value, piece: &str) {
    let mut text = std::mem::take(text_mut(machine, builder));
    machine.push_text(&mut text, piece);
    *text_mut(machine, builder) = text;
}

fn string_builder(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let this = call.receiver;
    let at = call.at;
    let arguments = &call.arguments;
    let value = match (call.name, arguments.len()) {
        ("new", count) => {
            let start = match count {
                0 => String::new(),
                _ => machine.copy_text(machine.string(arguments[0])),
            };
            machine.new_state(this, 0, State::Text(start));
            Value::Null
        }
        ("Length", _) => Value::Int(text_mut(machine, this).chars().count() as i64),
        ("ToString", _) => {
            let current = text_mut(machine, this).clone();
            let copy = machine.copy_text(&current);
            machine.new_string(copy)
        }
        ("this", count) => {
            let Value::Int(index) = arguments[0] else {
                unreachable!("an indexer of a StringBuilder takes an Int")
            };
            let length = text_mut(machine, this).chars().count();
            let Some(position) = usize::try_from(index).ok().filter(|&p| p < length) else {
                return machine.throw_fault(faults::builder_index(index, length), at);
            };
            if count == 1 {
                let character = text_mut(machine, this).chars().nth(position);
                Value::Char(character.expect("a character"))
            } else {
                let Value::Char(replacement) = arguments[1] else {
                    unreachable!("an indexer of a StringBuilder sets a Char")
                };
                let text = text_mut(machine, this);
                let start = byte_of(text, position);
                let old = text[start..].chars().next().expect("a character");
                text.replace_range(start..start + old.len_utf8(), &replacement.to_string());
                Value::Null
            }
        }
        ("Append", _) => {
            let piece = machine.text_of(arguments[0], at)?;
            push(machine, this, &piece);
            this
        }
        ("AppendLine", count) => {
            let mut piece = match count {
                0 => String::new(),
                _ => machine.text_of(arguments[0], at)?,
            };
            piece.push('\n');
            push(machine, this, &piece);
            this
        }
        ("Insert", _) => {
            let Value::Int(index) = arguments[0] else {
                unreachable!("Insert takes an Int")
            };
            let length = text_mut(machine, this).chars().count();
            let Some(position) = usize::try_from(index).ok().filter(|&p| p <= length) else {
                return machine.throw_fault(faults::builder_index(index, length), at);
            };
            let piece = machine.text_of(arguments[1], at)?;
            let mut text = std::mem::take(text_mut(machine, this));
            let byte = byte_of(&text, position);
            let mut tail = text.split_off(byte);
            machine.push_text(&mut text, &piece);
            machine.push_text(&mut text, &tail);
            tail.clear();
            *text_mut(machine, this) = text;
            this
        }
        ("Remove", _) => {
            let (Value::Int(start), Value::Int(count)) = (arguments[0], arguments[1]) else {
                unreachable!("Remove takes two Ints")
            };
            if count < 0 {
                return machine.throw_fault(faults::negative_count(count), at);
            }
            let length = text_mut(machine, this).chars().count();
            let end = start.saturating_add(count);
            if start < 0 || end > length as i64 {
                return machine.throw_fault(faults::builder_range(start, end, length), at);
            }
            let text = text_mut(machine, this);
            let from = byte_of(text, start as usize);
            let to = byte_of(text, end as usize);
            text.replace_range(from..to, "");
            this
        }
        _ => {
            text_mut(machine, this).clear();
            this
        }
    };
    Ok(value.into())
}

/// `new Regex(pattern)` throws a `FormatError` when the pattern is not
/// one: `"(a" is not a Regex: a ( is not closed`.
fn regex_member(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let at = call.at;
    let arguments = &call.arguments;
    if call.name == "Escape" {
        let escaped = regex::escape(machine.string(arguments[0]));
        return Ok(machine.new_string(escaped).into());
    }
    let this = call.receiver;
    if call.name == "new" {
        let pattern = machine.string(arguments[0]).to_string();
        let ignore_case = matches!(arguments.get(1), Some(Value::Bool(true)));
        return match Regex::new(&pattern, ignore_case) {
            Ok(engine) => {
                machine.new_state(this, 0, State::Regex(engine));
                machine.set_slot(this, 1, arguments[0]);
                Ok(Value::Null.into())
            }
            Err(reason) => {
                let shown = machine.show(arguments[0], at)?;
                machine.throw_fault(faults::not_a_regex(&shown, &reason), at)
            }
        };
    }
    if call.name == "Pattern" {
        return Ok(machine.slot(this, 1).into());
    }
    let engine = match machine.state(this, 0) {
        State::Regex(engine) => Arc::clone(engine),
        _ => unreachable!("a Regex keeps its program"),
    };
    let text = machine.string(arguments[0]).to_string();
    let chars: Vec<char> = text.chars().collect();
    let value = match call.name {
        "IsMatch" => Value::Bool(engine.find(&chars, 0).is_some()),
        "Match" => match engine.find(&chars, 0) {
            Some(found) => make_match(machine, &chars, &found),
            None => Value::Null,
        },
        "Matches" => {
            let mut items = Vec::new();
            for found in engine.find_all(&chars) {
                machine.grow_items(&mut items, 1);
                items.push(make_match(machine, &chars, &found));
            }
            let class = machine.library_class("Match");
            let element = machine.types.borrow_mut().intern(Type::Class {
                symbol: class,
                arguments: Vec::new(),
            });
            machine.make_list(element, items)
        }
        "Replace" => {
            let mut out = String::new();
            let mut done = 0;
            for found in engine.find_all(&chars) {
                let (start, end) = found[0].expect("the whole match");
                push_chars(machine, &mut out, &chars[done..start]);
                let replacement = match machine.heap_string(arguments[1]) {
                    Some(template) => expand(&template, &chars, &found),
                    None => {
                        let object = make_match(machine, &chars, &found);
                        let reply = machine.value_reply(arguments[1], vec![object])?;
                        let given = machine.wait(reply)?;
                        machine.string(given).to_string()
                    }
                };
                machine.push_text(&mut out, &replacement);
                done = end;
            }
            push_chars(machine, &mut out, &chars[done..]);
            machine.new_string(out)
        }
        _ => {
            let mut pieces = Vec::new();
            let mut done = 0;
            for found in engine.find_all(&chars) {
                let (start, end) = found[0].expect("the whole match");
                pieces.push(chars[done..start].iter().collect::<String>());
                done = end;
            }
            pieces.push(chars[done..].iter().collect::<String>());
            machine.make_strings(pieces)
        }
    };
    Ok(value.into())
}

fn push_chars(machine: &Machine, out: &mut String, chars: &[char]) {
    let piece: String = chars.iter().collect();
    machine.push_text(out, &piece);
}

/// `$0` to `$9` and `$$` in a replacement.
fn expand(template: &str, chars: &[char], found: &Captures) -> String {
    let mut out = String::new();
    let mut each = template.chars().peekable();
    while let Some(c) = each.next() {
        match (c, each.peek().copied()) {
            ('$', Some('$')) => {
                each.next();
                out.push('$');
            }
            ('$', Some(digit)) if digit.is_ascii_digit() => {
                each.next();
                let group = digit as usize - '0' as usize;
                if let Some(Some((start, end))) = found.get(group) {
                    out.extend(&chars[*start..*end]);
                }
            }
            _ => out.push(c),
        }
    }
    out
}

fn make_match(machine: &mut Machine, chars: &[char], found: &Captures) -> Value {
    let text_of = |(start, end): (usize, usize)| chars[start..end].iter().collect::<String>();
    let (start, end) = found[0].expect("the whole match");
    let value = machine.new_string(text_of((start, end)));
    let mut groups = Vec::new();
    for group in found {
        groups.push(match group {
            Some(span) => machine.new_string(text_of(*span)),
            None => Value::Null,
        });
    }
    let string = machine.common.strings;
    let element = match machine.type_of(string) {
        Type::List(element) => element,
        _ => unreachable!("strings is a List of Strings"),
    };
    let nullable = machine.types.borrow_mut().intern(Type::Nullable(element));
    let groups = machine.make_list(nullable, groups);
    machine.make_object(
        "Match",
        Vec::new(),
        vec![value, Value::Int(start as i64), groups],
    )
}

fn match_member(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let this = call.receiver;
    let value = match call.name {
        "Value" | "ToString" => machine.slot(this, 0),
        "Index" => machine.slot(this, 1),
        "Length" => {
            let length = machine.string(machine.slot(this, 0)).chars().count();
            Value::Int(length as i64)
        }
        _ => {
            // A new List each time, so changing it changes nothing here.
            let items = machine.list_items(machine.slot(this, 2));
            let ty = machine.dynamic_type(machine.slot(this, 2));
            machine.allocate(Object::List { ty, items })
        }
    };
    Ok(value.into())
}
