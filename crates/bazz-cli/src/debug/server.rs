//! The adapter's loop: reads requests, answers them, and turns what the
//! machine reports into events. See the module comment of `debug.rs` for
//! the threads.
//!
//! Entry point: `serve`.

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::time::Duration;

use bazz_vm::debug::{
    channel, Command, Event, LineBreakpoint, Resume, Settings, Shared, StopReason,
};

use super::json::{object, Json};
use super::launch;

/// Everything the main thread waits for.
enum Incoming {
    Client(Json),
    /// The client closed the connection.
    Closed,
    Vm(Event),
    /// The program ended: its exit code, or the text of its failure.
    Finished(Result<u8, String>),
}

/// The one thread of the program, as the client sees it.
const THREAD: i64 = 1;

/// Runs one debugging session on a connection, until the client
/// disconnects or closes it.
pub(super) fn serve(input: Box<dyn Read + Send>, output: Box<dyn Write + Send>) {
    let (sender, receiver) = mpsc::channel();
    let reader_sender = sender.clone();
    std::thread::spawn(move || read_messages(input, reader_sender));
    let mut session = Session::new(output, sender);
    for incoming in receiver {
        if !session.handle(incoming) {
            break;
        }
    }
    session.stop_program();
}

/// Reads `Content-Length` framed messages until the client closes.
fn read_messages(input: Box<dyn Read + Send>, sender: Sender<Incoming>) {
    let mut input = std::io::BufReader::new(input);
    loop {
        let mut length = None;
        loop {
            let mut line = String::new();
            match input.read_line(&mut line) {
                Ok(0) | Err(_) => {
                    let _ = sender.send(Incoming::Closed);
                    return;
                }
                Ok(_) => {}
            }
            let line = line.trim();
            if line.is_empty() {
                break;
            }
            if let Some((name, value)) = line.split_once(':') {
                if name.eq_ignore_ascii_case("content-length") {
                    length = value.trim().parse::<usize>().ok();
                }
            }
        }
        let Some(length) = length else { continue };
        let mut body = vec![0; length];
        if input.read_exact(&mut body).is_err() {
            let _ = sender.send(Incoming::Closed);
            return;
        }
        if let Ok(message) = Json::parse(&String::from_utf8_lossy(&body)) {
            let _ = sender.send(Incoming::Client(message));
        }
    }
}

/// What the program writes: each piece goes to the client as an `output`
/// event.
struct Forward(Sender<Incoming>);

impl Write for Forward {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let text = String::from_utf8_lossy(bytes).into_owned();
        let _ = self
            .0
            .send(Incoming::Vm(Event::Output { error: false, text }));
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A request waiting for the machine's answer.
struct Pending {
    request: Json,
}

struct Session {
    output: Box<dyn Write + Send>,
    sender: Sender<Incoming>,
    next_seq: i64,
    // What `initialize` said the client wants.
    lines_start_at_1: bool,
    columns_start_at_1: bool,
    paths_are_uris: bool,
    // The program, once launched.
    commands: Option<Sender<Command>>,
    shared: Option<Arc<Shared>>,
    paths: Vec<Option<PathBuf>>,
    code_lines: Vec<Vec<usize>>,
    stop_on_entry: bool,
    // The launch attribute `evaluateGetters`: may a computed property run?
    getters: bool,
    started: bool,
    finished: bool,
    stopped: bool,
    pending: VecDeque<Pending>,
    // The breakpoints of each file, and the ids they keep between requests.
    breakpoints: HashMap<usize, Vec<LineBreakpoint>>,
    ids: HashMap<(usize, usize), u64>,
    caught: bool,
}

impl Session {
    fn new(output: Box<dyn Write + Send>, sender: Sender<Incoming>) -> Session {
        Session {
            output,
            sender,
            next_seq: 1,
            lines_start_at_1: true,
            columns_start_at_1: true,
            paths_are_uris: false,
            commands: None,
            shared: None,
            paths: Vec::new(),
            code_lines: Vec::new(),
            stop_on_entry: false,
            getters: true,
            started: false,
            finished: false,
            stopped: false,
            pending: VecDeque::new(),
            breakpoints: HashMap::new(),
            ids: HashMap::new(),
            caught: false,
        }
    }

    /// Handles one thing; `false` ends the session.
    fn handle(&mut self, incoming: Incoming) -> bool {
        match incoming {
            Incoming::Closed => false,
            Incoming::Client(message) => self.request(&message),
            Incoming::Vm(event) => {
                self.event(event);
                true
            }
            Incoming::Finished(outcome) => {
                self.finished_with(outcome);
                true
            }
        }
    }

    // ----- Writing -----

    fn send(&mut self, mut message: Json) {
        let seq = self.next_seq;
        self.next_seq += 1;
        if let Json::Object(pairs) = &mut message {
            pairs.insert(0, ("seq".into(), Json::from(seq)));
        }
        let body = message.to_string();
        let _ = write!(self.output, "Content-Length: {}\r\n\r\n{body}", body.len());
        let _ = self.output.flush();
    }

    fn respond(&mut self, request: &Json, body: Json) {
        let command = request.get("command").as_str().unwrap_or("").to_string();
        self.send(object! {
            "type": "response",
            "request_seq": request.get("seq").as_i64().unwrap_or(0),
            "success": true,
            "command": command,
            "body": body,
        });
    }

    fn fail(&mut self, request: &Json, message: &str) {
        let command = request.get("command").as_str().unwrap_or("").to_string();
        self.send(object! {
            "type": "response",
            "request_seq": request.get("seq").as_i64().unwrap_or(0),
            "success": false,
            "command": command,
            "message": message,
        });
    }

    fn event_message(&mut self, name: &str, body: Json) {
        self.send(object! { "type": "event", "event": name, "body": body });
    }

    fn print(&mut self, category: &str, text: &str) {
        self.event_message("output", object! { "category": category, "output": text });
    }

    // ----- Positions and paths, as the client counts them -----

    fn line_out(&self, line: usize) -> usize {
        match self.lines_start_at_1 {
            true => line,
            false => line.saturating_sub(1),
        }
    }

    fn column_out(&self, column: usize) -> usize {
        match self.columns_start_at_1 {
            true => column,
            false => column.saturating_sub(1),
        }
    }

    fn line_in(&self, line: usize) -> usize {
        match self.lines_start_at_1 {
            true => line,
            false => line + 1,
        }
    }

    fn path_out(&self, path: &Path) -> String {
        match self.paths_are_uris {
            true => format!("file://{}", percent_encode(&path.to_string_lossy())),
            false => path.to_string_lossy().into_owned(),
        }
    }

    fn path_in(&self, text: &str) -> PathBuf {
        match text.strip_prefix("file://") {
            Some(rest) => PathBuf::from(percent_decode(rest)),
            None => PathBuf::from(text),
        }
    }

    /// The file of the program a path from the client names.
    fn file_of(&self, text: &str) -> Option<usize> {
        let wanted = self.path_in(text);
        let wanted = std::fs::canonicalize(&wanted).unwrap_or(wanted);
        self.paths
            .iter()
            .position(|path| path.as_ref() == Some(&wanted))
    }

    // ----- Requests -----

    fn request(&mut self, message: &Json) -> bool {
        if message.get("type").as_str() != Some("request") {
            return true;
        }
        let arguments = message.get("arguments");
        match message.get("command").as_str().unwrap_or("") {
            "initialize" => self.initialize(message, arguments),
            "launch" => self.launch(message, arguments),
            "attach" => self.fail(message, "bazz debug launches the program: use `launch`"),
            "setBreakpoints" => self.set_breakpoints(message, arguments),
            "setExceptionBreakpoints" => {
                let filters = arguments.get("filters").items();
                self.caught = filters.iter().any(|f| f.as_str() == Some("all"));
                self.push_settings();
                self.respond(message, object! { "breakpoints": Vec::<Json>::new() });
            }
            "configurationDone" => {
                self.respond(message, Json::Null);
                self.start();
            }
            "threads" => {
                let threads = vec![object! { "id": THREAD, "name": "main" }];
                self.respond(message, object! { "threads": threads });
            }
            "stackTrace" => {
                let command = Command::StackTrace {
                    start: arguments.get("startFrame").as_i64().unwrap_or(0).max(0) as usize,
                    levels: arguments.get("levels").as_i64().unwrap_or(0).max(0) as usize,
                };
                self.ask(message, command);
            }
            "scopes" => {
                let frame = arguments.get("frameId").as_i64().unwrap_or(0).max(0) as usize;
                self.ask(message, Command::Scopes(frame));
            }
            "variables" => {
                let reference = arguments.get("variablesReference").as_i64().unwrap_or(0);
                self.ask(message, Command::Variables(reference.max(0) as u64));
            }
            "evaluate" => {
                let command = Command::Evaluate {
                    frame: arguments
                        .get("frameId")
                        .as_i64()
                        .map(|id| id.max(0) as usize),
                    expression: arguments.get("expression").as_str().unwrap_or("").into(),
                };
                self.ask(message, command);
            }
            "continue" => self.resume(
                message,
                Resume::Continue,
                object! { "allThreadsContinued": true },
            ),
            "next" => self.resume(message, Resume::Over, Json::Null),
            "stepIn" => self.resume(message, Resume::In, Json::Null),
            "stepOut" => self.resume(message, Resume::Out, Json::Null),
            "pause" => {
                if let Some(shared) = &self.shared {
                    shared.pause();
                }
                self.respond(message, Json::Null);
            }
            "terminate" => {
                self.stop_program();
                self.respond(message, Json::Null);
            }
            "disconnect" => {
                self.stop_program();
                self.respond(message, Json::Null);
                return false;
            }
            other => self.fail(message, &format!("bazz debug does not support `{other}`")),
        }
        true
    }

    fn initialize(&mut self, request: &Json, arguments: &Json) {
        self.lines_start_at_1 = arguments.get("linesStartAt1").as_bool().unwrap_or(true);
        self.columns_start_at_1 = arguments.get("columnsStartAt1").as_bool().unwrap_or(true);
        self.paths_are_uris = arguments.get("pathFormat").as_str() == Some("uri");
        let filters = vec![
            object! { "filter": "uncaught", "label": "Uncaught exceptions", "default": true },
            object! { "filter": "all", "label": "All exceptions", "default": false },
        ];
        self.respond(
            request,
            object! {
                "supportsConfigurationDoneRequest": true,
                "supportsConditionalBreakpoints": true,
                "supportsHitConditionalBreakpoints": true,
                "supportsEvaluateForHovers": true,
                "supportsTerminateRequest": true,
                "supportTerminateDebuggee": true,
                "exceptionBreakpointFilters": filters,
            },
        );
    }

    fn launch(&mut self, request: &Json, arguments: &Json) {
        if self.commands.is_some() {
            return self.fail(request, "the program is launched already");
        }
        let Some(program) = arguments.get("program").as_str() else {
            return self.fail(
                request,
                "launch needs a `program`: a file, a folder, a project or a .bzc file",
            );
        };
        if let Some(folder) = arguments.get("cwd").as_str() {
            if let Err(error) = std::env::set_current_dir(folder) {
                return self.fail(request, &format!("cannot use the folder {folder}: {error}"));
            }
        }
        for (name, value) in arguments.get("env").pairs() {
            match value.as_str() {
                Some(value) => std::env::set_var(name, value),
                None => std::env::remove_var(name),
            }
        }
        let program_arguments: Vec<String> = arguments
            .get("args")
            .items()
            .iter()
            .filter_map(|word| word.as_str().map(str::to_string))
            .collect();
        self.stop_on_entry = arguments.get("stopOnEntry").as_bool().unwrap_or(false);
        self.getters = arguments.get("evaluateGetters").as_bool().unwrap_or(true);
        let loaded = match launch::load(program) {
            Ok(loaded) => loaded,
            Err(text) => {
                self.print("stderr", &format!("{text}\n"));
                return self.fail(
                    request,
                    text.lines()
                        .next()
                        .unwrap_or("the program cannot be loaded"),
                );
            }
        };
        let (link, host) = channel();
        self.paths = loaded.paths.clone();
        let sender = self.sender.clone();
        std::thread::Builder::new()
            .name("bazz-debuggee".into())
            .spawn(move || {
                let mut out = std::io::BufWriter::new(Forward(sender.clone()));
                let outcome = loaded.run(program_arguments, host, &mut out);
                let _ = out.flush();
                let _ = sender.send(Incoming::Finished(outcome));
            })
            .ok();
        // The program compiles, then says which lines have code.
        loop {
            match link.events.recv() {
                Ok(Event::Ready(files)) => {
                    self.code_lines = files.into_iter().map(|f| f.code_lines).collect();
                    break;
                }
                Ok(_) => {}
                Err(_) => {
                    return self.fail(request, "the program could not be started");
                }
            }
        }
        let sender = self.sender.clone();
        let events = link.events;
        std::thread::spawn(move || {
            for event in events {
                if sender.send(Incoming::Vm(event)).is_err() {
                    break;
                }
            }
        });
        self.commands = Some(link.commands);
        self.shared = Some(link.shared);
        self.respond(request, Json::Null);
        // The client may set its breakpoints now.
        self.event_message("initialized", Json::Null);
    }

    fn start(&mut self) {
        if let (Some(commands), false) = (&self.commands, self.started) {
            self.started = true;
            let _ = commands.send(Command::Start {
                stop_on_entry: self.stop_on_entry,
            });
        }
    }

    fn set_breakpoints(&mut self, request: &Json, arguments: &Json) {
        let path = arguments.get("source").get("path").as_str().unwrap_or("");
        let wanted: Vec<&Json> = arguments.get("breakpoints").items().iter().collect();
        let Some(file) = self.file_of(path) else {
            let answers: Vec<Json> = wanted
                .iter()
                .map(|_| {
                    object! {
                        "verified": false,
                        "message": "this file is not part of the program being debugged",
                    }
                })
                .collect();
            return self.respond(request, object! { "breakpoints": answers });
        };
        let mut set = Vec::new();
        let mut answers = Vec::new();
        for breakpoint in wanted {
            let asked = self.line_in(breakpoint.get("line").as_i64().unwrap_or(1).max(0) as usize);
            // A line without code moves to the next one that has some.
            let line = self.code_lines[file].iter().copied().find(|&l| l >= asked);
            let Some(line) = line else {
                answers.push(object! {
                    "verified": false,
                    "line": self.line_out(asked),
                    "message": "there is no code at or after this line",
                });
                continue;
            };
            let next = self.ids.len() as u64 + 1;
            let id = *self.ids.entry((file, line)).or_insert(next);
            set.push(LineBreakpoint {
                id,
                file,
                line,
                condition: breakpoint.get("condition").as_str().map(str::to_string),
                hit_condition: breakpoint.get("hitCondition").as_str().map(str::to_string),
            });
            answers.push(object! {
                "id": id,
                "verified": true,
                "line": self.line_out(line),
            });
        }
        self.breakpoints.insert(file, set);
        self.push_settings();
        self.respond(request, object! { "breakpoints": answers });
    }

    /// Gives the machine every breakpoint and the exception setting.
    fn push_settings(&mut self) {
        let mut all: Vec<LineBreakpoint> = Vec::new();
        for set in self.breakpoints.values() {
            for breakpoint in set {
                let same =
                    |b: &&LineBreakpoint| (b.file, b.line) == (breakpoint.file, breakpoint.line);
                if !all.iter().any(|b| same(&b)) {
                    all.push(breakpoint.clone());
                }
            }
        }
        if let Some(shared) = &self.shared {
            shared.set(Settings {
                breakpoints: all,
                caught: self.caught,
                getters: self.getters,
            });
        }
    }

    /// Sends a command the machine answers while stopped.
    fn ask(&mut self, request: &Json, command: Command) {
        match (&self.commands, self.stopped, self.finished) {
            (Some(commands), true, false) => {
                let _ = commands.send(command);
                self.pending.push_back(Pending {
                    request: request.clone(),
                });
            }
            _ => self.fail(request, "the program is not stopped"),
        }
    }

    fn resume(&mut self, request: &Json, how: Resume, body: Json) {
        match (&self.commands, self.stopped, self.finished) {
            (Some(commands), true, false) => {
                let _ = commands.send(Command::Resume(how));
                self.stopped = false;
                self.respond(request, body);
            }
            _ => self.fail(request, "the program is not stopped"),
        }
    }

    /// Ends the program, if it still runs.
    fn stop_program(&mut self) {
        if self.finished {
            return;
        }
        if let (Some(shared), Some(commands)) = (&self.shared, &self.commands) {
            shared.terminate();
            let _ = commands.send(Command::Terminate);
        }
        // Give the program thread a moment to see it: a program asleep in
        // a native call sees it when the call returns, and the process
        // ends anyway when the session does.
        std::thread::sleep(Duration::from_millis(20));
    }

    // ----- What the machine says -----

    fn event(&mut self, event: Event) {
        match event {
            Event::Ready(_) => {}
            Event::Output { error, text } => {
                self.print(if error { "stderr" } else { "stdout" }, &text);
            }
            Event::Stopped {
                reason,
                text,
                breakpoints,
            } => {
                self.stopped = true;
                let name = match reason {
                    StopReason::Entry => "entry",
                    StopReason::Breakpoint => "breakpoint",
                    StopReason::Step => "step",
                    StopReason::Pause => "pause",
                    StopReason::Exception => "exception",
                };
                let mut body = vec![
                    ("reason".to_string(), Json::from(name)),
                    ("threadId".to_string(), Json::from(THREAD)),
                    ("allThreadsStopped".to_string(), Json::from(true)),
                ];
                if !text.is_empty() {
                    body.push(("text".into(), Json::from(text.clone())));
                    body.push(("description".into(), Json::from(text)));
                }
                if !breakpoints.is_empty() {
                    body.push(("hitBreakpointIds".into(), Json::from(breakpoints)));
                }
                self.event_message("stopped", Json::Object(body));
            }
            answer => self.answer(answer),
        }
    }

    /// The machine's answer to the oldest request waiting.
    fn answer(&mut self, answer: Event) {
        let Some(Pending { request }) = self.pending.pop_front() else {
            return;
        };
        match answer {
            Event::StackTrace { frames, total } => {
                let frames: Vec<Json> = frames.into_iter().map(|frame| self.frame(frame)).collect();
                self.respond(
                    &request,
                    object! { "stackFrames": frames, "totalFrames": total },
                );
            }
            Event::Scopes(scopes) => {
                let scopes: Vec<Json> = scopes
                    .into_iter()
                    .map(|scope| {
                        object! {
                            "name": scope.name,
                            "variablesReference": scope.reference,
                            "expensive": false,
                        }
                    })
                    .collect();
                self.respond(&request, object! { "scopes": scopes });
            }
            Event::Variables(variables) => {
                let variables: Vec<Json> = variables.into_iter().map(variable).collect();
                self.respond(&request, object! { "variables": variables });
            }
            Event::Evaluated(Ok(value)) => self.respond(
                &request,
                object! {
                    "result": value.value,
                    "type": value.type_name,
                    "variablesReference": value.reference,
                },
            ),
            Event::Evaluated(Err(message)) => self.fail(&request, &message),
            _ => {}
        }
    }

    fn frame(&self, frame: bazz_vm::debug::StackFrame) -> Json {
        let path = self.paths.get(frame.file).and_then(Option::as_ref);
        let mut pairs = vec![
            ("id".to_string(), Json::from(frame.id)),
            ("name".to_string(), Json::from(frame.name)),
            ("line".to_string(), Json::from(self.line_out(frame.line))),
            (
                "column".to_string(),
                Json::from(self.column_out(frame.column)),
            ),
        ];
        if let Some(path) = path {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            pairs.push((
                "source".into(),
                object! { "name": name, "path": self.path_out(path) },
            ));
        }
        Json::Object(pairs)
    }

    fn finished_with(&mut self, outcome: Result<u8, String>) {
        if self.commands.is_none() {
            return;
        }
        self.finished = true;
        self.stopped = false;
        let code = match outcome {
            Ok(code) => i64::from(code),
            Err(text) => {
                let text = match text.ends_with('\n') {
                    true => text,
                    false => format!("{text}\n"),
                };
                self.print("stderr", &text);
                1
            }
        };
        while let Some(Pending { request }) = self.pending.pop_front() {
            self.fail(&request, "the program has ended");
        }
        self.event_message("exited", object! { "exitCode": code });
        self.event_message("terminated", Json::Null);
    }
}

fn variable(variable: bazz_vm::debug::Variable) -> Json {
    let mut pairs = vec![
        ("name".to_string(), Json::from(variable.name)),
        ("value".to_string(), Json::from(variable.value)),
        ("type".to_string(), Json::from(variable.type_name)),
        (
            "variablesReference".to_string(),
            Json::from(variable.reference),
        ),
    ];
    // A property that has not run: the client shows a button, and a
    // `variables` request on the reference runs it.
    if variable.lazy {
        pairs.push(("presentationHint".into(), object! { "lazy": true }));
    }
    Json::Object(pairs)
}

fn percent_encode(text: &str) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                encoded.push(byte as char)
            }
            other => encoded.push_str(&format!("%{other:02X}")),
        }
    }
    encoded
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let hex = bytes
            .get(at + 1..at + 3)
            .and_then(|h| std::str::from_utf8(h).ok());
        match (bytes[at], hex.and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(byte)) => {
                decoded.push(byte);
                at += 3;
            }
            (byte, _) => {
                decoded.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}
