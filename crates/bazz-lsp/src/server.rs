//! The message loop: reads requests and notifications from the client,
//! keeps the open documents, and answers.
//!
//! Entry point: `run`.
//!
//! One thread, one message at a time. A change to a document marks it
//! dirty; before the loop sleeps again it drains the messages already
//! waiting, so typing fast costs one check, not one per keystroke, and then
//! publishes the diagnostics of the dirty documents.

use std::collections::{HashMap, HashSet};
use std::process::ExitCode;

use lsp_server::{Connection, Message, Notification, Request, RequestId, Response};
use lsp_types::notification::{
    DidChangeConfiguration, DidChangeTextDocument, DidChangeWatchedFiles, DidCloseTextDocument,
    DidOpenTextDocument, DidSaveTextDocument, LogMessage, Notification as _, PublishDiagnostics,
};
use lsp_types::request::{
    Completion, DocumentSymbolRequest, GotoDefinition, HoverRequest, Request as _,
    SignatureHelpRequest,
};
use lsp_types::{
    CompletionOptions, CompletionParams, CompletionResponse, DocumentSymbolParams,
    DocumentSymbolResponse, GotoDefinitionParams, GotoDefinitionResponse, Hover, HoverContents,
    HoverParams, HoverProviderCapability, InitializeParams, LogMessageParams, MessageType, OneOf,
    PublishDiagnosticsParams, ServerCapabilities, ServerInfo, SignatureHelpOptions,
    SignatureHelpParams, TextDocumentPositionParams, TextDocumentSyncCapability,
    TextDocumentSyncKind, TextDocumentSyncOptions, TextDocumentSyncSaveOptions, Url,
};
use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::completion::{self, Options};
use crate::describe::Format;
use crate::diagnostics;
use crate::library_files;
use crate::outline;
use crate::text::{Encoding, LineIndex};
use crate::workspace::{analyze, Analysis, Documents};
use crate::{definition, hover, signature};

/// The name `completion::members` looks for after the dot when nothing
/// has been typed there yet: the server writes it into a copy of the text
/// so the line parses.
const PLACEHOLDER: &str = "bazzcompletion";

/// What the client told us it can do.
struct Settings {
    encoding: Encoding,
    hover: Format,
    completion: Options,
    signature: Format,
    nested_symbols: bool,
}

impl Settings {
    fn read(params: &InitializeParams) -> Settings {
        let capabilities = &params.capabilities;
        let document = capabilities.text_document.as_ref();
        let general = capabilities.general.as_ref();
        let item = document
            .and_then(|document| document.completion.as_ref())
            .and_then(|completion| completion.completion_item.as_ref());
        Settings {
            encoding: Encoding::negotiate(
                general.and_then(|general| general.position_encodings.as_deref()),
            ),
            hover: Format::from_client(
                document
                    .and_then(|document| document.hover.as_ref())
                    .and_then(|hover| hover.content_format.as_deref()),
            ),
            completion: Options {
                format: Format::from_client(
                    item.and_then(|item| item.documentation_format.as_deref()),
                ),
                snippets: item.and_then(|item| item.snippet_support) == Some(true),
            },
            signature: Format::from_client(
                document
                    .and_then(|document| document.signature_help.as_ref())
                    .and_then(|help| help.signature_information.as_ref())
                    .and_then(|information| information.documentation_format.as_deref()),
            ),
            nested_symbols: document
                .and_then(|document| document.document_symbol.as_ref())
                .and_then(|symbol| symbol.hierarchical_document_symbol_support)
                == Some(true),
        }
    }
}

struct Server {
    connection: Connection,
    settings: Settings,
    documents: Documents,
    /// Bumped by every change, so a cached analysis knows it is stale.
    generation: u64,
    cache: HashMap<Url, (u64, Analysis)>,
    dirty: HashSet<Url>,
    /// The files each document last published diagnostics for.
    published: HashMap<Url, HashSet<Url>>,
    /// The last problem logged for a document, so it is said once.
    logged: HashMap<Url, String>,
}

/// Serves LSP on stdin and stdout.
pub fn run() -> ExitCode {
    let (connection, threads) = Connection::stdio();
    let outcome = serve(connection);
    // The writer thread ends when the connection is dropped by `serve`.
    let _ = threads.join();
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("bazz lsp: {message}");
            ExitCode::FAILURE
        }
    }
}

fn serve(connection: Connection) -> Result<(), String> {
    let (id, value) = connection
        .initialize_start()
        .map_err(|error| error.to_string())?;
    let params: InitializeParams =
        serde_json::from_value(value).map_err(|error| error.to_string())?;
    let settings = Settings::read(&params);
    let capabilities = ServerCapabilities {
        position_encoding: Some(settings.encoding.kind()),
        text_document_sync: Some(TextDocumentSyncCapability::Options(
            TextDocumentSyncOptions {
                open_close: Some(true),
                change: Some(TextDocumentSyncKind::FULL),
                save: Some(TextDocumentSyncSaveOptions::Supported(true)),
                ..TextDocumentSyncOptions::default()
            },
        )),
        hover_provider: Some(HoverProviderCapability::Simple(true)),
        definition_provider: Some(OneOf::Left(true)),
        document_symbol_provider: Some(OneOf::Left(true)),
        completion_provider: Some(CompletionOptions {
            trigger_characters: Some(vec![".".to_string()]),
            ..CompletionOptions::default()
        }),
        signature_help_provider: Some(SignatureHelpOptions {
            trigger_characters: Some(vec!["(".to_string(), ",".to_string()]),
            retrigger_characters: None,
            work_done_progress_options: Default::default(),
        }),
        ..ServerCapabilities::default()
    };
    let result = serde_json::json!({
        "capabilities": capabilities,
        "serverInfo": ServerInfo {
            name: "bazz".to_string(),
            version: Some(env!("CARGO_PKG_VERSION").to_string()),
        },
    });
    connection
        .initialize_finish(id, result)
        .map_err(|error| error.to_string())?;
    let mut server = Server {
        connection,
        settings,
        documents: HashMap::new(),
        generation: 0,
        cache: HashMap::new(),
        dirty: HashSet::new(),
        published: HashMap::new(),
        logged: HashMap::new(),
    };
    server.main_loop()
}

fn parse<P: DeserializeOwned>(value: serde_json::Value) -> Option<P> {
    serde_json::from_value(value).ok()
}

impl Server {
    fn main_loop(&mut self) -> Result<(), String> {
        let receiver = self.connection.receiver.clone();
        while let Ok(message) = receiver.recv() {
            if !self.handle(message)? {
                return Ok(());
            }
            while let Ok(message) = receiver.try_recv() {
                if !self.handle(message)? {
                    return Ok(());
                }
            }
            self.publish_dirty();
        }
        Ok(())
    }

    /// `false` when the client asked to shut down.
    fn handle(&mut self, message: Message) -> Result<bool, String> {
        match message {
            Message::Request(request) => {
                // An answer is built on the latest text, and the editor
                // sees its diagnostics first.
                self.publish_dirty();
                if self
                    .connection
                    .handle_shutdown(&request)
                    .map_err(|error| error.to_string())?
                {
                    return Ok(false);
                }
                self.request(request);
            }
            Message::Notification(notification) => self.notification(notification),
            Message::Response(_) => {}
        }
        Ok(true)
    }

    fn send(&self, message: impl Into<Message>) {
        let _ = self.connection.sender.send(message.into());
    }

    fn respond<T: Serialize>(&self, id: RequestId, result: T) {
        self.send(Response::new_ok(id, result));
    }

    fn log(&self, text: String) {
        let params = LogMessageParams {
            typ: MessageType::LOG,
            message: text,
        };
        self.send(Notification::new(LogMessage::METHOD.to_string(), params));
    }

    fn notification(&mut self, notification: Notification) {
        match notification.method.as_str() {
            DidOpenTextDocument::METHOD => {
                if let Some(params) =
                    parse::<lsp_types::DidOpenTextDocumentParams>(notification.params)
                {
                    let uri = params.text_document.uri;
                    self.documents
                        .insert(uri.clone(), params.text_document.text);
                    self.changed(uri);
                }
            }
            DidChangeTextDocument::METHOD => {
                if let Some(params) =
                    parse::<lsp_types::DidChangeTextDocumentParams>(notification.params)
                {
                    // Sync is full: the last change is the whole text.
                    if let Some(change) = params.content_changes.into_iter().last() {
                        let uri = params.text_document.uri;
                        self.documents.insert(uri.clone(), change.text);
                        self.changed(uri);
                    }
                }
            }
            DidSaveTextDocument::METHOD => {
                if let Some(params) =
                    parse::<lsp_types::DidSaveTextDocumentParams>(notification.params)
                {
                    self.changed(params.text_document.uri);
                }
            }
            DidCloseTextDocument::METHOD => {
                if let Some(params) =
                    parse::<lsp_types::DidCloseTextDocumentParams>(notification.params)
                {
                    let uri = params.text_document.uri;
                    self.documents.remove(&uri);
                    self.cache.remove(&uri);
                    self.dirty.remove(&uri);
                    self.logged.remove(&uri);
                    for file in self.published.remove(&uri).unwrap_or_default() {
                        self.publish(file, Vec::new());
                    }
                    self.generation += 1;
                }
            }
            // A project file or a source file changed on disk: every
            // open document may belong to a program that changed.
            DidChangeWatchedFiles::METHOD | DidChangeConfiguration::METHOD => {
                self.generation += 1;
                self.dirty.extend(self.documents.keys().cloned());
            }
            _ => {}
        }
    }

    fn changed(&mut self, uri: Url) {
        self.generation += 1;
        self.dirty.insert(uri);
    }

    fn publish(&self, uri: Url, diagnostics: Vec<lsp_types::Diagnostic>) {
        let params = PublishDiagnosticsParams {
            uri,
            diagnostics,
            version: None,
        };
        self.send(Notification::new(
            PublishDiagnostics::METHOD.to_string(),
            params,
        ));
    }

    fn publish_dirty(&mut self) {
        let dirty: Vec<Url> = self.dirty.drain().collect();
        for uri in dirty {
            if !self.documents.contains_key(&uri) {
                continue;
            }
            let encoding = self.settings.encoding;
            let Some(mut by_file) = self
                .analysis(&uri)
                .map(|a| diagnostics::convert(a, encoding))
            else {
                continue;
            };
            let now: HashSet<Url> = by_file.keys().cloned().collect();
            let before = self
                .published
                .insert(uri.clone(), now.clone())
                .unwrap_or_default();
            for gone in before.difference(&now) {
                self.publish(gone.clone(), Vec::new());
            }
            for (file, list) in by_file.drain() {
                self.publish(file, list);
            }
        }
    }

    /// The analysis of the program of `uri`, checked again when something
    /// changed since the last one. `None` for a library file, which is
    /// only for reading, and for a project that cannot be read.
    fn analysis(&mut self, uri: &Url) -> Option<&Analysis> {
        if library_files::is_library(uri) {
            return None;
        }
        let fresh = self
            .cache
            .get(uri)
            .is_some_and(|(at, _)| *at == self.generation);
        if !fresh {
            match analyze(uri, &self.documents) {
                Ok(analysis) => {
                    self.logged.remove(uri);
                    self.cache.insert(uri.clone(), (self.generation, analysis));
                }
                Err(message) => {
                    if self.logged.insert(uri.clone(), message.clone()) != Some(message.clone()) {
                        self.log(message);
                    }
                    return None;
                }
            }
        }
        self.cache.get(uri).map(|(_, analysis)| analysis)
    }

    fn request(&mut self, request: Request) {
        let Request { id, method, params } = request;
        match method.as_str() {
            HoverRequest::METHOD => {
                let result = parse::<HoverParams>(params).and_then(|params| self.hover(params));
                self.respond(id, result);
            }
            GotoDefinition::METHOD => {
                let result = parse::<GotoDefinitionParams>(params)
                    .and_then(|params| self.definition(params));
                self.respond(id, result);
            }
            Completion::METHOD => {
                let result =
                    parse::<CompletionParams>(params).and_then(|params| self.completion(params));
                self.respond(id, result);
            }
            DocumentSymbolRequest::METHOD => {
                let result =
                    parse::<DocumentSymbolParams>(params).and_then(|params| self.symbols(params));
                self.respond(id, result);
            }
            SignatureHelpRequest::METHOD => {
                let result =
                    parse::<SignatureHelpParams>(params).and_then(|params| self.signature(params));
                self.respond(id, result);
            }
            other => {
                let message = format!("`{other}` is not supported");
                self.send(Response::new_err(
                    id,
                    lsp_server::ErrorCode::MethodNotFound as i32,
                    message,
                ));
            }
        }
    }

    /// The analysis and the byte offset of a position, for a request.
    fn at(&mut self, at: &TextDocumentPositionParams) -> Option<(usize, usize)> {
        let uri = &at.text_document.uri;
        let encoding = self.settings.encoding;
        let text = self.documents.get(uri)?.clone();
        let offset = LineIndex::new(&text, encoding).offset(at.position);
        let file = self.analysis(uri)?.doc_file;
        Some((file, offset))
    }

    fn hover(&mut self, params: HoverParams) -> Option<Hover> {
        let at = params.text_document_position_params;
        let (file, offset) = self.at(&at)?;
        let format = self.settings.hover;
        let encoding = self.settings.encoding;
        let analysis = self.analysis(&at.text_document.uri)?;
        let (text, span) = hover::hover(analysis, file, offset, format)?;
        let range = LineIndex::new(analysis.source(file), encoding).range(span.start, span.end);
        Some(Hover {
            contents: HoverContents::Markup(format.content(text)),
            range: Some(range),
        })
    }

    fn definition(&mut self, params: GotoDefinitionParams) -> Option<GotoDefinitionResponse> {
        let at = params.text_document_position_params;
        let (file, offset) = self.at(&at)?;
        let encoding = self.settings.encoding;
        let analysis = self.analysis(&at.text_document.uri)?;
        let locations = definition::definition(analysis, file, offset, encoding);
        (!locations.is_empty()).then_some(GotoDefinitionResponse::Array(locations))
    }

    fn signature(&mut self, params: SignatureHelpParams) -> Option<lsp_types::SignatureHelp> {
        let at = params.text_document_position_params;
        let (file, offset) = self.at(&at)?;
        let format = self.settings.signature;
        let analysis = self.analysis(&at.text_document.uri)?;
        signature::signature_help(analysis, file, offset, format)
    }

    fn symbols(&mut self, params: DocumentSymbolParams) -> Option<DocumentSymbolResponse> {
        let uri = params.text_document.uri;
        let encoding = self.settings.encoding;
        let nested = self.settings.nested_symbols;
        let analysis = self.analysis(&uri)?;
        let parsed = &analysis.result.files[analysis.doc_file];
        let symbols = outline::outline(
            &parsed.ast,
            &parsed.source,
            LineIndex::new(&parsed.source, encoding),
        );
        Some(match nested {
            true => DocumentSymbolResponse::Nested(symbols),
            false => DocumentSymbolResponse::Flat(outline::flatten(symbols, &uri)),
        })
    }

    fn completion(&mut self, params: CompletionParams) -> Option<CompletionResponse> {
        let at = params.text_document_position;
        let uri = at.text_document.uri.clone();
        let encoding = self.settings.encoding;
        let options = self.settings.completion;
        let text = self.documents.get(&uri)?.clone();
        let offset = LineIndex::new(&text, encoding).offset(at.position);
        let before = &text[..offset];
        let prefix_len = before
            .chars()
            .rev()
            .take_while(|character| character.is_alphanumeric() || *character == '_')
            .map(char::len_utf8)
            .sum::<usize>();
        let head = &before[..before.len() - prefix_len];
        let line = head.rsplit('\n').next().unwrap_or(head);
        if let Some(rest) = line.trim_start().strip_prefix("import ") {
            let analysis = self.analysis(&uri)?;
            let typed = format!(
                "{}{}",
                rest.trim_start(),
                &before[before.len() - prefix_len..]
            );
            return Some(CompletionResponse::Array(completion::namespaces(
                analysis, &typed,
            )));
        }
        if head.ends_with('.') {
            // Check a copy that parses: with a placeholder name after the
            // dot when nothing is typed there yet.
            let mut patched = text.clone();
            if prefix_len == 0 {
                patched.insert_str(offset, PLACEHOLDER);
            }
            let mut documents = self.documents.clone();
            documents.insert(uri.clone(), patched);
            let analysis = analyze(&uri, &documents).ok()?;
            let items =
                completion::members(&analysis, analysis.doc_file, offset - prefix_len, options);
            return Some(CompletionResponse::Array(items));
        }
        let analysis = self.analysis(&uri)?;
        let file = analysis.doc_file;
        Some(CompletionResponse::Array(completion::scope(
            analysis, file, offset, options,
        )))
    }
}
