//! `bazz debug` end to end: the tests are a Debug Adapter Protocol client
//! that starts `bazz debug`, over its standard input and output or over a
//! TCP port, and drives a program the way an editor would.

use std::collections::VecDeque;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

/// A small JSON, enough to build requests and read answers: the tests ask
/// for fields by a path of names.
mod json {
    #[derive(Clone, Debug, PartialEq)]
    pub enum Json {
        Null,
        Bool(bool),
        Number(f64),
        String(String),
        Array(Vec<Json>),
        Object(Vec<(String, Json)>),
    }

    impl Json {
        pub fn get(&self, key: &str) -> &Json {
            match self {
                Json::Object(pairs) => pairs
                    .iter()
                    .find(|(name, _)| name == key)
                    .map_or(&Json::Null, |(_, value)| value),
                _ => &Json::Null,
            }
        }
        pub fn at(&self, index: usize) -> &Json {
            match self {
                Json::Array(items) => items.get(index).unwrap_or(&Json::Null),
                _ => &Json::Null,
            }
        }
        pub fn len(&self) -> usize {
            match self {
                Json::Array(items) => items.len(),
                _ => 0,
            }
        }
        pub fn str(&self) -> &str {
            match self {
                Json::String(text) => text,
                _ => "",
            }
        }
        pub fn int(&self) -> i64 {
            match self {
                Json::Number(n) => *n as i64,
                _ => -1,
            }
        }
        pub fn truth(&self) -> bool {
            matches!(self, Json::Bool(true))
        }
        pub fn parse(text: &str) -> Json {
            let characters: Vec<char> = text.chars().collect();
            let mut at = 0;
            value(&characters, &mut at)
        }
    }

    fn space(c: &[char], at: &mut usize) {
        while c.get(*at).is_some_and(|x| x.is_whitespace()) {
            *at += 1;
        }
    }

    fn value(c: &[char], at: &mut usize) -> Json {
        space(c, at);
        match c[*at] {
            'n' => {
                *at += 4;
                Json::Null
            }
            't' => {
                *at += 4;
                Json::Bool(true)
            }
            'f' => {
                *at += 5;
                Json::Bool(false)
            }
            '"' => Json::String(text(c, at)),
            '[' => {
                *at += 1;
                let mut items = Vec::new();
                loop {
                    space(c, at);
                    if c[*at] == ']' {
                        *at += 1;
                        return Json::Array(items);
                    }
                    if c[*at] == ',' {
                        *at += 1;
                        continue;
                    }
                    items.push(value(c, at));
                }
            }
            '{' => {
                *at += 1;
                let mut pairs = Vec::new();
                loop {
                    space(c, at);
                    if c[*at] == '}' {
                        *at += 1;
                        return Json::Object(pairs);
                    }
                    if c[*at] == ',' {
                        *at += 1;
                        continue;
                    }
                    let key = text(c, at);
                    space(c, at);
                    *at += 1; // the colon
                    pairs.push((key, value(c, at)));
                }
            }
            _ => {
                let start = *at;
                while c
                    .get(*at)
                    .is_some_and(|x| x.is_ascii_digit() || "+-.eE".contains(*x))
                {
                    *at += 1;
                }
                let number: String = c[start..*at].iter().collect();
                Json::Number(number.parse().expect("a number"))
            }
        }
    }

    fn text(c: &[char], at: &mut usize) -> String {
        *at += 1;
        let mut out = String::new();
        while c[*at] != '"' {
            if c[*at] == '\\' {
                *at += 1;
                out.push(match c[*at] {
                    'n' => '\n',
                    't' => '\t',
                    'r' => '\r',
                    other => other,
                });
            } else {
                out.push(c[*at]);
            }
            *at += 1;
        }
        *at += 1;
        out
    }
}

use json::Json;

fn scratch(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("debug-{name}"));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("a scratch folder");
    folder
}

/// Writes `source` as `main.bazz` in a folder of its own.
fn program(name: &str, source: &str) -> PathBuf {
    let path = scratch(name).join("main.bazz");
    fs::write(&path, source).expect("a program file");
    path
}

/// What the client says about itself in `initialize`.
struct Client {
    lines_start_at_1: bool,
    columns_start_at_1: bool,
    path_format: &'static str,
    run_in_terminal: bool,
}

impl Client {
    const DEFAULT: Client = Client {
        lines_start_at_1: true,
        columns_start_at_1: true,
        path_format: "path",
        run_in_terminal: false,
    };
}

struct Dap {
    child: Child,
    writer: Box<dyn Write>,
    messages: Receiver<Json>,
    seq: i64,
    /// Events that arrived while waiting for something else.
    events: VecDeque<Json>,
    /// Every message the adapter sent, to check what it never sends.
    log: Vec<Json>,
    lines_offset: i64,
}

fn quote(text: &str) -> String {
    format!("{text:?}")
}

fn read_framed(mut input: impl BufRead, sender: mpsc::Sender<Json>) {
    loop {
        let mut length = 0;
        loop {
            let mut line = String::new();
            if input.read_line(&mut line).unwrap_or(0) == 0 {
                return;
            }
            let line = line.trim();
            if line.is_empty() {
                break;
            }
            if let Some(value) = line.strip_prefix("Content-Length:") {
                length = value.trim().parse().expect("a length");
            }
        }
        let mut body = vec![0; length];
        if input.read_exact(&mut body).is_err() {
            return;
        }
        let _ = sender.send(Json::parse(&String::from_utf8(body).expect("UTF-8")));
    }
}

impl Dap {
    fn stdio() -> Dap {
        let mut child = Command::new(env!("CARGO_BIN_EXE_bazz"))
            .arg("debug")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("bazz debug starts");
        let stdin: ChildStdin = child.stdin.take().expect("stdin");
        let stdout = child.stdout.take().expect("stdout");
        let (sender, messages) = mpsc::channel();
        std::thread::spawn(move || read_framed(BufReader::new(stdout), sender));
        Dap::new(child, Box::new(stdin), messages)
    }

    fn tcp() -> Dap {
        let mut child = Command::new(env!("CARGO_BIN_EXE_bazz"))
            .args(["debug", "--port", "0"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("bazz debug starts");
        let mut stdout = BufReader::new(child.stdout.take().expect("stdout"));
        let mut line = String::new();
        stdout.read_line(&mut line).expect("the listening line");
        let address = line
            .trim()
            .strip_prefix("bazz debug: listening on ")
            .expect("the adapter says where it listens")
            .to_string();
        assert!(address.starts_with("127.0.0.1:"), "{address}");
        let stream = TcpStream::connect(&address).expect("connects");
        let reader = stream.try_clone().expect("a second handle");
        let (sender, messages) = mpsc::channel();
        std::thread::spawn(move || read_framed(BufReader::new(reader), sender));
        Dap::new(child, Box::new(stream), messages)
    }

    fn new(child: Child, writer: Box<dyn Write>, messages: Receiver<Json>) -> Dap {
        Dap {
            child,
            writer,
            messages,
            seq: 0,
            events: VecDeque::new(),
            log: Vec::new(),
            lines_offset: 0,
        }
    }

    fn send(&mut self, command: &str, arguments: &str) -> i64 {
        self.seq += 1;
        let body = format!(
            r#"{{"seq":{},"type":"request","command":"{command}","arguments":{arguments}}}"#,
            self.seq
        );
        write!(self.writer, "Content-Length: {}\r\n\r\n{body}", body.len()).expect("writes");
        self.writer.flush().expect("flushes");
        self.seq
    }

    fn next_message(&mut self) -> Json {
        let message = self
            .messages
            .recv_timeout(Duration::from_secs(30))
            .expect("the adapter answers in time");
        self.log.push(message.clone());
        message
    }

    /// Sends a request and waits for its response.
    fn request(&mut self, command: &str, arguments: &str) -> Json {
        let seq = self.send(command, arguments);
        loop {
            let message = self.next_message();
            if message.get("type").str() == "response" && message.get("request_seq").int() == seq {
                return message;
            }
            if message.get("type").str() == "event" {
                self.events.push_back(message);
            }
        }
    }

    /// The body of the next event with this name.
    fn event(&mut self, name: &str) -> Json {
        loop {
            if let Some(at) = self
                .events
                .iter()
                .position(|e| e.get("event").str() == name)
            {
                return self.events.remove(at).expect("found").get("body").clone();
            }
            let message = self.next_message();
            if message.get("type").str() == "event" {
                self.events.push_back(message);
            }
        }
    }

    /// Everything the program printed so far, from `output` events: waits
    /// for the end of the program first.
    fn output_until_terminated(&mut self) -> (String, String) {
        let mut stdout = String::new();
        let mut stderr = String::new();
        let mut buffered = std::mem::take(&mut self.events);
        loop {
            let message = match buffered.pop_front() {
                Some(message) => message,
                None => self.next_message(),
            };
            if message.get("type").str() != "event" {
                continue;
            }
            match message.get("event").str() {
                "output" => {
                    let body = message.get("body");
                    match body.get("category").str() {
                        "stderr" => stderr.push_str(body.get("output").str()),
                        _ => stdout.push_str(body.get("output").str()),
                    }
                }
                "terminated" => return (stdout, stderr),
                _ => self.events.push_back(message),
            }
        }
    }

    fn initialize(&mut self, client: &Client) {
        self.lines_offset = if client.lines_start_at_1 { 0 } else { 1 };
        let response = self.request(
            "initialize",
            &format!(
                r#"{{"adapterID":"bazz","linesStartAt1":{},"columnsStartAt1":{},"pathFormat":"{}","supportsRunInTerminalRequest":{}}}"#,
                client.lines_start_at_1,
                client.columns_start_at_1,
                client.path_format,
                client.run_in_terminal
            ),
        );
        assert!(response.get("success").truth());
        assert!(response
            .get("body")
            .get("supportsConfigurationDoneRequest")
            .truth());
    }

    fn launch(&mut self, extra: &str) -> Json {
        self.request("launch", &format!("{{{extra}}}"))
    }

    /// Sets the breakpoints of `file` (lines as the client counts them).
    fn set_breakpoints(&mut self, file: &Path, lines: &[i64]) -> Json {
        let list: Vec<String> = lines.iter().map(|l| format!(r#"{{"line":{l}}}"#)).collect();
        self.request(
            "setBreakpoints",
            &format!(
                r#"{{"source":{{"path":{}}},"breakpoints":[{}]}}"#,
                quote(&file.to_string_lossy()),
                list.join(",")
            ),
        )
    }

    /// Starts a launched program: configuration is done.
    fn go(&mut self) {
        assert!(self
            .request("configurationDone", "{}")
            .get("success")
            .truth());
    }

    fn stopped(&mut self) -> Json {
        self.event("stopped")
    }

    fn stack(&mut self) -> Json {
        self.request("stackTrace", r#"{"threadId":1}"#)
            .get("body")
            .get("stackFrames")
            .clone()
    }

    /// The line of the top frame, 1-based whatever the client counts.
    fn line(&mut self) -> i64 {
        self.stack().at(0).get("line").int() + self.lines_offset
    }

    fn variables(&mut self, scope: &str) -> Json {
        let frame = self.stack().at(0).get("id").int();
        let scopes = self
            .request("scopes", &format!(r#"{{"frameId":{frame}}}"#))
            .get("body")
            .get("scopes")
            .clone();
        let reference = (0..scopes.len())
            .map(|at| scopes.at(at))
            .find(|s| s.get("name").str() == scope)
            .unwrap_or_else(|| panic!("no scope {scope}"))
            .get("variablesReference")
            .int();
        self.expand(reference)
    }

    fn expand(&mut self, reference: i64) -> Json {
        self.request(
            "variables",
            &format!(r#"{{"variablesReference":{reference}}}"#),
        )
        .get("body")
        .get("variables")
        .clone()
    }

    fn resume(&mut self, command: &str) -> i64 {
        assert!(self
            .request(command, r#"{"threadId":1}"#)
            .get("success")
            .truth());
        self.stopped();
        self.line()
    }

    fn finish(mut self) {
        let _ = self.request("disconnect", "{}");
        let _ = self.child.wait();
    }
}

/// `name = value` pairs of a variables list.
fn pairs(variables: &Json) -> Vec<(String, String)> {
    (0..variables.len())
        .map(|at| {
            let v = variables.at(at);
            (
                v.get("name").str().to_string(),
                v.get("value").str().to_string(),
            )
        })
        .collect()
}

fn find(variables: &Json, name: &str) -> Json {
    (0..variables.len())
        .map(|at| variables.at(at).clone())
        .find(|v| v.get("name").str() == name)
        .unwrap_or_else(|| panic!("no variable {name}"))
}

const SHAPES: &str = "\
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

/// Launches `SHAPES` with breakpoints at `lines` and starts it.
fn start_shapes(name: &str, lines: &[i64]) -> (Dap, PathBuf) {
    let path = program(name, SHAPES);
    let mut dap = Dap::stdio();
    dap.initialize(&Client::DEFAULT);
    let launched = dap.launch(&format!(r#""program":{}"#, quote(&path.to_string_lossy())));
    assert!(launched.get("success").truth(), "{launched:?}");
    dap.event("initialized");
    dap.set_breakpoints(&path, lines);
    dap.go();
    (dap, path)
}

#[test]
fn a_breakpoint_stops_on_its_line_and_the_program_ends_cleanly() {
    let (mut dap, path) = start_shapes("breakpoint", &[11]);
    let stop = dap.stopped();
    assert_eq!(stop.get("reason").str(), "breakpoint");
    assert_eq!(stop.get("threadId").int(), 1);
    let stack = dap.stack();
    assert_eq!(stack.at(0).get("line").int(), 11);
    assert_eq!(stack.at(0).get("name").str(), "Double");
    assert_eq!(stack.at(1).get("name").str(), "Total");
    assert_eq!(stack.at(2).get("name").str(), "the script");
    assert_eq!(
        stack.at(0).get("source").get("path").str(),
        fs::canonicalize(&path).unwrap().to_string_lossy()
    );
    // Three calls of Double: three stops.
    for _ in 0..2 {
        assert!(dap
            .request("continue", r#"{"threadId":1}"#)
            .get("success")
            .truth());
        dap.stopped();
    }
    assert!(dap
        .request("continue", r#"{"threadId":1}"#)
        .get("success")
        .truth());
    let exited = dap.event("exited");
    assert_eq!(exited.get("exitCode").int(), 0);
    let (stdout, stderr) = dap.output_until_terminated();
    assert_eq!(stdout, "total 12\n");
    assert_eq!(stderr, "");
    dap.finish();
}

#[test]
fn a_breakpoint_on_a_line_without_code_moves_to_the_next_line_with_code() {
    let path = program("nearest", SHAPES);
    let mut dap = Dap::stdio();
    dap.initialize(&Client::DEFAULT);
    dap.launch(&format!(r#""program":{}"#, quote(&path.to_string_lossy())));
    dap.event("initialized");
    // Line 9 is the header of Double; line 99 is past the end.
    let response = dap.set_breakpoints(&path, &[9, 99]);
    let answers = response.get("body").get("breakpoints");
    assert!(answers.at(0).get("verified").truth());
    assert_eq!(answers.at(0).get("line").int(), 10);
    assert!(!answers.at(1).get("verified").truth());
    dap.go();
    assert_eq!(dap.stopped().get("reason").str(), "breakpoint");
    assert_eq!(dap.line(), 10);
    dap.finish();
}

#[test]
fn step_over_in_and_out() {
    let (mut dap, _) = start_shapes("steps", &[16]);
    dap.stopped();
    assert_eq!(dap.line(), 16);
    // Over a call: the next round of the loop, on the same line.
    assert_eq!(dap.resume("next"), 16);
    // Into the call.
    assert_eq!(dap.resume("stepIn"), 10);
    assert_eq!(dap.stack().at(0).get("name").str(), "Double");
    assert_eq!(dap.resume("next"), 11);
    // Out: back in Total.
    assert_eq!(dap.resume("stepOut"), 16);
    assert_eq!(dap.stack().at(0).get("name").str(), "Total");
    dap.finish();
}

#[test]
fn variables_of_a_class_instance_and_a_list() {
    let (mut dap, _) = start_shapes("variables", &[23]);
    dap.stopped();
    let globals = dap.variables("Globals");
    let point = find(&globals, "p");
    assert_eq!(point.get("value").str(), "Point { x: 3, y: 4 }");
    assert_eq!(point.get("type").str(), "Point");
    assert_eq!(
        pairs(&dap.expand(point.get("variablesReference").int())),
        [("x".into(), "3".into()), ("y".into(), "4".into())]
    );
    let numbers = find(&globals, "numbers");
    assert_eq!(numbers.get("value").str(), "[1, 2, 3]");
    assert_eq!(
        pairs(&dap.expand(numbers.get("variablesReference").int())),
        [
            ("[0]".into(), "1".into()),
            ("[1]".into(), "2".into()),
            ("[2]".into(), "3".into())
        ]
    );
    assert_eq!(find(&globals, "total").get("value").str(), "12");
    dap.finish();
}

#[test]
fn evaluate_reads_values_in_the_frame() {
    let (mut dap, _) = start_shapes("evaluate", &[11]);
    dap.stopped();
    let frame = dap.stack().at(0).get("id").int();
    let eval = |dap: &mut Dap, text: &str| {
        dap.request(
            "evaluate",
            &format!(
                r#"{{"expression":{},"frameId":{frame},"context":"watch"}}"#,
                quote(text)
            ),
        )
    };
    assert_eq!(
        eval(&mut dap, "n * 10 + twice")
            .get("body")
            .get("result")
            .str(),
        "12"
    );
    assert!(!eval(&mut dap, "xs").get("success").truth());
    let list = eval(&mut dap, "numbers");
    assert_eq!(list.get("body").get("result").str(), "[1, 2, 3]");
    assert!(list.get("body").get("variablesReference").int() > 0);
    let wrong = eval(&mut dap, "nope");
    assert!(!wrong.get("success").truth());
    assert!(wrong.get("message").str().contains("nope"));
    dap.finish();
}

#[test]
fn a_conditional_breakpoint_and_a_hit_count() {
    let path = program("conditional", SHAPES);
    let mut dap = Dap::stdio();
    dap.initialize(&Client::DEFAULT);
    dap.launch(&format!(r#""program":{}"#, quote(&path.to_string_lossy())));
    dap.event("initialized");
    dap.request(
        "setBreakpoints",
        &format!(
            r#"{{"source":{{"path":{}}},"breakpoints":[{{"line":10,"condition":"n == 3"}}]}}"#,
            quote(&path.to_string_lossy())
        ),
    );
    dap.go();
    dap.stopped();
    assert_eq!(dap.line(), 10);
    let frame = dap.stack().at(0).get("id").int();
    let n = dap.request(
        "evaluate",
        &format!(r#"{{"expression":"n","frameId":{frame}}}"#),
    );
    assert_eq!(n.get("body").get("result").str(), "3");
    dap.request("continue", r#"{"threadId":1}"#);
    // No other call matches: the program ends.
    assert_eq!(dap.event("exited").get("exitCode").int(), 0);
    dap.finish();

    let mut dap = Dap::stdio();
    dap.initialize(&Client::DEFAULT);
    dap.launch(&format!(r#""program":{}"#, quote(&path.to_string_lossy())));
    dap.event("initialized");
    dap.request(
        "setBreakpoints",
        &format!(
            r#"{{"source":{{"path":{}}},"breakpoints":[{{"line":10,"hitCondition":"2"}}]}}"#,
            quote(&path.to_string_lossy())
        ),
    );
    dap.go();
    dap.stopped();
    let frame = dap.stack().at(0).get("id").int();
    let n = dap.request(
        "evaluate",
        &format!(r#"{{"expression":"n","frameId":{frame}}}"#),
    );
    assert_eq!(n.get("body").get("result").str(), "2");
    dap.finish();
}

const FAILING: &str = "\
function Pick(xs: List<Int>, at: Int) Int {
  return xs[at]
}
Console.WriteLine(\"before\")
Pick([1], 5)
";

#[test]
fn an_uncaught_error_stops_on_the_exception_and_the_exit_code_follows() {
    let path = program("uncaught", FAILING);
    let mut dap = Dap::stdio();
    dap.initialize(&Client::DEFAULT);
    dap.launch(&format!(r#""program":{}"#, quote(&path.to_string_lossy())));
    dap.event("initialized");
    dap.go();
    let stop = dap.stopped();
    assert_eq!(stop.get("reason").str(), "exception");
    assert!(stop
        .get("description")
        .str()
        .starts_with("uncaught IndexError"));
    let stack = dap.stack();
    assert_eq!(stack.at(0).get("name").str(), "Pick");
    assert_eq!(stack.at(0).get("line").int(), 2);
    assert_eq!(stack.at(1).get("line").int(), 5);
    assert!(dap
        .request("continue", r#"{"threadId":1}"#)
        .get("success")
        .truth());
    assert_eq!(dap.event("exited").get("exitCode").int(), 1);
    let (stdout, stderr) = dap.output_until_terminated();
    assert_eq!(stdout, "before\n");
    assert!(stderr.starts_with("uncaught IndexError"), "{stderr}");
    dap.finish();
}

#[test]
fn caught_exceptions_stop_only_when_the_filter_asks() {
    let source =
        "try {\n  var x = [1][3]\n} catch (e: Error) {\n  Console.WriteLine(\"caught\")\n}\n";
    let path = program("caught", source);
    for (filters, stops) in [(r#"["uncaught"]"#, false), (r#"["all"]"#, true)] {
        let mut dap = Dap::stdio();
        dap.initialize(&Client::DEFAULT);
        dap.launch(&format!(r#""program":{}"#, quote(&path.to_string_lossy())));
        dap.event("initialized");
        dap.request(
            "setExceptionBreakpoints",
            &format!(r#"{{"filters":{filters}}}"#),
        );
        dap.go();
        if stops {
            assert_eq!(dap.stopped().get("reason").str(), "exception");
            dap.request("continue", r#"{"threadId":1}"#);
        }
        assert_eq!(dap.event("exited").get("exitCode").int(), 0);
        let (stdout, _) = dap.output_until_terminated();
        assert_eq!(stdout, "caught\n");
        dap.finish();
    }
}

#[test]
fn the_exit_code_of_the_program_is_the_exit_code_of_the_session() {
    let path = program(
        "exit-code",
        "Console.WriteLine(\"bye\")\nEnvironment.Exit(3)\n",
    );
    let mut dap = Dap::stdio();
    dap.initialize(&Client::DEFAULT);
    dap.launch(&format!(r#""program":{}"#, quote(&path.to_string_lossy())));
    dap.event("initialized");
    dap.go();
    assert_eq!(dap.event("exited").get("exitCode").int(), 3);
    let (stdout, _) = dap.output_until_terminated();
    assert_eq!(stdout, "bye\n");
    dap.finish();
}

#[test]
fn stop_on_entry_arguments_and_the_environment_reach_the_program() {
    let path = program(
        "launch-attributes",
        "var key = \"BAZZ_DEBUG_TEST\"\nConsole.WriteLine(\"{Environment.Args} {Environment.GetVariable(key)}\")\n",
    );
    let folder = path.parent().unwrap().to_string_lossy().into_owned();
    let mut dap = Dap::stdio();
    dap.initialize(&Client::DEFAULT);
    let launched = dap.launch(&format!(
        r#""program":"main.bazz","cwd":{},"args":["a","b"],"env":{{"BAZZ_DEBUG_TEST":"yes"}},"stopOnEntry":true"#,
        quote(&folder)
    ));
    assert!(launched.get("success").truth(), "{launched:?}");
    dap.event("initialized");
    dap.go();
    assert_eq!(dap.stopped().get("reason").str(), "entry");
    assert_eq!(dap.line(), 1);
    dap.request("continue", r#"{"threadId":1}"#);
    let (stdout, _) = dap.output_until_terminated();
    assert_eq!(stdout, "[\"a\", \"b\"] yes\n");
    dap.finish();
}

#[test]
fn a_release_build_is_refused_with_a_clear_message() {
    let path = program("release", SHAPES);
    let folder = path.parent().unwrap().to_path_buf();
    for (flag, refused) in [("--release", true), ("--bytecode", false)] {
        let output = folder.join("out.bzc");
        let mut build = Command::new(env!("CARGO_BIN_EXE_bazz"));
        build.args(["build", "--bytecode"]);
        if refused {
            build.arg(flag);
        }
        let status = build
            .arg(&path)
            .arg("-o")
            .arg(&output)
            .status()
            .expect("builds");
        assert!(status.success());
        let mut dap = Dap::stdio();
        dap.initialize(&Client::DEFAULT);
        let launched = dap.launch(&format!(
            r#""program":{}"#,
            quote(&output.to_string_lossy())
        ));
        match refused {
            true => {
                assert!(!launched.get("success").truth());
                assert!(
                    launched.get("message").str().contains("release build"),
                    "{launched:?}"
                );
            }
            false => {
                // A debug .bzc carries positions and names: it runs.
                assert!(launched.get("success").truth(), "{launched:?}");
                dap.event("initialized");
                let answer = dap.set_breakpoints(&path, &[23]);
                assert!(answer
                    .get("body")
                    .get("breakpoints")
                    .at(0)
                    .get("verified")
                    .truth());
                dap.go();
                assert_eq!(dap.stopped().get("reason").str(), "breakpoint");
            }
        }
        dap.finish();
    }
}

#[test]
fn a_program_with_an_error_is_not_launched() {
    let path = program("broken", "var x: Int = \"text\"\n");
    let mut dap = Dap::stdio();
    dap.initialize(&Client::DEFAULT);
    let launched = dap.launch(&format!(r#""program":{}"#, quote(&path.to_string_lossy())));
    assert!(!launched.get("success").truth());
    let (_, stderr) = {
        // The diagnostics came as output events.
        let mut text = String::new();
        while let Some(at) = dap
            .events
            .iter()
            .position(|e| e.get("event").str() == "output")
        {
            let event = dap.events.remove(at).unwrap();
            text.push_str(event.get("body").get("output").str());
        }
        ((), text)
    };
    assert!(stderr.contains("error"), "{stderr}");
    dap.finish();
}

#[test]
fn a_client_that_counts_from_zero_and_cannot_run_in_a_terminal() {
    let path = program("zero-based", SHAPES);
    let mut dap = Dap::stdio();
    dap.initialize(&Client {
        lines_start_at_1: false,
        columns_start_at_1: false,
        path_format: "path",
        run_in_terminal: false,
    });
    dap.launch(&format!(r#""program":{}"#, quote(&path.to_string_lossy())));
    dap.event("initialized");
    // Line 10 of the file is line 9 for this client.
    let response = dap.set_breakpoints(&path, &[9]);
    let verified = response.get("body").get("breakpoints").at(0).clone();
    assert!(verified.get("verified").truth());
    assert_eq!(verified.get("line").int(), 9);
    dap.go();
    dap.stopped();
    let frame = dap.stack().at(0).clone();
    assert_eq!(frame.get("line").int(), 9);
    assert_eq!(
        frame.get("column").int(),
        2,
        "the statement starts at column 3 of the file"
    );
    assert_eq!(dap.line(), 10);
    // One continue per stop: a second continue sent while the program is
    // still running has nothing to resume, and its stop would never come.
    dap.request("continue", r#"{"threadId":1}"#);
    dap.stopped();
    dap.request("continue", r#"{"threadId":1}"#);
    dap.stopped();
    dap.request("continue", r#"{"threadId":1}"#);
    dap.event("exited");
    // Without the capability, the adapter never asks for a terminal.
    assert!(dap
        .log
        .iter()
        .all(|m| m.get("type").str() != "request" && m.get("command").str() != "runInTerminal"));
    dap.finish();
}

#[test]
fn a_client_that_sends_paths_as_uris() {
    let path = program("uri paths", SHAPES);
    let canonical = fs::canonicalize(&path).unwrap();
    let uri = format!("file://{}", canonical.to_string_lossy().replace(' ', "%20"));
    let mut dap = Dap::stdio();
    dap.initialize(&Client {
        path_format: "uri",
        ..Client::DEFAULT
    });
    dap.launch(&format!(r#""program":{}"#, quote(&path.to_string_lossy())));
    dap.event("initialized");
    let response = dap.request(
        "setBreakpoints",
        &format!(
            r#"{{"source":{{"path":{}}},"breakpoints":[{{"line":10}}]}}"#,
            quote(&uri)
        ),
    );
    assert!(response
        .get("body")
        .get("breakpoints")
        .at(0)
        .get("verified")
        .truth());
    dap.go();
    dap.stopped();
    assert_eq!(dap.stack().at(0).get("source").get("path").str(), uri);
    dap.finish();
}

#[test]
fn the_adapter_works_over_tcp_too() {
    let path = program("tcp", SHAPES);
    let mut dap = Dap::tcp();
    dap.initialize(&Client::DEFAULT);
    let launched = dap.launch(&format!(r#""program":{}"#, quote(&path.to_string_lossy())));
    assert!(launched.get("success").truth(), "{launched:?}");
    dap.event("initialized");
    dap.set_breakpoints(&path, &[23]);
    dap.go();
    assert_eq!(dap.stopped().get("reason").str(), "breakpoint");
    assert_eq!(dap.line(), 23);
    assert_eq!(
        find(&dap.variables("Globals"), "total").get("value").str(),
        "12"
    );
    dap.request("continue", r#"{"threadId":1}"#);
    assert_eq!(dap.event("exited").get("exitCode").int(), 0);
    let (stdout, _) = dap.output_until_terminated();
    assert_eq!(stdout, "total 12\n");
    dap.finish();
}

#[test]
fn pause_stops_a_running_program() {
    let path = program(
        "pause",
        "var n = 0\nConsole.WriteErrorLine(\"ready\")\nwhile true {\n  n += 1\n}\n",
    );
    let mut dap = Dap::stdio();
    dap.initialize(&Client::DEFAULT);
    dap.launch(&format!(r#""program":{}"#, quote(&path.to_string_lossy())));
    dap.event("initialized");
    dap.go();
    // Pause only once the loop is under way: a pause that arrived before
    // the first statement would find `n` not yet declared.
    loop {
        let message = dap.next_message();
        if message.get("body").get("output").str() == "ready\n" {
            break;
        }
    }
    assert!(dap
        .request("pause", r#"{"threadId":1}"#)
        .get("success")
        .truth());
    assert_eq!(dap.stopped().get("reason").str(), "pause");
    let n = find(&dap.variables("Globals"), "n")
        .get("value")
        .str()
        .parse::<i64>()
        .unwrap();
    assert!(n >= 0);
    // Terminate ends the program, and the session reports it.
    assert!(dap.request("terminate", "{}").get("success").truth());
    dap.event("terminated");
    dap.finish();
}

#[test]
fn a_child_process_and_the_standard_input_leave_the_protocol_alone() {
    let source = "import Bazzulto.Diagnostics\nvar line = Console.ReadLine()\nConsole.WriteLine(\"input is {line}\")\nvar done = (try Process.Run(new ProcessStartInfo(\"echo\", [\"from the child\"]))).OrThrow(\"echo\")\nConsole.WriteLine(\"child exited {done.ExitCode}\")\n";
    let path = program("child", source);
    let mut dap = Dap::stdio();
    dap.initialize(&Client::DEFAULT);
    dap.launch(&format!(r#""program":{}"#, quote(&path.to_string_lossy())));
    dap.event("initialized");
    dap.go();
    assert_eq!(dap.event("exited").get("exitCode").int(), 0);
    let (stdout, _) = dap.output_until_terminated();
    // The input is empty, and the child's own output is not the program's.
    assert_eq!(stdout, "input is null\nchild exited 0\n");
    dap.finish();
}

#[cfg(unix)]
#[test]
fn ctrl_c_runs_the_handler_of_the_program_being_debugged() {
    let source = "Environment.OnInterrupt(() => Console.WriteLine(\"cleaning up\"))\nConsole.WriteErrorLine(\"ready\")\nTime.Sleep(Duration.FromSeconds(60))\n";
    let path = program("interrupt", source);
    let mut dap = Dap::stdio();
    dap.initialize(&Client::DEFAULT);
    dap.launch(&format!(r#""program":{}"#, quote(&path.to_string_lossy())));
    dap.event("initialized");
    dap.go();
    // The program says it is ready on the standard error.
    loop {
        let message = dap.next_message();
        if message.get("body").get("output").str() == "ready\n" {
            break;
        }
    }
    let sent = Command::new("kill")
        .args(["-INT", &dap.child.id().to_string()])
        .status()
        .expect("kill starts");
    assert!(sent.success());
    assert_eq!(dap.event("exited").get("exitCode").int(), 130);
    let (stdout, _) = dap.output_until_terminated();
    assert_eq!(stdout, "cleaning up\n");
    dap.finish();
}

#[test]
fn a_request_the_adapter_does_not_know_gets_an_error_response() {
    let mut dap = Dap::stdio();
    dap.initialize(&Client::DEFAULT);
    let answer = dap.request("setVariable", "{}");
    assert!(!answer.get("success").truth());
    assert!(answer.get("message").str().contains("setVariable"));
    dap.finish();
}

const STATE: &str = "\
class Circle {
  public radius: Int
  public new(radius: Int) { this.radius = radius }
  public Area: Int { get { return radius * radius * 3 } }
  public Endless: Int {
    get {
      var i = 0
      while i >= 0 { i += 1 }
      return i
    }
  }
}
var c = new Circle(5)
Console.WriteLine(\"args {Environment.Args.Length} {c.Area}\")
";

/// Launches `STATE` with `extra` launch attributes, stopped at its last line.
fn start_state(name: &str, extra: &str) -> Dap {
    let path = program(name, STATE);
    let mut dap = Dap::stdio();
    dap.initialize(&Client::DEFAULT);
    let launched = dap.launch(&format!(
        r#""program":{},"args":["a","b"]{extra}"#,
        quote(&path.to_string_lossy())
    ));
    assert!(launched.get("success").truth(), "{launched:?}");
    dap.event("initialized");
    dap.set_breakpoints(&path, &[14]);
    dap.go();
    dap.stopped();
    dap
}

fn evaluate(dap: &mut Dap, text: &str, context: &str) -> Json {
    let frame = dap.stack().at(0).get("id").int();
    dap.request(
        "evaluate",
        &format!(
            r#"{{"expression":{},"frameId":{frame},"context":"{context}"}}"#,
            quote(text)
        ),
    )
}

#[test]
fn environment_args_can_be_hovered_watched_and_indexed() {
    let mut dap = start_state("environment-args", "");
    // The editor hovers with the context "hover".
    let args = evaluate(&mut dap, "Environment.Args", "hover");
    assert!(args.get("success").truth(), "{args:?}");
    assert_eq!(args.get("body").get("result").str(), r#"["a", "b"]"#);
    assert_eq!(args.get("body").get("type").str(), "List<String>");
    let reference = args.get("body").get("variablesReference").int();
    assert!(reference > 0);
    assert_eq!(
        pairs(&dap.expand(reference)),
        [
            ("[0]".into(), r#""a""#.into()),
            ("[1]".into(), r#""b""#.into())
        ]
    );
    for (text, result) in [
        ("Environment.Args[0]", r#""a""#),
        ("Environment.Args[1]", r#""b""#),
        ("Environment.Args.Length", "2"),
        ("Environment.ExitCode", "0"),
        ("Bazzulto.Environment.Args.Length", "2"),
    ] {
        let answer = evaluate(&mut dap, text, "watch");
        assert_eq!(answer.get("body").get("result").str(), result, "{text}");
    }
    assert!(!evaluate(&mut dap, "Environment.Args[5]", "watch")
        .get("success")
        .truth());
    dap.finish();
}

#[test]
fn the_environment_scope_shows_args_and_exit_code() {
    let mut dap = start_state("environment-scope", "");
    let environment = dap.variables("Environment");
    assert_eq!(
        pairs(&environment),
        [
            ("Args".into(), r#"["a", "b"]"#.into()),
            ("ExitCode".into(), "0".into())
        ]
    );
    let args = find(&environment, "Args");
    assert_eq!(
        pairs(&dap.expand(args.get("variablesReference").int())),
        [
            ("[0]".into(), r#""a""#.into()),
            ("[1]".into(), r#""b""#.into())
        ]
    );
    let statics = dap.variables("Statics");
    assert!(pairs(&statics).iter().any(|(name, _)| name == "Bazzulto"));
    dap.finish();
}

#[test]
fn a_computed_property_is_evaluated_and_listed_lazily() {
    let mut dap = start_state("getters", "");
    let area = evaluate(&mut dap, "c.Area", "hover");
    assert_eq!(area.get("body").get("result").str(), "75");
    let globals = dap.variables("Globals");
    let circle = find(&globals, "c");
    let children = dap.expand(circle.get("variablesReference").int());
    let lazy = find(&children, "Area");
    assert!(lazy.get("presentationHint").get("lazy").truth(), "{lazy:?}");
    let answer = dap.expand(lazy.get("variablesReference").int());
    assert_eq!(pairs(&answer), [("Area".into(), "75".into())]);
    // A getter that never ends is stopped, and the session goes on.
    let endless = evaluate(&mut dap, "c.Endless", "watch");
    assert!(!endless.get("success").truth());
    assert!(endless.get("message").str().contains("instructions"));
    assert_eq!(
        evaluate(&mut dap, "c.Area", "watch")
            .get("body")
            .get("result")
            .str(),
        "75"
    );
    dap.request("continue", r#"{"threadId":1}"#);
    let (stdout, _) = dap.output_until_terminated();
    assert_eq!(stdout, "args 2 75\n");
    dap.finish();
}

#[test]
fn evaluate_getters_false_reads_stored_values_only() {
    let mut dap = start_state("getters-off", r#","evaluateGetters":false"#);
    let area = evaluate(&mut dap, "c.Area", "watch");
    assert!(!area.get("success").truth());
    assert!(area.get("message").str().contains("evaluateGetters"));
    assert_eq!(
        evaluate(&mut dap, "c.radius", "watch")
            .get("body")
            .get("result")
            .str(),
        "5"
    );
    let globals = dap.variables("Globals");
    let circle = find(&globals, "c");
    let children = dap.expand(circle.get("variablesReference").int());
    assert_eq!(pairs(&children), [("radius".into(), "5".into())]);
    dap.finish();
}
