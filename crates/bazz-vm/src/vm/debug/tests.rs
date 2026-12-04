//! The debugger end to end: a program runs under `debug_program` while a
//! client thread drives it through the same channels `bazz debug` uses.

use bazz_check::{check, SourceFile, MAIN};

use super::*;
use crate::vm::compile_to_bytecode;

const PROGRAM: &str = "\
class Point {
  public x: Int
  public y: Int
  public new(x: Int, y: Int) {
    this.x = x
    this.y = y
  }
}
function Double(n: Int) Int {
  var twice = n * 2
  return twice
}
function Total(xs: List<Int>) Int {
  var sum = 0
  for x in xs {
    sum += Double(x)
  }
  return sum
}
var p = new Point(3, 4)
var numbers = [1, 2, 3]
var total = Total(numbers)
Console.WriteLine(\"total {total}\")
";

/// The client's side of a session.
struct Client {
    link: Link,
    output: String,
}

impl Client {
    fn next(&mut self) -> Event {
        loop {
            match self.link.events.recv().expect("the machine is running") {
                Event::Output { text, .. } => self.output.push_str(&text),
                other => return other,
            }
        }
    }

    fn next_reason(&mut self) -> StopReason {
        match self.next() {
            Event::Stopped { reason, .. } => reason,
            other => panic!("expected a stop, got {other:?}"),
        }
    }

    fn ready(&mut self) -> Vec<FileLines> {
        match self.next() {
            Event::Ready(files) => files,
            other => panic!("expected Ready, got {other:?}"),
        }
    }

    fn breakpoints(&self, lines: &[usize]) {
        let breakpoints = lines
            .iter()
            .map(|&line| LineBreakpoint {
                id: line as u64,
                file: 0,
                line,
                condition: None,
                hit_condition: None,
            })
            .collect();
        self.link.shared.set(Settings {
            breakpoints,
            caught: false,
        });
    }

    fn send(&self, command: Command) {
        self.link
            .commands
            .send(command)
            .expect("the machine listens");
    }

    fn start(&self) {
        self.send(Command::Start {
            stop_on_entry: false,
        });
    }

    /// Waits for the next stop: its reason and the line of the top frame.
    fn stopped(&mut self) -> (StopReason, usize) {
        match self.next() {
            Event::Stopped { reason, .. } => (reason, self.stack()[0].line),
            other => panic!("expected a stop, got {other:?}"),
        }
    }

    fn stack(&mut self) -> Vec<StackFrame> {
        self.send(Command::StackTrace {
            start: 0,
            levels: 0,
        });
        match self.next() {
            Event::StackTrace { frames, .. } => frames,
            other => panic!("expected a stack trace, got {other:?}"),
        }
    }

    fn resume(&mut self, how: Resume) {
        self.send(Command::Resume(how));
    }

    /// Resumes and waits for the stop that follows: its line.
    fn go(&mut self, how: Resume) -> usize {
        self.resume(how);
        self.stopped().1
    }

    fn variables_of(&mut self, scope: &str) -> Vec<Variable> {
        let frame = self.stack()[0].id;
        self.send(Command::Scopes(frame));
        let Event::Scopes(scopes) = self.next() else {
            panic!("expected scopes")
        };
        let scope = scopes.iter().find(|s| s.name == scope).expect("the scope");
        self.expand(scope.reference)
    }

    fn expand(&mut self, reference: u64) -> Vec<Variable> {
        self.send(Command::Variables(reference));
        match self.next() {
            Event::Variables(variables) => variables,
            other => panic!("expected variables, got {other:?}"),
        }
    }

    fn evaluate(&mut self, expression: &str) -> Result<Variable, String> {
        self.send(Command::Evaluate {
            frame: None,
            expression: expression.into(),
        });
        match self.next() {
            Event::Evaluated(result) => result,
            other => panic!("expected an answer, got {other:?}"),
        }
    }
}

/// Runs `source` under the debugger with `drive` as the client. Gives what
/// the program printed and how it ended.
fn session(source: &str, drive: impl FnOnce(&mut Client) + Send) -> (String, Result<u8, Failure>) {
    let mut result = check(&[SourceFile {
        path: MAIN.to_string(),
        source: source.to_string(),
    }]);
    assert!(!result.has_errors(), "the program has errors");
    let (link, host) = channel();
    let mut out = Vec::new();
    let outcome = std::thread::scope(|scope| {
        let driver = scope.spawn(move || {
            let mut client = Client {
                link,
                output: String::new(),
            };
            drive(&mut client);
            client.output
        });
        let outcome = debug_program(
            &mut result.program,
            &result.files,
            &mut out,
            Options::default(),
            Vec::new(),
            host,
        )
        .expect("a debug build");
        driver.join().expect("the client finished");
        outcome
    });
    (String::from_utf8(out).expect("UTF-8"), outcome)
}

#[test]
fn ready_lists_the_lines_that_have_code() {
    let _ = session(PROGRAM, |client| {
        let files = client.ready();
        let lines = &files[0].code_lines;
        assert!(lines.contains(&10) && lines.contains(&20));
        // Declarations, braces and blank lines have none.
        assert!(!lines.contains(&1) && !lines.contains(&8) && !lines.contains(&9));
        client.start();
        client.send(Command::Terminate);
    });
}

#[test]
fn a_breakpoint_stops_on_its_line_and_continue_runs_to_the_end() {
    let (out, outcome) = session(PROGRAM, |client| {
        client.ready();
        client.breakpoints(&[10]);
        client.start();
        assert_eq!(client.stopped(), (StopReason::Breakpoint, 10));
        let names: Vec<String> = client.stack().into_iter().map(|f| f.name).collect();
        assert_eq!(names, ["Double", "Total", "the script"]);
        // The other two calls of Double stop too.
        assert_eq!(client.go(Resume::Continue), 10);
        assert_eq!(client.go(Resume::Continue), 10);
        client.resume(Resume::Continue);
    });
    assert_eq!(outcome, Ok(0));
    assert_eq!(out, "total 12\n");
}

#[test]
fn stop_on_entry_stops_at_the_first_statement() {
    let _ = session(PROGRAM, |client| {
        client.ready();
        client.send(Command::Start {
            stop_on_entry: true,
        });
        let (reason, line) = client.stopped();
        assert_eq!((reason, line), (StopReason::Entry, 20));
        client.send(Command::Terminate);
    });
}

#[test]
fn step_over_in_and_out() {
    let _ = session(PROGRAM, |client| {
        client.ready();
        client.breakpoints(&[16]);
        client.start();
        assert_eq!(client.stopped(), (StopReason::Breakpoint, 16));
        // Over: the call of Double is one step, and each round of the loop
        // stops on its line again.
        assert_eq!(client.go(Resume::Over), 16);
        // In: the next statement is the first of Double.
        assert_eq!(client.go(Resume::In), 10);
        assert_eq!(client.stack()[0].name, "Double");
        assert_eq!(client.go(Resume::In), 11);
        // Out: back in Total, at its next statement.
        assert_eq!(client.go(Resume::Out), 16);
        assert_eq!(client.stack()[0].name, "Total");
        assert_eq!(client.go(Resume::Over), 18);
        // Over the end of Total lands in the script, after the call.
        assert_eq!(client.go(Resume::Over), 23);
        client.send(Command::Terminate);
    });
}

#[test]
fn variables_of_an_object_and_a_list() {
    let _ = session(PROGRAM, |client| {
        client.ready();
        client.breakpoints(&[23]);
        client.start();
        assert_eq!(client.stopped(), (StopReason::Breakpoint, 23));
        let globals = client.variables_of("Globals");
        let find = |name: &str| globals.iter().find(|v| v.name == name).expect("a global");
        let (point, numbers) = (find("p").clone(), find("numbers").clone());
        assert_eq!(point.value, "Point { x: 3, y: 4 }");
        assert_eq!(point.type_name, "Point");
        let fields = client.expand(point.reference);
        let shown: Vec<(&str, &str)> = fields
            .iter()
            .map(|v| (v.name.as_str(), v.value.as_str()))
            .collect();
        assert_eq!(shown, [("x", "3"), ("y", "4")]);
        assert_eq!(numbers.value, "[1, 2, 3]");
        let items = client.expand(numbers.reference);
        let shown: Vec<(&str, &str)> = items
            .iter()
            .map(|v| (v.name.as_str(), v.value.as_str()))
            .collect();
        assert_eq!(shown, [("[0]", "1"), ("[1]", "2"), ("[2]", "3")]);
        assert_eq!(find("total").value, "12");
        client.send(Command::Terminate);
    });
}

#[test]
fn locals_parameters_and_scopes() {
    let _ = session(PROGRAM, |client| {
        client.ready();
        client.breakpoints(&[11]);
        client.start();
        assert_eq!(client.stopped(), (StopReason::Breakpoint, 11));
        let parameters = client.variables_of("Parameters");
        assert_eq!(
            (parameters[0].name.as_str(), parameters[0].value.as_str()),
            ("n", "1")
        );
        let locals = client.variables_of("Locals");
        assert_eq!(
            (locals[0].name.as_str(), locals[0].value.as_str()),
            ("twice", "2")
        );
        client.send(Command::Terminate);
    });
}

#[test]
fn evaluate_reads_variables_members_and_operators() {
    let _ = session(PROGRAM, |client| {
        client.ready();
        client.breakpoints(&[23]);
        client.start();
        client.stopped();
        let value = |client: &mut Client, text: &str| client.evaluate(text).map(|v| v.value);
        assert_eq!(value(client, "p.x + p.y * 2"), Ok("11".into()));
        assert_eq!(value(client, "numbers[1]"), Ok("2".into()));
        assert_eq!(
            value(client, "numbers.Length == 3 && total > 10"),
            Ok("true".into())
        );
        assert_eq!(value(client, "\"a\" + \"b\""), Ok("\"ab\"".into()));
        assert!(value(client, "nope").is_err());
        assert!(value(client, "numbers[9]").is_err());
        assert!(value(client, "1 +").is_err());
        client.send(Command::Terminate);
    });
}

#[test]
fn conditions_and_hit_counts_decide_which_hits_stop() {
    let _ = session(PROGRAM, |client| {
        client.ready();
        client.link.shared.set(Settings {
            breakpoints: vec![LineBreakpoint {
                id: 1,
                file: 0,
                line: 10,
                condition: Some("n == 3".into()),
                hit_condition: None,
            }],
            caught: false,
        });
        client.start();
        assert_eq!(client.stopped(), (StopReason::Breakpoint, 10));
        assert_eq!(client.evaluate("n").map(|v| v.value), Ok("3".into()));
        client.send(Command::Terminate);
    });
    let _ = session(PROGRAM, |client| {
        client.ready();
        client.link.shared.set(Settings {
            breakpoints: vec![LineBreakpoint {
                id: 1,
                file: 0,
                line: 10,
                condition: None,
                hit_condition: Some("2".into()),
            }],
            caught: false,
        });
        client.start();
        assert_eq!(client.stopped(), (StopReason::Breakpoint, 10));
        assert_eq!(client.evaluate("n").map(|v| v.value), Ok("2".into()));
        client.send(Command::Terminate);
    });
}

const FAILING: &str = "\
function Pick(xs: List<Int>, at: Int) Int {
  return xs[at]
}
try {
  Pick([1], 5)
} catch (e: Error) {
  Console.WriteLine(\"caught\")
}
Pick([1], 7)
";

#[test]
fn an_uncaught_exception_stops_where_it_was_thrown() {
    let (out, outcome) = session(FAILING, |client| {
        client.ready();
        client.start();
        // The caught one is skipped.
        let Event::Stopped { reason, text, .. } = client.next() else {
            panic!("expected a stop")
        };
        assert_eq!(reason, StopReason::Exception);
        assert!(text.starts_with("uncaught IndexError"), "{text}");
        let stack = client.stack();
        assert_eq!((stack[0].name.as_str(), stack[0].line), ("Pick", 2));
        assert_eq!(stack[1].line, 9);
        client.resume(Resume::Continue);
    });
    assert!(matches!(outcome, Err(Failure::Uncaught { .. })));
    assert_eq!(out, "caught\n");
}

#[test]
fn caught_exceptions_stop_only_when_asked() {
    let _ = session(FAILING, |client| {
        client.ready();
        client.link.shared.set(Settings {
            breakpoints: Vec::new(),
            caught: true,
        });
        client.start();
        let Event::Stopped { text, .. } = client.next() else {
            panic!("expected a stop")
        };
        assert!(text.starts_with("IndexError"), "{text}");
        assert_eq!(client.stack()[1].line, 5);
        client.send(Command::Terminate);
    });
}

#[test]
fn a_pause_stops_a_running_program() {
    let _ = session("var n = 0\nwhile true {\n  n += 1\n}\n", |client| {
        client.ready();
        client.start();
        client.link.shared.pause();
        assert_eq!(client.next_reason(), StopReason::Pause);
        client.send(Command::Terminate);
    });
}

#[test]
fn a_release_build_is_refused() {
    let mut result = check(&[SourceFile {
        path: MAIN.to_string(),
        source: PROGRAM.to_string(),
    }]);
    let names = vec![MAIN.to_string()];
    let release = Options { release: true };
    let bytes =
        compile_to_bytecode(&mut result.program, &result.files, &names, release).expect("built");
    let program = Bytecode::load(&bytes).expect("loads");
    let (_link, host) = channel();
    let mut out = Vec::new();
    let error = program
        .debug(&mut out, Vec::new(), host)
        .expect_err("refused");
    assert_eq!(error, RELEASE_REFUSAL);
}

#[test]
fn a_debug_bytecode_file_can_be_debugged() {
    let mut result = check(&[SourceFile {
        path: MAIN.to_string(),
        source: PROGRAM.to_string(),
    }]);
    let names = vec![MAIN.to_string()];
    let bytes = compile_to_bytecode(
        &mut result.program,
        &result.files,
        &names,
        Options::default(),
    )
    .expect("built");
    let program = Bytecode::load(&bytes).expect("loads");
    let (link, host) = channel();
    let mut out = Vec::new();
    let outcome = std::thread::scope(|scope| {
        scope.spawn(move || {
            let mut client = Client {
                link,
                output: String::new(),
            };
            client.ready();
            client.breakpoints(&[20]);
            client.start();
            assert_eq!(client.stopped(), (StopReason::Breakpoint, 20));
            let locals = client.variables_of("Globals");
            assert_eq!(locals[0].name, "p");
            client.resume(Resume::Continue);
        });
        program.debug(&mut out, Vec::new(), host)
    });
    assert_eq!(outcome, Ok(0));
    assert_eq!(out, b"total 12\n");
}

#[test]
fn a_program_that_is_not_debugged_carries_no_debugger() {
    // The plain loop is a different instantiation: it never reads a flag.
    let mut result = check(&[SourceFile {
        path: MAIN.to_string(),
        source: PROGRAM.to_string(),
    }]);
    let mut out = Vec::new();
    crate::vm::run(
        &mut result.program,
        &result.files,
        &mut out,
        Options::default(),
    )
    .expect("runs");
    assert_eq!(out, b"total 12\n");
}
