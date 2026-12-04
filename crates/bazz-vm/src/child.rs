//! A program started by `Process.Start` (spec chapter 22), as Rust keeps it.
//!
//! Entry points: `ChildState::spawn` and the methods that wait for it, write
//! to it and end it.
//!
//! The output of a child is read by one thread for each pipe, which appends
//! to a buffer both sides share. Why threads? A child that fills the pipe of
//! its output while we wait for it to end, or while we read its errors
//! first, blocks forever: nobody reads that pipe. With a reader per pipe the
//! two are always drained. The Bazz program itself stays one thread: only
//! this file's readers run beside it, and they touch nothing but their
//! buffer.

use std::io::{self, Read, Write};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// What to start, taken out of a `ProcessStartInfo`.
pub struct Launch {
    pub file_name: String,
    pub arguments: Vec<String>,
    pub working_directory: Option<String>,
    pub environment: Vec<(String, String)>,
    pub input: bool,
    pub output: bool,
    pub error: bool,
}

struct Capture {
    buffer: Arc<Mutex<Vec<u8>>>,
    reader: Option<JoinHandle<()>>,
}

impl Capture {
    fn start(mut pipe: impl Read + Send + 'static) -> Capture {
        let buffer = Arc::new(Mutex::new(Vec::new()));
        let shared = Arc::clone(&buffer);
        let reader = std::thread::spawn(move || {
            let mut chunk = [0u8; 8192];
            while let Ok(read) = pipe.read(&mut chunk) {
                if read == 0 {
                    break;
                }
                shared
                    .lock()
                    .expect("a reader")
                    .extend_from_slice(&chunk[..read]);
            }
        });
        Capture {
            buffer,
            reader: Some(reader),
        }
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.buffer.lock().expect("a reader")).into_owned()
    }

    /// Waits for the reader to see the end of its pipe.
    fn finish(&mut self) {
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

/// A write that runs on a thread of its own (`begin_write`).
pub struct WriteJob(JoinHandle<(ChildStdin, io::Result<()>)>);

impl WriteJob {
    pub fn is_finished(&self) -> bool {
        self.0.is_finished()
    }
}

static DETACHED: AtomicBool = AtomicBool::new(false);

/// From now on a child that is not redirected gets no standard streams
/// (`debug.rs`).
pub(crate) fn detach_standard_streams() {
    DETACHED.store(true, Ordering::Relaxed);
}

pub struct ChildState {
    pub name: String,
    child: Child,
    input: Option<ChildStdin>,
    redirected_input: bool,
    output: Option<Capture>,
    error: Option<Capture>,
    status: Option<i64>,
}

/// The exit code the spec gives: the code the program chose, or 128 plus
/// the signal that ended it.
fn code_of(status: ExitStatus) -> i64 {
    if let Some(code) = status.code() {
        return code.into();
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return 128 + i64::from(signal);
        }
    }
    -1
}

impl ChildState {
    pub fn spawn(launch: &Launch) -> io::Result<ChildState> {
        let mut command = Command::new(&launch.file_name);
        command.args(&launch.arguments);
        if let Some(directory) = &launch.working_directory {
            command.current_dir(directory);
        }
        command.envs(launch.environment.iter().map(|(n, v)| (n, v)));
        // Under a debugger the standard streams carry the client's messages:
        // a child that is not redirected gets none, not ours.
        let detached = DETACHED.load(Ordering::Relaxed);
        let stdio = |piped: bool| match (piped, detached) {
            (true, _) => Stdio::piped(),
            (false, true) => Stdio::null(),
            (false, false) => Stdio::inherit(),
        };
        command
            .stdin(stdio(launch.input))
            .stdout(stdio(launch.output))
            .stderr(stdio(launch.error));
        let mut child = command.spawn()?;
        Ok(ChildState {
            name: launch.file_name.clone(),
            input: child.stdin.take(),
            redirected_input: launch.input,
            output: child.stdout.take().map(Capture::start),
            error: child.stderr.take().map(Capture::start),
            child,
            status: None,
        })
    }

    pub fn id(&self) -> u32 {
        self.child.id()
    }

    pub fn redirected_input(&self) -> bool {
        self.redirected_input
    }

    /// The exit code, if the program has ended.
    pub fn poll(&mut self) -> Option<i64> {
        if self.status.is_none() {
            if let Ok(Some(status)) = self.child.try_wait() {
                self.status = Some(code_of(status));
                self.finish_readers();
            }
        }
        self.status
    }

    fn finish_readers(&mut self) {
        for capture in [&mut self.output, &mut self.error].into_iter().flatten() {
            capture.finish();
        }
    }

    pub fn wait(&mut self) -> i64 {
        if self.status.is_none() {
            let status = self.child.wait().map_or(-1, code_of);
            self.status = Some(status);
            self.finish_readers();
        }
        self.status.expect("the program has ended")
    }

    /// Waits at most `limit`; the exit code, or `None` when it still runs.
    pub fn wait_for(&mut self, limit: Duration) -> Option<i64> {
        let end = Instant::now() + limit;
        loop {
            if let Some(status) = self.poll() {
                return Some(status);
            }
            if Instant::now() >= end {
                return None;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Ends the program and reaps it. The readers are not waited for: a
    /// program the child left behind may hold the pipes open.
    pub fn kill(&mut self) {
        if self.status.is_none() {
            let _ = self.child.kill();
            if let Ok(status) = self.child.wait() {
                self.status = Some(code_of(status));
            }
        }
    }

    pub fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        match &mut self.input {
            Some(input) => input.write_all(bytes).and_then(|()| input.flush()),
            None => Err(io::ErrorKind::BrokenPipe.into()),
        }
    }

    /// Writes on another thread, so the caller can look for a signal while
    /// a program that does not read its input keeps the pipe full. The
    /// input comes back with `finish_write`.
    pub fn begin_write(&mut self, bytes: Vec<u8>) -> Option<WriteJob> {
        let mut input = self.input.take()?;
        Some(WriteJob(std::thread::spawn(move || {
            let result = input.write_all(&bytes).and_then(|()| input.flush());
            (input, result)
        })))
    }

    pub fn finish_write(&mut self, job: WriteJob) -> io::Result<()> {
        match job.0.join() {
            Ok((input, result)) => {
                self.input = Some(input);
                result
            }
            Err(_) => Err(io::ErrorKind::BrokenPipe.into()),
        }
    }

    pub fn close_input(&mut self) {
        self.input = None;
    }

    pub fn output_text(&self) -> String {
        self.output.as_ref().map(Capture::text).unwrap_or_default()
    }

    pub fn error_text(&self) -> String {
        self.error.as_ref().map(Capture::text).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests;
