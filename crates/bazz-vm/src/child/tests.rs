//! The child process wrapper: output captured from both pipes while the
//! program runs, exit codes of signals, and the waits.

use std::time::Duration;

use super::{ChildState, Launch};

fn launch(file_name: &str, arguments: &[&str]) -> Launch {
    Launch {
        file_name: file_name.into(),
        arguments: arguments.iter().map(|word| word.to_string()).collect(),
        working_directory: None,
        environment: Vec::new(),
        input: true,
        output: true,
        error: true,
    }
}

#[test]
fn both_pipes_are_drained_while_the_program_runs() {
    let script = "i=0; while [ $i -lt 5000 ]; do echo 0123456789abcdef; echo 0123456789abcdef >&2; i=$((i+1)); done";
    let mut child = ChildState::spawn(&launch("sh", &["-c", script])).expect("sh starts");
    child.close_input();
    assert_eq!(child.wait(), 0);
    assert_eq!(child.output_text().len(), 5000 * 17);
    assert_eq!(child.error_text().len(), 5000 * 17);
}

#[cfg(unix)]
#[test]
fn a_signal_is_128_plus_its_number_and_kill_is_137() {
    let mut child = ChildState::spawn(&launch("sh", &["-c", "kill -15 $$"])).expect("sh starts");
    assert_eq!(child.wait(), 143);
    let mut sleeper = ChildState::spawn(&launch("sleep", &["5"])).expect("sleep starts");
    assert_eq!(sleeper.wait_for(Duration::from_millis(20)), None);
    sleeper.kill();
    assert_eq!(sleeper.poll(), Some(137));
    sleeper.kill();
}

#[test]
fn a_program_that_is_not_there_does_not_start() {
    let error = ChildState::spawn(&launch("no-such-program-zz", &[])).err();
    assert_eq!(
        error.map(|error| error.kind()),
        Some(std::io::ErrorKind::NotFound)
    );
}

#[test]
fn the_input_reaches_the_program_and_closing_it_ends_cat() {
    let mut child = ChildState::spawn(&launch("cat", &[])).expect("cat starts");
    child.write(b"hello").expect("cat reads");
    child.close_input();
    assert_eq!(child.wait(), 0);
    assert_eq!(child.output_text(), "hello");
}
