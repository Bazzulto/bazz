//! The natives of `Bazzulto.Diagnostics` (spec chapter 22): `Process`,
//! `ProcessStartInfo` and `ProcessResult`.
//!
//! The objects keep their fields in slots, in the order of their
//! declaration files:
//!
//! | Class | Slots |
//! |-------|-------|
//! | `ProcessStartInfo` | 0 FileName, 1 Arguments, 2 WorkingDirectory, 3 Environment, 4 to 6 the three redirects, 7 Timeout |
//! | `ProcessResult` | 0 ExitCode, 1 Output, 2 Error |
//! | `Process` | 0: a `State::Child` |

use std::io::ErrorKind;
use std::time::Duration;

use bazz_syntax::span::Span;

use super::{collections, Native, NativeCall};
use crate::child::{ChildState, Launch};
use crate::state::State;
use crate::value::Value;
use crate::vm::faults;
use crate::vm::{Machine, Reply, Run};

pub(super) fn bind(bind: &mut dyn FnMut(String, Native)) {
    bind("Process.new".into(), no_constructor);
    bind("ProcessResult.new".into(), result_new);
    bind("ProcessStartInfo.new".into(), info_new);
    for name in ["ExitCode", "Output", "Error"] {
        bind(format!("ProcessResult.{name}"), result_property);
    }
    for name in INFO_PROPERTIES {
        bind(format!("ProcessStartInfo.{name}"), info_property);
    }
    for name in [
        "Run",
        "Start",
        "Id",
        "HasExited",
        "ExitCode",
        "Output",
        "Error",
        "Write",
        "CloseInput",
        "WaitForExit",
        "Kill",
    ] {
        bind(format!("Process.{name}"), process);
    }
}

/// The properties of `ProcessStartInfo`, in the order of its slots.
const INFO_PROPERTIES: [&str; 8] = [
    "FileName",
    "Arguments",
    "WorkingDirectory",
    "Environment",
    "RedirectStandardInput",
    "RedirectStandardOutput",
    "RedirectStandardError",
    "Timeout",
];

/// A property that reads, or with one argument writes, the slot of its name.
fn info_property(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let slot = INFO_PROPERTIES
        .iter()
        .position(|name| *name == call.name)
        .expect("a property of ProcessStartInfo");
    match call.arguments.first() {
        Some(&value) => {
            machine.set_slot(call.receiver, slot, value);
            Ok(Value::Null.into())
        }
        None => Ok(machine.slot(call.receiver, slot).into()),
    }
}

fn result_property(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let slot = ["ExitCode", "Output", "Error"]
        .iter()
        .position(|name| *name == call.name)
        .expect("a property of ProcessResult");
    Ok(machine.slot(call.receiver, slot).into())
}

/// `Process` has a private constructor that nothing calls: `Start` makes
/// its objects.
fn no_constructor(_: &mut Machine, _: NativeCall) -> Run<Reply> {
    unreachable!("only Process.Start makes a Process")
}

fn result_new(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    for (slot, value) in call.arguments.iter().enumerate() {
        machine.set_slot(call.receiver, slot, *value);
    }
    Ok(Value::Null.into())
}

fn info_new(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let this = call.receiver;
    let string = machine.common.string;
    let arguments = match call.arguments.get(1) {
        Some(&list) => list,
        None => machine.make_list(string, Vec::new()),
    };
    let environment = collections::string_dictionary(machine, Vec::new(), call.at)?;
    machine.set_slot(this, 0, call.arguments[0]);
    machine.set_slot(this, 1, arguments);
    machine.set_slot(this, 2, Value::Null);
    machine.set_slot(this, 3, environment);
    for slot in 4..=6 {
        machine.set_slot(this, slot, Value::Bool(false));
    }
    machine.set_slot(this, 7, Value::Null);
    Ok(Value::Null.into())
}

fn text(machine: &Machine, value: Value) -> String {
    machine.string(value).to_string()
}

fn flag(machine: &Machine, info: Value, slot: usize) -> bool {
    matches!(machine.slot(info, slot), Value::Bool(true))
}

/// What a `ProcessStartInfo` asks for, checked: the mistakes in the
/// arguments are `ArgumentError`s (spec chapter 22, "What can fail").
fn launch_of(machine: &mut Machine, info: Value, at: Span) -> Run<Launch> {
    let file_name = text(machine, machine.slot(info, 0));
    let shown = machine.quote(&file_name);
    if file_name.is_empty() {
        return machine.throw_fault(faults::empty_file_name(), at);
    }
    let list = machine.slot(info, 1);
    let arguments: Vec<String> = machine
        .list_items(list)
        .into_iter()
        .map(|argument| text(machine, argument))
        .collect();
    if file_name.contains('\0') || arguments.iter().any(|argument| argument.contains('\0')) {
        return machine.throw_fault(faults::program_nul(&shown), at);
    }
    let working_directory = match machine.slot(info, 2) {
        Value::Null => None,
        directory => Some(text(machine, directory)),
    };
    let variables = machine.slot(info, 3);
    let environment = collections::string_pairs(machine, variables);
    for (name, value) in &environment {
        let name_shown = machine.quote(name);
        if name.is_empty() || name.contains(['=', '\0']) {
            return machine.throw_fault(faults::bad_variable_name(&name_shown), at);
        }
        if value.contains('\0') {
            return machine.throw_fault(faults::bad_variable_value(&name_shown), at);
        }
    }
    Ok(Launch {
        file_name,
        arguments,
        working_directory,
        environment,
        input: flag(machine, info, 4),
        output: flag(machine, info, 5),
        error: flag(machine, info, 6),
    })
}

/// Starts the program, or throws what the spec table says.
fn start(machine: &mut Machine, launch: &Launch, at: Span) -> Run<ChildState> {
    let shown = machine.quote(&launch.file_name);
    if let Some(directory) = &launch.working_directory {
        let directory_shown = machine.quote(directory);
        match std::fs::metadata(directory) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => {
                let message = format!("{directory_shown} is not a directory");
                return machine.throw_library_error("IOError", message, at);
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return machine.throw_fault(faults::path_missing(&directory_shown), at);
            }
            Err(error) => {
                let message = format!(
                    "the system reports error {} for {directory_shown}",
                    error.raw_os_error().unwrap_or(0)
                );
                return machine.throw_library_error("IOError", message, at);
            }
        }
    }
    // What the program printed shows before the other one writes.
    let _ = machine.out.flush();
    match ChildState::spawn(launch) {
        Ok(child) => Ok(child),
        Err(error) => match error.kind() {
            ErrorKind::NotFound => machine.throw_fault(faults::program_missing(&shown), at),
            ErrorKind::PermissionDenied => {
                let message = format!("access to {shown} is denied");
                machine.throw_library_error("IOError", message, at)
            }
            ErrorKind::InvalidInput => machine.throw_fault(faults::program_nul(&shown), at),
            _ => {
                let message = format!(
                    "the system reports error {} for {shown}",
                    error.raw_os_error().unwrap_or(0)
                );
                machine.throw_library_error("IOError", message, at)
            }
        },
    }
}

fn result_of(machine: &mut Machine, code: i64, output: String, error: String) -> Value {
    let output = machine.new_string(output);
    let error = machine.new_string(error);
    machine.make_object(
        "ProcessResult",
        Vec::new(),
        vec![Value::Int(code), output, error],
    )
}

fn child<'m>(machine: &'m mut Machine<'_>, process: Value) -> &'m mut ChildState {
    match machine.state_mut(process, 0) {
        State::Child(child) => child,
        _ => unreachable!("a Process keeps a Child"),
    }
}

/// `Process.Run`, with the streams and the timeout of `info`.
fn run(machine: &mut Machine, launch: Launch, timeout: Option<i64>, at: Span) -> Run<Reply> {
    let mut child = start(machine, &launch, at)?;
    // `Run` has nobody to write the input: it is at its end already.
    child.close_input();
    let code = match timeout {
        None => child.wait(),
        Some(nanoseconds) => match child.wait_for(Duration::from_nanos(nanoseconds as u64)) {
            Some(code) => code,
            None => {
                child.kill();
                let shown = machine.quote(&launch.file_name);
                let limit = crate::time::duration_text(nanoseconds);
                let message = format!("{shown} did not end within {limit}");
                return machine.throw_library_error("IOError", message, at);
            }
        },
    };
    let (output, error) = (child.output_text(), child.error_text());
    Ok(result_of(machine, code, output, error).into())
}

fn process(machine: &mut Machine, call: NativeCall) -> Run<Reply> {
    let at = call.at;
    let this = call.receiver;
    let value = match call.name {
        "Run" => {
            let (launch, timeout) = match call.arguments.as_slice() {
                [name, list] => {
                    let info = machine.allocate_info(*name, *list, at)?;
                    (launch_of(machine, info, at)?, None)
                }
                [info] => {
                    let timeout = match machine.slot(*info, 7) {
                        Value::Null => None,
                        duration => match machine.slot(duration, 0) {
                            Value::Int(nanoseconds) if nanoseconds < 0 => {
                                let shown = crate::time::duration_text(nanoseconds);
                                return machine.throw_fault(faults::negative_duration(&shown), at);
                            }
                            Value::Int(nanoseconds) => Some(nanoseconds),
                            _ => unreachable!("a Duration holds an Int"),
                        },
                    };
                    (launch_of(machine, *info, at)?, timeout)
                }
                _ => unreachable!("Run takes a ProcessStartInfo, or a name and arguments"),
            };
            return run(machine, launch, timeout, at);
        }
        "Start" => {
            let launch = launch_of(machine, call.arguments[0], at)?;
            let state = start(machine, &launch, at)?;
            let process = machine.make_object("Process", Vec::new(), vec![Value::Null]);
            machine.new_state(process, 0, State::Child(Box::new(state)));
            process
        }
        "Id" => Value::Int(child(machine, this).id().into()),
        "HasExited" => Value::Bool(child(machine, this).poll().is_some()),
        "ExitCode" => child(machine, this).poll().map_or(Value::Null, Value::Int),
        "Output" | "Error" => {
            let state = child(machine, this);
            let captured = match call.name {
                "Output" => state.output_text(),
                _ => state.error_text(),
            };
            machine.new_string(captured)
        }
        "Write" => {
            let bytes = text(machine, call.arguments[0]).into_bytes();
            let state = child(machine, this);
            let shown = state.name.clone();
            if !state.redirected_input() {
                let shown = machine.quote(&shown);
                return machine.throw_fault(faults::input_not_redirected(&shown), at);
            }
            if child(machine, this).write(&bytes).is_err() {
                let message = format!("the standard input of {} is closed", machine.quote(&shown));
                return machine.throw_library_error("IOError", message, at);
            }
            Value::Null
        }
        "CloseInput" => {
            child(machine, this).close_input();
            Value::Null
        }
        "WaitForExit" => match call.arguments.first() {
            None => {
                // What the program printed shows before we wait.
                let _ = machine.out.flush();
                Value::Int(child(machine, this).wait())
            }
            Some(&limit) => {
                let Value::Int(nanoseconds) = machine.slot(limit, 0) else {
                    unreachable!("a Duration holds an Int")
                };
                let limit = Duration::from_nanos(nanoseconds.max(0) as u64);
                Value::Bool(child(machine, this).wait_for(limit).is_some())
            }
        },
        _ => {
            child(machine, this).kill();
            Value::Null
        }
    };
    Ok(value.into())
}

impl Machine<'_> {
    /// A `ProcessStartInfo` made by Rust, for `Run(name, arguments)`: the
    /// three streams are captured, as the spec says.
    fn allocate_info(&mut self, name: Value, list: Value, at: Span) -> Run<Value> {
        let environment = collections::string_dictionary(self, Vec::new(), at)?;
        let fields = vec![
            name,
            list,
            Value::Null,
            environment,
            Value::Bool(true),
            Value::Bool(true),
            Value::Bool(true),
            Value::Null,
        ];
        Ok(self.make_object("ProcessStartInfo", Vec::new(), fields))
    }
}

#[cfg(test)]
mod tests;
