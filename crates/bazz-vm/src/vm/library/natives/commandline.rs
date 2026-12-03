//! The natives of `Bazzulto.CommandLine` (spec chapter 27).
//!
//! A `Command` keeps its definitions in slot 0 as a `State::Command`, a
//! `ParseResult` keeps a copy of them with what was found as a
//! `State::Parsed`. The rules are in `cmdline.rs`; this file only moves
//! Strings and Lists across.

use std::io::Write;

use bazz_check::types::Type;
use bazz_syntax::span::Span;

use super::{Native, NativeCall};
use crate::cmdline::{Ask, Outcome, Spec};
use crate::state::State;
use crate::value::Value;
use crate::vm::faults;
use crate::vm::numbers::parse;
use crate::vm::{Exit, Machine, Reply, Run};

pub(super) fn bind(bind: &mut dyn FnMut(String, Native)) {
    for name in [
        "new",
        "Version",
        "AddFlag",
        "AddOption",
        "AddRepeatableOption",
        "AddPositional",
        "AddVariadic",
        "Help",
        "Parse",
        "ParseOrExit",
    ] {
        bind(format!("Command.{name}"), command);
    }
    for name in [
        "HasError",
        "ErrorMessage",
        "HelpRequested",
        "VersionRequested",
        "GetFlag",
        "GetValue",
        "GetValues",
        "GetPositional",
        "Positionals",
        "GetInt",
        "GetFloat",
        "GetBool",
    ] {
        bind(format!("ParseResult.{name}"), result);
    }
}

fn text(machine: &Machine, value: Value) -> String {
    machine.string(value).to_string()
}

/// A String, or `None` for `null`.
fn maybe(machine: &Machine, value: Value) -> Option<String> {
    (!matches!(value, Value::Null)).then(|| text(machine, value))
}

fn spec<'m>(machine: &'m mut Machine<'_>, object: Value) -> &'m mut Spec {
    match machine.state_mut(object, 0) {
        State::Command(spec) => spec,
        _ => unreachable!("a Command keeps a Spec"),
    }
}

fn definition(machine: &mut Machine, outcome: Result<(), String>, at: Span) -> Run<()> {
    match outcome {
        Ok(()) => Ok(()),
        Err(message) => machine.throw_fault(faults::argument(message), at),
    }
}

fn command(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let (this, at) = (call.receiver, call.at);
    let arguments = &call.arguments;
    let string = |machine: &Machine, at: usize| text(machine, arguments[at]);
    let value = match call.name {
        "new" => {
            let made = Spec::new(string(machine, 0), string(machine, 1));
            machine.new_state(this, 0, State::Command(made));
            Value::Null
        }
        "Version" => match arguments.first() {
            None => match spec(machine, this).version.clone() {
                Some(version) => machine.new_string(version),
                None => Value::Null,
            },
            Some(&version) => {
                let version = maybe(machine, version);
                spec(machine, this).version = version;
                Value::Null
            }
        },
        "AddFlag" | "AddOption" | "AddRepeatableOption" => {
            let (name, short) = (string(machine, 0), maybe(machine, arguments[1]));
            let description = string(machine, 2);
            let outcome = match call.name {
                "AddFlag" => spec(machine, this).add_flag(&name, short.as_deref(), &description),
                name_of => {
                    let default = arguments.get(3).and_then(|&v| maybe(machine, v));
                    let repeatable = name_of == "AddRepeatableOption";
                    spec(machine, this).add_option(
                        &name,
                        short.as_deref(),
                        &description,
                        default,
                        repeatable,
                    )
                }
            };
            definition(machine, outcome, at)?;
            this
        }
        "AddPositional" | "AddVariadic" => {
            let (name, description) = (string(machine, 0), string(machine, 1));
            let outcome = match arguments.get(2) {
                Some(&Value::Bool(required)) => {
                    spec(machine, this).add_positional(&name, &description, required)
                }
                _ => spec(machine, this).add_variadic(&name, &description),
            };
            definition(machine, outcome, at)?;
            this
        }
        "Help" => {
            let width = match arguments.first() {
                Some(&Value::Int(width)) if width < 40 => {
                    let message = format!("the width {width} is below 40");
                    return machine.throw_fault(faults::argument(message), at);
                }
                Some(&Value::Int(width)) => width.min(10_000) as usize,
                _ => 80,
            };
            let help = spec(machine, this).help(width);
            machine.new_string(help)
        }
        _ => {
            let words: Vec<String> = machine
                .list_items(arguments[0])
                .into_iter()
                .map(|word| text(machine, word))
                .collect();
            let made = spec(machine, this).clone();
            let found = made.parse(&words);
            if call.name == "ParseOrExit" {
                finish(machine, &made, &found);
            }
            let object = machine.make_object("ParseResult", Vec::new(), vec![Value::Null]);
            machine.new_state(object, 0, State::Parsed(Box::new((made, found))));
            object
        }
    };
    Ok(value.into())
}

/// What `ParseOrExit` does when the reading did not simply succeed: help
/// and the version go to the standard output and end the program with 0, a
/// mistake goes to the standard error, with a hint, and ends it with 2.
fn finish(machine: &mut Machine, spec: &Spec, found: &Outcome) {
    let (words, code) = match (&found.error, found.help, found.version) {
        (Some(message), _, _) => {
            let hint = format!("Try '{} --help' for more information.", spec.name);
            let _ = machine.out.flush();
            let _ = writeln!(std::io::stderr(), "{}: {message}\n{hint}", spec.name);
            (None, 2)
        }
        (None, true, _) => (Some(spec.help(80)), 0),
        (None, false, true) => {
            let version = spec.version.clone().unwrap_or_default();
            (Some(format!("{} {version}\n", spec.name)), 0)
        }
        _ => return,
    };
    if let Some(words) = words {
        let _ = machine.out.write_all(words.as_bytes());
    }
    let _ = machine.out.flush();
    std::panic::resume_unwind(Box::new(Exit(code)))
}

fn parsed<'m>(machine: &'m Machine, object: Value) -> &'m (Spec, Outcome) {
    match machine.state(object, 0) {
        State::Parsed(parsed) => parsed,
        _ => unreachable!("a ParseResult keeps what was found"),
    }
}

fn result(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let (this, at) = (call.receiver, call.at);
    let (spec, found) = parsed(machine, this);
    let value = match call.name {
        "HasError" => Value::Bool(found.error.is_some()),
        "HelpRequested" => Value::Bool(found.help),
        "VersionRequested" => Value::Bool(found.version),
        "ErrorMessage" => match found.error.clone() {
            Some(message) => machine.new_string(message),
            None => Value::Null,
        },
        "Positionals" => {
            let all = found.positionals.clone();
            machine.make_strings(all)
        }
        name => {
            let word = text(machine, call.arguments[0]);
            let ask = match name {
                "GetFlag" => Ask::Flag,
                "GetValue" => Ask::Option,
                "GetValues" => Ask::Several,
                "GetPositional" => Ask::Positional,
                _ => Ask::Single,
            };
            if let Err(message) = spec.check_getter(&word, ask) {
                return machine.throw_fault(faults::argument(message), at);
            }
            let given = found.values(&word).first().cloned();
            let held = given.or_else(|| spec.default_of(&word).map(str::to_string));
            match name {
                "GetFlag" => Value::Bool(found.flag(&word)),
                "GetValues" => {
                    let all = found.values(&word).to_vec();
                    machine.make_strings(all)
                }
                "GetValue" | "GetPositional" => match held {
                    Some(held) => machine.new_string(held),
                    None => Value::Null,
                },
                _ => {
                    let Some(held) = held else {
                        return Ok(Value::Null.into());
                    };
                    let ty = match name {
                        "GetInt" => Type::Int,
                        "GetFloat" => Type::Float,
                        _ => Type::Bool,
                    };
                    let shown = machine.quote(&held);
                    match parse(&held, &ty, &shown) {
                        Ok(value) => value,
                        Err(fault) => return machine.throw_fault(fault, at),
                    }
                }
            }
        }
    };
    Ok(value.into())
}
