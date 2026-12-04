//! `bazz debug`: a Debug Adapter Protocol server for Bazz programs.
//!
//! Entry point: `run`. The Debug Adapter Protocol (DAP) is the language a
//! debugger and an editor speak, so one adapter serves every editor that
//! speaks it: VS Code, Neovim (nvim-dap), Helix, Zed, Emacs (dap-mode),
//! JetBrains. This module only translates: the debugging itself is
//! `bazz_vm::debug` (spec chapter 20, "Debugging").
//!
//! # Two ways to connect
//!
//! - `bazz debug` talks on its standard input and output, the way an
//!   editor starts an adapter.
//! - `bazz debug --port N` listens on `127.0.0.1:N` for one client (port 0
//!   picks a free one; the line `bazz debug: listening on 127.0.0.1:PORT`
//!   says which) and ends with its session. It never listens beyond the
//!   local machine: a client can launch programs.
//!
//! # Threads
//!
//! The main thread owns the connection's output and handles one thing at a
//! time: a request from the client, or an event from the program. Three
//! threads feed it through one channel: a reader of the client's messages,
//! a forwarder of the machine's events, and the thread that runs the
//! program (which also sends what the program prints). So a program that
//! runs never blocks the adapter, and `pause` or a new breakpoint reaches a
//! running program.
//!
//! # What the client may choose
//!
//! `initialize` says whether lines and columns start at 0 or 1
//! (`linesStartAt1`, `columnsStartAt1`) and whether paths are paths or URIs
//! (`pathFormat`); the adapter converts both ways and never assumes the
//! defaults of any one editor. `runInTerminal` is never used: the program
//! runs inside the adapter and its output goes to the client as `output`
//! events, so the same setup works in every client. The program's standard
//! input is empty, because the adapter's own carries the protocol.

mod json;
mod launch;
mod server;

use std::io::{BufReader, BufWriter};
use std::net::TcpListener;
use std::process::ExitCode;

const USAGE: &str = "usage: bazz debug [--port <number>]";

/// `bazz debug [--port N]`.
pub(crate) fn run(words: &[String]) -> ExitCode {
    match words {
        [] => {
            let input = BufReader::new(std::io::stdin());
            let output = BufWriter::new(std::io::stdout());
            server::serve(Box::new(input), Box::new(output));
            ExitCode::SUCCESS
        }
        [flag, port] if flag == "--port" => {
            let Ok(port) = port.parse::<u16>() else {
                eprintln!("bazz debug: `{port}` is not a port number\n{USAGE}");
                return ExitCode::from(2);
            };
            let listener = match TcpListener::bind(("127.0.0.1", port)) {
                Ok(listener) => listener,
                Err(error) => {
                    eprintln!("bazz debug: cannot listen on port {port}: {error}");
                    return ExitCode::FAILURE;
                }
            };
            if let Ok(address) = listener.local_addr() {
                println!("bazz debug: listening on {address}");
                let _ = std::io::Write::flush(&mut std::io::stdout());
            }
            match listener.accept() {
                Ok((stream, _)) => match stream.try_clone() {
                    Ok(writer) => {
                        server::serve(Box::new(BufReader::new(stream)), Box::new(writer));
                        ExitCode::SUCCESS
                    }
                    Err(error) => {
                        eprintln!("bazz debug: {error}");
                        ExitCode::FAILURE
                    }
                },
                Err(error) => {
                    eprintln!("bazz debug: {error}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
